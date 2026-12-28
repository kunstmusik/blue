//! Callbacks carry the document, revision and presentation that supplied the
//! target. A native prompt can outlive its frame, so release the project's
//! prompt lock before looking up the originating window again.
use super::{Chain, MixerPanel, clipboard::Action};
use crate::workbench::library_transfer::Transfer as LibraryTransfer;
use blue_data::project::{
    MixerChannelKind, MixerEdit, MixerEntry, MixerEntryKind, MixerPatch, ProjectOperation,
};
use gpui_kit::{
    component::menu::{ContextMenuExt, PopupMenuItem},
    prelude::FluentBuilder,
    *,
};

#[derive(Clone, PartialEq)]
pub(in crate::workbench) struct Scope {
    stamp: super::Stamp,
    window: AnyWindowHandle,
    root: EntityId,
    presentation: u64,
    row_epoch: u64,
}

impl Scope {
    // GPUI keeps an initiating press under the element ID even when listeners
    // are replaced. Never carry that press into a newer presentation or edit.
    pub(super) fn row_id(&self, id: &str) -> SharedString {
        let epoch = self.row_epoch;
        format!(
            "{}:{}:{}:{epoch}:{id}",
            self.stamp.document, self.stamp.revision, self.presentation
        )
        .into()
    }

    pub(super) fn row_current(&self, panel: &MixerPanel, window: &Window, cx: &App) -> bool {
        self.row_epoch == panel.row_epoch && self.current(panel, window, cx)
    }

    pub(super) fn same_document(&self, other: &Self) -> bool {
        self.stamp.document == other.stamp.document
    }

    pub(super) fn same_stamp(&self, stamp: &super::Stamp) -> bool {
        &self.stamp == stamp
    }

    pub(super) fn new(panel: &MixerPanel, window: &Window, cx: &App) -> Option<Self> {
        Some(Self {
            stamp: panel.state.as_ref()?.stamp.clone(),
            window: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
            presentation: panel.presentation,
            row_epoch: panel.row_epoch,
        })
    }

    pub(super) fn live(&self, panel: &MixerPanel, host: AnyWindowHandle, cx: &App) -> bool {
        panel.presentation == self.presentation
            && host == self.window
            && panel.stamp(cx).as_ref() == Some(&self.stamp)
    }

    pub(super) fn current(&self, panel: &MixerPanel, window: &Window, cx: &App) -> bool {
        self.matches_host(panel, window, cx) && panel.owns_panel(window, cx)
    }

    pub(super) fn matches_host(&self, panel: &MixerPanel, window: &Window, cx: &App) -> bool {
        panel.presentation == self.presentation
            && self.window == window.window_handle()
            && crate::window_content_id(window, cx) == Some(self.root)
            && panel.stamp(cx).as_ref() == Some(&self.stamp)
    }

    pub(super) fn advance_after_draft(&mut self, stamp: super::Stamp) -> Option<()> {
        if stamp.document != self.stamp.document
            || (stamp.revision != self.stamp.revision
                && self.stamp.revision.checked_add(1) != Some(stamp.revision))
        {
            return None;
        }
        self.stamp = stamp;
        Some(())
    }

    pub(super) fn operation(&self, op: MixerEdit) -> ProjectOperation {
        ProjectOperation::Mixer(MixerPatch {
            document: self.stamp.document.clone(),
            revision: self.stamp.revision,
            op,
        })
    }
}

enum MenuCommand {
    Add,
    AddSend,
    MoveEntry,
    EditSend,
    Open(super::EffectView),
    Edit(MixerEdit),
    Transfer(Action),
    PasteLibrary(LibraryTransfer),
    PasteLibraryBefore(LibraryTransfer),
}

#[derive(Clone, Copy)]
enum Choice {
    Up,
    Down,
    Toggle,
    OtherTap,
    Remove,
}

impl Choice {
    fn edit(
        self,
        id: &str,
        chain: Chain,
        entries: &[MixerEntry],
        index: usize,
        other_len: usize,
    ) -> Option<MixerEdit> {
        let target = id.to_owned();
        let tap = chain.tap;
        match self {
            Self::Up if index > 0 => Some(MixerEdit::MoveEntry {
                target,
                tap,
                index: index - 1,
            }),
            // MoveEntry expects the slot before removal, hence the +2.
            Self::Down if index + 1 < entries.len() => Some(MixerEdit::MoveEntry {
                target,
                tap,
                index: index + 2,
            }),
            Self::Toggle => Some(MixerEdit::SetEntryEnabled {
                target,
                enabled: !entries[index].enabled,
            }),
            Self::OtherTap => Some(MixerEdit::MoveEntry {
                target,
                tap: chain.other().tap,
                index: other_len,
            }),
            Self::Remove => Some(MixerEdit::RemoveEntry { target }),
            _ => None,
        }
    }
}

impl MixerPanel {
    pub(super) fn publish(
        &self,
        scope: &Scope,
        op: MixerEdit,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if scope.current(self, window, cx) && !self.project.read(cx).prompt_active() {
            cx.emit(super::Request::new(self, scope, op, None));
        }
    }

    pub(super) fn request_interface(
        &self,
        target: &str,
        scope: &Scope,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.request(target, scope, super::EffectView::Interface, window, cx);
    }

    fn request(
        &self,
        target: &str,
        scope: &Scope,
        view: super::EffectView,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if scope.current(self, window, cx) && !self.project.read(cx).prompt_active() {
            cx.emit(super::OpenEffect {
                view,
                scope: scope.clone(),
                input: self.draft_id(),
                target: target.to_owned(),
            });
        }
    }

    pub(super) fn entry_menu(
        row: Stateful<Div>,
        chain: Chain,
        id: Option<String>,
        scope: Scope,
        view: WeakEntity<Self>,
    ) -> impl IntoElement + use<> {
        row.context_menu(move |menu, window, cx| {
            let menu = crate::menus::bounded_popup(menu, window);
            let Some(entity) = view.upgrade() else {
                return menu;
            };
            entity.update(cx, |panel, cx| {
                if !scope.current(panel, window, cx) || panel.project.read(cx).prompt_active() {
                    return menu;
                }
                // Right-clicking list space retains the anchor in that list.
                // A left click still clears selection, as in ChannelStrip.
                let row_menu = id.is_some();
                let id = id
                    .clone()
                    .or_else(|| panel.selected_in(chain).map(|entry| entry.id.clone()));
                panel.select(chain, id.as_deref(), window, cx);
                let Some(state) = &panel.state else {
                    return menu;
                };
                let entries = chain.entries(&state.mixer);
                let selected = id
                    .as_ref()
                    .and_then(|id| entries.iter().position(|e| e.id == *id));
                let entry = selected.map(|index| &entries[index]);
                let effect = entry.is_some_and(|e| e.kind == MixerEntryKind::Effect);
                let send = entry.is_some_and(|e| e.kind == MixerEntryKind::Send);
                let channel = &state.mixer.channels[chain.channel];
                let can_send = channel.kind != MixerChannelKind::Master;
                let other_len = chain.other().entries(&state.mixer).len();
                let edit = |choice: Choice| {
                    choice
                        .edit(id.as_deref()?, chain, entries, selected?, other_len)
                        .map(MenuCommand::Edit)
                };
                let item = |selector: &'static str, label: &str, command: Option<MenuCommand>| {
                    let panel = view.clone();
                    let scope = scope.clone();
                    let id = id.clone();
                    let text = label.to_owned();
                    let disabled = command.is_none();
                    PopupMenuItem::element(move |_, _| {
                        use crate::style::{BlueTypography, TextRole, measured, unit};
                        let row = crate::style::popup::label(text.clone())
                            .when(selector == "mixer-paste-before", |row| {
                                let shortcut = if cfg!(target_os = "macos") {
                                    "Cmd+Shift+V"
                                } else {
                                    "Ctrl+Shift+V"
                                };
                                row.gap(unit(12.)).child(
                                    div()
                                        .flex_none()
                                        .blue_text(TextRole::Callout)
                                        .child(measured(shortcut)),
                                )
                            })
                            .debug_selector(move || selector.into());
                        if disabled {
                            row.text_color(rgba(crate::style::palette::MENU_DISABLED))
                        } else {
                            row
                        }
                    })
                    .accessibility_label(label.to_owned())
                    .disabled(disabled)
                    .on_click(move |_, window, cx| {
                        let Some(command) = &command else { return };
                        _ = panel.update(cx, |p, cx| {
                            if !scope.current(p, window, cx)
                                || p.selected_in(chain).map(|e| &e.id) != id.as_ref()
                            {
                                return;
                            }
                            match command {
                                MenuCommand::Add => p.new_effect(chain, &scope, window, cx),
                                MenuCommand::AddSend => p.open_add_send(&scope, chain, window, cx),
                                MenuCommand::MoveEntry => {
                                    if let Some(target) = &id {
                                        p.open_move_entry(&scope, chain, target, window, cx);
                                    }
                                }
                                MenuCommand::EditSend => {
                                    if let Some(target) = &id {
                                        p.open_send_editor(&scope, chain, target, window, cx);
                                    }
                                }
                                MenuCommand::Open(action) => {
                                    if let Some(target) = &id {
                                        p.request(target, &scope, *action, window, cx);
                                    }
                                }
                                MenuCommand::Edit(op) => {
                                    p.choose(&scope, chain, op.clone(), window, cx)
                                }
                                MenuCommand::Transfer(action) => {
                                    p.transfer_local(chain, &scope, *action, window, cx)
                                }
                                MenuCommand::PasteLibraryBefore(value) => p
                                    .paste_library_before_selection(
                                        chain,
                                        &scope,
                                        value.clone(),
                                        window,
                                        cx,
                                    ),
                                MenuCommand::PasteLibrary(value) => p.paste_library_clipboard(
                                    chain,
                                    &scope,
                                    value.clone(),
                                    window,
                                    cx,
                                ),
                            }
                        });
                    })
                };
                let kind = if effect { "Effect" } else { "Send" };
                let enabled = if entry.is_some_and(|e| e.enabled) {
                    "Disable"
                } else {
                    "Enable"
                };
                let mut menu = menu
                    .min_w(window.rem_size() * 11.)
                    .item(item(
                        "mixer-add-effect",
                        "Add New Effect",
                        Some(MenuCommand::Add),
                    ))
                    .item(item(
                        "mixer-add-send",
                        "Add Send",
                        can_send.then_some(MenuCommand::AddSend),
                    ))
                    .separator()
                    .item(item("mixer-push-up", "Push Up", edit(Choice::Up)))
                    .item(item("mixer-push-down", "Push Down", edit(Choice::Down)));
                if send || effect {
                    menu = menu.item(item(
                        if send {
                            "mixer-move-send"
                        } else {
                            "mixer-move-effect"
                        },
                        if send {
                            "Move Send…"
                        } else {
                            "Move Effect…"
                        },
                        Some(MenuCommand::MoveEntry),
                    ));
                }
                menu = menu
                    .separator()
                    .item(item(
                        if send {
                            "mixer-open-send"
                        } else {
                            "mixer-open-effect"
                        },
                        if effect {
                            "Open Editor for Effect"
                        } else if send {
                            "Open Editor for Send"
                        } else {
                            "Open Editor"
                        },
                        if send {
                            Some(MenuCommand::EditSend)
                        } else {
                            effect.then_some(MenuCommand::Open(super::EffectView::Interface))
                        },
                    ))
                    .item(item(
                        "mixer-edit-effect",
                        "Edit Effect Definition",
                        effect.then_some(MenuCommand::Open(super::EffectView::Definition)),
                    ))
                    .item(item(
                        "mixer-toggle-entry",
                        &format!("{enabled} {kind}"),
                        edit(Choice::Toggle),
                    ));
                if effect {
                    menu = menu.item(item(
                        "mixer-move-to-other-tap",
                        &format!("Move to {}", chain.other().label()),
                        edit(Choice::OtherTap),
                    ));
                }
                let transfer = |action| {
                    (effect
                        || (send && action != Action::Cut && (can_send || action == Action::Copy)))
                        .then_some(MenuCommand::Transfer(action))
                };
                let paste = panel.can_paste(channel, cx).then(|| {
                    panel.library_clipboard(cx).map_or(
                        MenuCommand::Transfer(Action::Paste),
                        MenuCommand::PasteLibrary,
                    )
                });
                let before = match &paste {
                    Some(MenuCommand::PasteLibrary(value)) if entry.is_some() => {
                        Some(MenuCommand::PasteLibraryBefore(value.clone()))
                    }
                    _ => None,
                };
                menu = menu
                    .separator()
                    .item(item(
                        "mixer-duplicate",
                        "Duplicate",
                        transfer(Action::Duplicate),
                    ))
                    .separator()
                    .item(item("mixer-cut", "Cut", transfer(Action::Cut)))
                    .item(item("mixer-copy", "Copy", transfer(Action::Copy)))
                    .item(item("mixer-paste", "Paste", paste));
                if row_menu {
                    menu = menu.item(item(
                        "mixer-paste-before",
                        "Paste Library Effect Before",
                        before,
                    ));
                }
                menu.separator()
                    .item(item("mixer-remove", "Remove", edit(Choice::Remove)))
            })
        })
    }

    pub(super) fn chain_commands(
        &self,
        list: Stateful<Div>,
        chain: Chain,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        use gpui_kit::component::input;
        let action = |action| {
            let scope = scope.clone();
            move |panel: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                if scope.current(panel, window, cx)
                    && panel.chain_state(chain).focus.is_focused(window)
                {
                    if panel.active_row_move.upgrade().is_none() {
                        panel.transfer(chain, &scope, action, window, cx);
                    }
                } else {
                    cx.propagate();
                }
            }
        };
        let copy = action(Action::Copy);
        let cut = action(Action::Cut);
        let paste = action(Action::Paste);
        let list = list
            .on_action(cx.listener(move |p, _: &input::Copy, w, cx| copy(p, w, cx)))
            .on_action(cx.listener(move |p, _: &input::Cut, w, cx| cut(p, w, cx)))
            .on_action(cx.listener(move |p, _: &input::Paste, w, cx| paste(p, w, cx)));
        self.effect_library_drop(list, chain, None, scope, cx)
    }

    pub(super) fn chain_key(
        &mut self,
        chain: Chain,
        scope: &Scope,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The focused list stays focused during a pointer move. A second
        // command here could publish an edit even if the drag is cancelled.
        if self.active_row_move.upgrade().is_some()
            || !scope.current(self, window, cx)
            || !self.chain_state(chain).focus.is_focused(window)
        {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        if (modifiers.platform || modifiers.control)
            && modifiers.shift
            && !modifiers.alt
            && event.keystroke.key == "v"
        {
            if !event.is_held
                && let Some(value) = self.library_clipboard(cx)
            {
                self.paste_library_before_selection(chain, scope, value, window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if (modifiers.platform || modifiers.control) && !modifiers.shift && !modifiers.alt {
            let action = match event.keystroke.key.as_str() {
                "c" => Action::Copy,
                "x" => Action::Cut,
                "v" => Action::Paste,
                "d" => Action::Duplicate,
                _ => return,
            };
            self.transfer(chain, scope, action, window, cx);
            cx.stop_propagation();
            return;
        }
        if modifiers.platform
            || modifiers.control
            || modifiers.shift
            || self.project.read(cx).prompt_active()
        {
            return;
        }
        let snapshot = &self.state.as_ref().unwrap().mixer;
        let entries = chain.entries(snapshot);
        let index = entries
            .iter()
            .position(|entry| Some(entry.id.as_str()) == self.selected.as_deref());
        let key = event.keystroke.key.as_str();
        if ((key == "insert" && !modifiers.alt) || (key == "enter" && modifiers.alt))
            && snapshot.channels[chain.channel].kind != MixerChannelKind::Master
        {
            self.open_add_send(scope, chain, window, cx);
            cx.stop_propagation();
            return;
        }
        let direction = match key {
            "up" => Some(Choice::Up),
            "down" => Some(Choice::Down),
            _ => None,
        };
        if let Some(direction) = direction {
            if !modifiers.alt {
                let next = match (direction, index) {
                    (Choice::Up, Some(index)) => index.saturating_sub(1),
                    (_, Some(index)) => (index + 1).min(entries.len() - 1),
                    _ => 0,
                };
                if let Some(entry) = entries.get(next) {
                    let id = entry.id.clone();
                    self.reveal_chain(chain, Some(next));
                    cx.notify();
                    self.select(chain, Some(&id), window, cx);
                }
                cx.stop_propagation();
                return;
            }
            if let Some(index) = index
                && let Some(op) = direction.edit(&entries[index].id, chain, entries, index, 0)
            {
                self.publish(scope, op, window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if let Some(i) = index
            && ((key == "enter" && !modifiers.alt) || (key == "m" && modifiers.alt))
        {
            let target = entries[i].id.clone();
            if modifiers.alt {
                self.open_move_entry(scope, chain, &target, window, cx);
            } else if entries[i].kind == MixerEntryKind::Effect {
                self.request_interface(&target, scope, window, cx);
            } else {
                self.open_send_editor(scope, chain, &target, window, cx);
            }
            cx.stop_propagation();
            return;
        }
        let choice = match key {
            "space"
                if !modifiers.alt
                    && index.is_some_and(|i| entries[i].kind == MixerEntryKind::Send) =>
            {
                Choice::Toggle
            }
            "delete" | "backspace" if !modifiers.alt => Choice::Remove,
            _ => return,
        };
        if let Some(index) = index
            && let Some(op) = choice.edit(&entries[index].id, chain, entries, index, 0)
        {
            self.choose(scope, chain, op, window, cx);
            cx.stop_propagation();
        }
    }

    fn choose(
        &mut self,
        scope: &Scope,
        chain: Chain,
        op: MixerEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !scope.current(self, window, cx) || self.project.read(cx).prompt_active() {
            return;
        }
        let MixerEdit::RemoveEntry { target } = &op else {
            self.publish(scope, op, window, cx);
            return;
        };
        let Some(state) = &self.state else { return };
        let Some((index, entry)) = chain
            .entries(&state.mixer)
            .iter()
            .enumerate()
            .find(|(_, entry)| entry.id == *target)
        else {
            return;
        };
        let channel = &state.mixer.channels[chain.channel];
        let message = format!(
            "Remove {} from {} {} slot {}?",
            entry.name,
            super::view::display_name(channel, chain.channel),
            chain.label(),
            index + 1
        );
        self.confirm_removal(
            scope,
            "Remove mixer entry?",
            &message,
            window,
            cx,
            move |panel, scope, window, cx| panel.publish(scope, op, window, cx),
        );
    }

    pub(super) fn confirm_removal(
        &self,
        scope: &Scope,
        title: &str,
        message: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        accept: impl FnOnce(&mut Self, &Scope, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(snapshot) = self.project.update(cx, |p, cx| p.begin_prompt(cx)) else {
            return;
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            title,
            Some(message),
            &["Cancel", "Remove"],
            cx,
        );
        let answer = crate::file_dialog::panel_question(answer, window, cx);
        let project = self.project.downgrade();
        let scope = scope.clone();
        cx.spawn(async move |view, cx| {
            let accepted = matches!(answer.await, Ok(1));
            cx.update(|cx| {
                let current = project
                    .update(cx, |p, cx| p.finish_prompt(snapshot, cx))
                    .unwrap_or(false);
                if accepted && current {
                    let _ = scope.window.update(cx, |_, window, cx| {
                        let _ = view.update(cx, |panel, cx| {
                            if scope.current(panel, window, cx) {
                                accept(panel, &scope, window, cx);
                            }
                        });
                    });
                }
            });
        })
        .detach();
    }
}
