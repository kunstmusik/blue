//! The timeline owns each press until release or cancellation. Only a click
//! picks a score. Only a completed drag can publish a revision-bound patch.
use super::*;
use blue_data::project::{PlacementEdit, PlacementPatch};

const EDGE: f32 = 5. / 16.;
const DRAG_THRESHOLD: f32 = 5. / 16.;
const MIN_DURATION: f64 = 0.25;

pub(in crate::workbench) struct SetPlacement(pub PlacementPatch);
impl EventEmitter<SetPlacement> for Timeline {}

#[derive(Clone, Copy)]
enum Handle {
    Body,
    Left,
    Right,
}

#[derive(Clone, Copy)]
struct Geometry {
    start: f64,
    duration: f64,
}

#[derive(Clone, Copy)]
enum Phase {
    Pressed,
    Dragging(Option<(PlacementEdit, Geometry)>),
}

pub(super) struct PlacementGesture {
    target: String,
    document: String,
    revision: u32,
    source: Geometry,
    handle: Handle,
    axis: Axis,
    rem: Pixels,
    origin: Point<Pixels>,
    scroll_x: Pixels,
    editable: bool,
    phase: Phase,
    focus: FocusHandle,
    _blur: Subscription,
    _activation: Subscription,
    _escape: Subscription,
}

impl PlacementGesture {
    fn current(&self, project: &Preview, rem: Pixels, header: f32, cx: &App) -> bool {
        rem == self.rem
            && header == self.axis.header
            && (!self.editable || project.can_set_range(cx))
            && project.transport().is_some_and(|t| {
                t.patch.document == self.document && t.patch.revision == self.revision
            })
    }

    fn preview(&self) -> Option<Geometry> {
        match self.phase {
            Phase::Dragging(Some((_, geometry))) => Some(geometry),
            _ => None,
        }
    }

    fn edit(&self, delta: f64, shift: bool, transport: &Transport) -> Option<PlacementEdit> {
        let Geometry { start, duration } = self.source;
        let end = start + duration;
        let original = match self.handle {
            Handle::Body | Handle::Left => start,
            Handle::Right => end,
        };
        if delta == 0. {
            return None;
        }
        let beat = (original + delta).max(0.);
        let beat = if shift {
            beat
        } else {
            transport.snap_beat_at_scale(beat, self.axis.pixels_per_beat())
        };
        // Keep the canvas bounded independently of the authored beat range.
        let min_span = MIN_DURATION.min(duration);
        let (edge, edit) = match self.handle {
            Handle::Body => {
                let start = beat;
                (start, PlacementEdit::Move { start })
            }
            Handle::Left => {
                let start = beat.min((end - min_span).max(start));
                (start, PlacementEdit::ResizeLeft { start })
            }
            Handle::Right => {
                let end = beat.max((start + min_span).min(end));
                (end, PlacementEdit::ResizeRight { end })
            }
        };
        (edge.is_finite() && edge != original).then_some(edit)
    }
}

#[derive(Clone)]
pub(super) struct PlacementHit {
    pub(super) target: String,
    pub(super) axis: Axis,
    pub(super) left: f32,
    pub(super) width: f32,
    pub(super) start: f64,
    pub(super) duration: f64,
}

impl Timeline {
    pub(super) fn placement_input(
        &self,
        el: Stateful<Div>,
        hit: PlacementHit,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let project = self.project.read(cx);
        let edge = EDGE.min(hit.width / 3.);
        // A painted preview can outlive Escape or an undo until the next frame.
        // A new gesture must begin on the canonical snapshot that was painted.
        let preview = self
            .placement
            .as_ref()
            .and_then(PlacementGesture::preview)
            .is_some();
        let base = project.transport().map(|t| t.patch.clone());
        let path = self.path.clone();
        let can_drag = project.can_set_range(cx)
            && hit.start >= 0.
            && hit.start + hit.duration > hit.start
            && (hit.start + hit.duration).is_finite();
        el.cursor_pointer()
            .when(can_drag, |el| {
                el.cursor_move().children([true, false].map(|left| {
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .when(left, |el| el.left_0())
                        .when(!left, |el| el.right_0())
                        .w(rems(edge))
                        .cursor_ew_resize()
                }))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    s.cancel_placement(cx);
                    if preview
                        || s.path != path
                        || s.project.read(cx).transport().map(|t| &t.patch) != base.as_ref()
                    {
                        return;
                    }
                    if s.settle_marker_rename_on_click(window, cx) {
                        return;
                    }
                    s.start_placement(&hit, edge, can_drag, e, window, cx);
                }),
            )
    }

    fn start_placement(
        &mut self,
        hit: &PlacementHit,
        edge: f32,
        can_drag: bool,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = self.project.read(cx);
        let Some(t) = project.transport() else { return };
        let document = t.patch.document.clone();
        let revision = t.patch.revision;
        let editable = can_drag && project.can_set_range(cx);
        let rem = window.rem_size();
        let scroll_x = self.scroll.offset().x;
        let x = (event.position.x - self.scroll.bounds().left() - scroll_x) / rem
            - hit.axis.header
            - hit.left;
        let handle = if x < edge {
            Handle::Left
        } else if x >= hit.width - edge {
            Handle::Right
        } else {
            Handle::Body
        };
        let own_window = window.window_handle();
        let timeline = cx.weak_entity();
        let escape = cx.intercept_keystrokes(move |e, w, cx| {
            if e.keystroke.key == "escape" && w.window_handle() == own_window {
                let _ = timeline.update(cx, |s, cx| {
                    if s.placement.is_some() {
                        s.cancel_placement(cx);
                        cx.stop_propagation();
                    }
                });
            }
        });
        // A pending draft can be picked but cannot be dragged. Keep its
        // editor focused so Cancel returns typing to the same text buffer.
        let focus = if !editable && let Some(current) = window.focused(cx) {
            current
        } else {
            window.focus(&self.placement_focus, cx);
            self.placement_focus.clone()
        };
        self.gesture = None;
        self.marker_activity = None;
        self.placement = Some(PlacementGesture {
            target: hit.target.clone(),
            document,
            revision,
            source: Geometry {
                start: hit.start,
                duration: hit.duration,
            },
            handle,
            axis: hit.axis,
            rem,
            origin: event.position,
            scroll_x,
            editable,
            phase: Phase::Pressed,
            focus: focus.clone(),
            _blur: cx.on_blur(&focus, window, |s, _, cx| s.cancel_placement(cx)),
            _activation: cx.observe_window_activation(window, |s, _, cx| s.cancel_placement(cx)),
            _escape: escape,
        });
    }

    pub(super) fn invalidate_placement(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(gesture) = &self.placement else {
            return;
        };
        // The focus notification can arrive a frame after mouse-up.
        if !gesture.focus.is_focused(window) {
            self.cancel_placement(cx);
            return;
        }
        let rem = window.rem_size();
        let header = Self::header_width(self.scroll.bounds().size.width / rem);
        if !gesture.current(self.project.read(cx), rem, header, cx) {
            self.cancel_placement(cx);
        }
    }

    pub(super) fn cancel_placement(&mut self, cx: &mut Context<Self>) {
        if self.placement.take().is_some() {
            cx.notify();
        }
    }

    fn update_placement(
        &mut self,
        pointer: Point<Pixels>,
        shift: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.invalidate_placement(window, cx);
        let Some(g) = self.placement.as_mut() else {
            return;
        };
        let movement = pointer - g.origin;
        if matches!(g.phase, Phase::Pressed)
            && movement.x.abs().max(movement.y.abs()) <= g.rem * DRAG_THRESHOLD
        {
            return;
        }
        let scroll_delta = g.scroll_x - self.scroll.offset().x;
        let delta = f64::from((movement.x + scroll_delta) / g.rem) * 16. / g.axis.pixels_per_beat();
        let project = self.project.read(cx);
        let edit = project.transport().and_then(|t| {
            if g.editable {
                g.edit(delta, shift, t)
            } else {
                None
            }
        });
        g.phase = Phase::Dragging(edit.and_then(|edit| {
            let (start, duration) = project
                .history()?
                .document()
                .preview_placement(&g.target, edit)
                .ok()??;
            Some((edit, Geometry { start, duration }))
        }));
        cx.notify();
    }

    fn release_placement(&mut self, event: &MouseUpEvent, window: &Window, cx: &mut Context<Self>) {
        if !self.scroll.bounds().contains(&event.position) {
            self.cancel_placement(cx);
            return;
        }
        self.update_placement(event.position, event.modifiers.shift, window, cx);
        let Some(g) = self.placement.take() else {
            return;
        };
        match g.phase {
            Phase::Pressed => cx.emit(PickScore(g.target)),
            Phase::Dragging(Some((edit, _))) => {
                cx.emit(SetPlacement(PlacementPatch::new(
                    g.document, g.revision, g.target, edit,
                )));
            }
            Phase::Dragging(None) => {}
        }
        cx.notify();
    }

    pub(super) fn placement_bounds(&self, item: &TimelineObject) -> (f64, f64) {
        self.placement
            .as_ref()
            .filter(|g| item.target.as_deref() == Some(g.target.as_str()))
            .and_then(PlacementGesture::preview)
            .map_or((item.start_beat, item.duration_beats), |g| {
                (g.start, g.duration)
            })
    }

    pub(super) fn placement_axis(&self) -> Option<Axis> {
        let g = self.placement.as_ref()?;
        let mut axis = g.axis;
        if let Some(Geometry { start, duration }) = g.preview() {
            // Clip the preview at the canvas limit. Release fits the new extent
            // by rebuilding the axis without changing pointer scale mid-drag.
            let ticks = ((start + duration) / axis.interval - axis.first).ceil() as usize;
            axis.ticks = axis.ticks.max(ticks.min(axis.slots() - 1));
        }
        Some(axis)
    }

    pub(super) fn placement_pointer_events(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let timeline = cx.weak_entity();
        // The block changes hitboxes while dragging. Register against the
        // owning window during paint so motion and release survive that change.
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let weak = timeline.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && weak
                            .upgrade()
                            .is_some_and(|t| t.read(cx).placement.is_some())
                    {
                        let _ = weak.update(cx, |s, cx| {
                            if e.dragging() {
                                s.update_placement(e.position, e.modifiers.shift, window, cx);
                            } else {
                                s.cancel_placement(cx);
                            }
                        });
                    }
                });
                let weak = timeline.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                        let _ = weak.update(cx, |s, cx| {
                            if s.placement.is_some() {
                                s.release_placement(e, window, cx);
                                cx.stop_propagation();
                            }
                        });
                    }
                });
                let weak = timeline.clone();
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = weak.update(cx, |s, cx| s.cancel_placement(cx));
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size(px(0.))
    }
}
