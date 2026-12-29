//! Place the mono readout over the Score viewport in its own host window.
use super::*;
use crate::style::{TextRole, unit};

pub(super) fn paint(hit: &PointHit, window: &mut Window, cx: &mut App) {
    let (beat, value) = hit.value;
    let x = format!("x: {}", coordinate(beat));
    let y = value_text(value, &hit.line.unit);
    let rem = window.rem_size();
    let padding = rem * crate::style::rem_value(4.);
    let leading = unit(TextRole::Subheadline.line_height()).to_pixels(rem);
    let font = font(cx.theme().mono_font_family.clone());
    let [x, y] = [x, y].map(|text| {
        let run = TextRun {
            len: text.len(),
            font: font.clone(),
            color: rgb(palette::EMPHASIS).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window.text_system().shape_line(
            text.into(),
            unit(TextRole::Subheadline.size()).to_pixels(rem),
            &[run],
            None,
        )
    });
    let surface = window.content_mask().bounds;
    let viewport = surface.size;
    let size = size(
        (x.width.max(y.width) + padding * 2.).min(viewport.width),
        leading * 2. + padding * 2.,
    );
    let gap = rem * crate::style::rem_value(7.);
    let origin = surface.origin + readout_origin(hit.center - surface.origin, size, viewport, gap);
    let bounds = Bounds::new(origin, size);
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        window.paint_quad(quad(
            bounds,
            px(2.),
            rgba(palette::READOUT),
            px(1.),
            rgb(palette::SURFACE_EDGE),
            BorderStyle::Solid,
        ));
        let origin = origin + point(padding, padding);
        let _ = x.paint(origin, leading, TextAlign::Left, None, window, cx);
        let _ = y.paint(
            origin + point(px(0.), leading),
            leading,
            TextAlign::Left,
            None,
            window,
            cx,
        );
    });
}

pub(super) fn readout_origin(
    center: Point<Pixels>,
    label: Size<Pixels>,
    viewport: Size<Pixels>,
    gap: Pixels,
) -> Point<Pixels> {
    let right = center.x + gap;
    let x = if right + label.width <= viewport.width {
        right
    } else {
        center.x - gap - label.width
    };
    let y = if center.y + label.height <= viewport.height {
        center.y
    } else {
        center.y - label.height
    };
    point(
        x.clamp(px(0.), (viewport.width - label.width).max(px(0.))),
        y.clamp(px(0.), (viewport.height - label.height).max(px(0.))),
    )
}

pub(super) fn coordinate(value: f64) -> String {
    let value = format!("{value:.10}");
    let trimmed = value.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" {
        "0".into()
    } else {
        trimmed.into()
    }
}

pub(super) fn value_text(value: f64, unit: &str) -> String {
    let value = coordinate(value);
    if unit.is_empty() {
        return format!("y: {value}");
    }
    // The authored unit can contain XML line breaks, while GPUI's shaper
    // takes one line at a time. Normalize only this annotation.
    let unit = unit.replace("\r\n", " ").replace(['\r', '\n'], " ");
    format!("y: {value} {unit}")
}
