//! A running pass follows buses and channels by identity, whatever their names.
use blue_data::project::*;

const BUS_ROOM: u16 = 3;
const BUS_DELAY: u16 = 4;
const BUS_MASTER: u16 = 5;

/// Three instruments, the buses Room and Delay, and a Send from the first
/// instrument to Delay. The first instrument goes to Room.
struct Pass {
    doc: ProjectDocument,
    plan: EnginePlan,
    routed: LiveMixerRoutingStartup,
    applied: Vec<ProjectChange>,
}

fn pass(room_output: &str) -> Pass {
    let instruments: String = (1..=3)
        .map(|id| {
            format!(
                r#"<instrumentAssignment arrangementId="{id}"><instrument type="blue.orchestra.GenericInstrument"><name>{id}</name><instrumentText>blueMixerOut a(0), a(0)</instrumentText></instrument></instrumentAssignment>"#
            )
        })
        .collect();
    let channel = |name: &str, output: &str, entries: &str| {
        format!("<channel><name>{name}</name><outChannel>{output}</outChannel>{entries}</channel>")
    };
    let send = r#"<effectsChain bin="pre"/><effectsChain bin="post"><send><sendChannel>Delay</sendChannel><level>0.5</level><enabled>true</enabled></send></effectsChain>"#;
    let xml = format!(
        r#"<blueData version="2.10.1"><projectProperties><sampleRate>44100</sampleRate><ksmps>64</ksmps><channels>2</channels></projectProperties><arrangement>{instruments}</arrangement><mixer panningEnabled="false"><enabled>true</enabled><channelList list="channels">{}{}{}</channelList><channelList list="subChannels">{}{}</channelList><channel><name>Master</name><outChannel>Master</outChannel></channel></mixer><score/></blueData>"#,
        channel("1", "Room", send),
        channel("2", "Master", ""),
        channel("3", "Master", ""),
        channel("Room", room_output, ""),
        channel("Delay", "Master", ""),
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "identity.blue", "identity").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let routed = doc.prepare_live_mixer_routing(&plan).unwrap();
    Pass {
        doc,
        plan,
        routed,
        applied: vec![],
    }
}

impl Pass {
    /// The pass projects every committed revision.
    fn follow(&self) {
        self.routed
            .installed_controls(&self.plan, &self.doc)
            .unwrap();
    }

    fn submit(&mut self, op: ProjectOperation) {
        let change = self.doc.submit(op).unwrap().unwrap();
        self.follow();
        self.applied.push(change);
    }

    fn mix(&mut self, edit: MixerEdit) {
        let patch = self.doc.mixer_patch(edit);
        self.submit(ProjectOperation::Mixer(patch));
    }

    /// Undo until only the first `count` edits are left.
    fn undo_to(&mut self, count: usize) {
        while self.applied.len() > count {
            let change = self.applied.pop().unwrap();
            self.doc.replay(&change.inverse).unwrap();
            self.follow();
        }
    }

    fn channel(&self, name: &str) -> String {
        let channels = self.doc.mixer_snapshot().channels;
        let found = channels.into_iter().rev().find(|c| c.name == name);
        found.unwrap().id
    }

    fn entry(&self) -> String {
        self.doc.mixer_snapshot().channels[0].post[0].id.clone()
    }

    fn rename(&mut self, from: &str, to: &str) {
        let target = self.channel(from);
        self.mix(MixerEdit::RenameSubchannel {
            target,
            name: to.into(),
        });
    }

    fn output(&mut self, channel: &str, bus: &str) {
        let (target, destination) = (self.channel(channel), self.channel(bus));
        self.mix(MixerEdit::SetOutput {
            target,
            destination,
        });
    }

    fn remove_bus(&mut self, name: &str) {
        let target = self.channel(name);
        self.mix(MixerEdit::RemoveSubchannel { target });
    }

    fn remove_first_instrument(&mut self) {
        let target = self.doc.instrument_targets()[0].id.clone();
        let patch = self
            .doc
            .arrangement_patch(ArrangementEdit::Remove { target });
        self.submit(ProjectOperation::Arrangement(patch));
    }

    fn gate(&mut self, name: &str, muted: Option<bool>, solo: Option<bool>) {
        let target = self.channel(name);
        self.mix(MixerEdit::SetChannelGates {
            target,
            muted,
            solo,
        });
    }

    fn graph(&self) -> LiveMixerRoutingGraph {
        self.doc.live_mixer_routing_candidate(&self.routed).unwrap()
    }

    /// Where Room, Delay and the first instrument's Send lead.
    fn routes(&self) -> [u16; 3] {
        let graph = self.graph();
        [
            graph.strips[usize::from(BUS_ROOM)].output,
            graph.strips[usize::from(BUS_DELAY)].output,
            graph.sends[0].destination,
        ]
    }

    /// A Mute still publishes.
    fn assert_mutes(&mut self) {
        self.gate("2", Some(true), None);
        assert_eq!(self.graph().strips[1].gate, 0.0);
    }
}

#[test]
fn a_rename_after_an_instrument_left_keeps_its_route() {
    let mut pass = pass("Master");
    pass.remove_first_instrument();
    pass.rename("Room", "Hall");
    assert_eq!(pass.graph().strips[0].output, BUS_ROOM);
    pass.assert_mutes();
}

#[test]
fn a_rename_of_a_removed_sends_bus_keeps_the_send_on_it() {
    let mut pass = pass("Master");
    let target = pass.entry();
    pass.mix(MixerEdit::RemoveEntry { target });
    pass.rename("Delay", "Echo");
    assert_eq!(pass.routes()[2], BUS_DELAY);
    pass.assert_mutes();
}

#[test]
fn a_rename_keeps_the_output_of_a_removed_bus() {
    let mut pass = pass("Delay");
    pass.remove_bus("Room");
    pass.rename("Delay", "Echo");
    assert_eq!(pass.routes()[0], BUS_DELAY);
    pass.assert_mutes();
}

#[test]
fn a_bus_may_take_a_removed_buses_name() {
    let mut pass = pass("Master");
    pass.remove_bus("Room");
    pass.rename("Delay", "Room");
    assert_eq!(pass.routes()[2], BUS_DELAY);
    pass.assert_mutes();
}

#[test]
fn a_removed_send_never_moves_to_the_bus_that_took_its_old_name() {
    let mut pass = pass("Master");
    let target = pass.entry();
    pass.mix(MixerEdit::RemoveEntry { target });
    pass.rename("Delay", "T");
    pass.rename("Room", "Delay");
    assert_eq!(pass.routes()[2], BUS_DELAY);
    pass.assert_mutes();
}

#[test]
fn routes_that_would_loop_keep_the_last_valid_ones() {
    let mut pass = pass("Delay");
    pass.mix(MixerEdit::AddSubchannel {});
    let channels = pass.doc.mixer_snapshot().channels;
    let known = ["1", "2", "3", "Room", "Delay", "Master"];
    let added = channels
        .iter()
        .find(|c| !known.contains(&c.name.as_str()))
        .unwrap()
        .name
        .clone();
    pass.output("Room", &added);
    let waiting = pass
        .routed
        .installed_controls(&pass.plan, &pass.doc)
        .unwrap();
    // Room keeps leading to Delay in the graph, so Delay can't lead to Room.
    pass.output("Delay", "Room");
    let looped = pass
        .routed
        .installed_controls(&pass.plan, &pass.doc)
        .unwrap();
    assert!(waiting.update_to(&looped).unwrap().deferred.is_some());
    assert_eq!(pass.routes()[..2], [BUS_DELAY, BUS_MASTER]);
    pass.assert_mutes();

    pass.output("Room", "Master");
    assert_eq!(pass.routes()[..2], [BUS_MASTER, BUS_ROOM]);
}

/// The output gate of one compiled strip, in the gate vector that the
/// ordinary pass was last sent and in the routed graph.
struct Gate {
    held: EngineLiveState,
    ordinary: Vec<u8>,
    ordinal: usize,
    strip: usize,
}

impl Gate {
    /// `compiled` orders buses by route and name, so Delay comes before Room.
    fn new(pass: &Pass, compiled: usize, strip: usize) -> Self {
        let bindings = pass.plan.playback.mixer_gate_bindings.as_ref().unwrap();
        let output = bindings
            .gates
            .iter()
            .find(|g| g.locator.route == "output" && g.locator.channel_ordinal == compiled);
        Self {
            held: pass.plan.running_state(&pass.doc).unwrap(),
            ordinary: bindings.gates.iter().map(|g| g.initial).collect(),
            ordinal: output.unwrap().ordinal,
            strip,
        }
    }

    fn assert(&mut self, pass: &Pass, open: bool, label: &str) {
        let next = pass.plan.running_state(&pass.doc).unwrap();
        let (update, held) = self.held.advance_to(&next).unwrap();
        self.held = held;
        if let Some(gates) = update.gates {
            self.ordinary = gates;
        }
        assert_eq!(self.ordinary[self.ordinal] == 1, open, "ordinary {label}");
        let routed = pass.graph().strips[self.strip].gate;
        assert_eq!(routed == 1.0, open, "routed {label}");
    }
}

#[test]
fn a_channel_that_left_follows_other_solos_and_their_release() {
    for submix in [true, false] {
        for muted in [false, true] {
            let mut pass = pass("Master");
            let departed = if submix { "Room" } else { "1" };
            let (compiled, strip) = if submix { (4, 3) } else { (0, 0) };
            let mut gate = Gate::new(&pass, compiled, strip);
            if muted {
                pass.gate(departed, Some(true), None);
            }
            gate.assert(&pass, !muted, "start");
            pass.gate("2", None, Some(true));
            gate.assert(&pass, false, "solo");
            let before = pass.applied.len();
            if submix {
                pass.remove_bus("Room");
            } else {
                pass.remove_first_instrument();
            }
            gate.assert(&pass, false, "removed");
            let label = format!("submix {submix}, muted {muted}");
            pass.gate("2", None, Some(false));
            gate.assert(&pass, !muted, &format!("released, {label}"));
            pass.gate("3", None, Some(true));
            gate.assert(&pass, false, &format!("another solo, {label}"));
            pass.gate("3", None, Some(false));
            gate.assert(&pass, !muted, &format!("released again, {label}"));
            // Undo past the removal, to the Solo that was on then.
            pass.undo_to(before);
            gate.assert(&pass, false, &format!("undone, {label}"));
            pass.gate("2", None, Some(false));
            gate.assert(&pass, !muted, &format!("returned, {label}"));
        }
    }
}

#[test]
fn a_channel_that_left_no_longer_counts_its_solo() {
    let mut pass = pass("Master");
    pass.gate("1", None, Some(true));
    // Start again with the Solo already on.
    pass.plan = pass.doc.to_realtime_engine_plan().unwrap();
    pass.routed = pass.doc.prepare_live_mixer_routing(&pass.plan).unwrap();
    let mut other = Gate::new(&pass, 1, 1);
    other.assert(&pass, false, "solo");
    pass.remove_first_instrument();
    other.assert(&pass, true, "removed");
}

#[test]
fn renaming_a_bus_or_effect_that_the_pass_lacks_says_nothing() {
    for routed in [false, true] {
        let mut pass = pass("Master");
        let (channel, destination) = (pass.channel("2"), pass.channel("Room"));
        pass.mix(MixerEdit::AddSend {
            channel,
            tap: MixerTap::Post,
            destination,
        });
        // A new instrument, whose output then leads to Room too.
        let patch = pass.doc.arrangement_patch(ArrangementEdit::Add {});
        pass.submit(ProjectOperation::Arrangement(patch));
        let added = pass.doc.mixer_snapshot().channels[3].id.clone();
        let destination = pass.channel("Room");
        pass.mix(MixerEdit::SetOutput {
            target: added,
            destination,
        });
        let master = pass.channel("Master");
        pass.mix(MixerEdit::AddEffect {
            channel: master,
            tap: MixerTap::Post,
            edits: vec![],
        });
        let state = |pass: &Pass| {
            if routed {
                pass.routed.installed_controls(&pass.plan, &pass.doc)
            } else {
                pass.plan.running_state(&pass.doc)
            }
            .unwrap()
        };
        let before = state(&pass);
        pass.rename("Room", "Hall");
        let renamed = state(&pass);
        assert!(
            before.update_to(&renamed).unwrap().deferred.is_none(),
            "bus, routed {routed}"
        );
        let channels = pass.doc.mixer_snapshot().channels;
        let effect = channels.last().unwrap().post[0].id.clone();
        let snapshot = pass.doc.effect_snapshot(&effect).unwrap();
        pass.mix(MixerEdit::EditEffect {
            target: effect,
            edits: vec![EffectEdit::Definition {
                name: "Other".into(),
                inputs: snapshot.inputs,
                outputs: snapshot.outputs,
                modern: snapshot.modern,
                code: snapshot.code,
                comments: snapshot.comments,
            }],
        });
        assert!(
            renamed.update_to(&state(&pass)).unwrap().deferred.is_none(),
            "effect, routed {routed}"
        );
    }
}

#[test]
fn routes_to_a_removed_bus_stay_on_it_until_set_elsewhere() {
    for (muted, level) in [(false, 0.0), (true, 0.0), (false, -12.0)] {
        let mut pass = pass("Master");
        if muted {
            pass.gate("Room", Some(true), None);
        }
        if level != 0.0 {
            let target = pass.channel("Room");
            pass.mix(MixerEdit::SetChannelLevel { target, level });
        }
        let before = pass.applied.len();
        let room = |pass: &Pass| {
            let graph = pass.graph();
            let strip = graph.strips[usize::from(BUS_ROOM)];
            (graph.strips[0].output, strip.gate, strip.level_db)
        };
        let heard = room(&pass);
        assert_eq!(heard, (BUS_ROOM, f64::from(u8::from(!muted)), level));
        // The ordinary pass writes nothing at all.
        let ordinary = pass.plan.running_state(&pass.doc).unwrap();
        pass.remove_bus("Room");
        let next = pass.plan.running_state(&pass.doc).unwrap();
        let update = ordinary.update_to(&next).unwrap();
        assert!(update.values.is_empty() && update.gates.is_none());
        // The routed one keeps the instrument on the removed bus.
        assert_eq!(room(&pass), heard, "muted {muted}, level {level}");
        // The document already says Master, so choosing it changes nothing
        // and can't be told from the removal.
        let (target, destination) = (pass.channel("1"), pass.channel("Master"));
        let master = MixerEdit::SetOutput {
            target,
            destination,
        };
        let patch = pass.doc.mixer_patch(master);
        assert!(
            pass.doc
                .submit(ProjectOperation::Mixer(patch))
                .unwrap()
                .is_none()
        );
        pass.output("1", "Delay");
        assert_eq!(pass.graph().strips[0].output, BUS_DELAY);
        pass.output("1", "Master");
        assert_eq!(pass.graph().strips[0].output, BUS_MASTER);
        pass.undo_to(before);
        assert_eq!(room(&pass), heard);
        pass.output("1", "Master");
        assert_eq!(pass.graph().strips[0].output, BUS_MASTER);
    }
}

#[test]
fn a_send_and_a_bus_output_stay_on_a_removed_bus() {
    // The first instrument sends to Delay, and Room leads there too.
    let mut pass = pass("Delay");
    let ordinary = pass.plan.running_state(&pass.doc).unwrap();
    let before = pass.applied.len();
    pass.remove_bus("Delay");
    let next = pass.plan.running_state(&pass.doc).unwrap();
    let update = ordinary.update_to(&next).unwrap();
    assert!(update.values.is_empty() && update.gates.is_none());
    assert_eq!(pass.routes()[0], BUS_DELAY);
    assert_eq!(pass.routes()[2], BUS_DELAY);
    let (target, destination) = (pass.entry(), pass.channel("Room"));
    pass.mix(MixerEdit::SetSendDestination {
        target,
        destination,
    });
    assert_eq!(pass.routes()[2], BUS_ROOM);
    assert_eq!(pass.routes()[0], BUS_DELAY);
    pass.undo_to(before);
    pass.output("Room", "Master");
    assert_eq!(pass.routes(), [BUS_MASTER, BUS_MASTER, BUS_DELAY]);
}

/// The first instrument's Send has no place where it went, so a later switch
/// of it waits and says so.
#[test]
fn a_switch_of_a_send_that_moved_away_says_it_waits() {
    for new_channel in [false, true] {
        let mut pass = pass("Master");
        let channel = if new_channel {
            let patch = pass.doc.arrangement_patch(ArrangementEdit::Add {});
            pass.submit(ProjectOperation::Arrangement(patch));
            pass.doc.mixer_snapshot().channels[3].id.clone()
        } else {
            pass.channel("2")
        };
        let (target, tap) = (pass.entry(), MixerTap::Pre);
        pass.mix(MixerEdit::MoveSend {
            target: target.clone(),
            channel,
            tap,
        });
        let state = |pass: &Pass| {
            pass.routed
                .installed_controls(&pass.plan, &pass.doc)
                .unwrap()
        };
        let before = state(&pass);
        let enabled = false;
        pass.mix(MixerEdit::SetEntryEnabled { target, enabled });
        let update = before.update_to(&state(&pass)).unwrap();
        assert!(update.deferred.is_some(), "new channel {new_channel}");
    }
}

#[test]
fn a_single_source_send_keeps_its_token_and_parameter_across_taps() {
    for command in 0..3 {
        let mut pass = pass("Master");
        let initial = pass.graph();
        let target = pass.entry();
        let channel = pass.channel("1");
        let tap = MixerTap::Pre;
        let parameter = pass.doc.mixer_snapshot().channels[0].post[0]
            .send
            .as_ref()
            .unwrap()
            .parameter_id
            .clone();
        pass.mix(match command {
            0 => MixerEdit::MoveSend {
                target: target.clone(),
                channel,
                tap,
            },
            1 => MixerEdit::MoveEntryTo {
                target: target.clone(),
                channel,
                tap,
                index: 0,
            },
            _ => MixerEdit::MoveEntry {
                target: target.clone(),
                tap,
                index: 0,
            },
        });
        assert_eq!(
            pass.applied[0].inverse.live_edit(),
            Some(LiveEdit::MixerRouting)
        );
        let before = pass.graph();
        assert_eq!(before.sends, initial.sends);
        assert_eq!(before.chains[0], initial.chains[1]);
        assert!(before.chains[1].is_empty());
        assert!(before.compatible_send_sites(&initial));
        let mut foreign = before.clone();
        foreign.chains.swap(0, 2);
        assert!(foreign.valid_fixed_layout());
        assert!(!foreign.compatible_send_sites(&initial));
        assert_eq!(pass.routed.send_token(&target), Some(before.sends[0].token));
        let state = pass
            .routed
            .installed_controls(&pass.plan, &pass.doc)
            .unwrap();
        assert_eq!(state.send_preview(&target, &parameter, 0.25).unwrap(), 0.25);
        pass.mix(MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        });
        let after = pass
            .routed
            .installed_controls(&pass.plan, &pass.doc)
            .unwrap();
        assert!(state.update_to(&after).unwrap().deferred.is_none());
        assert!(!pass.graph().sends[0].enabled);
        pass.undo_to(0);
        assert_eq!(pass.graph(), initial);
        assert_eq!(pass.entry(), target);
    }
}

#[test]
fn absent_send_recovers_the_confirmed_tap_even_after_a_refused_move() {
    let mut pass = pass("Master");
    let post = pass.graph();
    let target = pass.entry();
    pass.mix(MixerEdit::MoveSend {
        target: target.clone(),
        channel: pass.channel("1"),
        tap: MixerTap::Pre,
    });
    let pre = pass.graph();
    pass.mix(MixerEdit::RemoveEntry { target });
    let candidate = || pass.doc.live_mixer_routing_update(&pass.routed).unwrap();
    let mutes = pass.routed.strip_mutes();
    let mut refused = candidate();
    refused.resolve_retained_routes(&post, mutes).unwrap();
    assert_eq!(refused.graph(), &post);
    assert!(refused.resolve_retained_routes(&pre, mutes).is_err());
    let mut accepted = candidate();
    accepted.resolve_retained_routes(&pre, mutes).unwrap();
    assert_eq!(accepted.graph(), &pre);
}

#[test]
fn a_new_sibling_pins_the_confirmed_tap_regardless_of_intermediate_projections() {
    for projected in [false, true] {
        let mut pass = pass("Master");
        let post = pass.graph();
        let mut pre = post.clone();
        pre.chains.swap(0, 1);
        let patch = pass.doc.mixer_patch(MixerEdit::MoveSend {
            target: pass.entry(),
            channel: pass.channel("1"),
            tap: MixerTap::Pre,
        });
        let change = pass
            .doc
            .submit(ProjectOperation::Mixer(patch))
            .unwrap()
            .unwrap();
        pass.applied.push(change);
        if projected {
            pass.follow();
            assert_eq!(pass.graph(), pre);
        }
        pass.mix(MixerEdit::AddSend {
            channel: pass.channel("1"),
            tap: MixerTap::Post,
            destination: pass.channel("Room"),
        });
        pass.gate("2", Some(true), None);
        for confirmed in [&post, &pre] {
            let mut candidate = pass.doc.live_mixer_routing_update(&pass.routed).unwrap();
            assert_eq!(candidate.pinned_send_taps(), &[0]);
            candidate
                .resolve_retained_routes(confirmed, pass.routed.strip_mutes())
                .unwrap();
            assert_eq!(candidate.graph().chains, confirmed.chains);
            assert_eq!(candidate.graph().sends, confirmed.sends);
            assert_eq!(candidate.graph().strips[1].gate, 0.0);
        }
        pass.undo_to(1);
        let mut candidate = pass.doc.live_mixer_routing_update(&pass.routed).unwrap();
        assert!(candidate.pinned_send_taps().is_empty());
        candidate
            .resolve_retained_routes(&post, pass.routed.strip_mutes())
            .unwrap();
        assert_eq!(candidate.graph(), &pre);
    }
}
