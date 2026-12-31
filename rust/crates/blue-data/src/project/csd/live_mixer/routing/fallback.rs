//! A removal may redirect edges, never transfer a native strip. Keep the
//! projected pre-removal destinations in Shape. A later edit uses the last
//! receipt whether the request was accepted, declined or overtaken.
use super::*;
use crate::project::{BlueData, HistoryState, mixer::check_return_removal};

pub(super) type Shape = (u32, Mixer, ReturnState);

#[derive(Debug)]
pub(super) enum ReturnState {
    Unsupported,
    Ready,
    Blocked,
    Removing(HistoryState),
    Parked(HistoryState, RouteEdit),
    // Undo restores the strip identity. It cannot authorize a gate or
    // tap change that the engine previously declined on a different edit.
    Restored {
        history: HistoryState,
        edit: RouteEdit,
        ready: bool,
    },
}

impl ReturnState {
    pub(super) fn startup(project: &BlueData, independent: bool) -> Self {
        let mixer = &project.mixer;
        // The same source and compilation guards as a cold delay rule out
        // scripts, macros, independent UDOs and changed startup source. The
        // normal removal guards also inspect direct writes to the bus.
        if independent
            && compatible(mixer)
            && mixer.subs.len() == 1
            // AudioFile post code is compiled separately from the
            // instrument and effect writers checked by project removal.
            && project.audio_post_code().iter().all(|code| code.trim().is_empty())
            && check_return_removal(project, 0).is_ok()
        {
            if simple(mixer) {
                Self::Ready
            } else {
                Self::Blocked
            }
        } else {
            Self::Unsupported
        }
    }

    pub(super) fn supported(&self) -> bool {
        !matches!(self, Self::Unsupported)
    }

    pub(super) fn parked(&self) -> bool {
        matches!(self, Self::Removing(_) | Self::Parked(..))
    }

    pub(super) fn route_edit(&self) -> Option<RouteEdit> {
        match self {
            Self::Parked(_, edit) | Self::Restored { edit, .. } => Some(*edit),
            _ => None,
        }
    }

    pub(super) fn removing(&self) -> bool {
        matches!(self, Self::Removing(_))
    }
}

fn compatible(mixer: &Mixer) -> bool {
    mixer.enabled
        && !mixer.panning
        && mixer.channels().all(|(slot, channel)| {
            !channel.automation.iter().any(|lane| lane.enabled)
                && channel.chains.iter().flatten().all(|entry| {
                    matches!(slot, MixerChannelSlot::Source(_))
                        && matches!(entry, Entry::Send(send) if !send.automation.enabled)
                })
        })
}

fn simple(mixer: &Mixer) -> bool {
    compatible(mixer)
        && mixer.channels().all(|(_, channel)| {
            !channel.muted && !channel.solo && fixed_sends(channel).all(|s| s.enabled)
        })
}

impl Strips {
    pub(super) fn return_state(
        &self,
        doc: &ProjectDocument,
        mixer: &Mixer,
        previous: &Shape,
        graph: &LiveMixerRoutingGraph,
        projected: &ProjectedRoutes,
        next: &Mixer,
    ) -> ReturnState {
        use ReturnState::*;
        let (revision, before, state) = previous;
        if !state.supported() {
            return Unsupported;
        }
        let bus = before.sources.len();
        let present = (0..mixer.subs.len()).any(|i| {
            doc.identities
                .mixer_channel_key(MixerChannelSlot::Submix(i))
                == self.strip_keys[bus]
        });
        let owners = || {
            mixer.sources.len() == bus
                && (0..bus).all(|i| {
                    doc.identities
                        .mixer_channel_key(MixerChannelSlot::Source(i))
                        == self.strip_keys[i]
                })
                && !self.assignment_layout_changed(doc)
                // Flattened key order alone would survive moving the only
                // Send onto a different strip. Its compiled site must agree.
                && projected.previewable.len() == self.send_keys.len()
                && projected.pinned_taps.is_empty()
                && fixed_send_keys(doc, mixer).eq(self.send_keys.iter().copied())
                && simple(mixer)
        };
        let route_edit = || match state {
            Parked(history, edit) | Restored { history, edit, .. }
                if *revision == doc.revision && *history == doc.history_state() =>
            {
                *edit
            }
            _ if revision.checked_add(1) == Some(doc.revision) => RouteEdit::between(before, next),
            _ => RouteEdit::Hold,
        };
        if present {
            let ready = mixer.subs.len() == 1
                && owners()
                && projected.deferred_outputs.is_empty()
                && projected.deferred_destinations.is_empty();
            return if state.parked() || matches!(state, Restored { .. }) {
                Restored {
                    history: doc.history_state(),
                    edit: if state.parked() {
                        RouteEdit::Restore
                    } else {
                        route_edit()
                    },
                    ready,
                }
            } else if ready {
                Ready
            } else {
                Blocked
            };
        }
        // Multiple consumers may ask for one removal. Do not consume it
        // twice or infer another removal from a later level or gate change.
        if let Removing(history) = state
            && *revision == doc.revision
            && *history == doc.history_state()
        {
            return Removing(history.clone());
        }
        if state.parked() {
            return Parked(doc.history_state(), route_edit());
        }
        if !matches!(state, Ready | Restored { ready: true, .. })
            || revision.checked_add(1) != Some(doc.revision)
            || !mixer.subs.is_empty()
            || !owners()
            || !mixer.sources.iter().all(|ch| {
                target_name(&ch.output) == mixer.master.name
                    && fixed_sends(ch).all(|s| target_name(&s.target) == mixer.master.name)
            })
            || !graph
                .strips
                .iter()
                .any(|strip| usize::from(strip.output) == bus)
                && !graph
                    .sends
                    .iter()
                    .any(|send| usize::from(send.destination) == bus)
            || authored_graph(before, false).as_ref().ok() != Some(graph)
        {
            // An unrelated addition or a later incompatible removal cannot
            // silently abandon the preceding control refusals.
            return if matches!(state, Restored { .. }) {
                Restored {
                    history: doc.history_state(),
                    edit: route_edit(),
                    ready: false,
                }
            } else {
                Blocked
            };
        }
        Removing(doc.history_state())
    }
}

/// No disabled gates, downstream paths or processors in this profile.
pub(super) fn redirect_to_master(graph: &mut LiveMixerRoutingGraph) {
    let master = graph.strips.last().unwrap().slot;
    for strip in graph.strips.iter_mut().take(usize::from(master)) {
        strip.output = master;
    }
    for send in &mut graph.sends {
        send.destination = master;
    }
}

pub(super) fn check_base(
    base: &LiveMixerRoutingGraph,
    confirmed: &LiveMixerRoutingGraph,
    mutes: &[bool],
) -> Result<(), CompileError> {
    // Fader values use a separate control writer, not routing receipts.
    if mutes.len() == base.strips.len()
        && !mutes.contains(&true)
        && base.ingress_epoch == confirmed.ingress_epoch
        && base.chains == confirmed.chains
        && base.sends == confirmed.sends
        && base.strips.len() == confirmed.strips.len()
        && base
            .strips
            .iter()
            .zip(&confirmed.strips)
            .all(|(&strip, prior)| {
                LiveMixerRouteStrip {
                    level_db: prior.level_db,
                    ..strip
                } == *prior
            })
    {
        Ok(())
    } else {
        Err(error(
            "The live Subchannel no longer matches its confirmed routes. Master fallback waits for the next Play.",
        ))
    }
}

/// A refused opening remains present in the document. Only a fresh edit
/// of that gate may release the protection, even after Undo restores the strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RouteEdit {
    Hold,
    Restore,
    Output(usize),
    Destination(u16),
    Amount(u16),
    Unmute { slot: usize, solo_changed: bool },
    Enable(u16),
    Solo(usize),
    Move(usize),
}

impl RouteEdit {
    fn between(before: &Mixer, next: &Mixer) -> Self {
        for (i, ((_, a), (_, b))) in before.channels().zip(next.channels()).enumerate() {
            if a.output != b.output {
                return Self::Output(i);
            }
            if a.muted && !b.muted {
                return Self::Unmute {
                    slot: i,
                    solo_changed: a.solo != b.solo,
                };
            }
            if a.solo != b.solo {
                return Self::Solo(i);
            }
            if a.chains[0].is_empty() != b.chains[0].is_empty() {
                return Self::Move(i);
            }
        }
        let sends = before.sources.iter().flat_map(fixed_sends);
        for (i, (a, b)) in sends
            .zip(next.sources.iter().flat_map(fixed_sends))
            .enumerate()
        {
            let token = SEND_OFFSET + i as u16;
            if a.target != b.target {
                return Self::Destination(token);
            }
            if !a.enabled && b.enabled {
                return Self::Enable(token);
            }
            if a.level != b.level {
                return Self::Amount(token);
            }
        }
        Self::Hold
    }

    pub(super) fn retain_confirmed(
        self,
        mixer: &mut Mixer,
        confirmed: &LiveMixerRoutingGraph,
        mutes: &[bool],
        names: &[String],
        transferred: bool,
    ) {
        // Seeing every destination at Master is ambiguous. It could be
        // a previous edit to Room that the engine never accepted.
        let restore = self == Self::Restore && transferred;
        let master = confirmed.strips.len() - 1;
        let channels = mixer
            .sources
            .iter_mut()
            .chain(&mut mixer.subs)
            .chain([&mut mixer.master]);
        for (i, channel) in channels.enumerate() {
            if i < master && !restore && self != Self::Output(i) {
                channel
                    .output
                    .clone_from(&names[usize::from(confirmed.strips[i].output)]);
            }
            channel.muted |= mutes[i] && !matches!(self, Self::Unmute { slot, .. } if slot == i);
        }
        // The document may still say Pre after a rejected tap move.
        // An amount or mute must not bypass the confirmed source fader.
        for (slot, channel) in mixer.sources.iter_mut().enumerate() {
            if self != Self::Move(slot)
                && confirmed.movable_send(slot).is_some()
                && channel.chains[0].is_empty() != confirmed.chains[slot * 2].is_empty()
            {
                channel.chains.swap(0, 1);
            }
        }
        let entries = mixer
            .sources
            .iter_mut()
            .flat_map(|c| c.chains.iter_mut().flatten());
        for (entry, send) in entries.zip(&confirmed.sends) {
            if let Entry::Send(entry) = entry {
                if !restore && self != Self::Destination(send.token) {
                    entry
                        .target
                        .clone_from(&names[usize::from(send.destination)]);
                }
                if self != Self::Amount(send.token) {
                    entry.level = send.amount;
                }
                entry.enabled &= send.enabled || self == Self::Enable(send.token);
            }
        }
    }

    pub(super) fn check_openings(
        self,
        mixer: &Mixer,
        graph: &LiveMixerRoutingGraph,
        prior: &LiveMixerRoutingGraph,
        mutes: &[bool],
        names: &[String],
    ) -> Result<(), CompileError> {
        let opens = graph
            .strips
            .iter()
            .zip(&prior.strips)
            .any(|(now, old)| now.gate > old.gate)
            || graph
                .sends
                .iter()
                .zip(&prior.sends)
                .any(|(now, old)| now.gate > old.gate);
        if !opens {
            return Ok(());
        }

        // An unmute on a soloed source may legitimately reopen Master and
        // several Send gates. Verify the full gate image immediately before
        // this edit rather than restricting the resulting changes by slot.
        // Solo follows the old destinations. A route back into a
        // previously excluded Subchannel legitimately opens its gate.
        let mut shadow = mixer.clone();
        let channels = shadow
            .sources
            .iter_mut()
            .chain(&mut shadow.subs)
            .chain([&mut shadow.master]);
        for (i, channel) in channels.enumerate() {
            if i + 1 < prior.strips.len() {
                channel
                    .output
                    .clone_from(&names[usize::from(prior.strips[i].output)]);
            }
            channel.muted = mutes[i];
            if self == Self::Solo(i)
                || matches!(self, Self::Unmute{slot, solo_changed:true} if slot == i)
            {
                channel.solo = !channel.solo;
            }
        }
        let entries = shadow
            .sources
            .iter_mut()
            .flat_map(|c| c.chains.iter_mut().flatten());
        for (entry, send) in entries.zip(&prior.sends) {
            if let Entry::Send(entry) = entry {
                entry
                    .target
                    .clone_from(&names[usize::from(send.destination)]);
                entry.enabled = send.enabled;
            }
        }
        let previous = authored_graph(&shadow, false)?;
        if previous
            .strips
            .iter()
            .zip(&prior.strips)
            .any(|(a, b)| a.gate != b.gate)
            || previous
                .sends
                .iter()
                .zip(&prior.sends)
                .any(|(a, b)| a.gate != b.gate)
        {
            return Err(error("The confirmed Solo path is still protected."));
        }
        Ok(())
    }
}
