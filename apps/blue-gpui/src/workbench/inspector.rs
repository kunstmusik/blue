//! The dock owns visibility. The editor owns accepted placement identity.
//! A field may publish only while both still match its gesture.
use super::{
    Pane, PaneFocus, Playback, ProjectOperation, Workbench, files, locations, pane,
    properties::{PropertiesBinding, ScoreObjectProperties},
};
use crate::project::ProjectEditor;
use gpui_kit::{component::dock::PanelId, *};

pub(super) struct PaneActivity(pub bool);
impl EventEmitter<PaneActivity> for Pane {}

pub(super) struct Inspector {
    pub(super) id: PanelId,
    pub(super) active: bool,
    view: Entity<ScoreObjectProperties>,
}

impl Inspector {
    pub(super) fn install(
        right: &mut Vec<Entity<Pane>>,
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<Workbench>,
    ) -> Self {
        let view = cx.new(|cx| ScoreObjectProperties::new(window, cx));
        let tab = pane(
            super::PanelKey::Properties,
            view.clone(),
            PaneFocus::TrackContainer,
            cx,
        );
        let id = tab.entity_id().into();
        subscriptions.push(cx.subscribe_in(
            &tab,
            window,
            move |this, _, activity: &PaneActivity, w, cx| {
                if !Workbench::owns_window(w, cx)
                    || !this.inspector().is_some_and(|inspector| inspector.id == id)
                {
                    return;
                }
                if activity.0 != locations::selected(this.area.read(cx), id) {
                    // Kit may deliver a removal after the same panel has
                    // already been reinserted and selected in this turn.
                    return;
                }
                if !activity.0
                    && this.property_draft(cx)
                    && !(this.settle_score_editor(w, cx) && this.finish_properties(w, cx, false))
                {
                    // Keep the previous binding and the invalid text alive.
                    // Reveal is idempotent if the tab has already returned.
                    this.show_panel(id, w, cx);
                    if let Some(inspector) = this.inspector() {
                        inspector
                            .view
                            .update(cx, |view, cx| view.refocus_draft(w, cx));
                    }
                    return;
                }
                if let Some(inspector) = this
                    .project_panels
                    .as_mut()
                    .and_then(|p| p.inspector.as_mut())
                {
                    inspector.active = activity.0;
                }
                this.refresh_inspector(w, cx);
                this.guard_score_editors(cx);
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &view,
            window,
            |this, _, op: &ProjectOperation, w, cx| {
                this.apply_property(op, w, cx);
            },
        ));
        subscriptions.push(cx.observe_in(&view, window, |this, _, window, cx| {
            if Workbench::owns_window(window, cx) {
                this.guard_score_editors(cx);
                this.sync_native_menu(window, cx);
                cx.notify();
            }
        }));
        right.push(tab);
        Self {
            id,
            active: false,
            view,
        }
    }

    fn binding(&self, editor: &ProjectEditor, cx: &App) -> Option<PropertiesBinding> {
        if !self.active || !editor.can_set_range(cx) {
            return None;
        }
        let key = editor.inspected_placement()?;
        let properties = editor
            .history()?
            .document()
            .object_properties(&key.to_opaque_id())
            .ok()?;
        Some(PropertiesBinding {
            properties,
            transport: editor.transport()?.clone(),
        })
    }
}

impl Workbench {
    fn inspector(&self) -> Option<&Inspector> {
        self.project_panels.as_ref()?.inspector.as_ref()
    }

    pub(super) fn refresh_inspector(&self, window: &mut Window, cx: &mut App) {
        let (Some(inspector), Playback::Project(project)) = (self.inspector(), &self.playback)
        else {
            return;
        };
        let binding = inspector.binding(project.read(cx), cx);
        inspector
            .view
            .update(cx, |view, cx| view.set_projection(binding, window, cx));
    }

    pub(super) fn guard_inspector(&self, blocked: bool, cx: &mut App) {
        if let Some(inspector) = self.inspector() {
            inspector.view.update(cx, |v, cx| {
                // A valid field can blur directly into an inspector field.
                // Failed validation must be resolved before starting another.
                if v.roll_error != blocked {
                    v.roll_error = blocked;
                    cx.notify();
                }
            });
        }
    }

    pub(super) fn property_draft(&self, cx: &App) -> bool {
        self.inspector()
            .is_some_and(|i| i.active && i.view.read(cx).has_draft())
    }

    pub(super) fn apply_property(
        &mut self,
        op: &ProjectOperation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Reject detached input before it can publish a newer row draft.
        if !self.property_current(op, window, cx) {
            return;
        }
        if self.score_editor_draft(cx) {
            self.settle_score_editor(window, cx);
            return;
        }
        self.run_project_command(op.clone().into(), window, cx);
    }

    pub(super) fn property_current(
        &self,
        op: &ProjectOperation,
        window: &Window,
        cx: &Context<Self>,
    ) -> bool {
        let (ProjectOperation::ObjectProperties(patch), Playback::Project(project)) =
            (op, &self.playback)
        else {
            return false;
        };
        let editor = project.read(cx);
        Self::owns_window(window, cx)
            && self.inspector().is_some_and(|i| i.active)
            && editor.can_set_range(cx)
            && editor
                .inspected_placement()
                .is_some_and(|k| k.to_opaque_id() == patch.target)
            && editor.transport().is_some_and(|t| {
                t.patch.document == patch.document && t.patch.revision == patch.revision
            })
    }

    pub(super) fn settle_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.finish_properties(window, cx, true)
    }

    fn finish_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        alert: bool,
    ) -> bool {
        let Some(inspector) = self.inspector().filter(|i| i.active) else {
            return true;
        };
        let view = inspector.view.clone();
        let edit = match view.read(cx).prepare_draft(cx) {
            Ok(edit) => edit,
            Err(error) => {
                if alert {
                    files::alert(&error, window, cx);
                } else {
                    view.update(cx, |view, cx| view.show_draft_error(error, cx));
                }
                return false;
            }
        };
        if let Some(edit) = edit
            && (!self.property_current(&edit, window, cx)
                || !self.run_project_command(edit.into(), window, cx))
        {
            return false;
        }
        view.update(cx, |view, cx| view.cancel_activity(window, cx));
        true
    }
}
