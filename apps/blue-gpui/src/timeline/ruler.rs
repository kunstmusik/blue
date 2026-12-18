//! Timeline owns a transient selection until a matching left release.
//! Losing focus, capture, the original revision or the coordinate system cancels it.
use super::*;
use blue_data::project::RenderRange;

pub(super) struct Gesture {
    pub(super) base: TransportPatch,
    pub(super) rem: Pixels,
    pub(super) axis: Axis,
    _scroll: Task<()>,
    cursor: Point<Pixels>,
    shift: bool,
    x: Pixels,
    anchor: f64,
    preview: RenderRange,
    dragging: bool,
    _blur: Subscription,
    _activation: Subscription,
}

impl Axis {
    fn x(self, beat: f64) -> f32 {
        ((beat / self.interval - self.first) as f32 * TICK).clamp(0., self.width())
    }
    fn beat(self, x: f32) -> f64 {
        ((self.first + f64::from(x.clamp(0., self.width()) / TICK)) * self.interval)
            .clamp(0., f64::MAX)
    }
}

impl Timeline {
    pub(in super::super) fn preview_range(&self, cx: &App) -> Option<RenderRange> {
        let g = self.gesture.as_ref()?;
        let project = self.project.read(cx);
        (project.can_set_range(cx) && project.transport.as_ref()?.patch == g.base)
            .then_some(g.preview)
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.gesture.take().is_some() {
            cx.notify();
        }
    }

    fn hit(&self, axis: Axis, x: Pixels, shift: bool, window: &Window, cx: &App) -> Option<f64> {
        let p = self.project.read(cx);
        if !self.path.is_empty() || !p.can_set_range(cx) {
            return None;
        }
        let t = p.transport.as_ref()?;
        if let Some(g) = &self.gesture
            && (t.patch != g.base || g.rem != window.rem_size())
        {
            return None;
        }
        let beat = axis.beat(
            (x - self.scroll.bounds().left() - self.scroll.offset().x) / window.rem_size() - HEADER,
        );
        let value = if shift {
            beat
        } else {
            t.snap_beat_at_scale(beat, f64::from(TICK * 16.) / axis.interval)
        };
        value.is_finite().then_some(value.max(0.))
    }

    fn preview(
        &mut self,
        axis: Axis,
        x: Pixels,
        shift: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.gesture.is_none() {
            return;
        }
        let Some(beat) = self.hit(axis, x, shift, window, cx) else {
            return self.cancel(cx);
        };
        let g = self.gesture.as_mut().unwrap();
        g.dragging |= (x - g.x).abs() > g.rem * (5. / 16.);
        if g.dragging {
            g.preview.start = beat.min(g.anchor);
            g.preview.end = if beat == g.anchor {
                -1.
            } else {
                beat.max(g.anchor)
            };
            cx.notify();
        }
    }

    fn edge_scroll(&mut self, w: &Window, cx: &mut Context<Self>) {
        let Some(g) = &self.gesture else { return };
        if !g.dragging || w.mouse_position() != g.cursor {
            return;
        }
        let bounds = self.scroll.bounds();
        let edge = g.rem * 1.5;
        let x = g.cursor.x;
        let delta =
            (bounds.left() + edge - x).max(px(0.)) - (x - bounds.right() + edge).max(px(0.));
        let mut offset = self.scroll.offset();
        let next = (offset.x + delta).clamp(-self.scroll.max_offset().x, px(0.));
        if next != offset.x {
            offset.x = next;
            self.scroll.set_offset(offset);
            self.preview(g.axis, x, g.shift, w, cx);
        }
    }

    pub(super) fn ruler(&self, el: Div, axis: Axis, cx: &Context<Self>) -> Div {
        el.debug_selector(|| "timeline-ruler".into())
            .track_focus(&self.focus)
            .cursor_crosshair()
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" && s.gesture.is_some() {
                    s.cancel(cx);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    s.cancel(cx);
                    let Some(anchor) = s.hit(axis, e.position.x, e.modifiers.shift, w, cx) else {
                        return;
                    };
                    w.focus(&s.focus, cx);
                    let base = s.project.read(cx).transport.as_ref().unwrap().patch.clone();
                    s.gesture = Some(Gesture {
                        preview: RenderRange {
                            start: anchor,
                            end: -1.,
                            ..base.range
                        },
                        base,
                        axis,
                        cursor: e.position,
                        shift: e.modifiers.shift,
                        // The gesture owns this task. Release, cancellation and
                        // view teardown drop it along with the focus subscriptions.
                        _scroll: cx.spawn_in(w, async move |timeline, cx| {
                            loop {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_millis(16))
                                    .await;
                                if timeline
                                    .update_in(cx, |s, w, cx| s.edge_scroll(w, cx))
                                    .is_err()
                                {
                                    break;
                                }
                            }
                        }),
                        anchor,
                        x: e.position.x,
                        rem: w.rem_size(),
                        dragging: false,
                        _blur: cx.on_blur(&s.focus, w, |s, _, cx| s.cancel(cx)),
                        _activation: cx.observe_window_activation(w, |s, _, cx| s.cancel(cx)),
                    });
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, w, cx| {
                if e.pressed_button == Some(MouseButton::Left) {
                    if let Some(g) = &mut s.gesture {
                        g.cursor = e.position;
                        g.shift = e.modifiers.shift;
                    }
                    s.preview(axis, e.position.x, e.modifiers.shift, w, cx);
                } else {
                    s.cancel(cx);
                }
            }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|s, _, _, cx| s.cancel(cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseUpEvent, w, cx| {
                    s.preview(axis, e.position.x, e.modifiers.shift, w, cx);
                    if let Some(g) = s.gesture.take() {
                        if g.preview != g.base.range {
                            cx.emit(SetRange(TransportPatch {
                                range: g.preview,
                                ..g.base
                            }));
                        }
                        cx.notify();
                    }
                }),
            )
    }

    pub(super) fn follow(&self, axis: Axis, beat: f64, rem: Pixels) {
        let mut offset = self.scroll.offset();
        let width = self.scroll.bounds().size.width;
        let x = rem * (HEADER + axis.x(beat));
        if width > px(0.) && (x + offset.x < px(0.) || x + offset.x >= width - rem) {
            offset.x = (width * 0.2 - x)
                .clamp((width - rem * (HEADER + axis.width())).min(px(0.)), px(0.));
            self.scroll.set_offset(offset);
        }
    }

    pub(super) fn overlay(&self, axis: Axis, t: &Transport, pointer: Option<f64>) -> Vec<Div> {
        let range = self.gesture.as_ref().map_or(t.patch.range, |g| g.preview);
        let at = |beat| div().absolute().top_0().left(rems(HEADER + axis.x(beat)));
        // Electron ColumnHeader and ScoreOverlayLines use solid handles on
        // the ruler and less opaque versions of the same colors on the score.
        let line = |beat, color: Rgba| {
            at(beat)
                .bottom_0()
                .w(rems(0.125))
                .flex()
                .flex_col()
                .child(div().h(rems(RULER_HEIGHT)).bg(color))
                .child(div().flex_1().bg(Hsla::from(color).opacity(0.6)))
        };
        let mut marks = Vec::new();
        if range.end > range.start {
            marks.push(
                at(range.start)
                    .bottom_0()
                    .w(rems(axis.x(range.end) - axis.x(range.start)))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(rems(RULER_HEIGHT))
                            .bg(rgba(0x00c9501a))
                            .border_y_1()
                            .border_color(rgba(0x00c95033)),
                    )
                    .child(div().flex_1().bg(rgba(0x00c9500d))),
            );
            marks.push(line(range.end, rgb(0xfdc700)).debug_selector(|| "timeline-end".into()));
        }
        for (_, beat) in &t.markers {
            marks.push(at(*beat).h(rems(0.5)).w(rems(0.25)).bg(rgb(0xf59e0b)));
        }
        marks.push(line(range.start, rgb(0x05df72)).debug_selector(|| "timeline-start".into()));
        if let Some(beat) = pointer.filter(|b| b.is_finite()) {
            marks.push(
                at(beat)
                    .debug_selector(|| "timeline-playhead".into())
                    .bottom_0()
                    .w(rems(0.125))
                    .bg(rgb(0xff6900)),
            );
        }
        marks
    }
}
