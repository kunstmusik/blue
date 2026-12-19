//! The Mixer owns the insert selection and view state. The project owns
//! committed mixer data, and Workbench publishes edits through history.
mod drafts;
mod inserts;
mod level;
mod number;
mod view;

use super::{PanelKey, Workbench};
use crate::project::ProjectEditor;
use blue_data::project::{
    MixerEdit, MixerEntry, MixerPatch, MixerSnapshot, MixerTap, ProjectOperation,
};
pub(super) use drafts::FinishDraft;
use drafts::MixerDraft;
use gpui_kit::*;
use level::{Fader, LevelDrag};
use std::collections::HashMap;
#[cfg(test)]
pub(in crate::workbench) use view::{display_name as view_display_name, mute_tooltip};

pub(super) struct MixerPanel {
    project: Entity<ProjectEditor>,
    owner: WeakEntity<Workbench>,
    focus: FocusHandle,
    state: Option<Projection>,
    /// Keep the key if history temporarily removes the entry. Only a row
    /// present in the current projection can be shown or acted on.
    selected: Option<String>,
    draft: Option<MixerDraft>,
    status: Option<String>,
    chains: Vec<[ChainState; 2]>,
    faders: HashMap<String, Fader>,
    level_drag: Option<LevelDrag>,
    scroll: ScrollHandle,
    host: Option<AnyWindowHandle>,
    presentation: u64,
}

struct Projection {
    stamp: Stamp,
    mixer: MixerSnapshot,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Chain {
    channel: usize,
    tap: MixerTap,
}

struct ChainState {
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl Chain {
    fn ui_id(self) -> String {
        format!("{}-{}", self.channel, self.label().to_ascii_lowercase())
    }

    fn label(self) -> &'static str {
        match self.tap {
            MixerTap::Pre => "Pre",
            MixerTap::Post => "Post",
        }
    }

    fn other(self) -> Self {
        Self {
            channel: self.channel,
            tap: match self.tap {
                MixerTap::Pre => MixerTap::Post,
                MixerTap::Post => MixerTap::Pre,
            },
        }
    }

    fn entries(self, snapshot: &MixerSnapshot) -> &[MixerEntry] {
        snapshot
            .channels
            .get(self.channel)
            .map_or(&[], |channel| match self.tap {
                MixerTap::Pre => &channel.pre,
                MixerTap::Post => &channel.post,
            })
    }
}

impl Workbench {
    pub(super) fn mixer_layout_changed(&self, cx: &mut App) {
        if let Some(view) = &self.mixer
            && let Some(pane) = self.pane_for(PanelKey::Mixer, cx)
        {
            let id = pane.entity_id().into();
            let host = self.active_panel(id, cx).then(|| self.panel_window(id, cx));
            view.update(cx, |view, cx| view.presentation_changed(host, cx));
        }
    }
}

#[derive(Clone, PartialEq)]
struct Stamp {
    document: String,
    revision: u32,
}

#[derive(Clone)]
pub(super) struct Request {
    presentation: u64,
    window: AnyWindowHandle,
    pub(super) op: ProjectOperation,
}

impl Request {
    pub(super) fn current(&self, panel: &MixerPanel, host: AnyWindowHandle, cx: &App) -> bool {
        self.window == host
            && panel.presentation == self.presentation
            && matches!(&self.op,
            ProjectOperation::Mixer(patch) if panel.stamp(cx).is_some_and(|s|s.document==patch.document && s.revision==patch.revision))
    }
}

impl EventEmitter<Request> for MixerPanel {}

#[derive(Clone, Copy)]
pub(super) enum EffectView {
    Interface,
    Definition,
}

#[derive(Clone)]
pub(super) struct OpenEffect {
    pub(super) view: EffectView,
    presentation: u64,
    window: AnyWindowHandle,
    stamp: Stamp,
    pub(super) target: String,
}
impl EventEmitter<OpenEffect> for MixerPanel {}
impl OpenEffect {
    pub(super) fn current(&self, panel: &MixerPanel, host: AnyWindowHandle, cx: &App) -> bool {
        self.window == host
            && self.presentation == panel.presentation
            && panel.stamp(cx).as_ref() == Some(&self.stamp)
    }
}

impl Focusable for MixerPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl MixerPanel {
    pub(super) fn new(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<Workbench>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&project, |this, _, cx| this.refresh(cx))
            .detach();
        let mut panel = Self {
            project,
            owner,
            focus: cx.focus_handle(),
            state: None,
            selected: None,
            draft: None,
            status: None,
            chains: Vec::new(),
            faders: HashMap::new(),
            level_drag: None,
            scroll: ScrollHandle::default(),
            host: None,
            presentation: 0,
        };
        panel.refresh(cx);
        panel
    }

    pub(super) fn enabled(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.mixer.enabled)
    }

    fn presentation_changed(&mut self, host: Option<AnyWindowHandle>, cx: &mut Context<Self>) {
        if self.host == host {
            return;
        }
        self.host = host;
        self.presentation += 1;
        self.draft = None;
        self.level_drag = None;
        cx.notify();
    }

    fn stamp(&self, cx: &App) -> Option<Stamp> {
        let doc = self.project.read(cx).history()?.document();
        let patch = doc.mixer_patch(MixerEdit::SetEnabled { enabled: false });
        Some(Stamp {
            document: patch.document,
            revision: patch.revision,
        })
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let stamp = self.stamp(cx);
        let previous = self.state.as_ref().map(|state| &state.stamp);
        if stamp.as_ref() == previous {
            return;
        }
        self.level_drag = None;
        if stamp.as_ref().map(|p| &p.document) != previous.map(|p| &p.document) {
            self.selected = None;
            self.status = None;
            self.draft = None;
            self.chains.clear();
            self.faders.clear();
        } else if let Some(next_stamp) = stamp.as_ref()
            && self
                .draft
                .as_ref()
                .is_some_and(|draft| !draft.same_stamp(next_stamp))
        {
            self.draft = None;
        } else if stamp.is_none() {
            self.draft = None;
        }
        self.state = stamp.map(|stamp| {
            let doc = self.project.read(cx).history().unwrap().document();
            Projection {
                stamp,
                mixer: doc.mixer_snapshot(),
            }
        });
        let channels = self.state.as_ref().map_or(0, |s| s.mixer.channels.len());
        self.chains.resize_with(channels, || {
            std::array::from_fn(|_| ChainState {
                focus: cx.focus_handle().tab_stop(true),
                scroll: ScrollHandle::new(),
            })
        });
        let mut previous_faders = std::mem::take(&mut self.faders);
        self.faders = self
            .state
            .iter()
            .flat_map(|state| &state.mixer.channels)
            .map(|channel| {
                let id = channel.id.clone();
                let control = previous_faders
                    .remove(&id)
                    .unwrap_or_else(|| Fader::new(cx));
                (id, control)
            })
            .collect();
        cx.notify();
    }

    pub(super) fn follow_replay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.host != Some(window.window_handle())
            || !self
                .chains
                .iter()
                .flatten()
                .any(|list| list.focus.is_focused(window))
        {
            return;
        }
        if let Some(target) = self.selected.clone() {
            self.reveal_entry(&target, window, cx);
        }
    }

    // Menu dismissal normally restores the source list. A committed move
    // must leave keyboard commands on the same entry in its new list.
    pub(super) fn follow_move(
        &mut self,
        op: &ProjectOperation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ProjectOperation::Mixer(MixerPatch {
            op: MixerEdit::MoveEntry { target, .. },
            ..
        }) = op
        else {
            return;
        };
        self.reveal_entry(target, window, cx);
    }

    fn reveal_entry(&mut self, target: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh(cx);
        let Some(state) = &self.state else { return };
        for channel in 0..state.mixer.channels.len() {
            for tap in [MixerTap::Pre, MixerTap::Post] {
                let chain = Chain { channel, tap };
                if let Some(row) = chain
                    .entries(&state.mixer)
                    .iter()
                    .position(|e| e.id == target)
                {
                    let list = self.chain_state(chain);
                    list.scroll.scroll_to_item(row);
                    let bounds = list.scroll.bounds();
                    let viewport = self.scroll.bounds();
                    if bounds.top() < viewport.top() {
                        self.scroll.set_offset(point(px(0.), px(0.)));
                    } else if bounds.bottom() > viewport.bottom() {
                        self.scroll.scroll_to_bottom();
                    }
                    self.select(chain, Some(target), window, cx);
                    return;
                }
            }
        }
    }

    fn chain_state(&self, chain: Chain) -> &ChainState {
        &self.chains[chain.channel][usize::from(chain.tap == MixerTap::Post)]
    }

    fn owns_panel(&self, window: &Window, cx: &App) -> bool {
        let Some(owner) = self.owner.upgrade() else {
            return false;
        };
        let owner = owner.read(cx);
        let Some(pane) = owner.pane_for(PanelKey::Mixer, cx) else {
            return false;
        };
        let id = pane.entity_id().into();
        owner.panel_window(id, cx) == window.window_handle() && owner.active_panel(id, cx)
    }

    fn select(
        &mut self,
        chain: Chain,
        id: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.project.read(cx).prompt_active() {
            return;
        }
        self.chain_state(chain).focus.focus(window, cx);
        if self.selected.as_deref() != id {
            self.selected = id.map(str::to_owned);
            cx.notify();
        }
    }
}
