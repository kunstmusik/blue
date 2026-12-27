//! Only an explicit selection command can request host measurement. The Score
//! owns one worker ticket, revoked before replacement, deactivation or release.
use super::*;
use std::sync::atomic::Ordering;

#[derive(Clone)]
struct Measurement {
    owner: SelectionOwner,
    generation_revision: u64,
    revocations: [u32; 4],
    scope: Option<crate::project::PlaybackScope>,
    options: blue_host::Options,
}

impl Measurement {
    fn current(&self, timeline: &Timeline, cx: &App) -> bool {
        let project = timeline.project.read(cx);
        let Some(now) = project.host_options() else {
            return false;
        };
        let scope = &self.owner.scope;
        timeline.structure_generation == self.owner.generation
            && project.editor_revision() == self.owner.editor_revision
            && project.generation_revision() == self.generation_revision
            && project.revocations() == self.revocations
            && project.playback_scope() == self.scope
            && project.score_selection() == scope.selection.as_ref()
            && project.inspected_object() == scope.inspected.as_ref()
            && project.can_set_range(cx)
            && self.options.java == now.java
            && self.options.javascript == now.javascript
            && self.options.audio_root == now.audio_root
            && (self.options.audio_root.is_none()
                || !self.options.audio_revoked.load(Ordering::Acquire))
            && !self.options.cancelled.load(Ordering::Acquire)
    }
}

impl Timeline {
    fn measurement_blocked(&self, cx: &App) -> bool {
        !self.project.read(cx).can_set_range(cx)
            || self.inline_draft_blocked(cx)
            || self
                .owner
                .upgrade()
                .is_none_or(|owner| owner.read(cx).competing_project_draft(cx))
    }

    pub(super) fn set_objective_duration(
        &mut self,
        owner: &SelectionOwner,
        targets: Vec<String>,
        has_poly: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !owner.matches(self, window, cx) {
            return;
        }

        let Some(workbench) = self.owner.upgrade() else {
            return;
        };
        let project = self.project.read(cx);
        let Some(options) = project
            .host_options()
            .filter(|o| has_poly && (o.javascript || o.java.is_some() || o.audio_root.is_some()))
        else {
            self.selection_choice(
                owner,
                SelectionEdit::SetSubjectiveDurationToObjective { targets },
                window,
                cx,
            );
            return;
        };
        let Some(history) = project.history() else {
            return;
        };
        let snapshot = history.document().clone();
        let mut request = Measurement {
            owner: owner.clone(),
            generation_revision: project.generation_revision(),
            revocations: project.revocations(),
            scope: project.playback_scope(),
            options,
        };

        drop(self.structure_popup.take());
        self.advance_structure_generation();
        let generation = self.structure_generation;
        request.owner.generation = generation;
        let guard = request.clone();
        let changed = cx.observe(&self.project, move |timeline, _, cx| {
            if !guard.current(timeline, cx) {
                timeline.cancel_objective_measurement(generation);
            }
        });
        // Panel fields can enter and leave draft mode without changing the
        // ProjectEditor. Cancel on entry, even if the field is later discarded.
        let panel = cx.observe(&workbench, move |timeline, _, cx| {
            if timeline.measurement_blocked(cx) {
                timeline.cancel_objective_measurement(generation);
            }
        });
        let activation = cx.observe_window_activation(window, move |timeline, window, _| {
            if !window.is_window_active() {
                timeline.cancel_objective_measurement(generation);
            }
        });
        let weak = cx.weak_entity();
        let frame = window.window_handle();
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape"
                && event.keystroke.modifiers == Modifiers::default()
                && window.window_handle() == frame
                && !window.has_active_dialog(cx)
            {
                _ = weak.update(cx, |timeline, cx| {
                    if timeline.cancel_objective_measurement(generation)
                        && !timeline.measurement_blocked(cx)
                    {
                        cx.stop_propagation();
                    }
                });
            }
        });
        let options = request.options.clone();
        let cancelled = options.cancelled.clone();
        let job = cx.background_executor().spawn(async move {
            blue_host::prepare_objective_durations(&snapshot, &targets, &options)
        });
        let task = cx.spawn_in(window, async move |timeline, cx| {
            let reply = job.await;
            _ = cx.update(|window, cx| {
                _ = timeline.update(cx, |timeline, cx| {
                    let current = request.current(timeline, cx)
                        && request.owner.matches(timeline, window, cx)
                        && !window.has_active_dialog(cx);
                    if !timeline.cancel_objective_measurement(generation) || !current {
                        return;
                    }
                    timeline.advance_structure_generation();
                    match reply {
                        Ok(Some(operation)) => cx.emit(operation),
                        Ok(None) => {}
                        Err(error) => {
                            let advice = format!(
                                "{error} Check the selected content and its runtime or audio folder permissions."
                            );
                            drop(window.prompt(
                                PromptLevel::Warning,
                                "Cannot measure the selected SoundObjects",
                                Some(&advice),
                                &["OK"],
                                cx,
                            ));
                        }
                    }
                });
            });
        });
        self.objective_measurement = Some(ObjectiveMeasurement {
            cancelled,
            _task: task,
            _subscriptions: [changed, panel, activation, escape],
        });
        cx.notify();
    }
}
