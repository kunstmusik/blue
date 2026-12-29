use super::{
    Libraries, Row,
    exchange::{Action as Exchange, Requested},
    type_label,
    worker::TYPES,
};
use crate::style::BlueButton;
use crate::style::popup;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_host::libraries::{LibraryType, NodeKind};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, Sizable, Size as InputSize,
        button::{Button, ButtonVariants},
        input::Input,
        menu::DropdownMenu,
    },
    prelude::FluentBuilder,
    *,
};

const TREE_BACKGROUND: u32 = 0x000000;
const SELECTED_ROW: u32 = 0x23314a;

fn filter_label(kind: Option<LibraryType>) -> &'static str {
    match kind {
        None => "All types",
        Some(LibraryType::Udo) => "UDOs",
        Some(kind) => type_label(kind),
    }
}

impl Render for Libraries {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (rows, show_tree) = self
            .retained
            .as_ref()
            .map_or((&self.rows, self.query.is_empty()), |previous| {
                (&previous.rows, previous.tree)
            });
        let empty = if self.running && self.retained.is_none() {
            "Loading libraries…"
        } else if show_tree {
            "No user libraries"
        } else {
            "No items"
        };
        let tab_stop = self.selected_index().unwrap_or(0);
        div()
            .id("user-libraries")
            .debug_selector(|| "user-libraries".into())
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .bg(rgb(TREE_BACKGROUND))
            .text_color(rgb(palette::FOREGROUND))
            .blue_text(TextRole::Body)
            .when(self.failure.is_none(), |panel| {
                panel.child(self.toolbar(window, cx))
            })
            .when_some(self.warning.clone(), |this, warning| {
                this.child(
                    div()
                        .debug_selector(|| "library-migration-warning".into())
                        .flex_none()
                        .px(unit(10.))
                        .py(unit(6.))
                        .text_color(rgb(palette::WARNING))
                        .child(warning),
                )
            })
            .when_some(self.failure.clone(), |this, error| {
                // Recovery replaces the tree and its row focus target.
                this.role(Role::Group)
                    .aria_label("Libraries need recovery")
                    .track_focus(&self.focus)
                    .tab_index(0)
                    .border_1()
                    .border_color(rgb(palette::BACKGROUND))
                    .focus_visible(|panel| panel.border_color(rgb(palette::FOCUS)))
                    .child(self.recovery_view(error, cx))
            })
            .when_some(
                self.copy_status(cx)
                    .or_else(|| self.organization_status())
                    .or_else(|| self.exchange_status())
                    .map(str::to_owned),
                |pane, message| {
                    pane.child(
                        div()
                            .debug_selector(|| "library-organization-status".into())
                            .flex_none()
                            .px(unit(10.))
                            .py(unit(6.))
                            .text_color(rgb(palette::MUTED))
                            .child(message),
                    )
                },
            )
            .when(self.failure.is_none(), |panel| {
                panel.child(
                    div()
                        .id("library-tree")
                        .debug_selector(|| "library-tree".into())
                        .role(Role::Tree)
                        .aria_label(if show_tree {
                            "User libraries"
                        } else {
                            "Library search results"
                        })
                        .when(self.retained.is_some(), |tree| {
                            tree.aria_description(
                                "Searching libraries. Previous items are unavailable.",
                            )
                            .on_mouse_down(MouseButton::Left, |_, window, _| {
                                window.prevent_default()
                            })
                        })
                        .when(self.rows.is_empty(), |tree| {
                            tree.track_focus(&self.focus).tab_index(0)
                        })
                        .focus_visible(|tree| tree.border_color(rgb(palette::FOCUS)))
                        .border_1()
                        .border_color(rgb(TREE_BACKGROUND))
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .px(unit(2.))
                        .on_key_down(cx.listener(Self::navigate))
                        .when(show_tree && !self.roots.is_empty(), |tree| {
                            tree.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .h(unit(28.))
                                    .px(unit(8.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(palette::MUTED))
                                    .child("USER LIBRARIES"),
                            )
                        })
                        .children(
                            rows.iter()
                                .enumerate()
                                .map(|(index, row)| self.row(row, index == tab_stop, cx)),
                        )
                        .when(rows.is_empty(), |tree| {
                            tree.child(
                                div()
                                    .px(unit(12.))
                                    .py(unit(11.))
                                    .blue_text(TextRole::Callout)
                                    .text_color(rgb(palette::MUTED))
                                    .child(empty),
                            )
                        }),
                )
            })
    }
}

impl Libraries {
    fn toolbar(&self, window: &Window, cx: &Context<Self>) -> Div {
        let view = cx.weak_entity();
        let refresh = cx.weak_entity();
        let current = self.current_library();
        let disabled = self.exchange_pending()
            || self.failure.is_some()
            || self.revision.is_none()
            || self.organization_busy();
        let focused = self.search.state.focus_handle(cx).is_focused(window);
        div()
            .flex()
            .flex_none()
            .items_center()
            .min_w_0()
            .gap(unit(4.))
            .p(unit(4.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::BACKGROUND))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(unit(26.))
                    .overflow_hidden()
                    .rounded(unit(4.))
                    .border_1()
                    .border_color(rgb(if focused {
                        palette::FOCUS
                    } else {
                        palette::SURFACE_EDGE
                    }))
                    .child(
                        Input::new(&self.search.state)
                            .with_size(InputSize::Small)
                            .h_full()
                            .appearance(false)
                            .cleanable(true)
                            .px(unit(7.))
                            .py_0()
                            .blue_text(TextRole::Body)
                            .aria_label("Search libraries"),
                    )
                    .when(
                        self.retained.as_ref().is_some_and(|page| page.slow),
                        |field| {
                            field.child(
                                div()
                                    .id("library-search-busy")
                                    .debug_selector(|| "library-search-busy".into())
                                    .role(Role::Status)
                                    .aria_label("Searching libraries")
                                    .absolute()
                                    .bottom_0()
                                    .left_0()
                                    .w_full()
                                    .h(unit(2.))
                                    .bg(rgb(palette::PRIMARY)),
                            )
                        },
                    ),
            )
            .child(
                Button::new("library-type-filter")
                    .ghost()
                    .accessibility_label("Library type")
                    .h(unit(26.))
                    .w(unit(92.))
                    .min_w_0()
                    .px(unit(5.))
                    .py_0()
                    .font_weight(FontWeight::NORMAL)
                    .rounded(window.rem_size() * 0.25)
                    .border_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .child(
                        div()
                            .flex()
                            .w_full()
                            .min_w_0()
                            .items_center()
                            .justify_between()
                            .gap(unit(4.))
                            .child(crate::style::control_text(filter_label(self.filter)).truncate())
                            .child(Icon::new(IconName::ChevronDown).size(unit(13.))),
                    )
                    .dropdown_menu(move |menu, popup_window, _| {
                        let menu = crate::menus::bounded_popup(menu, popup_window);
                        std::iter::once(None)
                            .chain(TYPES.map(Some))
                            .fold(menu, |menu, kind| {
                                let owner = view.clone();
                                let label = filter_label(kind);
                                menu.item(popup::item(label).on_click(move |_, _, cx| {
                                    _ = owner.update(cx, |this, cx| this.set_filter(kind, cx));
                                }))
                            })
                    }),
            )
            .child(
                Button::new("library-actions")
                    .ghost()
                    .size(unit(28.))
                    .py_0()
                    .px_0()
                    .font_weight(FontWeight::BOLD)
                    .blue_text(TextRole::Title2)
                    .text_color(rgb(palette::MUTED))
                    .blue_label_role("⋮", TextRole::Title2)
                    .accessibility_label("Library actions")
                    .dropdown_menu(move |menu, popup_window, _| {
                        let menu = crate::menus::bounded_popup(menu, popup_window);
                        let owner = refresh.clone();
                        let mut menu = menu;
                        for (label, action) in [
                            ("Import XML…", Some(Exchange::Import)),
                            (
                                "Import Java Configuration Directory…",
                                Some(Exchange::Directory),
                            ),
                            ("Export Current…", current.map(Exchange::ExportCurrent)),
                            ("Export All…", Some(Exchange::ExportAll)),
                        ] {
                            let source = refresh.clone();
                            menu = menu.item(
                                popup::item(label)
                                    .disabled(disabled || action.is_none())
                                    .on_click(move |_, _, cx| {
                                        if let Some(action) = action {
                                            _ = source
                                                .update(cx, |_, cx| cx.emit(Requested(action)))
                                        }
                                    }),
                            );
                        }
                        menu.separator().item(
                            popup::item("Refresh Libraries")
                                .disabled(disabled)
                                .on_click(move |_, _, cx| {
                                    _ = owner.update(cx, |this, cx| this.refresh(cx));
                                }),
                        )
                    }),
            )
    }

    fn row(&self, entry: &Row, tab_stop: bool, cx: &Context<Self>) -> AnyElement {
        let id = entry.id();
        let selected = self.selected.as_deref() == Some(id.as_str());
        let (label, depth, expandable) = match entry {
            Row::Node { node, depth, .. } => (
                if node.node_kind == NodeKind::Root {
                    type_label(node.library_type).to_owned()
                } else {
                    node.display_name.clone()
                },
                *depth,
                node.node_kind != NodeKind::Item,
            ),
            Row::More { depth, .. } => ("Load more".into(), *depth, false),
        };
        let expanded = self.expanded.contains(&id);
        let indicator = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let selector = id.clone();
        let dim = matches!(entry, Row::More { .. });
        let retained = self.retained.is_some();
        let inline = match entry {
            Row::Node { node, .. } if !retained => self.organization_name(node, cx),
            _ => None,
        };
        let editing = inline.is_some();
        let row = div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || format!("library-row-{selector}"))
            .when(!retained, |row| {
                row.role(Role::TreeItem)
                    .aria_label(label.clone())
                    .aria_selected(selected)
                    .when(tab_stop, |row| row.track_focus(&self.focus).tab_index(0))
                    .when(expandable, |row| row.aria_expanded(expanded))
                    .cursor_pointer()
            })
            .flex()
            .min_w_0()
            .h(unit(28.))
            .items_center()
            .gap(unit(4.))
            .pl(unit(4. + 14. * depth as f32))
            .pr(unit(4.))
            .rounded(unit(4.))
            .border_1()
            .border_color(rgb(if selected {
                palette::FOCUS
            } else {
                TREE_BACKGROUND
            }))
            .when(selected, |row| row.bg(rgb(SELECTED_ROW)))
            .when(!selected && !retained, |row| {
                row.hover(|row| row.bg(rgb(palette::SIDEBAR)))
            })
            .when(dim, |row| row.text_color(rgb(palette::MUTED)))
            .child(
                div()
                    .size(unit(24.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(expandable, |space| {
                        space.child(
                            Icon::new(indicator)
                                .size(unit(13.))
                                .text_color(rgb(palette::BRIGHT)),
                        )
                    }),
            )
            .child(
                inline
                    .unwrap_or_else(|| div().min_w_0().truncate().child(label).into_any_element()),
            );
        if retained {
            return row.into_any_element();
        }
        let row = row.on_click(cx.listener(move |this, _, window, cx| {
            if !editing {
                window.focus(&this.focus, cx);
                this.open_row(&id, cx);
            }
        }));
        match entry {
            Row::Node { node, .. } if !editing => {
                self.organization_row(row, node, cx).into_any_element()
            }
            _ => row.into_any_element(),
        }
    }
}
