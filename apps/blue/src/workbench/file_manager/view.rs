use super::{FileManager, preferences::Edit, tree::Row};
use crate::style::BlueButton;
use crate::style::DialogButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_host::file_manager::{Kind, Root, RootKind, same_identity};
use gpui_kit::{
    assets::IconName,
    component::{
        Disableable, Icon, WindowExt,
        button::{Button, ButtonVariants},
        dialog::{DialogAction, DialogClose},
        input::{Input, InputState},
        menu::ContextMenuExt,
    },
    prelude::FluentBuilder,
    *,
};

impl Render for FileManager {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.rehost(window);
        if !self.started {
            self.started = true;
            let panel = cx.weak_entity();
            cx.defer(move |cx| {
                _ = panel.update(cx, |panel, cx| panel.schedule(cx));
            });
        }
        let owner = cx.weak_entity();
        let rows = uniform_list(
            "file-manager-list",
            self.tree.rows.len(),
            move |range, _, cx| {
                let Some(view) = owner.upgrade() else {
                    return Vec::new();
                };
                let panel = view.read(cx);
                range
                    .filter_map(|index| {
                        let row = panel.tree.rows.get(index)?;
                        Some(panel.render_row(row, index, &owner).into_any_element())
                    })
                    .collect()
            },
        )
        .track_scroll(&self.level().scroll)
        .flex_1()
        .min_h_0()
        .min_w_0();

        div()
            .id("file-manager")
            .debug_selector(|| "file-manager".into())
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .bg(rgb(palette::LIST_BACKGROUND))
            .text_color(rgb(palette::FOREGROUND))
            .blue_text(TextRole::Body)
            .track_focus(&self.focus)
            .tab_index(0)
            .role(Role::Tree)
            .aria_label("File Manager")
            .on_key_down(cx.listener(Self::navigate))
            .child(self.toolbar(cx))
            .when_some(self.error.clone(), |panel, error| {
                panel.child(
                    div()
                        .px(unit(6.))
                        .text_color(rgb(palette::DANGER))
                        .truncate()
                        .child(error),
                )
            })
            .when(self.tree.truncated, |panel| {
                panel.child(
                    div()
                        .px(unit(6.))
                        .text_color(rgb(palette::WARNING))
                        .child("Collapse a folder to see more entries."),
                )
            })
            .when_else(
                self.tree.rows.is_empty(),
                |panel| {
                    panel.child(
                        div()
                            .px(unit(6.))
                            .py(unit(4.))
                            .text_color(rgb(palette::MUTED))
                            .child(if self.pending_roots || self.running.is_some() {
                                "Loading roots…"
                            } else {
                                "No folders available."
                            }),
                    )
                },
                |panel| panel.child(rows),
            )
    }
}

impl FileManager {
    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let breadcrumbs = self.levels.iter().enumerate().map(|(index, level)| {
            let label = level.folder.as_ref().map_or_else(
                || "Roots".to_owned(),
                |folder| {
                    self.roots
                        .iter()
                        .find(|root| root.entry.path == folder.key.path)
                        .map_or_else(
                            || folder.entry.name().to_string_lossy().into_owned(),
                            |root| self.preferences.label(root).to_owned(),
                        )
                },
            );
            let owner = cx.weak_entity();
            Button::new(("file-manager-breadcrumb", index))
                .ghost()
                .compact()
                .h(unit(23.))
                .blue_label(label.clone())
                .tooltip(label)
                .disabled(index + 1 == self.levels.len())
                .on_click(move |_, window, cx| {
                    _ = owner.update(cx, |panel, cx| {
                        panel.return_to(index, cx);
                        window.focus(&panel.focus, cx);
                    });
                })
        });
        div()
            .h(unit(30.))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(rgba(palette::DIVIDER))
            .bg(rgb(palette::BACKGROUND))
            .px(unit(6.))
            .child(
                div()
                    .id("file-manager-breadcrumbs")
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .when(self.levels.len() > 1, |toolbar| {
                        toolbar.children(breadcrumbs)
                    }),
            )
            .child(
                Button::new("file-manager-refresh")
                    .ghost()
                    .compact()
                    .h(unit(23.))
                    .w(unit(23.))
                    .flex_none()
                    .icon(Icon::new(IconName::RefreshCw).size(unit(14.)))
                    .text_color(rgb(palette::MUTED))
                    .tooltip("Refresh roots")
                    .accessibility_label("Refresh roots")
                    .on_click(cx.listener(|panel, _, _, cx| panel.refresh_roots(cx))),
            )
    }

    fn render_row(
        &self,
        row: &Row,
        index: usize,
        owner: &WeakEntity<Self>,
    ) -> impl IntoElement + use<> {
        let folder = &row.folder;
        let key = &folder.key;
        let directory = folder.entry.kind == Kind::Directory;
        let open = self.level().expanded.contains(key);
        let selected = self.level().selected.as_ref() == Some(key);
        let (label, path) = row.root.as_ref().map_or_else(
            || (folder.entry.name().to_string_lossy().into_owned(), None),
            |root| {
                (
                    self.preferences.label(root).to_owned(),
                    Some(format!(" - {}", folder.entry.path.display())),
                )
            },
        );
        let status: Option<SharedString> = if row.cycle {
            Some("Folder points to an ancestor".into())
        } else if open {
            match self.listings.get(key) {
                Some(Ok(listing)) if listing.omitted > 0 => {
                    Some(format!("{} unreadable entries omitted", listing.omitted).into())
                }
                Some(Ok(listing)) if listing.entries.is_empty() => Some("Empty folder".into()),
                Some(Err(error)) => Some(error.clone()),
                None => Some("Loading…".into()),
                _ => None,
            }
        } else {
            None
        };
        let icon = match (directory, open) {
            (true, true) => IconName::FolderOpen,
            (true, false) => IconName::Folder,
            _ => IconName::File,
        };
        let click = owner.clone();
        let click_key = key.clone();
        let menu_owner = owner.clone();
        let menu_key = key.clone();
        let row_label = label.clone();
        let row = div()
            .id(("file-manager-row", index))
            .debug_selector(move || format!("file-manager-row-{row_label}"))
            .role(Role::TreeItem)
            .aria_label(label.clone())
            .when(directory, |element| element.aria_expanded(open))
            .aria_selected(selected)
            .h(unit(24.))
            .w_full()
            .min_w_0()
            .pl(unit(4. + row.depth as f32 * 14.))
            .pr(unit(4.))
            .flex()
            .items_center()
            .gap(unit(5.))
            .overflow_hidden()
            .when(selected, |row| row.bg(rgb(palette::SELECTED_TAB)))
            .hover(|row| row.bg(rgb(palette::BUTTON_HOVER)))
            .child(
                div()
                    .flex_none()
                    .w(unit(13.))
                    .when(directory && !row.cycle, |row| {
                        row.child(
                            Icon::new(if open {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .size(unit(12.)),
                        )
                    }),
            )
            .child(
                Icon::new(icon)
                    .size(unit(14.))
                    .text_color(rgb(if directory {
                        palette::LAYER_MUTE
                    } else {
                        palette::MUTED
                    })),
            )
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .child(div().truncate().child(label))
                    .when_some(path, |row, path| {
                        row.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(rgb(palette::MUTED))
                                .child(path),
                        )
                    }),
            )
            .when_some(status, |row, status| {
                row.child(
                    div()
                        .min_w_0()
                        .pl(unit(6.))
                        .truncate()
                        .text_color(rgb(palette::MUTED))
                        .child(status),
                )
            })
            .on_click(move |event, window, cx| {
                _ = click.update(cx, |panel, cx| {
                    panel.click(click_key.clone(), event, window, cx)
                });
            });
        if !directory {
            let drag = super::FileDrag(folder.entry.clone());
            return row
                .on_drag(drag, |drag, _, _, cx| {
                    let name = drag
                        .0
                        .path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    cx.new(|_| super::FileDragPreview(name.into()))
                })
                .into_any_element();
        }
        let right = owner.clone();
        let right_key = key.clone();
        row.on_mouse_down(MouseButton::Right, move |_, window, cx| {
            _ = right.update(cx, |panel, cx| {
                panel.single_click.take();
                panel.select(right_key.clone());
                window.focus(&panel.focus, cx);
                cx.notify();
            });
        })
        .context_menu(move |menu, popup_window, cx| {
            let mut menu = crate::menus::bounded_popup(menu, popup_window);
            let Some(view) = menu_owner.upgrade() else {
                return menu;
            };
            let panel = view.read(cx);
            let Some(row) = panel.current_row(&menu_key) else {
                return menu;
            };
            let root = row.root.clone();
            let key = menu_key.clone();
            let owner = menu_owner.clone();
            let favorite = panel
                .roots
                .iter()
                .any(|root| same_identity(&root.entry.canonical, &row.folder.entry.canonical));
            let busy = panel.preference_busy;
            if !row.cycle {
                menu = menu.item(crate::style::popup::item("Refresh Folder").on_click(
                    move |_, _, cx| {
                        _ = owner.update(cx, |panel, cx| panel.refresh_folder(&key, cx));
                    },
                ));
            }
            if let Some(root) = root {
                let owner = menu_owner.clone();
                let remove = root.clone();
                if root.kind == RootKind::Favorite {
                    menu = menu.item(
                        crate::style::popup::item("Remove from Favorites")
                            .disabled(busy)
                            .on_click(move |_, _, cx| {
                                _ = owner.update(cx, |panel, cx| {
                                    if panel.roots.contains(&remove) {
                                        panel.edit(Edit::Remove(remove.clone()), cx);
                                    }
                                });
                            }),
                    );
                }
                let owner = menu_owner.clone();
                menu = menu.item(
                    crate::style::popup::item("Rename Root")
                        .disabled(busy)
                        .on_click(move |_, window, cx| {
                            _ = owner.update(cx, |panel, cx| {
                                panel.rename_root(root.clone(), window, cx)
                            });
                        }),
                );
            } else if !favorite {
                let owner = menu_owner.clone();
                let folder = row.folder.clone();
                menu = menu.item(
                    crate::style::popup::item("Add to Favorites")
                        .disabled(busy)
                        .on_click(move |_, _, cx| {
                            _ = owner.update(cx, |panel, cx| {
                                if panel
                                    .current_row(&folder.key)
                                    .is_some_and(|row| row.folder.entry == folder.entry)
                                {
                                    panel.edit(Edit::Add(folder.entry.clone()), cx);
                                }
                            });
                        }),
                );
            }
            menu
        })
        .into_any_element()
    }

    fn rename_root(&mut self, root: Root, window: &mut Window, cx: &mut Context<Self>) {
        if !self.roots.contains(&root) || self.preference_busy {
            return;
        }
        let owner = cx.weak_entity();
        let name = self.preferences.custom_label(&root).to_owned();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        let location = root.entry.path.display().to_string();
        window.open_dialog(cx, move |dialog, window, cx| {
            let owner = owner.clone();
            let root = root.clone();
            let name = input.clone();
            crate::style::dialog(dialog)
                .title("Rename Root")
                .centered()
                .w(unit(416.)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.9))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(unit(7.))
                        .child("Name")
                        .child(
                            Input::new(&input)
                                .aria_label("Name")
                                .blue_text(TextRole::Body),
                        )
                        .child(
                            div()
                                .blue_text(TextRole::Callout)
                                .text_color(rgb(palette::MUTED))
                                .truncate()
                                .child(location.clone()),
                        ),
                )
                .pb_0()
                .footer(
                    // Kit's action wrappers fill their parent. Limit the click targets
                    // to the buttons even when the footer can wrap.
                    crate::style::inset_dialog_footer()
                        .child(
                            div()
                                .flex_none()
                                .child(DialogClose::new().trigger(|button| {
                                    button
                                        .debug_selector(|| "file-manager-rename-cancel".into())
                                        .dialog_cancel(cx)
                                        .blue_label("Cancel")
                                })),
                        )
                        .child(
                            div().flex_none().child(
                                DialogAction::new().child(
                                    Button::new("file-manager-rename-confirm")
                                        .debug_selector(|| "file-manager-rename-confirm".into())
                                        .dialog_confirm(cx)
                                        .blue_label("OK"),
                                ),
                            ),
                        ),
                )
                .on_ok(move |_, _, cx| {
                    let label = name.read(cx).value().to_string();
                    owner
                        .update(cx, |panel, cx| {
                            if panel.roots.contains(&root) && !panel.preference_busy {
                                panel.edit(Edit::Rename(root.clone(), label), cx);
                                true
                            } else {
                                false
                            }
                        })
                        .unwrap_or(true)
                })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{FileManager, RootKind};
    use gpui_kit::{
        self as gpui, AppContext, Modifiers, TestAppContext, VisualTestContext, point, px, size,
    };

    #[gpui::test]
    fn rename_footer_only_activates_inside_buttons(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        let home = tempfile::tempdir().unwrap();
        let panel = cx.new(|cx| {
            FileManager::with_paths(None, Some(home.path().to_owned()), |_, _, _, _| {}, cx)
        });
        let handle = cx.open_window(size(px(550.), px(360.)), |window, cx| {
            gpui::component::Root::new(panel.clone(), window, cx)
        });
        let mut view = VisualTestContext::from_window(handle.into(), cx);
        view.run_until_parked();
        view.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                let home = panel
                    .roots
                    .iter()
                    .find(|root| root.kind == RootKind::Home)
                    .unwrap();
                panel.rename_root(home.clone(), window, cx);
            })
        });
        view.run_until_parked();
        let cancel = view.debug_bounds("file-manager-rename-cancel").unwrap();
        let ok = view.debug_bounds("file-manager-rename-confirm").unwrap();
        let frame = view.debug_bounds("dialog-0").unwrap();
        assert_eq!(cancel.center().y, ok.center().y);
        assert!(cancel.right() < ok.left() && cancel.left() > frame.center().x);
        for x in [frame.center().x, (cancel.right() + ok.left()) * 0.5] {
            view.simulate_click(point(x, ok.center().y), Modifiers::default());
            view.run_until_parked();
            assert!(view.debug_bounds("dialog-0").is_some());
        }
        view.simulate_click(cancel.center(), Modifiers::default());
        view.run_until_parked();
        assert!(view.debug_bounds("dialog-0").is_none());
    }
}
