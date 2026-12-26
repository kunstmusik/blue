//! The Electron DX7 routing diagrams, drawn with native paths and controls.
use super::{View, action, heading};
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, scale, unit};
use gpui_kit::{
    component::{WindowExt, button::Button, scroll::ScrollableElement},
    prelude::FluentBuilder,
    *,
};

#[path = "algorithm_data.rs"]
mod data;

const BOX: f32 = 11.;
const BUS: f32 = 139.;

pub(super) fn diagram(number: i64, height: f32, view: Option<&View<'_, '_>>) -> Div {
    let spec = &data::ALGORITHMS[(number.clamp(1, 32) - 1) as usize];
    let ops = spec
        .ops
        .map(|(col, row, _)| point(16. + col * 32., 16. + row * 34.));
    let (src, dst) = spec.feedback;
    let src = ops[src - 1];
    let dst = ops[dst - 1];
    let left = ops.iter().map(|p| p.x).fold(f32::INFINITY, f32::min) - BOX - 4.;
    let right = ops
        .iter()
        .map(|p| p.x + BOX)
        .fold(src.x + BOX + 7., f32::max)
        + 4.;
    let top = ops
        .iter()
        .map(|p| p.y - BOX)
        .fold(dst.y - BOX - 6., f32::min)
        - 4.;
    let fit = (height / (BUS + 4. - top)).min(106. / (right - left));
    let fit_point = move |p: Point<f32>| point((p.x - left) * fit, (p.y - top) * fit);
    let carriers: Vec<_> = ops
        .iter()
        .zip(spec.ops)
        .filter_map(|(p, (_, _, c))| c.then_some(*p))
        .collect();
    let bus_left = carriers.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
    let bus_right = carriers
        .iter()
        .map(|p| p.x)
        .fold(f32::NEG_INFINITY, f32::max);
    let lines = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let factor = scale(window.rem_size());
            let to_px = |point: Point<f32>| {
                let point = fit_point(point);
                bounds.origin + point.map(|v| px(v * factor))
            };
            let mut path = PathBuilder::stroke(px(1.8 * fit * factor));
            for &(a, b) in spec.links {
                let a = ops[a - 1];
                let b = ops[b - 1];
                path.move_to(to_px(point(a.x, a.y + BOX)));
                path.line_to(to_px(point(b.x, b.y - BOX)));
            }
            let loop_right = src.x + BOX + 7.;
            let loop_top = dst.y - BOX - 6.;
            path.move_to(to_px(point(src.x + BOX, src.y)));
            path.line_to(to_px(point(loop_right, src.y)));
            path.line_to(to_px(point(loop_right, loop_top)));
            path.line_to(to_px(point(dst.x, loop_top)));
            path.line_to(to_px(point(dst.x, dst.y - BOX)));
            for op in &carriers {
                path.move_to(to_px(point(op.x, op.y + BOX)));
                path.line_to(to_px(point(op.x, BUS)));
            }
            path.move_to(to_px(point(bus_left, BUS)));
            path.line_to(to_px(point(bus_right, BUS)));
            if let Ok(path) = path.build() {
                window.paint_path(path, rgb(crate::style::palette::X7_WIRE));
            }
        },
    )
    .absolute()
    .size_full();
    div()
        .relative()
        .flex_none()
        .w(unit((right - left) * fit))
        .h(unit((BUS + 4. - top) * fit))
        .child(lines)
        .children(ops.into_iter().enumerate().map(|(i, p)| {
            let id = format!("operator.{}.enabled", i + 1);
            let carrier = spec.ops[i].2;
            let control = view.map(|view| view.control(&id).1);
            let on = view
                .zip(control)
                .is_none_or(|(view, control)| view.shown(control) != 0);
            let xy = fit_point(point(p.x - BOX, p.y - BOX));
            let box_style = div()
                .absolute()
                .left(unit(xy.x))
                .top(unit(xy.y))
                .size(unit(BOX * 2. * fit))
                .flex()
                .items_center()
                .justify_center()
                .rounded(unit(3. * fit))
                .border_1()
                .bg(rgb(if !on {
                    crate::style::palette::X7_DISABLED
                } else if carrier {
                    crate::style::palette::X7_CARRIER
                } else {
                    crate::style::palette::X7_MODULATOR
                }))
                .border_color(rgb(if !on {
                    crate::style::palette::X7_DISABLED_EDGE
                } else if carrier {
                    crate::style::palette::X7_CARRIER_EDGE
                } else {
                    crate::style::palette::X7_MODULATOR_EDGE
                }))
                .text_color(rgb(if on {
                    crate::style::palette::X7_TEXT
                } else {
                    crate::style::palette::X7_DISABLED_TEXT
                }))
                .font_weight(FontWeight::BOLD)
                .blue_text(TextRole::Subheadline)
                // A miniature retains its algorithm caption. Do not draw numbers
                // over the operator borders when a full line cannot fit.
                .children(
                    (view.is_some() || BOX * 2. * fit >= TextRole::Subheadline.line_height() + 2.)
                        .then(|| (i + 1).to_string()),
                );
            match (view, control) {
                (Some(view), Some(control)) if !control.automated => {
                    let target = view.target.clone();
                    box_style
                        .id(i)
                        .role(Role::Button)
                        .aria_label(format!(
                            "Operator {}: {}",
                            i + 1,
                            if on { "Enabled" } else { "Muted" }
                        ))
                        .tab_index(0)
                        .cursor_pointer()
                        .hover(|el| el.border_color(rgb(palette::FOCUS)))
                        .focus_visible(|el| el.border_color(rgb(palette::FOCUS)))
                        .on_click(view.cx.listener(move |this, _, window, cx| {
                            if target.current(this, window, cx) {
                                target.set(&id, i64::from(!on), cx);
                            }
                        }))
                        .into_any_element()
                }
                _ => box_style.into_any_element(),
            }
        }))
}

impl View<'_, '_> {
    pub(super) fn diagram_button(
        &self,
        id: &'static str,
        text: &'static str,
        current: i64,
    ) -> Button {
        let target = self.target.clone();
        let disabled = self.control("common.algorithm").1.automated;
        action(id, text, false).on_click(self.cx.listener(move |this, _, window, cx| {
            if !target.current(this, window, cx) {
                return;
            }
            let target = target.clone();
            let view = cx.weak_entity();
            window.open_dialog(cx, move |dialog, window, _| {
                let columns = if window.viewport_size().width / scale(window.rem_size()) >= px(720.)
                {
                    8
                } else {
                    4
                };
                let rows = (0..32 / columns).map(|row| {
                    div()
                        .flex()
                        .gap(unit(12.))
                        .children((0..columns).map(|column| {
                            let number = (row * columns + column + 1) as i64;
                            let target = target.clone();
                            let view = view.clone();
                            div()
                                .id(("dx7-algorithm", number as usize))
                                .debug_selector(move || format!("blue-x7-algorithm-{number}"))
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(unit(4.))
                                .p(unit(6.))
                                .rounded(unit(4.))
                                .border_1()
                                .border_color(rgb(palette::SURFACE_EDGE))
                                .bg(rgb(palette::SURFACE).opacity(0.4))
                                .role(Role::Button)
                                .aria_label(format!("Select Algorithm {number}"))
                                .when(number == current, |el| {
                                    el.border_color(rgb(palette::PRIMARY))
                                        .bg(rgba(palette::SELECTION))
                                })
                                .child(
                                    div()
                                        .min_h(unit(55.))
                                        .flex()
                                        .items_center()
                                        .child(diagram(number, 55., None)),
                                )
                                .child(
                                    div()
                                        .blue_text(TextRole::Callout)
                                        .child(format!("Alg {number}")),
                                )
                                .when(!disabled, |el| {
                                    el.tab_index(0)
                                        .cursor_pointer()
                                        .hover(|el| el.border_color(rgb(palette::PRIMARY)))
                                        .focus_visible(|el| el.border_color(rgb(palette::FOCUS)))
                                        .on_click(move |_, window, cx| {
                                            let applied = view
                                                .update(cx, |this, cx| {
                                                    if !target.current(this, window, cx) {
                                                        return false;
                                                    }
                                                    target.set("common.algorithm", number, cx);
                                                    true
                                                })
                                                .unwrap_or(false);
                                            if applied {
                                                window.close_dialog(cx);
                                            }
                                        })
                                })
                        }))
                });
                crate::style::dialog(dialog)
                    .centered()
                    .w((window.rem_size() * 56.).min(window.viewport_size().width * 0.93))
                    .h(crate::window_frame::dialog_height(
                        (window.rem_size() * 32.).min(window.viewport_size().height * 0.9),
                        px(0.),
                        window,
                    ))
                    .min_h_0()
                    .p(unit(12.))
                    .bg(rgb(palette::BACKGROUND))
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .close_button(false)
                    .on_ok(|_, _, _| false)
                    .child(heading("Select Algorithm (1–32)").blue_text(TextRole::Title2))
                    .child(
                        div()
                            .id("dx7-algorithm-grid")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .gap(unit(12.))
                            .overflow_y_scroll()
                            .children(rows)
                            .overflow_scrollbar(),
                    )
                    .child(div().flex().justify_end().child(
                        action("blue-x7-close-algorithms", "Close", false).on_click(
                            |_, window, cx| {
                                window.close_dialog(cx);
                            },
                        ),
                    ))
            });
        }))
    }
}
