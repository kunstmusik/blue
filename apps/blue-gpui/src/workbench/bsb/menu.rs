//! Bind a menu to the frame, document revision and target that opened it.
use super::layout::{Layout, Rect, option_text};
use super::{Binding, BsbSurface, presets::Action};
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::{BsbEdit, BsbInterface, BsbKind, BsbPresetEdit};
use gpui_kit::{
    component::{
        Disableable, Icon, IconName,
        button::{Button, ButtonRounded, ButtonVariants},
        menu::{DropdownMenu, PopupMenu, PopupMenuItem},
    },
    prelude::FluentBuilder,
    *,
};
use std::rc::Rc;

#[derive(Clone)]
struct MenuScope {
    view: WeakEntity<BsbSurface>,
    binding: Binding,
    machine_phase: Option<f64>,
    host: AnyWindowHandle,
    root: EntityId,
}

impl MenuScope {
    fn open(view: &WeakEntity<BsbSurface>, window: &mut Window, cx: &mut App) -> Option<Self> {
        let surface = view.upgrade()?;
        let s = surface.read(cx);
        let owner = s.owner.upgrade()?;
        let before = s.binding.clone()?;
        let source = s.source.clone();
        if (source.fixed_target() && !s.current(&before, window, cx))
            || !source.settle(&owner, window, cx)
        {
            return None;
        }
        let s = surface.read(cx);
        let binding = s.live_binding(cx)?;
        if s.binding.as_ref()?.target != binding.target
            || (source.fixed_target() && binding != before)
        {
            return None;
        }
        Some(Self {
            view: view.clone(),
            machine_phase: s.machine_phase(&binding, cx),
            binding,
            host: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
        })
    }

    fn item(&self, label: String, edit: BsbEdit) -> PopupMenuItem {
        let scope = self.clone();
        let name = label.clone();
        let selector = match &edit {
            BsbEdit::SelectItem { item, .. } => format!("bsb-option-{item}"),
            BsbEdit::Recall { preset } => format!("bsb-preset-{preset}"),
            BsbEdit::SetChannel { channel, .. } => format!("bsb-channel-{channel}"),
            _ => unreachable!("only choices are presented in this menu"),
        };
        PopupMenuItem::element(move |_, _| {
            let selector = selector.clone();
            div()
                .debug_selector(move || selector.clone())
                .child(name.clone())
        })
        .accessibility_label(label)
        .on_click(move |_, window, cx| {
            if window.window_handle() == scope.host
                && crate::window_content_id(window, cx) == Some(scope.root)
            {
                let _ = scope.view.update(cx, |s, cx| {
                    if let Some(op) = s.operation_at_phase(
                        &scope.binding,
                        edit.clone(),
                        scope.machine_phase,
                        window,
                        cx,
                    ) {
                        s.emit_edit(&scope.binding, op, None, window, cx);
                    }
                });
            }
        })
    }

    fn command(
        &self,
        selector: &'static str,
        label: &'static str,
        action: Action,
    ) -> PopupMenuItem {
        let scope = self.clone();
        PopupMenuItem::element(move |_, _| {
            div().debug_selector(move || selector.into()).child(label)
        })
        .accessibility_label(label)
        .on_click(move |_, window, cx| {
            if window.window_handle() == scope.host
                && crate::window_content_id(window, cx) == Some(scope.root)
            {
                let _ = scope.view.update(cx, |s, cx| {
                    if s.current(&scope.binding, window, cx) {
                        s.preset_command(action, &scope.binding, window, cx);
                    }
                });
            }
        })
    }

    // Folder names need not be unique. Use the tree's order for addressing,
    // even though Electron lists folders before presets in the dropdown.
    fn presets(
        &self,
        mut menu: PopupMenu,
        list: Rc<BsbInterface>,
        path: &[usize],
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        menu = menu
            .scrollable(true)
            .min_w(window.rem_size() * (150. / 16.));
        let folder = list
            .preset_tree
            .as_ref()
            .and_then(|root| path.iter().try_fold(root, |node, &i| node.children.get(i)));
        let children = folder.map_or(&[][..], |node| node.children.as_slice());
        for (index, folder) in children
            .iter()
            .enumerate()
            .filter(|(_, p)| p.preset_id.is_none())
        {
            let scope = self.clone();
            let list = list.clone();
            let mut subpath = path.to_vec();
            subpath.push(index);
            menu = menu.submenu(folder.name.clone(), window, cx, move |menu, window, cx| {
                scope.presets(menu, list.clone(), &subpath, window, cx)
            });
        }
        for p in children {
            if let Some(preset) = &p.preset_id {
                menu = menu.item(self.item(
                    p.name.clone(),
                    BsbEdit::Recall {
                        preset: preset.clone(),
                    },
                ));
            }
        }
        if path.is_empty() {
            if !children.is_empty() {
                menu = menu.separator();
            }
            menu = menu
                .item(self.command("bsb-preset-folder", "Add Folder", Action::AddFolder))
                .item(self.command("bsb-preset-add", "Add Preset", Action::AddPreset))
                .separator()
                .item(self.command(
                    "bsb-preset-sync",
                    "Synchronize Presets",
                    Action::Synchronize,
                ))
                .item(self.command("bsb-preset-manage", "Manage Presets", Action::Manage));
        } else if children.is_empty() {
            menu =
                menu.item(PopupMenuItem::element(|_, _| div().child("No presets")).disabled(true));
        }
        menu
    }
}

impl BsbSurface {
    pub(super) fn choice_buttons(&self, layout: Rc<Layout>, cx: &Context<Self>) -> Vec<AnyElement> {
        if self.machine_readonly(cx) {
            return Vec::new();
        }
        let mut controls = Vec::new();
        let mut triggers: Vec<Rect> = Vec::new();
        let fixed_binding = self.binding.as_ref().filter(|_| self.source.fixed_target());
        for (index, item) in layout.items.iter().enumerate() {
            let label = match &item.widget.kind {
                BsbKind::Dropdown { binding, items, .. }
                    if binding.lock.is_none() && !items.is_empty() =>
                {
                    "Select an item"
                }
                BsbKind::SubChannelDropdown { lock: None, .. } => "Select a subchannel",
                _ => {
                    // Kit popovers are above the painted canvas. A later
                    // widget must still win the same overlap as a canvas hit.
                    let r = item.outer;
                    if triggers.iter().any(|t| {
                        r.x < t.x + t.w && t.x < r.x + r.w && r.y < t.y + t.h && t.y < r.y + r.h
                    }) {
                        controls.push(
                            div()
                                .absolute()
                                .left(unit(r.x))
                                .top(unit(r.y))
                                .w(unit(r.w))
                                .h(unit(r.h))
                                .block_mouse_except_scroll()
                                .on_mouse_down(MouseButton::Left, self.press_handler(cx))
                                .on_mouse_down(MouseButton::Right, self.press_handler(cx))
                                .into_any_element(),
                        );
                    }
                    continue;
                }
            };
            let r = item.body;
            triggers.push(r);
            let view = cx.weak_entity();
            let list = layout.clone();
            let fixed_binding = fixed_binding.cloned();
            let control = div()
                .absolute()
                .left(unit(r.x))
                .top(unit(r.y))
                .w(unit(r.w))
                .h(unit(r.h))
                .child(
                    Button::new(("bsb-choice", index))
                        .ghost()
                        .p_0()
                        .w(unit(r.w))
                        .h(unit(r.h))
                        .opacity(0.)
                        .accessibility_label(label)
                        .debug_selector(move || format!("bsb-choice-{index}"))
                        .dropdown_menu_with_anchor(Anchor::TopLeft, move |mut menu, window, cx| {
                            let Some(scope) = MenuScope::open(&view, window, cx) else {
                                return menu;
                            };
                            if fixed_binding.as_ref().is_some_and(|b| b != &scope.binding) {
                                return menu;
                            }
                            let widget = &list.items[index].widget;
                            menu = menu.min_w(window.rem_size() * (r.w.max(110.) / 16.));
                            match &widget.kind {
                                BsbKind::Dropdown { items, .. } => {
                                    for (index, option) in items.iter().enumerate() {
                                        menu = menu.item(scope.item(
                                            option_text(&option.name, &option.value, index, cx),
                                            BsbEdit::SelectItem {
                                                widget: widget.id.clone(),
                                                item: option.id.clone(),
                                            },
                                        ));
                                    }
                                }
                                BsbKind::SubChannelDropdown { .. } => {
                                    if let Some(s) = view.upgrade()
                                        && let Some(interface) = &s.read(cx).interface
                                    {
                                        for channel in &interface.channels {
                                            menu = menu.item(scope.item(
                                                channel.clone(),
                                                BsbEdit::SetChannel {
                                                    widget: widget.id.clone(),
                                                    channel: channel.clone(),
                                                },
                                            ));
                                        }
                                    }
                                }
                                _ => {}
                            }
                            menu
                        }),
                );
            controls.push(control.into_any_element());
        }
        controls
    }

    fn interface_bar() -> Div {
        div()
            .flex()
            .flex_none()
            .min_w_0()
            .h(unit(35.))
            .px(unit(12.))
            .gap(unit(8.))
            .bg(rgb(palette::BACKGROUND))
            .text_color(rgb(palette::BRIGHT))
            .blue_text(TextRole::Body)
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .items_center()
    }

    pub(super) fn definition_bar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        Self::interface_bar()
            .justify_end()
            .child(self.edit_toggle(cx))
    }

    pub(super) fn preset_bar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        let read_only = self.machine_readonly(cx);
        let interface = self.interface.clone();

        let selected = interface.as_ref().and_then(|i| {
            i.presets
                .iter()
                .find(|p| Some(&p.id) == i.selected_preset_id.as_ref())
        });
        let title = selected.map_or_else(
            || "No Preset Selected".into(),
            |p| format!("Current Preset: / {}", p.name),
        );
        let modified = interface.as_ref().is_some_and(|i| i.preset_modified);
        let update = selected.filter(|_| modified).map(|p| p.id.clone());
        let updater = view.clone();
        Self::interface_bar()
            .child(
                Button::new("bsb-presets")
                    .ghost()
                    .debug_selector(|| "bsb-presets".into())
                    .min_w(unit(78.))
                    .h(unit(26.))
                    .px(unit(4.))
                    .py_0()
                    .gap(unit(4.))
                    .rounded(ButtonRounded::Small)
                    .border_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .bg(rgb(palette::SIDEBAR))
                    .text_color(rgb(palette::BRIGHT))
                    .blue_text(TextRole::Body)
                    .accessibility_label("Presets")
                    .disabled(read_only)
                    .child("Presets")
                    .child(Icon::new(IconName::ChevronDown).size(unit(12.)))
                    .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, window, cx| {
                        let Some(scope) = MenuScope::open(&view, window, cx) else {
                            return menu;
                        };
                        let Some(list) = view.upgrade().and_then(|s| s.read(cx).interface.clone())
                        else {
                            return menu;
                        };
                        scope.presets(menu, list, &[], window, cx)
                    }),
            )
            .child(div().min_w_0().flex_1().truncate().child(title))
            .child(
                Button::new("bsb-preset-update")
                    .ghost()
                    .debug_selector(|| "bsb-preset-update".into())
                    .h(unit(26.))
                    .px(unit(8.))
                    .py_0()
                    .rounded(ButtonRounded::Small)
                    .border_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .bg(rgb(palette::SIDEBAR))
                    .text_color(rgb(palette::BRIGHT))
                    .blue_text(TextRole::Body)
                    .child("Update")
                    .accessibility_label("Update")
                    .disabled(read_only || update.is_none())
                    .when(read_only || update.is_none(), |button| button.opacity(0.5))
                    .on_click(move |_, window, cx| {
                        let (Some(id), Some(scope)) =
                            (&update, MenuScope::open(&updater, window, cx))
                        else {
                            return;
                        };
                        let _ = updater.update(cx, |s, cx| {
                            if s.interface.as_ref().is_some_and(|i| {
                                i.preset_modified && i.selected_preset_id.as_ref() == Some(id)
                            }) {
                                s.submit(
                                    &scope.binding,
                                    BsbEdit::Presets {
                                        edit: BsbPresetEdit::Update { id: id.clone() },
                                    },
                                    window,
                                    cx,
                                );
                            }
                        });
                    }),
            )
            .when(modified, |row| {
                row.child(
                    div()
                        .blue_text(TextRole::Callout)
                        .text_color(rgb(palette::WARNING))
                        .child("modified"),
                )
            })
            .child(self.edit_toggle(cx))
    }
}
