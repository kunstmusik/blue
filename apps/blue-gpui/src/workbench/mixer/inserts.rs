//! Callbacks carry the document, revision and presentation that supplied the
//! target. A native prompt can outlive its frame, so release the project's
//! prompt lock before looking up the originating window again.
use super::{Chain, MixerPanel};
use blue_data::project::{MixerEdit, MixerEntry, MixerEntryKind, MixerPatch, ProjectOperation};
use gpui_kit::{
    component::menu::{ContextMenuExt, PopupMenuItem},
    *,
};

#[derive(Clone)]
pub(super) struct Scope {
    stamp: super::Stamp,
    window: AnyWindowHandle,
    root: EntityId,
    presentation: u64,
}

impl Scope {
    pub(super) fn same_stamp(&self, stamp: &super::Stamp) -> bool {
        &self.stamp == stamp
    }

    pub(super) fn new(panel: &MixerPanel, window: &Window, cx: &App) -> Option<Self> {
        Some(Self {
            stamp: panel.state.as_ref()?.stamp.clone(),
            window: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
            presentation: panel.presentation,
        })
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

    pub(super) fn operation(&self, op: MixerEdit) -> ProjectOperation {
        ProjectOperation::Mixer(MixerPatch {
            document: self.stamp.document.clone(),
            revision: self.stamp.revision,
            op,
        })
    }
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
            cx.emit(super::Request {
                presentation: scope.presentation,
                window: scope.window,
                op: scope.operation(op),
                media_revision: None,
            });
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
                presentation: scope.presentation,
                window: scope.window,
                stamp: scope.stamp.clone(),
                target: target.to_owned(),
            });
        }
    }

    pub(super) fn entry_menu(
        row: Stateful<Div>,
        chain: Chain,
        id: String,
        scope: Scope,
        view: WeakEntity<Self>,
    ) -> impl IntoElement + use<> {
        row.context_menu(move |menu, window, cx| {
            let Ok(items) = view.update(cx, |panel, cx| {
                if !scope.current(panel, window, cx) || panel.project.read(cx).prompt_active() {
                    return None;
                }
                panel.select(chain, Some(&id), window, cx);
                let snapshot = &panel.state.as_ref()?.mixer;
                let entries = chain.entries(snapshot);
                let index = entries.iter().position(|entry| entry.id == id)?;
                let entry = &entries[index];
                let kind = match entry.kind {
                    MixerEntryKind::Effect => "Effect",
                    MixerEntryKind::Send => "Send",
                };
                let enabled = if entry.enabled { "Disable" } else { "Enable" };
                let other_len = chain.other().entries(snapshot).len();
                Some((
                    entry.kind == MixerEntryKind::Effect,
                    [
                        ("mixer-push-up", "Push Up".into(), Choice::Up),
                        ("mixer-push-down", "Push Down".into(), Choice::Down),
                        (
                            "mixer-toggle-entry",
                            format!("{enabled} {kind}"),
                            Choice::Toggle,
                        ),
                        (
                            "mixer-move-to-other-tap",
                            format!("Move to {}", chain.other().label()),
                            Choice::OtherTap,
                        ),
                        ("mixer-remove", "Remove".into(), Choice::Remove),
                    ]
                    .map(|(selector, label, choice)| {
                        (
                            selector,
                            label,
                            choice.edit(&id, chain, entries, index, other_len),
                        )
                    }),
                ))
            }) else {
                return menu;
            };
            let Some((effect, items)) = items else {
                return menu;
            };
            items.into_iter().fold(
                menu.min_w(window.rem_size() * 11.),
                |menu, (selector, label, op)| {
                    let menu = if effect && selector == "mixer-toggle-entry" {
                        let mut actions = menu.separator();
                        for (selector, label, action) in [
                            (
                                "mixer-open-effect",
                                "Open Editor for Effect",
                                super::EffectView::Interface,
                            ),
                            (
                                "mixer-edit-effect",
                                "Edit Effect Definition",
                                super::EffectView::Definition,
                            ),
                        ] {
                            let target = id.clone();
                            let panel = view.clone();
                            let origin = scope.clone();
                            actions = actions.item(
                                PopupMenuItem::element(move |_, _| {
                                    div().debug_selector(move || selector.into()).child(label)
                                })
                                .accessibility_label(label)
                                .on_click(move |_, window, cx| {
                                    _ = panel.update(cx, |p, cx| {
                                        p.request(&target, &origin, action, window, cx)
                                    });
                                }),
                            );
                        }
                        actions
                    } else {
                        menu
                    };
                    let menu = if selector == "mixer-remove" {
                        menu.separator()
                    } else {
                        menu
                    };
                    menu.item(item(selector, label, op, chain, &scope, &view))
                },
            )
        })
    }

    pub(super) fn chain_key(
        &mut self,
        chain: Chain,
        scope: &Scope,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !scope.current(self, window, cx) || !self.chain_state(chain).focus.is_focused(window) {
            return;
        }
        let modifiers = event.keystroke.modifiers;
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
                    self.chain_state(chain).scroll.scroll_to_item(next);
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
        if key == "enter"
            && !modifiers.alt
            && let Some(i) = index
            && entries[i].kind == MixerEntryKind::Effect
        {
            self.request_interface(&entries[i].id, scope, window, cx);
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
        let Some(snapshot) = self.project.update(cx, |p, cx| p.begin_prompt(cx)) else {
            return;
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            "Remove mixer entry?",
            Some(&message),
            &["Cancel", "Remove"],
            cx,
        );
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
                            panel.publish(&scope, op, window, cx);
                        });
                    });
                }
            });
        })
        .detach();
    }
}

fn item(
    selector: &'static str,
    label: String,
    op: Option<MixerEdit>,
    chain: Chain,
    scope: &Scope,
    view: &WeakEntity<MixerPanel>,
) -> PopupMenuItem {
    let view = view.clone();
    let scope = scope.clone();
    let text = label.clone();
    PopupMenuItem::element(move |_, _| {
        div()
            .debug_selector(move || selector.into())
            .child(text.clone())
    })
    .accessibility_label(label)
    .disabled(op.is_none())
    .on_click(move |_, window, cx| {
        if let Some(op) = &op {
            let _ = view.update(cx, |panel, cx| {
                panel.choose(&scope, chain, op.clone(), window, cx)
            });
        }
    })
}
