//! A close, Quit pass or Revert lends its continuation to exactly one
//! owner. Dropping it on cancellation or failure also releases the Quit lease.
use super::{Item, Origin, Workbench};
use crate::workbench::{Playback, files::alert};
use gpui_kit::*;

type Continue = Box<dyn FnOnce(&mut Workbench, &mut Window, &mut Context<Workbench>)>;

impl Item {
    fn dirty_count(&self, cx: &App) -> usize {
        self.parked.len() + usize::from(self.dirty(cx))
    }

    fn discard_drafts(&mut self, cx: &mut Context<Self>) {
        self.parked.clear();
        // A rejected revision or a parked draft may have an obsolete
        // baseline. Never present it as saved if project close is cancelled.
        if self.dirty(cx) || self.has_library_conflict() {
            self.notice = None;
            self.clear(cx);
            return;
        }
        cx.notify();
    }
}

impl Workbench {
    fn reveal_failed_editor(&self, window: &mut Window, cx: &mut App) {
        if let Some(panels) = self.library_panels()
            && !self.reveal_floating(panels.item_id, true, cx)
        {
            self.show_panel(panels.item_id, window, cx);
        }
    }

    // A project prompt suspends inspector bindings. Refuse before taking
    // that lease so even an invalid local draft stays in its original input.
    pub(super) fn library_fields_ready(&self, window: &mut Window, cx: &mut App) -> bool {
        if self.competing_project_draft(cx)
            || self.timeline_renaming(cx)
            || self.project_code_composing(cx)
            || self.arrangement_editing(cx)
            || self.effect_editing(cx)
        {
            alert(
                "Finish the pending project field or press Escape in that field before resolving library edits.",
                window,
                cx,
            );
            return false;
        }
        true
    }

    fn library_transition_ready(&self, window: &mut Window, cx: &Context<Self>) -> bool {
        !self.retired
            && !self.picking
            && Self::owns_window(window, cx)
            && !self.frame_prompt_active(cx)
            && !self.library_composing(cx)
            && self.library_panels().is_some_and(|p| !p.item.read(cx).busy)
    }

    pub(in crate::workbench) fn resolve_library_drafts(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        resume: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.close_prompt_busy(window, cx) || self.project_has_modal(window, cx) {
            return;
        }
        if !self.library_transition_ready(window, cx) {
            alert(
                "Finish the pending library operation or text input first.",
                window,
                cx,
            );
            return;
        }
        if !self.library_fields_ready(window, cx) {
            return;
        }
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let Some(panels) = self.library_panels() else {
            return;
        };
        let item = panels.item.clone();
        let host = self.panel_window(panels.item_id, cx);
        let editor = item.read(cx);
        let count = editor.dirty_count(cx);
        if count == 0 {
            return;
        }
        // Parked values are immutable until another mount changes the request.
        let request = editor.request;
        let origin = editor.content.as_ref().map(|c| c.origin.clone());
        let values = editor.draft.as_ref().map(|d| d.values(cx));
        let project = project.clone();
        let Some(snapshot) = project.update(cx, |p, cx| p.begin_prompt(cx)) else {
            return;
        };
        self.picking = true;
        let subject = if count == 1 {
            "Library editor has"
        } else {
            "Library editors have"
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("{count} {subject} unsaved changes."),
            Some("Save all drafts, discard them, or cancel this operation. Shared project definitions will still need a project save."),
            &["Cancel", "Discard", "Save All"],
            cx,
        );
        cx.spawn_in(window, async move |owner, cx| {
            let answer = answer.await;
            let current = project.update(cx, |p, cx| p.finish_prompt(snapshot, cx));
            Self::finish_file_prompt(owner, cx, |shell, window, cx| {
                if !current
                    || !matches!(answer, Ok(1 | 2))
                    || !shell.library_transition_ready(window, cx)
                    || shell.close_prompt_busy(window, cx)
                    || shell.project_has_modal(window, cx)
                    || !shell.library_fields_ready(window, cx)
                    || !matches!(&shell.playback, Playback::Project(active) if active == &project)
                {
                    return;
                }
                let Some(panels) = shell.library_panels() else {
                    return;
                };
                let editor = item.read(cx);
                if panels.item != item
                    || shell.panel_window(panels.item_id, cx) != host
                    || editor.request != request
                    || editor.dirty_count(cx) != count
                    || editor.content.as_ref().map(|c| &c.origin) != origin.as_ref()
                    || editor.draft.as_ref().map(|d| d.values(cx)) != values
                {
                    return;
                }
                if matches!(answer, Ok(1)) {
                    item.update(cx, |item, cx| item.discard_drafts(cx));
                    if !shell.library_pending(cx) {
                        resume(shell, window, cx);
                    }
                } else {
                    shell.save_library_drafts(window, cx, Box::new(resume));
                }
            });
        })
        .detach();
    }

    fn save_library_drafts(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        resume: Continue,
    ) {
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.clone();
        let Some(panels) = self.library_panels() else {
            return;
        };
        let panel = panels.item_id;
        let item = panels.item.clone();
        while self.library_pending(cx) {
            if !self.library_transition_ready(window, cx)
                || self.project_has_modal(window, cx)
                || self.close_prompt_busy(window, cx)
                || !self.library_fields_ready(window, cx)
            {
                return;
            }
            if !item.read(cx).dirty(cx) {
                self.in_panel_window(panel, window, cx, |window, cx| {
                    item.update(cx, |item, cx| {
                        item.next_draft(window, cx);
                        // An earlier definition save may have advanced the
                        // document. Only rebase an identical baseline.
                        item.follow_definition(&project, window, cx);
                    });
                });
            }
            let editor = item.read(cx);
            if !editor.dirty(cx) || editor.has_library_conflict() {
                self.reveal_failed_editor(window, cx);
                return;
            }
            if matches!(
                editor.content.as_ref().map(|c| &c.origin),
                Some(Origin::Project { .. })
            ) {
                if let Some(event) =
                    item.update(cx, |editor, cx| editor.prepare_definition(false, cx))
                {
                    self.save_definition(&item, &event, window, cx);
                }
                if item.read(cx).dirty(cx) {
                    self.reveal_failed_editor(window, cx);
                    return;
                }
                continue;
            }
            let Some(snapshot) = project.update(cx, |p, cx| p.begin_prompt(cx)) else {
                return;
            };
            let host = self.panel_window(panel, cx);
            let Some(task) = self
                .in_panel_window(panel, window, cx, |window, cx| {
                    item.update(cx, |item, cx| {
                        item.remount(window, cx);
                        item.start_publish(false, window, cx)
                    })
                })
                .flatten()
            else {
                project.update(cx, |p, cx| p.finish_prompt(snapshot, cx));
                self.reveal_failed_editor(window, cx);
                return;
            };
            self.picking = true;
            cx.spawn_in(window, async move |owner, cx| {
                let acknowledged = task.await;
                let current = project.update(cx, |p, cx| p.finish_prompt(snapshot, cx));
                Self::finish_file_prompt(owner, cx, |shell, window, cx| {
                    if !current || !shell.library_transition_ready(window, cx)
                        || !matches!(&shell.playback, Playback::Project(active) if active == &project)
                        || shell.library_panels().is_none_or(|p| p.item != item)
                        || shell.panel_window(panel, cx) != host
                    {
                        return;
                    }
                    if acknowledged != Some(item.read(cx).request) || item.read(cx).dirty(cx) {
                        shell.reveal_failed_editor(window, cx);
                        return;
                    }
                    shell.save_library_drafts(window, cx, resume);
                });
            }).detach();
            return;
        }
        resume(self, window, cx);
    }
}
