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

impl Timeline {
    pub(in crate::workbench) fn preview_range(&self, cx: &App) -> Option<RenderRange> {
        let g = self.gesture.as_ref()?;
        let project = self.project.read(cx);
        (project.can_set_range(cx) && project.transport()?.patch == g.base).then_some(g.preview)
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
        let t = p.transport()?;
        if let Some(g) = &self.gesture
            && (t.patch != g.base
                || g.rem != window.rem_size()
                || g.axis.header != Self::header_width(self.scroll.bounds().size.width / g.rem))
        {
            return None;
        }
        let beat = self.pointer_beat(axis, x, window);
        let value = if shift {
            beat
        } else {
            t.snap_beat_at_scale(beat, axis.pixels_per_beat())
        };
        value.is_finite().then_some(value.max(0.))
    }

    pub(super) fn pointer_beat(&self, axis: Axis, x: Pixels, window: &Window) -> f64 {
        axis.beat(
            ((x - self.scroll.bounds().left() - self.scroll.offset().x) / window.rem_size()
                - axis.header)
                .min(MAX_CUE_X),
        )
        .max(0.)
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

    pub(super) fn time_row(
        &self,
        axis: Axis,
        transport: Option<&Transport>,
        secondary: bool,
        editable: bool,
        cx: &Context<Self>,
    ) -> Div {
        let tick = |index, beat, label: Option<String>, major| {
            div()
                .debug_selector(move || {
                    if secondary {
                        format!("timeline-secondary-tick-{index}")
                    } else {
                        format!("timeline-tick-{index}")
                    }
                })
                .absolute()
                .top_0()
                .left(rems(axis.x(beat)))
                .h_full()
                .w(px(1.))
                .child(
                    // These hairlines are one logical pixel at every app zoom.
                    div()
                        .absolute()
                        .bottom_0()
                        .w_full()
                        .h(rems(if major {
                            RULER_HEIGHT
                        } else {
                            RULER_HEIGHT / 2.
                        }))
                        .bg(rgba(if major { 0xffffff2e } else { 0xffffff14 })),
                )
                .children(label.map(|label: String| {
                    div()
                        .absolute()
                        .top(rems(1. / 16.))
                        .left(rems(5. / 16.))
                        .whitespace_nowrap()
                        .child(label)
                }))
        };
        let mut content = div()
            .relative()
            .w(rems(axis.width()))
            .h_full()
            .overflow_hidden()
            .debug_selector(move || {
                if secondary {
                    "timeline-secondary-row".into()
                } else {
                    "timeline-primary-row".into()
                }
            });
        if let Some(t) = transport {
            let end = axis.beat(axis.width());
            let unit = t.ruler_formats()[usize::from(secondary)];
            let horizon = if matches!(unit, "TIME" | "SECONDS" | "FRAME" | "SMPTE") {
                // Limit the tick budget to the portion of the horizon we can draw.
                axis.ruler_horizon.min(end)
            } else {
                end
            };
            content = content.children(
                marks::compute(t, unit, horizon, axis.pixels_per_beat())
                    .into_iter()
                    .take_while(|mark| mark.beat <= end)
                    .enumerate()
                    .map(|(i, mark)| tick(i, mark.beat, mark.label, mark.major)),
            );
        } else {
            content = content.children(
                (0..=axis.ticks).map(|i| tick(i, axis.grid_beat(i), Some(axis.label(i)), true)),
            );
        }
        let label = div()
            .w(rems(axis.header))
            .flex_none()
            .px_2()
            .truncate()
            .children((transport.is_none() && !self.path.is_empty()).then_some("Local beats"));
        div()
            .relative()
            .flex()
            .flex_none()
            .h(rems(RULER_HEIGHT))
            .items_center()
            .bg(rgb(if secondary { 0x16213e } else { 0x1a1a2e }))
            .text_size(rems(11. / 16.))
            .line_height(rems(14. / 16.))
            .text_color(rgb(0x9aa8c2))
            // CoreGraphics adds weight to light text set on dark surfaces.
            .when(cfg!(target_os = "macos"), |el| {
                el.font_weight(FontWeight::LIGHT)
            })
            .child(label)
            .child(content.when(editable, |el| self.ruler(el, axis, cx)))
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(1.))
                    .bg(rgba(0x0f346033)),
            )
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
                    if s.settle_marker_rename_on_click(w, cx) {
                        return;
                    }
                    s.cancel(cx);
                    s.cancel_placement(cx);
                    s.marker_activity = None;
                    let Some(anchor) = s.hit(axis, e.position.x, e.modifiers.shift, w, cx) else {
                        return;
                    };
                    w.focus(&s.focus, cx);
                    let base = s.project.read(cx).transport().unwrap().patch.clone();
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
        let x = rem * (axis.header + axis.x(beat));
        if width > px(0.) && (x + offset.x < px(0.) || x + offset.x >= width - rem) {
            offset.x = (width * 0.2 - x).clamp(
                (width - rem * (axis.header + axis.width())).min(px(0.)),
                px(0.),
            );
            self.scroll.set_offset(offset);
        }
    }

    pub(super) fn overlay(
        &self,
        axis: Axis,
        t: &Transport,
        pointer: Option<f64>,
        secondary: bool,
        markers_visible: bool,
    ) -> Vec<Div> {
        let range = self.gesture.as_ref().map_or(t.patch.range, |g| g.preview);
        let at = |beat| {
            div()
                .absolute()
                .top(rems(if markers_visible { RULER_HEIGHT } else { 0. }))
                .left(rems(axis.header + axis.x(beat)))
        };
        let split = |primary: Div, score: Div| {
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(primary.h(rems(RULER_HEIGHT)).flex_none())
                .when(secondary, |el| {
                    el.child(div().h(rems(RULER_HEIGHT)).flex_none())
                })
                .child(score.flex_1())
        };
        // Electron uses solid range handles on the primary row and less
        // opaque versions on the score. The second row has no overlays.
        let line = |beat, color: Rgba| {
            at(beat).bottom_0().w(rems(0.125)).child(split(
                div().bg(color),
                div().bg(Hsla::from(color).opacity(0.6)),
            ))
        };
        let mut marks = Vec::new();
        if range.end > range.start {
            marks.push(
                at(range.start)
                    .bottom_0()
                    .w(rems(axis.x(range.end) - axis.x(range.start)))
                    .child(split(
                        div()
                            .debug_selector(|| "timeline-primary-range".into())
                            .bg(rgba(0x00c9501a))
                            .border_y_1()
                            .border_color(rgba(0x00c95033)),
                        div()
                            .debug_selector(|| "timeline-score-range".into())
                            .bg(rgba(0x00c9500d)),
                    )),
            );
            marks.push(line(range.end, rgb(0xfdc700)).debug_selector(|| "timeline-end".into()));
        }
        marks.push(line(range.start, rgb(0x05df72)).debug_selector(|| "timeline-start".into()));
        if let Some(beat) = pointer.filter(|b| b.is_finite() && *b >= 0.) {
            let color = rgb(0xff6900);
            marks.push(
                at(beat)
                    .debug_selector(|| "timeline-playhead".into())
                    .bottom_0()
                    .w(rems(0.125))
                    .child(split(
                        div()
                            .debug_selector(|| "timeline-primary-playhead".into())
                            .bg(color),
                        div()
                            .debug_selector(|| "timeline-score-playhead".into())
                            .bg(color),
                    )),
            );
        }
        marks
    }
}
