use super::{Binding, Clipboard, Command, Manager, Prompt, TITLE, tree};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::{BsbEdit, BsbPresetEdit};
use gpui_kit::{
    component::{
        Icon, IconName,
        button::{Button, ButtonRounded, ButtonVariants},
        input::{Copy, Cut, Input, Paste},
        menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
    },
    prelude::FluentBuilder,
    *,
};

impl Render for Manager {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self
            .selected
            .as_ref()
            .and_then(|path| self.rows.iter().find(|row| &row.path == path))
            .map_or("Preset tree", |row| row.name.as_str());
        div()
            .debug_selector(|| "bsb-presets-manager".into())
            .id("bsb-presets-manager")
            .aria_label(TITLE)
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::FOREGROUND))
            .child(self.header(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_none()
                    .gap(unit(8.))
                    .px(unit(12.))
                    .py(unit(6.))
                    .border_b_1()
                    .border_color(rgba(palette::FAINT_DIVIDER))
                    .blue_text(TextRole::Callout)
                    .text_color(rgb(palette::MUTED))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(format!("Selected: {selected}")),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child("Double-click to rename · Delete key removes"),
                    ),
            )
            .child(
                div()
                    .id("preset-tree")
                    .track_focus(&self.focus)
                    .aria_label("Preset tree")
                    .on_key_down(cx.listener(Self::key))
                    .on_action(cx.listener(|manager, _: &Copy, window, cx| {
                        manager.clipboard_key(Command::Copy, window, cx);
                    }))
                    .on_action(cx.listener(|manager, _: &Cut, window, cx| {
                        manager.clipboard_key(Command::Cut, window, cx);
                    }))
                    .on_action(cx.listener(|manager, _: &Paste, window, cx| {
                        manager.clipboard_key(Command::Paste, window, cx);
                    }))
                    .flex_1()
                    .min_h_0()
                    .bg(rgb(crate::style::palette::LIST_BACKGROUND))
                    .px(unit(8.))
                    .py(unit(4.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(self.rows.iter().map(|row| self.row(row, cx))),
            )
            .child(self.footer(cx))
    }
}

impl Manager {
    fn header(&self, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .justify_between()
            .flex_none()
            .gap(unit(8.))
            .px(unit(16.))
            .py(unit(12.))
            .border_b_1()
            .border_color(rgba(palette::DIVIDER))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(unit(4.))
                    .child(
                        div()
                            .blue_text(TextRole::Title2)
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(palette::EMPHASIS))
                            .child(TITLE),
                    )
                    .child(
                        div()
                            .blue_text(TextRole::Callout)
                            .text_color(rgb(palette::MUTED))
                            .child("Drag presets or folders to reorder them or move them into another folder."),
                    ),
            )
            .child(
                Button::new("bsb-presets-manager-dismiss")
                    .track_focus(&self.dismiss_focus)
                    .ghost()
                    .compact()
                    .flex_none()
                    .size(unit(24.))
                    .p_0()
                    .accessibility_label("Close Presets Manager")
                    .child(Icon::new(IconName::Close).size(unit(16.)))
                    .on_click(cx.listener(|manager, _, window, cx| manager.close(window, cx))),
            )
    }

    fn footer(&self, cx: &Context<Self>) -> Div {
        let footer = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap(unit(8.))
            .px(unit(16.))
            .py(unit(12.))
            .border_t_1()
            .border_color(rgba(palette::DIVIDER));
        let (label, action) = match &self.prompt {
            Some(Prompt::Rename { .. }) => ("Rename selected entry".to_owned(), "Rename"),
            Some(Prompt::Delete { label, cut, .. }) => {
                let action = if *cut { "Cut" } else { "Delete" };
                (format!("{action} “{label}”?"), action)
            }
            None => {
                return footer.child(
                    button("bsb-presets-manager-close", "Close")
                        .track_focus(&self.confirm_focus)
                        .on_click(cx.listener(|manager, _, window, cx| manager.close(window, cx))),
                );
            }
        };
        let binding = self.binding.clone();
        footer
            .child(div().min_w_0().flex_1().truncate().child(label))
            .child(
                button("bsb-preset-cancel", "Cancel")
                    .track_focus(&self.cancel_focus)
                    .on_click(cx.listener(|manager, _, window, cx| {
                        manager.cancel_prompt(window, cx);
                    })),
            )
            .child(
                button("bsb-preset-confirm", action)
                    .track_focus(&self.confirm_focus)
                    .when(
                        matches!(self.prompt, Some(Prompt::Delete { .. })),
                        |button| button.text_color(rgb(palette::DANGER)),
                    )
                    .on_click(cx.listener(move |manager, _, window, cx| {
                        if manager.valid(&binding, window, cx) {
                            manager.confirm(window, cx);
                        }
                    })),
            )
    }

    fn row(&self, row: &tree::Row, cx: &Context<Self>) -> AnyElement {
        let selected = self.selected.as_ref() == Some(&row.path);
        let path = row.path.clone();
        let path_id = if path.is_empty() {
            "root".into()
        } else {
            path.iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join("-")
        };
        let binding = self.binding.clone();
        let renaming = self.prompt.as_ref().and_then(|prompt| match prompt {
            Prompt::Rename {
                path: editing,
                input,
                ..
            } if editing == &path => Some(input),
            _ => None,
        });
        let folder_icon = if row.expanded {
            IconName::FolderOpen
        } else {
            IconName::Folder
        };
        let (icon, color) = if row.folder {
            (Icon::new(folder_icon), palette::WARNING)
        } else {
            (
                Icon::empty().path("icons/sliders-horizontal.svg"),
                palette::FOCUS,
            )
        };
        let item = div()
            .id(SharedString::from(format!("bsb-preset-row-{path_id}")))
            .debug_selector(move || format!("bsb-preset-row-{path_id}"))
            .relative()
            .flex()
            .items_center()
            .gap(unit(5.))
            .h(unit(26.))
            .pl(unit(2. + 16. * path.len() as f32))
            .pr(unit(8.))
            .blue_text(TextRole::Body)
            .min_w_0()
            .rounded(unit(3.))
            .when(selected, |row| row.bg(rgba(palette::SELECTION)))
            .when(!selected, |row| {
                row.hover(|s| s.bg(rgb(palette::ACTIVE_LINE)))
            })
            .child(
                div()
                    .id("toggle")
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_none()
                    .w(unit(15.))
                    .when(row.folder && row.children > 0, |div| {
                        let path = path.clone();
                        let binding = binding.clone();
                        div.child(
                            Icon::new(if row.expanded {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .size(unit(12.)),
                        )
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(
                            move |manager, _, window, cx| {
                                cx.stop_propagation();
                                if manager.prompt.is_none() && manager.valid(&binding, window, cx) {
                                    manager.focus.focus(window, cx);
                                    manager.toggle(&path, cx);
                                }
                            },
                        ))
                    }),
            )
            .child(icon.size(unit(14.)).text_color(rgb(color)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when_some(renaming, |div, input| {
                        div.debug_selector(|| "bsb-preset-name".into()).child(
                            Styled::h(Input::new(input), unit(23.))
                                .px(unit(6.))
                                .py(unit(1.))
                                .aria_label("Preset entry name")
                                .blue_text(TextRole::Body),
                        )
                    })
                    .when(renaming.is_none(), |div| {
                        div.truncate().child(row.name.clone())
                    }),
            )
            .when(row.current, |row| {
                row.child(
                    div()
                        .id("current-preset")
                        .aria_label("Current preset")
                        .child(
                            Icon::new(IconName::Check)
                                .size(unit(13.))
                                .text_color(rgb(palette::PRIMARY)),
                        ),
                )
            });
        if self.prompt.is_some() {
            return item.into_any_element();
        }
        let rename_path = path.clone();
        let rename_binding = binding.clone();
        let mut item = item
            .on_mouse_down(
                MouseButton::Left,
                select_row(cx, path.clone(), binding.clone()),
            )
            .on_mouse_down(
                MouseButton::Right,
                select_row(cx, path.clone(), binding.clone()),
            )
            .on_click(cx.listener(move |manager, event: &ClickEvent, window, cx| {
                if event.click_count() == 2 {
                    manager.choose(&rename_binding, &rename_path, Command::Rename, window, cx);
                }
            }));
        if !path.is_empty() {
            let payload = PresetDrag {
                manager: cx.entity_id(),
                binding: binding.clone(),
                path: path.clone(),
                label: row.name.clone().into(),
            };
            let manager = cx.weak_entity();
            item = item.on_drag(payload, move |drag, _, window, cx| {
                let label = cx.new(|_| DragLabel(drag.label.clone()));
                let _ = manager.update(cx, |manager, cx| {
                    if manager.prompt.is_none() && manager.valid(&drag.binding, window, cx) {
                        manager.drag = Some(label.downgrade());
                    }
                });
                label
            });
        }
        if row.folder {
            let inset = if path.is_empty() { 0. } else { 5. };
            item = item.child(
                self.drop_target(
                    div()
                        .id("inside")
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(unit(inset))
                        .bottom(unit(inset)),
                    DropTarget {
                        parent: path.clone(),
                        index: row.children,
                        line: None,
                    },
                    cx,
                ),
            );
        }
        if let Some((&index, parent)) = path.split_last() {
            let band = if row.folder { 5. } else { 13. };
            item = item
                .child(
                    self.drop_target(
                        div()
                            .id("before")
                            .absolute()
                            .left_0()
                            .right_0()
                            .top_0()
                            .h(unit(band)),
                        DropTarget {
                            parent: parent.to_vec(),
                            index,
                            line: Some(true),
                        },
                        cx,
                    ),
                )
                .child(
                    self.drop_target(
                        div()
                            .id("after")
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .h(unit(band)),
                        DropTarget {
                            parent: parent.to_vec(),
                            index: index + 1,
                            line: Some(false),
                        },
                        cx,
                    ),
                );
        }
        let manager = cx.weak_entity();
        let folder = row.folder;
        item.context_menu(move |menu, window, cx| {
            let scope = MenuScope {
                manager: manager.clone(),
                binding: binding.clone(),
                path: path.clone(),
            };
            scope.menu(menu, folder, window, cx)
        })
        .into_any_element()
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.key == "escape" && self.stop_drag(window, cx) {
            cx.stop_propagation();
            return;
        }
        if !self.focus.is_focused(window)
            || self.prompt.is_some()
            || !self.valid(&self.binding, window, cx)
        {
            return;
        }
        let index = self
            .selected
            .as_ref()
            .and_then(|path| self.rows.iter().position(|row| &row.path == path));
        let row = &self.rows[index.unwrap_or(0)];
        let path = row.path.clone();
        let folder = row.folder;
        let expanded = row.expanded;
        let children = row.children;
        let command = if key.modifiers.secondary(cx) && !key.modifiers.shift && !key.modifiers.alt {
            match key.key.as_str() {
                "c" => Some(Command::Copy),
                "x" => Some(Command::Cut),
                "v" => Some(Command::Paste),
                _ => return,
            }
        } else if !key.modifiers.modified() {
            match key.key.as_str() {
                "up" | "down" | "home" | "end" => {
                    let last = self.rows.len() - 1;
                    let target = match key.key.as_str() {
                        "up" => index.unwrap_or(0).saturating_sub(1),
                        "down" => index.map_or(0, |i| (i + 1).min(last)),
                        "end" => last,
                        _ => 0,
                    };
                    self.selection(self.rows[target].path.clone(), cx);
                    None
                }
                "left" => {
                    if folder && children > 0 && expanded {
                        self.toggle(&path, cx);
                    } else if let Some((_, parent)) = path.split_last() {
                        self.selection(parent.to_vec(), cx);
                    }
                    None
                }
                "right" if folder && children > 0 => {
                    if expanded {
                        let mut child = path.clone();
                        child.push(0);
                        self.selection(child, cx);
                    } else {
                        self.toggle(&path, cx);
                    }
                    None
                }
                "enter" => {
                    self.activate(window, cx);
                    None
                }
                "backspace" | "delete" => Some(Command::Remove),
                "f2" => Some(Command::Rename),
                _ => return,
            }
        } else {
            return;
        };
        if let Some(command) = command {
            self.choose(&self.binding.clone(), &path, command, window, cx);
        }
        cx.stop_propagation();
    }

    fn drop_target(
        &self,
        element: Stateful<Div>,
        target: DropTarget,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let valid = target.clone();
        let hover = target.clone();
        let manager = cx.weak_entity();
        let over = manager.clone();
        let binding = self.binding.clone();
        element
            .can_drop(move |data, window, cx| {
                data.downcast_ref::<PresetDrag>()
                    .is_some_and(|drag| valid.accepts(&manager, drag, window, cx))
            })
            .drag_over::<PresetDrag>(move |style, drag, window, cx| {
                if !hover.accepts(&over, drag, window, cx) {
                    return style;
                }
                match hover.line {
                    Some(true) => style.border_t_2().border_color(rgb(palette::PRIMARY)),
                    Some(false) => style.border_b_2().border_color(rgb(palette::PRIMARY)),
                    None => style.bg(rgba(palette::SELECTION)),
                }
            })
            .on_drop(cx.listener(move |manager, drag: &PresetDrag, window, cx| {
                if binding != drag.binding
                    || manager.prompt.is_some()
                    || drag.manager != cx.entity_id()
                    || !manager.valid(&drag.binding, window, cx)
                    || !tree::can_move(&drag.path, &target.parent, target.index)
                {
                    return;
                }
                manager.drag = None;
                let edit = BsbPresetEdit::Move {
                    path: drag.path.clone(),
                    parent: target.parent.clone(),
                    index: target.index,
                };
                manager.edit(BsbEdit::Presets { edit }, window, cx);
            }))
    }
}

fn select_row(
    cx: &Context<Manager>,
    path: Vec<usize>,
    binding: Binding,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |manager, _, window, cx| {
        if manager.valid(&binding, window, cx) {
            manager.focus.focus(window, cx);
            manager.selection(path.clone(), cx);
        }
    })
}

fn button(id: &'static str, label: &'static str) -> Button {
    Button::new(id)
        .debug_selector(move || id.into())
        .ghost()
        .compact()
        .flex_none()
        .h(unit(30.))
        .px(unit(12.))
        .py_0()
        .rounded(ButtonRounded::Small)
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .bg(rgb(palette::SURFACE))
        .blue_text(TextRole::Body)
        .blue_label(label)
}

struct MenuScope {
    manager: WeakEntity<Manager>,
    binding: Binding,
    path: Vec<usize>,
}

impl MenuScope {
    fn menu(&self, menu: PopupMenu, folder: bool, window: &Window, cx: &App) -> PopupMenu {
        let root = self.path.is_empty();
        let can_paste = folder && cx.try_global::<Clipboard>().is_some();
        let present = !root
            || self
                .manager
                .upgrade()
                .is_some_and(|m| m.read(cx).interface.preset_tree.is_some());
        menu.scrollable(true)
            .min_w(unit(176.).to_pixels(window.rem_size()))
            .item(self.item("Remove", Command::Remove, !root))
            .separator()
            .item(self.item("Cut", Command::Cut, !root))
            .item(self.item("Copy", Command::Copy, present))
            .item(self.item("Paste", Command::Paste, can_paste))
            .separator()
            .item(self.item("Import", Command::Import, folder))
            .item(self.item("Export", Command::Export, present))
            .separator()
            .item(self.item("Add Folder", Command::AddFolder, folder))
            .separator()
            .when(!folder, |menu| {
                menu.item(self.item("Apply Preset", Command::Apply, true))
            })
            .item(self.item("Rename", Command::Rename, present))
    }

    fn item(&self, label: &'static str, command: Command, enabled: bool) -> PopupMenuItem {
        let manager = self.manager.clone();
        let binding = self.binding.clone();
        let path = self.path.clone();
        PopupMenuItem::element(move |_, _| {
            div()
                .flex()
                .items_center()
                .gap(unit(8.))
                .when(matches!(command, Command::Remove), |item| {
                    item.flex_1()
                        .justify_between()
                        .child(Icon::empty().path("icons/trash.svg").size(unit(14.)))
                })
                .child(label)
        })
        .accessibility_label(label)
        .disabled(!enabled)
        .on_click(move |_, window, cx| {
            let _ = manager.update(cx, |manager, cx| {
                manager.choose(&binding, &path, command, window, cx);
            });
        })
    }
}

#[derive(Clone)]
struct PresetDrag {
    manager: EntityId,
    binding: Binding,
    path: Vec<usize>,
    label: SharedString,
}

pub(super) struct DragLabel(SharedString);

impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .rounded(unit(4.))
            .bg(rgb(palette::SELECTED_TAB))
            .text_color(rgb(palette::FOREGROUND))
            .blue_text(TextRole::Body)
            .px(unit(8.))
            .py(unit(4.))
            .child(self.0.clone())
    }
}

#[derive(Clone)]
struct DropTarget {
    parent: Vec<usize>,
    index: usize,
    line: Option<bool>,
}

impl DropTarget {
    fn accepts(
        &self,
        manager: &WeakEntity<Manager>,
        drag: &PresetDrag,
        window: &Window,
        cx: &App,
    ) -> bool {
        manager.upgrade().is_some_and(|entity| {
            let manager = entity.read(cx);
            entity.entity_id() == drag.manager
                && manager.prompt.is_none()
                && manager.valid(&drag.binding, window, cx)
                && tree::can_move(&drag.path, &self.parent, self.index)
        })
    }
}
