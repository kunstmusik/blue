//! The Mixer owns the insert selection and view state. The project owns
//! committed mixer data, and Workbench publishes edits through history.
mod clipboard;
pub(super) use clipboard::NewEffect;
mod drafts;
mod inserts;
mod level;
mod meters;
mod number;
mod pan;
mod pointer;
mod routing;
pub(super) use routing::RoutingRequest;
mod send;
mod settings;
mod view;

use super::{PanelKey, Workbench};
use crate::project::ProjectEditor;
use blue_data::project::{MixerEdit, MixerEntry, MixerSnapshot, MixerTap, ProjectOperation};
pub(super) use drafts::FinishDraft;
use drafts::MixerDraft;
use gpui_kit::*;
use level::{Fader, LevelDrag};
use pan::{PanDrag, Panner};
use settings::SettingsDialog;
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
    chains: HashMap<String, [ChainState; 2]>,
    routing: routing::Routing,
    faders: HashMap<String, Fader>,
    level_drag: Option<LevelDrag>,
    meters: meters::Meters,
    panners: HashMap<String, Panner>,
    pan_drag: Option<PanDrag>,
    media_revision: u64,
    settings_dialog: Option<SettingsDialog>,
    send_dialog: Option<send::SendDialog>,
    scroll: ScrollHandle,
    channel_scroll: ScrollHandle,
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
        if let Some(view) = &self.mixer {
            let host = self.pane_for(PanelKey::Mixer, cx).and_then(|pane| {
                let id = pane.entity_id().into();
                let rails = self.rails.read(cx);
                let area = rails
                    .host(id)
                    .map_or_else(|| self.area.clone(), |(_, area)| area);
                (rails.active(id).is_some()
                    || super::score_panel::visible_tab(area.read(cx), id).is_some())
                .then(|| self.panel_window(id, cx))
            });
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
    media_revision: Option<u64>,
}

impl Request {
    pub(super) fn current(&self, panel: &MixerPanel, host: AnyWindowHandle, cx: &App) -> bool {
        self.window == host
            && panel.presentation == self.presentation
            && self.media_current(panel, cx)
            && matches!(&self.op,
            ProjectOperation::Mixer(patch) if panel.stamp(cx).is_some_and(|s|s.document==patch.document && s.revision==patch.revision))
    }

    fn media_current(&self, panel: &MixerPanel, cx: &App) -> bool {
        self.media_revision
            .is_none_or(|revision| revision == panel.project.read(cx).media_revision())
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
        player: &Entity<crate::engine::Player>,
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
            chains: HashMap::new(),
            routing: routing::Routing::new(cx),
            faders: HashMap::new(),
            level_drag: None,
            meters: meters::Meters::new(player),
            panners: HashMap::new(),
            pan_drag: None,
            media_revision: 0,
            settings_dialog: None,
            send_dialog: None,
            scroll: ScrollHandle::default(),
            channel_scroll: ScrollHandle::default(),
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
        self.routing.menu = None;
        self.resume_field(cx);
        self.level_drag = None;
        self.pan_drag = None;
        self.dismiss_settings(cx);
        self.dismiss_send(cx);
        self.sync_meters(cx);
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
        let media_revision = self.project.read(cx).media_revision();
        let media_changed = self.media_revision != media_revision;
        if media_changed {
            self.media_revision = media_revision;
            self.pan_drag = None;
        }
        let stamp = self.stamp(cx);
        let previous = self.state.as_ref().map(|state| &state.stamp);
        if stamp.as_ref() == previous {
            self.refresh_send(cx);
            if media_changed {
                self.refresh_panners(cx);
                cx.notify();
            }
            return;
        }
        self.level_drag = None;
        self.pan_drag = None;
        self.routing.menu = None;
        if stamp.as_ref().map(|p| &p.document) != previous.map(|p| &p.document) {
            self.selected = None;
            self.status = None;
            self.draft = None;
            self.chains.clear();
            self.routing.strips.clear();
            self.faders.clear();
            self.panners.clear();
            self.dismiss_settings(cx);
            self.dismiss_send(cx);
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
        let mut previous_chains = std::mem::take(&mut self.chains);
        let mut previous_strips = std::mem::take(&mut self.routing.strips);
        for channel in self.state.iter().flat_map(|state| &state.mixer.channels) {
            let id = &channel.id;
            let chains = previous_chains.remove(id).unwrap_or_else(|| {
                std::array::from_fn(|_| ChainState {
                    focus: cx.focus_handle().tab_stop(true),
                    scroll: ScrollHandle::new(),
                })
            });
            self.chains.insert(id.clone(), chains);
            let focus = previous_strips
                .remove(id)
                .unwrap_or_else(|| routing::StripFocus::new(cx));
            self.routing.strips.insert(id.clone(), focus);
        }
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
        self.refresh_panners(cx);
        self.refresh_send(cx);
        self.sync_meters(cx);
        cx.notify();
    }

    pub(super) fn follow_replay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.host != Some(window.window_handle())
            || !self
                .chains
                .values()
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
        let ProjectOperation::Mixer(patch) = op else {
            return;
        };
        match &patch.op {
            MixerEdit::MoveEntry { target, .. } | MixerEdit::MoveSend { target, .. } => {
                self.refresh(cx);
                self.reveal_entry(target, window, cx);
            }
            MixerEdit::AddSend { channel, tap, .. } => {
                self.follow_insert_creation(channel, *tap, window, cx)
            }
            _ => {}
        }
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
                    // Master stays fixed. Only the source/return viewport
                    // can be scrolled when a move crosses strip groups.
                    if state.mixer.channels[channel].kind
                        != blue_data::project::MixerChannelKind::Master
                    {
                        let viewport = self.channel_scroll.bounds();
                        let delta = if bounds.left() < viewport.left() {
                            viewport.left() - bounds.left()
                        } else if bounds.right() > viewport.right() {
                            viewport.right() - bounds.right()
                        } else {
                            px(0.)
                        };
                        if delta != px(0.) {
                            self.channel_scroll
                                .set_offset(self.channel_scroll.offset() + point(delta, px(0.)));
                        }
                    }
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
        let channel = &self.state.as_ref().unwrap().mixer.channels[chain.channel];
        &self.chains[&channel.id][usize::from(chain.tap == MixerTap::Post)]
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
