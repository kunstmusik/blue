//! Mixer transfers stay within one ProjectEditor. The list captures its
//! destination and selection, and Workbench publishes a cut only after the
//! guarded history operation has removed the exact entry.
use super::{Chain, MixerPanel, Workbench, inserts::Scope};
use crate::workbench::{PanelId, Playback, effects, files};
use blue_data::project::{MixerEdit, MixerEntryKind, MixerTap};
use gpui_kit::*;

#[derive(Clone)]
pub(in crate::workbench) struct NewEffect {
    scope: Scope,
    pub(in crate::workbench) channel: String,
    pub(in crate::workbench) tap: MixerTap,
}

impl EventEmitter<NewEffect> for MixerPanel {}

impl NewEffect {
    pub(in crate::workbench) fn current(
        &self,
        panel: &MixerPanel,
        host: AnyWindowHandle,
        cx: &App,
    ) -> bool {
        self.scope.live(panel, host, cx)
            && panel
                .state
                .as_ref()
                .is_some_and(|s| s.mixer.channels.iter().any(|ch| ch.id == self.channel))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Duplicate,
    Cut,
    Copy,
    Paste,
}

struct Transfer {
    scope: Scope,
    action: Action,
    chain: Chain,
    anchor: Option<String>,
}

impl EventEmitter<Transfer> for MixerPanel {}

impl MixerPanel {
    pub(super) fn new_effect(
        &self,
        chain: Chain,
        scope: &Scope,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if scope.current(self, window, cx)
            && !self.project.read(cx).prompt_active()
            && let Some(channel) = self
                .state
                .as_ref()
                .and_then(|s| s.mixer.channels.get(chain.channel))
        {
            cx.emit(NewEffect {
                scope: scope.clone(),
                channel: channel.id.clone(),
                tap: chain.tap,
            });
        }
    }

    pub(super) fn selected_in(&self, chain: Chain) -> Option<&blue_data::project::MixerEntry> {
        let id = self.selected.as_ref()?;
        chain
            .entries(&self.state.as_ref()?.mixer)
            .iter()
            .find(|e| e.id == *id)
    }

    pub(super) fn transfer(
        &self,
        chain: Chain,
        scope: &Scope,
        action: Action,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !scope.current(self, window, cx) || self.project.read(cx).prompt_active() {
            return;
        }
        let selected = self.selected_in(chain);
        if action == Action::Paste {
            if self.project.read(cx).effect_clipboard().is_none() {
                return;
            }
        } else if !selected.is_some_and(|e| e.kind == MixerEntryKind::Effect) {
            return;
        }
        cx.emit(Transfer {
            scope: scope.clone(),
            action,
            chain,
            anchor: selected.map(|e| e.id.clone()),
        });
    }

    pub(in crate::workbench) fn follow_effect_creation(
        &mut self,
        channel: &str,
        tap: MixerTap,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.refresh(cx);
        let Some(state) = &self.state else { return };
        let Some(channel) = state.mixer.channels.iter().position(|ch| ch.id == channel) else {
            return;
        };
        let chain = Chain { channel, tap };
        if let Some(last) = chain.entries(&state.mixer).last() {
            self.reveal_entry(&last.id.clone(), window, cx);
        }
    }
}

impl Workbench {
    pub(in crate::workbench) fn bind_mixer_transfers(
        panel: PanelId,
        view: &Entity<MixerPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 2] {
        [
            Self::subscribe_main(
                cx,
                view,
                window,
                move |this, view, request: &NewEffect, window, cx| {
                    if !this.active_panel(panel, cx)
                        || !request.current(view.read(cx), this.panel_window(panel, cx), cx)
                        || !this.ready_for_arrangement(window, cx)
                        || !this.settle_timeline_edits(window, cx)
                        || !this.active_panel(panel, cx)
                        || !request.current(view.read(cx), this.panel_window(panel, cx), cx)
                    {
                        return;
                    }
                    let Playback::Project(project) = &this.playback else {
                        return;
                    };
                    let owner = cx.weak_entity();
                    this.in_panel_window(panel, window, cx, |win, cx| {
                        effects::definition::open_new(
                            owner,
                            project.clone(),
                            request.clone(),
                            win,
                            cx,
                        )
                    });
                },
            ),
            Self::subscribe_main(
                cx,
                view,
                window,
                move |this, view, request: &Transfer, window, cx| {
                    this.transfer_entry(panel, view, request, window, cx)
                },
            ),
        ]
    }

    fn transfer_entry(
        &mut self,
        panel: PanelId,
        view: &Entity<MixerPanel>,
        request: &Transfer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = |this: &Self, cx: &App| {
            this.active_panel(panel, cx)
                && request
                    .scope
                    .live(view.read(cx), this.panel_window(panel, cx), cx)
                && view.read(cx).selected_in(request.chain).map(|e| &e.id)
                    == request.anchor.as_ref()
        };
        // Never take a stale snapshot or turn a rejected cut into the
        // publication of an unrelated field (which would also erase redo).
        if !current(self, cx)
            || !self.ready_for_arrangement(window, cx)
            || !self.allow_publication(None, false, window, cx)
        {
            return;
        }
        if self.property_draft(cx) || self.score_editor_draft(cx) || self.timeline_renaming(cx) {
            files::alert(
                "Finish the pending score edit before transferring an effect.",
                window,
                cx,
            );
            return;
        }
        if !self.settle_timeline_edits(window, cx) || !current(self, cx) {
            return;
        }
        let project = view.read(cx).project.clone();
        let chain = request.chain;
        let Some(state) = &view.read(cx).state else {
            return;
        };
        let Some(channel) = state.mixer.channels.get(chain.channel) else {
            return;
        };
        let entries = chain.entries(&state.mixer);
        let index = request
            .anchor
            .as_ref()
            .and_then(|target| entries.iter().position(|e| e.id == *target))
            .map_or(entries.len(), |i| i + 1);
        let op = match request.action {
            Action::Cut | Action::Copy => {
                let Some(target) = &request.anchor else {
                    return;
                };
                let Some(history) = project.read(cx).history() else {
                    return;
                };
                let effect = match history.document().copy_effect(target) {
                    Ok(effect) => effect,
                    Err(error) => return files::alert(&error.to_string(), window, cx),
                };
                if request.action == Action::Cut {
                    let remove = request.scope.operation(MixerEdit::RemoveEntry {
                        target: target.clone(),
                    });
                    let cmd =
                        crate::project::Command::Operation(Box::new(remove), "Cut Project Effect");
                    if !self.apply_project_command(cmd, window, cx) {
                        return;
                    }
                }
                project.update(cx, |p, _| p.set_effect_clipboard(effect));
                return;
            }
            Action::Duplicate => {
                let Some(target) = &request.anchor else {
                    return;
                };
                MixerEdit::DuplicateEffect {
                    target: target.clone(),
                }
            }
            Action::Paste => {
                let Some(effect) = project.read(cx).effect_clipboard() else {
                    return;
                };
                MixerEdit::PasteEffect {
                    channel: channel.id.clone(),
                    tap: chain.tap,
                    after: request.anchor.clone(),
                    effect: effect.clone(),
                }
            }
        };
        if self.apply_project_command(request.scope.operation(op).into(), window, cx) {
            self.in_panel_window(panel, window, cx, |window, cx| {
                view.update(cx, |v, cx| {
                    v.refresh(cx);
                    let target = v
                        .state
                        .as_ref()
                        .and_then(|s| chain.entries(&s.mixer).get(index))
                        .map(|e| e.id.clone());
                    if let Some(target) = target {
                        v.reveal_entry(&target, window, cx);
                    }
                });
            });
        }
    }
}
