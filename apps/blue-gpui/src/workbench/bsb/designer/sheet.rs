//! Properties and Grid render from detached BSB projections and issue typed edits.
//! BsbSurface owns draft and command settlement.
mod collections;
mod edit;
mod entries;

pub(super) use collections::LineColor;

pub(in crate::workbench::bsb) use edit::SheetEntry;

use super::super::BsbSurface;
use crate::style::{palette, unit};
use blue_data::project::{BsbEdit, BsbGrid, BsbWidget};
use gpui_kit::{
    component::{
        Icon, IconName, Side, Sizable, Size,
        button::{Button, ButtonRounded, ButtonVariants},
        checkbox::Checkbox,
        input::Textarea,
        menu::{DropdownMenu, PopupMenuItem},
    },
    prelude::FluentBuilder,
    *,
};

// These backgrounds are the Electron BSB panel, surface-raised and input tokens.
const PANEL: u32 = 0x0d1524;
const RAISED: u32 = 0x111a2d;
const INPUT: u32 = 0x0a0f1a;

struct Row {
    id: String,
    label: &'static str,
    control: Control,
}

impl Row {
    fn new(id: impl Into<String>, label: &'static str, control: Control) -> Self {
        Self {
            id: id.into(),
            label,
            control,
        }
    }
}

enum Control {
    Text(SheetEntry),
    ReadOnly(String),
    Font(String),
    Check(bool, BsbEdit),
    Choice(Vec<Choice>),
}

#[derive(Clone)]
struct Choice {
    id: String,
    label: &'static str,
    selected: bool,
    edit: BsbEdit,
}

pub(super) fn render(
    view: &BsbSurface,
    selected: Option<&BsbWidget>,
    count: usize,
    grid: BsbGrid,
    cx: &mut Context<BsbSurface>,
) -> AnyElement {
    let grid_tab = view.designer.grid_tab;
    let content = div().flex().flex_col().gap(unit(8.)).p(unit(12.));
    let content = if grid_tab {
        content.child(heading("Grid Settings")).children(
            entries::grid_rows(grid)
                .into_iter()
                .map(|field| render_row(field, view, true, cx)),
        )
    } else if let Some(widget) = selected.filter(|_| count == 1) {
        let (title, class, rows) = entries::widget_rows(widget);
        content
            .child(heading(title))
            .children(
                rows.into_iter()
                    .map(|field| render_row(field, view, false, cx)),
            )
            .children(collections::render(view, widget, cx))
            .child(
                div()
                    .border_t_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .pt(unit(8.))
                    .text_size(unit(12.))
                    .line_height(unit(15.))
                    .text_color(rgb(palette::MUTED))
                    .child(format!("Type: {class}")),
            )
    } else {
        let message = if count > 1 {
            format!("{count} widgets selected.")
        } else {
            "Select a widget to edit its properties.".into()
        };
        content.text_color(rgb(palette::MUTED)).child(message)
    };

    div()
        .id("bsb-property-sheet")
        .debug_selector(|| "bsb-property-sheet".into())
        .size_full()
        .min_h_0()
        .min_w_0()
        .flex()
        .flex_col()
        .bg(rgb(PANEL))
        .text_size(unit(13.))
        .line_height(unit(16.))
        .text_color(rgb(palette::FOREGROUND))
        .child(
            div()
                .flex()
                .flex_none()
                .h(unit(31.))
                .border_b_1()
                .border_color(rgb(palette::SURFACE_EDGE))
                .child(tab(cx, false, !grid_tab))
                .child(tab(cx, true, grid_tab)),
        )
        .child(
            div()
                .id(if grid_tab {
                    "bsb-grid-scroll"
                } else {
                    "bsb-properties-scroll"
                })
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(content),
        )
        .into_any_element()
}

fn tab(cx: &mut Context<BsbSurface>, grid: bool, selected: bool) -> impl IntoElement + use<> {
    let (id, title) = if grid {
        ("bsb-grid-tab", "GRID")
    } else {
        ("bsb-properties-tab", "PROPERTIES")
    };
    Button::new(id)
        .ghost()
        .debug_selector(move || id.into())
        .accessibility_label(if grid { "Grid" } else { "Properties" })
        .h_full()
        .flex_1()
        .px(unit(8.))
        .py_0()
        .rounded(ButtonRounded::None)
        .border_b(px(2.))
        .border_color(if selected {
            rgb(palette::PRIMARY).into()
        } else {
            transparent_black()
        })
        .text_size(unit(13.))
        .text_color(rgb(if selected {
            palette::EMPHASIS
        } else {
            palette::MUTED
        }))
        .child(title)
        .on_click(cx.listener(move |s, _, window, cx| s.show_grid(grid, window, cx)))
}

fn heading(text: &str) -> Div {
    heading_text(text)
        .flex()
        .items_center()
        .h(unit(21.))
        .pb(unit(4.))
        .border_b_1()
        .border_color(rgb(palette::SURFACE_EDGE))
}

fn heading_text(text: &str) -> Div {
    div()
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(palette::MUTED))
        .child(text.to_uppercase())
}

fn render_row(row: Row, view: &BsbSurface, grid: bool, cx: &mut Context<BsbSurface>) -> Div {
    let fill = if grid { INPUT } else { RAISED };
    let control = match row.control {
        Control::Text(entry) => text_field(view, entry, row.label, Look::row(fill), cx),
        Control::Font(value) => div()
            .flex()
            .items_center()
            .gap(unit(4.))
            .child(
                field_shell(fill, false, false)
                    .flex_1()
                    .min_w_0()
                    .px(unit(6.))
                    .text_color(rgb(palette::BRIGHT))
                    .child(div().truncate().child(value)),
            )
            .child(super::fonts::button(view, cx))
            .into_any_element(),
        Control::ReadOnly(value) => field_shell(fill, false, false)
            .debug_selector(move || row.id.clone())
            .px(unit(8.))
            .text_color(rgb(palette::BRIGHT))
            .child(div().min_w_0().truncate().child(value))
            .into_any_element(),
        Control::Check(checked, edit) => {
            let binding = view.binding.clone();
            let surface = cx.weak_entity();
            div()
                .h(unit(16.))
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Checkbox::new(SharedString::from(row.id.clone()))
                        .debug_selector(move || row.id.clone())
                        .accessibility_label(row.label)
                        .checked(checked)
                        .with_size(Size::XSmall)
                        .on_click(move |_, window, cx| {
                            if let Some(binding) = &binding {
                                let _ = surface.update(cx, |view, cx| {
                                    view.design_edit(binding, edit.clone(), window, cx);
                                });
                            }
                        }),
                )
                .into_any_element()
        }
        Control::Choice(choices) => dropdown(row.id, row.label, fill, choices, view, cx),
    };
    div()
        .flex()
        .items_center()
        .gap(unit(8.))
        .child(
            div()
                .w(unit(80.))
                .flex_none()
                .truncate()
                .when(grid, |label| label.text_color(rgb(palette::MUTED)))
                .child(row.label),
        )
        .child(div().flex_1().min_w_0().child(control))
}

/// Geometry of one staged text field.
#[derive(Clone, Copy)]
struct Look {
    fill: u32,
    height: f32,
    padding: f32,
    border: bool,
    right: bool,
    placeholder: &'static str,
}

impl Look {
    fn row(fill: u32) -> Self {
        Self {
            fill,
            height: 26.,
            padding: 8.,
            border: true,
            right: false,
            placeholder: "",
        }
    }
}

fn text_field(
    view: &BsbSurface,
    entry: SheetEntry,
    label: &'static str,
    look: Look,
    cx: &mut Context<BsbSurface>,
) -> AnyElement {
    let id = entry.id.clone();
    let foreground = if look.fill == INPUT {
        palette::FOREGROUND
    } else {
        palette::BRIGHT
    };
    if let Some(input) = view.property_input(&entry.id) {
        return field_shell(look.fill, true, view.property_invalid(&entry.id))
            .h(unit(look.height))
            .debug_selector(move || id.clone())
            .child(
                Textarea::new(&input)
                    .with_size(Size::XSmall)
                    .aria_label(label)
                    .w_full()
                    .h(unit(16.))
                    .px(unit(look.padding))
                    .py_0()
                    .text_size(unit(13.))
                    .line_height(unit(16.))
                    .text_color(rgb(foreground))
                    .appearance(false),
            )
            .into_any_element();
    }
    let empty = entry.value.is_empty();
    Button::new(SharedString::from(entry.id.clone()))
        .ghost()
        .debug_selector(move || id.clone())
        .accessibility_label(label)
        .w_full()
        .h(unit(look.height))
        .justify_start()
        .px(unit(look.padding))
        .py_0()
        .rounded(ButtonRounded::Small)
        .when(look.border, |field| {
            field.border_1().border_color(rgb(palette::SURFACE_EDGE))
        })
        .bg(rgb(look.fill))
        .text_color(rgb(if empty { palette::MUTED } else { foreground }))
        .text_size(unit(13.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .when(look.right, |text| text.text_right())
                .child(if empty {
                    look.placeholder.to_owned()
                } else {
                    entry.value.clone()
                }),
        )
        .on_click(cx.listener(move |s, _, window, cx| s.start_property(entry.clone(), window, cx)))
        .into_any_element()
}

fn field_shell(fill: u32, active: bool, invalid: bool) -> Div {
    let edge = if invalid {
        palette::WARNING
    } else if active {
        palette::PRIMARY
    } else {
        palette::SURFACE_EDGE
    };
    div()
        .w_full()
        .h(unit(26.))
        .flex()
        .items_center()
        .rounded(unit(4.))
        .border_1()
        .border_color(rgb(edge))
        .bg(rgb(fill))
        .overflow_hidden()
}

fn dropdown(
    id: String,
    label: &'static str,
    fill: u32,
    choices: Vec<Choice>,
    view: &BsbSurface,
    cx: &Context<BsbSurface>,
) -> AnyElement {
    let binding = view.binding.clone();
    let surface = cx.weak_entity();
    let value = choices
        .iter()
        .find(|choice| choice.selected)
        .map_or("", |choice| choice.label);
    Button::new(SharedString::from(id.clone()))
        .ghost()
        .debug_selector(move || id.clone())
        .accessibility_label(label)
        .w_full()
        .h(unit(26.))
        .justify_between()
        .px(unit(8.))
        .py_0()
        .rounded(ButtonRounded::Small)
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .bg(rgb(fill))
        .text_color(rgb(palette::FOREGROUND))
        .text_size(unit(13.))
        .child(div().flex_1().min_w_0().truncate().child(value))
        .child(
            Icon::new(IconName::ChevronDown)
                .size(unit(12.))
                .text_color(rgb(palette::MUTED)),
        )
        .dropdown_menu_with_anchor(Anchor::TopLeft, move |mut menu, window, cx| {
            let Some(binding) = binding.as_ref() else {
                return menu;
            };
            let host = window.window_handle();
            let root = crate::window_content_id(window, cx);
            menu = menu
                .min_w(window.rem_size() * (132. / 16.))
                .check_side(Side::Right);
            for choice in &choices {
                let (id, label) = (choice.id.clone(), choice.label);
                let binding = binding.clone();
                let edit = choice.edit.clone();
                let surface = surface.clone();
                menu = menu.item(
                    PopupMenuItem::element(move |_, _| {
                        let id = id.clone();
                        div().debug_selector(move || id.clone()).child(label)
                    })
                    .accessibility_label(label)
                    .checked(choice.selected)
                    .on_click(move |_, window, cx| {
                        if window.window_handle() == host
                            && root.is_some()
                            && crate::window_content_id(window, cx) == root
                        {
                            let _ = surface.update(cx, |view, cx| {
                                view.design_edit(&binding, edit.clone(), window, cx);
                            });
                        }
                    }),
                );
            }
            menu
        })
        .into_any_element()
}

fn grid_edit(grid: BsbGrid) -> BsbEdit {
    let BsbGrid {
        style,
        width,
        height,
        snap,
    } = grid;
    BsbEdit::SetGrid {
        style,
        width,
        height,
        snap,
    }
}
