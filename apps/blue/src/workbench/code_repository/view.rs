use super::{
    exchange::Load,
    tree::{Action, can_move, parent_of},
    *,
};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use gpui_kit::{
    assets::IconName,
    base::Disableable,
    component::{
        Icon,
        button::{Button, ButtonVariants},
        input::{Editor as CodeInput, Textarea},
        menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
    },
    prelude::FluentBuilder,
};

const EDITOR_SURFACE: u32 = 0x13132a;

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(capture) = &self.capture {
            return self.capture_view(capture, cx).into_any_element();
        }
        let choosing = self.insertion.is_some();
        let title_text = if choosing {
            "Insert Code Repository Snippet"
        } else {
            "Code Repository Editor"
        };
        let title = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(unit(8.))
            .flex_none()
            .child(
                div()
                    .blue_text(TextRole::Title2)
                    .font_weight(FontWeight::BOLD)
                    .child(crate::style::measured(title_text)),
            )
            .child(
                Button::new("code-repository-close")
                    .ghost()
                    .icon(Icon::new(IconName::X).size(unit(16.)))
                    .accessibility_label("Close Code Repository")
                    .disabled(self.publication_pending())
                    .on_click(cx.listener(|editor, _, window, cx| editor.dismiss(window, cx))),
            );
        let content = self.root.as_ref().map_or_else(
            || {
                let message = self
                    .progress()
                    .or(self.error.as_deref())
                    .unwrap_or("The Code Repository is unavailable.");
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(palette::MUTED))
                    .child(message.to_owned())
            },
            |root| {
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap(unit(12.))
                    .child(
                        div()
                            .w(relative(0.37))
                            .flex_none()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .gap(unit(8.))
                            .p(unit(8.))
                            .rounded(unit(4.))
                            .border_1()
                            .border_color(rgb(palette::SURFACE_EDGE))
                            .bg(rgb(palette::SURFACE))
                            .child(
                                div()
                                    .blue_text(TextRole::Callout)
                                    .text_color(rgb(palette::MUTED))
                                    .child(if choosing {
                                        "Select a snippet to preview."
                                    } else {
                                        "Right-click for actions. Double-click to rename."
                                    }),
                            )
                            .child(
                                div()
                                    .id("code-repository-tree")
                                    .min_h_0()
                                    .flex_1()
                                    .overflow_y_scroll()
                                    .rounded(unit(4.))
                                    .p(unit(4.))
                                    .bg(rgb(palette::LIST_BACKGROUND))
                                    .children(self.rows(root, 0, cx)),
                            ),
                    )
                    .child(self.detail(cx))
            },
        );
        let transfer = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(unit(8.))
            .when(!choosing && self.baseline.is_some(), |bar| {
                bar.child(
                    Button::new("code-repository-import")
                        .debug_selector(|| "code-repository-import".into())
                        .blue_label("Import…")
                        .disabled(!self.can_import(cx))
                        .on_click(cx.listener(|editor, _, window, cx| editor.import(window, cx))),
                )
            })
            .when(!choosing && self.root.is_some(), |bar| {
                bar.child(
                    Button::new("code-repository-export")
                        .debug_selector(|| "code-repository-export".into())
                        .blue_label("Export…")
                        .tooltip("Export the saved Code Repository")
                        .disabled(!self.can_export())
                        .on_click(cx.listener(|editor, _, window, cx| editor.export(window, cx))),
                )
            })
            .when(self.root.is_none() && !self.pending, |bar| {
                bar.child(
                    Button::new("code-repository-retry")
                        .debug_selector(|| "code-repository-retry".into())
                        .blue_label("Retry")
                        .on_click(cx.listener(move |editor, _, window, cx| {
                            editor.load(
                                if choosing { Load::Refresh } else { Load::Retry },
                                window,
                                cx,
                            )
                        })),
                )
            });
        let commands = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(unit(8.))
            .when(!choosing && self.changed(cx), |bar| {
                bar.child(
                    div()
                        .text_color(rgb(palette::MUTED))
                        .child("Unsaved changes"),
                )
            })
            .child(
                Button::new("code-repository-cancel")
                    .blue_label("Cancel")
                    .disabled(self.publication_pending())
                    .on_click(cx.listener(|editor, _, window, cx| editor.dismiss(window, cx))),
            )
            .when_else(
                choosing,
                |bar| {
                    bar.child(
                        Button::new("code-repository-insert")
                            .debug_selector(|| "code-repository-insert".into())
                            .primary()
                            .blue_label("Insert")
                            .disabled(self.pending || self.selected_snippet().is_none())
                            .on_click(cx.listener(|editor, _, window, cx| {
                                editor.insert_snippet(window, cx)
                            })),
                    )
                },
                |bar| {
                    bar.child(
                        Button::new("code-repository-save")
                            .debug_selector(|| "code-repository-save".into())
                            .blue_label(if self.saving() { "Saving…" } else { "Save" })
                            .primary()
                            .disabled(
                                self.pending
                                    || self.recovery.is_some()
                                    || self.composing(cx)
                                    || !self.changed(cx),
                            )
                            .on_click(cx.listener(|editor, _, window, cx| editor.save(window, cx))),
                    )
                },
            );
        let footer = div()
            .flex()
            .flex_wrap()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(unit(8.))
            .child(transfer)
            .child(commands);
        div()
            .id("code-repository-editor")
            .debug_selector(|| "code-repository-editor".into())
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .gap(unit(12.))
            .p(unit(16.))
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::EMPHASIS))
            .child(title)
            .when_some(self.recovery.as_ref(), |view, recovery| {
                view.child(self.recovery_banner(recovery, cx))
            })
            .child(content)
            .when_some(
                self.error.as_ref().filter(|_| self.root.is_some()),
                |view, error| {
                    view.child(div().text_color(rgb(palette::DANGER)).child(error.clone()))
                },
            )
            .when_some(
                self.progress()
                    .filter(|_| self.root.is_some())
                    .or(self.notice.as_deref()),
                |view, message| {
                    view.child(
                        div()
                            .id("code-repository-status")
                            .role(accesskit::Role::Status)
                            .text_color(rgb(palette::MUTED))
                            .child(message.to_owned()),
                    )
                },
            )
            .child(footer)
            .into_any_element()
    }
}

impl Editor {
    fn recovery_banner(&self, recovery: &Recovery, cx: &Context<Self>) -> Stateful<Div> {
        let saved = matches!(recovery, Recovery::Saved(_));
        let enabled = !self.pending && !self.composing(cx);
        div()
            .id("code-repository-conflict")
            .role(accesskit::Role::Alert)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(unit(8.))
            .text_color(rgb(palette::WARNING))
            .child(if saved {
                "Your draft is still open. Use Saved Tree discards it."
            } else {
                "The repository changed. Reload to see the latest saved revision."
            })
            .child(
                Button::new("code-repository-reload")
                    .debug_selector(|| "code-repository-reload".into())
                    .blue_label("Reload Saved Tree")
                    .disabled(!enabled)
                    .on_click(
                        cx.listener(|editor, _, window, cx| editor.load(Load::Refresh, window, cx)),
                    ),
            )
            .when(saved, |bar| {
                bar.child(
                    Button::new("code-repository-use-saved")
                        .debug_selector(|| "code-repository-use-saved".into())
                        .blue_label("Use Saved Tree…")
                        .disabled(!enabled)
                        .on_click(
                            cx.listener(|editor, _, window, cx| editor.use_saved(window, cx)),
                        ),
                )
            })
    }

    fn detail(&self, cx: &Context<Self>) -> Div {
        let choosing = self.insertion.is_some();
        let selected = self
            .root
            .as_ref()
            .and_then(|root| root.find(&self.selected));
        div()
            .min_w_0()
            .min_h_0()
            .flex_1()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(unit(8.))
            .rounded(unit(4.))
            .border_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(EDITOR_SURFACE))
            .when_some(self.name.as_ref(), |view, name| {
                view.child(
                    div().flex_none().px(unit(8.)).pt(unit(8.)).child(
                        Textarea::new(name)
                            .aria_label("Repository item name")
                            .readonly(self.pending)
                            .blue_text(TextRole::Body),
                    ),
                )
            })
            .when_some(self.code.as_ref().zip(selected), |view, (code, node)| {
                view.when(self.name.is_none(), |view| {
                    view.child(
                        div()
                            .truncate()
                            .flex_none()
                            .px(unit(8.))
                            .pt(unit(8.))
                            .blue_text(TextRole::Callout)
                            .text_color(rgb(palette::MUTED))
                            .child(node.name.clone()),
                    )
                })
                .child(
                    div().flex_1().min_h_0().overflow_hidden().child(
                        CodeInput::new(code)
                            .aria_label("Repository snippet code")
                            .readonly(choosing || self.pending)
                            .appearance(false)
                            .bordered(false)
                            .h(relative(1.))
                            .blue_text(TextRole::Body)
                            .bg(rgb(palette::CODE_BACKGROUND)),
                    ),
                )
            })
            .when(self.code.is_none() && self.name.is_none(), |view| {
                view.child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(rgb(palette::MUTED))
                        .child(if choosing {
                            "No snippet selected."
                        } else {
                            "Select a snippet to edit its code."
                        }),
                )
            })
            .when(!self.pending && self.name.is_some(), |view| {
                view.child(
                    div().flex_none().px(unit(8.)).pb(unit(8.)).child(
                        Button::new("code-repository-apply-name")
                            .blue_label("Apply Name")
                            .on_click(cx.listener(|editor, _, _, cx| {
                                if editor.settle(cx) {
                                    editor.name = None;
                                    editor.error = None;
                                    cx.notify();
                                }
                            })),
                    ),
                )
            })
    }

    fn rows(&self, node: &Node, depth: usize, cx: &Context<Self>) -> Vec<AnyElement> {
        let id = node.id.clone();
        let click_id = id.clone();
        let owner = cx.weak_entity();
        let group = !matches!(node.content, Content::Snippet(_));
        let open = !self.collapsed.contains(&id);
        let selected = self.selected == id;
        let generation = self.generation;
        let icon = match (group, open) {
            (true, true) => IconName::FolderOpen,
            (true, false) => IconName::Folder,
            _ => IconName::File,
        };
        let selector = SharedString::from(format!("code-repository-row-{id}"));
        let row = div()
            .id(selector.clone())
            .debug_selector(move || selector.to_string())
            .h(unit(20.))
            .px(unit(3.))
            .pl(unit(3. + depth as f32 * 12.))
            .flex()
            .items_center()
            .gap(unit(6.))
            .cursor_pointer()
            .when(selected, |row| row.bg(rgba(palette::SELECTION)))
            .when(!selected, |row| {
                row.hover(|style| style.bg(rgb(palette::SIDEBAR)))
            })
            .child(div().w(unit(12.)).flex_none().when(group, |row| {
                row.child(
                    Icon::new(if open {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .size(unit(12.)),
                )
            }))
            .child(Icon::new(icon).size(unit(14.)).text_color(rgb(if group {
                palette::WARNING
            } else {
                palette::PRIMARY
            })))
            .child(div().truncate().child(node.name.clone()))
            .when(id == ROOT_ID, |row| {
                row.child(
                    div()
                        .ml_auto()
                        .text_color(rgb(palette::MUTED))
                        .child("root"),
                )
            })
            .on_click(cx.listener(move |editor, event: &ClickEvent, window, cx| {
                if editor.generation == generation {
                    editor.click_row(click_id.clone(), event.click_count() == 2, window, cx);
                }
            }));
        let row = if self.insertion.is_some() {
            row.into_any_element()
        } else {
            row.context_menu(move |menu, window, cx| {
                let mut menu = crate::menus::bounded_popup(menu, window);
                let Some(editor) = owner.upgrade() else {
                    return menu;
                };
                let Some(root) = editor.read(cx).root.as_ref() else {
                    return menu;
                };
                if editor.read(cx).pending
                    || editor.read(cx).generation != generation
                    || root.find(&id).is_none()
                {
                    return menu;
                }
                let item = |label, action| action_item(&owner, &id, generation, label, action);
                if group {
                    menu = menu
                        .item(item("Add Group", Action::AddGroup))
                        .item(item("Add Code Snippet", Action::AddSnippet));
                } else {
                    menu = menu.item(item("Copy Code", Action::CopyCode));
                }
                if let Some((parent, index)) = parent_of(root, &id) {
                    menu = menu
                        .separator()
                        .item(item("Rename", Action::Rename))
                        .item(item("Move Up", Action::Step(-1)).disabled(index == 0))
                        .item(
                            item("Move Down", Action::Step(1))
                                .disabled(index + 1 == parent.children().len()),
                        );
                    let mut destinations = Vec::new();
                    folders(root, root, &id, String::new(), &mut destinations);
                    if !destinations.is_empty() {
                        let submenu = PopupMenu::build(window, cx, |menu, window, _| {
                            let menu = crate::menus::bounded_popup(menu, window);
                            destinations
                                .into_iter()
                                .fold(menu, |menu, (label, destination)| {
                                    menu.item(action_item(
                                        &owner,
                                        &id,
                                        generation,
                                        label,
                                        Action::Move(destination),
                                    ))
                                })
                        });
                        menu = menu.item(PopupMenuItem::submenu("Move to Group", submenu));
                    }
                    menu = menu.item(item("Remove", Action::Remove));
                }
                menu
            })
            .into_any_element()
        };
        let mut items = vec![row];
        if open {
            items.extend(
                node.children()
                    .iter()
                    .flat_map(|child| self.rows(child, depth + 1, cx)),
            );
        }
        items
    }
}

fn action_item(
    owner: &WeakEntity<Editor>,
    id: &str,
    generation: u64,
    label: impl Into<SharedString>,
    action: Action,
) -> PopupMenuItem {
    let owner = owner.clone();
    let id = id.to_owned();
    crate::style::popup::item(label.into()).on_click(move |_, window, cx| {
        let _ = owner.update(cx, |editor, cx| {
            if editor.generation == generation {
                editor.action(&id, action.clone(), window, cx);
            }
        });
    })
}

fn folders(
    root: &Node,
    node: &Node,
    moving: &str,
    parent_label: String,
    result: &mut Vec<(String, String)>,
) {
    if node.id == moving || matches!(node.content, Content::Snippet(_)) {
        return;
    }
    let label = if parent_label.is_empty() {
        node.name.clone()
    } else {
        format!("{parent_label} / {}", node.name)
    };
    if can_move(root, moving, &node.id) {
        result.push((label.clone(), node.id.clone()));
    }
    for child in node.children() {
        folders(root, child, moving, label.clone(), result);
    }
}
