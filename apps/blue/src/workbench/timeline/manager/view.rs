use super::*;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use gpui_kit::assets::IconName as ActionIcon;
use gpui_kit::{
    component::{
        Disableable, Icon, IconName,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        input::Input,
        menu::{DropdownMenu, PopupMenuItem},
    },
    prelude::FluentBuilder,
};

pub(in crate::workbench::timeline) const GROUP_TYPES: [(ScoreGroupType, &str, &str); 3] = [
    (
        ScoreGroupType::PolyObject,
        "Add SoundObject Layer Group",
        "sound-object",
    ),
    (ScoreGroupType::Track, "Add Track Layer Group", "track"),
    (
        ScoreGroupType::Patterns,
        "Add Patterns Layer Group",
        "patterns",
    ),
];

impl Render for Manager {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let group = self.group_index();
        let selected = group.map(|i| &self.groups[i]);
        let layer = selected.and_then(|g| self.layer_index(g));
        div()
            .id("score-manager")
            .debug_selector(|| "score-manager".into())
            .aria_label("Score Manager")
            .track_focus(&self.focus)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .rounded(unit(8.))
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::FOREGROUND))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_none()
                    .h(unit(48.))
                    .px(unit(16.))
                    .border_b_1()
                    .border_color(rgba(palette::DIVIDER))
                    .child(crate::style::dialog_heading("Score Manager"))
                    .child(
                        Button::new("score-manager-close")
                            .debug_selector(|| "score-manager-close".into())
                            .ghost()
                            .compact()
                            .size(unit(24.))
                            .p_0()
                            .accessibility_label("Close Score Manager")
                            .disabled(self.confirmation.is_some())
                            .child(Icon::new(IconName::Close).size(unit(16.)))
                            .on_click(cx.listener(|s, _, w, cx| {
                                if s.commit_name(w, cx) {
                                    s.close(w, cx);
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_none()
                            .w(unit(200.))
                            .max_w(relative(0.44))
                            .border_r_1()
                            .border_color(rgba(palette::DIVIDER))
                            .child(self.group_buttons(group, cx))
                            .child(
                                div()
                                    .id("score-manager-groups")
                                    .debug_selector(|| "score-manager-groups".into())
                                    .aria_label("Layer groups")
                                    .flex_1()
                                    .min_h_0()
                                    .bg(rgb(palette::LIST_BACKGROUND))
                                    .overflow_y_scroll()
                                    .track_scroll(&self.group_scroll)
                                    .children(self.groups.iter().enumerate().map(|(i, g)| {
                                        self.row(
                                            Row::Group(g.key.clone()),
                                            &g.name,
                                            i,
                                            group == Some(i),
                                            cx,
                                        )
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(self.layer_buttons(selected, layer, cx))
                            .child(
                                self.numbered_row("#", "Name")
                                    .text_color(rgb(palette::MUTED))
                                    .flex_none(),
                            )
                            .child(
                                div()
                                    .id("score-manager-layers")
                                    .aria_label("Layers")
                                    .flex_1()
                                    .min_h_0()
                                    .bg(rgb(palette::LIST_BACKGROUND))
                                    .overflow_y_scroll()
                                    .track_scroll(&self.layer_scroll)
                                    .children(
                                        selected
                                            .into_iter()
                                            .flat_map(|g| g.layers.iter())
                                            .enumerate()
                                            .map(|(i, (key, name))| {
                                                self.row(
                                                    Row::Layer(key.clone()),
                                                    name,
                                                    i,
                                                    layer == Some(i),
                                                    cx,
                                                )
                                            }),
                                    ),
                            ),
                    ),
            )
            .when_some(self.status.clone(), |el, message| {
                el.child(
                    div()
                        .px(unit(12.))
                        .py(unit(6.))
                        .text_color(rgb(palette::WARNING))
                        .child(message),
                )
            })
            .when_some(self.confirmation.as_ref(), |el, confirm| {
                el.child(self.removal(confirm, cx))
            })
    }
}

impl Manager {
    fn group_buttons(&self, index: Option<usize>, cx: &Context<Self>) -> Div {
        let selected = index.map(|i| &self.groups[i]);
        let group = selected.map(|g| g.key.to_opaque_id());
        let up = index
            .filter(|&i| i > 0)
            .zip(group.clone())
            .map(|(i, group)| {
                Action::Edit(
                    StructureEdit::MoveGroup {
                        group,
                        index: i - 1,
                    },
                    After::Keep,
                )
            });
        let down = index
            .filter(|&i| i + 1 < self.groups.len())
            .zip(group.clone())
            .map(|(i, group)| {
                Action::Edit(
                    StructureEdit::MoveGroup {
                        group,
                        index: i + 1,
                    },
                    After::Keep,
                )
            });
        let remove = index.zip(group).zip(selected).map(|((i, group), g)| {
            Action::Remove(Removal {
                edit: StructureEdit::RemoveGroup { group },
                after: After::Group(i.saturating_sub(1)),
                title: "Delete Layer Group?",
                text: if g.is_track_group {
                    format!(
                        "Delete layer group “{}” and its linked Clips cells?",
                        g.name
                    )
                } else {
                    format!("Delete layer group “{}”?", g.name)
                },
                empty: EmptyGroups::None,
            })
        });
        let scope = self.scope.clone();
        let view = cx.weak_entity();
        let insert = index.map_or(self.groups.len(), |i| i + 1);
        let add = small_button(
            "score-manager-group-add",
            "Add Layer Group",
            ActionIcon::Plus,
        )
        .disabled(self.confirmation.is_some())
        .dropdown_menu(move |menu, popup_window, _| {
            let menu = crate::menus::bounded_popup(menu, popup_window);
            GROUP_TYPES
                .into_iter()
                .fold(menu, |menu, (group_type, label, id)| {
                    let scope = scope.clone();
                    let view = view.clone();
                    menu.item(
                        PopupMenuItem::element(move |_, _| {
                            crate::style::popup::label(label)
                                .debug_selector(move || format!("score-manager-add-{id}"))
                        })
                        .accessibility_label(label)
                        .on_click(move |_, w, cx| {
                            let edit = StructureEdit::AddGroup {
                                group_type,
                                index: insert,
                            };
                            let _ = view.update(cx, |s, cx| {
                                s.act(
                                    &scope,
                                    Action::Edit(edit.clone(), After::Group(insert)),
                                    w,
                                    cx,
                                )
                            });
                        }),
                    )
                })
        });
        controls()
            .child(self.control(
                "score-manager-group-up",
                "Push Group Up",
                ActionIcon::ArrowUp,
                up,
                cx,
            ))
            .child(self.control(
                "score-manager-group-down",
                "Push Group Down",
                ActionIcon::ArrowDown,
                down,
                cx,
            ))
            .child(
                div()
                    .debug_selector(|| "score-manager-group-add".into())
                    .child(add),
            )
            .child(self.control(
                "score-manager-group-remove",
                "Remove Layer Group",
                ActionIcon::Minus,
                remove,
                cx,
            ))
    }

    fn layer_buttons(
        &self,
        selected: Option<&Group>,
        index: Option<usize>,
        cx: &Context<Self>,
    ) -> Div {
        let layer = selected
            .zip(index)
            .map(|(group, i)| group.layers[i].0.to_opaque_id());
        let up = index
            .filter(|&i| i > 0)
            .zip(layer.clone())
            .map(|(i, layer)| {
                Action::Edit(
                    StructureEdit::MoveLayer {
                        layer,
                        index: i - 1,
                    },
                    After::Keep,
                )
            });
        let down = selected
            .zip(index)
            .filter(|(g, i)| i + 1 < g.layers.len())
            .zip(layer.clone())
            .map(|((_, i), layer)| {
                Action::Edit(
                    StructureEdit::MoveLayer {
                        layer,
                        index: i + 1,
                    },
                    After::Keep,
                )
            });
        let add = selected.map(|g| {
            let index = index.map_or(g.layers.len(), |i| i + 1);
            Action::Edit(
                StructureEdit::AddLayer {
                    group: g.key.to_opaque_id(),
                    index,
                },
                After::Layer(index),
            )
        });
        let remove = selected.zip(layer).map(|(group, layer)| {
            Action::Remove(Removal {
                edit: StructureEdit::RemoveLayer { layer },
                after: After::ClearLayer,
                title: "Remove Layers",
                text: if group.is_track_group {
                    "Delete the Track and its linked Clips cells?".into()
                } else {
                    "Delete 1 layer?".into()
                },
                empty: if group.layers.len() == 1 {
                    EmptyGroups::Single(group.key.clone(), self.group_index().unwrap_or(0))
                } else {
                    EmptyGroups::None
                },
            })
        });
        controls()
            .child(self.control(
                "score-manager-layer-up",
                "Push Layer Up",
                ActionIcon::ArrowUp,
                up,
                cx,
            ))
            .child(self.control(
                "score-manager-layer-down",
                "Push Layer Down",
                ActionIcon::ArrowDown,
                down,
                cx,
            ))
            .child(self.control(
                "score-manager-layer-add",
                "Add Layer",
                ActionIcon::Plus,
                add,
                cx,
            ))
            .child(self.control(
                "score-manager-layer-remove",
                "Remove Layer",
                ActionIcon::Minus,
                remove,
                cx,
            ))
    }

    fn control(
        &self,
        id: &'static str,
        label: &'static str,
        icon: ActionIcon,
        action: Option<Action>,
        cx: &Context<Self>,
    ) -> Div {
        let scope = self.scope.clone();
        let disabled = action.is_none() || self.confirmation.is_some();
        div()
            .debug_selector(move || id.into())
            .when(disabled, |el| el.opacity(0.4))
            .child(
                small_button(id, label, icon)
                    .disabled(disabled)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if let Some(action) = action.clone() {
                            s.act(&scope, action, w, cx);
                        }
                    })),
            )
    }

    fn row(
        &self,
        row: Row,
        name: &str,
        index: usize,
        selected: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let id = format!(
            "score-manager-{}-{index}",
            match row {
                Row::Group(_) => "group",
                Row::Layer(_) => "layer",
            }
        );
        let number = matches!(row, Row::Layer(_)).then(|| (index + 1).to_string());
        let stripe = number.is_some() && index.is_multiple_of(2);
        let editing = self.rename.as_ref().filter(|rename| rename.row == row);
        let name = editing.map_or_else(
            || div().truncate().child(name.to_owned()),
            |r| {
                div().debug_selector(|| "score-manager-name".into()).child(
                    Styled::h(Input::new(&r.input), unit(23.))
                        .px(unit(6.))
                        .py(unit(1.))
                        .aria_label("Name")
                        .blue_text(TextRole::Body),
                )
            },
        );
        let scope = self.scope.clone();
        let target = row.clone();
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id.clone())
            .flex()
            .items_center()
            .h(unit(25.))
            .border_b_1()
            .border_color(rgba(palette::FAINT_DIVIDER))
            .text_color(rgb(if selected {
                palette::FOREGROUND
            } else {
                palette::MUTED
            }))
            .when(stripe && !selected, |el| {
                el.bg(rgb(palette::BACKGROUND).opacity(0.5))
            })
            .when(selected, |el| el.bg(rgba(palette::SELECTION)))
            .when(editing.is_none(), |el| {
                el.cursor_pointer()
                    .hover(|style| style.bg(rgba(palette::DIVIDER)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                            s.pick(&scope, target.clone(), e.click_count == 2, w, cx);
                        }),
                    )
            })
            .children(number.map(number_cell))
            .child(div().flex_1().min_w_0().px(unit(8.)).child(name))
    }

    fn numbered_row(&self, number: &'static str, name: &'static str) -> Div {
        div()
            .flex()
            .items_center()
            .h(unit(25.))
            .border_b_1()
            .border_color(rgba(palette::FAINT_DIVIDER))
            .bg(rgb(palette::LIST_BACKGROUND))
            .child(number_cell(number))
            .child(div().px(unit(8.)).child(name))
    }

    fn removal(&self, confirmation: &Confirmation, cx: &Context<Self>) -> Div {
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .debug_selector(|| "score-manager-removal".into())
            .bg(rgb(palette::DIALOG_SCRIM).opacity(0.5))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("score-removal-confirmation")
                    .role(accesskit::Role::AlertDialog)
                    .aria_label(confirmation.removal.title)
                    .aria_description(confirmation.removal.text.clone())
                    .flex()
                    .flex_col()
                    .gap(unit(12.))
                    .w(unit(416.))
                    .max_h(relative(0.95))
                    .max_w(relative(0.92))
                    .p(unit(16.))
                    .rounded(unit(8.))
                    .border_1()
                    .border_color(rgba(palette::MENU_BORDER))
                    .bg(rgb(palette::BACKGROUND))
                    .shadow_lg()
                    .child(crate::style::dialog_heading(confirmation.removal.title))
                    .child(
                        div()
                            .id("removal-summary")
                            .min_h_0()
                            .overflow_y_scroll()
                            .text_color(rgb(palette::MUTED))
                            .child(confirmation.removal.text.clone()),
                    )
                    .when(
                        !matches!(confirmation.removal.empty, EmptyGroups::None),
                        |el| {
                            el.child(
                                div()
                                    .debug_selector(|| "score-manager-delete-empty".into())
                                    .child(
                                        Checkbox::new("score-manager-delete-empty")
                                            .blue_label("Delete empty Layer Groups")
                                            .checked(confirmation.delete_empty)
                                            .on_click(cx.listener(|s, checked, _, cx| {
                                                if let Some(c) = &mut s.confirmation {
                                                    c.delete_empty = *checked;
                                                    cx.notify();
                                                }
                                            })),
                                    ),
                            )
                        },
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(unit(8.))
                            .child(
                                div()
                                    .debug_selector(|| "score-manager-removal-cancel".into())
                                    .child(
                                        Button::new("score-manager-cancel")
                                            .outline()
                                            .compact()
                                            .blue_label("Cancel")
                                            .track_focus(&self.cancel)
                                            .on_click(cx.listener(|s, _, w, cx| {
                                                s.cancel_removal(w, cx);
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .debug_selector(|| "score-manager-removal-confirm".into())
                                    .child(
                                        Button::new("score-manager-delete")
                                            .outline()
                                            .compact()
                                            .blue_label(
                                                if matches!(
                                                    confirmation.removal.edit,
                                                    StructureEdit::RemoveGroup { .. }
                                                ) {
                                                    "Delete Group"
                                                } else {
                                                    "Remove"
                                                },
                                            )
                                            .text_color(rgb(palette::DANGER))
                                            .track_focus(&self.confirm)
                                            .on_click(
                                                cx.listener(|s, _, w, cx| s.confirm_removal(w, cx)),
                                            ),
                                    ),
                            ),
                    ),
            )
    }
}

fn number_cell(text: impl Into<SharedString>) -> Div {
    div()
        .w(unit(50.))
        .flex_none()
        .px(unit(8.))
        .child(text.into())
}

fn controls() -> Div {
    div()
        .flex()
        .items_center()
        .flex_none()
        .gap(unit(4.))
        .h(unit(32.))
        .px(unit(8.))
        .border_b_1()
        .border_color(rgba(palette::FAINT_DIVIDER))
}

fn small_button(id: &'static str, label: &'static str, icon: ActionIcon) -> Button {
    Button::new(id)
        .outline()
        .compact()
        .w(unit(28.))
        .min_w_0()
        .h(unit(23.))
        .p_0()
        .bg(rgb(palette::SURFACE))
        .border_color(rgba(palette::MENU_BORDER))
        .text_color(rgb(palette::FOREGROUND))
        .accessibility_label(label)
        .tooltip(label)
        .child(crate::style::action_icon(icon))
}
