//! Explicit project repair. A dialog owns its scope, pending work and
//! replacements. The worker can observe authorized media but cannot edit.
use super::{Playback, Workbench, files};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::{
    audio_file_version::FileVersion,
    project::ProjectEditor,
    style::{palette, unit},
    window_content_id,
};
use blue_data::project::{AudioRepairReplacement, ProjectOperation};
use gpui_kit::{
    base::Disableable,
    component::{
        Sizable, Size, WindowExt,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        dialog::{DialogEntrance, DialogId},
        tooltip::Tooltip,
    },
    prelude::FluentBuilder,
    *,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[cfg(test)]
mod tests;

const STALE: &str = "The project changed. Reopen Missing Audio Assets to scan again.";
const PENDING_DRAFT: &str = "Apply or discard pending project edits before relinking audio.";

#[derive(Clone)]
struct Scope {
    shell: WeakEntity<Workbench>,
    editor: Entity<ProjectEditor>,
    window: AnyWindowHandle,
    root: EntityId,
    document: String,
    revision: u32,
    audio_root: PathBuf,
    project_file: PathBuf,
    cancelled: Arc<AtomicBool>,
}

impl Scope {
    fn current(&self, window: &Window, cx: &App) -> bool {
        if self.cancelled.load(Ordering::Acquire)
            || self.window != window.window_handle()
            || window_content_id(window, cx) != Some(self.root)
        {
            return false;
        }
        self.project_current(cx)
    }

    fn project_current(&self, cx: &App) -> bool {
        let Some(shell) = self.shell.upgrade() else {
            return false;
        };
        if shell.entity_id() != self.root {
            return false;
        }
        let shell = shell.read(cx);
        let editor = self.editor.read(cx);
        matches!(&shell.playback, Playback::Project(current) if *current == self.editor)
            && editor.path() == Some(self.project_file.as_path())
            && editor.track_audio_root() == Some(self.audio_root.as_path())
            && editor.transport().is_some_and(|transport| {
                transport.patch.document == self.document
                    && transport.patch.revision == self.revision
            })
    }

    fn options(&self) -> blue_host::Options {
        blue_host::Options {
            audio_root: Some(self.audio_root.clone()),
            cancelled: self.cancelled.clone(),
            ..Default::default()
        }
    }

    fn inspect(&self, path: &Path) -> Result<(blue_host::TrackAudioFile, FileVersion), String> {
        blue_host::select_track_audio_open(path, Some(&self.project_file), &self.options())
            .and_then(|(media, file)| Ok((media, FileVersion::new(file)?)))
            .map_err(|error| format!("Cannot use audio file. {error}"))
    }
}

struct Row {
    original: String,
    choice: Option<Choice>,
}

#[derive(Clone)]
struct Choice {
    native: PathBuf,
    version: Arc<FileVersion>,
    media: blue_host::TrackAudioFile,
}

struct Repair {
    scope: Scope,
    dialog: Option<DialogId>,
    rows: Vec<Row>,
    busy: bool,
    scanning: bool,
    message: Option<String>,
    _observe: Subscription,
}

impl Drop for Repair {
    fn drop(&mut self) {
        self.scope.cancelled.store(true, Ordering::Release);
    }
}

impl Workbench {
    fn missing_audio_scope(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<(Scope, Vec<String>)> {
        let Playback::Project(editor) = &self.playback else {
            return None;
        };
        let project = editor.read(cx);
        let (Some(project_file), Some(audio_root)) = (project.path(), project.track_audio_root())
        else {
            return None;
        };
        let (Some(history), Some(transport), Some(root)) = (
            project.history(),
            project.transport(),
            window_content_id(window, cx),
        ) else {
            return None;
        };
        let paths = history.document().repairable_audio_paths();
        let scope = Scope {
            shell: cx.weak_entity(),
            editor: editor.clone(),
            window: window.window_handle(),
            root,
            document: transport.patch.document.clone(),
            revision: transport.patch.revision,
            audio_root: audio_root.to_owned(),
            project_file: project_file.to_owned(),
            cancelled: Arc::default(),
        };
        Some((scope, paths))
    }

    fn open_missing_audio_dialog(
        &self,
        scope: Scope,
        initial: Option<Vec<String>>,
        paths: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let token = scope.cancelled.clone();
        let (rows, busy, scanning) = match initial {
            Some(found) => (
                found
                    .into_iter()
                    .map(|original| Row {
                        original,
                        choice: None,
                    })
                    .collect(),
                false,
                false,
            ),
            None => (Vec::new(), true, true),
        };
        let dialog = cx.new(|cx| Repair {
            _observe: cx.observe(&scope.editor, |repair: &mut Repair, _, cx| {
                if !repair.scope.project_current(cx) {
                    repair.scope.cancelled.store(true, Ordering::Release);
                    cx.notify();
                }
            }),
            scope,
            dialog: None,
            rows,
            busy,
            scanning,
            message: None,
        });
        let content = dialog.clone();
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let token = token.clone();
            let accept = content.downgrade();
            dialog
                .centered()
                .entrance(DialogEntrance::None)
                .w(window.viewport_size().width * 0.80)
                .p_0()
                .gap_0()
                .rounded(unit(8.))
                .bg(rgb(palette::DIALOG_BACKGROUND))
                .border_color(rgb(palette::DIALOG_DIVIDER))
                .close_button(false)
                .on_ok(move |_, window, cx| {
                    let _ = accept.update(cx, |repair, cx| repair.apply(window, cx));
                    false
                })
                .on_close(move |_, _, _| token.store(true, Ordering::Release))
                .child(content.clone())
        });
        dialog.update(cx, |repair, cx| {
            repair.dialog = Some(id);
            if repair.scanning {
                repair.scan(paths, cx);
            }
        });
    }

    pub(super) fn show_missing_audio(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) || !Self::owns_window(window, cx) {
            return;
        }
        let Playback::Project(editor) = &self.playback else {
            return;
        };
        let project = editor.read(cx);
        if project.path().is_none() || project.track_audio_root().is_none() {
            files::alert(
                "Open a saved editable project with local audio access to repair its audio references.",
                window,
                cx,
            );
            return;
        }
        self.cancel_missing_audio_discovery();
        let Some((scope, paths)) = self.missing_audio_scope(window, cx) else {
            return;
        };
        self.open_missing_audio_dialog(scope, None, paths, window, cx);
    }

    pub(super) fn discover_missing_audio(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_missing_audio_discovery();
        if !Self::owns_window(window, cx)
            || window.has_active_dialog(cx)
            || self.picking
            || self.project_has_modal(window, cx)
        {
            return;
        }
        let Some((scope, paths)) = self.missing_audio_scope(window, cx) else {
            return;
        };
        if paths.is_empty() {
            return;
        }
        let token = scope.cancelled.clone();
        self.missing_audio_discovery = Some(token.clone());
        let options = scope.options();
        let scan = cx
            .background_executor()
            .spawn(async move { blue_host::unresolved_audio_paths(&paths, &options) });
        cx.spawn(async move |_, cx| {
            let result = scan.await;
            let _ = scope.window.update(cx, |_, window, cx| {
                let Some(owner) = scope.shell.upgrade() else {
                    return;
                };
                let still_current = scope.current(window, cx);
                owner.update(cx, |shell, cx| {
                    if shell
                        .missing_audio_discovery
                        .as_ref()
                        .is_some_and(|current| Arc::ptr_eq(current, &token))
                    {
                        shell.missing_audio_discovery = None;
                    }
                    if !still_current
                        || window.has_active_dialog(cx)
                        || shell.picking
                        || shell.project_has_modal(window, cx)
                    {
                        return;
                    }
                    if let Ok(rows) = result
                        && !rows.is_empty()
                    {
                        let dialog_scope = Scope {
                            cancelled: Arc::default(),
                            ..scope.clone()
                        };
                        shell.open_missing_audio_dialog(
                            dialog_scope,
                            Some(rows),
                            Vec::new(),
                            window,
                            cx,
                        );
                    }
                });
            });
        })
        .detach();
    }
}

impl Repair {
    fn scan(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        let options = self.scope.options();
        let window = self.scope.window;
        let scan = cx
            .background_executor()
            .spawn(async move { blue_host::unresolved_audio_paths(&paths, &options) });
        cx.spawn(async move |view, cx| {
            let result = scan.await;
            let _ = window.update(cx, |_, window, cx| {
                let _ = view.update(cx, |repair, cx| {
                    repair.scanning = false;
                    if !repair.finish_job(window, cx) {
                        return;
                    }
                    match result {
                        Ok(rows) => {
                            repair.rows = rows
                                .into_iter()
                                .map(|original| Row {
                                    original,
                                    choice: None,
                                })
                                .collect();
                        }
                        Err(error) => repair.message = Some(error),
                    }
                });
            });
        })
        .detach();
    }

    fn finish_job(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        self.busy = false;
        cx.notify();
        if !self.scope.current(window, cx) {
            self.message = Some(STALE.into());
            return false;
        }
        true
    }

    fn browse(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || index >= self.rows.len() {
            return;
        }
        if !self.scope.current(window, cx) {
            self.message = Some(STALE.into());
            cx.notify();
            return;
        }
        self.message = None;
        self.busy = true;
        cx.notify();
        let project_folder = self
            .scope
            .project_file
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .map(Path::to_path_buf);
        let starting_folder = self.rows[index]
            .choice
            .as_ref()
            .map(|choice| choice.native.clone());
        let pick = crate::file_dialog::open_paths(
            crate::file_dialog::specs::MISSING_AUDIO_REPLACE
                .request()
                .starting_folder(starting_folder)
                .project_folder(project_folder),
            window,
            cx,
        );
        let scope = self.scope.clone();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |view, cx| {
            let result = match pick.await {
                Ok(Some(mut paths))
                    if paths.len() == 1
                        && scope
                            .window
                            .update(cx, |_, window, cx| scope.current(window, cx))
                            .unwrap_or(false) =>
                {
                    let native = paths.remove(0);
                    let probe = scope.clone();
                    executor
                        .spawn(async move {
                            let (media, version) = probe.inspect(&native)?;
                            Ok(Some(Choice {
                                native,
                                media,
                                version: Arc::new(version),
                            }))
                        })
                        .await
                }
                Ok(_) => Ok(None),
                Err(error) => Err(error.to_string()),
            };
            let _ = scope.window.update(cx, |_, window, cx| {
                let _ = view.update(cx, |repair, cx| {
                    if repair.finish_job(window, cx) {
                        match result {
                            Ok(Some(choice)) => repair.rows[index].choice = Some(choice),
                            Ok(None) => {}
                            Err(error) => repair.message = Some(error),
                        }
                    }
                });
            });
        })
        .detach();
    }

    fn apply(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.busy || !self.scope.current(window, cx) {
            if !self.busy {
                self.message = Some(STALE.into());
                cx.notify();
            }
            return;
        }
        let choices: Vec<_> = self
            .rows
            .iter()
            .filter_map(|row| Some((row.original.clone(), row.choice.clone()?)))
            .collect();
        if choices.is_empty() {
            self.close(window, cx);
            return;
        }
        let scope = self.scope.clone();
        let probe = scope.clone();
        self.message = None;
        self.busy = true;
        cx.notify();
        let validate = cx.background_executor().spawn(async move {
            let originals: Vec<_> = choices.iter().map(|(path, _)| path.clone()).collect();
            let unresolved = blue_host::unresolved_audio_paths(&originals, &probe.options())?;
            if unresolved != originals {
                return Err(
                    "A source became available. Reopen Missing Audio Assets to scan again.".into(),
                );
            }
            choices
                .into_iter()
                .map(|(original_path, choice)| {
                    let (current, version) = probe.inspect(&choice.native)?;
                    if current != choice.media || !choice.version.matches(&version) {
                        return Err("A replacement changed. Browse for it again.".into());
                    }
                    Ok(AudioRepairReplacement {
                        original_path,
                        replacement_path: current.path,
                        channels: current.channels,
                        duration_seconds: current.duration_seconds,
                    })
                })
                .collect::<Result<Vec<_>, String>>()
        });
        cx.spawn(async move |view, cx| {
            let result = validate.await;
            let _ = scope.window.update(cx, |_, window, cx| {
                let _ = view.update(cx, |repair, cx| {
                    if repair.finish_job(window, cx) {
                        match result {
                            Ok(replacements) => repair.publish(replacements, window, cx),
                            Err(error) => repair.message = Some(error),
                        }
                    }
                });
            });
        })
        .detach();
    }

    fn publish(
        &mut self,
        replacements: Vec<AudioRepairReplacement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(owner) = self.scope.shell.upgrade() else {
            return;
        };
        let shell = owner.read(cx);
        let editor = self.scope.editor.read(cx);
        if shell.picking
            || shell.competing_project_draft(cx)
            || shell.timeline_renaming(cx)
            || !editor.can_set_range(cx)
        {
            self.message = Some(PENDING_DRAFT.into());
            return;
        }
        let Some(history) = editor.history() else {
            return;
        };
        let patch = history.document().audio_repair_patch(replacements);
        if owner.update(cx, |owner, cx| {
            owner.apply_project_command(ProjectOperation::AudioRepair(patch).into(), window, cx)
        }) {
            self.close(window, cx);
        } else {
            let error = &self.scope.editor.read(cx).message;
            self.message = Some(if error.is_empty() {
                "No audio references were changed.".into()
            } else {
                error.clone()
            });
        }
    }

    fn close(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.scope.cancelled.store(true, Ordering::Release);
        if let Some(id) = self.dialog.take() {
            let window = window.window_handle();
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, cx| window.close_dialog_by_id(id, cx));
            });
        }
    }
}

impl Render for Repair {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.scope.current(window, cx);
        let list_height = crate::window_frame::dialog_height(
            unit(300.)
                .to_pixels(window.rem_size())
                .min(window.viewport_size().height * 0.44),
            unit(220.),
            window,
        );
        let column = || div().flex_1().min_w_0().px(unit(8.));
        let cell = |index, id: &'static str, value: SharedString| {
            column()
                .id((id, index))
                .whitespace_normal()
                .overflow_hidden()
                .child(value.clone())
                .tooltip(move |window, cx| Tooltip::new(value.clone()).build(window, cx))
        };
        let frame = || {
            div()
                .flex()
                .w_full()
                .py(unit(8.))
                .border_b_1()
                .border_color(rgb(palette::DIALOG_DIVIDER))
        };
        let actions = || {
            div()
                .flex()
                .w(unit(148.))
                .flex_shrink_0()
                .justify_end()
                .px(unit(8.))
                .gap(unit(4.))
        };
        let rows = div()
            .flex()
            .flex_col()
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::FOREGROUND))
            .child(
                frame()
                    .text_color(rgb(palette::MUTED))
                    .font_weight(FontWeight::MEDIUM)
                    .child(column().child("Original File"))
                    .child(column().child("New File"))
                    .child(actions()),
            )
            .children(self.rows.iter().enumerate().map(|(index, row)| {
                let replacement = row.choice.as_ref().map_or("—", |c| c.media.path.as_str());
                frame()
                    .child(cell(index, "original", row.original.clone().into()))
                    .child(cell(index, "replacement", replacement.to_owned().into()))
                    .child(
                        actions()
                            .child(
                                Button::new(("missing-audio-browse", index))
                                    .outline()
                                    .debug_selector(move || format!("missing-audio-browse-{index}"))
                                    .with_size(Size::Small)
                                    .blue_label("Browse")
                                    .disabled(self.busy || !current)
                                    .on_click(cx.listener(move |repair, _, w, cx| {
                                        repair.browse(index, w, cx)
                                    })),
                            )
                            .when(row.choice.is_some(), |buttons| {
                                buttons.child(
                                    Button::new(("missing-audio-clear", index))
                                        .outline()
                                        .with_size(Size::Small)
                                        .blue_label("Clear")
                                        .disabled(self.busy || !current)
                                        .on_click(cx.listener(move |repair, _, _, cx| {
                                            repair.rows[index].choice = None;
                                            repair.message = None;
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
            }));
        let status = if !current {
            Some(STALE)
        } else if self.scanning {
            Some("Checking project audio references…")
        } else if let Some(message) = self.message.as_deref() {
            Some(message)
        } else if self.rows.is_empty() {
            Some("No unresolved audio files.")
        } else {
            None
        };
        div()
            .debug_selector(|| "missing-audio-assets".into())
            .flex()
            .flex_col()
            .text_color(rgb(palette::EMPHASIS))
            .child(
                div()
                    .blue_text(TextRole::Title2)
                    .font_weight(FontWeight::BOLD)
                    .px(unit(16.))
                    .py(unit(12.))
                    .border_b_1()
                    .border_color(rgb(palette::DIALOG_DIVIDER))
                    .child("Locate Missing Audio Files"),
            )
            .when_some(status.map(str::to_owned), |column, status| {
                column.child(
                    div()
                        .blue_text(TextRole::Body)
                        .px(unit(16.))
                        .py(unit(10.))
                        .child(status),
                )
            })
            .when(!self.rows.is_empty(), |column| {
                column.child(
                    div()
                        .id("missing-audio-scroll")
                        .bg(rgb(palette::LIST_BACKGROUND))
                        .px(unit(16.))
                        .py(unit(12.))
                        .max_h(list_height)
                        .overflow_y_scroll()
                        .child(rows),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .border_t_1()
                    .border_color(rgb(palette::DIALOG_DIVIDER))
                    .px(unit(16.))
                    .py(unit(12.))
                    .gap(unit(8.))
                    .child(
                        Button::new("missing-audio-close")
                            .outline()
                            .debug_selector(|| "missing-audio-close".into())
                            .blue_label("Cancel")
                            .on_click(
                                cx.listener(|repair, _, window, cx| repair.close(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("missing-audio-apply")
                            .custom(
                                ButtonCustomVariant::new(cx)
                                    .foreground(rgb(palette::ON_PRIMARY).into())
                                    .hover(rgb(palette::PRIMARY_HOVER).into())
                                    .active(rgb(palette::PRIMARY_HOVER).into()),
                            )
                            .bg(rgb(palette::PRIMARY))
                            .debug_selector(|| "missing-audio-apply".into())
                            .blue_label("OK")
                            .disabled(self.busy || !current)
                            .on_click(
                                cx.listener(|repair, _, window, cx| repair.apply(window, cx)),
                            ),
                    ),
            )
    }
}
