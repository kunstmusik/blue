//! Multi Line owns a measured marquee, a detached transform and its scroll loop.
mod surface;
#[cfg(test)]
mod tests;

use super::*;
use blue_data::project::{
    AutomationRangePatch, AutomationRangePreview, AutomationRangeRow, AutomationRangeTransform,
    AutomationScaleEdge,
};
use std::cell::RefCell;

type CurvePoints = Rc<Vec<(f64, f64)>>;
pub(super) type CurvePreviews = Rc<HashMap<String, CurvePoints>>;

#[derive(Clone)]
pub(super) struct RangeItem {
    pub(super) target: String,
    pub(super) start: f64,
    pub(super) duration: f64,
}

#[derive(Clone)]
struct Row {
    target: AutomationRangeRow,
    bounds: Bounds<Pixels>,
    items: Vec<RangeItem>,
}

#[derive(Clone, Default)]
pub(super) struct RangeLayout(Rc<RefCell<Vec<Row>>>);

#[derive(Clone)]
struct Scope {
    host: AnyWindowHandle,
    document: String,
    revision: u32,
    path: Vec<PlacementKey>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    start: f64,
    end: f64,
}

impl Span {
    fn new(a: f64, b: f64) -> Self {
        Self {
            start: a.min(b),
            end: a.max(b),
        }
    }

    fn intersects(self, item: &RangeItem) -> bool {
        item.duration > 0. && item.start < self.end && item.start + item.duration > self.start
    }
}

#[derive(Clone)]
struct Selection {
    scope: Scope,
    span: Span,
    rows: Vec<AutomationRangeRow>,
    placements: Vec<String>,
}

#[derive(Clone)]
struct Frame {
    scope: Scope,
    space: DragSpace,
    viewport: Bounds<Pixels>,
    window_size: Size<Pixels>,
    offset: Point<Pixels>,
    rows: Rc<[Row]>,
}

impl Frame {
    fn beat(&self, x: Pixels, offset: Point<Pixels>) -> f64 {
        let axis = self.space.axis;
        let origin = self.rows[0].bounds.left() + (offset.x - self.offset.x);
        let spacing = f64::from(f32::from(self.space.rem * axis.spacing));
        let x = f64::from(f32::from(x - origin));
        let ticks = (x / spacing).clamp(0., f64::from(axis.width() / axis.spacing));
        ((axis.first + ticks) * axis.interval).clamp(0., f64::MAX)
    }

    fn x(&self, beat: f64) -> Pixels {
        self.rows[0].bounds.left() + self.space.rem * self.space.axis.x(beat)
    }

    fn edge_pad(&self, width: Pixels) -> Pixels {
        (self.space.rem * crate::style::rem_value(6.)).min(width / 2.)
    }

    fn marquee(&self, selection: &Selection) -> Option<Bounds<Pixels>> {
        let rows = &selection.rows;
        let mut selected = self
            .rows
            .iter()
            .filter(|row| rows.iter().any(|r| row.target.layer == r.layer));
        let first = selected.next()?;
        let last = selected.next_back().unwrap_or(first);
        let left = self.x(selection.span.start);
        Some(Bounds::from_corners(
            point(left, first.bounds.top()),
            point(
                self.x(selection.span.end).max(left + px(1.)),
                last.bounds.bottom(),
            ),
        ))
    }

    fn select(
        &self,
        origin_y: Pixels,
        end_y: Pixels,
        span: Span,
        include_placements: bool,
    ) -> Selection {
        let min = origin_y.min(end_y);
        let max = origin_y.max(end_y);
        let mut rows = Vec::new();
        let mut placements = Vec::new();
        for row in &self.rows[..] {
            if row.bounds.top() < max && row.bounds.bottom() > min {
                rows.push(row.target.clone());
                if include_placements && span.start < span.end {
                    placements.extend(
                        row.items
                            .iter()
                            .filter(|item| span.intersects(item))
                            .map(|item| item.target.clone()),
                    );
                }
            }
        }
        Selection {
            scope: self.scope.clone(),
            span,
            rows,
            placements,
        }
    }

    fn drag_kind(&self, selection: Option<&Selection>, at: Point<Pixels>) -> Kind {
        let Some(rect) = selection.and_then(|selection| self.marquee(selection)) else {
            return Kind::Select;
        };
        let pad = self.edge_pad(rect.size.width);
        if at.y >= rect.top() && at.y <= rect.bottom() {
            let left = (at.x - rect.left()).abs() <= pad;
            let right = (at.x - rect.right()).abs() <= pad;
            match (left, right) {
                (true, false) => return Kind::Scale(AutomationScaleEdge::Left),
                (false, true) => return Kind::Scale(AutomationScaleEdge::Right),
                _ if rect.contains(&at) => return Kind::Move,
                _ => {}
            }
        }
        Kind::Select
    }
}

#[derive(Default)]
pub(super) struct MultiLine {
    selection: Option<Selection>,
    gesture: Option<Gesture>,
    serial: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Select,
    Move,
    Scale(AutomationScaleEdge),
}

#[derive(Clone, Copy)]
struct Pointer {
    position: Point<Pixels>,
    modifiers: Modifiers,
}

struct Gesture {
    serial: u64,
    frame: Frame,
    kind: Kind,
    origin: Pointer,
    last: Pointer,
    position: Point<Pixels>,
    selection: Option<Selection>,
    candidate: Option<Candidate>,
    scrolling: bool,
    _guard: DragGuard,
    _escape: Subscription,
}

struct Candidate {
    patch: AutomationRangePatch,
    destination: Span,
    lines: HashMap<String, CurvePreviews>,
    placements: HashMap<String, (f64, f64)>,
}

impl Candidate {
    fn new(patch: AutomationRangePatch, prepared: AutomationRangePreview) -> Self {
        let mut lines = HashMap::<_, HashMap<_, _>>::new();
        for line in prepared.lines {
            lines
                .entry(line.layer)
                .or_default()
                .insert(line.id, Rc::new(line.points));
        }
        let placements = prepared
            .placements
            .into_iter()
            .map(|item| (item.target, (item.start_beat, item.duration_beats)))
            .collect();
        Self {
            patch,
            destination: Span::new(prepared.start, prepared.end),
            lines: lines
                .into_iter()
                .map(|(id, lines)| (id, Rc::new(lines)))
                .collect(),
            placements,
        }
    }
}

impl Gesture {
    fn update(
        &mut self,
        pointer: Pointer,
        transport: &Transport,
        doc: &blue_data::project::ProjectDocument,
    ) {
        self.last = pointer;
        let snap = |pointer: Pointer, offset| {
            let beat = self.frame.beat(pointer.position.x, offset);
            if pointer.modifiers.control || pointer.modifiers.platform {
                beat
            } else {
                transport.snap_beat_at_scale(beat, self.frame.space.axis.pixels_per_beat())
            }
        };
        let start = snap(self.origin, self.frame.offset);
        let stationary_x =
            pointer.position.x == self.origin.position.x && self.position.x == self.frame.offset.x;
        let current = if stationary_x {
            start
        } else {
            snap(pointer, self.position)
        };
        if self.kind == Kind::Select {
            self.selection = Some(self.frame.select(
                self.origin.position.y,
                pointer.position.y - (self.position.y - self.frame.offset.y),
                Span::new(start, current),
                pointer.modifiers.shift || self.origin.modifiers.shift,
            ));
            return;
        }
        let Some(selection) = &self.selection else {
            return;
        };
        let span = selection.span;
        let transform = match self.kind {
            Kind::Select => unreachable!("selection handled before transformation"),
            Kind::Move => AutomationRangeTransform::Move {
                delta: current - start,
            },
            Kind::Scale(edge) => {
                let minimum = 5. / self.frame.space.axis.pixels_per_beat();
                let width = span.end - span.start;
                let factor = if stationary_x {
                    1.
                } else {
                    match edge {
                        AutomationScaleEdge::Left => {
                            (span.end - current.min(span.end - minimum).max(0.)) / width
                        }
                        AutomationScaleEdge::Right => {
                            (current.max(span.start + minimum) - span.start) / width
                        }
                    }
                };
                AutomationRangeTransform::Scale { edge, factor }
            }
        };
        let patch = doc.automation_range_patch(
            span.start,
            span.end,
            selection.rows.clone(),
            selection.placements.clone(),
            transform,
        );
        if self
            .candidate
            .as_ref()
            .is_some_and(|candidate| candidate.patch == patch)
        {
            return;
        }
        self.candidate = doc
            .preview_automation_range(&patch)
            .ok()
            .map(|preview| Candidate::new(patch, preview));
    }
}

impl MultiLine {
    pub(super) fn axis(&self) -> Option<Axis> {
        self.gesture.as_ref().map(|drag| drag.frame.space.axis)
    }

    pub(super) fn active(&self) -> bool {
        self.gesture.is_some()
    }

    fn displayed(&self) -> Option<&Selection> {
        self.gesture
            .as_ref()
            .and_then(|drag| drag.selection.as_ref())
            .or(self.selection.as_ref())
    }

    fn visual_selection(&self) -> Option<Selection> {
        let mut selection = self.displayed()?.clone();
        if let Some(candidate) = self
            .gesture
            .as_ref()
            .and_then(|drag| drag.candidate.as_ref())
        {
            selection.span = candidate.destination;
        }
        Some(selection)
    }

    pub(super) fn selected(&self, item: &str) -> bool {
        self.displayed()
            .is_some_and(|selection| selection.placements.iter().any(|id| id == item))
    }

    pub(super) fn bounds(&self, id: &str, original: (f64, f64)) -> (f64, f64) {
        self.gesture
            .as_ref()
            .and_then(|drag| drag.candidate.as_ref())
            .and_then(|candidate| candidate.placements.get(id).copied())
            .unwrap_or(original)
    }

    pub(super) fn curves(&self, row: &str) -> Option<CurvePreviews> {
        self.gesture
            .as_ref()
            .and_then(|drag| drag.candidate.as_ref())
            .and_then(|candidate| candidate.lines.get(row).cloned())
    }
}

pub(in crate::workbench) struct RangeRequest {
    pub(in crate::workbench) patch: AutomationRangePatch,
    pub(in crate::workbench) host: AnyWindowHandle,
    selection: Selection,
    frame: Frame,
    offset: Point<Pixels>,
    serial: u64,
}

impl EventEmitter<RangeRequest> for Timeline {}

impl Timeline {
    fn multi_scope_current(&self, scope: &Scope, window: &Window, cx: &App) -> bool {
        let project = self.project.read(cx);
        self.curves.mode == curves::ScoreMode::MultiLine
            && scope.host == window.window_handle()
            && scope.path == self.path
            && self.curve_host(window, cx)
            && project.can_set_range(cx)
            && project.transport().is_some_and(|t| {
                t.patch.document == scope.document && t.patch.revision == scope.revision
            })
            && !self.inline_draft_blocked(cx)
            && !self.marker_renaming()
            && !self.layer_renaming()
            && !self
                .owner
                .upgrade()
                .is_some_and(|owner| owner.read(cx).competing_project_draft(cx))
    }

    fn multi_frame_current(
        &self,
        frame: &Frame,
        offset: Point<Pixels>,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.multi_scope_current(&frame.scope, window, cx)
            && window.rem_size() == frame.space.rem
            && window.viewport_size() == frame.window_size
            && self.scroll.bounds() == frame.viewport
            && self.scroll.offset() == offset
    }

    pub(super) fn invalidate_multi_line(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self
            .multi
            .gesture
            .as_ref()
            .is_some_and(|drag| !self.multi_frame_current(&drag.frame, drag.position, window, cx))
        {
            self.cancel_multi_line(cx);
        }
        if self.multi.selection.as_ref().is_some_and(|range| {
            self.curves.mode != curves::ScoreMode::MultiLine
                || !self.project.read(cx).transport().is_some_and(|t| {
                    t.patch.document == range.scope.document
                        && t.patch.revision == range.scope.revision
                })
        }) {
            self.multi.selection = None;
        }
    }

    pub(in crate::workbench) fn cancel_multi_line(&mut self, cx: &mut Context<Self>) {
        self.multi.serial = self.multi.serial.wrapping_add(1);
        if self.multi.gesture.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn reset_multi_line(&mut self, cx: &mut Context<Self>) {
        self.cancel_multi_line(cx);
        if self.multi.selection.take().is_some() {
            cx.notify();
        }
    }

    pub(in crate::workbench) fn range_request_current(
        &self,
        request: &RangeRequest,
        window: &Window,
        cx: &App,
    ) -> bool {
        let project = self.project.read(cx);
        self.curves.mode == curves::ScoreMode::MultiLine
            && self.multi.serial == request.serial
            && !self.multi.active()
            && request.frame.scope.path == self.path
            && !self.marker_renaming()
            && !self.layer_renaming()
            && project.can_set_range(cx)
            && project.transport().is_some_and(|t| {
                t.patch.document == request.patch.document
                    && t.patch.revision == request.patch.revision
            })
            && window.rem_size() == request.frame.space.rem
            && window.viewport_size() == request.frame.window_size
            && self.scroll.bounds() == request.frame.viewport
            && self.scroll.offset() == request.offset
    }

    pub(in crate::workbench) fn retain_transformed_range(
        &mut self,
        request: &RangeRequest,
        cx: &mut Context<Self>,
    ) {
        let Some(transport) = self.project.read(cx).transport() else {
            return;
        };
        if self.curves.mode != curves::ScoreMode::MultiLine
            || transport.patch.document != request.patch.document
        {
            return;
        }
        let mut selection = request.selection.clone();
        selection.scope.revision = transport.patch.revision;
        self.multi.selection = Some(selection);
        cx.notify();
    }

    fn begin_multi_line(
        &mut self,
        frame: Frame,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.multi.active()
            || self.settle_timeline_draft_on_press(window, cx)
            || !self.multi_frame_current(&frame, frame.offset, window, cx)
        {
            return;
        }
        self.gesture = None;
        self.marker_activity = None;
        self.cancel_placement(cx);
        window.focus(&self.placement_focus, cx);
        let kind = frame.drag_kind(self.multi.selection.as_ref(), event.position);
        let timeline = cx.weak_entity();
        let host = frame.scope.host;
        let escape = cx.intercept_keystrokes(move |event, w, cx| {
            if event.keystroke.key == "escape"
                && !event.keystroke.modifiers.shift
                && w.window_handle() == host
            {
                let _ = timeline.update(cx, |view, cx| {
                    if view.multi.active() {
                        view.cancel_multi_line(cx);
                        cx.stop_propagation();
                    }
                });
            }
        });
        self.multi.serial = self.multi.serial.wrapping_add(1);
        let origin = Pointer {
            position: event.position,
            modifiers: event.modifiers,
        };
        self.multi.gesture = Some(Gesture {
            serial: self.multi.serial,
            position: frame.offset,
            frame,
            kind,
            origin,
            last: origin,
            selection: self.multi.selection.clone(),
            candidate: None,
            scrolling: false,
            _guard: DragGuard::new(&self.placement_focus, window, cx, Self::cancel_multi_line),
            _escape: escape,
        });
        self.update_multi_line(origin, window, cx);
    }

    fn update_multi_line(&mut self, pointer: Pointer, window: &Window, cx: &mut Context<Self>) {
        self.invalidate_multi_line(window, cx);
        if let Some(drag) = &mut self.multi.gesture {
            let project = self.project.read(cx);
            if let (Some(history), Some(transport)) = (project.history(), project.transport()) {
                drag.update(pointer, transport, history.document());
                self.queue_multi_scroll(window, cx);
                cx.notify();
            }
        }
    }

    fn finish_multi_line(&mut self, pointer: Pointer, window: &Window, cx: &mut Context<Self>) {
        self.invalidate_multi_line(window, cx);
        let Some(mut drag) = self.multi.gesture.take() else {
            return;
        };
        let project = self.project.read(cx);
        if let (Some(history), Some(transport)) = (project.history(), project.transport()) {
            drag.update(pointer, transport, history.document());
        }
        if drag.kind == Kind::Select {
            self.multi.selection = drag.selection.filter(|selection| {
                !selection.rows.is_empty() && selection.span.start < selection.span.end
            });
        } else if let Some(mut selection) = drag.selection
            && let Some(candidate) = drag.candidate
        {
            selection.span = candidate.destination;
            if candidate.patch.start != selection.span.start
                || candidate.patch.end != selection.span.end
            {
                cx.emit(RangeRequest {
                    patch: candidate.patch,
                    host: drag.frame.scope.host,
                    selection,
                    frame: drag.frame,
                    offset: drag.position,
                    serial: drag.serial,
                });
            }
        }
        cx.notify();
    }

    fn queue_multi_scroll(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.multi.gesture else {
            return;
        };
        if drag.scrolling || next_offset(drag, self.scroll.max_offset()) == drag.position {
            return;
        }
        drag.scrolling = true;
        let serial = drag.serial;
        let timeline = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = timeline.update(cx, |view, cx| view.tick_multi_scroll(serial, window, cx));
        });
    }

    fn tick_multi_scroll(&mut self, serial: u64, window: &Window, cx: &mut Context<Self>) {
        if self
            .multi
            .gesture
            .as_ref()
            .is_none_or(|drag| drag.serial != serial)
        {
            return;
        }
        self.invalidate_multi_line(window, cx);
        let Some(drag) = &mut self.multi.gesture else {
            return;
        };
        drag.scrolling = false;
        let next = next_offset(drag, self.scroll.max_offset());
        if next == drag.position {
            return;
        }
        drag.position = next;
        let pointer = drag.last;
        self.scroll.set_offset(next);
        self.sync_scrolls();
        self.update_multi_line(pointer, window, cx);
    }
}

fn next_offset(drag: &Gesture, limit: Point<Pixels>) -> Point<Pixels> {
    let view = drag.frame.viewport;
    let rem = drag.frame.space.rem;
    let x = drag.last.position.x;
    let pad = (rem * crate::style::rem_value(40.)).min(view.size.width / 3.);
    let speed = rem * crate::style::rem_value(8.);
    let advance = if x < view.left() + pad {
        speed
    } else if x > view.right() - pad {
        -speed
    } else {
        px(0.)
    };
    point(
        (drag.position.x + advance).clamp(-limit.x, px(0.)),
        drag.position.y,
    )
}
