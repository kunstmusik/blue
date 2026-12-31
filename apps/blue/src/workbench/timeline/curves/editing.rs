//! Single Line owns a detached press, one preview and a scoped release.
use super::*;
use crate::workbench::timeline::drag::DragGuard;
use blue_data::project::{AutomationEdit, AutomationPatch, Transport};

type CurvePoint = (f64, f64);

#[derive(Clone, Debug, PartialEq, Eq)]
struct LineKey {
    layer: String,
    owner: String,
    parameter: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Span {
    pub(super) start: f64,
    pub(super) end: f64,
}

impl Span {
    fn new(a: f64, b: f64) -> Self {
        Self {
            start: a.min(b),
            end: a.max(b),
        }
    }

    pub(super) fn contains(self, beat: f64) -> bool {
        (self.start..=self.end).contains(&beat)
    }
}

#[derive(Default)]
pub(in crate::workbench::timeline) struct LineEditor {
    selection: Option<LineSelection>,
    drag: Option<Gesture>,
}

struct LineSelection {
    key: LineKey,
    span: Span,
    revision: u32,
}

#[derive(Clone, Default)]
pub(super) struct LineVisual {
    pub(super) points: Option<Rc<Vec<CurvePoint>>>,
    pub(super) point: Option<usize>,
    pub(super) span: Option<Span>,
}

impl LineVisual {
    pub(super) fn points<'a>(&'a self, line: &'a AutomationParameter) -> &'a [CurvePoint] {
        self.points.as_deref().map_or(&line.points, Vec::as_slice)
    }

    pub(super) fn same_geometry(&self, other: &Self) -> bool {
        match (&self.points, &other.points) {
            (Some(old), Some(new)) => Rc::ptr_eq(old, new),
            (None, None) => true,
            _ => false,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct RowSpace {
    pub(super) axis: Axis,
    pub(super) curve: CurveSpace,
    pub(super) origin: Point<Pixels>,
    pub(super) clip: Bounds<Pixels>,
}

impl RowSpace {
    fn matches(self, other: Self) -> bool {
        self.curve == other.curve && self.origin == other.origin && self.clip == other.clip
    }

    fn beat(self, position: Point<Pixels>) -> f64 {
        self.curve.beat(position.x - self.origin.x)
    }

    fn snap(self, beat: f64, transport: &Transport) -> f64 {
        transport.snap_beat_at_scale(beat, self.axis.pixels_per_beat())
    }

    fn value(self, position: Point<Pixels>, line: &AutomationParameter) -> f64 {
        self.curve.value(line, position.y - self.origin.y)
    }

    fn edge(self, span: Span, position: Point<Pixels>) -> Option<f64> {
        let near = |beat| {
            (self.origin.x + self.curve.x(beat) - position.x).abs()
                <= self.curve.rem * crate::style::rem_value(6.)
        };
        match (near(span.start), near(span.end)) {
            (true, false) => Some(span.end),
            (false, true) => Some(span.start),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub(super) struct PressFrame {
    pub(super) row: RowSpace,
    pub(super) host: AnyWindowHandle,
    pub(super) document: String,
    pub(super) revision: u32,
    pub(super) layer: String,
    pub(super) line: Rc<AutomationParameter>,
    pub(super) viewport: Bounds<Pixels>,
    pub(super) scroll: Point<Pixels>,
}

impl PressFrame {
    fn key(&self) -> LineKey {
        LineKey {
            layer: self.layer.clone(),
            owner: self.line.owner.clone(),
            parameter: self.line.id.clone(),
        }
    }

    fn patch(&self, op: AutomationEdit) -> AutomationPatch {
        AutomationPatch {
            document: self.document.clone(),
            revision: self.revision,
            layer: self.layer.clone(),
            op,
        }
    }
}

#[derive(Clone, Copy)]
enum GestureKind {
    Insert(usize),
    Point(usize),
    SelectRange,
    MoveRange(Span),
    ScaleRange { span: Span, anchor: f64 },
    ShiftValues(Span),
}

impl GestureKind {
    fn point(self) -> Option<usize> {
        match self {
            Self::Insert(index) | Self::Point(index) => Some(index),
            _ => None,
        }
    }
}

struct Candidate {
    edit: AutomationEdit,
    points: Rc<Vec<CurvePoint>>,
    span: Option<Span>,
}

struct Gesture {
    frame: PressFrame,
    kind: GestureKind,
    origin: Point<Pixels>,
    span: Option<Span>,
    candidate: Option<Candidate>,
    _guard: DragGuard,
    _escape: Subscription,
}

impl Gesture {
    fn operation(
        &self,
        position: Point<Pixels>,
        transport: &Transport,
    ) -> Option<(AutomationEdit, Option<Span>)> {
        let row = self.frame.row;
        let line = &self.frame.line;
        let owner = line.owner.clone();
        let id = line.id.clone();
        let current = row.snap(row.beat(position), transport);
        let origin = row.snap(row.beat(self.origin), transport);
        let delta = current - origin;
        let edit = match self.kind {
            GestureKind::Insert(index) => AutomationEdit::InsertPoint {
                owner,
                id,
                index,
                time: current,
                value: row.value(position, line),
            },
            GestureKind::Point(index) => {
                if position == self.origin {
                    return None;
                }
                let (time, value) = line.points[index];
                let time = if self.origin.x == position.x {
                    time
                } else {
                    current
                };
                let value = if self.origin.y == position.y {
                    value
                } else {
                    row.value(position, line)
                };
                AutomationEdit::MovePoint {
                    owner,
                    id,
                    index,
                    time,
                    value,
                }
            }
            GestureKind::SelectRange => return None,
            GestureKind::MoveRange(span) => {
                let delta = delta.max(-span.start);
                return Some((
                    AutomationEdit::MoveRange {
                        owner,
                        id,
                        start: span.start,
                        end: span.end,
                        delta,
                    },
                    Some(Span::new(
                        (span.start + delta).max(0.),
                        (span.end + delta).max(0.),
                    )),
                ));
            }
            GestureKind::ScaleRange { span, anchor } => {
                let initial = if anchor == span.start {
                    span.end
                } else {
                    span.start
                };
                let minimum = 5. / row.axis.pixels_per_beat();
                let edge = if delta == 0. {
                    initial
                } else if anchor == span.start {
                    (initial + delta).max(anchor + minimum)
                } else {
                    (initial + delta).min((anchor - minimum).max(0.)).max(0.)
                };
                let factor = (edge - anchor) / (initial - anchor);
                // Same arithmetic as portable range preparation keeps an
                // authored endpoint inside this inclusive display span.
                let transformed = |beat: f64| (anchor + (beat - anchor) * factor).max(0.);
                return Some((
                    AutomationEdit::ScaleRange {
                        owner,
                        id,
                        start: span.start,
                        end: span.end,
                        anchor,
                        factor,
                    },
                    Some(Span::new(transformed(span.start), transformed(span.end))),
                ));
            }
            GestureKind::ShiftValues(span) => {
                let delta = row.value(position, line) - row.value(self.origin, line);
                return Some((
                    AutomationEdit::ShiftRangeValues {
                        owner,
                        id,
                        start: span.start,
                        end: span.end,
                        delta,
                    },
                    Some(span),
                ));
            }
        };
        Some((edit, None))
    }

    fn update(&mut self, position: Point<Pixels>, transport: &Transport) {
        if matches!(self.kind, GestureKind::SelectRange) {
            let snap = |position| {
                self.frame
                    .row
                    .snap(self.frame.row.beat(position), transport)
            };
            self.span = Some(Span::new(snap(self.origin), snap(position)));
            return;
        }
        self.candidate = self
            .operation(position, transport)
            .and_then(|(edit, span)| {
                self.frame.line.preview_points(&edit).ok().map(|points| {
                    let points = self
                        .candidate
                        .as_ref()
                        .filter(|previous| *previous.points == points)
                        .map_or_else(|| Rc::new(points), |previous| previous.points.clone());
                    Candidate { edit, points, span }
                })
            });
    }
}

impl LineEditor {
    pub(in crate::workbench::timeline) fn active(&self) -> bool {
        self.drag.is_some()
    }

    pub(super) fn frame(&self) -> Option<&PressFrame> {
        self.drag.as_ref().map(|drag| &drag.frame)
    }

    pub(super) fn visual(&self, layer: &str, line: &AutomationParameter) -> LineVisual {
        let matches = |key: &LineKey| {
            key.layer == layer && key.owner == line.owner && key.parameter == line.id
        };
        if let Some(drag) = &self.drag
            && drag.frame.layer == layer
            && drag.frame.line.owner == line.owner
            && drag.frame.line.id == line.id
        {
            return LineVisual {
                points: drag
                    .candidate
                    .as_ref()
                    .map(|candidate| candidate.points.clone()),
                span: drag
                    .candidate
                    .as_ref()
                    .and_then(|candidate| candidate.span)
                    .or(drag.span),
                point: drag.kind.point().filter(|&index| {
                    drag.candidate.as_ref().map_or(
                        !matches!(drag.kind, GestureKind::Insert(_)) && index < line.points.len(),
                        |c| index < c.points.len(),
                    )
                }),
            };
        }
        LineVisual {
            span: self
                .selection
                .as_ref()
                .filter(|selection| matches(&selection.key))
                .map(|selection| selection.span),
            ..LineVisual::default()
        }
    }

    pub(super) fn retain_target(&mut self, rows: &HashMap<String, Rc<[CurveLine]>>) {
        if self.selection.as_ref().is_some_and(|selection| {
            let key = &selection.key;
            !rows.get(&key.layer).is_some_and(|lines| {
                lines.iter().any(|line| {
                    line.selected
                        && line.parameter.owner == key.owner
                        && line.parameter.id == key.parameter
                        && line
                            .parameter
                            .points
                            .iter()
                            .any(|p| selection.span.contains(p.0))
                })
            })
        }) {
            self.selection = None;
        }
    }

    fn revalidate_selection(&mut self, revision: Option<u32>) {
        if self
            .selection
            .as_ref()
            .is_some_and(|selection| Some(selection.revision) != revision)
        {
            self.selection = None;
        }
    }

    pub(in crate::workbench::timeline) fn reset(&mut self) {
        self.selection = None;
        self.drag = None;
    }

    fn action_at(
        &self,
        frame: &PressFrame,
        point: Option<usize>,
        event: &MouseDownEvent,
        transport: &Transport,
    ) -> GestureKind {
        let row = frame.row;
        if event.modifiers.shift {
            return GestureKind::SelectRange;
        }
        if let Some(index) = point {
            return GestureKind::Point(index);
        }
        let beat = row.beat(event.position);
        if let Some(selection) = self
            .selection
            .as_ref()
            .filter(|selection| selection.key == frame.key())
        {
            let span = &selection.span;
            if let Some(anchor) = row.edge(*span, event.position) {
                return GestureKind::ScaleRange {
                    span: *span,
                    anchor,
                };
            }
            if span.contains(beat) {
                return if event.modifiers.control || event.modifiers.platform {
                    GestureKind::ShiftValues(*span)
                } else {
                    GestureKind::MoveRange(*span)
                };
            }
        }
        let pressed = row.snap(beat, transport);
        let index = frame.line.points.first().map_or(0, |first| {
            frame
                .line
                .points
                .partition_point(|p| p.0 <= pressed.max(first.0))
        });
        GestureKind::Insert(index)
    }
}

impl Timeline {
    fn line_edit_current(&self, frame: &PressFrame, window: &Window, cx: &App) -> bool {
        let project = self.project.read(cx);
        self.curves.mode == ScoreMode::SingleLine
            && self.curve_host(window, cx)
            && frame.host == window.window_handle()
            && window.rem_size() == frame.row.curve.rem
            && self.scroll.bounds() == frame.viewport
            && self.scroll.offset() == frame.scroll
            && self.automation_quiet_for_follow()
            && !self.inline_draft_blocked(cx)
            && project.can_set_range(cx)
            && project.transport().is_some_and(|transport| {
                transport.patch.document == frame.document
                    && transport.patch.revision == frame.revision
            })
            && !self.marker_renaming()
            && !self.layer_renaming()
            && !self
                .owner
                .upgrade()
                .is_some_and(|owner| owner.read(cx).competing_project_draft(cx))
    }

    fn prepare_line_press(
        &mut self,
        frame: &PressFrame,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.curve_host(window, cx) || frame.host != window.window_handle() {
            return false;
        }
        if self.settle_timeline_draft_on_press(window, cx)
            || !self.line_edit_current(frame, window, cx)
        {
            return false;
        }
        self.gesture = None;
        self.marker_activity = None;
        self.cancel_placement(cx);
        window.focus(&self.placement_focus, cx);
        true
    }

    pub(super) fn press_curve(
        source: &WeakEntity<Self>,
        mut frame: PressFrame,
        point: Option<usize>,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(entity) = source.upgrade() else {
            return;
        };
        let view = entity.read(cx);
        if view.curves.editor.active()
            || view.curves.mode != ScoreMode::SingleLine
            || frame.host != window.window_handle()
            || view.scroll.bounds() != frame.viewport
            || view.scroll.offset() != frame.scroll
            || frame.row.curve.rem != window.rem_size()
        {
            return;
        }
        let Some(revision) = Self::prepare_press(
            source,
            PressTarget::SharedTextOnly,
            &frame.document,
            frame.revision,
            window,
            cx,
        ) else {
            return;
        };
        if revision != frame.revision {
            let view = entity.read(cx);
            if !view.matching_press_axis(frame.row.axis, window, cx)
                || !view.project.read(cx).history().is_some_and(|history| {
                    let snapshot = history.document().automation_snapshot();
                    Catalog::new(snapshot, &view.groups)
                        .curve_rows()
                        .any(|(id, lines)| {
                            id == frame.layer
                                && lines
                                    .iter()
                                    .any(|line| line.selected && line.parameter == frame.line)
                        })
                })
            {
                crate::workbench::files::alert(
                    "The automation curve changed. Click it again.",
                    window,
                    cx,
                );
                return;
            }
            frame.revision = revision;
        }
        entity.update(cx, |view, cx| {
            view.start_curve(frame, point, event, window, cx)
        });
    }

    fn start_curve(
        &mut self,
        frame: PressFrame,
        point: Option<usize>,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.curves.editor.active()
            || point.is_some_and(|index| index >= frame.line.points.len())
            || !self.prepare_line_press(&frame, window, cx)
        {
            return;
        }
        let Some(transport) = self.project.read(cx).transport() else {
            return;
        };
        if event.button == MouseButton::Right {
            if let Some(index) = point.filter(|&index| index > 0) {
                let edit = AutomationEdit::DeletePoint {
                    owner: frame.line.owner.clone(),
                    id: frame.line.id.clone(),
                    index,
                };
                if self.checked_line_candidate(&frame, edit.clone(), cx) {
                    self.curves.editor.selection = None;
                    self.publish_line(frame, edit, cx);
                }
            }
            return;
        }
        let kind = self
            .curves
            .editor
            .action_at(&frame, point, event, transport);
        // Check ownership once before installing the detached drag. A no-op
        // point move is enough to check a nonempty line for range selection.
        let initial = frame.line.points.first().copied().map_or_else(
            || AutomationEdit::InsertPoint {
                owner: frame.line.owner.clone(),
                id: frame.line.id.clone(),
                index: 0,
                time: 0.,
                value: frame.line.fixed,
            },
            |(time, value)| AutomationEdit::MovePoint {
                owner: frame.line.owner.clone(),
                id: frame.line.id.clone(),
                index: 0,
                time,
                value,
            },
        );
        if !self.checked_line_candidate(&frame, initial, cx) {
            return;
        }
        let timeline = cx.weak_entity();
        let host = frame.host;
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape"
                && !event.keystroke.modifiers.shift
                && window.window_handle() == host
            {
                let _ = timeline.update(cx, |view, cx| {
                    if view.curves.editor.active() {
                        view.cancel_curve_gesture(cx);
                        cx.stop_propagation();
                    }
                });
            }
        });
        let span = match kind {
            GestureKind::MoveRange(span)
            | GestureKind::ShiftValues(span)
            | GestureKind::ScaleRange { span, .. } => Some(span),
            _ => None,
        };
        let mut drag = Gesture {
            frame,
            origin: event.position,
            kind,
            candidate: None,
            span,
            _guard: DragGuard::new(
                &self.placement_focus,
                window,
                cx,
                Self::cancel_curve_gesture,
            ),
            _escape: escape,
        };
        if let Some(transport) = self.project.read(cx).transport() {
            drag.update(event.position, transport);
        }
        self.curves.editor.drag = Some(drag);
        cx.notify();
    }

    fn checked_line_candidate(&self, frame: &PressFrame, edit: AutomationEdit, cx: &App) -> bool {
        self.project.read(cx).history().is_some_and(|history| {
            history
                .document()
                .preview_automation_points(&frame.patch(edit))
                .is_ok()
        })
    }

    fn publish_line(&self, frame: PressFrame, edit: AutomationEdit, cx: &mut Context<Self>) {
        cx.emit(super::super::AutomationRequest {
            patch: frame.patch(edit),
            host: frame.host,
            moving: false,
        });
    }

    pub(super) fn move_curve(
        &mut self,
        position: Point<Pixels>,
        frame: &CurveFrame,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.curve_gesture_current(frame, window, cx) {
            self.cancel_curve_gesture(cx);
            return;
        }
        if let Some(drag) = &mut self.curves.editor.drag
            && let Some(transport) = self.project.read(cx).transport()
        {
            drag.update(position, transport);
            cx.notify();
        }
    }

    pub(super) fn release_curve(
        &mut self,
        position: Point<Pixels>,
        frame: &CurveFrame,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.curve_gesture_current(frame, window, cx) {
            self.cancel_curve_gesture(cx);
            return;
        }
        let Some(mut drag) = self.curves.editor.drag.take() else {
            return;
        };
        let Some(transport) = self.project.read(cx).transport() else {
            return;
        };
        self.curves.pointer.set(Some((drag.frame.host, position)));
        drag.update(position, transport);
        if matches!(drag.kind, GestureKind::SelectRange) {
            self.curves.editor.selection = drag
                .span
                .filter(|span| {
                    span.start < span.end
                        && drag.frame.line.points.iter().any(|p| span.contains(p.0))
                })
                .map(|span| LineSelection {
                    key: drag.frame.key(),
                    span,
                    revision: drag.frame.revision,
                });
        } else if let Some(candidate) = drag.candidate
            && self.checked_line_candidate(&drag.frame, candidate.edit.clone(), cx)
        {
            let changed = *candidate.points != drag.frame.line.points;
            self.curves.editor.selection = candidate
                .span
                .filter(|span| {
                    matches!(drag.kind, GestureKind::ShiftValues(_))
                        && candidate.points.iter().any(|p| span.contains(p.0))
                })
                .map(|span| LineSelection {
                    key: drag.frame.key(),
                    span,
                    revision: drag.frame.revision.saturating_add(u32::from(changed)),
                });
            self.publish_line(drag.frame, candidate.edit, cx);
        }
        cx.notify();
    }

    fn curve_gesture_current(&self, frame: &CurveFrame, window: &Window, cx: &App) -> bool {
        self.curves.editor.frame().is_some_and(|press| {
            self.line_edit_current(press, window, cx)
                && frame.visible.borrow().iter().any(|row| {
                    row.id == press.layer
                        && row.space.matches(press.row)
                        && row.drawing.lines.iter().any(|line| {
                            line.selected
                                && line.parameter.id == press.line.id
                                && line.parameter.owner == press.line.owner
                        })
                })
        })
    }

    pub(in crate::workbench::timeline) fn invalidate_curve_gesture(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let revision = self.project.read(cx).transport().map(|t| t.patch.revision);
        self.curves.editor.revalidate_selection(revision);
        if self
            .curves
            .editor
            .frame()
            .is_some_and(|frame| !self.line_edit_current(frame, window, cx))
        {
            self.cancel_curve_gesture(cx);
        }
    }

    pub(in crate::workbench) fn cancel_curve_gesture(&mut self, cx: &mut Context<Self>) {
        if self.curves.editor.drag.take().is_some() {
            self.curves.clear_pointer();
            cx.notify();
        }
    }
}

pub(super) fn capture(
    frame: &Rc<CurveFrame>,
    timeline: &WeakEntity<Timeline>,
    window: &mut Window,
) {
    let host = window.window_handle();
    let target = timeline.clone();
    let move_frame = frame.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture
            && target.upgrade().is_some_and(|view| {
                view.read(cx)
                    .curves
                    .editor
                    .frame()
                    .is_some_and(|frame| frame.host == host)
            })
        {
            let _ = target.update(cx, |view, cx| {
                if event.dragging() {
                    view.move_curve(event.position, &move_frame, window, cx);
                } else {
                    view.cancel_curve_gesture(cx);
                }
            });
            cx.stop_propagation();
        }
    });
    let target = timeline.clone();
    let release_frame = frame.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture
            && event.button == MouseButton::Left
            && target.upgrade().is_some_and(|view| {
                view.read(cx)
                    .curves
                    .editor
                    .frame()
                    .is_some_and(|frame| frame.host == host)
            })
        {
            let _ = target.update(cx, |view, cx| {
                view.release_curve(event.position, &release_frame, window, cx);
            });
            cx.stop_propagation();
        }
    });
    let target = timeline.clone();
    window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture
            && target.upgrade().is_some_and(|view| {
                view.read(cx)
                    .curves
                    .editor
                    .frame()
                    .is_some_and(|frame| frame.host == host)
            })
        {
            let _ = target.update(cx, |view, cx| view.cancel_curve_gesture(cx));
        }
    });
}
