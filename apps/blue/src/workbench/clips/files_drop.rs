//! A recording released on a bin becomes its one-shot AudioClip, replacing
//! what the bin held as one undoable edit.
use super::*;
use crate::style::palette;
use crate::workbench::{file_drop, file_manager::FileDrag, timeline::audio::import::ImportGrant};
use blue_data::project::ClipsEdit;
use std::path::PathBuf;

const RECORDING: &[&str] = &["wav"];

fn outline(style: StyleRefinement, dragged: &[PathBuf]) -> StyleRefinement {
    if file_drop::offers(dragged, RECORDING) {
        style.border_2().border_color(rgb(palette::FOCUS))
    } else {
        style
    }
}

impl Clips {
    pub(super) fn file_bin<E: InteractiveElement>(
        &self,
        element: E,
        scope: Scope,
        slot: ClipsSlot,
        cx: &Context<Self>,
    ) -> E {
        file_drop::on_files_at(
            element,
            cx,
            |this: &mut Self, paths, window, _| {
                let token = file_drop::offers(paths, RECORDING)
                    .then(|| this.import.begin(window.window_handle()));
                ((), token)
            },
            move |this, dragged, target, window, cx| {
                this.drop_recording(&scope, slot.clone(), dragged, target, window, cx)
            },
        )
        .drag_over::<FileDrag>(|style, drag, _, _| {
            outline(style, std::slice::from_ref(&drag.0.path))
        })
        .drag_over::<ExternalPaths>(|style, dropped, _, _| outline(style, dropped.paths()))
    }

    /// Whether a drop may still edit, saying why not while its document shows.
    fn accept_drop(&self, scope: &Scope, window: &mut Window, cx: &mut App) -> bool {
        let project = self.project.read(cx);
        let Some(transport) = project.transport() else {
            return false;
        };
        let Some(owner) = self.owner.upgrade() else {
            return false;
        };
        if scope.window != window.window_handle()
            || crate::window_content_id(window, cx) != Some(scope.root)
            || !self.owns_frame(window, cx)
            || transport.patch.document != scope.document
        {
            return false;
        }
        let owner = owner.read(cx);
        let message = if transport.patch.revision != scope.revision {
            file_drop::CHANGED
        } else if !project.can_set_range(cx) || owner.picking || owner.competing_project_draft(cx) {
            file_drop::PENDING
        } else {
            return true;
        };
        file_drop::refuse(message, window, cx);
        false
    }

    fn drop_recording(
        &mut self,
        scope: &Scope,
        slot: ClipsSlot,
        dragged: Vec<PathBuf>,
        ((), token): file_drop::DropTarget<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.accept_drop(scope, window, cx) {
            return;
        }
        let Some(path) = file_drop::one_file(dragged, window, cx) else {
            return;
        };
        let Some(token) = token.filter(|_| file_drop::has_extension(&path, RECORDING)) else {
            return files::alert("Drop a WAV recording on a bin.", window, cx);
        };
        let Some(grant) = ImportGrant::capture(self.project.read(cx)) else {
            return files::alert(
                "Open the project with access to its audio folder before adding a recording.",
                window,
                cx,
            );
        };
        let expected = self.expected(&slot);
        let worker = cx.background_executor().clone();
        let mut scope = scope.clone();
        cx.spawn_in(window, async move |view, cx| {
            let load = grant.clone();
            let cancelled = token.clone();
            let result = worker
                .spawn(async move { load.load(&path, cancelled) })
                .await;
            let _ = view.update_in(cx, |view, window, cx| {
                if token.load(std::sync::atomic::Ordering::Acquire) {
                    return;
                }
                if !view.accept_drop(&scope, window, cx) {
                    return;
                }
                if !grant.current(view.project.read(cx)) {
                    return file_drop::refuse(file_drop::CHANGED, window, cx);
                }
                // A question answered during the copy changed nothing.
                scope.prompt = view.project.read(cx).prompt_epoch();
                let adopted = result.and_then(|media| {
                    media
                        .adopt(|media, name| {
                            view.act(
                                &scope,
                                Action::Edit(ClipsEdit::CreateAudioClip {
                                    slot,
                                    expected,
                                    name,
                                    path: media.path,
                                    channels: media.channels,
                                    duration_seconds: media.duration_seconds,
                                }),
                                window,
                                cx,
                            )
                        })
                        .map_err(|error| error.to_string())
                });
                if let Err(error) = adopted {
                    files::alert(&format!("Cannot use audio file. {error}"), window, cx);
                }
            });
        })
        .detach();
    }
}
