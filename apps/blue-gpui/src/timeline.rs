//! Authored beat positions, independent of playback and of application zoom.
#[path = "timeline/ruler.rs"]
mod ruler;
use crate::{engine::Player, project::Preview};
use blue_data::project::{Transport, TransportPatch};
use ruler::Gesture;
pub(super) struct SetRange(pub TransportPatch);
impl EventEmitter<SetRange> for Timeline {}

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

const HEADER: f32 = 9.;
const TICK: f32 = 4.;
const RULER_HEIGHT: f32 = 20. / 16.;
const ROW: f32 = 3.625;
const MAX_ZOOM: u8 = 5;

// The beat interval grows with the score. Even extreme coordinates must
// never allocate a widget per beat or feed infinity to the layout engine.
#[derive(Clone, Copy)]
struct Axis {
    first: f64,
    interval: f64,
    ticks: usize,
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
            high = high
                .max(t.score_end)
                .max(t.patch.range.end)
                .max(t.patch.range.start);
            for (_, beat) in &t.markers {
                high = high.max(*beat);
            }
        }
        // Divide before subtracting to avoid overflow for a wide mixed-sign span.
        let step = 2_f64.powf((high / 8. - low / 8.).log2().ceil() - f64::from(zoom));
        let first = (low / step).floor();
        let ticks = ((high / step).ceil() - first) as usize;
        Self {
            first,
            interval: step,
            ticks,
        }
    }

    // Global score events and release tails may outlast the visible objects.
    // Keep the head on the correct tick. At extreme magnifications double
    // the tick interval instead of allocating unbounded labels or pinning it.
    fn extend_to(&mut self, beat: f64) {
        if !beat.is_finite() {
            return;
        }
        while beat / self.interval - self.first > 1024. {
            self.interval *= 2.;
            self.first = (self.first * 0.5).floor();
        }
        self.ticks = self
            .ticks
            .max((beat / self.interval - self.first).ceil() as usize);
    }

    fn width(self) -> f32 {
        (self.ticks + 1) as f32 * TICK
    }

    fn bounds(self, item: &TimelineObject) -> (f32, f32) {
        let left = (item.start_beat / self.interval - self.first) as f32 * TICK;
        // Give very short and zero-duration objects a visible marker.
        let width = (item.duration_beats / self.interval) as f32 * TICK;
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
    project: Entity<Preview>,
    groups: Vec<TimelineGroup>,
    path: Vec<Location>,
    zoom: u8,
    scroll: ScrollHandle,
    player: Entity<Player>,
    gesture: Option<Gesture>,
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
            gesture: None,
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
        self.reveal_zero = false;
        if let Some(location) = location {
            self.path.push(location);
        } else {
            self.path.pop();
        }
        self.scroll.set_offset(Point::default());
        cx.notify();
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
                    .on_click(cx.listener(move |this, _, _, cx| {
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
                    .w(rems(HEADER))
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
                            .left(rems(i as f32 * TICK))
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

    fn zoom_button(&self, increase: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (name, label, disabled) = if increase {
            ("Zoom timeline in", "+", self.zoom == MAX_ZOOM)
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
                    .label(label)
                    .accessibility_label(name)
                    .tooltip(name)
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.gesture = None;
                        let old = this.zoom;
                        this.zoom = if increase {
                            (old + 1).min(MAX_ZOOM)
                        } else {
                            old.saturating_sub(1)
                        };
                        let mut offset = this.scroll.offset();
                        offset.x *= 2_f32.powi(i32::from(this.zoom) - i32::from(old));
                        this.scroll.set_offset(offset);
                        cx.notify();
                    })),
            )
    }
}

impl Render for Timeline {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let nested = !self.path.is_empty();
        let project = self.project.read(cx);
        let transport = project.transport.as_ref().filter(|_| !nested);
        let editable = transport.is_some() && project.can_set_range(cx);
        let invalidated = self.gesture.as_ref().is_some_and(|g| {
            !editable || transport.map(|t| &t.patch) != Some(&g.base) || window.rem_size() != g.rem
        });
        if invalidated {
            self.gesture = None;
        }
        let start = transport.map(|t| t.patch.range.start);
        let reveal = start.filter(|_| self.last_start != start);
        let cue = self.reveal_zero.then_some(0.);
        let viewport_ready = self.scroll.bounds().size.width > px(0.);
        let can_reveal = self.gesture.is_none() && viewport_ready;
        if can_reveal {
            self.reveal_zero = false;
        }
        if reveal.is_none() || viewport_ready {
            self.last_start = start;
        }
        let sections = self.sections();
        let mut axis = Axis::new(sections.iter().flat_map(|s| s.layers), self.zoom, transport);
        let pointer = transport.and_then(|t| self.player.read(cx).elapsed().map(|e| t.playhead(e)));
        if let Some(g) = &self.gesture {
            axis = g.axis;
        } else if let Some(beat) = pointer {
            axis.extend_to(beat);
        }
        if can_reveal && let Some(beat) = cue.or(pointer.filter(|_| project.follow)).or(reveal) {
            self.follow(axis, beat, window.rem_size());
        }
        let mut body = div().w(rems(HEADER + axis.width())).flex_none().child(
            div()
                .flex()
                .h(rems(RULER_HEIGHT))
                .items_center()
                .bg(cx.theme().background)
                .text_size(rems(11. / 16.))
                .text_color(cx.theme().muted_foreground)
                .child(div().w(rems(HEADER)).px_2().child(if nested {
                    "Local beats"
                } else {
                    "Beats"
                }))
                .child(
                    div()
                        .relative()
                        .w(rems(axis.width()))
                        .h_full()
                        .when(editable, |el| self.ruler(el, axis, cx))
                        .children((0..=axis.ticks).map(|i| {
                            div()
                                .debug_selector(move || format!("timeline-tick-{i}"))
                                .absolute()
                                .left(rems(i as f32 * TICK))
                                .w(rems(TICK))
                                .h_full()
                                .border_l_1()
                                .border_color(rgba(0xffffff2e))
                                .pt(rems(1. / 16.))
                                .line_height(rems(14. / 16.))
                                .pl_1()
                                .truncate()
                                .child(axis.label(i))
                        })),
                ),
        );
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
            body = body.relative().children(self.overlay(axis, t, pointer));
        }
        if invalidated {
            cx.notify();
        }
        if cue.or(reveal).is_some() && !viewport_ready {
            // ScrollHandle learns its viewport in prepaint, after first render.
            let timeline = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = timeline.update(cx, |this, cx| {
                    if this.scroll.bounds().size.width > px(0.) {
                        cx.notify();
                    }
                });
            });
        }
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
                    .p_1()
                    .bg(rgb(0x151f36))
                    .when(nested, |el| {
                        el.child(
                            div().debug_selector(|| "timeline-back".into()).child(
                                Button::new("timeline-back")
                                    .label("Back")
                                    .ghost()
                                    .on_click(cx.listener(|s, _, _, cx| s.navigate(None, cx))),
                            ),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px_1()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(if nested {
                                sections[0].name.to_owned()
                            } else {
                                "Score".into()
                            }),
                    )
                    .child(self.zoom_button(false, cx))
                    .child(
                        div()
                            .text_size(rems(0.75))
                            .child(format!("{}×", 1 << self.zoom)),
                    )
                    .child(self.zoom_button(true, cx)),
            )
            .when(sections.is_empty(), |el| {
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
                    .child(body),
            )
    }
}

#[cfg(test)]
#[path = "timeline_test.rs"]
mod tests;
