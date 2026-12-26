//! Markers owns a local field draft; Workbench coordinates its publication.
#[cfg(test)]
mod tests;
mod view;

use super::{EditOwner, Pane, PanelKey, Workbench, listeners};
use crate::project::ProjectEditor;
use blue_data::project::{
    MarkerEdit, MarkerPatch, MarkerSnapshot, ObjectTimeBase, ProjectOperation,
};
use gpui_kit::{
    component::input::{InputEvent, TextareaState},
    *,
};

const INVALID_TIME: &str = "Enter a valid time for the selected format and counting mode.";

#[derive(Clone, PartialEq, Eq)]
struct Stamp {
    document: String,
    revision: u32,
    prompt: Option<u64>,
}

impl Stamp {
    fn new(project: &ProjectEditor) -> Option<Self> {
        let state = project.marker_state()?;
        Some(Self {
            document: state.document.clone(),
            revision: state.revision,
            prompt: project.prompt_epoch(),
        })
    }

    fn matches(&self, project: &ProjectEditor) -> bool {
        !project.prompt_active()
            && project.prompt_epoch() == self.prompt
            && project
                .marker_state()
                .is_some_and(|s| s.document == self.document && s.revision == self.revision)
    }

    fn operation(&self, op: MarkerEdit) -> ProjectOperation {
        ProjectOperation::Marker(MarkerPatch {
            document: self.document.clone(),
            revision: self.revision,
            op,
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Host {
    window: AnyWindowHandle,
    root: EntityId,
}

impl Host {
    fn new(window: &Window, cx: &App) -> Option<Self> {
        Some(Self {
            window: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
        })
    }

    fn matches(&self, window: &Window, cx: &App) -> bool {
        self.window == window.window_handle()
            && crate::window_content_id(window, cx) == Some(self.root)
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Target {
    host: Host,
    stamp: Stamp,
    index: usize,
}

impl Target {
    fn current(&self, panel: &MarkersPanel, window: &Window, cx: &App) -> bool {
        self.host.matches(window, cx)
            && self.stamp.matches(panel.project.read(cx))
            && panel.rows.get(self.index).is_some()
    }
}

struct Row {
    marker: MarkerSnapshot,
    // SMPTE is presentation-only. A revision refresh restores the authored base.
    display_base: ObjectTimeBase,
    time: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Time,
    Label,
}

struct Draft {
    target: Target,
    field: Field,
    original: String,
    input: Entity<TextareaState>,
    _events: Subscription,
    _keys: Subscription,
}

impl Draft {
    fn dirty(&self, cx: &App) -> bool {
        let input = self.input.read(cx);
        input.is_composing() || input.text() != self.original.as_str()
    }
}

enum Intent {
    Finish(EntityId),
    Begin(Target, Field),
    TimeBase(Target, ObjectTimeBase),
    Start(Target),
    Delete(Target),
}

pub(super) struct MarkersPanel {
    project: Entity<ProjectEditor>,
    stamp: Option<Stamp>,
    rows: Vec<Row>,
    draft: Option<Draft>,
    format_menu: Option<Target>,
    error: Option<(usize, String)>,
}

impl EventEmitter<Intent> for MarkersPanel {}

impl MarkersPanel {
    pub(super) fn new(project: Entity<ProjectEditor>, cx: &mut Context<Self>) -> Self {
        let p = project.read(cx);
        let stamp = Stamp::new(p);
        let rows = project_rows(p);
        cx.observe(&project, |panel, project, cx| {
            let project = project.read(cx);
            let stamp = Stamp::new(project);
            if stamp != panel.stamp {
                if panel.dirty(cx) {
                    // Leave the old row and draft visible until it can be copied
                    // or dismissed. A stale index must never name a newer row.
                    if let Some(draft) = &panel.draft {
                        panel.report(draft.target.index, "The project changed. Copy the retained text or press Escape to discard it.", cx);
                    }
                } else {
                    panel.refresh(cx);
                }
            }
            cx.notify();
        })
        .detach();
        Self {
            project,
            stamp,
            rows,
            draft: None,
            format_menu: None,
            error: None,
        }
    }

    fn dirty(&self, cx: &App) -> bool {
        self.draft.as_ref().is_some_and(|draft| draft.dirty(cx))
    }

    fn report(&mut self, index: usize, error: impl Into<String>, cx: &mut Context<Self>) {
        self.error = Some((index, error.into()));
        cx.notify();
    }

    fn refresh(&mut self, cx: &App) {
        let project = self.project.read(cx);
        let stamp = Stamp::new(project);
        if self.stamp != stamp {
            self.rows = project_rows(project);
            self.stamp = stamp;
        }
        self.draft = None;
        self.format_menu = None;
        self.error = None;
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        self.refresh(cx);
        cx.notify();
    }

    fn show_time_base(
        &mut self,
        index: usize,
        beat: f64,
        base: ObjectTimeBase,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.rows.get_mut(index) else {
            return;
        };
        if base != ObjectTimeBase::Smpte && row.display_base != ObjectTimeBase::Smpte {
            return;
        }
        // The TIME coordinate stores whole milliseconds. Use the exact
        // submitted SMPTE beat for its label so an authored frame boundary
        // that rounded down to a millisecond still displays the entered frame.
        let displayed_beat = if base == ObjectTimeBase::Smpte {
            beat
        } else if let Some(beat) = row.marker.beat {
            beat
        } else {
            return;
        };
        if let Some(time) = self
            .project
            .read(cx)
            .transport()
            .and_then(|t| t.format_object_time(displayed_beat, base, false).ok())
        {
            row.display_base = base;
            row.time = time;
        }
    }

    fn begin(&mut self, target: Target, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        let row = &self.rows[target.index];
        let original = match field {
            Field::Time => row.time.clone(),
            Field::Label => row.marker.name.clone(),
        };
        // Keep historical whitespace in labels when opening the field.
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(1)
                .soft_wrap(false)
                .submit_on_enter(true)
                .default_value(original.clone())
        });
        let id = input.entity_id();
        let host = target.host.clone();
        let events = listeners::listen(cx, &input, window, move |panel, editor, event, w, cx| {
            if !host.matches(w, cx)
                || !panel
                    .draft
                    .as_ref()
                    .is_some_and(|draft| draft.input.entity_id() == id)
            {
                return;
            }
            match event {
                InputEvent::Change => {
                    panel.error = None;
                    cx.notify();
                }
                InputEvent::Blur
                    if panel
                        .format_menu
                        .as_ref()
                        .is_some_and(|target| panel.time_draft(target).is_some()) => {}
                InputEvent::PressEnter { shift: false, .. } | InputEvent::Blur
                    if !editor.read(cx).is_composing() =>
                {
                    cx.emit(Intent::Finish(id));
                }
                _ => {}
            }
        });
        let panel = cx.weak_entity();
        let host = target.host.clone();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key != "escape"
                || event.keystroke.modifiers != Modifiers::default()
                || !host.matches(window, cx)
            {
                return;
            }
            let _ = panel.update(cx, |panel, cx| {
                if panel.draft.as_ref().is_some_and(|draft| {
                    draft.input.entity_id() == id
                        && draft.input.focus_handle(cx).is_focused(window)
                        && !draft.input.read(cx).is_composing()
                }) {
                    cx.stop_propagation();
                    panel.finish(cx);
                    window.blur(cx);
                }
            });
        });
        self.draft = Some(Draft {
            target,
            field,
            original,
            input: input.clone(),
            _events: events,
            _keys: keys,
        });
        self.error = None;
        input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    fn prepare(&self, cx: &App) -> Result<Option<ProjectOperation>, &'static str> {
        let Some(draft) = self.draft.as_ref().filter(|draft| draft.dirty(cx)) else {
            return Ok(None);
        };
        let input = draft.input.read(cx);
        if input.is_composing() {
            return Err("Finish composing in Markers or press Escape in its field.");
        }
        let project = self.project.read(cx);
        if !draft.target.stamp.matches(project) {
            return Err(
                "The project changed. Copy the retained text or press Escape to discard it.",
            );
        }
        let source_index = draft.target.index;
        let row = &self.rows[source_index];
        let text = input.text().to_string();
        let op = match draft.field {
            Field::Label => {
                let name = text.trim();
                if name.is_empty() || name == row.marker.name {
                    return Ok(None);
                }
                MarkerEdit::Rename {
                    source_index,
                    name: name.into(),
                }
            }
            Field::Time => {
                let time_base = row.display_base;
                let beat = self.parse(&text, time_base, cx).ok_or(INVALID_TIME)?;
                if row
                    .marker
                    .beat
                    .is_some_and(|before| (before - beat).abs() <= 1e-10)
                {
                    return Ok(None);
                }
                MarkerEdit::SetTime {
                    source_index,
                    beat,
                    time_base,
                }
            }
        };
        Ok(Some(draft.target.stamp.operation(op)))
    }

    fn parse(&self, text: &str, base: ObjectTimeBase, cx: &App) -> Option<f64> {
        self.project
            .read(cx)
            .transport()?
            .parse_marker_time(text, base)
            .ok()
    }

    fn time_draft(&self, target: &Target) -> Option<&Draft> {
        self.draft
            .as_ref()
            .filter(|draft| draft.field == Field::Time && draft.target == *target)
    }

    fn set_base(
        &self,
        target: &Target,
        time_base: ObjectTimeBase,
        cx: &App,
    ) -> Result<Option<ProjectOperation>, &'static str> {
        let row = &self.rows[target.index];
        if row.display_base == time_base {
            return self.prepare(cx);
        }
        let beat = if let Some(draft) = self.time_draft(target).filter(|d| d.dirty(cx)) {
            let input = draft.input.read(cx);
            if input.is_composing() {
                return Err("Finish composing before changing format.");
            }
            self.parse(&input.text().to_string(), row.display_base, cx)
        } else {
            row.marker.beat
        }
        .ok_or("Enter a valid time before changing format.")?;
        Ok(Some(target.stamp.operation(MarkerEdit::SetTime {
            source_index: target.index,
            beat,
            time_base,
        })))
    }
}

fn project_rows(project: &ProjectEditor) -> Vec<Row> {
    let Some((state, transport)) = project.marker_state().zip(project.transport()) else {
        return Vec::new();
    };
    state
        .markers
        .iter()
        .map(|marker| Row {
            time: marker
                .beat
                .and_then(|beat| {
                    transport
                        .format_object_time(beat, marker.time_base, false)
                        .ok()
                })
                .unwrap_or_else(|| "—".into()),
            marker: marker.clone(),
            display_base: marker.time_base,
        })
        .collect()
}

impl Workbench {
    pub(super) fn add_marker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let super::Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.clone();
        let Some(transport) = project.read(cx).transport() else {
            return;
        };
        let (beat, _) = super::transport::format::display_position(
            transport,
            transport.patch.range.start,
            self.playhead_clock(cx),
        );
        // Settling a draft can stop the player. Keep the beat seen when
        // the command was invoked, then bind the edit to the new revision.
        if !self.settle_project_text(window, cx) || !self.settle_timeline_edits(window, cx) {
            return;
        }
        let Some(stamp) = Stamp::new(project.read(cx)) else {
            return;
        };
        self.project_command(
            stamp.operation(MarkerEdit::Add { beat, name: None }).into(),
            window,
            cx,
        );
    }

    // Subscriptions live with the project. Moving this pane never needs
    // a new editor or another subscription to the same marker intent.
    pub(super) fn install_markers(
        project: &Entity<ProjectEditor>,
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<MarkersPanel>, Entity<Pane>) {
        let view = cx.new(|cx| MarkersPanel::new(project.clone(), cx));
        let pane = super::pane(
            PanelKey::Markers,
            view.clone(),
            super::PaneFocus::TrackContainer,
            cx,
        );
        let panel = pane.entity_id().into();
        let mut dirty = false;
        subscriptions.extend([
            Self::subscribe_panel(&view, panel, cx, move |owner, view, intent, window, cx| {
                if owner.markers.as_ref() == Some(view) && owner.active_panel(panel, cx) {
                    owner.marker_intent(view, intent, window, cx);
                }
            }),
            Self::observe_main(cx, &view, window, move |owner, view, window, cx| {
                let next = view.read(cx).dirty(cx);
                if dirty != next {
                    dirty = next;
                    owner.update_edited(window, cx);
                    owner.sync_native_menu(window, cx);
                    cx.notify();
                }
            }),
        ]);
        (view, pane)
    }

    pub(super) fn markers_dirty(&self, cx: &App) -> bool {
        self.markers
            .as_ref()
            .is_some_and(|view| view.read(cx).dirty(cx))
    }

    pub(super) fn discard_markers(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(view) = self.markers.as_ref().filter(|v| v.read(cx).dirty(cx)) else {
            return false;
        };
        let Some(draft) = view.read(cx).draft.as_ref() else {
            return false;
        };
        if draft.input.read(cx).is_composing() {
            return false;
        }
        let input = draft.input.clone();
        self.in_view_window(PanelKey::Markers, window, cx, move |window, cx| {
            if input.focus_handle(cx).is_focused(window) {
                window.blur(cx);
            }
        });
        view.update(cx, MarkersPanel::finish);
        true
    }

    pub(super) fn settle_markers(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(view) = self.markers.clone() else {
            return true;
        };
        let Some(index) = view.read(cx).draft.as_ref().map(|draft| draft.target.index) else {
            return true;
        };
        let result = view.read(cx).prepare(cx);
        self.publish_marker(&view, index, result, window, cx)
    }

    fn publish_marker(
        &mut self,
        view: &Entity<MarkersPanel>,
        index: usize,
        result: Result<Option<ProjectOperation>, &'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut displayed_time = None;
        match result {
            Ok(Some(operation)) => {
                if let ProjectOperation::Marker(MarkerPatch {
                    op:
                        MarkerEdit::SetTime {
                            beat, time_base, ..
                        },
                    ..
                }) = &operation
                {
                    displayed_time = Some((*beat, *time_base));
                }
                if !self.run_prepared_project_command(
                    operation.into(),
                    EditOwner::Markers,
                    window,
                    cx,
                ) {
                    return false;
                }
            }
            Ok(None) => {}
            Err(error) => {
                view.update(cx, |view, cx| view.report(index, error, cx));
                return false;
            }
        }
        view.update(cx, |view, cx| {
            view.finish(cx);
            if let Some((beat, time_base)) = displayed_time {
                view.show_time_base(index, beat, time_base, cx);
            }
        });
        true
    }

    fn marker_intent(
        &mut self,
        view: &Entity<MarkersPanel>,
        intent: &Intent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = match intent {
            Intent::Finish(id) => {
                let current = view.read(cx).draft.as_ref().is_some_and(|draft| {
                    draft.input.entity_id() == *id && draft.target.host.matches(window, cx)
                });
                if current {
                    self.settle_markers(window, cx);
                }
                return;
            }
            Intent::Begin(target, _)
            | Intent::TimeBase(target, _)
            | Intent::Start(target)
            | Intent::Delete(target) => target,
        };
        if !target.current(view.read(cx), window, cx)
            || !view.read(cx).project.read(cx).can_set_range(cx)
        {
            return;
        }

        let combined =
            matches!(intent, Intent::TimeBase(..)) && view.read(cx).time_draft(target).is_some();
        let mut target = target.clone();
        if !combined {
            if !self.settle_markers(window, cx) {
                return;
            }
            // Settling a field changes only its name or time. The list order
            // is unchanged, so this already validated click can use the revision
            // published by this call. Delayed clicks still fail the check above.
            let Some(stamp) = view.read(cx).stamp.clone() else {
                return;
            };
            target.stamp = stamp;
            if !target.current(view.read(cx), window, cx) {
                return;
            }
        }
        let result = match intent {
            Intent::Begin(_, field) => {
                view.update(cx, |view, cx| view.begin(target, *field, window, cx));
                return;
            }
            Intent::TimeBase(_, base) => view.read(cx).set_base(&target, *base, cx),
            Intent::Delete(_) => Ok(Some(target.stamp.operation(MarkerEdit::Remove {
                source_index: target.index,
            }))),
            Intent::Start(_) => {
                let view = view.read(cx);
                let Some(beat) = view.rows[target.index]
                    .marker
                    .beat
                    .filter(|beat| *beat >= 0.)
                else {
                    return;
                };
                let Some(transport) = view.project.read(cx).transport() else {
                    return;
                };
                let mut patch = transport.patch.clone();
                patch.range.start = beat;
                patch.range.end = -1.;
                Ok(Some(ProjectOperation::Transport(patch)))
            }
            Intent::Finish(_) => unreachable!("field completion was handled before row actions"),
        };
        if self.publish_marker(view, target.index, result, window, cx)
            && matches!(intent, Intent::Start(_))
        {
            self.reveal_start(cx);
        }
    }
}
