//! Bind a menu to the frame, document revision and assignment that opened it.
use super::{Binding, BsbSurface};
use crate::style::{palette, unit};
use blue_data::project::{BsbEdit, BsbInterface};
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
    fn item(&self, label: String, edit: BsbEdit) -> PopupMenuItem {
        let scope = self.clone();
        let name = label.clone();
        PopupMenuItem::element(move |_, _| div().child(name.clone()))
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
                        let Some(surface) = view.upgrade() else {
                            return menu;
                        };
                        let Some(owner) = surface.read(cx).owner.upgrade() else {
                            return menu;
                        };
                        if !owner.update(cx, |owner, cx| {
                            owner.owns_project_window(window, cx)
                                && owner.settle_arrangement(window, cx)
                        }) {
                            return menu;
                        }
                        let surface = surface.read(cx);
                        let project = surface.project.read(cx);
                        let (Some(binding), Some(root)) = (
                            Binding::current(project),
                            crate::window_content_id(window, cx),
                        ) else {
                            return menu;
                        };
                        let Some(list) = interface.as_ref().filter(|_| {
                            surface
                                .binding
                                .as_ref()
                                .is_some_and(|b| b.target == binding.target)
                        }) else {
                            return menu;
                        };
                        if list.presets.is_empty() {
                            return menu.item(
                                PopupMenuItem::element(|_, _| div().child("No presets"))
                                    .disabled(true),
                            );
                        }
                        let scope = MenuScope {
                            view: view.clone(),
                            binding,
                            root,
                            host: window.window_handle(),
                        };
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
    }
}
