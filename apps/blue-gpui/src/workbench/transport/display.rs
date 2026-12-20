//! Match the two fixed-width cards in Electron's ToolbarDisplays.
use super::{Layout, PlayheadClock, details, format};
use crate::style::{palette, unit};
use blue_data::project::{RenderRange, Transport};
use gpui_kit::{
    component::{ActiveTheme, tooltip::Tooltip},
    prelude::FluentBuilder,
    *,
};

pub(super) fn cards(
    layout: Layout,
    project: Option<&Transport>,
    preview: Option<RenderRange>,
    clock: PlayheadClock,
    cx: &App,
) -> impl IntoElement + use<> {
    let (playhead, selection, tip) = if let Some(t) = project {
        // Use the same transient interval the timeline is currently painting.
        let range = preview.unwrap_or(t.patch.range);
        (
            format::playhead(t, range.start, clock),
            format::selection(t, range),
            Some(details(t, range, clock).join("\n")),
        )
    } else {
        (
            std::array::from_fn(|_| "—".into()),
            std::array::from_fn(|_| "—".into()),
            None,
        )
    };
    render_cards(layout, playhead, selection, tip, cx)
}

pub(super) fn welcome_cards(layout: Layout, cx: &App) -> impl IntoElement + use<> {
    // Electron's initial transport display uses beats and Time at the origin.
    render_cards(
        layout,
        ["0.00".into(), format::clock(0.)],
        std::array::from_fn(|_| "—".into()),
        None,
        cx,
    )
}

fn render_cards(
    layout: Layout,
    playhead: [String; 2],
    selection: [String; 3],
    tip: Option<String>,
    cx: &App,
) -> impl IntoElement + use<> {
    let wide = layout.width >= 1360.;
    let pair = layout.width >= 354.;
    let compact_width = if pair {
        (layout.width - 36.) / 2.
    } else {
        layout.width - 2. * layout.horizontal_padding()
    };
    let play_width = if wide { 236. } else { compact_width.min(192.) };
    let selection_width = if wide { 256. } else { play_width };
    let selection_label = format!(
        "Selection start {}, end {}, length {}",
        selection[0], selection[1], selection[2]
    );
    let playhead_label = if pair {
        format!("Playhead {}", playhead.join(" "))
    } else {
        format!("Playhead {}, {selection_label}", playhead.join(" "))
    };
    div()
        .id("transport-time")
        .flex()
        .flex_none()
        .gap(unit(12.))
        .when_some(tip, |el, tip| {
            el.tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
        })
        .child(
            card(layout, "PLAYHEAD", play_width, cx)
                .id("playhead")
                .role(Role::Label)
                .aria_label(playhead_label)
                .debug_selector(|| "blue-time".into())
                .child(values(
                    playhead,
                    play_width,
                    if wide { 20. } else { 8. },
                    if wide { [0.5, 0.5] } else { [0.4, 0.6] },
                )),
        )
        .when(pair, |el| {
            el.child(
                card(layout, "SELECTION", selection_width, cx)
                    .id("selection")
                    .role(Role::Label)
                    .aria_label(selection_label)
                    .debug_selector(|| "blue-range".into())
                    .child(values(
                        selection,
                        selection_width,
                        if wide { 16. } else { 8. },
                        [1. / 3.; 3],
                    )),
            )
        })
}

fn card(layout: Layout, label: &'static str, width: f32, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(unit(width))
        .h(unit(layout.card_height()))
        .rounded(unit(12.))
        .bg(rgba(palette::READOUT))
        .border_1()
        .border_color(Hsla::from(rgb(palette::SURFACE_EDGE)).opacity(0.8))
        .px(unit(12.))
        .py(unit(if layout.values_only() { 1. } else { 6. }))
        .gap(unit(2.))
        .overflow_hidden()
        .when(!layout.values_only(), |card| {
            card.child(
                div()
                    .flex()
                    .flex_none()
                    .h(unit(14.))
                    // CoreGraphics adds stroke weight to light text on dark
                    // surfaces. Match Chromium's thinner Roboto label on macOS.
                    .gap(unit(if cfg!(target_os = "macos") { 2. } else { 2.2 }))
                    .when(cfg!(target_os = "macos"), |el| {
                        el.font_weight(FontWeight::LIGHT)
                    })
                    .font_family(cx.theme().font_family.clone())
                    .text_size(unit(11.))
                    .line_height(unit(14.))
                    .text_color(cx.theme().muted_foreground)
                    .children(label.chars().map(|ch| ch.to_string())),
            )
        })
        .font_family(cx.theme().mono_font_family.clone())
        .text_color(rgb(palette::BRIGHT))
        .text_size(unit(13.))
        .line_height(unit(16.25))
}

fn values<const N: usize>(values: [String; N], width: f32, gap: f32, fractions: [f32; N]) -> Div {
    let space = width - 26. - gap * (N - 1) as f32;
    div()
        .flex()
        .w_full()
        .when(width < 155., |row| row.text_size(unit(11.)))
        .gap(unit(gap))
        .items_baseline()
        .children(values.into_iter().enumerate().map(|(index, value)| {
            div()
                .w(unit(space * fractions[index]))
                .min_w_0()
                .truncate()
                .text_right()
                .when(N == 2 && index == 0, |el| {
                    el.font_weight(FontWeight::MEDIUM)
                })
                .child(value)
        }))
}
