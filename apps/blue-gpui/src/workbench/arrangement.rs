//! The Orchestra view captures row identity. Workbench serializes publication
//! with other drafts, history, playback and native-window actions.
use super::orchestra::{BeginField, CutInstrument, FinishField};
use super::{
    EditOwner, Orchestra, Pane, PaneActivity, PanelKey, ProjectOperation, Workbench, files,
};
use crate::project::Command;
use blue_data::project::{ArrangementEdit, ArrangementPatch};
use gpui_kit::{component::dock::PanelId, *};

impl Workbench {
    pub(super) fn bind_arrangement(
        view: &Entity<Orchestra>,
        pane: &Entity<Pane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 7] {
        let panel = PanelId::from(pane.entity_id());
        let mut dirty = false;
        let surface = view.read(cx).surface.clone();
        [
            Self::subscribe_main(cx, pane, window, |this, _, _: &PaneActivity, window, cx| {
                this.orchestra_layout_changed(cx);
                this.reflow(window, cx);
            }),
            Self::subscribe_main(
                cx,
                &surface,
                window,
                move |owner, _, cut: &super::bsb::CutSelection, window, cx| {
                    if owner.active_panel(panel, cx)
                        && owner.project_accepts_editor_edits(window, cx)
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
                        && owner.project_accepts_editor_edits(window, cx)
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
                    if !owner.active_panel(panel, cx)
                        || !owner.project_accepts_editor_edits(window, cx)
                    {
                        return;
                    }
                    let ready = match op {
                        ProjectOperation::Arrangement(ArrangementPatch {
                            op:
                                ArrangementEdit::ImportInstrument { .. }
                                | ArrangementEdit::ReplaceWithGeneric { .. }
                                | ArrangementEdit::BlueX7 { .. },
                            ..
                        }) => owner.arrangement_transaction_ready(window, cx),
                        _ => owner.settle_timeline_edits(window, cx),
                    };
                    if ready {
                        owner.project_command(op.clone().into(), window, cx);
                    }
                },
            ),
            Self::subscribe_panel(
                view,
                panel,
                cx,
                move |owner, view, cut: &CutInstrument, window, cx| {
                    if owner.active_panel(panel, cx)
                        && cut.current(view.read(cx), window, cx)
                        && owner.project_accepts_editor_edits(window, cx)
                        && owner.arrangement_transaction_ready(window, cx)
                        && owner.apply_project_command(
                            Command::Operation(Box::new(cut.removal()), "Cut Instrument"),
                            window,
                            cx,
                        )
                    {
                        view.update(cx, |orchestra, cx| cut.publish(orchestra, cx));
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

    pub(super) fn arrangement_transaction_ready(&self, window: &mut Window, cx: &mut App) -> bool {
        // These commands can fail validation. Settling an unrelated draft
        // would revise the captured operation and consume the redo branch.
        if self.competing_project_draft(cx) || self.timeline_renaming(cx) {
            files::alert(
                "Finish the pending edit or press Escape in its field before changing the arrangement.",
                window,
                cx,
            );
            return false;
        }
        true
    }

    pub(super) fn orchestra_layout_changed(&self, cx: &mut App) {
        if let Some(view) = &self.orchestra
            && let Some(pane) = self.pane_for(PanelKey::Orchestra, cx)
        {
            let id = pane.entity_id().into();
            let host = self.active_panel(id, cx).then(|| self.panel_window(id, cx));
            let surface = view.read(cx).surface.clone();
            view.update(cx, |view, cx| {
                view.cancel_blue_x7_gesture(cx);
                view.python_test_host_changed(host, cx);
            });
            surface.update(cx, |s, cx| s.dock_changed(host, cx));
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
        let owner = EditOwner::Orchestra;
        if view.read(cx).field_dirty(cx)
            && (!self.project_accepts_editor_edits(window, cx)
                || !self.allow_publication(owner, window, cx))
        {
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
                    if !self.run_prepared_project_command(op.into(), owner, window, cx) {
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
        let field = view.read(cx).current_field();
        let retained = view.read(cx).has_blue_x7_field();
        let operation = view.read(cx).prepare_field(cx);
        let release = |this: &Self, window: &mut Window, cx: &mut Context<Self>| {
            this.in_panel_window(id, window, cx, |window, cx| {
                if view.read(cx).current_field() == field {
                    let focused = view.read(cx).field_focused(window, cx);
                    view.update(cx, |v, cx| v.cancel_field(window, cx));
                    if focused && active {
                        window.focus(&pane.focus_handle(cx), cx);
                    }
                }
            })
            .is_some()
        };
        // Keep existing table behavior. BlueX7 can retain rejected numeric
        // input so it remains recoverable without changing document history.
        if !retained && !release(self, window, cx) {
            return false;
        }
        match operation {
            Ok(Some(op)) => {
                if !self.run_prepared_project_command(op.into(), owner, window, cx) {
                    return false;
                }
            }
            Ok(None) => {}
            Err(message) => {
                files::alert(message, window, cx);
                return false;
            }
        }
        !retained || release(self, window, cx)
    }
}
