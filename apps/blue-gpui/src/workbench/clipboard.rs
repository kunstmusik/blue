//! Score selections retain their local geometry. Single placements can also
//! travel as detached library resources. Text editors own platform paste.
use super::{
    Command, Playback, ProjectOperation, Timeline, Workbench, files,
    library_transfer::{self, Transfer},
    timeline::{ClipboardCommand, LibraryPaste, ScoreClipboardRequest},
};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::{AudioClipEdit, InstrumentClipboard, ProjectDocument, SelectionEdit};
use blue_host::libraries::LibraryType;
use gpui_kit::{
    component::{
        WindowExt,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        dialog::DialogEntrance,
    },
    prelude::FluentBuilder,
    *,
};
use std::{cell::Cell, rc::Rc};

impl Workbench {
    pub(super) fn score_clipboard_command(
        &mut self,
        source: &Entity<Timeline>,
        command: &ClipboardCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !Self::owns_window(window, cx) || self.timeline.as_ref() != Some(source) {
            return;
        }
        let request = &command.request;
        if self.score_editor_draft(cx) || self.property_draft(cx) {
            self.settle_editor_drafts(window, cx);
            return;
        }
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.clone();
        let editor = project.read(cx);
        if !editor.can_set_range(cx)
            || !editor.transport().is_some_and(|t| {
                t.patch.document == command.document && t.patch.revision == command.revision
            })
        {
            return;
        }
        let Some(history) = editor.history() else {
            return;
        };
        let doc = history.document();
        use ScoreClipboardRequest::*;
        let mut copied = None;
        let mut detached = None;
        let mut bin_copy = None;
        let operation = match request {
            Copy | Cut | Delete => {
                let single = match command.targets.as_slice() {
                    [target] => Some(target.as_str()),
                    _ => None,
                };
                if !matches!(request, Delete) {
                    match doc.copy_score_selection(&command.targets) {
                        Ok(contents) => copied = Some(contents),
                        Err(error) => {
                            // A FrozenSoundObject can be a standalone resource even
                            // though destructive structural editing is unavailable.
                            // Don't attach a previous local Score clipboard to it.
                            let value = matches!(request, Copy)
                                .then_some(single)
                                .flatten()
                                .and_then(|target| {
                                    let xml = doc.placed_sound_object_xml(target).ok()?;
                                    let name = source
                                        .read(cx)
                                        .copied_name(target)
                                        .unwrap_or_else(|| "SoundObject".into());
                                    Some(
                                        Transfer::detached(LibraryType::SoundObject, name, xml)
                                            .restrict_project_paste(command.document.clone()),
                                    )
                                });
                            let item = matches!(request, Copy)
                                .then_some(single)
                                .flatten()
                                .and_then(|target| doc.copy_track_item_xml(target).ok());
                            if let Some(xml) = item {
                                library_transfer::copy_clip(
                                    track_clip(command.document.clone(), xml, false),
                                    value,
                                    cx,
                                );
                            } else if let Some(value) = value {
                                library_transfer::copy(value, cx);
                            } else {
                                files::alert(&error.to_string(), window, cx);
                            }
                            return;
                        }
                    }
                    if let Some(target) = single {
                        // A root Track item also keeps the clip form, which
                        // stays in the project.
                        bin_copy = doc.copy_track_item_xml(target).ok();
                        if let Ok(xml) = doc.placed_sound_object_xml(target) {
                            let name = source
                                .read(cx)
                                .copied_name(target)
                                .unwrap_or_else(|| "SoundObject".into());
                            let mut value = Transfer::detached(LibraryType::SoundObject, name, xml)
                                .restrict_project_paste(command.document.clone());
                            value.score_document = Some(command.document.clone());
                            detached = Some(value);
                        }
                    }
                }
                if matches!(request, Copy) {
                    None
                } else {
                    Some(ProjectOperation::Selection(doc.selection_patch(
                        SelectionEdit::Remove {
                            targets: command.targets.clone(),
                        },
                    )))
                }
            }
            Paste {
                layer,
                start,
                generation,
            }
            | PasteAsPolyObject {
                layer,
                start,
                generation,
            } => {
                if *generation != library_transfer::generation(cx) {
                    return;
                }
                let Some(clipboard) = editor
                    .score_clipboard()
                    .filter(|_| library_transfer::allows_score_clipboard(&command.document, cx))
                else {
                    return;
                };
                let edit = if matches!(request, Paste { .. }) {
                    SelectionEdit::Paste {
                        layer: layer.clone(),
                        start: *start,
                        clipboard: clipboard.clone(),
                    }
                } else {
                    SelectionEdit::PasteAsPolyObject {
                        layer: layer.clone(),
                        start: *start,
                        clipboard: clipboard.clone(),
                    }
                };
                Some(ProjectOperation::Selection(doc.selection_patch(edit)))
            }
            ReplaceWithBuffer { generation } => {
                if *generation != library_transfer::generation(cx) {
                    return;
                }
                let edit =
                    if let Some(clip) = library_transfer::clip(cx).filter(|clip| clip.is_audio()) {
                        if clip.document != command.document {
                            return;
                        }
                        SelectionEdit::ReplaceTrackAudio {
                            targets: command.targets.clone(),
                            xml: clip.xml.to_string(),
                        }
                    } else {
                        let Some(clipboard) = editor.score_clipboard().filter(|clipboard| {
                            clipboard.entries.len() == 1
                                && library_transfer::allows_score_clipboard(&command.document, cx)
                        }) else {
                            return;
                        };
                        SelectionEdit::ReplaceWithBuffer {
                            targets: command.targets.clone(),
                            clipboard: clipboard.clone(),
                        }
                    };
                Some(ProjectOperation::Selection(doc.selection_patch(edit)))
            }
            PasteAudioClip {
                layer,
                start,
                generation,
            } => {
                if *generation != library_transfer::generation(cx) {
                    return;
                }
                let Some(clip) = library_transfer::clip(cx)
                    .filter(|clip| clip.is_audio() && clip.document == command.document)
                else {
                    return;
                };
                Some(ProjectOperation::AudioClip(doc.audio_clip_patch(
                    layer.clone(),
                    AudioClipEdit::Paste {
                        xml: clip.xml.to_string(),
                        start_beat: *start,
                    },
                )))
            }
            PasteBsbAsMachine {
                layer,
                start,
                value,
            } => {
                if !library_transfer::is_current(value, cx)
                    || !value.can_paste_into(&command.document)
                    || value.kind != LibraryType::Instrument
                {
                    return;
                }
                let Ok(clipboard) = InstrumentClipboard::from_library_xml(&value.xml) else {
                    return;
                };
                Some(ProjectOperation::Selection(doc.selection_patch(
                    SelectionEdit::PasteBsbAsMachine {
                        layer: layer.clone(),
                        start: *start,
                        clipboard,
                    },
                )))
            }
            PasteLibrary(paste) => {
                if paste.host == window.window_handle() {
                    self.paste_library_sound_object(command, paste, window, cx);
                } else {
                    let owner = cx.weak_entity();
                    let command = command.clone();
                    let paste = paste.clone();
                    cx.defer(move |cx| {
                        let _ = paste.host.update(cx, |_, window, cx| {
                            let _ = owner.update(cx, |this, cx| {
                                this.paste_library_sound_object(&command, &paste, window, cx);
                            });
                        });
                    });
                }
                return;
            }
        };
        if let Some(operation) = operation {
            let action = if matches!(request, Cut) {
                Command::Operation(Box::new(operation), "Cut Score Objects")
            } else {
                operation.into()
            };
            if !self.run_project_command(action, window, cx)
                || project
                    .read(cx)
                    .history()
                    .is_none_or(|h| h.document().revision() == command.revision)
            {
                return;
            }
        }
        if let Some(contents) = copied {
            project.update(cx, |editor, cx| editor.set_score_clipboard(contents, cx));
            // The latest local copy supersedes a previous transfer.
            if let Some(xml) = bin_copy {
                let clip = track_clip(command.document.clone(), xml, true);
                library_transfer::copy_clip(clip, detached, cx);
                return;
            }
            if detached.is_none() {
                library_transfer::clear(cx);
            }
        }
        if let Some(value) = detached {
            library_transfer::copy(value, cx);
        }
    }

    fn library_paste_current(
        &self,
        paste: &LibraryPaste,
        document: &str,
        revision: u32,
        window: &Window,
        cx: &App,
    ) -> bool {
        let Playback::Project(project) = &self.playback else {
            return false;
        };
        let project = project.read(cx);
        paste.source_current(cx)
            && self.timeline_host(cx) == Some(paste.host)
            && self.timeline.as_ref().is_some_and(|timeline| {
                timeline
                    .read(cx)
                    .library_destination_current(paste, window, cx)
            })
            && project.can_set_range(cx)
            && project.transport().is_some_and(|transport| {
                transport.patch.document == document && transport.patch.revision == revision
            })
            && !self.score_editor_draft(cx)
            && !self.property_draft(cx)
    }

    fn paste_library_sound_object(
        &mut self,
        command: &ClipboardCommand,
        paste: &LibraryPaste,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx)
            || !self.library_paste_current(paste, &command.document, command.revision, window, cx)
        {
            return;
        }
        let same_project = paste
            .value
            .project
            .as_ref()
            .is_some_and(|(document, _)| document == &command.document);
        if !same_project {
            self.commit_library_paste(
                paste,
                &command.document,
                command.revision,
                false,
                window,
                cx,
            );
            return;
        }
        let linked = match &self.playback {
            Playback::Project(project) => project.read(cx).history().is_some_and(|history| {
                current_link(&paste.value, &command.document, history.document()).is_some()
            }),
            _ => false,
        };
        let independent = !paste.value.xml.is_empty();
        if !linked && !independent {
            return;
        }
        let owner = cx.weak_entity();
        let document = command.document.clone();
        let revision = command.revision;
        let paste = Rc::new(paste.clone());
        let dialog_id = Rc::new(Cell::new(None));
        let open = dialog_id.clone();
        let id = window.open_dialog(cx, move |dialog, window, cx| {
            let choose = {
                let owner = owner.clone();
                let document = document.clone();
                let paste = paste.clone();
                let open = open.clone();
                move |linked, window: &mut Window, cx: &mut App| {
                    let Some(id) = open.take() else {
                        return;
                    };
                    window.close_dialog_by_id(id, cx);
                    let _ = owner.update(cx, |this, cx| {
                        this.commit_library_paste(&paste, &document, revision, linked, window, cx);
                    });
                }
            };
            let cancel = open.clone();
            let closed = open.clone();
            let choose_linked = choose.clone();
            let width = unit(384.).to_pixels(window.rem_size());
            crate::style::dialog(dialog)
                .centered()
                .entrance(DialogEntrance::None)
                .w(width)
                .rounded(unit(4.))
                .bg(rgb(palette::PANEL_HEADER))
                .border_color(rgba(palette::MENU_BORDER))
                .close_button(false)
                .title(format!("Add {}", paste.value.name))
                .on_ok(|_, _, _| false)
                .on_close(move |_, _, _| closed.set(None))
                .child(div().blue_text(TextRole::Callout).text_color(rgb(palette::MUTED)).child(
                    "Choose whether this SoundObject follows future edits to its project-library definition or becomes an independent project copy.",
                ))
                .footer(
                    div().flex().flex_wrap().justify_end().gap(unit(8.))
                        .child(div().debug_selector(|| "score-library-paste-cancel".into()).child(
                            Button::new("cancel").blue_label("Cancel").on_click(move |_, window, cx| {
                                if let Some(id) = cancel.take() {
                                    window.close_dialog_by_id(id, cx);
                                }
                            }),
                        ))
                        .when(independent, |el| el.child(
                            div().debug_selector(|| "score-library-paste-independent".into()).child(
                                Button::new("independent").blue_label("Copy Independent")
                                    .on_click(move |_, window, cx| choose(false, window, cx)),
                            ),
                        ))
                        .when(linked, |el| el.child(
                            div().debug_selector(|| "score-library-paste-instance".into()).child(
                                Button::new("instance").blue_label("Copy Instance")
                                    .custom(ButtonCustomVariant::new(cx).foreground(rgb(palette::BACKGROUND).into()).hover(rgb(palette::BRIGHT).into()).active(rgb(palette::FOCUS).into()))
                                    .bg(rgb(palette::FOCUS)).text_color(rgb(palette::BACKGROUND))
                                    .on_click(move |_, window, cx| choose_linked(true, window, cx)),
                            ),
                        )),
                )
        });
        dialog_id.set(Some(id));
        if let Some(timeline) = &self.timeline {
            timeline.update(cx, |view, cx| {
                view.paste_dialog = Rc::downgrade(&dialog_id);
                cx.notify();
            });
        }
    }

    fn commit_library_paste(
        &mut self,
        paste: &LibraryPaste,
        document: &str,
        revision: u32,
        linked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.library_paste_current(paste, document, revision, window, cx) {
            return;
        }
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let Some(history) = project.read(cx).history() else {
            return;
        };
        let edit = if linked {
            let Some(id) = current_link(&paste.value, document, history.document()) else {
                return;
            };
            SelectionEdit::InsertShared {
                id: id.to_owned(),
                layer: paste.layer.clone(),
                start: paste.start,
                linked: true,
            }
        } else {
            if paste.value.xml.is_empty() {
                return;
            }
            SelectionEdit::InsertSoundObject {
                xml: paste.value.xml.clone(),
                layer: paste.layer.clone(),
                start: paste.start,
            }
        };
        let operation = ProjectOperation::Selection(history.document().selection_patch(edit));
        self.run_project_command(
            Command::Operation(Box::new(operation), "Paste Library SoundObject"),
            window,
            cx,
        );
    }
}

/// A Score copy of one Track item, which can also fill a Clips slot.
fn track_clip(document: String, xml: String, score: bool) -> library_transfer::ClipCopy {
    library_transfer::ClipCopy {
        document,
        xml: xml.into(),
        mode: blue_data::project::ClipMode::OneShot,
        score,
    }
}

fn current_link<'a>(
    value: &'a Transfer,
    document: &str,
    project: &ProjectDocument,
) -> Option<&'a str> {
    let (source, id) = value.project.as_ref()?;
    if source != document {
        return None;
    }
    let captured = value
        .project_definition_xml
        .as_deref()
        .unwrap_or(&value.xml);
    let current = project.project_sound_object_xml(id)?;
    (current == captured).then_some(id)
}
