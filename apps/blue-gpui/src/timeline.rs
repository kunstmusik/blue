//! One beat axis for the score and its time rulers, independent of app zoom.
#[path = "timeline/marker_controls.rs"]
mod marker_controls;
#[path = "timeline/markers.rs"]
mod markers;
#[path = "timeline/marks.rs"]
mod marks;
#[path = "timeline/ruler.rs"]
mod ruler;
use crate::{engine::Player, project::Preview};
use blue_data::project::{MarkerEdit, MarkerPatch, MarkerState, Transport, TransportPatch};
use markers::MarkerActivity;
use ruler::Gesture;
pub(super) struct SetRange(pub TransportPatch);
impl EventEmitter<SetRange> for Timeline {}
pub(super) struct SetMarker(pub MarkerPatch);
impl EventEmitter<SetMarker> for Timeline {}

use blue_data::project::{TimelineGroup, TimelineLayer, TimelineObject};
use gpui_kit::{
    component::{
        ActiveTheme, Disableable,
        button::{Button, ButtonVariants},
        tooltip::Tooltip,
    },
    prelude::FluentBuilder,
    *,
};

const HEADER: f32 = (200. + 12.) / 16.;
const FIT_TICK: f32 = 4.;
const MAX_TICKS: usize = 1024;
const MAX_AXIS_WIDTH: f32 = (MAX_TICKS + 1) as f32 * FIT_TICK;
const MAX_CUE_X: f32 = MAX_AXIS_WIDTH - 4. / 16.;
const RULER_HEIGHT: f32 = 20. / 16.;
const ROW: f32 = 3.625;
const MAX_ZOOM: u8 = 5;

// The beat interval grows with the score. Even extreme coordinates must
// never allocate a widget per beat or feed infinity to the layout engine.
#[derive(Clone, Copy)]
struct Axis {
    // Index of the first grid line. Keeping this separate from the
    // interval avoids subtracting potentially extreme authored beats.
    first: f64,
    interval: f64,
    spacing: f32,
    ticks: usize,
    header: f32,
    max_zoom_factor: f64,
    ruler_horizon: f64,
}

impl Axis {
    fn new<'a>(
        layers: impl Iterator<Item = &'a TimelineLayer>,
        zoom: u8,
        transport: Option<&Transport>,
    ) -> Self {
        let (mut low, mut high) = (0_f64, 8_f64);
        for o in layers.flat_map(|l| &l.objects) {
            low = low.min(o.start_beat);
            high = high.max((o.start_beat + o.duration_beats).min(f64::MAX));
        }
        if let Some(t) = transport {
            high = high.max(t.score_end);
        }
        // Match the room Electron leaves beyond the score's authored content.
        let ruler_horizon = (high + 16.).max(80.);
        let extent = transport.map_or(high, |t| {
            t.markers.iter().fold(
                high.max(t.patch.range.start).max(t.patch.range.end),
                |end, (_, beat)| end.max(*beat),
            )
        });
        if let Some(t) = transport.filter(|_| low == 0.) {
            let base = t.ruler_pixels_per_beat() / 16.;
            let limit = (f64::from(MAX_AXIS_WIDTH - FIT_TICK) / (high.ceil() + 1.))
                .min(f64::from(MAX_CUE_X) / extent);
            if base > 0. && base <= limit {
                let max_zoom_factor = (limit / base).min(f64::from(1 << MAX_ZOOM));
                let scale = base * 2_f64.powi(i32::from(zoom)).min(max_zoom_factor);
                let interval = 2_f64.powf((f64::from(FIT_TICK) / scale).log2().ceil().max(0.));
                let spacing = scale * interval;
                let mut rounded = spacing as f32;
                if f64::from(rounded) > spacing {
                    rounded = rounded.next_down();
                }
                let mut axis = Self {
                    first: 0.,
                    interval,
                    spacing: rounded,
                    ticks: 0,
                    header: HEADER,
                    max_zoom_factor,
                    ruler_horizon: ruler_horizon.max(extent),
                };
                axis.extend_to(extent);
                return axis;
            }
        }
        // Divide before subtracting to avoid overflow for a wide mixed-sign span.
        let step = 2_f64.powf((extent / 8. - low / 8.).log2().ceil() - f64::from(zoom));
        let first = (low / step).floor();
        let ticks = ((extent / step).ceil() - first) as usize;
        Self {
            first,
            interval: step,
            spacing: FIT_TICK,
            ticks,
            header: HEADER,
            max_zoom_factor: f64::from(1 << MAX_ZOOM),
            ruler_horizon: ruler_horizon.max(extent),
        }
    }

    fn slots(self) -> usize {
        ((MAX_AXIS_WIDTH / self.spacing).ceil() as usize).min(MAX_TICKS + 1)
    }

    fn max_zoom_step(self) -> u8 {
        self.max_zoom_factor.log2().ceil() as u8
    }

    // Ranges, markers and release tails can extend past the authored score.
    // Include them at the current scale while they fit in the bounded axis.
    fn extend_to(&mut self, beat: f64) {
        if !beat.is_finite() {
            return;
        }
        let slots = self.slots();
        let last_cue = f64::from(MAX_CUE_X) / f64::from(self.spacing);
        while beat / self.interval - self.first > last_cue {
            let end = self.first + self.ticks as f64;
            self.interval *= 2.;
            self.first = (self.first * 0.5).floor();
            self.ticks = ((end * 0.5).ceil() - self.first) as usize;
        }
        self.ticks = self
            .ticks
            .max(((beat / self.interval - self.first).ceil() as usize).min(slots - 1));
    }

    fn width(self) -> f32 {
        (((self.ticks + 1) as f32) * self.spacing).min(MAX_AXIS_WIDTH)
    }

    fn pixels_per_beat(self) -> f64 {
        f64::from(self.spacing) * 16. / self.interval
    }

    fn grid_beat(self, tick: usize) -> f64 {
        ((self.first + tick as f64) * self.interval).clamp(-f64::MAX, f64::MAX)
    }

    fn x(self, beat: f64) -> f32 {
        (((beat / self.interval - self.first) * f64::from(self.spacing)) as f32)
            .clamp(0., self.width())
    }

    fn beat(self, x: f32) -> f64 {
        ((self.first + f64::from(x.clamp(0., self.width())) / f64::from(self.spacing))
            * self.interval)
            .clamp(-f64::MAX, f64::MAX)
    }

    fn bounds(self, item: &TimelineObject) -> (f32, f32) {
        let left = self.x(item.start_beat);
        // Give very short and zero-duration objects a visible marker.
        let width = (item.duration_beats / self.interval * f64::from(self.spacing)) as f32;
        (left, width.clamp(0.5, self.width() - left))
    }

    // Pack painted extents, including minimum-width markers, into temporary
    // lanes. The same layer can contain several objects at exactly one beat.
    fn lanes(self, objects: &[TimelineObject]) -> (Vec<usize>, usize) {
        let mut edges = Vec::with_capacity(objects.len() * 2);
        for (index, o) in objects.iter().enumerate() {
            let (left, width) = self.bounds(o);
            edges.push((left, true, index));
            edges.push((left + width, false, index));
        }
        // Release ending lanes before reusing them for adjacent objects.
        edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut lanes = vec![0; objects.len()];
        let mut free = Vec::new();
        let mut count = 0;
        for (_, start, i) in edges {
            if start {
                lanes[i] = free.pop().unwrap_or_else(|| {
                    count += 1;
                    count - 1
                });
            } else {
                free.push(lanes[i]);
            }
        }
        (lanes, count.max(1))
    }

    fn label(self, tick: usize) -> String {
        let value = (self.first + tick as f64) * self.interval;
        if !value.is_finite() {
            return String::new();
        }
        if value.abs() >= 1_000_000. {
            format!("{value:.3e}")
        } else {
            value.to_string()
        }
    }
}

pub(super) struct PickScore(pub String);
impl EventEmitter<PickScore> for Timeline {}

// These indices address a view within one immutable placement snapshot.
// Only the document's own GenericScore ID is ever used for an edit.
#[derive(Clone, Copy)]
struct Location(usize, usize, usize);

pub(super) struct Timeline {
    pub(super) follow_playhead: bool,
    project: Entity<Preview>,
    groups: Vec<TimelineGroup>,
    path: Vec<Location>,
    zoom: u8,
    scroll: ScrollHandle,
    player: Entity<Player>,
    gesture: Option<Gesture>,
    marker_activity: Option<MarkerActivity>,
    marker_focus: FocusHandle,
    last_start: Option<f64>,
    reveal_zero: bool,
    focus: FocusHandle,
}

struct Section<'a> {
    name: &'a str,
    kind: &'a str,
    layers: &'a [TimelineLayer],
}

impl Timeline {
    pub(super) fn new(
        project: Entity<Preview>,
        groups: Vec<TimelineGroup>,
        player: Entity<Player>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&project, |_, _, cx| cx.notify()).detach();
        cx.observe(&player, |_, _, cx| cx.notify()).detach();
        Self {
            player,
            follow_playhead: true,
            gesture: None,
            marker_activity: None,
            marker_focus: cx.focus_handle(),
            last_start: None,
            reveal_zero: false,
            focus: cx.focus_handle(),
            project,
            groups,
            path: vec![],
            zoom: 0,
            scroll: ScrollHandle::new(),
        }
    }

    fn sections(&self) -> Vec<Section<'_>> {
        let mut sections: Vec<_> = self
            .groups
            .iter()
            .map(|g| Section {
                name: &g.name,
                kind: g.kind,
                layers: &g.layers,
            })
            .collect();
        for &Location(g, l, i) in &self.path {
            let object = &sections[g].layers[l].objects[i];
            sections = vec![Section {
                name: &object.name,
                kind: "nested",
                layers: &object.layers,
            }];
        }
        sections
    }

    pub(super) fn reveal_start(&mut self, cx: &mut Context<Self>) {
        if self.path.is_empty() {
            self.reveal_zero = true;
            cx.notify();
        }
    }

    fn navigate(&mut self, location: Option<Location>, cx: &mut Context<Self>) {
        self.gesture = None;
        self.marker_activity = None;
        self.reveal_zero = false;
        if let Some(location) = location {
            self.path.push(location);
        } else {
            self.path.pop();
        }
        self.scroll.set_offset(Point::default());
        cx.notify();
    }

    fn header_width(viewport_rem: f32) -> f32 {
        if viewport_rem > 0. {
            HEADER.min(viewport_rem * 0.6)
        } else {
            HEADER
        }
    }

    fn axis<'a>(
        &self,
        layers: impl Iterator<Item = &'a TimelineLayer>,
        transport: Option<&Transport>,
        pointer: Option<f64>,
        viewport_rem: f32,
    ) -> Axis {
        let mut axis = Axis::new(layers, self.zoom, transport);
        axis.header = Self::header_width(viewport_rem);
        if transport.is_some() {
            if let Some(beat) = pointer.filter(|beat| beat.is_finite()) {
                axis.extend_to(beat);
                axis.ruler_horizon = axis.ruler_horizon.max(beat);
            }
            let visible = f64::from((viewport_rem - axis.header) / axis.spacing);
            axis.ruler_horizon = axis
                .ruler_horizon
                .max((visible * axis.interval).min(f64::MAX));
            let horizon = axis.ruler_horizon / axis.interval - axis.first;
            let fill = (visible.max(horizon).ceil() as usize).min(axis.slots() - 1);
            axis.ticks = axis.ticks.max(fill);
        }
        axis
    }

    fn block(
        &self,
        location: Location,
        lane: usize,
        item: &TimelineObject,
        axis: Axis,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let Location(g, l, i) = location;
        let (left, width) = axis.bounds(item);
        let kind = item.kind.rsplit('.').next().unwrap_or(item.kind);
        let nested = kind == "PolyObject";
        let selected = item.target.is_some()
            && self.project.read(cx).selected_score() == item.target.as_deref();
        let target = item.target.clone();
        let name = if item.name.is_empty() {
            kind
        } else {
            &item.name
        };
        let action = if nested {
            "Open layers"
        } else if target.is_some() {
            "Edit score"
        } else {
            "Read only"
        };
        let tip = format!(
            "{name} · {kind}\nStart {} · {} beats\n{action}",
            item.start_beat, item.duration_beats
        );
        let tint = rgb((item.color as u32) & 0x00ff_ffff);
        let selected_edge = cx.theme().primary;
        div()
            .id(("object", i))
            .block_mouse_except_scroll()
            .debug_selector(move || format!("timeline-block-{g}-{l}-{i}"))
            .absolute()
            .left(rems(left))
            .top(rems(ROW * lane as f32 + 0.25))
            .w(rems(width))
            .h(rems(ROW - 0.5))
            .overflow_hidden()
            .rounded(rems(0.25))
            .border_1()
            .border_color(if selected {
                selected_edge
            } else {
                rgb(0x3d5074).into()
            })
            .bg(if selected {
                rgb(0x203e6a)
            } else {
                rgb(0x172b49)
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(rems(0.3125))
                    .bg(tint),
            )
            .child(
                div()
                    .pl(rems(0.625))
                    .pr_1()
                    .pt(rems(0.25))
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{}{name}", if nested { "›  " } else { "" })),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_color(rgb(0xb8c9e0))
                            .text_size(rems(0.75))
                            .child(format!("{kind}  ·  {} beats", item.duration_beats)),
                    ),
            )
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .when(nested || target.is_some(), |el| {
                el.cursor_pointer()
                    .hover(|style| style.border_color(selected_edge))
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.settle_marker_rename_on_click(window, cx) {
                            return;
                        }
                        if let Some(id) = &target {
                            cx.emit(PickScore(id.clone()));
                        } else {
                            this.navigate(Some(location), cx);
                        }
                    }))
            })
    }

    fn layer(
        &self,
        g: usize,
        l: usize,
        layer: &TimelineLayer,
        axis: Axis,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (lanes, count) = axis.lanes(&layer.objects);
        let mut flags = Vec::new();
        if layer.muted {
            flags.push("Muted".to_string());
        }
        if layer.solo {
            flags.push("Solo".to_string());
        }
        if layer.audio_clip_count > 0 {
            flags.push(format!("Audio × {}", layer.audio_clip_count));
        }
        let name = if layer.name.is_empty() {
            format!("Layer {}", l + 1)
        } else {
            layer.name.clone()
        };
        div()
            .id(("layer", l))
            .flex()
            .h(rems(ROW * count as f32))
            .flex_none()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .w(rems(axis.header))
                    .flex_none()
                    .px_2()
                    .py_2()
                    .bg(rgb(0x151f36))
                    .child(div().truncate().child(name))
                    .child(
                        div()
                            .text_size(rems(0.75))
                            .text_color(rgb(0xfac875))
                            .truncate()
                            .child(flags.join("  ")),
                    ),
            )
            .child(
                div()
                    .relative()
                    .w(rems(axis.width()))
                    .h_full()
                    .bg(if l.is_multiple_of(2) {
                        rgb(0x10192a)
                    } else {
                        rgb(0x0e1626)
                    })
                    .children((0..=axis.ticks).map(|i| {
                        // Fixed one-pixel grid lines are separators only.
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(rems(i as f32 * axis.spacing))
                            .w(px(1.))
                            .bg(cx.theme().border)
                    }))
                    .children(
                        layer.objects.iter().enumerate().map(|(i, item)| {
                            self.block(Location(g, l, i), lanes[i], item, axis, cx)
                        }),
                    ),
            )
    }

    fn zoom_button(
        &self,
        axis: Axis,
        increase: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (name, label, disabled) = if increase {
            ("Zoom timeline in", "+", self.zoom >= axis.max_zoom_step())
        } else {
            ("Zoom timeline out", "−", self.zoom == 0)
        };
        div()
            .debug_selector(move || {
                if increase {
                    "timeline-in".into()
                } else {
                    "timeline-out".into()
                }
            })
            .child(
                Button::new(name)
                    .ghost()
                    .compact()
                    .min_w_0()
                    .size(rems(22. / 16.))
                    .label(label)
                    .accessibility_label(name)
                    .tooltip(name)
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.settle_marker_rename_on_click(window, cx) {
                            return;
                        }
                        this.gesture = None;
                        this.marker_activity = None;
                        this.zoom = if increase {
                            (this.zoom + 1).min(MAX_ZOOM)
                        } else {
                            this.zoom.saturating_sub(1)
                        };
                        let rem = window.rem_size();
                        let mut offset = this.scroll.offset();
                        let left = -offset.x / rem - axis.header;
                        if left > 0. {
                            let sections = this.sections();
                            let transport = this
                                .project
                                .read(cx)
                                .transport()
                                .filter(|_| this.path.is_empty());
                            let pointer = transport.and_then(|t| {
                                this.player.read(cx).elapsed().map(|e| t.playhead(e))
                            });
                            let next = this.axis(
                                sections.iter().flat_map(|s| s.layers),
                                transport,
                                pointer,
                                this.scroll.bounds().size.width / rem,
                            );
                            offset.x = -rem * (next.header + next.x(axis.beat(left)));
                            this.scroll.set_offset(offset);
                        }
                        cx.notify();
                    })),
            )
    }
}

impl Render for Timeline {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let nested = !self.path.is_empty();
        let project = self.project.read(cx);
        let transport = project.transport().filter(|_| !nested);
        let editable = transport.is_some() && project.can_set_range(cx);
        let marker_state = project.marker_state().filter(|_| !nested);
        let markers_visible = marker_state.is_some_and(|state| state.markers_visible);
        let viewport_rem = self.scroll.bounds().size.width / window.rem_size();
        let header = Self::header_width(viewport_rem);
        let invalidated = self.gesture.as_ref().is_some_and(|g| {
            !editable
                || transport.map(|t| &t.patch) != Some(&g.base)
                || window.rem_size() != g.rem
                || header != g.axis.header
        });
        if invalidated {
            self.gesture = None;
        }
        let marker_invalidated = self
            .marker_activity
            .as_ref()
            .is_some_and(|g| !editable || !g.is_current(marker_state, window.rem_size(), header));
        if marker_invalidated {
            self.marker_activity = None;
        }
        let start = transport.map(|t| t.patch.range.start);
        let reveal = start.filter(|_| self.last_start != start);
        let cue = self.reveal_zero.then_some(0.);
        let viewport_ready = viewport_rem > 0.;
        let can_reveal = self.gesture.is_none() && self.marker_activity.is_none() && viewport_ready;
        if can_reveal {
            self.reveal_zero = false;
        }
        if reveal.is_none() || viewport_ready {
            self.last_start = start;
        }
        let sections = self.sections();
        let pointer = transport.and_then(|t| self.player.read(cx).elapsed().map(|e| t.playhead(e)));
        let axis = self
            .gesture
            .as_ref()
            .map(|g| g.axis)
            .or(self
                .marker_activity
                .as_ref()
                .and_then(MarkerActivity::drag_axis))
            .unwrap_or_else(|| {
                self.axis(
                    sections.iter().flat_map(|s| s.layers),
                    transport,
                    pointer,
                    viewport_rem,
                )
            });
        let secondary = transport.is_some_and(Transport::secondary_ruler_enabled);
        if can_reveal
            && let Some(beat) = cue.or(pointer.filter(|_| self.follow_playhead)).or(reveal)
        {
            self.follow(axis, beat, window.rem_size());
        }
        let mut body = div()
            .w(rems(axis.header + axis.width()))
            .flex_none()
            .when_some(marker_state.filter(|_| markers_visible), |body, state| {
                body.child(self.marker_row(axis, state, editable, cx))
            })
            .child(self.time_row(axis, transport, false, editable, cx));
        if secondary {
            body = body.child(self.time_row(axis, transport, true, false, cx));
        }
        for (g, section) in sections.iter().enumerate() {
            let label = match section.kind {
                "tracks" => "Tracks",
                "patterns" => "Pattern sources",
                "nested" => "PolyObject",
                _ => "Sound layers",
            };
            body = body.child(
                div()
                    .id(("group", g))
                    .child(
                        div()
                            .bg(rgb(0x1c2a45))
                            .py_1()
                            .px_2()
                            .truncate()
                            .text_color(rgb(0xc1d6f6))
                            .child(if section.name.is_empty() {
                                label.to_owned()
                            } else {
                                format!("{label}  ·  {}", section.name)
                            }),
                    )
                    .when(section.layers.is_empty(), |el| {
                        el.child(div().p_3().child("No layers in this group."))
                    })
                    .children(
                        section
                            .layers
                            .iter()
                            .enumerate()
                            .map(|(l, layer)| self.layer(g, l, layer, axis, cx)),
                    ),
            );
        }
        if let Some(t) = transport {
            body = body.relative().children(self.overlay(
                axis,
                t,
                pointer,
                secondary,
                markers_visible,
            ));
        }
        let marker_controls = marker_state.map(|state| self.marker_controls(state, editable, cx));
        if invalidated || marker_invalidated {
            cx.notify();
        }
        let score_name = if nested {
            sections[0].name.to_owned()
        } else {
            "Score".into()
        };
        let empty = sections.is_empty();
        self.zoom = self.zoom.min(axis.max_zoom_step());
        let timeline = cx.weak_entity();
        let scroll = self.scroll.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x0d0d1a))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .h(rems(28. / 16.))
                    .text_size(rems(12. / 16.))
                    .line_height(rems(1.))
                    .bg(rgb(0x16213e))
                    .border_b_1()
                    .border_color(rgba(0x0f346066))
                    .when(nested, |el| {
                        el.child(
                            div().debug_selector(|| "timeline-back".into()).child(
                                Button::new("timeline-back")
                                    .label("Back")
                                    .ghost()
                                    .compact()
                                    .h(rems(22. / 16.))
                                    .on_click(cx.listener(|s, _, _, cx| s.navigate(None, cx))),
                            ),
                        )
                    })
                    .child(
                        div().flex_1().min_w_0().truncate().child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .rounded(rems(3. / 16.))
                                        .px_2()
                                        .py(rems(2. / 16.))
                                        .bg(rgba(0x6b9ee833))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child("Score"),
                                )
                                .child(div().truncate().child(if nested {
                                    score_name
                                } else {
                                    "Root".into()
                                })),
                        ),
                    )
                    .child(self.zoom_button(axis, false, cx))
                    .child(div().text_size(rems(0.75)).child(format!(
                        "{}×",
                        (f64::from(1 << self.zoom).min(axis.max_zoom_factor) * 100.).round() / 100.
                    )))
                    .child(self.zoom_button(axis, true, cx))
                    .children(marker_controls),
            )
            .when(empty, |el| {
                el.child(div().p_3().child("This score has no layer groups."))
            })
            .child(
                div()
                    .id("timeline-scroll")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_scroll()
                    .track_scroll(&self.scroll)
                    .child(body)
                    .child(
                        canvas(
                            move |_, window, cx| {
                                // ScrollHandle learns the viewport in prepaint.
                                let measured = scroll.bounds().size.width / window.rem_size();
                                if measured > 0. && measured != viewport_rem {
                                    cx.defer(move |cx| {
                                        let _ = timeline.update(cx, |_, cx| cx.notify());
                                    });
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size(px(0.)),
                    ),
            )
    }
}

#[cfg(test)]
#[path = "timeline_test.rs"]
mod tests;
