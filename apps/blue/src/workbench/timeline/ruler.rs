//! Timeline owns a transient selection until a matching left release.
//! Losing focus, capture, the original revision or the coordinate system cancels it.
use super::*;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::RenderRange;
use gpui_kit::component::{Icon, IconName};

pub(super) struct Gesture {
    pub(super) base: TransportPatch,
    pub(super) space: DragSpace,
    _scroll: Task<()>,
    cursor: Point<Pixels>,
    shift: bool,
    x: Pixels,
    anchor: f64,
    preview: RenderRange,
    dragging: bool,
    _guard: DragGuard,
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
                || !g
                    .space
                    .matches(window.rem_size(), self.header_width(window)))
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
            ((x - self.scroll.bounds().left() - self.scroll.offset().x) / window.rem_size())
                .min(MAX_CUE_X),
        )
        .max(0.)
    }

    pub(super) fn creation_beat(
        &self,
        axis: Axis,
        transport: &Transport,
        x: Pixels,
        window: &Window,
    ) -> f64 {
        let beat = self.pointer_beat(axis, x, window);
        let scale = axis.pixels_per_beat();
        let floor = transport.snap_creation_beat_at_scale(beat, scale);
        let nearest = transport.snap_beat_at_scale(beat, scale);
        if nearest == floor {
            return floor;
        }
        // GPUI rounds the scroll offset during layout and the line during paint.
        // Match an exact painted edge, without widening the hit area or snapping
        // to hidden subdivisions that happen to share the same device pixel.
        let origin = self.scroll.bounds().left() + window.pixel_snap(self.scroll.offset().x);
        let rem = window.rem_size();
        let offset = axis.x(nearest);
        if offset > 0.
            && offset < axis.width().min(MAX_CUE_X)
            && window.pixel_snap(origin + rem * offset) == x
        {
            let padding = px(1.) / rem;
            let candidates = transport.snap_guides(scale)(
                axis.beat(offset - padding),
                axis.beat(offset + padding),
            );
            if candidates.iter().any(|tick| axis.x(*tick) == offset) {
                return nearest;
            }
        }
        floor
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
        g.dragging |= g.space.past_threshold(x - g.x);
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
        let edge = g.space.rem * 1.5;
        let x = g.cursor.x;
        let delta =
            (bounds.left() + edge - x).max(px(0.)) - (x - bounds.right() + edge).max(px(0.));
        let mut offset = self.scroll.offset();
        let next = (offset.x + delta).clamp(-self.scroll.max_offset().x, px(0.));
        if next != offset.x {
            offset.x = next;
            self.scroll.set_offset(offset);
            self.sync_scrolls();
            self.preview(g.space.axis, x, g.shift, w, cx);
        }
    }

    pub(super) fn time_row_label(
        &self,
        transport: Option<&Transport>,
        secondary: bool,
        cx: &Context<Self>,
    ) -> Div {
        let label = div()
            .w_full()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(unit(5.))
            .px(unit(2.))
            .overflow_hidden()
            .children((transport.is_none() && !self.path.is_empty()).then_some("Local beats"))
            .when(
                !secondary && self.project.read(cx).history().is_some(),
                |label| {
                    label.child(
                        div()
                            .debug_selector(|| "score-manager-open".into())
                            .rounded(unit(4.))
                            .border_1()
                            .border_color(transparent_black())
                            .hover(|el| el.border_color(rgba(palette::DIVIDER)))
                            .child(
                                Button::new("score-manager-open")
                                    .compact()
                                    .ghost()
                                    .min_w_0()
                                    .size(unit(16.))
                                    .p_0()
                                    .child(Icon::new(IconName::Settings).size(unit(14.)))
                                    .accessibility_label("Score Manager")
                                    .tooltip("Score Manager")
                                    .on_click(cx.listener(|timeline, _, window, cx| {
                                        timeline.open_manager(window, cx);
                                    })),
                            ),
                    )
                },
            );
        div()
            .relative()
            .flex()
            .flex_none()
            .w_full()
            .h(rems(RULER_HEIGHT))
            .items_center()
            .bg(rgb(if secondary {
                palette::SURFACE
            } else {
                palette::BACKGROUND
            }))
            .blue_text(TextRole::Subheadline)
            .text_color(rgb(palette::MUTED))
            .font_weight(FontWeight::NORMAL)
            .child(label)
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(1.))
                    .bg(rgba(palette::FAINT_DIVIDER)),
            )
    }

    pub(super) fn time_row_track(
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
                        .bg(rgba(if major {
                            palette::TICK_MAJOR
                        } else {
                            palette::TICK_MINOR
                        })),
                )
                .children(label.map(|label: String| {
                    div()
                        .absolute()
                        .top(unit(1.))
                        .left(unit(5.))
                        .whitespace_nowrap()
                        .child(crate::style::measured(label))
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
        div()
            .relative()
            .flex()
            .flex_none()
            .w(rems(axis.width()))
            .h(rems(RULER_HEIGHT))
            .items_center()
            .bg(rgb(if secondary {
                palette::SURFACE
            } else {
                palette::BACKGROUND
            }))
            .blue_text(TextRole::Subheadline)
            .text_color(rgb(palette::MUTED))
            .font_weight(FontWeight::NORMAL)
            .child(content.when(editable, |el| self.ruler(el, axis, cx)))
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(1.))
                    .bg(rgba(palette::FAINT_DIVIDER)),
            )
    }

    pub(super) fn ruler(&self, el: Div, axis: Axis, cx: &Context<Self>) -> Div {
        let timeline = cx.weak_entity();
        let base = self.project.read(cx).transport().map(|t| t.patch.clone());
        el.debug_selector(|| "timeline-ruler".into())
            .capture_any_mouse_down(move |e, window, cx| {
                if e.button == MouseButton::Left
                    && let Some(patch) = &base
                    && Timeline::prepare_press(
                        &timeline,
                        crate::workbench::timeline::PressTarget::Geometry,
                        &patch.document,
                        patch.revision,
                        window,
                        cx,
                    )
                    .is_none()
                {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .track_focus(&self.focus)
            .cursor_crosshair()
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape"
                    && !e.keystroke.modifiers.shift
                    && s.gesture.is_some()
                {
                    s.cancel(cx);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    if s.settle_timeline_draft_on_press(w, cx) {
                        return;
                    }
                    s.cancel(cx);
                    s.cancel_placement(cx);
                    s.marker_activity = None;
                    let Some(anchor) = s.hit(axis, e.position.x, e.modifiers.shift, w, cx) else {
                        return;
                    };
                    s.suspend_follow_for_navigation(cx);
                    w.focus(&s.focus, cx);
                    let base = s.project.read(cx).transport().unwrap().patch.clone();
                    s.gesture = Some(Gesture {
                        preview: RenderRange {
                            start: anchor,
                            end: -1.,
                            ..base.range
                        },
                        base,
                        space: DragSpace {
                            axis,
                            rem: w.rem_size(),
                        },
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
                        dragging: false,
                        _guard: DragGuard::new(&s.focus, w, cx, Self::cancel),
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
                            cx.emit(ProjectOperation::Transport(TransportPatch {
                                range: g.preview,
                                ..g.base
                            }));
                        }
                        cx.notify();
                    }
                }),
            )
    }

    pub(super) fn outside_view(&self, axis: Axis, beat: f64, rem: Pixels) -> bool {
        let width = self.scroll.bounds().size.width;
        let x = rem * axis.x(beat) + self.scroll.offset().x;
        width > px(0.) && (x < px(0.) || x >= width - rem)
    }

    pub(super) fn follow(&self, axis: Axis, beat: f64, rem: Pixels) {
        if self.outside_view(axis, beat, rem) {
            let mut offset = self.scroll.offset();
            let width = self.scroll.bounds().size.width;
            let x = rem * axis.x(beat);
            offset.x = (width * 0.2 - x).clamp((width - rem * axis.width()).min(px(0.)), px(0.));
            self.scroll.set_offset(offset);
            self.sync_scrolls();
        }
    }

    pub(super) fn header_overlay(
        &self,
        axis: Axis,
        t: &Transport,
        rows_before_ruler: f32,
    ) -> Vec<Div> {
        let range = self.gesture.as_ref().map_or(t.patch.range, |g| g.preview);
        let at = |beat| {
            div()
                .absolute()
                .top(rems(rows_before_ruler))
                .h(rems(RULER_HEIGHT))
                .left(rems(axis.x(beat)))
        };
        let line = |beat, color: Rgba| at(beat).w(rems(0.125)).bg(color);
        let mut marks = Vec::new();
        if range.end > range.start {
            marks.push(
                at(range.start)
                    .debug_selector(|| "timeline-primary-range".into())
                    .w(rems(axis.x(range.end) - axis.x(range.start)))
                    .bg(rgba(palette::LOOP_FILL))
                    .border_y_1()
                    .border_color(rgba(palette::LOOP_EDGE)),
            );
            marks.push(line(range.end, rgb(palette::RANGE_END)));
        }
        marks.push(line(range.start, rgb(palette::RANGE_START)));
        marks
    }

    pub(super) fn score_overlay(&self, axis: Axis, t: &Transport) -> Vec<Div> {
        let range = self.gesture.as_ref().map_or(t.patch.range, |g| g.preview);
        let at = |beat| div().absolute().top_0().bottom_0().left(rems(axis.x(beat)));
        // Electron uses solid range handles on the primary row and less
        // opaque versions on the score. The second row has no overlays.
        let line = |beat, color: Rgba| at(beat).w(rems(0.125)).bg(Hsla::from(color).opacity(0.6));
        let mut marks = Vec::new();
        if range.end > range.start {
            marks.push(
                at(range.start)
                    .debug_selector(|| "timeline-score-range".into())
                    .w(rems(axis.x(range.end) - axis.x(range.start)))
                    .bg(rgba(palette::RANGE_FILL)),
            );
            marks.push(
                line(range.end, rgb(palette::RANGE_END)).debug_selector(|| "timeline-end".into()),
            );
        }
        marks.push(
            line(range.start, rgb(palette::RANGE_START)).debug_selector(|| "timeline-start".into()),
        );
        marks
    }
}
