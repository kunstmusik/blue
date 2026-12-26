//! Match the two content-sized cards in Electron's ToolbarDisplays.
use super::{Layout, PlayheadClock, details, format, readout::Menu};
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::{RenderRange, Transport};
use gpui_kit::component::menu::ContextMenuExt;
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
    recovery: Option<&'static str>,
    menu: Option<Menu>,
    cx: &App,
) -> impl IntoElement + use<> {
    let (playhead, selection, tip) = if let Some(t) = project {
        // Use the same transient interval the timeline is currently painting.
        let range = preview.unwrap_or(t.patch.range);
        (
            format::playhead_modes(
                t,
                range.start,
                clock,
                menu.as_ref().map(|m| m.modes).unwrap_or_default(),
            ),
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
    render_cards(layout, playhead, selection, tip, recovery, menu, cx)
}

pub(super) fn welcome_cards(layout: Layout, cx: &App) -> impl IntoElement + use<> {
    // Electron's initial transport display uses beats and Time at the origin.
    render_cards(
        layout,
        ["0.00".into(), format::clock(0.)],
        std::array::from_fn(|_| "—".into()),
        None,
        None,
        None,
        cx,
    )
}

fn render_cards(
    layout: Layout,
    playhead: [String; 2],
    selection: [String; 3],
    tip: Option<String>,
    recovery: Option<&'static str>,
    menu: Option<Menu>,
    cx: &App,
) -> impl IntoElement + use<> {
    let wide = layout.width >= 1360.;
    let pair = layout.width >= 354.;
    let play_target = if wide { 236. } else { 192. };
    let selection_target = if wide { 268. } else { 256. };
    let compact_text = layout.width < 484.;
    let (play_min, selection_min) = if pair {
        let available = (layout.width - 2. * layout.horizontal_padding() - 12.).max(0.);
        if available >= play_target + selection_target {
            (play_target, selection_target)
        } else {
            let play = (available * (192. / 448.)).min(play_target);
            (play, (available - play).min(selection_target))
        }
    } else {
        (
            (layout.width - 2. * layout.horizontal_padding()).min(192.),
            0.,
        )
    };
    let play_gap = if wide {
        20.
    } else if compact_text {
        6.
    } else {
        8.
    };
    let selection_gap = if wide {
        14.
    } else if compact_text {
        6.
    } else {
        8.
    };
    let selection_label = format!(
        "Selection start {}, end {}, length {}",
        selection[0], selection[1], selection[2]
    );
    let playhead_label = if pair {
        format!("Playhead {}", playhead.join(" "))
    } else {
        format!("Playhead {}, {selection_label}", playhead.join(" "))
    };
    let mut playhead = playhead;
    let mut playhead_label = playhead_label;
    if let Some(status) = recovery {
        playhead_label.push_str(&format!(", Audio Engine {status}"));
        if layout.values_only() {
            playhead[1] = status.into();
        }
    }
    div()
        .id("transport-time")
        .when(recovery.is_some(), |row| {
            row.debug_selector(|| "audio-recovery-status".into())
        })
        .flex()
        // In a single row flex leaves room for the controls. In a column
        // the main axis is vertical, so cap the readouts horizontally.
        .min_w_0()
        .when(!layout.single_row(), |row| {
            row.flex_none().max_w(unit(
                (layout.width - 2. * layout.horizontal_padding()).max(0.),
            ))
        })
        .gap(unit(12.))
        .when_some(tip, |el, tip| {
            // In a constrained row expose exactly the displayed units. Appending
            // the precise beat coordinates here would duplicate the labels and
            // push the tooltip outside the viewport at high zoom.
            let tip = if layout.width < 580. {
                format!(
                    "Play  {}\n{}\nStart  {}\nEnd  {}\nLength  {}",
                    playhead[0], playhead[1], selection[0], selection[1], selection[2]
                )
            } else {
                tip
            };
            el.tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
        })
        .child(
            card(layout, recovery.unwrap_or("PLAYHEAD"), play_min, cx)
                .id("playhead")
                .role(Role::Label)
                .aria_label(playhead_label)
                .debug_selector(|| "blue-time".into())
                .child(values(
                    playhead,
                    compact_text,
                    play_gap,
                    ["blue-time-primary", "blue-time-secondary"],
                    cx,
                ))
                .map(|card| match menu {
                    Some(menu) => card
                        .context_menu(move |popup, window, cx| menu.build(popup, window, cx))
                        .into_any_element(),
                    None => card.into_any_element(),
                }),
        )
        .when(pair, |el| {
            el.child(
                card(layout, "SELECTION", selection_min, cx)
                    .id("selection")
                    .role(Role::Label)
                    .aria_label(selection_label)
                    .debug_selector(|| "blue-range".into())
                    .child(values(
                        selection,
                        compact_text,
                        selection_gap,
                        ["blue-range-start", "blue-range-end", "blue-range-length"],
                        cx,
                    )),
            )
        })
}

fn card(layout: Layout, label: &'static str, min_width: f32, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w(unit(min_width))
        .h(unit(layout.card_height()))
        .rounded(unit(12.))
        .bg(rgba(palette::READOUT))
        .border_1()
        .border_color(Hsla::from(rgb(palette::SURFACE_EDGE)).opacity(0.8))
        .px(unit(12.))
        .py(unit(if layout.values_only() { 1. } else { 6. }))
        .gap(unit(2.))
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
                    .blue_text(TextRole::Subheadline)
                    .text_color(cx.theme().muted_foreground)
                    .children(label.chars().map(|ch| ch.to_string())),
            )
        })
        .text_color(rgb(palette::BRIGHT))
        .blue_text(TextRole::Body)
}

fn values<const N: usize>(
    values: [String; N],
    compact_text: bool,
    gap: f32,
    selectors: [&'static str; N],
    cx: &App,
) -> Div {
    div()
        .font_family(cx.theme().mono_font_family.clone())
        .flex()
        .w_full()
        .when(compact_text, |row| row.blue_text(TextRole::Subheadline))
        .gap(unit(gap))
        .items_baseline()
        .children(values.into_iter().enumerate().map(|(index, value)| {
            div()
                .debug_selector(move || selectors[index].into())
                .flex_grow(1.)
                // Preserve the ticking seconds and frames when space runs
                // out. The card label and tooltip keep the entire value.
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis_start()
                .text_right()
                .when(N == 2 && index == 0, |el| {
                    el.font_weight(FontWeight::MEDIUM)
                })
                .child(value)
        }))
}
