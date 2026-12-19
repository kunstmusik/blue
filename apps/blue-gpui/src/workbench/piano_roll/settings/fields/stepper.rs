//! Numeric field arrows share the Properties draft and history path.
use super::*;
use gpui_kit::{
    component::{
        Icon, IconName,
        button::{Button, ButtonVariants},
        input::{MoveDown, MoveUp},
    },
    prelude::FluentBuilder,
};

impl PianoFieldRequest {
    pub(crate) fn steps_field(&self) -> bool {
        matches!(self.action, FieldAction::Step { .. })
    }
}

impl PianoRollEditor {
    pub(super) fn with_field_stepper(
        &self,
        wrapper: Div,
        index: usize,
        column: FieldColumn,
        id: &str,
        focused: bool,
        cx: &Context<Self>,
    ) -> Div {
        let group: SharedString = id.to_owned().into();
        let generation = (self.field_generation, self.property_generation);
        let stepper = div()
            .absolute()
            .top(unit(2.))
            .right(unit(4.))
            .w(unit(15.))
            .h(unit(16.))
            .flex()
            .flex_col()
            .rounded(unit(2.))
            .border_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::SIDEBAR))
            .overflow_hidden()
            .when(!focused, |el| {
                el.invisible()
                    .group_hover(group.clone(), |style| style.visible())
            })
            .children(
                [
                    (1., "increment", "Increase", IconName::ChevronUp),
                    (-1., "decrement", "Decrease", IconName::ChevronDown),
                ]
                .into_iter()
                .map(|(delta, suffix, label, icon)| {
                    let selector = format!("{id}-{suffix}");
                    let button_id =
                        SharedString::from(format!("{selector}-{}-{}", generation.0, generation.1));
                    div()
                        .debug_selector(move || selector.clone())
                        .flex_1()
                        .min_h_0()
                        .child(
                            Button::new(button_id)
                                .ghost()
                                .compact()
                                .rounded_none()
                                .size_full()
                                .min_w_0()
                                .p_0()
                                .tab_stop(false)
                                .accessibility_label(format!(
                                    "{label} {} for field {}",
                                    match column {
                                        FieldColumn::Min => "minimum",
                                        FieldColumn::Max => "maximum",
                                        FieldColumn::Default => "default",
                                        FieldColumn::Name => unreachable!(),
                                    },
                                    index + 1
                                ))
                                .child(
                                    Icon::new(icon)
                                        .size(unit(8.))
                                        .text_color(rgb(palette::MUTED)),
                                )
                                .on_click(cx.listener(move |editor, _, window, cx| {
                                    editor.step_field(index, column, delta, generation, window, cx);
                                })),
                        )
                }),
            );
        wrapper
            .relative()
            .group(group)
            .capture_action(cx.listener(move |editor, _: &MoveUp, window, cx| {
                if editor.step_field(index, column, 1., generation, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(move |editor, _: &MoveDown, window, cx| {
                if editor.step_field(index, column, -1., generation, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(stepper)
    }

    fn step_field(
        &mut self,
        index: usize,
        column: FieldColumn,
        delta: f64,
        generation: (u64, u64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if generation != (self.field_generation, self.property_generation)
            || !window.is_window_active()
            || self.field_binding(cx).is_none()
        {
            return false;
        }
        let Some(draft) = &self.properties else {
            return false;
        };
        let Some(input) = draft.fields.input(index, column) else {
            return false;
        };
        if input.is_composing(cx) {
            return false;
        }
        let other_pending = draft.core_edit_pending(cx)
            || draft.fields.rows.iter().enumerate().any(|(row, fields)| {
                COLUMNS
                    .into_iter()
                    .any(|col| (row != index || col != column) && fields.pending(col, cx))
            });
        if other_pending {
            self.emit_field_request(
                FieldAction::Step {
                    index,
                    column,
                    delta,
                },
                generation,
                window,
                cx,
            );
        } else {
            self.replace_stepped_field(index, column, delta, window, cx);
        }
        true
    }

    pub(crate) fn step_field_after_settlement(
        &self,
        request: &PianoFieldRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let FieldAction::Step {
            index,
            column,
            delta,
        } = request.action
        else {
            return;
        };
        if window.is_window_active() && self.field_binding_after_settlement(request, cx).is_some() {
            self.replace_stepped_field(index, column, delta, window, cx);
        }
    }

    fn replace_stepped_field(
        &self,
        index: usize,
        column: FieldColumn,
        delta: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(draft) = &self.properties else {
            return;
        };
        let Some(DraftInput {
            state: DraftState::Number(input),
            ..
        }) = draft.fields.input(index, column)
        else {
            return;
        };
        let Some(current) = input
            .read(cx)
            .text()
            .to_string()
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
        else {
            self.request_properties(false, None, cx);
            return;
        };
        // A unit step must retain the displayed decimal precision. In binary
        // 1.2 - 1.0 falls below a valid lower bound of 0.2.
        let digits = current
            .to_string()
            .split_once('.')
            .map_or(0, |(_, f)| f.len());
        let next = current + delta;
        let next = format!("{next:.digits$}").parse::<f64>().unwrap_or(next);
        if !next.is_finite() || next == current {
            return;
        }
        input.update(cx, |input, cx| {
            input.replace_all(next.to_string(), window, cx)
        });
        self.request_properties(false, None, cx);
    }
}
