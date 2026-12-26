//! The timeline owns each press through release or cancellation. Sanctioned
//! moves publish one operation from the revision captured at the press.
use super::{selection::*, *};
use blue_data::project::{
    LayerKey, PlacementEdit, PlacementPatch, SelectionEdit, SelectionMove, SelectionPatch,
};

const EDGE: f32 = crate::style::rem_value(5.);
const MIN_DURATION: f64 = 0.25;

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

enum Press {
    Block {
        hit: PlacementHit,
        handle: Handle,
        shift: bool,
        click_count: usize,
        editable: bool,
    },
    Marquee {
        additive: bool,
        paste: Option<PastePoint>,
    },
}

enum Preview {
    Placement {
        edit: PlacementEdit,
        target: String,
        geometry: Geometry,
    },
    Group {
        delta: f64,
        placements: HashMap<String, MovePreview>,
    },
    Marquee(Bounds<Pixels>),
}

struct MovePreview {
    layer: LayerKey,
    geometry: Geometry,
}

pub(super) struct PlacementGesture {
    press: Press,
    base: TransportPatch,
    path: Vec<PlacementKey>,
    space: DragSpace,
    viewport: Bounds<Pixels>,
    origin: Point<Pixels>,
    scroll: Point<Pixels>,
    rows: Vec<ScoreRow>,
    selection: Vec<String>,
    editor_revision: u64,
    dragged: bool,
    preview: Option<Preview>,
    focus: FocusHandle,
    _guard: DragGuard,
    _escape: Subscription,
}

impl PlacementGesture {
    fn current(&self, timeline: &Timeline, window: &Window, cx: &App) -> bool {
        let project = timeline.project.read(cx);

        self.focus.is_focused(window)
            && self.path == timeline.path
            && self.space.rem == window.rem_size()
            && self.viewport == timeline.scroll.bounds()
            && (!matches!(self.press, Press::Block { editable: true, .. })
                || project.can_set_range(cx))
            && project.transport().is_some_and(|t| t.patch == self.base)
            && project.score_selection() == self.selection
            && project.editor_revision() == self.editor_revision
    }

    fn preview(
        &self,
        pointer: Point<Pixels>,
        shift: bool,
        timeline: &Timeline,
        cx: &App,
    ) -> Option<Preview> {
        let scroll_delta = self.scroll - timeline.scroll.offset();
        let movement = pointer - self.origin + scroll_delta;
        let corrected = pointer + scroll_delta;
        let project = timeline.project.read(cx);
        let transport = project.transport()?;
        let document = project.history()?.document();
        let delta = f64::from(movement.x / self.space.rem) * f64::from(crate::style::BASE_REM)
            / self.space.axis.pixels_per_beat();
        let snap = |beat: f64| {
            if shift {
                beat
            } else {
                transport.snap_beat_at_scale(beat, self.space.axis.pixels_per_beat())
            }
        };
        let Press::Block {
            hit,
            handle,
            editable,
            ..
        } = &self.press
        else {
            return Some(Preview::Marquee(spanning(self.origin, corrected)));
        };
        if !editable
            || (self.selection.contains(&hit.target)
                && self.selection.iter().any(|id| id.starts_with("clip:")))
        {
            return None;
        }
        if matches!(handle, Handle::Body) && hit.layer.is_some() {
            return self.move_preview(hit, delta, corrected, snap, document);
        }
        let Geometry { start, duration } = hit.geometry;
        let end = start + duration;
        let original = match handle {
            Handle::Body | Handle::Left => start,
            Handle::Right => end,
        };
        if delta == 0. {
            return None;
        }
        let beat = snap((original + delta).max(0.));
        let min_span = MIN_DURATION.min(duration);
        let edit = match handle {
            Handle::Body => PlacementEdit::Move { start: beat },
            Handle::Left => PlacementEdit::ResizeLeft {
                start: beat.min((end - min_span).max(start)),
            },
            Handle::Right => PlacementEdit::ResizeRight {
                end: beat.max((start + min_span).min(end)),
            },
        };
        let (start, duration) = document.preview_placement(&hit.target, edit).ok()??;
        Some(Preview::Placement {
            edit,
            target: hit.target.clone(),
            geometry: Geometry { start, duration },
        })
    }

    fn move_preview(
        &self,
        hit: &PlacementHit,
        delta: f64,
        pointer: Point<Pixels>,
        snap: impl Fn(f64) -> f64,
        document: &blue_data::project::ProjectDocument,
    ) -> Option<Preview> {
        let from = self
            .rows
            .iter()
            .position(|row| Some(&row.layer) == hit.layer.as_ref())?;
        let to = self.rows.iter().position(|row| {
            pointer.x >= row.bounds.left()
                && pointer.y >= row.bounds.top()
                && pointer.y < row.bounds.bottom()
        })?;
        let offset = to as isize - from as isize;
        let selected: HashSet<_> = self.selection.iter().map(String::as_str).collect();
        let move_group = selected.contains(hit.target.as_str());
        let sources = self.rows.iter().enumerate().flat_map(|(i, row)| {
            let selected = &selected;
            row.bars.iter().filter_map(move |bar| {
                (bar.target == hit.target || (move_group && selected.contains(bar.target.as_str())))
                    .then_some((i, bar))
            })
        });
        let earliest = sources.clone().map(|(_, b)| b.start).reduce(f64::min)?;
        let delta = if delta == 0. {
            0.
        } else {
            snap((earliest + delta).max(0.)) - earliest
        };
        let mut changed = false;
        let mut placements = HashMap::new();
        for (i, source) in sources {
            let destination = self.rows.get(i.checked_add_signed(offset)?)?;
            if !destination.eligible || (destination.track && !source.accepts_track) {
                return None;
            }
            let geometry = match document
                .preview_placement(
                    &source.target,
                    PlacementEdit::Move {
                        start: source.start + delta,
                    },
                )
                .ok()?
            {
                Some((start, duration)) => {
                    changed = true;
                    Geometry { start, duration }
                }
                None => Geometry {
                    start: source.start,
                    duration: source.duration,
                },
            };
            changed |= offset != 0;
            placements.insert(
                source.target.clone(),
                MovePreview {
                    layer: destination.layer.clone(),
                    geometry,
                },
            );
        }
        if !changed {
            return None;
        }
        if !hit.target.starts_with("placement:") && offset == 0 && placements.len() == 1 {
            let moved = placements.remove(&hit.target)?;
            return Some(Preview::Placement {
                edit: PlacementEdit::Move {
                    start: earliest + delta,
                },
                target: hit.target.clone(),
                geometry: moved.geometry,
            });
        }
        Some(Preview::Group { delta, placements })
    }

    fn append_marquee_hits(&self, bounds: Bounds<Pixels>, selected: &mut Vec<String>) {
        if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
            return;
        }
        for bar in self.rows.iter().flat_map(|row| &row.bars) {
            if bounds.intersects(&bar.bounds) && !selected.contains(&bar.target) {
                selected.push(bar.target.clone());
            }
        }
    }
}

#[derive(Clone)]
pub(super) struct PlacementHit {
    pub(super) target: String,
    pub(super) layer: Option<LayerKey>,
    key: PlacementKey,
    nested: bool,
    pub(super) axis: Axis,
    pub(super) left: f32,
    pub(super) width: f32,
    geometry: Geometry,
}

impl PlacementHit {
    pub(super) fn new(
        target: String,
        object: (PlacementKey, bool),
        layer: Option<LayerKey>,
        axis: Axis,
        left: f32,
        width: f32,
        (start, duration): (f64, f64),
    ) -> Self {
        let (key, nested) = object;
        Self {
            target,
            layer,
            key,
            nested,
            axis,
            left,
            width,
            geometry: Geometry { start, duration },
        }
    }
}

impl Timeline {
    pub(super) fn placement_input(
        &self,
        el: Stateful<Div>,
        hit: PlacementHit,
        layout: &ScoreLayout,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let project = self.project.read(cx);
        let edge = if hit.target.starts_with("placement:") {
            0.
        } else {
            EDGE.min(hit.width / 3.)
        };
        let prev = self.placement.is_some();
        let base = project.transport().map(|t| t.patch.clone());
        let path = self.path.clone();
        let layout = layout.clone();
        let Geometry { start, duration } = hit.geometry;
        let timeline = cx.weak_entity();
        let selected = project.score_selection().contains(&hit.target)
            || project.selected_score() == Some(hit.target.as_str());
        let can_drag = project.can_prepare_edit()
            && start >= 0.
            && start + duration > start
            && (start + duration).is_finite();
        el.cursor_pointer()
            .when(can_drag, |el| {
                el.cursor_move()
                    .children([true, false].into_iter().filter(|_| edge > 0.).map(|left| {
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
            .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                let mut base = base.clone();
                if selected
                    && can_drag
                    && let Some(patch) = &mut base
                {
                    let Some(revision) = Timeline::prepare_press(
                        &timeline,
                        crate::workbench::timeline::PressTarget::Geometry,
                        &patch.document,
                        patch.revision,
                        window,
                        cx,
                    ) else {
                        return;
                    };
                    patch.revision = revision;
                }
                let _ = timeline.update(cx, |s, cx| {
                    s.cancel_placement(cx);
                    if !s.placement_mode()
                        || prev
                        || s.path != path
                        || s.project.read(cx).transport().map(|t| &t.patch) != base.as_ref()
                        || s.settle_timeline_draft_on_press(window, cx)
                    {
                        return;
                    }
                    // A plain press on another object must resolve the editor's
                    // pending draft before focus changes can invalidate the
                    // captured transport revision. Shift and selected groups
                    // keep the release-bound gesture.
                    if hit.target.starts_with("placement:") && !e.modifiers.shift {
                        if hit.nested && e.click_count == 2 {
                            cx.emit(Navigate::Enter(hit.key.clone()));
                            return;
                        }
                        let project = s.project.read(cx);
                        if !project.score_selection().contains(&hit.target)
                            && project.history().is_some_and(|h| {
                                h.document().object_properties(&hit.target).is_ok()
                            })
                        {
                            cx.emit(InspectObject(hit.key.clone()));
                            return;
                        }
                    }
                    let rem = window.rem_size();
                    let x = (e.position.x - s.scroll.bounds().left() - s.scroll.offset().x) / rem
                        - hit.left;
                    let handle = if edge == 0. {
                        Handle::Body
                    } else if x < edge {
                        Handle::Left
                    } else if x >= hit.width - edge {
                        Handle::Right
                    } else {
                        Handle::Body
                    };
                    let editable = can_drag && s.project.read(cx).can_set_range(cx);
                    s.begin_placement(
                        Press::Block {
                            hit: hit.clone(),
                            handle,
                            shift: e.modifiers.shift,
                            click_count: e.click_count,
                            editable,
                        },
                        hit.axis,
                        &layout,
                        e,
                        window,
                        cx,
                    );
                });
            })
    }

    pub(super) fn background_input(
        &self,
        el: Stateful<Div>,
        axis: Axis,
        layer: Option<String>,
        layout: &ScoreLayout,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        if !self.placement_mode() {
            return el;
        }
        let base = self.project.read(cx).transport().map(|t| t.patch.clone());
        let path = self.path.clone();
        let layout = layout.clone();
        el.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |s, e: &MouseDownEvent, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                s.cancel_placement(cx);
                if !s.placement_mode()
                    || s.path != path
                    || s.project.read(cx).transport().map(|t| &t.patch) != base.as_ref()
                    || s.settle_timeline_draft_on_press(window, cx)
                {
                    return;
                }
                let paste = layer
                    .as_ref()
                    .and_then(|id| s.paste_point(axis, id.clone(), e.position.x, window, cx));
                if e.modifiers.secondary(cx)
                    && let Some(request) = paste
                        .as_ref()
                        .and_then(|point| s.paste_command(point, window, cx))
                {
                    window.focus(&s.placement_focus, cx);
                    s.clipboard_command(request, vec![], cx);
                    return;
                }
                s.begin_placement(
                    Press::Marquee {
                        paste,
                        additive: e.modifiers.shift,
                    },
                    axis,
                    &layout,
                    e,
                    window,
                    cx,
                );
            }),
        )
    }

    fn begin_placement(
        &mut self,
        press: Press,
        axis: Axis,
        layout: &ScoreLayout,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = self.project.read(cx);
        let Some(t) = project.transport() else { return };
        let base = t.patch.clone();
        let selection = project.score_selection().to_vec();
        let editor_revision = project.editor_revision();
        let editable = project.can_set_range(cx);
        let own_window = window.window_handle();
        let timeline = cx.weak_entity();
        let escape = cx.intercept_keystrokes(move |e, w, cx| {
            if e.keystroke.key == "escape"
                && !e.keystroke.modifiers.shift
                && w.window_handle() == own_window
            {
                let _ = timeline.update(cx, |s, cx| {
                    if s.placement.is_some() {
                        s.cancel_placement(cx);
                        cx.stop_propagation();
                    }
                });
            }
        });
        // Cancel at a pending-draft prompt should restore the existing text focus.
        let focus = if !editable && let Some(current) = window.focused(cx) {
            current
        } else {
            window.focus(&self.placement_focus, cx);
            self.placement_focus.clone()
        };
        self.gesture = None;
        self.marker_activity = None;
        self.placement = Some(PlacementGesture {
            press,
            base,
            selection,
            editor_revision,
            path: self.path.clone(),
            space: DragSpace {
                axis,
                rem: window.rem_size(),
            },
            viewport: self.scroll.bounds(),
            origin: event.position,
            scroll: self.scroll.offset(),
            rows: layout.rows(),
            dragged: false,
            preview: None,
            focus: focus.clone(),
            _guard: DragGuard::new(&focus, window, cx, Self::cancel_placement),
            _escape: escape,
        });
    }

    pub(super) fn invalidate_placement(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self
            .placement
            .as_ref()
            .is_some_and(|g| !g.current(self, window, cx))
        {
            self.cancel_placement(cx);
        }
    }

    pub(super) fn cancel_placement(&mut self, cx: &mut Context<Self>) {
        self.cancel_audio_gesture(cx);
        self.cancel_stroke(cx);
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
        let Some(g) = &self.placement else { return };
        let movement = pointer - g.origin;
        if !g.dragged
            && !g
                .space
                .past_threshold(movement.x.abs().max(movement.y.abs()))
        {
            return;
        }
        let preview = g.preview(pointer, shift, self, cx);
        let g = self.placement.as_mut().unwrap();
        g.dragged = true;
        g.preview = preview;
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
        match g.preview {
            Some(Preview::Placement { edit, target, .. }) => {
                cx.emit(ProjectOperation::Placement(PlacementPatch::new(
                    g.base.document,
                    g.base.revision,
                    target,
                    edit,
                )));
            }
            Some(Preview::Group { delta, placements }) => {
                cx.emit(ProjectOperation::Selection(SelectionPatch {
                    document: g.base.document,
                    revision: g.base.revision,
                    op: SelectionEdit::Move {
                        moves: placements
                            .into_iter()
                            .map(|(target, p)| SelectionMove {
                                target,
                                layer: p.layer.to_opaque_id(),
                            })
                            .collect(),
                        delta,
                    },
                }));
            }
            _ => {
                match &g.press {
                    Press::Block {
                        hit,
                        shift,
                        click_count,
                        ..
                    } if !g.dragged => {
                        if *shift && hit.layer.is_some() {
                            let selected = toggle(self.additive_selection(cx), hit.target.clone());
                            cx.emit(SelectScores(selected));
                        } else if hit.nested && *click_count == 2 {
                            cx.emit(Navigate::Enter(hit.key.clone()));
                        } else if g.selection.len() < 2 || !g.selection.contains(&hit.target) {
                            if !hit.target.starts_with("placement:") {
                                cx.emit(PickScore(hit.target.clone()));
                            } else if self.project.read(cx).history().is_some_and(|h| {
                                h.document().object_properties(&hit.target).is_ok()
                            }) {
                                cx.emit(InspectObject(hit.key.clone()));
                            } else {
                                cx.emit(SelectScores(vec![hit.target.clone()]));
                            }
                        }
                    }
                    Press::Marquee { additive, paste } => {
                        if !g.dragged {
                            self.paste_point.clone_from(paste);
                        }
                        let mut selected = if *additive {
                            self.additive_selection(cx)
                        } else {
                            self.layer_selection = Default::default();
                            vec![]
                        };
                        if let Some(Preview::Marquee(bounds)) = g.preview {
                            g.append_marquee_hits(bounds, &mut selected);
                        }
                        if selected != g.selection
                            || self.project.read(cx).inspected_object().is_some()
                            || self.project.read(cx).selected_track_clip().is_some()
                        {
                            cx.emit(SelectScores(selected));
                        }
                    }
                    _ => {}
                }
            }
        }
        cx.notify();
    }

    pub(super) fn placement_bounds(&self, item: &TimelineObject) -> (f64, f64) {
        let id = object_selection_target(item);
        let geometry = match self.placement.as_ref().and_then(|g| g.preview.as_ref()) {
            Some(Preview::Placement {
                target, geometry, ..
            }) if id == *target => Some(*geometry),
            Some(Preview::Group { placements, .. }) => placements.get(&id).map(|p| p.geometry),
            _ => None,
        };
        geometry.map_or((item.start_beat, item.duration_beats), |g| {
            (g.start, g.duration)
        })
    }

    pub(super) fn placement_layer(&self, item: &TimelineObject) -> Option<&LayerKey> {
        let Some(Preview::Group { placements, .. }) =
            self.placement.as_ref().and_then(|g| g.preview.as_ref())
        else {
            return None;
        };
        placements
            .get(&object_selection_target(item))
            .map(|p| &p.layer)
    }

    pub(super) fn placement_axis(&self) -> Option<Axis> {
        let g = self.placement.as_ref()?;
        let mut axis = g.space.axis;
        let mut fit = |geometry: Geometry| {
            let end = geometry.start + geometry.duration;
            let ticks = (end / axis.interval - axis.first).ceil() as usize;
            // Extend the paint without changing pointer scale during the press.
            axis.ticks = axis.ticks.max(ticks.min(axis.slots() - 1));
        };
        match &g.preview {
            Some(Preview::Placement { geometry, .. }) => fit(*geometry),
            Some(Preview::Group { placements, .. }) => {
                for moved in placements.values() {
                    fit(moved.geometry);
                }
            }
            _ => {}
        }
        Some(axis)
    }

    pub(super) fn marquee_overlay(&self) -> Option<impl IntoElement> {
        let g = self.placement.as_ref()?;
        let Some(Preview::Marquee(bounds)) = &g.preview else {
            return None;
        };
        let content_origin = g.viewport.origin + g.scroll;
        Some(
            div()
                .absolute()
                .left(bounds.left() - content_origin.x)
                .top(bounds.top() - content_origin.y)
                .w(bounds.size.width)
                .h(bounds.size.height)
                .border_1()
                .border_color(rgb(palette::BRIGHT).opacity(0.5))
                .bg(rgb(palette::BRIGHT).opacity(0.06)),
        )
    }

    pub(super) fn placement_pointer_events(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let timeline = cx.weak_entity();
        // Keep capture on the owning window while preview bars change hitboxes.
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let weak = timeline.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && weak.upgrade().is_some_and(|t| {
                            t.read(cx).placement.is_some() || t.read(cx).stroke.is_some()
                        })
                    {
                        let _ = weak.update(cx, |s, cx| {
                            if e.dragging() && s.stroke.is_some() {
                                s.update_stroke(e.position, false, window, cx);
                            } else if e.dragging() {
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
                            if s.stroke.is_some() {
                                s.update_stroke(e.position, true, window, cx);
                                cx.stop_propagation();
                            } else if s.placement.is_some() {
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
