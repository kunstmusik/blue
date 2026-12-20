//! Workbench coordinates the two UDO buffers with the owning project's history.
use super::{
    EditOwner, Pane, PanelKey, Playback, ProjectOperation, Workbench, files,
    opcodes::{OpcodeEvent, OpcodePanel},
};
use gpui_kit::{component::dock::PanelId, *};

pub(super) const PENDING: &str =
    "Finish the UDO edit or press Escape in its editor before applying another change.";

impl Workbench {
    pub(super) fn bind_opcodes(
        view: &Entity<OpcodePanel>,
        pane: &Entity<Pane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 2] {
        let panel = PanelId::from(pane.entity_id());
        let mut pending = false;
        [
            Self::subscribe_panel(view, panel, cx, move |owner, view, event, window, cx| {
                let OpcodeEvent::Select { id, from } = event else {
                    return;
                };
                if owner.opcodes.as_ref() == Some(view)
                    && owner.active_panel(panel, cx)
                    && view.read(cx).accepts_selection(id, from, window, cx)
                    && owner.settle_opcodes(window, cx)
                    && owner.active_panel(panel, cx)
                    && owner.panel_window(panel, cx) == window.window_handle()
                {
                    view.update(cx, |view, cx| view.select(id, window, cx));
                }
            }),
            Self::subscribe_main(cx, view, window, move |owner, view, event, window, cx| {
                if !matches!(event, OpcodeEvent::Changed) || owner.opcodes.as_ref() != Some(view) {
                    return;
                }
                let next = owner.opcode_draft(cx);
                if pending != next {
                    pending = next;
                    owner.update_edited(window, cx);
                    cx.notify();
                }
            }),
        ]
    }

    pub(super) fn opcode_draft(&self, cx: &App) -> bool {
        self.opcodes
            .as_ref()
            .is_some_and(|view| view.read(cx).dirty(cx))
    }

    pub(super) fn sync_opcodes(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = &self.opcodes {
            self.in_view_window(PanelKey::Opcodes, window, cx, |window, cx| {
                view.update(cx, |view, cx| view.refresh(window, cx));
            });
        }
    }

    pub(super) fn cancel_opcodes(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(view) = &self.opcodes else {
            return false;
        };
        if view.read(cx).composing(cx) {
            return false;
        }
        self.in_view_window(PanelKey::Opcodes, window, cx, |window, cx| {
            view.update(cx, |view, cx| view.cancel(window, cx))
        })
        .unwrap_or(false)
    }

    pub(super) fn settle_opcodes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(view) = self.opcodes.clone().filter(|_| self.opcode_draft(cx)) else {
            return true;
        };
        let Playback::Project(project) = &self.playback else {
            return false;
        };
        if !self.owns_project_window(window, cx) {
            return false;
        }
        if !project.read(cx).can_set_range(cx) {
            files::alert(
                "Finish the pending project edit or prompt before applying UDO text.",
                window,
                cx,
            );
            return false;
        }
        let patch = match view.read(cx).prepare_draft(cx) {
            Ok(Some(patch)) => patch,
            Ok(None) => return true,
            Err(reason) => {
                files::alert(reason, window, cx);
                return false;
            }
        };
        let Some(pane) = self.pane_for(PanelKey::Opcodes, cx) else {
            return false;
        };
        let panel = pane.entity_id().into();
        if !self.run_prepared_project_command(
            ProjectOperation::ProjectOpcode(patch.clone()).into(),
            EditOwner::Opcode,
            window,
            cx,
        ) {
            return false;
        }
        self.in_panel_window(panel, window, cx, |window, cx| {
            view.update(cx, |view, cx| view.finish(&patch, window, cx));
        })
        .is_some()
    }
}
