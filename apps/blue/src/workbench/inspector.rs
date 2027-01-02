//! The dock owns visibility. The editor owns accepted placement identity.
//! A field may publish only while both still match its gesture.
use super::timeline::note_processors::Inline;
use super::{
    Pane, PaneFocus, Playback, ProjectOperation, Workbench, files, pane,
    properties::{PROJECT_DRAFT_MESSAGE, PropertiesBinding, ScoreObjectProperties},
};
use crate::project::ProjectEditor;
use blue_data::project::NoteProcessorTarget;
use gpui_kit::{
    component::{WindowExt, dock::PanelId},
    *,
};

pub(super) struct PaneActivity(pub bool);
impl EventEmitter<PaneActivity> for Pane {}

pub(super) struct Inspector {
    pub(super) id: PanelId,
    pub(super) active: bool,
    view: Entity<ScoreObjectProperties>,
}

impl ProjectEditor {
    // Instances have a selectable placement but no general properties binding.
    pub(super) fn processor_placement(&self) -> Option<blue_data::project::PlacementKey> {
        if self.inspected_source_row().is_some()
            || self.inspected_bin().is_some()
            || self.inspected_live_cell().is_some()
        {
            return None;
        }
        match self.score_selection() {
            [id] => self.history()?.document().score_selection_placement_key(id),
            [] => self.inspected_object().cloned(),
            _ => None,
        }
    }
}

impl Inspector {
    pub(super) fn install(
        right: &mut Vec<Entity<Pane>>,
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<Workbench>,
    ) -> Self {
        let owner = cx.weak_entity();
        let view = cx.new(|cx| ScoreObjectProperties::new(Some(owner), window, cx));
        let tab = pane(
            super::PanelKey::Properties,
            view.clone(),
            PaneFocus::TrackContainer,
            cx,
        );
        let id = tab.entity_id().into();
        subscriptions.push(Workbench::subscribe_panel(
            &tab,
            id,
            cx,
            move |this, _, activity: &PaneActivity, w, cx| {
                if !this.inspector().is_some_and(|inspector| inspector.id == id) {
                    return;
                }
                if activity.0 != this.active_panel(id, cx) {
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
        subscriptions.push(Workbench::subscribe_panel(
            &view,
            id,
            cx,
            move |this, view, op: &ProjectOperation, w, cx| {
                if this.active_panel(id, cx) && view.read(cx).is_hosted_in(w) {
                    this.apply_property(op, w, cx);
                }
            },
        ));
        subscriptions.push(Workbench::observe_main(
            cx,
            &view,
            window,
            |this, _, window, cx| {
                if Workbench::owns_window(window, cx) {
                    this.guard_score_editors(cx);
                    this.update_edited(window, cx);
                    this.sync_native_menu(window, cx);
                    cx.notify();
                }
            },
        ));
        right.push(tab);
        Self {
            id,
            active: false,
            view,
        }
    }

    fn binding(&self, editor: &ProjectEditor) -> Option<PropertiesBinding> {
        if !self.active {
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
        let editor = project.read(cx);
        let blocked = editor.pending(cx);
        let binding = (blocked || editor.can_set_range(cx))
            .then(|| inspector.binding(editor))
            .flatten();
        self.in_panel_window(inspector.id, window, cx, |window, cx| {
            inspector.view.update(cx, |view, cx| {
                view.set_projection(binding, blocked, window, cx);
                Inline::refresh(
                    &mut view.processors,
                    self.timeline.as_ref().filter(|_| inspector.active),
                    window,
                    cx,
                );
            });
        });
    }

    pub(super) fn processor_inspector_current(
        &self,
        target: &NoteProcessorTarget,
        window: &Window,
        cx: &App,
    ) -> bool {
        let (
            Some(inspector),
            Playback::Project(project),
            NoteProcessorTarget::Placement { target },
        ) = (self.inspector(), &self.playback, target)
        else {
            return false;
        };
        inspector.active
            && self.active_panel(inspector.id, cx)
            && self.panel_window(inspector.id, cx) == window.window_handle()
            && inspector.view.read(cx).is_hosted_in(window)
            && inspector.view.read(cx).processor_ready()
            && project.read(cx).can_set_range(cx)
            && project
                .read(cx)
                .processor_placement()
                .is_some_and(|k| k.to_opaque_id() == *target)
    }

    pub(super) fn inspector_host_changed(&self, window: &mut Window, cx: &mut App) {
        if let Some(inspector) = self.inspector() {
            self.in_panel_window(inspector.id, window, cx, |window, cx| {
                inspector.view.update(cx, |view, cx| {
                    view.set_host(window, cx);
                    Inline::refresh(
                        &mut view.processors,
                        self.timeline.as_ref().filter(|_| inspector.active),
                        window,
                        cx,
                    );
                });
            });
        }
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

    // Kit blur is local to a window. Settle a valid field in another
    // window before the next editor starts accepting text. Invalid fields
    // remain available for correction in their original inspector.
    pub(super) fn settle_detached_properties_on_input(body: Div, owner: WeakEntity<Self>) -> Div {
        let prepare = move |window: &mut Window, cx: &mut App| {
            if window.has_active_prompt() || window.has_active_dialog(cx) {
                return;
            }
            let Some(owner) = owner.upgrade() else { return };
            let shell = owner.read(cx);
            if shell.retired
                || !shell.inspector().is_some_and(|i| {
                    let view = i.view.read(cx);
                    i.active
                        && !view.is_hosted_in(window)
                        && view.has_draft()
                        && !view.is_suspended()
                        && matches!(view.prepare_draft(cx), Ok(Some(_)))
                })
            {
                return;
            }
            owner.update(cx, |shell, cx| {
                if shell.owns_project_window(window, cx) {
                    shell.finish_properties(window, cx, false);
                }
            });
        };
        let pointer = prepare.clone();
        body.capture_any_mouse_down(move |_, window, cx| pointer(window, cx))
            .capture_key_down(move |event, window, cx| {
                if event.keystroke.key != "escape" && window.has_focused_input(cx) {
                    prepare(window, cx);
                }
            })
    }

    pub(super) fn property_draft(&self, cx: &App) -> bool {
        self.inspector()
            .is_some_and(|i| i.active && i.view.read(cx).has_draft())
    }

    // Kit has exhausted local history. Only let the clean field traverse
    // consecutive edits of this object, never an unrelated project entry.
    pub(super) fn focused_object_history(&self, redo: bool, window: &Window, cx: &App) -> bool {
        let Playback::Project(project) = &self.playback else {
            return false;
        };
        let editor = project.read(cx);
        if !editor.can_set_range(cx)
            || self.competing_project_draft(cx)
            || self.timeline_renaming(cx)
        {
            return false;
        }
        let (Some(history), Some(key)) = (editor.history(), editor.inspected_placement()) else {
            return false;
        };
        if !history.next_edits_object(redo, &key) {
            return false;
        }
        let doc = history.document();
        if let Some(draft) = &editor.draft
            && draft.score.focus_handle(cx).is_focused(window)
        {
            let input = draft.score.read(cx);
            // The editor can display a fallback phrase with no selection.
            // Its empty local stack must not opt into project history.
            return input.is_editable()
                && !input.is_composing()
                && editor
                    .selected_score()
                    .and_then(|id| doc.score_placement_key(id))
                    == Some(key);
        }
        let Some(binding) = self
            .inspector()
            .filter(|i| i.active)
            .and_then(|i| i.view.read(cx).focused_field(window, cx))
        else {
            return false;
        };
        binding.transport.patch.revision == doc.revision()
            && binding.properties.id == key.to_opaque_id()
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
        let Some(view) = self.inspector().map(|inspector| inspector.view.clone()) else {
            return;
        };
        let draft = view.read(cx);
        let from_field = draft.has_draft();
        if from_field && !draft.matches_draft(op, cx) {
            return;
        }
        if self.run_project_command(op.clone().into(), window, cx) && from_field {
            view.update(cx, |view, cx| view.cancel_activity(window, cx));
        }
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
        self.owns_project_window(window, cx)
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
        let id = inspector.id;
        let view = inspector.view.clone();
        if view.read(cx).is_suspended() {
            if alert {
                files::alert(PROJECT_DRAFT_MESSAGE, window, cx);
            }
            return false;
        }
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
        self.in_panel_window(id, window, cx, |window, cx| {
            view.update(cx, |view, cx| view.cancel_activity(window, cx));
        });
        true
    }
}
