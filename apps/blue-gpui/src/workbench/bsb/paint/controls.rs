use super::*;

use blue_data::project::{BsbAxis, BsbLine};
use std::f32::consts::PI;

const SLIDER_FILL: u32 = 0x66b1fd;
const SLIDER_THUMB: u32 = 0x26334c;
const KNOB_INDEX: u32 = 0x608ec0;
const KNOB_INDEX_EDGE: u32 = 0x101010;

impl Canvas<'_> {
    pub(super) fn knob(&mut self, rect: Rect, fraction: f32) {
        let center = (rect.x + rect.w / 2., rect.y + rect.h / 2.);
        let diameter = rect.w.min(rect.h) - 2.;
        if diameter <= 0. {
            return;
        }
        let radius = diameter / 2.;
        let sweep = 1.5 * PI;
        let start = 0.75 * PI;
        let rotation = start + sweep * fraction;
        let center_radius = 0.65 * radius;
        let index_radius = diameter / 18.;
        let index_edge = (diameter / 40.).max(0.5);
        let polar = |r| (center.0 + r * rotation.cos(), center.1 + r * rotation.sin());

        let track = |canvas: &Canvas<'_>, mut builder: PathBuilder, sweep: f32| {
            let at = |angle: f32| {
                canvas.point(
                    center.0 + radius * angle.cos(),
                    center.1 + radius * angle.sin(),
                )
            };
            let scaled_radius = px(radius * canvas.scale);
            builder.move_to(canvas.point(center.0, center.1));
            builder.line_to(at(start));
            builder.arc_to(
                point(scaled_radius, scaled_radius),
                px(0.),
                sweep > PI,
                true,
                at(start + sweep),
            );
            builder.close();
            builder
        };

        self.path(
            track(self, PathBuilder::fill(), sweep),
            rgb(PLOT).opacity(0.25),
        );
        if fraction > 0.001 {
            self.path(
                track(self, PathBuilder::fill(), sweep * fraction),
                rgb(TRACK),
            );
        }
        self.path(
            track(self, PathBuilder::stroke(px(0.5 * self.scale)), sweep),
            rgb(PLOT),
        );
        self.circle(center.0, center.1, center_radius, rgb(PLOT));

        self.polyline(
            [polar(radius / 2.), polar(radius - 2.)],
            (diameter / 30.).max(1.5),
            rgb(KNOB_INDEX),
        );
        // A rounded capsule has the same silhouette as the rotated SVG notch.
        let index = [center, polar(center_radius)];
        self.polyline(index, 2. * index_radius + index_edge, rgb(KNOB_INDEX_EDGE));
        self.polyline(index, 2. * index_radius - index_edge, rgb(TRACK));
    }

    pub(super) fn slider(&mut self, rect: Rect, orientation: BsbOrientation, value: f32) {
        const THUMB_RADIUS: f32 = 7.;
        const TRACK_WIDTH: f32 = 4.;
        let cx = rect.x + rect.w / 2.;
        let cy = rect.y + rect.h / 2.;

        let (rail, filled, x, y) = match orientation {
            BsbOrientation::Horizontal => {
                let length = (rect.w - 2. * THUMB_RADIUS).max(0.);
                let rail = Rect {
                    x: rect.x + THUMB_RADIUS,
                    y: cy - TRACK_WIDTH / 2.,
                    w: length,
                    h: TRACK_WIDTH,
                };
                let filled = Rect {
                    w: length * value,
                    ..rail
                };
                (rail, filled, rail.x + filled.w, cy)
            }
            BsbOrientation::Vertical => {
                let length = (rect.h - 2. * THUMB_RADIUS).max(0.);
                let rail = Rect {
                    x: cx - TRACK_WIDTH / 2.,
                    y: rect.y + THUMB_RADIUS,
                    w: TRACK_WIDTH,
                    h: length,
                };
                let y = rail.y + length * (1. - value);
                let filled = Rect {
                    y,
                    h: length * value,
                    ..rail
                };
                (rail, filled, cx, y)
            }
        };

        self.rect(rail, 2., rgb(TRACK));
        self.rect(filled, 2., rgb(SLIDER_FILL));
        self.circle(x, y, THUMB_RADIUS, rgb(SLIDER_FILL));
        self.circle(x, y, THUMB_RADIUS - 2., rgb(SLIDER_THUMB));
    }

    pub(super) fn checkbox(&mut self, rect: Rect, selected: bool) {
        let (x, y) = (rect.x, rect.y);
        self.boxed(
            Rect {
                x,
                y,
                w: 12.5,
                h: 12.5,
            },
            2.,
            rgb(SLIDER_THUMB),
            rgb(TRACK),
        );
        if selected {
            self.polyline(
                [(x + 2., y + 6.), (x + 5., y + 9.), (x + 10., y + 4.)],
                2.,
                rgb(0xf0f0ff),
            );
        }
    }

    pub(super) fn xy(&mut self, item: &Placed, x_axis: &BsbAxis, y_axis: &BsbAxis) {
        let plane = item.body;
        let x = plane.x + plane.w * normalized(x_axis.value, x_axis.min, x_axis.max);
        let y = plane.y + plane.h * normalized(y_axis.value, y_axis.min, y_axis.max);
        self.boxed(
            item.outer,
            4.,
            rgb(palette::SURFACE).opacity(0.3),
            rgba(SOFT_BORDER),
        );
        self.rect(plane, 0., rgb(INPUT));
        self.clipped(plane, |canvas| {
            canvas.rect(Rect { x, w: 1., ..plane }, 0., rgba(FAINT_BORDER));
            canvas.rect(Rect { y, h: 1., ..plane }, 0., rgba(FAINT_BORDER));
            canvas.circle(x, y, 4., rgb(palette::PRIMARY));
        });
        if let Some(row) = item.value {
            self.rect(Rect { h: 1., ..row }, 0., rgba(FAINT_BORDER));
            let text = format!("x: {:.2}   y: {:.2}", x_axis.value, y_axis.value);
            self.text(
                row,
                &text,
                font("Roboto"),
                12.,
                rgb(palette::MUTED),
                TextAlign::Center,
            );
        }
    }

    pub(super) fn line_object(
        &mut self,
        item: &Placed,
        width: f32,
        height: f32,
        lines: &[BsbLine],
    ) {
        self.boxed(item.outer, 4., rgb(INPUT), rgba(SOFT_BORDER));

        // The Electron SVG centers its authored viewbox in the plot's flex slot.
        let body = item.body;
        if width > 0. && height > 0. {
            let ratio = (body.w / width).min(body.h / height);
            let plot = Rect {
                x: body.x + (body.w - width * ratio) / 2. + 5. * ratio,
                y: body.y + (body.h - height * ratio) / 2. + 5. * ratio,
                w: (width - 10.) * ratio,
                h: (height - 10.) * ratio,
            };
            self.clipped(body, |canvas| {
                canvas.rect(plot, 0., rgb(PLOT));
                let edge = 0.5;
                canvas.boxed(
                    Rect {
                        x: plot.x - edge,
                        y: plot.y - edge,
                        w: plot.w + 2. * edge,
                        h: plot.h + 2. * edge,
                    },
                    0.,
                    rgba(0),
                    rgb(0xd3d3d3),
                );
                if let Some((selected, others)) = lines.split_first() {
                    for line in others {
                        canvas.plot_line(plot, line, false, ratio);
                    }
                    canvas.plot_line(plot, selected, true, ratio);
                }
            });
        }

        if let Some(row) = item.value {
            self.rect(Rect { h: 1., ..row }, 0., rgba(SOFT_BORDER));
            let first = lines.first();
            let label = first.map_or("No lines", |line| {
                if line.name.is_empty() {
                    "Line 1"
                } else {
                    &line.name
                }
            });
            let button_y = row.y + (row.h - 20.) / 2.;
            let left = Rect {
                x: row.x + 4.,
                y: button_y,
                w: 28.,
                h: 20.,
            };
            let right = Rect {
                x: row.x + row.w - 32.,
                ..left
            };
            for (button, direction) in [(left, Chevron::Left), (right, Chevron::Right)] {
                self.boxed(button, 4., rgba(0), rgba(SOFT_BORDER));
                self.chevron(
                    (button.x + button.w / 2., button.y + button.h / 2.),
                    12.,
                    direction,
                    rgb(palette::MUTED),
                );
            }
            self.text(
                inset_x(row, 36.),
                label,
                font(self.cx.theme().mono_font_family.clone()),
                12.,
                rgb(0xe5e7eb),
                TextAlign::Center,
            );
        }
    }

    fn plot_line(&mut self, plot: Rect, line: &BsbLine, selected: bool, ratio: f32) {
        let [r, g, b, _] = (line.color as u32).rotate_left(8).to_be_bytes();
        let channel = |value: u8| {
            if selected {
                u32::from(value)
            } else {
                (f32::from(value) * 0.7) as u32
            }
        };
        let color = rgb(channel(r) << 16 | channel(g) << 8 | channel(b));
        let points = || {
            line.points
                .iter()
                .map(|(x, y)| {
                    (
                        plot.x + *x as f32 * plot.w,
                        plot.y + (1. - normalized(*y, line.min, line.max)) * plot.h,
                    )
                })
                .filter(|(x, y)| x.is_finite() && y.is_finite())
        };

        if line.points.len() >= 2 {
            self.polyline(points(), if selected { 2.2 } else { 1.8 }, color);
        }
        if selected {
            for (x, y) in points() {
                self.circle(x, y, 3.5 * ratio + 0.6, color);
                self.circle(x, y, 3.5 * ratio - 0.6, rgb(PLOT));
            }
        }
    }
}
