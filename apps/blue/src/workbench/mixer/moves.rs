//! An internal row move holds authority over one revision in one Mixer.
//! A library drop can read a detached effect but never this identity.
use super::{Chain, MixerPanel, inserts::Scope};
use blue_data::project::{MixerEdit, MixerEntry};
use gpui_kit::*;
use std::{cell::OnceCell, collections::HashMap};

pub(in crate::workbench) struct RowMove {
    source: WeakEntity<MixerPanel>,
    scope: Scope,
    target: String,
    chain: Chain,
    armed: OnceCell<Armed>,
}

struct Armed {
    // The drag owns this marker. Dropping or cancelling it restores commands
    // on its source panel without coupling other windows to GPUI's global drag.
    _lifetime: std::rc::Rc<()>,
    issues: HashMap<String, String>,
    _activation: Subscription,
}

pub(super) fn drop_indicator(
    style: StyleRefinement,
    row: Option<usize>,
    slot: usize,
) -> StyleRefinement {
    let style = if row == Some(slot) || (row.is_none() && slot == 0) {
        style.border_b_0().border_t_2()
    } else {
        style.border_b_2()
    };
    style.border_color(rgb(crate::style::palette::PRIMARY))
}

impl MixerPanel {
    // ScrollHandle stores child bounds before applying its own scroll offset.
    // Use the same midpoint for hover paint and release even after scrolling.
    pub(super) fn drop_slot(
        &self,
        chain: Chain,
        row: Option<usize>,
        window: &Window,
    ) -> Option<usize> {
        let entries = chain.entries(&self.state.as_ref()?.mixer);
        let scroll = &self.chain_state(chain).scroll;
        let y = window.mouse_position().y - scroll.offset().y;
        let slot = if let Some(index) = row {
            let bounds = scroll.bounds_for_item(index)?;
            index + usize::from(y >= bounds.center().y)
        } else {
            // Parent and child hitboxes are both hovered on a row.
            if let Some(last) = entries.len().checked_sub(1)
                && y < scroll.bounds_for_item(last)?.bottom()
            {
                return None;
            }
            entries.len()
        };
        Some(slot)
    }

    pub(super) fn move_issues(
        &self,
        entry: &MixerEntry,
        cx: &App,
    ) -> Option<HashMap<String, String>> {
        if entry.send.is_none() {
            return Some(HashMap::new());
        }
        let choices = self
            .project
            .read(cx)
            .history()?
            .document()
            .mixer_send_move_choices(&entry.id)
            .ok()?;
        Some(
            choices
                .into_iter()
                .filter_map(|choice| {
                    choice
                        .issue
                        .map(|issue| (choice.id, crate::history::routing_message(issue)))
                })
                .collect(),
        )
    }
}

pub(super) fn unchanged(entries: &[MixerEntry], slot: usize, target: &str) -> bool {
    entries.get(slot).is_some_and(|e| e.id == target)
        || slot
            .checked_sub(1)
            .and_then(|i| entries.get(i))
            .is_some_and(|e| e.id == target)
}

impl RowMove {
    pub(super) fn new(
        source: WeakEntity<MixerPanel>,
        scope: Scope,
        target: String,
        chain: Chain,
    ) -> Self {
        Self {
            source,
            scope,
            target,
            chain,
            armed: OnceCell::new(),
        }
    }

    pub(in crate::workbench) fn start(&self, window: &mut Window, cx: &mut App) -> bool {
        self.source
            .update(cx, |panel, cx| {
                if !self.scope.row_current(panel, window, cx)
                    || panel.project.read(cx).prompt_active()
                {
                    return None;
                }
                let entry = self
                    .chain
                    .entries(&panel.state.as_ref()?.mixer)
                    .iter()
                    .find(|e| e.id == self.target)?;
                let issues = panel.move_issues(entry, cx)?;
                // The active drag takes over from the pending-press observer.
                panel.row_activation = None;
                let activation = cx.observe_window_activation(window, |_, window, cx| {
                    if !window.is_window_active() {
                        cx.stop_active_drag(window);
                    }
                });
                let lifetime = std::rc::Rc::new(());
                panel.active_row_move = std::rc::Rc::downgrade(&lifetime);
                self.armed
                    .set(Armed {
                        _lifetime: lifetime,
                        issues,
                        _activation: activation,
                    })
                    .ok()
            })
            .ok()
            .flatten()
            .is_some()
    }

    pub(super) fn current(
        &self,
        view: &WeakEntity<MixerPanel>,
        destination: &Scope,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.armed.get().is_some()
            && self.source == *view
            && view.upgrade().is_some_and(|panel| {
                let panel = panel.read(cx);
                self.scope.row_current(panel, window, cx)
                    && destination.matches_host(panel, window, cx)
                    && !panel.project.read(cx).prompt_active()
            })
    }

    fn slot(
        &self,
        panel: &MixerPanel,
        chain: Chain,
        row: Option<usize>,
        window: &Window,
    ) -> Option<usize> {
        let slot = panel.drop_slot(chain, row, window)?;
        let entries = chain.entries(&panel.state.as_ref()?.mixer);
        (!unchanged(entries, slot, &self.target)).then_some(slot)
    }

    fn issue(&self, chain: Chain, channel: &str) -> Option<&String> {
        if chain == self.chain {
            return None;
        }
        self.armed.get()?.issues.get(channel)
    }

    pub(super) fn indicator(
        &self,
        style: StyleRefinement,
        chain: Chain,
        row: Option<usize>,
        window: &Window,
        cx: &App,
    ) -> StyleRefinement {
        let Some(source) = self.source.upgrade() else {
            return style;
        };
        let panel = source.read(cx);
        let Some(slot) = self.slot(panel, chain, row, window) else {
            return style;
        };
        let channel = &panel.state.as_ref().unwrap().mixer.channels[chain.channel];
        if self.issue(chain, &channel.id).is_some() {
            return style;
        }
        drop_indicator(style, row, slot)
    }

    pub(super) fn release(
        &self,
        panel: &mut MixerPanel,
        chain: Chain,
        row: Option<usize>,
        window: &Window,
        cx: &mut Context<MixerPanel>,
    ) {
        let Some(index) = self.slot(panel, chain, row, window) else {
            return;
        };
        let channel = &panel.state.as_ref().unwrap().mixer.channels[chain.channel];
        if let Some(message) = self.issue(chain, &channel.id) {
            panel.move_issue = Some(message.clone());
            cx.notify();
            return;
        }
        panel.publish(
            &self.scope,
            MixerEdit::MoveEntryTo {
                target: self.target.clone(),
                channel: channel.id.clone(),
                tap: chain.tap,
                index,
            },
            window,
            cx,
        );
    }
}

#[cfg(all(feature = "visual-audit", target_os = "macos"))]
impl MixerPanel {
    pub(in crate::workbench) fn audit_chain(
        &self,
        channel: usize,
        tap: blue_data::project::MixerTap,
    ) -> (ScrollHandle, ScrollHandle, FocusHandle) {
        let list = self.chain_state(Chain { channel, tap });
        (self.scroll.clone(), list.scroll.clone(), list.focus.clone())
    }
}
