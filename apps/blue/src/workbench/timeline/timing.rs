//! Detached timing map drafts are bound to one score, revision and frame.
//! Route map confirmation and timeline gestures through the same guard.
mod ruler;
mod view;

#[cfg(test)]
mod tests;

use super::Timeline;
use crate::{
    project::Command,
    style::{palette, unit},
    workbench::{EditOwner, PanelKey, Playback, Workbench, files},
};
use blue_data::{
    project::{PlacementKey, ProjectOperation, ScoreTimingEdit, ScoreTimingPatch},
    time::{Curve, MeterChange, TempoPoint},
};
use gpui_kit::{
    component::{WindowExt, dialog::DialogId, input::InputState, scroll::ScrollableElement as _},
    *,
};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(in crate::workbench) enum TimingMap {
    Tempo,
    Meter,
}

impl TimingMap {
    fn title(self) -> &'static str {
        match self {
            Self::Tempo => "Edit Tempo Map",
            Self::Meter => "Edit Time Signature Map",
        }
    }
}

#[derive(Clone)]
pub(in crate::workbench) struct TimingRequest {
    pub(super) patch: ScoreTimingPatch,
    host: AnyWindowHandle,
    root: EntityId,
}

impl EventEmitter<TimingRequest> for Timeline {}

impl TimingRequest {
    fn new(patch: ScoreTimingPatch, window: &Window, cx: &App) -> Option<Self> {
        Some(Self {
            patch,
            host: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
        })
    }

    fn in_frame(&self, window: &Window, cx: &App) -> bool {
        self.host == window.window_handle()
            && crate::window_content_id(window, cx) == Some(self.root)
    }
}

#[derive(Clone)]
struct Scope {
    request: TimingRequest,
    path: Vec<PlacementKey>,
    prompt: Option<u64>,
}

impl Scope {
    fn current(&self, source: &Timeline, window: &Window, cx: &App) -> bool {
        let project = source.project.read(cx);
        self.request.in_frame(window, cx)
            && source.curve_host(window, cx)
            && self.path == source.path
            && self.prompt == project.prompt_epoch()
            && !project.prompt_active()
            && project.transport().is_some_and(|transport| {
                transport.patch.document == self.request.patch.document
                    && transport.patch.revision == self.request.patch.revision
            })
    }
}

impl Timeline {
    fn prepare_timing_modal(&mut self, cx: &mut Context<Self>) {
        self.gesture = None;
        self.marker_activity = None;
        self.cancel_placement(cx);
        self.cancel_curve_gesture(cx);
        self.cancel_multi_line(cx);
        self.advance_structure_generation();
    }

    pub(super) fn show_timing_map(
        &mut self,
        map: TimingMap,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) || !self.curve_host(window, cx) {
            return;
        }
        let project = self.project.read(cx);
        if !project.can_set_range(cx) {
            return;
        }
        let Some(document) = project.history().map(|history| history.document()) else {
            return;
        };
        let Ok(values) = document.score_timing() else {
            return;
        };
        let edit = match map {
            TimingMap::Tempo => ScoreTimingEdit::ReplaceTempo {
                points: values.tempo_points,
            },
            TimingMap::Meter => ScoreTimingEdit::ReplaceMeters {
                entries: values.meters,
            },
        };
        let Some(request) = TimingRequest::new(document.score_timing_patch(edit), window, cx)
        else {
            return;
        };
        let scope = Scope {
            request,
            path: self.path.clone(),
            prompt: project.prompt_epoch(),
        };
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let timeline = cx.entity();
        let project = self.project.clone();

        // Opening a modal never settles an unrelated field or consumes redo.
        self.prepare_timing_modal(cx);

        let form = cx.new(|cx: &mut Context<MapEditor>| {
            cx.observe_in(&project, window, |form, _, window, cx| {
                form.check_scope(window, cx)
            })
            .detach();
            cx.observe_in(&owner, window, |form, _, window, cx| {
                form.check_scope(window, cx)
            })
            .detach();
            cx.observe_in(&timeline, window, |form, _, window, cx| {
                form.check_scope(window, cx)
            })
            .detach();
            MapEditor::new(
                map,
                scope,
                timeline.downgrade(),
                owner.downgrade(),
                window,
                cx,
            )
        });
        let view = form.clone();
        window.focus(&self.focus, cx);
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let accept = view.downgrade();
            let cancel = view.downgrade();
            let closed = view.downgrade();
            let width = if map == TimingMap::Tempo { 456. } else { 404. };
            crate::style::dialog(dialog)
                .centered()
                .w(unit(width)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.94))
                .title(map.title())
                .pt(unit(12.))
                .pb_0()
                .close_button(false)
                .on_ok(move |_, window, cx| {
                    let _ = accept.update(cx, |form, cx| form.confirm_key(window, cx));
                    false
                })
                .on_cancel(move |_, window, cx| {
                    _ = cancel.update(cx, |form, cx| form.dismiss(window, cx));
                    false
                })
                .on_close(move |_, _, cx| {
                    let _ = closed.update(cx, |form, _| form.dialog = None);
                })
                .content({
                    let view = view.clone();
                    move |body, _, _| {
                        body.min_h_0()
                            .p_0()
                            .child(div().size_full().child(view.clone()).overflow_y_scrollbar())
                    }
                })
        });
        form.update(cx, |form, cx| {
            form.dialog = Some(id);
            if let Some(row) = form.rows.first() {
                row.value.update(cx, |input, cx| input.focus(window, cx));
            }
        });
        cx.notify();
    }

    pub(super) fn submit_timing_request(
        &self,
        patch: ScoreTimingPatch,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.curve_host(window, cx)
            && self.project.read(cx).can_set_range(cx)
            && let Some(request) = TimingRequest::new(patch, window, cx)
        {
            cx.emit(request);
        }
    }
}

impl Workbench {
    pub(in crate::workbench) fn open_score_timing(
        &mut self,
        map: TimingMap,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.owns_project_window(window, cx) || window.has_active_dialog(cx) {
            return;
        }
        let Playback::Project(project) = &self.playback else {
            return;
        };
        if !project.read(cx).can_set_range(cx) {
            files::alert("Apply or discard pending project edits first.", window, cx);
            return;
        }
        if self.competing_project_draft(cx) || self.timeline_renaming(cx) {
            files::alert(
                "Finish the pending edit before opening the timing map.",
                window,
                cx,
            );
            return;
        }
        let Some(timeline) = self.timeline.as_ref().map(Entity::downgrade) else {
            return;
        };
        let Some(revision) = project.read(cx).transport().map(|view| view.patch.clone()) else {
            return;
        };
        self.activate_panel(PanelKey::Score, window, cx);
        let Some(host) = self.timeline_host(cx) else {
            return;
        };
        cx.defer(move |cx| {
            let _ = host.update(cx, |_, window, cx| {
                let _ = timeline.update(cx, |timeline, cx| {
                    if timeline
                        .project
                        .read(cx)
                        .transport()
                        .is_some_and(|view| view.patch == revision)
                    {
                        timeline.show_timing_map(map, window, cx);
                    }
                });
            });
        });
    }

    pub(in crate::workbench) fn apply_timing_request(
        &mut self,
        request: &TimingRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if !self.owns_project_window(window, cx)
            || !request.in_frame(window, cx)
            || self.timeline_host(cx) != Some(request.host)
        {
            return Err("The Score editor moved. Open the timing editor again.".into());
        }
        let Playback::Project(project) = &self.playback else {
            return Err("The project closed.".into());
        };
        let preview = project.read(cx);
        if !preview.transport().is_some_and(|view| {
            view.patch.document == request.patch.document
                && view.patch.revision == request.patch.revision
        }) {
            return Err("The score changed. Open the timing editor again.".into());
        }
        if !preview.can_set_range(cx)
            || self.competing_project_draft(cx)
            || self.timeline_renaming(cx)
        {
            return Err("Finish the pending project edit before changing the timing map.".into());
        }
        let project = project.clone();
        let command: Command = ProjectOperation::ScoreTiming(request.patch.clone()).into();
        if self.run_prepared_project_command(command, EditOwner::Project, window, cx) {
            Ok(())
        } else {
            let error = &project.read(cx).message;
            if error.is_empty() {
                Err("The project is unavailable for timing edits.".into())
            } else {
                Err(error.clone())
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Original {
    Tempo(TempoPoint),
    Meter(MeterChange),
}

struct Row {
    id: usize,
    original: Original,
    coordinate: Entity<InputState>,
    value: Entity<InputState>,
}

struct MapEditor {
    map: TimingMap,
    scope: Scope,
    source: WeakEntity<Timeline>,
    owner: WeakEntity<Workbench>,
    rows: Vec<Row>,
    initial_rows: usize,
    discard: crate::workbench::drafts::discard::DiscardPrompt,
    next: usize,
    dialog: Option<DialogId>,
    scroll: ScrollHandle,
    error: Option<String>,
    save: FocusHandle,
    cancel: FocusHandle,
}

impl MapEditor {
    fn new(
        map: TimingMap,
        scope: Scope,
        source: WeakEntity<Timeline>,
        owner: WeakEntity<Workbench>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let start: Vec<_> = match &scope.request.patch.edit {
            ScoreTimingEdit::ReplaceTempo { points } => {
                points.iter().copied().map(Original::Tempo).collect()
            }
            ScoreTimingEdit::ReplaceMeters { entries } => {
                entries.iter().copied().map(Original::Meter).collect()
            }
            _ => unreachable!("a timing map editor loads a complete map"),
        };
        let rows: Vec<_> = start
            .into_iter()
            .enumerate()
            .map(|(id, value)| Row::new(id, value, window, cx))
            .collect();
        Self {
            map,
            scope,
            source,
            owner,
            initial_rows: rows.len(),
            discard: Default::default(),
            next: rows.len(),
            rows,
            dialog: None,
            scroll: ScrollHandle::new(),
            error: None,
            save: cx.focus_handle().tab_stop(true),
            cancel: cx.focus_handle().tab_stop(true),
        }
    }

    fn current(&self, window: &Window, cx: &App) -> bool {
        self.dialog.is_some()
            && self
                .source
                .upgrade()
                .is_some_and(|source| self.scope.current(source.read(cx), window, cx))
    }

    fn check_scope(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() && !self.current(window, cx) {
            self.close(window, cx);
        }
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog else { return };
        if window.active_dialog(cx) != Some(dialog) || self.composing(cx) {
            return;
        }
        if self.rows.len() == self.initial_rows
            && self.rows.iter().enumerate().all(|(id, row)| {
                let (coordinate, value) = row.original.labels();
                row.id == id
                    && row.coordinate.read(cx).value().as_str() == coordinate
                    && row.value.read(cx).value().as_str() == value
            })
        {
            self.close(window, cx);
            return;
        }
        let message = match self.map {
            TimingMap::Tempo => "Discard changes to the tempo map?",
            TimingMap::Meter => "Discard changes to the time signature map?",
        };
        self.discard
            .ask(dialog, message, window, cx, move |form, window, cx| {
                if form.dialog == Some(dialog) && !form.composing(cx) {
                    form.close(window, cx);
                }
            });
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = self.dialog.take()
            && self.scope.request.in_frame(window, cx)
        {
            self.discard.close(window, cx);
            window.close_dialog_by_id(dialog, cx);
        }
    }

    fn composing(&self, cx: &App) -> bool {
        self.rows
            .iter()
            .any(|row| row.value.read(cx).is_composing() || row.coordinate.read(cx).is_composing())
    }

    fn confirm_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.composing(cx) {
            return;
        }
        if self.cancel.is_focused(window) {
            self.dismiss(window, cx);
        } else if self.save.is_focused(window) {
            self.confirm(window, cx);
        }
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current(window, cx) {
            self.close(window, cx);
            return;
        }
        if self.composing(cx) {
            return;
        }
        let result = self.edit(cx).and_then(|edit| {
            let owner = self
                .owner
                .upgrade()
                .ok_or_else(|| "The project closed.".to_owned())?;
            let mut request = self.scope.request.clone();
            request.patch.edit = edit;
            owner.update(cx, |owner, cx| {
                owner.apply_timing_request(&request, window, cx)
            })
        });
        match result {
            Ok(()) => self.close(window, cx),
            Err(error) => {
                self.error = Some(error);
                cx.notify();
            }
        }
    }

    fn edit(&self, cx: &App) -> Result<ScoreTimingEdit, String> {
        match self.map {
            TimingMap::Tempo => {
                let mut points = self
                    .rows
                    .iter()
                    .map(|row| row.tempo(cx))
                    .collect::<Result<Vec<_>, _>>()?;
                points.sort_by(|left, right| left.beat.total_cmp(&right.beat));
                if let Some(pair) = points.windows(2).find(|pair| pair[0].beat == pair[1].beat) {
                    return Err(format!("Beat {} already has a tempo point.", pair[0].beat));
                }
                let ScoreTimingEdit::ReplaceTempo { points: original } =
                    &self.scope.request.patch.edit
                else {
                    unreachable!()
                };
                let anchor = original.first().map_or(0., |point| point.beat);
                if points.first().is_none_or(|point| point.beat != anchor) {
                    return Err(format!("The first tempo point must stay at beat {anchor}."));
                }
                Ok(ScoreTimingEdit::ReplaceTempo { points })
            }
            TimingMap::Meter => {
                let mut entries = self
                    .rows
                    .iter()
                    .map(|row| row.meter(cx))
                    .collect::<Result<Vec<_>, _>>()?;
                entries.sort_by_key(|entry| entry.bar);
                if let Some(pair) = entries.windows(2).find(|pair| pair[0].bar == pair[1].bar) {
                    return Err(format!(
                        "Measure {} already has a time signature.",
                        pair[0].bar
                    ));
                }
                if entries.first().is_none_or(|entry| entry.bar != 1) {
                    return Err("The first time signature must start at measure 1.".into());
                }
                Ok(ScoreTimingEdit::ReplaceMeters { entries })
            }
        }
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current(window, cx) || self.composing(cx) {
            return;
        }
        let id = self.next;
        let original = match self.map {
            TimingMap::Tempo => {
                let last = self.rows.last().map(|row| {
                    row.tempo(cx).unwrap_or_else(|_| match row.original {
                        Original::Tempo(point) => point,
                        _ => unreachable!(),
                    })
                });
                Original::Tempo(TempoPoint {
                    beat: last.map_or(0., |point| point.beat + 4.),
                    bpm: last.map_or(60., |point| point.bpm),
                    curve: Curve::Constant,
                })
            }
            TimingMap::Meter => {
                let last = self.rows.last().map(|row| {
                    row.coordinate
                        .read(cx)
                        .value()
                        .trim()
                        .parse::<u32>()
                        .unwrap_or_else(|_| match row.original {
                            Original::Meter(entry) => entry.bar,
                            _ => unreachable!(),
                        })
                });
                let Some(bar) = last.map_or(Some(1), |bar| bar.checked_add(8)) else {
                    self.error = Some("This measure is too large to add another entry.".into());
                    cx.notify();
                    return;
                };
                Original::Meter(MeterChange {
                    bar,
                    numerator: 4,
                    denominator: 4,
                })
            }
        };
        let row = Row::new(id, original, window, cx);
        let input = if self.rows.is_empty() {
            &row.value
        } else {
            &row.coordinate
        };
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_selected_range(0..input.text().len(), cx);
        });
        self.rows.push(row);
        self.next += 1;
        self.error = None;
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn delete(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current(window, cx)
            || self.composing(cx)
            || self.rows.first().is_none_or(|row| row.id == id)
        {
            return;
        }
        self.rows.retain(|row| row.id != id);
        self.error = None;
        cx.notify();
    }
}

impl Original {
    fn labels(self) -> (String, String) {
        match self {
            Original::Tempo(point) => (point.beat.to_string(), point.bpm.to_string()),
            Original::Meter(entry) => (
                entry.bar.to_string(),
                format!("{}/{}", entry.numerator, entry.denominator),
            ),
        }
    }
}

impl Row {
    fn new(id: usize, original: Original, window: &mut Window, cx: &mut App) -> Self {
        let (coordinate, value) = original.labels();
        Self {
            id,
            original,
            coordinate: cx.new(|cx| InputState::new(window, cx).default_value(coordinate)),
            value: cx.new(|cx| InputState::new(window, cx).default_value(value)),
        }
    }

    fn tempo(&self, cx: &App) -> Result<TempoPoint, String> {
        let Original::Tempo(original) = self.original else {
            unreachable!()
        };
        let beat = self
            .coordinate
            .read(cx)
            .value()
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|beat| beat.is_finite() && *beat >= 0.)
            .ok_or_else(|| "Start must be a finite, nonnegative beat.".to_owned())?;
        let bpm = self
            .value
            .read(cx)
            .value()
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| *value == original.bpm || (1. ..=999.).contains(value))
            .ok_or_else(|| "Tempo must be between 1 and 999 BPM.".to_owned())?;
        let bpm = if bpm == original.bpm {
            bpm
        } else {
            bpm.round()
        };
        Ok(TempoPoint {
            beat,
            bpm,
            curve: original.curve,
        })
    }

    fn meter(&self, cx: &App) -> Result<MeterChange, String> {
        let Original::Meter(original) = self.original else {
            unreachable!()
        };
        let bar = self
            .coordinate
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|bar| *bar > 0)
            .ok_or_else(|| "Measure must be a positive integer.".to_owned())?;
        let value = self.value.read(cx).value();
        let (numerator, denominator) = value
            .trim()
            .split_once('/')
            .and_then(|(n, d)| Some((n.trim().parse::<u32>().ok()?, d.trim().parse::<u32>().ok()?)))
            .filter(|&(numerator, denominator)| {
                numerator > 0
                    && (denominator.is_power_of_two()
                        || (numerator, denominator) == (original.numerator, original.denominator))
            })
            .ok_or_else(|| {
                "Enter a time signature as N/D with a power-of-two denominator.".to_owned()
            })?;
        Ok(MeterChange {
            bar,
            numerator,
            denominator,
        })
    }
}
