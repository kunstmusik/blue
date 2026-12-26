use super::{
    OpcodeEvent, OpcodePanel, OpcodeSelection,
    transfer::{self, Clipboard, Transfer},
};
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, rem_value, unit};
use blue_data::project::{OpcodeDefinition, ProjectOpcodeStyle};
use gpui_kit::{
    base::Disableable,
    component::{
        Icon, IconName,
        button::{Button, ButtonVariants},
        menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
    },
    *,
};

#[derive(Clone)]
pub(in crate::workbench) enum OpcodeCommand {
    Add,
    Insert {
        after: Option<String>,
        definitions: Vec<OpcodeDefinition>,
    },
    Paste {
        after: Option<String>,
        definition: Box<OpcodeDefinition>,
    },
    Cut(String),
    Duplicate(String),
    MoveUp(String),
    MoveDown(String),
    Remove(String),
    MoveUpMany(Vec<String>),
    MoveDownMany(Vec<String>),
    RemoveMany(Vec<String>),
    Convert(String, ProjectOpcodeStyle),
}

impl OpcodeCommand {
    pub(in crate::workbench) fn moves_group(&self) -> bool {
        matches!(self, Self::MoveUpMany(_) | Self::MoveDownMany(_))
    }

    pub(in crate::workbench) fn removal_title(
        &self,
        state: &blue_data::project::ProjectOpcodeState,
    ) -> Option<String> {
        match self {
            Self::Remove(id) => {
                let row = state.opcodes.iter().find(|row| row.id == *id)?;
                Some(format!(
                    "Remove {} ({}, {} → {})?",
                    row.name, row.style, row.inputs, row.out_types
                ))
            }
            Self::RemoveMany(ids) => Some(format!("Remove {} UDOs?", ids.len())),
            _ => None,
        }
    }
}

impl OpcodePanel {
    pub(in crate::workbench) fn state(&self) -> Option<&blue_data::project::ProjectOpcodeState> {
        self.state.as_ref()
    }

    pub(in crate::workbench) fn request_command(
        &self,
        action: OpcodeCommand,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(from) = self.command_scope(window, cx) else {
            return false;
        };
        self.emit_command(action, &from, window, cx)
    }

    fn emit_command(
        &self,
        action: OpcodeCommand,
        from: &OpcodeSelection,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.accepts_command(&action, from, window, cx) {
            return false;
        }
        cx.emit(OpcodeEvent::Command {
            action,
            from: Box::new(from.clone()),
        });
        true
    }

    pub(in crate::workbench) fn accepts_command(
        &self,
        action: &OpcodeCommand,
        from: &OpcodeSelection,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.accepts_scope(from, window, cx)
            && self.project.read(cx).can_set_range(cx)
            && self.command_enabled(action)
    }

    fn command_enabled(&self, action: &OpcodeCommand) -> bool {
        let Some(state) = self.state.as_ref() else {
            return false;
        };
        let id = match action {
            OpcodeCommand::Add => return true,
            OpcodeCommand::MoveUpMany(ids)
            | OpcodeCommand::MoveDownMany(ids)
            | OpcodeCommand::RemoveMany(ids) => {
                return ids.len() > 1
                    && *ids == self.rows.ids
                    && match action {
                        OpcodeCommand::MoveUpMany(_) => state
                            .opcodes
                            .first()
                            .is_some_and(|row| !ids.contains(&row.id)),
                        OpcodeCommand::MoveDownMany(_) => state
                            .opcodes
                            .last()
                            .is_some_and(|row| !ids.contains(&row.id)),
                        _ => true,
                    };
            }
            OpcodeCommand::Insert { after, .. } | OpcodeCommand::Paste { after, .. } => {
                return after
                    .as_ref()
                    .is_none_or(|id| state.opcodes.iter().any(|row| row.id == *id));
            }
            OpcodeCommand::Cut(id)
            | OpcodeCommand::Duplicate(id)
            | OpcodeCommand::MoveUp(id)
            | OpcodeCommand::MoveDown(id)
            | OpcodeCommand::Remove(id)
            | OpcodeCommand::Convert(id, _) => id,
        };
        let Some(index) = state.opcodes.iter().position(|row| row.id == *id) else {
            return false;
        };
        match action {
            OpcodeCommand::MoveUp(_) => index > 0,
            OpcodeCommand::MoveDown(_) => index + 1 < state.opcodes.len(),
            OpcodeCommand::Convert(_, style) => {
                self.selected_key() == Some(id.as_str())
                    && state.opcodes[index].style != style_name(*style)
            }
            _ => true,
        }
    }

    pub(super) fn toolbar(&self, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .h(unit(41.))
            .flex_none()
            .px(unit(12.))
            .bg(rgb(palette::SIDEBAR))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .child(
                Button::new("opcode-add")
                    .debug_selector(|| "opcode-add".into())
                    .ghost()
                    .h(unit(26.))
                    .px(unit(8.))
                    .py_0()
                    .gap(unit(4.))
                    .font_weight(FontWeight::NORMAL)
                    .blue_text(TextRole::Body)
                    .text_color(rgb(palette::BRIGHT))
                    .accessibility_label("Add UDO")
                    .disabled(
                        self.state.is_none()
                            || !self.accepts_editor_commands(cx)
                            || self.composing(cx)
                            || !self.project.read(cx).can_set_range(cx),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(unit(4.))
                            .child(Icon::new(IconName::Plus).size(unit(14.)))
                            .child("Add"),
                    )
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.request_command(OpcodeCommand::Add, window, cx);
                    })),
            )
            .child(self.import_button(cx))
    }

    pub(super) fn style_control(
        &self,
        current: &'static str,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        let label = if current == "MODERN" {
            "Modern"
        } else {
            "Classic"
        };
        Button::new("opcode-style")
            .debug_selector(|| "opcode-style".into())
            .ghost()
            .w_full()
            .h(unit(26.))
            .px(unit(8.))
            .py_0()
            .bg(rgb(super::view::INPUT_FILL))
            .border_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .text_color(rgb(palette::BRIGHT))
            .blue_text(TextRole::Body)
            .font_weight(FontWeight::NORMAL)
            .accessibility_label(format!("Style, {label}"))
            .disabled(
                !self.accepts_editor_commands(cx)
                    || self.composing(cx)
                    || !self.project.read(cx).can_set_range(cx),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(unit(4.))
                    .child(div().truncate().child(label))
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(unit(14.))
                            .text_color(rgb(palette::MUTED)),
                    ),
            )
            .dropdown_menu(move |menu, window, cx| {
                let Some(entity) = view.upgrade() else {
                    return menu;
                };
                let panel = entity.read(cx);
                let Some(from) = panel.command_scope(window, cx) else {
                    return menu;
                };
                let Some(selected) = panel
                    .selected()
                    .filter(|selected| selected.style == current)
                else {
                    return menu;
                };
                [
                    (
                        "opcode-style-classic",
                        "Classic",
                        ProjectOpcodeStyle::Classic,
                    ),
                    ("opcode-style-modern", "Modern", ProjectOpcodeStyle::Modern),
                ]
                .into_iter()
                .fold(
                    menu.min_w(window.rem_size() * rem_value(128.)),
                    |menu, (selector, label, style)| {
                        let action = OpcodeCommand::Convert(selected.id.clone(), style);
                        let view = view.clone();
                        let from = from.clone();
                        menu.item(
                            PopupMenuItem::element(move |_, _| {
                                div().debug_selector(move || selector.into()).child(label)
                            })
                            .accessibility_label(label)
                            .checked(selected.style == style_name(style))
                            .on_click(move |_, window, cx| {
                                let _ = view.update(cx, |panel, cx| {
                                    panel.emit_command(action.clone(), &from, window, cx);
                                });
                            }),
                        )
                    },
                )
            })
    }

    pub(super) fn row_menu(
        &self,
        row: Stateful<Div>,
        target: String,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        row.context_menu(move |menu, window, cx| {
            let Some(entity) = view.upgrade() else {
                return menu;
            };
            let panel = entity.read(cx);
            let Some(from) = panel.command_scope(window, cx) else {
                return menu;
            };
            let item = |selector: &'static str, label: &'static str, action: OpcodeCommand| {
                let enabled = panel.accepts_command(&action, &from, window, cx);
                let view = view.clone();
                let from = from.clone();
                PopupMenuItem::element(move |_, _| {
                    div().debug_selector(move || selector.into()).child(label)
                })
                .accessibility_label(label)
                .disabled(!enabled)
                .on_click(move |_, window, cx| {
                    let _ = view.update(cx, |panel, cx| {
                        panel.emit_command(action.clone(), &from, window, cx);
                    });
                })
            };
            let group = panel.rows.ids.len() > 1 && panel.rows.contains(&target);
            let enabled = panel.accepts_transfer(&from, window, cx);
            let command = |action, label, available| {
                transfer::item(
                    &view,
                    &from,
                    Some(&target),
                    action,
                    label,
                    enabled && available,
                )
            };
            let remove = item(
                "opcode-remove",
                "Remove",
                if group {
                    OpcodeCommand::RemoveMany(panel.rows.ids.clone())
                } else {
                    OpcodeCommand::Remove(target.clone())
                },
            );
            let export = (view.clone(), from.clone(), target.clone());
            let available = Clipboard::read(cx).is_some();
            let menu = menu
                .min_w(window.rem_size() * rem_value(176.))
                .item(item(
                    "opcode-move-up",
                    "Push Up",
                    if group {
                        OpcodeCommand::MoveUpMany(panel.rows.ids.clone())
                    } else {
                        OpcodeCommand::MoveUp(target.clone())
                    },
                ))
                .item(item(
                    "opcode-move-down",
                    "Push Down",
                    if group {
                        OpcodeCommand::MoveDownMany(panel.rows.ids.clone())
                    } else {
                        OpcodeCommand::MoveDown(target.clone())
                    },
                ))
                .separator()
                .item(command(Transfer::Copy, "Copy", !group))
                .item(command(Transfer::Cut, "Cut", !group))
                .item(command(Transfer::Paste, "Paste", available));
            let menu = if group {
                menu
            } else {
                menu.item(item(
                    "opcode-duplicate",
                    "Duplicate",
                    OpcodeCommand::Duplicate(target.clone()),
                ))
                .separator()
                .submenu("Export", window, cx, move |menu, _, _| {
                    let option = |csound, label| {
                        transfer::item(
                            &export.0,
                            &export.1,
                            Some(&export.2),
                            Transfer::Export(csound),
                            label,
                            enabled,
                        )
                    };
                    menu.item(option(false, "Blue UDO (.blueUDO)"))
                        .item(option(true, "Csound UDO (.udo)"))
                })
            };
            menu.separator().item(remove)
        })
    }
}

fn style_name(style: ProjectOpcodeStyle) -> &'static str {
    match style {
        ProjectOpcodeStyle::Classic => "CLASSIC",
        ProjectOpcodeStyle::Modern => "MODERN",
    }
}
