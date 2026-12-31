//! Render the measured performance surface using Electron's BSB widget palette.
mod controls;

use super::layout::{Layout, Placed, Rect, TextLine};
use crate::style::palette;
use blue_data::project::{BsbAxis, BsbKind, BsbOrientation};
use gpui_kit::{component::ActiveTheme, *};

const CONTROL: u32 = 0x111a2d;
const INPUT: u32 = 0x0a0f1a;
const READOUT: u32 = 0x141d2d;
const PLOT: u32 = 0x000000;
const TRACK: u32 = 0x3f6696;
const SOFT_BORDER: u32 = palette::DIVIDER;
const FAINT_BORDER: u32 = palette::FAINT_DIVIDER;

#[derive(Default)]
pub(super) struct Overlay<'a> {
    pub drag: Option<(usize, &'a Placed)>,
    pub lines: Option<&'a [usize]>,
    pub automation: Option<&'a super::machine::Preview>,
}

pub(super) fn paint(
    layout: &Layout,
    origin: Point<Pixels>,
    scale: f32,
    overlay: Overlay<'_>,
    window: &mut Window,
    cx: &mut App,
) {
    let clip = window.content_mask().bounds;
    let mut canvas = Canvas {
        origin,
        scale,
        window,
        cx,
    };
    for (index, item) in layout.items.iter().enumerate() {
        if !canvas.bounds(item.outer).intersects(&clip) {
            continue;
        }
        let line = overlay.lines.and_then(|lines| lines.get(index).copied());
        if let Some((_, preview)) = overlay.drag.filter(|(active, _)| *active == index) {
            canvas.widget(preview, line);
        } else if let Some(automation) = overlay.automation {
            canvas.widget(&automation.item(item), line);
        } else {
            canvas.widget(item, line);
        }
    }
}

struct Canvas<'a> {
    origin: Point<Pixels>,
    scale: f32,
    window: &'a mut Window,
    cx: &'a mut App,
}

impl Canvas<'_> {
    fn widget(&mut self, item: &Placed, line: Option<usize>) {
        match &item.widget.kind {
            BsbKind::Group {
                background_color,
                border_color,
                label_text_color,
                ..
            } => {
                let edge = authored_color(border_color, rgb(TRACK));
                let background = authored_color(
                    background_color,
                    rgba(crate::style::palette::BSB_GROUP_FILL),
                );
                self.boxed(item.body, 0., background, edge);
                if let Some(label) = item.label {
                    self.rect(label, 0., edge);
                    self.label(
                        // The title can set the group's minimum width. Keep
                        // its full measured run inside the centered clip.
                        label,
                        &item.text,
                        authored_color(label_text_color, rgb(palette::BRIGHT)),
                        true,
                    );
                }
            }
            BsbKind::Label { .. } => {
                self.label(item.body, &item.text, rgb(palette::EMPHASIS), false);
            }
            BsbKind::Knob {
                min, max, value, ..
            } => {
                if let Some(label) = item.label {
                    self.label(label, &item.text, rgb(palette::EMPHASIS), true);
                }
                self.knob(item.body, normalized(*value, *min, *max));
                if let Some(readout) = item.value {
                    self.readout(readout, *value, true);
                }
            }
            BsbKind::Slider {
                orientation,
                min,
                max,
                value,
                ..
            } => {
                self.slider(item.body, *orientation, normalized(*value, *min, *max));
                if let Some(readout) = item.value {
                    self.readout(readout, *value, false);
                }
            }
            BsbKind::SliderBank {
                orientation,
                min,
                max,
                sliders,
                ..
            } => {
                self.boxed(
                    item.outer,
                    4.,
                    rgb(palette::SURFACE).opacity(0.3),
                    rgba(SOFT_BORDER),
                );
                self.clipped(item.body, |canvas| {
                    for (slider, geometry) in sliders.iter().zip(&item.sliders) {
                        canvas.slider(
                            geometry.body,
                            *orientation,
                            normalized(slider.value, *min, *max),
                        );
                        if let Some(readout) = geometry.value {
                            canvas.readout(readout, slider.value, false);
                        }
                    }
                });
            }
            BsbKind::XyController { x_axis, y_axis, .. } => {
                self.xy(item, x_axis, y_axis);
            }
            BsbKind::Dropdown {
                selected_index,
                font_size,
                items,
                ..
            } => {
                let fallback = if item.widget.name.is_empty() {
                    "Dropdown"
                } else {
                    &item.widget.name
                };
                let label = items
                    .get((*selected_index).min(items.len().saturating_sub(1)))
                    .map(|choice| choice.name.as_str())
                    .filter(|name| !name.is_empty())
                    .unwrap_or(fallback);
                self.choice(item, label, *font_size as f32, false);
            }
            BsbKind::SubChannelDropdown { channel_output, .. } => {
                let label = if channel_output.is_empty() {
                    "Master"
                } else {
                    channel_output
                };
                self.choice(item, label, 13., true);
            }
            BsbKind::CheckBox { selected, .. } => {
                self.checkbox(item.body, *selected);
                if let Some(label) = item.label {
                    self.label(label, &item.text, rgb(palette::EMPHASIS), false);
                }
            }
            BsbKind::Value { .. } if line.is_none() => {
                self.boxed(
                    item.body,
                    4.,
                    rgba(crate::style::palette::BSB_PLACEHOLDER),
                    rgba(crate::style::palette::BSB_PLACEHOLDER_EDGE),
                );
                let name = if item.widget.name.is_empty() {
                    "BSBValue"
                } else {
                    &item.widget.name
                };
                self.text(
                    item.body,
                    name,
                    font("Roboto"),
                    12.,
                    rgb(palette::MUTED),
                    TextAlign::Center,
                );
            }
            BsbKind::Value { value, .. } => {
                self.boxed(item.body, 4., rgb(INPUT), rgba(SOFT_BORDER));
                self.text(
                    item.body,
                    &format!("{value:.4}"),
                    font(self.cx.theme().mono_font_family.clone()),
                    13.,
                    rgb(palette::PRIMARY),
                    TextAlign::Center,
                );
            }
            BsbKind::TextField { value, .. } => {
                self.boxed(item.outer, 4., rgb(INPUT), rgba(SOFT_BORDER));
                self.text(
                    inset_x(item.body, 8.),
                    value,
                    font("Roboto"),
                    13.,
                    rgb(palette::FOREGROUND),
                    TextAlign::Left,
                );
            }
            BsbKind::FileSelector { path, .. } => {
                self.boxed(
                    item.outer,
                    4.,
                    rgb(palette::SURFACE).opacity(0.3),
                    rgba(SOFT_BORDER),
                );
                let radius = px(3. * self.scale);
                self.window
                    .paint_quad(
                        fill(self.bounds(item.body), rgb(INPUT)).corner_radii(Corners {
                            top_left: radius,
                            top_right: px(0.),
                            bottom_right: px(0.),
                            bottom_left: radius,
                        }),
                    );
                let label = if path.is_empty() { "(none)" } else { path };
                self.text(
                    inset_x(item.body, 6.),
                    label,
                    font("Roboto"),
                    13.,
                    rgb(palette::FOREGROUND),
                    TextAlign::Left,
                );
                if let Some(button) = item.value {
                    self.rect(Rect { w: 1., ..button }, 0., rgba(SOFT_BORDER));
                    self.text(
                        button,
                        "...",
                        font("Roboto"),
                        12.,
                        rgb(palette::MUTED),
                        TextAlign::Center,
                    );
                }
            }
            BsbKind::LineObject {
                width,
                height,
                lines,
                ..
            } => {
                self.line_object(
                    item,
                    *width as f32,
                    *height as f32,
                    lines,
                    line.unwrap_or_default(),
                );
            }
        }
    }

    fn choice(&mut self, item: &Placed, label: &str, font_px: f32, subchannel: bool) {
        let rect = item.body;
        let arrow_size = if subchannel { 14. } else { 12. };
        let arrow_color = rgb(if subchannel {
            palette::MUTED
        } else {
            palette::BRIGHT
        });
        let arrow = (rect.x + rect.w - 9. - arrow_size / 2., rect.y + rect.h / 2.);
        self.boxed(rect, 4., rgb(CONTROL), rgb(palette::SURFACE_EDGE));
        let text_rect = Rect {
            x: rect.x + 9.,
            w: rect.w - 22. - arrow_size,
            ..rect
        };
        if item.text.is_empty() {
            self.text(
                text_rect,
                label,
                font("Roboto"),
                font_px,
                rgb(palette::BRIGHT),
                TextAlign::Left,
            );
        } else {
            self.label(text_rect, &item.text, rgb(palette::BRIGHT), false);
        }
        self.chevron(arrow, arrow_size, Chevron::Down, arrow_color);
    }

    fn readout(&mut self, rect: Rect, value: f64, knob: bool) {
        self.rect(rect, if knob { 3. } else { 6. }, rgb(READOUT));
        self.text(
            rect,
            &short_value(value),
            font("Roboto"),
            12.,
            rgb(if knob {
                palette::EMPHASIS
            } else {
                crate::style::palette::BSB_VALUE
            }),
            TextAlign::Center,
        );
    }

    fn bounds(&self, r: Rect) -> Bounds<Pixels> {
        Bounds::new(
            self.point(r.x, r.y),
            size(px(r.w * self.scale), px(r.h * self.scale)),
        )
    }

    fn point(&self, x: f32, y: f32) -> Point<Pixels> {
        self.origin + point(px(x * self.scale), px(y * self.scale))
    }

    fn rect(&mut self, rect: Rect, radius: f32, color: Rgba) {
        if rect.w > 0. && rect.h > 0. {
            let radius = radius.min(rect.w / 2.).min(rect.h / 2.);
            self.window
                .paint_quad(fill(self.bounds(rect), color).corner_radii(px(radius * self.scale)));
        }
    }

    fn boxed(&mut self, rect: Rect, radius: f32, bg: Rgba, edge: Rgba) {
        if rect.w > 0. && rect.h > 0. {
            self.window.paint_quad(quad(
                self.bounds(rect),
                px(radius * self.scale),
                bg,
                px(self.scale),
                edge,
                BorderStyle::Solid,
            ));
        }
    }

    fn circle(&mut self, x: f32, y: f32, r: f32, color: Rgba) {
        self.rect(
            Rect {
                x: x - r,
                y: y - r,
                w: 2. * r,
                h: 2. * r,
            },
            r,
            color,
        );
    }

    fn clipped(&mut self, rect: Rect, draw: impl FnOnce(&mut Canvas<'_>)) {
        if rect.w > 0. && rect.h > 0. {
            let mask = ContentMask {
                bounds: self.bounds(rect),
            };
            let origin = self.origin;
            let scale = self.scale;
            let cx = &mut *self.cx;
            self.window.with_content_mask(Some(mask), |window| {
                draw(&mut Canvas {
                    origin,
                    scale,
                    window,
                    cx,
                });
            });
        }
    }

    fn label(&mut self, rect: Rect, lines: &[TextLine], color: Rgba, centered: bool) {
        let height: f32 = lines.iter().map(|line| line.height).sum();
        self.clipped(rect, |canvas| {
            let mut y = rect.y + (rect.h - height) / 2.;
            for line in lines {
                let mut x = rect.x;
                if centered || line.centered {
                    x += (rect.w - line.width) / 2.;
                }
                for run in &line.runs {
                    let color = run
                        .color
                        .as_deref()
                        .map_or(color, |value| authored_color(value, color));
                    let run_rect = Rect {
                        x,
                        y,
                        w: run.width,
                        h: line.height,
                    };
                    canvas.shape_text(
                        run_rect,
                        &run.text,
                        run.font.clone(),
                        run.size,
                        color,
                        TextAlign::Left,
                    );
                    x += run.width;
                }
                y += line.height;
            }
        });
    }

    fn text(
        &mut self,
        rect: Rect,
        label: &str,
        font: Font,
        font_px: f32,
        color: Rgba,
        align: TextAlign,
    ) {
        // HTML input elements normalize line breaks for display. Leave the model
        // text untouched when displaying a single line in the performance view.
        let single_line = label.replace(['\r', '\n'], "");
        self.clipped(rect, |canvas| {
            canvas.shape_text(rect, &single_line, font, font_px, color, align)
        });
    }

    fn shape_text(
        &mut self,
        rect: Rect,
        label: &str,
        font: Font,
        font_px: f32,
        color: Rgba,
        align: TextAlign,
    ) {
        if label.is_empty() || font_px <= 0. || !font_px.is_finite() {
            return;
        }
        let run = TextRun {
            len: label.len(),
            font,
            color: color.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let bounds = self.bounds(rect);
        let line = self.window.text_system().shape_line(
            label.into(),
            px(font_px * self.scale),
            &[run],
            None,
        );
        let _ = line.paint(
            bounds.origin,
            bounds.size.height,
            align,
            Some(bounds.size.width),
            self.window,
            self.cx,
        );
    }

    fn path(&mut self, builder: PathBuilder, color: Rgba) {
        if let Ok(path) = builder.build() {
            self.window.paint_path(path, color);
        }
    }

    fn polyline(&mut self, coords: impl IntoIterator<Item = (f32, f32)>, width: f32, color: Rgba) {
        let mut coords = coords.into_iter();
        let Some((x, y)) = coords.next() else {
            return;
        };
        let mut builder = PathBuilder::stroke(px(width * self.scale)).with_style(
            PathStyle::Stroke(StrokeOptions {
                line_width: width * self.scale,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..StrokeOptions::default()
            }),
        );
        builder.move_to(self.point(x, y));
        for (x, y) in coords {
            builder.line_to(self.point(x, y));
        }
        self.path(builder, color);
    }

    fn chevron(&mut self, (x, y): (f32, f32), size: f32, direction: Chevron, color: Rgba) {
        let arm = size / 4.;
        let thickness = size / 12.;
        let points = match direction {
            Chevron::Down => [
                (x - arm, y - arm / 2.),
                (x, y + arm / 2.),
                (x + arm, y - arm / 2.),
            ],
            Chevron::Left => [
                (x + arm / 2., y - arm),
                (x - arm / 2., y),
                (x + arm / 2., y + arm),
            ],
            Chevron::Right => [
                (x - arm / 2., y - arm),
                (x + arm / 2., y),
                (x - arm / 2., y + arm),
            ],
        };
        self.polyline(points, thickness, color);
    }
}

#[derive(Clone, Copy)]
enum Chevron {
    Down,
    Left,
    Right,
}

fn inset_x(rect: Rect, amount: f32) -> Rect {
    Rect {
        x: rect.x + amount,
        w: (rect.w - 2. * amount).max(0.),
        ..rect
    }
}

fn authored_color(text: &str, fallback: Rgba) -> Rgba {
    let hex = text.strip_prefix("0x").or_else(|| text.strip_prefix('#'));
    let Some(hex) = hex else {
        return fallback;
    };
    let Ok(bits) = u32::from_str_radix(hex, 16) else {
        return fallback;
    };
    match hex.len() {
        6 => rgb(bits),
        8 => rgba(bits),
        _ => fallback,
    }
}

fn xy_position(plane: Rect, x_axis: &BsbAxis, y_axis: &BsbAxis) -> (f32, f32) {
    (
        plane.x + plane.w * normalized(x_axis.value, x_axis.min, x_axis.max),
        plane.y + plane.h * normalized(y_axis.value, y_axis.min, y_axis.max),
    )
}

pub(super) fn xy_focus_rect(item: &Placed, part: usize) -> Rect {
    let plane = item.body;
    let BsbKind::XyController { x_axis, y_axis, .. } = &item.widget.kind else {
        return plane;
    };
    let (x, y) = xy_position(plane, x_axis, y_axis);
    if part == super::numeric::X_AXIS {
        let w = plane.w.min(3.);
        let x = (x - w / 2.).clamp(plane.x, plane.x + (plane.w - w));
        Rect { x, w, ..plane }
    } else {
        let h = plane.h.min(3.);
        let y = (y - h / 2.).clamp(plane.y, plane.y + (plane.h - h));
        Rect { y, h, ..plane }
    }
}

fn normalized(value: f64, minimum: f64, maximum: f64) -> f32 {
    let span = maximum - minimum;
    let ratio = if span == 0. {
        0.
    } else {
        (value - minimum) / span
    };
    if ratio.is_nan() {
        0.
    } else {
        ratio.clamp(0., 1.) as f32
    }
}

fn short_value(value: f64) -> String {
    let normalized = if value == 0. { 0. } else { value };
    let formatted = format!("{normalized:.10}");
    formatted
        .trim_end_matches('0')
        .trim_end_matches('.')
        .chars()
        .take(6)
        .collect()
}
