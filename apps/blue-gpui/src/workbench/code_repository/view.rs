use super::{
    tree::{Action, can_move, parent_of},
    *,
};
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
                    .text_size(unit(17.))
                    .font_weight(FontWeight::BOLD)
                    .child(title_text),
            )
            .child(
                Button::new("code-repository-close")
                    .ghost()
                    .icon(Icon::new(IconName::X).size(unit(16.)))
                    .accessibility_label("Close Code Repository")
                    .disabled(self.pending && self.root.is_some())
                    .on_click(cx.listener(|editor, _, window, cx| editor.dismiss(window, cx))),
            );
        let content = self.root.as_ref().map_or_else(
            || {
                let message = self
                    .error
                    .as_deref()
                    .unwrap_or("Loading the Code Repository…");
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
                                    .text_size(unit(12.))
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
        let footer = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap(unit(8.))
            .when(self.root.is_none() && !self.pending, |bar| {
                bar.child(
                    Button::new("code-repository-retry")
                        .label("Retry")
                        .on_click(cx.listener(|editor, _, window, cx| editor.load(window, cx))),
                )
            })
            .child(
                Button::new("code-repository-cancel")
                    .label("Cancel")
                    .disabled(self.pending && self.root.is_some())
                    .on_click(cx.listener(|editor, _, window, cx| editor.dismiss(window, cx))),
            )
            .when_else(
                choosing,
                |bar| {
                    bar.child(
                        Button::new("code-repository-insert")
                            .debug_selector(|| "code-repository-insert".into())
                            .primary()
                            .label("Insert")
                            .disabled(self.pending || self.selected_snippet().is_none())
                            .on_click(cx.listener(|editor, _, window, cx| {
                                editor.insert_snippet(window, cx)
                            })),
                    )
                },
                |bar| {
                    bar.child(
                        Button::new("code-repository-save")
                            .label(if self.pending && self.root.is_some() {
                                "Saving…"
                            } else {
                                "Save"
                            })
                            .primary()
                            .disabled(self.pending || self.composing(cx) || !self.changed(cx))
                            .on_click(cx.listener(|editor, _, window, cx| editor.save(window, cx))),
                    )
                },
            );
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
            .text_size(unit(13.))
            .text_color(rgb(palette::EMPHASIS))
            .child(title)
            .child(content)
            .when_some(
                self.error.as_ref().filter(|_| self.root.is_some()),
                |view, error| {
                    view.child(div().text_color(rgb(palette::DANGER)).child(error.clone()))
                },
            )
            .child(footer)
    }
}

impl Editor {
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
                            .text_size(unit(13.)),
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
                            .text_size(unit(12.))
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
                            .text_size(unit(13.))
                            .line_height(unit(18.))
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
                            .label("Apply Name")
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
                editor.click_row(click_id.clone(), event.click_count() == 2, window, cx);
            }));
        let row = if self.insertion.is_some() {
            row.into_any_element()
        } else {
            row.context_menu(move |mut menu, window, cx| {
                let Some(editor) = owner.upgrade() else {
                    return menu;
                };
                let Some(root) = editor.read(cx).root.as_ref() else {
                    return menu;
                };
                if editor.read(cx).pending || root.find(&id).is_none() {
                    return menu;
                }
                let item = |label, action| action_item(&owner, &id, label, action);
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
                        let submenu = PopupMenu::build(window, cx, |menu, _, _| {
                            destinations
                                .into_iter()
                                .fold(menu, |menu, (label, destination)| {
                                    menu.item(action_item(
                                        &owner,
                                        &id,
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
    label: impl Into<SharedString>,
    action: Action,
) -> PopupMenuItem {
    let owner = owner.clone();
    let id = id.to_owned();
    PopupMenuItem::new(label.into()).on_click(move |_, window, cx| {
        let _ = owner.update(cx, |editor, cx| {
            editor.action(&id, action.clone(), window, cx)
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
