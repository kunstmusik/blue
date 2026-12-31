//! Electron's Dropdown Items and Lines editors. Each control submits one typed edit
//! built from the projection that rendered it, so a stale row is refused.
use super::{Look, SheetEntry, edit::WidgetField, heading_text, text_field};
use crate::color_picker::{ColorChosen, ColorPicker, parse_hex};
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use crate::workbench::bsb::{Binding, BsbSurface};
use blue_data::project::{
    BsbDropdownItem, BsbDropdownItemEdit, BsbEdit, BsbKind, BsbLine, BsbLineEdit, BsbWidget,
};
use gpui_kit::{
    component::{
        Disableable, Icon, IconName, Sizable, Size,
        button::{Button, ButtonCustomVariant, ButtonRounded, ButtonVariants},
        checkbox::Checkbox,
        input::{InputEvent, InputState},
        popover::Popover,
    },
    prelude::FluentBuilder,
    *,
};

/// Widths of the line table's fixed columns. The name takes what remains.
const COLOR: f32 = 36.;
const BOUND: f32 = 64.;
const LINK: f32 = 88.;
const ACTIONS: f32 = 42.;

/// The one open line color picker and the line it was opened for.
pub(in crate::workbench::bsb) struct LineColor {
    widget: String,
    index: usize,
    picker: Entity<ColorPicker>,
    _subscriptions: [Subscription; 2],
}

pub(super) fn render(
    view: &BsbSurface,
    widget: &BsbWidget,
    cx: &mut Context<BsbSurface>,
) -> Option<AnyElement> {
    match &widget.kind {
        BsbKind::Dropdown { items, .. } => Some(dropdown_items(view, &widget.id, items, cx)),
        BsbKind::LineObject { lines, .. } => Some(line_table(view, &widget.id, lines, cx)),
        _ => None,
    }
}

fn section(title: &str, add: impl IntoElement, body: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(unit(4.))
        .border_t_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .pt(unit(8.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(heading_text(title))
                .child(add),
        )
        .child(body)
        .into_any_element()
}

fn add_button(id: &'static str, cx: &mut Context<BsbSurface>) -> Button {
    Button::new(id)
        .custom(
            ButtonCustomVariant::new(cx)
                .foreground(rgb(palette::ON_PRIMARY).into())
                .hover(rgb(palette::PRIMARY_HOVER).into())
                .active(rgb(palette::PRIMARY_HOVER).into()),
        )
        // The custom variant paints its own color at 20%.
        .bg(rgb(palette::PRIMARY))
        .debug_selector(move || id.into())
        .h(unit(19.))
        .px(unit(8.))
        .py_0()
        .rounded(ButtonRounded::Small)
        .child(crate::style::action_icon(gpui_kit::assets::IconName::Plus))
        .accessibility_label("Add")
        .child(div().blue_text(TextRole::Callout).child("Add"))
}

fn submit(
    view: &BsbSurface,
    edit: BsbEdit,
    cx: &mut Context<BsbSurface>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let binding = view.binding.clone();
    let listener = cx.listener(move |view, _: &ClickEvent, window, cx| {
        if let Some(binding) = &binding {
            view.design_edit(binding, edit.clone(), window, cx);
        }
    });
    move |event, window, cx| listener(event, window, cx)
}

/// Move up, move down and remove. `None` disables a move past either end.
fn actions(
    view: &BsbSurface,
    prefix: &str,
    [up, down]: [Option<BsbEdit>; 2],
    remove: BsbEdit,
    cx: &mut Context<BsbSurface>,
) -> Div {
    let mut button = |suffix: &str, label, icon, color, edit: Option<BsbEdit>| {
        let id = format!("{prefix}-{suffix}");
        let selector = id.clone();
        Button::new(SharedString::from(id))
            .ghost()
            .debug_selector(move || selector.clone())
            .accessibility_label(label)
            .w(unit(14.))
            .h(unit(16.))
            .px_0()
            .py_0()
            .child(Icon::new(icon).size(unit(12.)).text_color(rgb(color)))
            .when(edit.is_none(), |button| button.disabled(true).opacity(0.4))
            .when_some(edit, |button, edit| button.on_click(submit(view, edit, cx)))
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .child(button(
            "up",
            "Move up",
            IconName::ChevronUp,
            palette::MUTED,
            up,
        ))
        .child(button(
            "down",
            "Move down",
            IconName::ChevronDown,
            palette::MUTED,
            down,
        ))
        .child(button(
            "remove",
            "Remove",
            IconName::Close,
            palette::DANGER,
            Some(remove),
        ))
}

fn dropdown_items(
    view: &BsbSurface,
    widget: &str,
    items: &[BsbDropdownItem],
    cx: &mut Context<BsbSurface>,
) -> AnyElement {
    let edit = |edit| BsbEdit::DropdownItem {
        widget: widget.into(),
        edit,
    };
    let binding = view.binding.clone();
    let target = widget.to_owned();
    let add = add_button("bsb-item-add", cx).on_click(cx.listener(move |view, _, window, cx| {
        if let Some(binding) = &binding {
            let item = view.next_design_id();
            view.design_edit(
                binding,
                BsbEdit::DropdownItem {
                    widget: target.clone(),
                    edit: BsbDropdownItemEdit::Add { item },
                },
                window,
                cx,
            );
        }
    }));
    let look = |placeholder| Look {
        height: 22.,
        padding: 4.,
        placeholder,
        ..Look::row(super::RAISED)
    };
    let rows: Vec<_> = items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let mut field = |key: &str, label, value: &str, field, placeholder| {
                let entry =
                    SheetEntry::widget(format!("bsb-item-{index}-{key}"), value, widget, field);
                div().flex_1().min_w_0().child(text_field(
                    view,
                    entry,
                    label,
                    look(placeholder),
                    cx,
                ))
            };
            let name = field(
                "name",
                "Item name",
                &item.name,
                WidgetField::ItemName(item.id.clone()),
                "Name",
            );
            let value = field(
                "value",
                "Item value",
                &item.value,
                WidgetField::ItemValue(item.id.clone()),
                "Value",
            );
            let to = |to| {
                edit(BsbDropdownItemEdit::Move {
                    item: item.id.clone(),
                    to,
                })
            };
            let moves = [
                index.checked_sub(1).map(to),
                (index + 1 < items.len()).then(|| to(index + 1)),
            ];
            let remove = edit(BsbDropdownItemEdit::Remove {
                item: item.id.clone(),
            });
            div()
                .flex()
                .items_center()
                .gap(unit(4.))
                .child(name)
                .child(value)
                .child(actions(
                    view,
                    &format!("bsb-item-{index}"),
                    moves,
                    remove,
                    cx,
                ))
        })
        .collect();
    section(
        "Dropdown Items",
        add,
        div().flex().flex_col().gap(unit(4.)).children(rows),
    )
}

fn column(width: f32) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h_full()
        .w(unit(width))
}

fn name_column() -> Div {
    div()
        .flex()
        .flex_1()
        .items_center()
        .h_full()
        .min_w(unit(82.))
}

fn divided(cell: Div) -> Div {
    cell.border_r_1().border_color(rgba(palette::FAINT_DIVIDER))
}

fn line_table(
    view: &BsbSurface,
    widget: &str,
    lines: &[BsbLine],
    cx: &mut Context<BsbSurface>,
) -> AnyElement {
    let add = add_button("bsb-line-add", cx).on_click(submit(
        view,
        BsbEdit::LineDefinition {
            widget: widget.into(),
            edit: BsbLineEdit::Add {},
        },
        cx,
    ));
    let header = div()
        .flex()
        .items_center()
        .h(unit(40.))
        .bg(rgb(palette::POPOVER))
        .border_b_1()
        .border_color(rgba(palette::DIVIDER))
        .font_weight(FontWeight::BOLD)
        .child(column(COLOR).child("[x]"))
        .child(name_column().px(unit(4.)).child("Line Name"))
        .child(column(BOUND).justify_start().px(unit(4.)).child("Min"))
        .child(column(BOUND).justify_start().px(unit(4.)).child("Max"))
        .child(column(LINK).text_center().child("Link First/Last"))
        .child(column(ACTIONS));
    let rows: Vec<_> = lines
        .iter()
        .enumerate()
        .map(|(index, line)| line_row(view, widget, index, lines.len(), line, cx))
        .collect();
    section(
        "Lines",
        add,
        div()
            .rounded(unit(4.))
            .border_1()
            .border_color(rgba(palette::DIVIDER))
            .bg(rgb(palette::BACKGROUND))
            .overflow_hidden()
            .child(
                div()
                    .id("bsb-lines-scroll")
                    .debug_selector(|| "bsb-lines-scroll".into())
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .child(
                        div()
                            .min_w(unit(376.))
                            .flex()
                            .flex_col()
                            .child(header)
                            .children(rows),
                    ),
            ),
    )
}

fn line_row(
    view: &BsbSurface,
    widget: &str,
    index: usize,
    count: usize,
    line: &BsbLine,
    cx: &mut Context<BsbSurface>,
) -> Div {
    let edit = |edit| BsbEdit::LineDefinition {
        widget: widget.into(),
        edit,
    };
    let expected = || line.name.clone();
    let mut field = |key: &str, label, value: String, field, right| {
        let entry = SheetEntry::widget(format!("bsb-line-{index}-{key}"), value, widget, field);
        let look = Look {
            height: 31.,
            padding: 4.,
            border: false,
            right,
            ..Look::row(palette::BACKGROUND)
        };
        div()
            .w_full()
            .child(text_field(view, entry, label, look, cx))
    };
    let name = field(
        "name",
        "Line name",
        line.name.clone(),
        WidgetField::LineName {
            index,
            expected: expected(),
        },
        false,
    );
    let minimum = field(
        "min",
        "Line minimum",
        line.min.to_string(),
        WidgetField::LineMin {
            index,
            expected: expected(),
            maximum: line.max,
        },
        true,
    );
    let maximum = field(
        "max",
        "Line maximum",
        line.max.to_string(),
        WidgetField::LineMax {
            index,
            expected: expected(),
            minimum: line.min,
        },
        true,
    );
    let linked_id = format!("bsb-line-{index}-linked");
    let linked = Checkbox::new(SharedString::from(linked_id.clone()))
        .debug_selector(move || linked_id.clone())
        .accessibility_label("Link first and last end points")
        .checked(line.end_points_linked)
        .with_size(Size::XSmall)
        .on_click({
            let click = submit(
                view,
                edit(BsbLineEdit::SetLinked {
                    index,
                    expected: expected(),
                    linked: !line.end_points_linked,
                }),
                cx,
            );
            move |_, window, cx| click(&ClickEvent::default(), window, cx)
        });
    let to = |to| {
        edit(BsbLineEdit::Move {
            index,
            expected: expected(),
            to,
        })
    };
    let moves = [
        index.checked_sub(1).map(to),
        (index + 1 < count).then(|| to(index + 1)),
    ];
    let remove = edit(BsbLineEdit::Remove {
        index,
        expected: expected(),
    });
    let buttons = actions(view, &format!("bsb-line-{index}"), moves, remove, cx);
    div()
        .flex()
        .items_center()
        .h(unit(32.))
        .border_b_1()
        .border_color(rgba(palette::FAINT_DIVIDER))
        .child(divided(column(COLOR)).child(swatch(view, widget, index, line, cx)))
        .child(divided(name_column()).child(name))
        .child(divided(column(BOUND)).child(minimum))
        .child(divided(column(BOUND)).child(maximum))
        .child(divided(column(LINK)).child(linked))
        .child(column(ACTIONS).child(buttons))
}

fn swatch(
    view: &BsbSurface,
    widget: &str,
    index: usize,
    line: &BsbLine,
    cx: &mut Context<BsbSurface>,
) -> impl IntoElement + use<> {
    let color = line.color as u32 & 0x00ff_ffff;
    let picker = view
        .designer
        .line_color
        .as_ref()
        .filter(|open| open.widget == widget && open.index == index)
        .map(|open| open.picker.clone());
    let id = format!("bsb-line-{index}-color");
    let selector = id.clone();
    let trigger = Button::new(SharedString::from(id))
        .custom(
            ButtonCustomVariant::new(cx)
                .hover(rgb(color).into())
                .active(rgb(color).into()),
        )
        .bg(rgb(color))
        .debug_selector(move || selector.clone())
        .accessibility_label("Line color")
        .w(unit(28.))
        .h(unit(24.))
        .px_0()
        .py_0()
        .rounded(ButtonRounded::None);
    let surface = cx.weak_entity();
    let binding = view.binding.clone();
    let widget = widget.to_owned();
    let expected = line.name.clone();
    Popover::new(SharedString::from(format!("bsb-line-{index}-picker")))
        .open(picker.is_some())
        .p_0()
        .anchor(Anchor::TopLeft)
        .on_open_change(move |open, window, cx| {
            let Some(binding) = &binding else { return };
            let _ = surface.update(cx, |view, cx| {
                if *open {
                    let line = (widget.clone(), index, expected.clone());
                    view.open_line_color(binding.clone(), line, color, window, cx);
                } else if view.designer.line_color.take().is_some() {
                    cx.notify();
                }
            });
        })
        .trigger(trigger)
        .content(move |_, _, _| div().children(picker.clone()))
}

impl BsbSurface {
    fn open_line_color(
        &mut self,
        binding: Binding,
        (widget, index, expected): (String, usize, String),
        color: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current(&binding, window, cx) || self.settle_field_press(window, cx) {
            // The popover already took focus for a picker that will not open.
            // Left there, shortcuts such as Undo would reach nothing.
            self.reclaim_focus(window, cx);
            return;
        }
        self.cancel(cx);
        let input = cx.new(|cx| InputState::new(window, cx).default_value(format!("#{color:06x}")));
        let picker = cx.new(|cx| ColorPicker::new(input.clone(), window, cx));
        let choose = {
            let widget = widget.clone();
            move |view: &mut Self, color: u32, window: &mut Window, cx: &mut Context<Self>| {
                // A replaced or dismissed picker publishes nothing.
                if view.designer.line_color.take().is_none() {
                    return;
                }
                view.design_edit(
                    &binding,
                    BsbEdit::LineDefinition {
                        widget: widget.clone(),
                        edit: BsbLineEdit::SetColor {
                            index,
                            expected: expected.clone(),
                            color: (0xff00_0000 | color) as i32,
                        },
                    },
                    window,
                    cx,
                );
                cx.notify();
            }
        };
        let hex = {
            let choose = choose.clone();
            crate::workbench::listeners::listen(
                cx,
                &input,
                window,
                move |view, input, event, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. })
                        && !input.read(cx).is_composing()
                        && let Some(color) = parse_hex(input.read(cx).value().as_ref())
                    {
                        choose(view, color, window, cx);
                    }
                },
            )
        };
        let chosen = crate::workbench::listeners::listen(
            cx,
            &picker,
            window,
            move |view, _, color: &ColorChosen, window, cx| choose(view, color.0, window, cx),
        );
        self.designer.line_color = Some(LineColor {
            widget,
            index,
            picker,
            _subscriptions: [hex, chosen],
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
