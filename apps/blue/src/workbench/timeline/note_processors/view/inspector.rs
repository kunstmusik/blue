use super::*;
use gpui_kit::component::menu::{ContextMenuExt, PopupMenu};

// A popup can outlive the frame which supplied its selected row.
#[derive(Clone, Copy)]
pub(super) struct MenuTarget {
    revision: u32,
    selected: Option<usize>,
}

impl MenuTarget {
    pub(super) fn capture(draft: &Draft) -> Self {
        Self {
            revision: draft.scope.revision,
            selected: draft.selected,
        }
    }

    pub(super) fn matches(self, draft: &Draft) -> bool {
        draft.inline.is_none()
            || (draft.scope.revision == self.revision
                && draft.selected == self.selected
                && !draft.inline_pending())
    }
}

impl Action {
    pub(super) fn disabled(self, draft: &Draft, cx: &App) -> bool {
        draft.inline_pending()
            || match self {
                Self::Remove | Self::Copy | Self::Cut => draft.selected.is_none(),
                Self::Up => !draft.selected.is_some_and(|index| index > 0),
                Self::Down => !draft
                    .selected
                    .is_some_and(|index| index + 1 < draft.rows.len()),
                Self::Paste => cx.try_global::<Clipboard>().is_none(),
                Self::Clear | Self::Preset => draft.rows.is_empty(),
            }
    }
}

impl Draft {
    pub(super) fn inline_controls(&self, add: impl IntoElement, cx: &Context<Self>) -> Div {
        let target = MenuTarget::capture(self);
        let control = |action: Action, mark: ActionIcon, label: &'static str| {
            compact_action(format!("inline-{}", action.id()))
                .child(action_icon(mark))
                .debug_selector(move || format!("inline-{}", action.id()))
                .w(unit(26.))
                .px_0()
                .accessibility_label(label)
                .tooltip(label)
                .disabled(action.disabled(self, cx))
                .on_click(cx.listener(move |draft, _, window, cx| {
                    if target.matches(draft) {
                        draft.action(action, window, cx)
                    }
                }))
        };
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .gap(unit(4.))
            .child(control(
                Action::Up,
                ActionIcon::ArrowUp,
                "Move processor up",
            ))
            .child(control(
                Action::Down,
                ActionIcon::ArrowDown,
                "Move processor down",
            ))
            .child(add)
            .child(control(
                Action::Remove,
                ActionIcon::Minus,
                "Remove processor",
            ))
    }

    pub(super) fn inline_list(
        &self,
        list: Stateful<Div>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let owner = cx.weak_entity();
        list.debug_selector(|| "inline-processor-list".into())
            .track_focus(&self.save_focus)
            .track_scroll(&self.list_scroll)
            .tab_index(0)
            .aria_label("Note Processors")
            .focus(|style| style.border_color(rgb(palette::FOCUS)))
            .on_click(cx.listener(|draft, _, window, cx| draft.save_focus.focus(window, cx)))
            .on_key_down(cx.listener(|draft, event: &KeyDownEvent, window, cx| {
                if !draft.current(window, cx) || draft.inline_pending() || draft.rows.is_empty() {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "up" => {
                        draft.selected =
                            Some(draft.selected.unwrap_or(draft.rows.len()).saturating_sub(1))
                    }
                    "down" => {
                        draft.selected = Some(
                            draft
                                .selected
                                .map_or(0, |i| (i + 1).min(draft.rows.len() - 1)),
                        )
                    }
                    _ => return,
                }
                if let Some(index) = draft.selected {
                    draft.list_scroll.scroll_to_item(index);
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .context_menu(move |menu, window, cx| {
                let menu = crate::menus::bounded_popup(menu, window);
                let Some(entity) = owner.upgrade() else {
                    return menu;
                };
                let draft = entity.read(cx);
                if !draft.current(window, cx) || draft.busy(cx) {
                    return menu;
                }
                let target = MenuTarget::capture(draft);
                let item = |action: Action| {
                    let owner = owner.clone();
                    crate::style::popup::identified(
                        action.label(),
                        format!("inline-{}", action.id()),
                    )
                    .disabled(action.disabled(draft, cx))
                    .on_click(move |_, window, cx| {
                        _ = owner.update(cx, |draft, cx| {
                            if target.matches(draft) {
                                draft.action(action, window, cx)
                            }
                        });
                    })
                };
                let menu = [Action::Copy, Action::Cut, Action::Paste, Action::Clear]
                    .into_iter()
                    .fold(menu, |menu, action| menu.item(item(action)));
                let save = item(Action::Preset);
                let menu = if draft.presets.is_empty() || draft.inline_pending() {
                    menu.item(crate::style::popup::item("Import").disabled(true))
                } else {
                    let owner = owner.clone();
                    menu.submenu("Import", window, cx, move |menu, window, cx| {
                        import_menu(menu, window, cx, &owner, target)
                    })
                };
                menu.item(save)
            })
    }

    pub(super) fn inline_action(
        &mut self,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if action.disabled(self, cx) {
            return;
        }
        let mut values: Vec<_> = self.rows.iter().map(|row| row.original.clone()).collect();
        let mut selected = self.selected;
        let mut cut = None;
        match action {
            Action::Clear => {
                values.clear();
                selected = None
            }
            Action::Paste => {
                let Some(paste) = cx.try_global::<Clipboard>() else {
                    return;
                };
                let index = selected.map_or(values.len(), |i| i + 1);
                values.insert(index, paste.0.clone());
                selected = Some(index)
            }
            Action::Up | Action::Down => {
                let Some(index) = selected else { return };
                let other = if matches!(action, Action::Up) {
                    index - 1
                } else {
                    index + 1
                };
                values.swap(index, other);
                selected = Some(other)
            }
            Action::Remove | Action::Cut => {
                let Some(index) = selected.take() else { return };
                let removed = values.remove(index);
                if matches!(action, Action::Cut) {
                    cut = Some(removed)
                }
            }
            Action::Copy | Action::Preset => return,
        }
        if self.replace_inline(values, selected, window, cx)
            && let Some(cut) = cut
        {
            cx.set_global(Clipboard(cut))
        }
    }
}

pub(super) fn import_menu(
    menu: PopupMenu,
    window: &Window,
    cx: &App,
    owner: &WeakEntity<Draft>,
    target: MenuTarget,
) -> PopupMenu {
    let menu = processor_menu(menu, window);
    let Some(entity) = owner.upgrade() else {
        return menu;
    };
    entity.read(cx).presets.iter().fold(menu, |menu, preset| {
        let owner = owner.clone();
        let name = preset.name.clone();
        menu.item(
            crate::style::popup::identified(name.clone(), format!("processors-import-{name}"))
                .on_click(move |_, window, cx| {
                    _ = owner.update(cx, |draft, cx| {
                        if target.matches(draft)
                            && let Some(preset) =
                                draft.presets.iter().find(|preset| preset.name == name)
                        {
                            draft.append(preset.processors.clone(), window, cx)
                        }
                    });
                }),
        )
    })
}
