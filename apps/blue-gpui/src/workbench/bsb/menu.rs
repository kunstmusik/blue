//! Bind a menu to the frame, document revision and assignment that opened it.
use super::layout::{Layout, Rect, option_text};
use super::{Binding, BsbSurface};
use crate::style::{palette, unit};
use blue_data::project::{BsbEdit, BsbInterface, BsbKind};
use gpui_kit::{
    component::{
        Icon, IconName,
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
    host: AnyWindowHandle,
    root: EntityId,
}

impl MenuScope {
    fn open(view: &WeakEntity<BsbSurface>, window: &mut Window, cx: &mut App) -> Option<Self> {
        let surface = view.upgrade()?;
        let owner = surface.read(cx).owner.upgrade()?;
        if !owner.update(cx, |w, cx| {
            w.owns_project_window(window, cx) && w.settle_arrangement(window, cx)
        }) {
            return None;
        }
        let s = surface.read(cx);
        let binding = Binding::current(s.project.read(cx))?;
        if s.binding.as_ref()?.target != binding.target {
            return None;
        }
        Some(Self {
            view: view.clone(),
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
                    s.submit(&scope.binding, edit.clone(), window, cx)
                });
            }
        })
    }

    // Paths in the projection are depth-first in authored order. Use ranges
    // over that list so nested menus share the same revision and names.
    fn presets(
        &self,
        mut menu: PopupMenu,
        list: Rc<BsbInterface>,
        range: std::ops::Range<usize>,
        depth: usize,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        menu = menu.min_w(window.rem_size() * (150. / 16.));
        let mut index = range.start;
        while index < range.end {
            let p = &list.presets[index];
            if p.path.len() <= depth + 1 {
                menu = menu.item(self.item(
                    p.name.clone(),
                    BsbEdit::Recall {
                        preset: p.id.clone(),
                    },
                ));
                index += 1;
                continue;
            }
            let folder = &p.path[depth];
            let start = index;
            index += 1;
            while index < range.end
                && list.presets[index].path.len() > depth + 1
                && list.presets[index].path[depth] == *folder
            {
                index += 1;
            }
            let scope = self.clone();
            let children = list.clone();
            menu = menu.submenu(folder.clone(), window, cx, move |menu, window, cx| {
                scope.presets(menu, children.clone(), start..index, depth + 1, window, cx)
            });
        }
        menu
    }
}

impl BsbSurface {
    pub(super) fn choice_buttons(&self, layout: Rc<Layout>, cx: &Context<Self>) -> Vec<AnyElement> {
        let mut controls = Vec::new();
        let mut triggers: Vec<Rect> = Vec::new();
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

    pub(super) fn preset_bar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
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
        div()
            .flex()
            .flex_none()
            .min_w_0()
            .h(unit(35.))
            .px(unit(12.))
            .gap(unit(8.))
            .bg(rgb(palette::BACKGROUND))
            .text_color(rgb(palette::BRIGHT))
            .text_size(unit(13.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .items_center()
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
                    .text_size(unit(13.))
                    .accessibility_label("Presets")
                    .child("Presets")
                    .child(Icon::new(IconName::ChevronDown).size(unit(12.)))
                    .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, window, cx| {
                        let (Some(list), Some(scope)) =
                            (&interface, MenuScope::open(&view, window, cx))
                        else {
                            return menu;
                        };
                        if list.presets.is_empty() {
                            return menu.item(
                                PopupMenuItem::element(|_, _| div().child("No presets"))
                                    .disabled(true),
                            );
                        }
                        scope.presets(menu, list.clone(), 0..list.presets.len(), 0, window, cx)
                    }),
            )
            .child(div().min_w_0().flex_1().truncate().child(title))
            .when(modified, |row| {
                row.child(
                    div()
                        .text_size(unit(12.))
                        .text_color(rgb(palette::WARNING))
                        .child("modified"),
                )
            })
            .child(self.edit_toggle(cx))
    }
}
