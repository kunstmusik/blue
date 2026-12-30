use super::*;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use fields::Field;
use gpui_kit::assets::IconName as ActionIcon;
use gpui_kit::{
    base::A11yDisabledExt as _,
    component::{
        Disableable, Sizable, Size as ControlSize, button::Button, checkbox::Checkbox, input::Input,
    },
    prelude::FluentBuilder,
};

impl SoundObjectEditor {
    pub(in crate::workbench::sound_object_editor) fn render_lines(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let state = self.lines.as_ref().expect("curve editor");
        let scope = self.rendered_scope(&state.binding, self.presentation, window, cx);
        let editable = scope
            .as_ref()
            .is_some_and(|scope| self.current(scope, window, cx));
        let dirty = self.line_fields_changed(cx);
        let zak = matches!(
            state.binding.content,
            SoundObjectContent::ZakLineObject { .. }
        );
        let active = line(&state.binding.content, state.active);
        // Check focus in the actual host, which can change after detaching.
        // Reveal only on a focus transition so wheel scrolling remains possible.
        let focused = state
            .row_focus
            .iter()
            .position(|handle| handle.is_focused(window))
            .or_else(|| {
                [Field::Name, Field::Min, Field::Max]
                    .iter()
                    .any(|kind| {
                        state
                            .field(*kind)
                            .is_some_and(|field| field.input.focus_handle(cx).is_focused(window))
                    })
                    .then_some(state.active)
            });
        if state.revealed.replace(focused) != focused
            && let Some(index) = focused
        {
            state.table_scroll.scroll_to_item(index + 1); // Account for the header.
        }
        let add_scope = scope.clone();
        let remove_scope = scope.clone();
        let sidebar = div()
            .flex()
            .flex_col()
            .min_h_0()
            .border_r_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .child(
                toolbar()
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(if zak { "ZAK LINES" } else { "LINES" }),
                    )
                    .child(
                        compact_button("score-line-add", ActionIcon::Plus, "Add Line")
                            .disabled(!editable || dirty)
                            .on_click(cx.listener(move |editor, _, window, cx| {
                                if let Some(scope) = &add_scope {
                                    editor
                                        .change_lines(scope, window, cx, |content, _| add(content));
                                }
                            })),
                    )
                    .child(
                        compact_button("score-line-remove", ActionIcon::Minus, "Remove Line")
                            .disabled(!editable || dirty || active.is_none())
                            .on_click(cx.listener(move |editor, _, window, cx| {
                                if let Some(scope) = &remove_scope {
                                    editor.change_lines(scope, window, cx, remove);
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .id("score-line-table")
                    .debug_selector(|| "score-line-table".into())
                    .track_scroll(&state.table_scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_scroll()
                    .child(
                        definition_row()
                            .min_w(unit(220.))
                            .bg(rgb(palette::PANEL_HEADER))
                            .text_color(rgb(palette::MUTED))
                            .child(swatch_cell().child("[x]"))
                            .child(name_cell().child("Line Name"))
                            .child(number_cell().child("Min"))
                            .child(number_cell().child("Max")),
                    )
                    .children((0..length(&state.binding.content)).filter_map(|index| {
                        let (curve, label) = line(&state.binding.content, index)?;
                        let selected = index == state.active;
                        let scope = scope.clone();
                        let row = definition_row()
                            .min_w(unit(220.))
                            .id(("score-line-row", index))
                            .debug_selector(move || format!("score-line-row-{index}"));
                        // Preserve the active row's editable children in the accessibility tree.
                        let row = if selected {
                            row.bg(rgb(palette::SELECTED_TAB))
                                .role(Role::Group)
                                .aria_label(format!("Selected line {} {label}", index + 1))
                        } else {
                            row.role(Role::Button)
                                .aria_label(format!("Select line {} {label}", index + 1))
                                .when(editable && !dirty, |row| {
                                    row.track_focus(&state.row_focus[index])
                                        .cursor_pointer()
                                        .focus_visible(|s| {
                                            s.border(unit(2.)).border_color(rgb(palette::FOCUS))
                                        })
                                        .on_click(cx.listener(move |editor, _, window, cx| {
                                            if let Some(scope) = &scope {
                                                editor.select_line(scope, index, window, cx);
                                            }
                                        }))
                                })
                        };
                        Some(
                            row.child(swatch_cell().child(swatch(curve.color)))
                                .child(name_cell().child(if selected && !zak {
                                    field(state, Field::Name, editable)
                                } else {
                                    div().truncate().child(label)
                                }))
                                .child(number_cell().child(if selected {
                                    field(state, Field::Min, editable)
                                } else {
                                    div().child(curve.min.to_string())
                                }))
                                .child(number_cell().child(if selected {
                                    field(state, Field::Max, editable)
                                } else {
                                    div().child(curve.max.to_string())
                                }))
                                .a11y_disabled(!selected && (!editable || dirty)),
                        )
                    })),
            )
            .when(zak, |pane| {
                pane.child(
                    div()
                        .id("score-line-zak-fields")
                        .flex_none()
                        .max_h(relative(0.55))
                        .overflow_y_scroll()
                        .px(unit(8.))
                        .py(unit(4.))
                        .border_t_1()
                        .border_color(rgb(palette::SURFACE_EDGE))
                        .children(
                            active
                                .is_some()
                                .then(|| labeled_field(state, Field::Channel, editable)),
                        )
                        .child(labeled_field(state, Field::Space, editable)),
                )
            });

        let mut graph = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden();
        if let Some((curve, label)) = active {
            let details =
                if let SoundObjectContent::ZakLineObject { lines, .. } = &state.binding.content {
                    format!(
                        "channel {}   {}",
                        lines[state.active].channel,
                        crate::style::count(curve.points.len(), "point")
                    )
                } else {
                    crate::style::count(curve.points.len(), "point")
                };
            let link = scope.clone();
            let right = scope.clone();
            graph = graph
                .child(
                    toolbar()
                        .child(swatch(curve.color))
                        .child(div().truncate().child(label))
                        .child(
                            div()
                                .truncate()
                                .text_color(rgb(palette::MUTED))
                                .child(details),
                        )
                        .child(
                            div()
                                .ml_auto()
                                .truncate()
                                .text_color(rgb(palette::MUTED))
                                .child("Alt-click adds on the line, right-click removes a point"),
                        ),
                )
                .child(
                    div()
                        .id("score-line-options")
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(unit(8.))
                        .overflow_x_scroll()
                        .px(unit(8.))
                        .border_b_1()
                        .border_color(rgb(palette::SURFACE_EDGE))
                        .child(
                            Checkbox::new("score-line-linked")
                                .checked(curve.end_points_linked)
                                .blue_label("Link Endpoints")
                                .disabled(!editable || dirty)
                                .on_click(cx.listener(move |editor, checked, window, cx| {
                                    if let Some(scope) = &link {
                                        editor.change_lines(scope, window, cx, |content, index| {
                                            let curve = curve_mut(content, index)
                                                .ok_or("The line changed.")?;
                                            curve.end_points_linked = *checked;
                                            if *checked && curve.points.len() > 1 {
                                                let value = curve.points[0].y;
                                                curve
                                                    .points
                                                    .last_mut()
                                                    .expect("at least two endpoints")
                                                    .y = value;
                                            }
                                            Ok(index)
                                        });
                                    }
                                })),
                        )
                        .child(
                            Checkbox::new("score-line-right-bound")
                                .checked(curve.right_bound)
                                .blue_label("Right Bound")
                                .disabled(!editable || dirty)
                                .on_click(cx.listener(move |editor, checked, window, cx| {
                                    if let Some(scope) = &right {
                                        editor.change_lines(scope, window, cx, |content, index| {
                                            let curve = curve_mut(content, index)
                                                .ok_or("The line changed.")?;
                                            curve.right_bound = *checked;
                                            if *checked
                                                && let Some(last) = curve.points.last().copied()
                                            {
                                                let value = last.y;
                                                if curve.points.len() == 1 {
                                                    curve
                                                        .points
                                                        .push(ScoreLinePoint { x: 1., y: value });
                                                } else {
                                                    let last = curve
                                                        .points
                                                        .last_mut()
                                                        .expect("at least two endpoints");
                                                    last.x = 1.;
                                                }
                                            }
                                            Ok(index)
                                        });
                                    }
                                })),
                        )
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(unit(4.))
                                .child("Resolution")
                                .child(div().w(unit(62.)).child(field(
                                    state,
                                    Field::Resolution,
                                    editable,
                                ))),
                        )
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(unit(4.))
                                .child("Color")
                                .child(div().w(unit(80.)).child(field(
                                    state,
                                    Field::Color,
                                    editable,
                                ))),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(self.line_graph(scope.clone(), cx)),
                );
        } else {
            graph = graph.items_center().justify_center().child(
                div()
                    .text_color(rgb(palette::MUTED))
                    .child("Add a line to edit its points."),
            );
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .blue_text(TextRole::Callout)
            .text_color(rgb(palette::FOREGROUND))
            .when_some(self.notice.as_ref(), |panel, text| {
                panel.child(
                    toolbar()
                        .text_color(rgb(palette::WARNING))
                        .child(text.clone()),
                )
            })
            .child(self.line_splits.container(zak, sidebar, graph, window, cx))
    }
}

fn remove(content: &mut SoundObjectContent, active: usize) -> Result<usize, &'static str> {
    if active >= length(content) {
        return Err("The active line changed.");
    }
    match content {
        SoundObjectContent::LineObject { lines } => {
            lines.remove(active);
        }
        SoundObjectContent::ZakLineObject { lines, .. } => {
            lines.remove(active);
        }
        _ => return Err("No curve editor is available."),
    }
    Ok(active.min(length(content).saturating_sub(1)))
}

fn toolbar() -> Div {
    div()
        .flex()
        .flex_none()
        .min_h(unit(26.))
        .min_w_0()
        .items_center()
        .gap(unit(6.))
        .px(unit(8.))
        .bg(rgb(palette::PANEL_HEADER))
        .border_b_1()
        .border_color(rgb(palette::SURFACE_EDGE))
}

fn compact_button(id: &'static str, icon: ActionIcon, label: &'static str) -> Button {
    Button::new(id)
        .debug_selector(move || id.into())
        .with_size(ControlSize::Small)
        .outline()
        .child(crate::style::action_icon(icon))
        .accessibility_label(label)
}

fn definition_row() -> Div {
    div()
        .h(unit(27.))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(rgb(palette::SURFACE_EDGE))
}

fn swatch(color: i32) -> Div {
    div()
        .flex_none()
        .size(unit(11.))
        .rounded(unit(2.))
        .bg(rgb(color as u32 & 0xffffff))
}

fn swatch_cell() -> Div {
    div().flex_none().w(unit(32.)).flex().justify_center()
}

fn name_cell() -> Div {
    div().flex_1().min_w(unit(75.)).px(unit(4.))
}

fn number_cell() -> Div {
    div().flex_none().w(unit(56.)).px(unit(2.)).text_right()
}

fn field(state: &LineState, kind: Field, editable: bool) -> Div {
    div()
        .debug_selector(move || kind.selector().into())
        .min_w_0()
        .children(state.field(kind).map(|field| {
            Input::new(&field.input)
                .aria_label(kind.label())
                .with_size(ControlSize::Small)
                .disabled(!editable)
                .blue_text(TextRole::Body)
        }))
}

fn labeled_field(state: &LineState, kind: Field, editable: bool) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(unit(2.))
        .child(div().text_color(rgb(palette::MUTED)).child(kind.label()))
        .child(field(state, kind, editable))
}
