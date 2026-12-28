//! The Mixer owns the insert selection and view state. The project owns
//! committed mixer data, and Workbench publishes edits through history.
mod clipboard;
pub(super) use clipboard::NewEffect;
mod drafts;
mod inserts;
mod level;
mod meters;
mod moves;
pub(super) use moves::RowMove;
mod number;
mod pan;
mod pointer;
mod preview;
#[cfg(test)]
mod publication_test;
mod routing;
use routing::RoutingRequest;
mod send;
mod settings;
mod view;

use super::{EditOwner, Pane, PaneActivity, PanelKey, Playback, Workbench, effects};
use crate::project::ProjectEditor;
use blue_data::project::{MixerEdit, MixerEntry, MixerSnapshot, MixerTap, ProjectOperation};
use drafts::FinishDraft;
use drafts::MixerDraft;
use gpui_kit::{component::dock::PanelId, *};
pub(super) use inserts::Scope;
use level::{Fader, LevelDrag};
use pan::{PanDrag, Panner};
use preview::GesturePreview;
use settings::SettingsDialog;
use std::{collections::HashMap, rc::Rc};
#[cfg(test)]
pub(in crate::workbench) use view::{display_name as view_display_name, mute_tooltip};

pub(super) struct MixerPanel {
    project: Entity<ProjectEditor>,
    owner: WeakEntity<Workbench>,
    player: WeakEntity<crate::engine::Player>,
    focus: FocusHandle,
    state: Option<Projection>,
    /// Keep the key if history temporarily removes the entry. Only a row
    /// present in the current projection can be shown or acted on.
    selected: Option<String>,
    local_library_copy: Option<super::library_transfer::Transfer>,
    draft: Option<MixerDraft>,
    status: Option<String>,
    mixer_warning: Option<SharedString>,
    move_issue: Option<String>,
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
    row_epoch: u64,
    active_row_move: std::rc::Weak<()>,
    row_activation: Option<Subscription>,
    _chain_navigation: Subscription,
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
    pub(super) fn bind_mixer(
        id: PanelId,
        view: &Entity<MixerPanel>,
        tab: &Entity<Pane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Subscription> {
        let mut subscriptions = Vec::new();
        // Layer and marker editors publish on blur and relinquish their text.
        // Prevent them from starting while Mixer has a competing draft.
        let mut editing = false;
        subscriptions.push(Self::observe_main(
            cx,
            view,
            window,
            move |this, _, window, cx| {
                let next = this.mixer_editing(cx);
                if editing == next {
                    return;
                }
                editing = next;
                if let Some(timeline) = &this.timeline {
                    timeline.update(cx, |t, _| t.mixer_draft = editing);
                }
                this.update_edited(window, cx);
                cx.notify();
            },
        ));
        subscriptions.push(Self::subscribe_main(
            cx,
            tab,
            window,
            |this, _, _: &PaneActivity, _, cx| this.mixer_layout_changed(cx),
        ));
        subscriptions.push(Self::subscribe_main(
            cx,
            view,
            window,
            |this, _, event: &FinishDraft, window, cx| {
                this.settle_mixer(Some(event.0), window, cx);
            },
        ));
        subscriptions.push(Self::subscribe_main(
            cx,
            view,
            window,
            move |this, view, request: &Request, window, cx| {
                this.publish_mixer_request(id, view, request, window, cx);
            },
        ));
        subscriptions.push(Self::subscribe_main(
            cx,
            view,
            window,
            move |this, view, request: &RoutingRequest, window, cx| {
                this.publish_mixer_routing(id, view, request, window, cx);
            },
        ));
        subscriptions.push(Self::subscribe_main(
            cx,
            view,
            window,
            move |this, view, request: &OpenEffect, window, cx| {
                let current = |this: &Self, window: &mut Window, cx: &mut App| {
                    this.mixer_scope_current(id, view, &request.scope, window, cx)
                };
                if current(this, window, cx) {
                    match request.view {
                        EffectView::Interface => this.open_effect(&request.target, window, cx),
                        EffectView::Definition => {
                            // A queued menu action may only settle the input it saw.
                            if request.input != view.read(cx).draft_id()
                                || !this.project_accepts_editor_edits(window, cx)
                                || !this.settle_timeline_edits(window, cx)
                                || !current(this, window, cx)
                            {
                                return;
                            }
                            let Playback::Project(project) = &this.playback else {
                                return;
                            };
                            let owner = cx.weak_entity();
                            this.in_panel_window(id, window, cx, |win, cx| {
                                effects::definition::open(
                                    owner,
                                    project.clone(),
                                    request.clone(),
                                    win,
                                    cx,
                                )
                            });
                        }
                    }
                }
            },
        ));
        subscriptions.extend(Self::bind_mixer_transfers(id, view, window, cx));
        subscriptions
    }

    fn publish_mixer_request(
        &mut self,
        id: PanelId,
        view: &Entity<MixerPanel>,
        request: &Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Delayed requests must establish authority before settling unrelated text.
        if !self.mixer_scope_current(id, view, &request.scope, window, cx)
            || !request.media_current(view.read(cx), cx)
            || !view.read(cx).owns_send_request(request)
        {
            view.update(cx, |v, cx| v.reject_send(request, cx));
            return;
        }
        let prepared = self.prepare_mixer_request(request, view, window, cx);
        if let Some(request) = prepared
            && self.prepare_mixer_control(window, cx)
            && self.mixer_scope_current(id, view, &request.scope, window, cx)
            && request.media_current(view.read(cx), cx)
            && view.read(cx).owns_send_request(&request)
        {
            let op = request.operation();
            if self.run_prepared_project_command(
                op.clone().into(),
                EditOwner::MixerControl,
                window,
                cx,
            ) {
                self.in_panel_window(id, window, cx, |window, cx| {
                    view.update(cx, |v, cx| {
                        v.follow_move(&op, window, cx);
                        v.follow_send(&request, window, cx);
                    });
                });
                return;
            }
        }
        view.update(cx, |v, cx| v.reject_send(request, cx));
    }

    fn mixer_scope_current(
        &self,
        id: PanelId,
        view: &Entity<MixerPanel>,
        scope: &Scope,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.active_panel(id, cx)
            && self.in_panel_window(id, window, cx, |host, cx| {
                scope.matches_host(view.read(cx), host, cx)
            }) == Some(true)
    }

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
struct Request {
    scope: Scope,
    edit: MixerEdit,
    media_revision: Option<u64>,
    input: Option<EntityId>,
    send: Option<Rc<Stamp>>,
    // Keep the lease alive through deferred validation and publication.
    // A rejected request restores the current committed value on drop.
    _preview: Option<Rc<GesturePreview>>,
}

impl Request {
    fn new(
        panel: &MixerPanel,
        scope: &Scope,
        edit: MixerEdit,
        media_revision: Option<u64>,
    ) -> Self {
        Self {
            scope: scope.clone(),
            edit,
            media_revision,
            input: panel.draft_id(),
            send: None,
            _preview: None,
        }
    }

    fn with_preview(mut self, preview: Option<GesturePreview>) -> Self {
        self._preview = preview.map(Rc::new);
        self
    }

    fn operation(&self) -> ProjectOperation {
        self.scope.operation(self.edit.clone())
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
    scope: Scope,
    input: Option<EntityId>,
    pub(super) target: String,
}
impl EventEmitter<OpenEffect> for MixerPanel {}

impl OpenEffect {
    pub(super) fn current(&self, panel: &MixerPanel, host: AnyWindowHandle, cx: &App) -> bool {
        self.scope.live(panel, host, cx)
    }
}

// Anchor an oversized target at its start instead of alternating edges.
fn reveal_offset(start: Pixels, end: Pixels, low: Pixels, high: Pixels) -> Pixels {
    if start < low || end - start > high - low {
        low - start
    } else {
        (high - end).min(px(0.))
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
        cx.observe(player, |panel, player, cx| {
            let warning = player.read(cx).mixer_warning();
            if panel.mixer_warning != warning {
                panel.mixer_warning = warning;
                cx.notify();
            }
        })
        .detach();
        let mut panel = Self {
            project,
            owner,
            player: player.downgrade(),
            focus: cx.focus_handle(),
            state: None,
            selected: None,
            local_library_copy: None,
            draft: None,
            status: None,
            mixer_warning: player.read(cx).mixer_warning(),
            move_issue: None,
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
            row_epoch: 0,
            active_row_move: std::rc::Weak::new(),
            row_activation: None,
            _chain_navigation: Self::watch_chain_navigation(cx),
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
        self.row_activation = None;
        self.active_row_move = std::rc::Weak::new();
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
        if self.project.read(cx).prompt_active() {
            self.cancel_slider_drag(cx);
        }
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
        self.move_issue = None;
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
            MixerEdit::MoveEntry { target, .. }
            | MixerEdit::MoveEntryTo { target, .. }
            | MixerEdit::MoveSend { target, .. } => {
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
                    self.reveal_chain(chain, Some(row));
                    self.select(chain, Some(target), window, cx);
                    return;
                }
            }
        }
    }

    // Tab can enter from outside the panel and be consumed before ordinary
    // keystroke observers run. Inspect the final focus after dispatch.
    fn watch_chain_navigation(cx: &mut Context<Self>) -> Subscription {
        let panel = cx.weak_entity();
        cx.intercept_keystrokes(move |event, window, cx| {
            let key = &event.keystroke;
            let mods = key.modifiers;
            if key.key != "tab" || mods.control || mods.alt || mods.platform || mods.function {
                return;
            }
            let Some(entity) = panel.upgrade() else {
                return;
            };
            let mixer = entity.read(cx);
            if mixer.host != Some(window.window_handle()) {
                return;
            }
            let Some(scope) = Scope::new(mixer, window, cx) else {
                return;
            };
            let previous = window.focused(cx);
            let panel = panel.clone();
            window.defer(cx, move |window, cx| {
                let Some(focus) = window.focused(cx) else {
                    return;
                };
                if previous.as_ref() == Some(&focus) || !window.last_input_was_keyboard() {
                    return;
                }
                let _ = panel.update(cx, |mixer, cx| {
                    if !scope.current(mixer, window, cx) {
                        return;
                    }
                    mixer.reveal_focused_chain(&focus, cx);
                });
            });
        })
    }

    fn reveal_focused_chain(&self, focus: &FocusHandle, cx: &mut Context<Self>) {
        let Some(state) = &self.state else { return };
        for channel in 0..state.mixer.channels.len() {
            for tap in [MixerTap::Pre, MixerTap::Post] {
                let chain = Chain { channel, tap };
                let list = self.chain_state(chain);
                if &list.focus != focus {
                    continue;
                }
                let row = chain
                    .entries(&state.mixer)
                    .iter()
                    .position(|entry| Some(&entry.id) == self.selected.as_ref());
                self.reveal_chain(chain, row);
                cx.notify();
                return;
            }
        }
    }

    fn reveal_chain(&self, chain: Chain, row: Option<usize>) {
        let Some(state) = &self.state else { return };
        let list = &self.chain_state(chain).scroll;
        let bounds = list.bounds();
        if let Some(row) = row {
            list.scroll_to_item(row);
        }
        // Master stays fixed while source strips and Subchannels scroll.
        if state.mixer.channels[chain.channel].kind != blue_data::project::MixerChannelKind::Master
        {
            let bank = self.channel_scroll.bounds();
            let dx = reveal_offset(bounds.left(), bounds.right(), bank.left(), bank.right());
            if dx != px(0.) {
                self.channel_scroll
                    .set_offset(self.channel_scroll.offset() + point(dx, px(0.)));
            }
        }
        let viewport = self.scroll.bounds();
        let (top, bottom) = if bounds.size.height > viewport.size.height
            && let Some(item) = row.and_then(|index| {
                list.bounds_for_item(index).or_else(|| {
                    // Newly appended rows have no bounds until prepaint. Chain
                    // rows use the same fixed height with no vertical gap.
                    let mut item = list.bounds_for_item(0)?;
                    item.origin.y += item.size.height * index as f32;
                    Some(item)
                })
            }) {
            // The list scrolls during prepaint. Project the row into the
            // list first, so a one-row viewport follows the selected row.
            let y = item.top() + list.offset().y;
            let y = y.clamp(
                bounds.top(),
                (bounds.bottom() - item.size.height).max(bounds.top()),
            );
            (y, y + item.size.height)
        } else {
            (bounds.top(), bounds.bottom())
        };
        let dy = reveal_offset(top, bottom, viewport.top(), viewport.bottom());
        if dy != px(0.) {
            self.scroll
                .set_offset(self.scroll.offset() + point(px(0.), dy));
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
