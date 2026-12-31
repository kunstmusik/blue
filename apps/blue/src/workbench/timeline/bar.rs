//! Palette and compact label geometry from Electron's ScoreObjectBar and
//! bar-renderers/color-utils.ts. Keep all authored channels, ignoring ARGB alpha.
use super::{
    FluentBuilder, FontWeight, IntoElement, ParentElement, Styled, div, linear_color_stop,
    linear_gradient, px, rems, rgb, rgba,
};
use crate::style::{BlueTypography, TextRole};

use crate::style::palette;

const BRIGHTENED_BLACK: u32 = 0x030303;

struct Palette {
    fill: u32,
    header: Option<u32>,
    label: u32,
    light: u32,
    dark: u32,
}

fn channels(color: u32, transform: impl Fn(u32) -> u32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |value, shift| {
        value | (transform((color >> shift) & 255).min(255) << shift)
    })
}

fn scale(color: u32, factor: f64) -> u32 {
    channels(color, |c| (f64::from(c) * factor).round() as u32)
}

fn brighter(color: u32) -> u32 {
    if color == 0 {
        return BRIGHTENED_BLACK;
    }
    channels(color, |c| {
        if c == 0 {
            0
        } else {
            (f64::from(c.max(3)) / 0.7) as u32
        }
    })
}

impl Palette {
    fn new(argb: i32, selected: bool) -> Self {
        let base = (argb as u32) & 0xffffff;
        if selected {
            let fill = brighter(brighter(base));
            let header = (0..4).fold(fill, |rgb, _| {
                channels(rgb, |c| (f64::from(c) * 0.7) as u32)
            });
            Self {
                fill,
                header: Some(header),
                label: palette::BRIGHT,
                light: palette::SCORE_BAR_SELECTED_EDGE,
                dark: palette::SCORE_BAR_SELECTED_EDGE,
            }
        } else {
            let sum = (base >> 16) + ((base >> 8) & 255) + (base & 255);
            Self {
                fill: base,
                header: None,
                label: if sum > 384 {
                    palette::SCORE_BAR_DARK_LABEL
                } else {
                    palette::BRIGHT
                },
                light: scale(base, 1.5),
                dark: scale(base, 0.5),
            }
        }
    }
}

pub(super) fn wave_color(argb: i32, selected: bool) -> super::Hsla {
    let base = (argb as u32) & 0xffffff;
    if selected {
        rgba(palette::SCORE_WAVEFORM_SELECTED).into()
    } else {
        let light = Palette::new(argb, false).label == palette::SCORE_BAR_DARK_LABEL;
        rgb(scale(base, if light { 0.5 } else { 1.4 })).into()
    }
}

pub(super) fn with_body(
    argb: i32,
    selected: bool,
    label: String,
    body: Option<super::AnyElement>,
) -> impl IntoElement {
    let palette = Palette::new(argb, selected);
    div()
        .absolute()
        .inset_0()
        .bg(linear_gradient(
            180.,
            linear_color_stop(rgb(scale(palette.fill, 1.2)), 0.),
            linear_color_stop(rgb(palette.fill), 6. / 21.),
        ))
        .children(body)
        .when_some(palette.header, |el, color| {
            el.child(
                div()
                    .absolute()
                    .top(px(1.))
                    .left_0()
                    .right_0()
                    .h(rems(1.))
                    .bg(rgb(color)),
            )
        })
        .child(
            div()
                .absolute()
                .inset_0()
                .border_t_1()
                .border_l_1()
                .border_color(rgb(palette.light)),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .border_b_1()
                .border_r_1()
                .border_color(rgb(palette.dark)),
        )
        .child(
            div()
                .absolute()
                .left(crate::style::unit(6.))
                .right(crate::style::unit(3.))
                .top(crate::style::unit(2.))
                .truncate()
                .blue_text(TextRole::Subheadline)
                .font_weight(FontWeight::NORMAL)
                .text_color(rgb(palette.label))
                .child(crate::style::measured(label)),
        )
}

#[test]
fn compact_bars_use_authored_colors_and_electron_selection_contrast() {
    let normal = Palette::new(-12566464, false);
    assert_eq!(
        (normal.fill, normal.light, normal.dark),
        (0x404040, 0x606060, 0x202020)
    );
    assert_eq!(normal.label, 0xffffff);
    assert_eq!(Palette::new(0x808080, false).label, 0xffffff);
    assert_eq!(Palette::new(0x808081, false).label, 0);
    let active = Palette::new(-12566464, true);
    assert_eq!((active.fill, active.header), (0x828282, Some(0x1e1e1e)));
    assert_eq!(Palette::new(0, true).fill, 0x040404);
    assert_eq!(Palette::new(0xff4400, true).fill, 0xff8a00);
}

/// Scale light fills as in the Electron preview. Tint dark fills toward
/// white instead of multiplying channels that may already be zero or full.
pub(super) fn frozen_wave_color(argb: i32, selected: bool) -> super::Hsla {
    let fill = Palette::new(argb, selected).fill;
    let luma = 299 * (fill >> 16) + 587 * ((fill >> 8) & 255) + 114 * (fill & 255);
    let ink = if luma >= 128_000 {
        scale(fill, 0.5)
    } else {
        channels(fill, |channel| (channel + 255).div_ceil(2))
    };
    rgb(ink).into()
}

#[test]
fn frozen_waveform_contrasts_with_black_and_saturated_red_without_changing_fill() {
    for (color, ink) in [(0, 0x808080), (0xff0000, 0xff8080)] {
        assert_eq!(Palette::new(color, false).fill, color as u32);
        assert_eq!(frozen_wave_color(color, false), super::Hsla::from(rgb(ink)));
    }
}
