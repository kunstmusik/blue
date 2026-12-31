//! Tempo and meter rows share the Score beat axis. The project owns committed
//! timing. The graph owns just one captured, cancelable point preview.
mod graph;

use super::{Axis, RULER_HEIGHT, Timeline, timing::TimingMap};
use crate::style::{BlueTypography, TextRole};
use crate::style::{measured, palette, unit};
use blue_data::{
    project::{ScoreTimingEdit, ScoreTimingView, Transport, TransportPatch},
    time::{Curve, MeterChange, TempoPoint},
};
use gpui_kit::{
    component::{
        Disableable, Icon, IconName,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        menu::ContextMenuExt,
    },
    prelude::FluentBuilder,
    *,
};
use std::{cell::Cell, rc::Rc};

pub(super) const TEMPO_GRAPH_HEIGHT: f32 = crate::style::rem_value(80.);

pub(super) struct TimingRows {
    view: Option<Rc<ScoreTimingView>>,
    graph_bounds: Rc<Cell<Bounds<Pixels>>>,
    drag: Option<graph::TempoDrag>,
    focus: FocusHandle,
}

impl TimingRows {
    pub(super) fn new(view: Option<ScoreTimingView>, cx: &mut Context<Timeline>) -> Self {
        Self {
            view: view.map(Rc::new),
            graph_bounds: Default::default(),
            drag: None,
            focus: cx.focus_handle(),
        }
    }

    pub(super) fn replace(&mut self, view: Option<ScoreTimingView>) {
        self.view = view.map(Rc::new);
        self.drag = None;
    }

    pub(super) fn height(&self) -> f32 {
        let Some(view) = &self.view else {
            return 0.;
        };
        let tempo = if view.tempo_row_visible {
            RULER_HEIGHT
                + if view.tempo_visible {
                    TEMPO_GRAPH_HEIGHT
                } else {
                    0.
                }
        } else {
            0.
        };
        tempo + if view.meter_visible { RULER_HEIGHT } else { 0. }
    }

    pub(super) fn farthest_beat(&self, transport: &Transport) -> f64 {
        let Some(view) = &self.view else {
            return 0.;
        };
        let tempo = if view.tempo_row_visible {
            view.tempo_points.last().map_or(0., |point| point.beat)
        } else {
            0.
        };
        let meter = if view.meter_visible {
            transport
                .ruler_meters()
                .last()
                .map_or(0., |(_, beat)| *beat)
        } else {
            0.
        };
        tempo.max(meter)
    }

    pub(super) fn drag_axis(&self) -> Option<Axis> {
        self.drag.as_ref().map(|drag| drag.space.axis)
    }
}

impl Timeline {
    pub(super) fn score_timing_labels(
        &self,
        transport: &Transport,
        compact: bool,
        editable: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .children(self.timing_rows.view.as_ref().map(|view| {
                div()
                    .flex()
                    .flex_col()
                    .when(view.tempo_row_visible, |rows| {
                        rows.child(self.tempo_region_label(transport, view, compact, editable, cx))
                            .when(view.tempo_visible, |rows| {
                                rows.child(Self::tempo_graph_label())
                            })
                    })
                    .when(view.meter_visible, |rows| {
                        rows.child(Self::meter_region_label(compact))
                    })
            }))
    }

    pub(super) fn score_timing_tracks(
        &self,
        axis: Axis,
        transport: &Transport,
        guides: &Rc<crate::workbench::timeline::guides::Guides>,
        editable: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(rems(axis.width()))
            .children(self.timing_rows.view.as_ref().map(|view| {
                div()
                    .flex()
                    .flex_col()
                    .when(view.tempo_row_visible, |rows| {
                        rows.child(self.tempo_regions(axis, transport, view, editable, cx))
                            .when(view.tempo_visible, |rows| {
                                rows.child(
                                    self.tempo_graph_track(
                                        axis, guides, transport, view, editable, cx,
                                    ),
                                )
                            })
                    })
                    .when(view.meter_visible, |rows| {
                        rows.child(self.meter_regions(axis, transport, editable, cx))
                    })
            }))
    }

    fn tempo_region_label(
        &self,
        transport: &Transport,
        view: &ScoreTimingView,
        compact: bool,
        editable: bool,
        cx: &Context<Self>,
    ) -> Div {
        let enabled = view.tempo_enabled;
        let expanded = view.tempo_visible;
        let toggle = transport.patch.clone();
        let expand = transport.patch.clone();
        timing_label_row()
            .justify_end()
            .gap(unit(if compact { 2. } else { 6. }))
            .pr(unit(if compact { 2. } else { 8. }))
            .child(
                Checkbox::new("timeline-use-tempo")
                    .debug_selector(|| "timeline-use-tempo".into())
                    .items_center()
                    .gap(unit(if compact { 3. } else { 6. }))
                    // Kit styles its built-in label and inner row independently.
                    .child(timing_label(if compact { "BPM" } else { "Use Tempo" }))
                    .accessibility_label("Use Tempo")
                    .checked(enabled)
                    .disabled(!editable)
                    .on_click(cx.listener(move |timeline, value, window, cx| {
                        timeline.publish_timing(
                            &toggle,
                            ScoreTimingEdit::SetTempoEnabled { enabled: *value },
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("timeline-tempo-expand")
                    .debug_selector(|| "timeline-tempo-expand".into())
                    .compact()
                    .ghost()
                    .p_0()
                    .size(unit(15.))
                    .accessibility_label(if expanded {
                        "Collapse tempo line"
                    } else {
                        "Expand tempo line"
                    })
                    .disabled(!editable)
                    .child(
                        Icon::new(if expanded {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .size(unit(12.)),
                    )
                    .on_click(cx.listener(move |timeline, _, window, cx| {
                        timeline.publish_timing(
                            &expand,
                            ScoreTimingEdit::SetTempoVisible { visible: !expanded },
                            window,
                            cx,
                        );
                    })),
            )
    }

    fn tempo_regions(
        &self,
        axis: Axis,
        transport: &Transport,
        view: &ScoreTimingView,
        editable: bool,
        cx: &Context<Self>,
    ) -> Div {
        let enabled = view.tempo_enabled;
        let base = transport.patch.clone();
        let limit = axis.beat(axis.width());
        let regions = view
            .tempo_points
            .iter()
            .copied()
            .enumerate()
            .take_while(|(_, point)| point.beat <= limit)
            .map(|(index, point)| {
                let next = view.tempo_points.get(index + 1);
                let has_next = next.is_some();
                let end = next.map_or(limit, |p| p.beat);
                let ramp = next.filter(|_| point.curve == Curve::Linear);
                let label = format!("♩ {}", point.bpm.round());
                let ramp = ramp
                    .filter(|next| next.bpm != point.bpm)
                    .map(|next| next.bpm > point.bpm);
                let region = region(axis, point.beat, end, label, enabled, ramp);
                if !editable || !enabled {
                    return region.into_any_element();
                }
                let timeline = cx.weak_entity();
                let base = transport.patch.clone();
                region
                    .id(("timeline-tempo-region", index))
                    .context_menu(move |menu, popup_window, _| {
                        let menu = crate::menus::bounded_popup(menu, popup_window);
                        let open = timeline.clone();
                        let open_base = base.clone();
                        let mut menu =
                            menu.item(crate::style::popup::item("Edit Tempo Map…").on_click(
                                move |_, window, cx| {
                                    let _ = open.update(cx, |timeline, cx| {
                                        if timeline.current_timing(&open_base, cx) {
                                            timeline.show_timing_map(TimingMap::Tempo, window, cx);
                                        }
                                    });
                                },
                            ));
                        if has_next {
                            for (curve, label) in [
                                (Curve::Constant, "Constant"),
                                (Curve::Linear, "Linear Ramp"),
                            ] {
                                let timeline = timeline.clone();
                                let base = base.clone();
                                menu = menu.item(
                                    crate::style::popup::item(label)
                                        .checked(point.curve == curve)
                                        .on_click(move |_, window, cx| {
                                            let _ = timeline.update(cx, |timeline, cx| {
                                                timeline.edit_tempo_region(
                                                    &base,
                                                    index,
                                                    TempoRegionEdit::Curve(curve),
                                                    window,
                                                    cx,
                                                );
                                            });
                                        }),
                                );
                            }
                        }
                        if index > 0 {
                            let timeline = timeline.clone();
                            let base = base.clone();
                            menu = menu.separator().item(
                                crate::style::popup::item("Delete Tempo Point").on_click(
                                    move |_, window, cx| {
                                        let _ = timeline.update(cx, |timeline, cx| {
                                            timeline.edit_tempo_region(
                                                &base,
                                                index,
                                                TempoRegionEdit::Delete,
                                                window,
                                                cx,
                                            );
                                        });
                                    },
                                ),
                            );
                        }
                        menu
                    })
                    .into_any_element()
            });
        timing_row("timeline-tempo-row", axis).child(
            timing_track(axis)
                .debug_selector(|| "timeline-tempo-regions".into())
                .children(regions)
                .when(editable && enabled, |bar| {
                    bar.cursor_pointer().on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |timeline, e: &MouseDownEvent, window, cx| {
                            if e.click_count == 2 {
                                timeline.tempo_at_region(axis, &base, e, window, cx);
                            }
                        }),
                    )
                }),
        )
    }

    fn meter_region_label(compact: bool) -> Div {
        timing_label_row()
            .justify_end()
            .pr(unit(8.))
            .child(timing_label(if compact {
                "Meter"
            } else {
                "Time Signature"
            }))
    }

    fn meter_regions(
        &self,
        axis: Axis,
        transport: &Transport,
        editable: bool,
        cx: &Context<Self>,
    ) -> Div {
        let base = transport.patch.clone();
        let limit = axis.beat(axis.width());
        let starts = transport.ruler_meters();
        let regions = starts
            .iter()
            .enumerate()
            .take_while(|(_, (_, start))| *start <= limit)
            .map(|(index, (entry, start))| {
                let end = starts.get(index + 1).map_or(limit, |(_, end)| *end);
                let region = region(
                    axis,
                    *start,
                    end,
                    format!("{}/{}", entry.numerator, entry.denominator),
                    true,
                    None,
                );
                if !editable {
                    return region.into_any_element();
                }
                let bar = entry.bar;
                let timeline = cx.weak_entity();
                let base = transport.patch.clone();
                region
                    .id(("timeline-meter-region", index))
                    .context_menu(move |menu, popup_window, _| {
                        let menu = crate::menus::bounded_popup(menu, popup_window);
                        let open = timeline.clone();
                        let open_base = base.clone();
                        let mut menu = menu.item(
                            crate::style::popup::item("Edit Time Signature Map…").on_click(
                                move |_, window, cx| {
                                    let _ = open.update(cx, |timeline, cx| {
                                        if timeline.current_timing(&open_base, cx) {
                                            timeline.show_timing_map(TimingMap::Meter, window, cx);
                                        }
                                    });
                                },
                            ),
                        );
                        if bar > 1 {
                            let timeline = timeline.clone();
                            let base = base.clone();
                            menu = menu.separator().item(
                                crate::style::popup::item("Delete Time Signature Change").on_click(
                                    move |_, window, cx| {
                                        let _ = timeline.update(cx, |timeline, cx| {
                                            timeline.remove_meter_region(&base, bar, window, cx);
                                        });
                                    },
                                ),
                            );
                        }
                        menu
                    })
                    .into_any_element()
            });
        timing_row("timeline-meter-row", axis).child(
            timing_track(axis)
                .debug_selector(|| "timeline-meter-regions".into())
                .children(regions)
                .when(editable, |bar| {
                    bar.cursor_pointer().on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |timeline, e: &MouseDownEvent, window, cx| {
                            if e.click_count == 2 {
                                timeline.meter_at_region(axis, &base, e.position.x, window, cx);
                            }
                        }),
                    )
                }),
        )
    }

    fn tempo_at_region(
        &mut self,
        axis: Axis,
        base: &TransportPatch,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current_timing(base, cx) {
            return;
        }
        let Some(t) = self.project.read(cx).transport() else {
            return;
        };
        let raw = self.pointer_beat(axis, e.position.x, window);
        let beat = graph::snapped_beat(raw, t, axis, e.modifiers.shift);
        let Some(view) = &self.timing_rows.view else {
            return;
        };
        let tolerance = (4. / axis.pixels_per_beat()).max(1e-6);
        if view
            .tempo_points
            .iter()
            .any(|point| (point.beat - beat).abs() <= tolerance)
        {
            self.show_timing_map(TimingMap::Tempo, window, cx);
            return;
        }
        let mut points = view.tempo_points.clone();
        let point = TempoPoint {
            beat,
            bpm: tempo_at(&points, beat),
            curve: Curve::Constant,
        };
        points.insert(points.partition_point(|p| p.beat < beat), point);
        self.publish_timing(base, ScoreTimingEdit::ReplaceTempo { points }, window, cx);
    }

    fn meter_at_region(
        &mut self,
        axis: Axis,
        base: &TransportPatch,
        x: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current_timing(base, cx) {
            return;
        }
        let beat = self.pointer_beat(axis, x, window);
        let Some(bar) = self
            .project
            .read(cx)
            .transport()
            .and_then(|t| t.musical_position(beat))
            .map(|position| position.bbt.0)
        else {
            return;
        };
        let Some(view) = &self.timing_rows.view else {
            return;
        };
        let mut entries = view.meters.clone();
        match entries.binary_search_by_key(&bar, |entry| entry.bar) {
            Ok(_) => self.show_timing_map(TimingMap::Meter, window, cx),
            Err(index) => {
                entries.insert(
                    index,
                    MeterChange {
                        bar,
                        numerator: 4,
                        denominator: 4,
                    },
                );
                self.publish_timing(base, ScoreTimingEdit::ReplaceMeters { entries }, window, cx);
            }
        }
    }

    fn edit_tempo_region(
        &mut self,
        base: &TransportPatch,
        index: usize,
        edit: TempoRegionEdit,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current_timing(base, cx) {
            return;
        }
        let Some(view) = &self.timing_rows.view else {
            return;
        };
        let mut points = view.tempo_points.clone();
        match edit {
            TempoRegionEdit::Curve(curve) if index + 1 < points.len() => {
                points[index].curve = curve
            }
            TempoRegionEdit::Delete if index > 0 && index < points.len() => {
                points.remove(index);
            }
            _ => return,
        }
        self.publish_timing(base, ScoreTimingEdit::ReplaceTempo { points }, window, cx);
    }

    fn remove_meter_region(
        &mut self,
        base: &TransportPatch,
        bar: u32,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current_timing(base, cx) || bar <= 1 {
            return;
        }
        let Some(view) = &self.timing_rows.view else {
            return;
        };
        let mut entries = view.meters.clone();
        entries.retain(|entry| entry.bar != bar);
        self.publish_timing(base, ScoreTimingEdit::ReplaceMeters { entries }, window, cx);
    }

    fn current_timing(&self, base: &TransportPatch, cx: &App) -> bool {
        let project = self.project.read(cx);
        self.path.is_empty()
            && project.can_set_range(cx)
            && project
                .transport()
                .is_some_and(|transport| transport.patch == *base)
    }

    fn publish_timing(
        &mut self,
        base: &TransportPatch,
        edit: ScoreTimingEdit,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current_timing(base, cx) {
            return;
        }
        if let Some(history) = self.project.read(cx).history() {
            let patch = history.document().score_timing_patch(edit);
            self.submit_timing_request(patch, window, cx);
        }
    }
}

#[derive(Clone, Copy)]
enum TempoRegionEdit {
    Curve(Curve),
    Delete,
}

fn tempo_at(points: &[TempoPoint], beat: f64) -> f64 {
    let index = points.partition_point(|point| point.beat <= beat);
    if index == 0 {
        return points.first().map_or(60., |point| point.bpm);
    }
    let left = points[index - 1];
    let Some(right) = points.get(index).filter(|_| left.curve == Curve::Linear) else {
        return left.bpm;
    };
    let fraction = (beat - left.beat) / (right.beat - left.beat);
    left.bpm * (1. - fraction) + right.bpm * fraction
}

fn timing_row(id: &'static str, axis: Axis) -> Div {
    div()
        .debug_selector(move || id.into())
        .flex()
        .flex_none()
        .h(rems(RULER_HEIGHT))
        .w(rems(axis.width()))
        .blue_text(TextRole::Subheadline)
        .text_color(rgb(palette::MUTED))
        .border_b_1()
        .border_color(rgba(palette::FAINT_DIVIDER))
}

pub(super) fn timing_label(text: &'static str) -> Div {
    div()
        .blue_text(TextRole::Callout)
        .text_color(rgb(palette::MUTED))
        .whitespace_nowrap()
        .child(measured(text))
}

fn timing_label_row() -> Div {
    div()
        .flex()
        .items_center()
        .flex_none()
        .w_full()
        .h(rems(RULER_HEIGHT))
        .blue_text(TextRole::Subheadline)
        .text_color(rgb(palette::MUTED))
        .bg(rgb(palette::SURFACE))
        .border_b_1()
        .border_color(rgba(palette::FAINT_DIVIDER))
}

fn timing_track(axis: Axis) -> Div {
    div()
        .flex_none()
        .relative()
        .overflow_hidden()
        .h_full()
        .w(rems(axis.width()))
        .bg(rgb(palette::CANVAS))
}

fn region(
    axis: Axis,
    start: f64,
    end: f64,
    label: String,
    enabled: bool,
    ramp: Option<bool>,
) -> Div {
    let left = axis.x(start);
    let width = (axis.x(end) - left).max(0.);
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(rems(left))
        .w(rems(width))
        .overflow_hidden()
        .border_l_1()
        .border_color(rgb(if enabled {
            palette::TIMING_REGION_EDGE
        } else {
            palette::TIMING_REGION
        }))
        .bg(rgb(if enabled {
            palette::TIMING_REGION
        } else {
            palette::TIMING_REGION_DISABLED
        }))
        .when(enabled, |region| {
            region.hover(|style| style.bg(rgb(palette::TIMING_REGION_HOVER)))
        })
        .children(ramp.map(|up| {
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let mut path = PathBuilder::fill();
                    path.move_to(if up {
                        bounds.bottom_left()
                    } else {
                        bounds.origin
                    });
                    path.line_to(bounds.top_right());
                    path.line_to(bounds.bottom_right());
                    path.close();
                    if let Ok(path) = path.build() {
                        window.paint_path(
                            path,
                            rgba(if up {
                                crate::style::palette::TEMPO_RISE
                            } else {
                                crate::style::palette::TEMPO_FALL
                            }),
                        );
                    }
                },
            )
            .absolute()
            .inset_0()
            .size_full()
        }))
        .when(width >= crate::style::rem_value(30.), |region| {
            region.child(
                div()
                    .px(unit(4.))
                    .h_full()
                    .flex()
                    .items_center()
                    .text_color(rgb(if enabled {
                        palette::BRIGHT
                    } else {
                        palette::MUTED
                    }))
                    .whitespace_nowrap()
                    .child(label),
            )
        })
}
