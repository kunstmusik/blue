//! The Orchestra view captures row identity. Workbench serializes publication
//! with other drafts, history, playback and native-window actions.
use super::orchestra::{BeginField, FinishField};
use super::{Orchestra, PanelKey, Playback, ProjectOperation, Workbench, files};
use gpui_kit::{component::dock::PanelId, *};

impl Workbench {
    pub(super) fn bind_arrangement(
        view: &Entity<Orchestra>,
        panel: PanelId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 5] {
        let mut dirty = false;
        let surface = view.read(cx).surface.clone();
        [
            Self::subscribe_main(
                cx,
                &surface,
                window,
                move |owner, _, cut: &super::bsb::CutSelection, window, cx| {
                    if owner.active_panel(panel, cx)
                        && owner.ready_for_arrangement(window, cx)
                        && owner.settle_timeline_edits(window, cx)
                        && owner.apply_project_command(cut.0.clone().into(), window, cx)
                    {
                        cut.publish(cx);
                    }
                },
            ),
            Self::subscribe_panel(
                view,
                panel,
                cx,
                move |owner, view, request: &BeginField, window, cx| {
                    if owner.active_panel(panel, cx)
                        && owner.ready_for_arrangement(window, cx)
                        && owner.settle_timeline_edits(window, cx)
                        && owner.active_panel(panel, cx)
                    {
                        view.update(cx, |v, cx| v.begin_field(request.0, &request.1, window, cx));
                    }
                },
            ),
            Self::subscribe_main(
                cx,
                view,
                window,
                |owner, view, request: &FinishField, window, cx| {
                    if view.read(cx).current_field() == Some(request.0)
                        || view.read(cx).surface.read(cx).field_id() == Some(request.0)
                    {
                        owner.settle_arrangement(window, cx);
                    }
                },
            ),
            Self::subscribe_main(
                cx,
                view,
                window,
                move |owner, _, op: &ProjectOperation, window, cx| {
                    if owner.active_panel(panel, cx)
                        && owner.ready_for_arrangement(window, cx)
                        && owner.settle_timeline_edits(window, cx)
                    {
                        // A simultaneous rename may have advanced the revision.
                        // Publish only the operation the user actually invoked.
                        owner.project_command(op.clone().into(), window, cx);
                    }
                },
            ),
            Self::observe_main(cx, view, window, move |owner, view, window, cx| {
                let next = view.read(cx).field_dirty(cx);
                if dirty != next {
                    dirty = next;
                    owner.update_edited(window, cx);
                    cx.notify();
                }
            }),
        ]
    }

    pub(super) fn ready_for_arrangement(&self, window: &mut Window, cx: &mut App) -> bool {
        let Playback::Project(project) = &self.playback else {
            return false;
        };
        let p = project.read(cx);
        if !p.prompt_active() && p.pending(cx) {
            files::alert(
                if self.arrangement_dirty(cx) {
                    "Two edits are pending. Click the edited instrument field and press Escape to cancel that edit. To keep the instrument edit and discard pending project text, choose Edit → Discard Draft."
                } else {
                    "Apply or discard pending project edits first."
                },
                window,
                cx,
            );
            return false;
        }
        if !p.prompt_active()
            && self.arrangement_dirty(cx)
            && (self.property_draft(cx)
                || self.score_editor_draft(cx)
                || self.timeline_renaming(cx))
        {
            files::alert(
                "A score field and an instrument field are both being edited. Press Escape in the field you want to cancel before applying the other.",
                window,
                cx,
            );
            return false;
        }
        p.can_set_range(cx)
    }

    pub(super) fn orchestra_layout_changed(&self, cx: &mut App) {
        if let Some(view) = &self.orchestra
            && let Some(pane) = self.pane_for(PanelKey::Orchestra, cx)
        {
            let id = pane.entity_id().into();
            let host = self.active_panel(id, cx).then(|| self.panel_window(id, cx));
            view.read(cx)
                .surface
                .clone()
                .update(cx, |s, cx| s.dock_changed(host, cx));
        }
    }

    pub(super) fn arrangement_dirty(&self, cx: &App) -> bool {
        self.orchestra
            .as_ref()
            .is_some_and(|v| v.read(cx).field_dirty(cx))
    }

    pub(super) fn arrangement_editing(&self, cx: &App) -> bool {
        self.orchestra.as_ref().is_some_and(|v| {
            v.read(cx).current_field().is_some() || v.read(cx).surface.read(cx).has_field()
        })
    }

    // Enter, blur and a synchronous Save can all arrive for the same input.
    // Take its captured patch only once, before any resulting focus changes.
    pub(super) fn settle_arrangement(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(view) = self.orchestra.as_ref().cloned() else {
            return true;
        };
        let surface = view.read(cx).surface.clone();
        if view.read(cx).current_field().is_none() && !surface.read(cx).has_field() {
            return true;
        }
        if view.read(cx).field_composing(cx) {
            return false;
        }
        if view.read(cx).field_dirty(cx) && self.mixer_editing(cx) {
            files::alert(
                "Finish the pending Mixer field or press Escape in that field first.",
                window,
                cx,
            );
            return false;
        }
        if view.read(cx).field_dirty(cx) && self.effect_dirty(cx) {
            files::alert(
                "Finish the pending effect field or press Escape in that field first.",
                window,
                cx,
            );
            return false;
        }
        if view.read(cx).field_dirty(cx) && !self.ready_for_arrangement(window, cx) {
            return false;
        }
        let Some(pane) = self.pane_for(PanelKey::Orchestra, cx) else {
            return false;
        };
        let id = pane.entity_id().into();
        let active = self.active_panel(id, cx);
        if let Some(id_field) = surface.read(cx).field_id() {
            let Some(result) = self.in_panel_window(id, window, cx, |window, cx| {
                surface.update(cx, |s, cx| s.prepare_field(window, cx))
            }) else {
                return false;
            };
            match result {
                Ok(Some(op)) => {
                    if !self.run_project_command(op.into(), window, cx) {
                        return false;
                    }
                }
                Ok(None) => {}
                Err(message) => {
                    files::alert(message, window, cx);
                    return false;
                }
            }
            // Validation can reject even well-formed text after expanding
            // always-on code. Only release the input after acceptance.
            self.in_panel_window(id, window, cx, |window, cx| {
                if surface.read(cx).field_id() == Some(id_field) {
                    let focused = surface.read(cx).field_focused(window, cx);
                    surface.update(cx, |s, cx| s.cancel_field(cx));
                    if focused && active {
                        window.focus(&pane.focus_handle(cx), cx);
                    }
                }
            });
            return true;
        }
        let Some(operation) = self.in_panel_window(id, window, cx, |window, cx| {
            let focused = view.read(cx).field_focused(window, cx);
            let op = view.update(cx, |v, cx| v.take_field(cx));
            if focused && active {
                window.focus(&pane.focus_handle(cx), cx);
            }
            op
        }) else {
            return false;
        };
        operation.is_none_or(|op| self.run_project_command(op.into(), window, cx))
    }
}
