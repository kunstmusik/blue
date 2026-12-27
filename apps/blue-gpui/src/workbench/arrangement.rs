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
        player: &Entity<crate::engine::Player>,
        pane: &Entity<Pane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 8] {
        let panel = PanelId::from(pane.entity_id());
        let mut dirty = false;
        let surface = view.read(cx).surface.clone();
        [
            Self::bind_orchestra_apply(view, player, panel, cx),
            Self::subscribe_main(cx, pane, window, |this, _, _: &PaneActivity, window, cx| {
                this.orchestra_layout_changed(cx);
                this.reflow(window, cx);
            }),
            Self::subscribe_main(
                cx,
                &surface,
                window,
                move |owner, _, cut: &super::bsb::CutSelection, window, cx| {
                    if owner.active_panel(panel, cx) {
                        owner.cut_instrument_widgets(cut, window, cx);
                    }
                },
            ),
            Self::subscribe_panel(
                view,
                panel,
                cx,
                move |owner, view, request: &BeginField, window, cx| {
                    if owner.active_panel(panel, cx) {
                        owner.begin_instrument_field(view, request, window, cx);
                    }
                },
            ),
            Self::subscribe_main(
                cx,
                view,
                window,
                |owner, view, request: &FinishField, window, cx| {
                    owner.finish_instrument_field(view, request, window, cx);
                },
            ),
            Self::subscribe_main(
                cx,
                view,
                window,
                move |owner, _, op: &ProjectOperation, window, cx| {
                    if owner.active_panel(panel, cx) {
                        owner.instrument_operation(op, window, cx);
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

    pub(super) fn cut_instrument_widgets(
        &mut self,
        cut: &super::bsb::CutSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.project_accepts_editor_edits(window, cx)
            && self.settle_timeline_edits(window, cx)
            && self.apply_project_command(cut.0.clone().into(), window, cx)
        {
            cut.publish(cx);
        }
    }

    pub(super) fn begin_instrument_field(
        &mut self,
        view: &Entity<Orchestra>,
        request: &BeginField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let track = view.read(cx).track.clone();
        if self.project_accepts_editor_edits(window, cx)
            && self.settle_timeline_edits(window, cx)
            && self.owns_instrument_host(track.as_deref(), window, cx)
        {
            view.update(cx, |v, cx| v.begin_field(request.0, &request.1, window, cx));
        }
    }

    pub(super) fn finish_instrument_field(
        &mut self,
        view: &Entity<Orchestra>,
        request: &FinishField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if view.read(cx).current_field() == Some(request.0)
            || view.read(cx).surface.read(cx).field_id() == Some(request.0)
        {
            self.settle_arrangement(window, cx);
        }
    }

    pub(super) fn instrument_operation(
        &mut self,
        op: &ProjectOperation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.project_accepts_editor_edits(window, cx) {
            return;
        }
        let ready = match op {
            ProjectOperation::Arrangement(ArrangementPatch {
                op:
                    ArrangementEdit::ImportInstrument { .. }
                    | ArrangementEdit::ReplaceWithGeneric { .. }
                    | ArrangementEdit::BlueX7 { .. },
                ..
            }) => self.arrangement_transaction_ready(window, cx),
            _ => self.settle_timeline_edits(window, cx),
        };
        if ready {
            self.project_command(op.clone().into(), window, cx);
        }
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
            let rails = self.rails.read(cx);
            let area = rails
                .host(id)
                .map_or_else(|| self.area.clone(), |(_, area)| area);
            let visible = rails.active(id).is_some()
                || super::score_panel::visible_tab(area.read(cx), id).is_some();
            let surface = view.read(cx).surface.clone();
            view.update(cx, |view, cx| {
                view.blue_x7_host_changed(host.filter(|_| visible), cx);
                view.cancel_blue_x7_gesture(cx);
                view.python_test_host_changed(host, cx);
            });
            surface.update(cx, |s, cx| s.dock_changed(host, cx));
        }
    }

    /// The Orchestra and each open Track instrument editor.
    fn instrument_views(&self) -> impl Iterator<Item = (Option<&str>, &Entity<Orchestra>)> {
        self.orchestra.iter().map(|view| (None, view)).chain(
            self.track_editors
                .views()
                .map(|(track, view)| (Some(track.as_str()), view)),
        )
    }

    pub(super) fn arrangement_dirty(&self, cx: &App) -> bool {
        self.instrument_views()
            .any(|(_, v)| v.read(cx).field_dirty(cx))
    }

    pub(super) fn arrangement_editing(&self, cx: &App) -> bool {
        self.instrument_views().any(|(_, v)| {
            v.read(cx).current_field().is_some() || v.read(cx).surface.read(cx).has_field()
        })
    }

    pub(super) fn settle_arrangement(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let views: Vec<_> = self
            .instrument_views()
            .map(|(track, view)| (track.map(str::to_owned), view.clone()))
            .collect();
        views
            .iter()
            .all(|(track, view)| self.settle_instrument_view(track.as_deref(), view, window, cx))
    }

    // Enter, blur and a synchronous Save can all arrive for the same input.
    // Take its captured patch only once, before any resulting focus changes.
    pub(super) fn settle_instrument_view(
        &mut self,
        track: Option<&str>,
        view: &Entity<Orchestra>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let view = view.clone();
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
        // Where the edited input lives, and what takes focus when it goes.
        let (host, restore) = match track {
            Some(track) => {
                let Some(host) = self.track_editors.handle(track) else {
                    return false;
                };
                (host, None)
            }
            None => {
                let Some(pane) = self.pane_for(PanelKey::Orchestra, cx) else {
                    return false;
                };
                let id = pane.entity_id().into();
                let active = self.active_panel(id, cx);
                (
                    self.panel_window(id, cx),
                    active.then(|| pane.focus_handle(cx)),
                )
            }
        };
        if let Some(id_field) = surface.read(cx).field_id() {
            let Some(result) = in_host(host, window, cx, |window, cx| {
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
            in_host(host, window, cx, |window, cx| {
                if surface.read(cx).field_id() == Some(id_field) {
                    let focused = surface.read(cx).field_focused(window, cx);
                    surface.update(cx, |s, cx| s.cancel_field(cx));
                    if focused && let Some(restore) = &restore {
                        window.focus(restore, cx);
                    }
                }
            });
            return true;
        }
        let field = view.read(cx).current_field();
        let retained = view.read(cx).has_blue_x7_field();
        let operation = view.read(cx).prepare_field(cx);
        let release = |window: &mut Window, cx: &mut Context<Self>| {
            in_host(host, window, cx, |window, cx| {
                if view.read(cx).current_field() == field {
                    let focused = view.read(cx).field_focused(window, cx);
                    view.update(cx, |v, cx| v.cancel_field(window, cx));
                    if focused && let Some(restore) = &restore {
                        window.focus(restore, cx);
                    }
                }
            })
            .is_some()
        };
        // Keep existing table behavior. BlueX7 can retain rejected numeric
        // input so it remains recoverable without changing document history.
        if !retained && !release(window, cx) {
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
        !retained || release(window, cx)
    }
}

fn in_host<R>(
    host: AnyWindowHandle,
    current: &mut Window,
    cx: &mut App,
    update: impl FnOnce(&mut Window, &mut App) -> R,
) -> Option<R> {
    if host == current.window_handle() {
        Some(update(current, cx))
    } else {
        host.update(cx, |_, window, cx| update(window, cx)).ok()
    }
}
