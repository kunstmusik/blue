use super::{Field, Host, Intent, MarkersPanel, ObjectTimeBase, Row, Target};
use crate::style::BlueButton;
use crate::style::popup;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use gpui_kit::{
    base::Disableable,
    component::{
        Icon, IconName,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        input::Textarea,
        menu::DropdownMenu as _,
    },
    prelude::FluentBuilder,
    *,
};

const TIME_BASES: [(ObjectTimeBase, &str); 8] = [
    (ObjectTimeBase::Beats, "BEATS"),
    (ObjectTimeBase::Bbt, "BBT"),
    (ObjectTimeBase::Bbst, "BBST"),
    (ObjectTimeBase::Bbf, "BBF"),
    (ObjectTimeBase::Time, "TIME"),
    (ObjectTimeBase::Seconds, "SECONDS"),
    (ObjectTimeBase::Smpte, "SMPTE"),
    (ObjectTimeBase::Frame, "FRAME"),
];

impl Render for MarkersPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = div()
            .id("markers-panel")
            .debug_selector(|| "markers-panel".into())
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_scroll()
            .bg(rgb(palette::LIST_BACKGROUND))
            .text_color(rgb(palette::FOREGROUND))
            .blue_text(TextRole::Body);

        let Some(stamp) = &self.stamp else {
            return panel.child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(unit(16.))
                    .text_color(rgb(palette::MUTED))
                    .child("No project loaded"),
            );
        };
        if self.rows.is_empty() {
            return panel.child(
                div()
                    .debug_selector(|| "markers-empty".into())
                    .p(unit(16.))
                    .text_center()
                    .text_color(rgb(palette::MUTED))
                    .child(crate::style::measured("No markers defined."))
                    .child(div().child(
                        "Shift+click the marker row or use Project > Add Marker to create one.",
                    )),
            );
        }

        let host = Host::new(window, cx);
        let editable =
            stamp.matches(self.project.read(cx)) && self.project.read(cx).can_set_range(cx);
        panel.child(
            div()
                .min_w(unit(400.))
                .child(
                    div()
                        .flex()
                        .border_b_1()
                        .border_color(rgb(palette::SURFACE_EDGE).opacity(0.2))
                        .bg(rgb(palette::SURFACE).opacity(0.5))
                        .text_color(rgb(palette::MUTED))
                        .font_weight(FontWeight::MEDIUM)
                        .child(header("TimeBase").w(unit(112.)))
                        .child(header("Time").w(unit(160.)))
                        .child(header("Label").flex_1())
                        .child(div().flex_none().w(unit(96.))),
                )
                .children(self.rows.iter().map(|row| {
                    let target = host.as_ref().map(|host| Target {
                        host: host.clone(),
                        stamp: stamp.clone(),
                        index: row.marker.source_index,
                    });
                    self.row(row, target, editable, cx)
                })),
        )
    }
}

impl MarkersPanel {
    fn row(&self, row: &Row, target: Option<Target>, editable: bool, cx: &Context<Self>) -> Div {
        let index = row.marker.source_index;
        let base = row.display_base;
        let current = TIME_BASES
            .iter()
            .find_map(|&(format, label)| (format == base).then_some(label))
            .unwrap_or("—");
        let menu_target = target.clone().filter(|_| editable);
        let view = cx.weak_entity();
        let focus_view = view.clone();
        let focus_target = menu_target.clone();
        let trigger = Button::new(("marker-time-base", index))
            .ghost()
            .compact()
            .w_full()
            .h(unit(26.))
            .px(unit(6.))
            .rounded_md()
            .border_1()
            .border_color(rgb(palette::SURFACE_EDGE).opacity(0.4))
            .bg(rgb(palette::SURFACE).opacity(0.8))
            .blue_text(TextRole::Body)
            .font_weight(FontWeight::NORMAL)
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(crate::style::control_text(current))
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(unit(14.))
                            .text_color(rgb(palette::MUTED)),
                    ),
            )
            .disabled(menu_target.is_none())
            .accessibility_label("Marker time base")
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, _| {
                let mut menu = crate::menus::bounded_popup(menu, window);
                if let Some(target) = &menu_target {
                    for (choice, label) in TIME_BASES {
                        let view = view.clone();
                        let target = target.clone();
                        menu = menu.item(popup::item(label).checked(choice == base).on_click(
                            move |_, _, cx| {
                                let _ = view.update(cx, |_, cx| {
                                    cx.emit(Intent::TimeBase(target.clone(), choice));
                                });
                            },
                        ));
                    }
                }
                menu
            })
            .on_open_change(move |open, window, cx| {
                let Some(target) = &focus_target else {
                    return;
                };
                let _ = focus_view.update(cx, |panel, cx| {
                    if *open && target.current(panel, window, cx) {
                        // Kit gives the popup focus, which blurs the time input.
                        // Keep its draft for one combined time-and-format edit.
                        panel.format_menu = Some(target.clone());
                    } else if panel.format_menu.as_ref() == Some(target) {
                        panel.format_menu = None;
                    }
                });
            });

        div()
            .debug_selector(move || format!("markers-row-{index}"))
            .flex()
            .items_start()
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE).opacity(0.1))
            .hover(|style| style.bg(rgb(palette::SURFACE).opacity(0.4)))
            .child(
                cell()
                    .w(unit(112.))
                    .debug_selector(move || format!("markers-base-{index}"))
                    .child(trigger),
            )
            .child(
                cell()
                    .w(unit(160.))
                    .child(self.field(row, Field::Time, target.as_ref(), editable, cx))
                    .when_some(
                        self.error.as_ref().filter(|(i, _)| *i == index),
                        |cell, (_, error)| {
                            cell.child(
                                div()
                                    .debug_selector(move || format!("markers-error-{index}"))
                                    .blue_text(TextRole::Callout)
                                    .text_color(rgb(palette::DANGER))
                                    .child(error.clone()),
                            )
                        },
                    ),
            )
            .child(cell().flex_1().min_w_0().child(self.field(
                row,
                Field::Label,
                target.as_ref(),
                editable,
                cx,
            )))
            .child(
                cell()
                    .w(unit(96.))
                    .flex()
                    .justify_end()
                    .gap(unit(4.))
                    .child(row_button(
                        "Start",
                        "Set render start to marker time",
                        target
                            .as_ref()
                            .filter(|_| editable && row.marker.beat.is_some_and(|beat| beat >= 0.)),
                        Intent::Start,
                        palette::FOREGROUND,
                        index,
                        cx,
                    ))
                    .child(row_button(
                        "Del",
                        "Remove marker",
                        target.as_ref().filter(|_| editable),
                        Intent::Delete,
                        palette::DANGER,
                        index,
                        cx,
                    )),
            )
    }

    fn field(
        &self,
        row: &Row,
        field: Field,
        target: Option<&Target>,
        editable: bool,
        cx: &Context<Self>,
    ) -> Div {
        let index = row.marker.source_index;
        let (key, label, value) = match field {
            Field::Time => ("time", "Marker time", &row.time),
            Field::Label => ("label", "Marker label", &row.marker.name),
        };
        let draft = self.draft.as_ref().filter(|draft| {
            draft.target.index == index
                && draft.field == field
                && target.is_some_and(|target| draft.target.host == target.host)
        });
        let field_box = div()
            .debug_selector(move || format!("markers-{key}-{index}"))
            .w_full()
            .min_w_0()
            .h(unit(26.))
            .overflow_hidden()
            .rounded(unit(4.))
            .border_1()
            .border_color(
                rgb(if draft.is_some() {
                    palette::PRIMARY
                } else {
                    palette::SURFACE_EDGE
                })
                .opacity(if draft.is_some() { 1. } else { 0.4 }),
            )
            .bg(rgb(palette::SURFACE).opacity(0.8));
        if let Some(draft) = draft {
            return field_box.child(
                Textarea::new(&draft.input)
                    .appearance(false)
                    .bordered(false)
                    .size_full()
                    .px(unit(8.))
                    .blue_text(TextRole::Body)
                    .aria_label(label),
            );
        }
        let on_begin = target.cloned().filter(|_| editable);
        field_box.child(
            Button::new((key, index))
                .ghost()
                .compact()
                .w_full()
                .h(unit(24.))
                .px(unit(8.))
                .blue_text(TextRole::Body)
                .font_weight(FontWeight::NORMAL)
                .disabled(on_begin.is_none())
                .accessibility_label(label)
                .child(
                    crate::style::control_text(value.clone())
                        .w_full()
                        .truncate(),
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    if let Some(target) = &on_begin {
                        cx.emit(Intent::Begin(target.clone(), field));
                    }
                })),
        )
    }
}

fn header(label: &'static str) -> Div {
    div().px(unit(8.)).py(unit(4.)).child(label)
}

fn cell() -> Div {
    div().px(unit(8.)).py(unit(6.))
}

fn row_button(
    label: &'static str,
    hint: &'static str,
    target: Option<&Target>,
    intent: fn(Target) -> Intent,
    hover_color: u32,
    index: usize,
    cx: &Context<MarkersPanel>,
) -> impl IntoElement {
    let target = target.cloned();
    div()
        .debug_selector(move || format!("markers-{label}-{index}"))
        .child(
            Button::new((label, index))
                .custom(
                    ButtonCustomVariant::new(cx)
                        .foreground(rgb(palette::MUTED).into())
                        .hover(rgb(palette::SURFACE).into())
                        .hover_foreground(rgb(hover_color).into()),
                )
                .compact()
                .h(unit(21.))
                .px(unit(6.))
                .rounded_md()
                .border_1()
                .border_color(rgb(palette::SURFACE_EDGE).opacity(0.3))
                .blue_text(TextRole::Callout)
                .font_weight(FontWeight::NORMAL)
                .disabled(target.is_none())
                .tooltip(hint)
                .blue_label_role(label, TextRole::Callout)
                .on_click(cx.listener(move |_, _, _, cx| {
                    if let Some(target) = &target {
                        cx.emit(intent(target.clone()));
                    }
                })),
        )
}
