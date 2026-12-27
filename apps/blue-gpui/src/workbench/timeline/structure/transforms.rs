//! Score selection commands share the popup's captured revision and owner.
//! A Shift dialog owns only its text until the same selection can commit.
mod objective;

use super::*;
use crate::style::{BlueButton, BlueTypography, TextRole};
use blue_data::project::{SelectionEdit, SelectionTransform};
use gpui_kit::component::{
    WindowExt,
    button::{Button, ButtonVariants},
    dialog::{DialogEntrance, DialogId},
    input::{Input, InputEvent, InputState},
};
use std::collections::HashSet;

pub(super) struct SelectionMenu {
    pub(super) targets: Vec<String>,
    has_clips: bool,
    has_poly: bool,
    can_arrange: bool,
    poly_layer: Option<String>,
    minimum: f64,
    pub(super) removable: bool,
    convert_machine: Option<(String, &'static str)>,
    replacement: Option<u64>,
    export: Option<(String, String)>,
}

impl Timeline {
    pub(super) fn selection_transforms(
        &self,
        targets: &[String],
        poly_layer: Option<String>,
        cx: &App,
    ) -> Option<SelectionMenu> {
        let unique: HashSet<_> = targets.iter().map(String::as_str).collect();
        if unique.is_empty() || unique.len() != targets.len() {
            return None;
        }

        // Track items use occupied intervals. Sound layers share a separate
        // canvas, so a cross-canvas selection has no common arrangement rule.
        let mut tracks = false;
        let mut sound_layers = false;
        let mut has_clips = false;
        let mut has_poly = false;
        let mut found = 0;
        let mut minimum = f64::INFINITY;
        let mut removable = true;
        let mut convert_machine = None;
        let mut export = None;
        for section in self.sections().into_iter().filter(|s| s.placement_enabled) {
            for layer in section
                .layers
                .iter()
                .filter(|layer| layer.accepts_new_phrase)
            {
                for clip in &layer.clips {
                    if unique.contains(clip.key.to_opaque_id().as_str()) {
                        let (start, _) = clip.start_beat.zip(clip.duration_beats)?;
                        minimum = minimum.min(start);
                        found += 1;
                        tracks = true;
                        has_clips = true;
                        removable = false;
                    }
                }
                for object in &layer.objects {
                    let id = selection::object_selection_target(object);
                    if unique.contains(id.as_str()) {
                        tracks |= section.kind == SectionKind::Tracks;
                        sound_layers |= section.kind != SectionKind::Tracks;
                        minimum = minimum.min(object.start_beat);
                        found += 1;
                        has_poly |= object.kind.rsplit('.').next() == Some("PolyObject");
                        removable &= object.target.is_some() || object.can_remove_object;
                        if targets.len() == 1 {
                            let kind = object.kind.rsplit('.').next().unwrap_or(object.kind);
                            if kind != "Instance" && kind != "AudioClip" {
                                export = Some((object.key.to_opaque_id(), object.name.clone()));
                            }
                            let confirmation = match kind {
                                "PythonObject" => Some(
                                    "The Machine will use the Python source for score generation. Conversion drops the Process on Load setting and leaves the source unexecuted.",
                                ),
                                "External" => Some(
                                    "The Machine will use the command and input text for score generation. Conversion drops External command syntax settings and leaves the command unexecuted.",
                                ),
                                _ => None,
                            };
                            convert_machine = confirmation.map(|message| (id, message));
                        }
                    }
                }
            }
        }
        if found != unique.len() || !minimum.is_finite() || (has_clips && sound_layers) {
            return None;
        }
        let project = self.project.read(cx);
        let replacement = project.transport().and_then(|transport| {
            if has_clips {
                let donor = library_transfer::clip(cx)?;
                return (donor.is_audio()
                    && donor.document == transport.patch.document
                    && project
                        .history()?
                        .document()
                        .can_replace_track_audio(targets, &donor.xml))
                .then(|| library_transfer::generation(cx));
            }
            let clipboard = project.score_clipboard()?;
            (clipboard.entries.len() == 1
                && library_transfer::allows_score_clipboard(&transport.patch.document, cx)
                && project.history().is_some_and(|history| {
                    history
                        .document()
                        .can_replace_score_selection(targets, clipboard)
                }))
            .then(|| library_transfer::generation(cx))
        });
        Some(SelectionMenu {
            targets: targets.to_vec(),
            has_clips,
            has_poly,
            can_arrange: !(tracks && sound_layers),
            poly_layer: poly_layer.filter(|_| removable),
            minimum,
            removable,
            convert_machine,
            replacement,
            export,
        })
    }

    fn export_selection(
        &mut self,
        owner: &SelectionOwner,
        target: String,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !owner.matches(self, window, cx) {
            return;
        }
        let Some(history) = self.project.read(cx).history() else {
            return;
        };
        let document = history.document();
        let warn = |detail: &str, window: &mut Window, cx: &mut Context<Self>| {
            drop(window.prompt(
                PromptLevel::Warning,
                "Cannot export SoundObject",
                Some(detail),
                &["OK"],
                cx,
            ));
        };
        let xml = match document.placed_sound_object_xml(&target) {
            Ok(xml) => xml,
            Err(error) => return warn(&error.to_string(), window, cx),
        };
        // Keep the reader's field path and reason for invalid coordinates.
        // Only compare beat positions once the standalone file is valid.
        let resource = blue_data::project::read_resource_xml(
            &xml,
            &blue_data::project::ResourceSource {
                kind: blue_data::project::ResourceKind::SoundObject,
                origin: blue_data::project::ResourceOrigin::Disk,
                label: name.clone(),
                id_prefix: "export".into(),
            },
        );
        if resource.value.is_none() {
            let detail = resource
                .report
                .diagnostics
                .iter()
                .find(|d| d.issue.severity == "error")
                .map(|d| format!("{}: {}", d.issue.path, d.issue.message))
                .unwrap_or_else(|| "The standalone SoundObject cannot be read.".into());
            return warn(&detail, window, cx);
        }
        if let Err(error) = document.check_standalone_timing(&target) {
            return warn(&error.to_string(), window, cx);
        }
        let Some(prompt) = self
            .project
            .update(cx, |project, cx| project.begin_prompt(cx))
        else {
            return;
        };
        let directory = self
            .project
            .read(cx)
            .directory()
            .map(std::path::Path::to_path_buf)
            .or_else(std::env::home_dir)
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        drop(self.structure_popup.take());
        self.advance_structure_generation();
        let mut owner = owner.clone();
        owner.generation = self.structure_generation;
        let project = self.project.downgrade();
        let safe_name: String = name
            .trim()
            .chars()
            .map(|c| {
                if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
                    || c.is_control()
                {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let suggested = format!(
            "{}.xml",
            if safe_name.is_empty() {
                "SoundObject"
            } else {
                &safe_name
            }
        );
        let picker = crate::file_dialog::save_path(
            crate::file_dialog::specs::SOUND_OBJECT_EXPORT
                .request()
                .starting_folder(Some(directory))
                .suggested_name(Some(&suggested)),
            window,
            cx,
        );
        let executor = cx.background_executor().clone();
        cx.spawn(async move |source, cx| {
            let choice = picker.await;
            // Hold the project prompt lease through staging, so a competing
            // prompt cannot start and finish before publication.
            let prepared = match choice {
                Ok(Some(path)) => {
                    executor
                        .spawn(async move {
                            use std::io::Write;
                            crate::atomic_file::stage(&path, |file| file.write_all(xml.as_bytes()))
                                .map(|file| Some((file, path)))
                                .map_err(|error| error.to_string())
                        })
                        .await
                }
                Ok(None) => Ok(None),
                Err(error) => Err(error.to_string()),
            };
            let current = project
                .update(cx, |project, cx| project.finish_prompt(prompt, cx))
                .unwrap_or(false);
            if !current {
                executor.spawn(async move { drop(prepared) }).await;
                return;
            }
            let mut staged = Some(prepared);
            let _ = owner.scope.host.update(cx, |_, window, cx| {
                let _ = source.update(cx, |timeline, cx| {
                    if !owner.matches(timeline, window, cx) {
                        return;
                    }
                    let result = staged.take().unwrap().and_then(|file| match file {
                        None => Ok(()),
                        Some((file, path)) => file
                            .persist_noclobber(path)
                            .map(|_| ())
                            .map_err(|error| error.error.to_string()),
                    });
                    if let Err(error) = result {
                        drop(window.prompt(
                            PromptLevel::Warning,
                            "Cannot export SoundObject",
                            Some(&error),
                            &["OK"],
                            cx,
                        ));
                    }
                });
            });
            if let Some(stale) = staged {
                executor.spawn(async move { drop(stale) }).await;
            }
        })
        .detach();
    }

    fn confirm_machine_conversion(
        &mut self,
        owner: &SelectionOwner,
        target: String,
        message: &'static str,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !owner.matches(self, window, cx) {
            return;
        }
        drop(self.structure_popup.take());
        self.advance_structure_generation();
        let mut owner = owner.clone();
        owner.generation = self.structure_generation;
        let host = window.window_handle();
        cx.defer(move |cx| {
            _ = host.update(cx, |_, window, cx| {
                let Some(timeline) = owner.timeline.upgrade() else {
                    return;
                };
                if !owner.matches(timeline.read(cx), window, cx) {
                    return;
                }
                let response = window.prompt(
                    PromptLevel::Warning,
                    "Convert to Machine?",
                    Some(message),
                    &["Convert", "Cancel"],
                    cx,
                );
                window
                    .spawn(cx, async move |cx| {
                        if response.await == Ok(0) {
                            _ = cx.update(|window, cx| {
                                _ = owner.timeline.update(cx, |timeline, cx| {
                                    timeline.selection_choice(
                                        &owner,
                                        SelectionEdit::ConvertToMachine { target },
                                        window,
                                        cx,
                                    );
                                });
                            });
                        }
                    })
                    .detach();
            });
        });
        cx.notify();
    }

    fn selection_choice(
        &mut self,
        owner: &SelectionOwner,
        op: SelectionEdit,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !owner.matches(self, window, cx) {
            return;
        }
        if let Some(history) = self.project.read(cx).history() {
            let patch = history.document().selection_patch(op);
            self.advance_structure_generation();
            cx.emit(ProjectOperation::Selection(patch));
        }
    }

    fn begin_selection_shift(
        &mut self,
        owner: &SelectionOwner,
        targets: Vec<String>,
        minimum: f64,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !owner.matches(self, window, cx) {
            return;
        }
        // The menu's ordinary dismissal must not invalidate the dialog that
        // replaced it. Retire only our menu subscription; Kit closes the popup.
        drop(self.structure_popup.take());
        self.advance_structure_generation();
        let mut owner = owner.clone();
        owner.generation = self.structure_generation;
        let host = window.window_handle();
        cx.defer(move |cx| {
            _ = host.update(cx, |_, window, cx| {
                let Some(view) = owner.timeline.upgrade() else {
                    return;
                };
                let timeline = view.read(cx);
                if owner.matches(timeline, window, cx) {
                    window.focus(&timeline.surface_focus(), cx);
                    ShiftDraft::open(owner, targets, minimum, window, cx);
                }
            });
        });
        cx.notify();
    }
}

impl SelectionMenu {
    pub(super) fn items(
        self,
        menu: PopupMenu,
        timeline: &WeakEntity<Timeline>,
        scope: &StructureScope,
        generation: u64,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let Some(host) = timeline.upgrade() else {
            return menu;
        };
        let owner = SelectionOwner {
            editor_revision: host.read(cx).project.read(cx).editor_revision(),
            timeline: timeline.clone(),
            scope: scope.clone(),
            generation,
        };
        let mut menu = menu.separator();
        if let Some(layer) = self.poly_layer {
            menu = menu.item(owner.item(
                "Convert to PolyObject",
                "score-convert-polyobject",
                SelectionEdit::ConvertToPolyObject {
                    targets: self.targets.clone(),
                    layer,
                },
            ));
        }
        if let Some((target, message)) = self.convert_machine {
            let owner = owner.clone();
            menu = menu.item(
                crate::style::popup::identified("Convert to Machine", "score-convert-machine")
                    .on_click(move |_, window, cx| {
                        _ = owner.timeline.update(cx, |timeline, cx| {
                            timeline.confirm_machine_conversion(
                                &owner,
                                target.clone(),
                                message,
                                window,
                                cx,
                            );
                        });
                    }),
            );
        }
        if let Some(clipboard_generation) = self.replacement {
            menu = menu.item(clipboard_item(
                if self.has_clips {
                    "Replace with AudioClip in Buffer"
                } else {
                    "Replace with SoundObject in Buffer"
                },
                ScoreClipboardRequest::ReplaceWithBuffer {
                    generation: clipboard_generation,
                },
                self.targets.clone(),
                timeline.clone(),
                scope.clone(),
                generation,
            ));
        }
        if self.can_arrange && self.targets.len() > 1 {
            let transform = |op| SelectionEdit::Transform {
                targets: self.targets.clone(),
                transform: op,
            };
            menu = menu
                .item(owner.item(
                    "Follow the Leader",
                    "score-follow-leader",
                    transform(SelectionTransform::FollowTheLeader),
                ))
                .item(owner.item(
                    "Reverse",
                    "score-reverse",
                    transform(SelectionTransform::Reverse),
                ))
                .submenu("Align", window, cx, {
                    let owner = owner.clone();
                    let targets = self.targets.clone();
                    move |menu, _, _| {
                        [
                            (
                                "Align Left",
                                "score-align-left",
                                SelectionTransform::AlignLeft,
                            ),
                            (
                                "Align Center",
                                "score-align-center",
                                SelectionTransform::AlignCenter,
                            ),
                            (
                                "Align Right",
                                "score-align-right",
                                SelectionTransform::AlignRight,
                            ),
                        ]
                        .into_iter()
                        .fold(
                            menu,
                            |menu, (label, selector, transform)| {
                                menu.item(owner.item(
                                    label,
                                    selector,
                                    SelectionEdit::Transform {
                                        targets: targets.clone(),
                                        transform,
                                    },
                                ))
                            },
                        )
                    }
                });
        }

        if let Some((target, name)) = self.export.clone() {
            let owner = owner.clone();
            menu = menu.item(
                crate::style::popup::identified("Export…", "score-export").on_click(
                    move |_, window, cx| {
                        _ = owner.timeline.update(cx, |timeline, cx| {
                            timeline.export_selection(
                                &owner,
                                target.clone(),
                                name.clone(),
                                window,
                                cx,
                            )
                        });
                    },
                ),
            );
        }

        let objective = (!self.has_clips).then(|| {
            let owner = owner.clone();
            let targets = self.targets.clone();
            crate::style::popup::identified(
                "Set Subjective Time to Objective Time",
                "score-set-objective-duration",
            )
            .on_click(move |_, window, cx| {
                _ = owner.timeline.update(cx, |timeline, cx| {
                    timeline.set_objective_duration(
                        &owner,
                        targets.clone(),
                        self.has_poly,
                        window,
                        cx,
                    );
                });
            })
        });
        if self.can_arrange {
            menu = menu.item(
                crate::style::popup::identified("Shift…", "score-shift").on_click(
                    move |_, window, cx| {
                        _ = owner.timeline.update(cx, |timeline, cx| {
                            timeline.begin_selection_shift(
                                &owner,
                                self.targets.clone(),
                                self.minimum,
                                window,
                                cx,
                            );
                        });
                    },
                ),
            );
        }
        if let Some(item) = objective {
            menu = menu.item(item);
        }
        menu
    }
}

#[derive(Clone)]
struct SelectionOwner {
    editor_revision: u64,
    timeline: WeakEntity<Timeline>,
    scope: StructureScope,
    generation: u64,
}

impl SelectionOwner {
    fn matches(&self, timeline: &Timeline, window: &Window, cx: &App) -> bool {
        window.is_window_active()
            && timeline.structure_generation == self.generation
            && timeline.project.read(cx).editor_revision() == self.editor_revision
            && timeline.structure_current(&self.scope, window, cx)
            && !timeline.inline_draft_blocked(cx)
            && timeline
                .owner
                .upgrade()
                .is_some_and(|owner| !owner.read(cx).competing_project_draft(cx))
    }

    fn item(
        &self,
        label: &'static str,
        selector: &'static str,
        op: SelectionEdit,
    ) -> PopupMenuItem {
        let owner = self.clone();
        crate::style::popup::identified(label, selector).on_click(move |_, window, cx| {
            _ = owner.timeline.update(cx, |timeline, cx| {
                timeline.selection_choice(&owner, op.clone(), window, cx);
            });
        })
    }
}

struct ShiftDraft {
    owner: SelectionOwner,
    targets: Vec<String>,
    minimum: f64,
    input: Entity<InputState>,
    dialog: Option<DialogId>,
    error: Option<&'static str>,
    _input_events: Subscription,
}

impl ShiftDraft {
    fn open(
        owner: SelectionOwner,
        targets: Vec<String>,
        minimum: f64,
        window: &mut Window,
        cx: &mut App,
    ) {
        let form = cx.new(|cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx).default_value("0"));
            let input_events =
                cx.subscribe_in(&input, window, |form, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => form.finish(true, window, cx),
                    InputEvent::Change if form.error.take().is_some() => cx.notify(),
                    _ => {}
                });
            Self {
                owner,
                targets,
                minimum,
                input,
                dialog: None,
                error: None,
                _input_events: input_events,
            }
        });

        let content = form.clone();
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let confirm = content.downgrade();
            let cancel = confirm.clone();
            crate::style::dialog(dialog)
                .title("Shift Selected Objects")
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(320.)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.92))
                .overlay_closable(false)
                .close_button(false)
                .on_ok(move |_, window, cx| {
                    _ = confirm.update(cx, |form, cx| form.finish(true, window, cx));
                    false
                })
                .on_cancel(move |_, window, cx| {
                    _ = cancel.update(cx, |form, cx| form.finish(false, window, cx));
                    false
                })
                .child(content.clone())
        });
        form.update(cx, |form, cx| {
            form.dialog = Some(id);
            form.input.update(cx, |state, cx| {
                state.focus(window, cx);
                state.select_all(window, cx);
            });
        });
    }

    fn finish(&mut self, accept: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none() || self.input.read(cx).is_composing() {
            return;
        }
        let current = self
            .owner
            .timeline
            .upgrade()
            .is_some_and(|timeline| self.owner.matches(timeline.read(cx), window, cx));
        let edit = if accept && current {
            match parse_shift(self.input.read(cx).value().as_ref(), self.minimum) {
                Ok(beats) => Some(SelectionEdit::Transform {
                    targets: self.targets.clone(),
                    transform: SelectionTransform::Shift { beats },
                }),
                Err(message) => {
                    self.error = Some(message);
                    cx.notify();
                    return;
                }
            }
        } else {
            None
        };
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
        if let Some(edit) = edit {
            _ = self.owner.timeline.update(cx, |timeline, cx| {
                timeline.selection_choice(&self.owner, edit, window, cx);
            });
        }
    }
}

fn parse_shift(input: &str, minimum: f64) -> Result<f64, &'static str> {
    let amount = input
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or("Shift must be a valid number of beats.")?;
    if minimum + amount < 0. {
        return Err("Shift would move an object before beat 0.");
    }
    Ok(amount)
}

impl Render for ShiftDraft {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(unit(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(8.))
                    .child(div().flex_none().child("Shift by beats"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .debug_selector(|| "score-shift-beats".into())
                            .child(
                                Input::new(&self.input)
                                    .aria_label("Shift by beats")
                                    .blue_text(TextRole::Body),
                            ),
                    ),
            )
            .when_some(self.error, |dialog, error| {
                dialog.child(
                    div()
                        .debug_selector(|| "score-shift-error".into())
                        .text_color(rgb(palette::DANGER))
                        .child(error),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(unit(8.))
                    .child(
                        Button::new("score-shift-cancel")
                            .blue_label("Cancel")
                            .debug_selector(|| "score-shift-cancel".into())
                            .on_click(
                                cx.listener(|draft, _, window, cx| draft.finish(false, window, cx)),
                            ),
                    )
                    .child(
                        Button::new("score-shift-ok")
                            .primary()
                            .blue_label("OK")
                            .debug_selector(|| "score-shift-ok".into())
                            .on_click(
                                cx.listener(|draft, _, window, cx| draft.finish(true, window, cx)),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests;
