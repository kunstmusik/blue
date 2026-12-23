//! Coalesce adjacent route candidates, keeping gates and control writes
//! as ordering barriers. Never hold the UI lock
//! across compilation or native delivery.
use super::{DeliveryError, EngineSession, Live, Pending, ProjectDocument, Queue};
use crate::engine::Log;
use blue_data::project::{EngineLiveState, LiveEdit, LiveMixerRoutingStartup, LiveMixerStartup};
use blue_host::engine::EngineError;
use std::sync::{
    Arc, PoisonError,
    atomic::{AtomicU32, Ordering},
};

pub(super) type RoutedState = (Arc<LiveMixerRoutingStartup>, Arc<EngineLiveState>);

#[derive(Clone)]
pub(crate) enum MixerStartup {
    Effects(LiveMixerStartup),
    /// The routed startup, its fixed-effects fallback and the pass state
    /// with routed Sends, for use once routing is admitted.
    Routing(
        Arc<LiveMixerRoutingStartup>,
        LiveMixerStartup,
        Arc<EngineLiveState>,
    ),
}

impl MixerStartup {
    pub(crate) fn prepare(
        doc: &ProjectDocument,
        plan: &blue_data::project::EnginePlan,
    ) -> Option<Self> {
        let fixed = doc.prepare_live_mixer_startup(plan).ok()?;
        let routing = doc.prepare_live_mixer_routing(plan).ok();
        Some(
            match routing.and_then(|r| Some((r.live_state(plan, doc).ok()?, r))) {
                Some((state, routing)) => Self::Routing(Arc::new(routing), fixed, Arc::new(state)),
                None => Self::Effects(fixed),
            },
        )
    }

    /// Take out the code `plan` left out of its own orchestra.
    pub(in crate::engine) fn leave_out(&mut self, plan: &blue_data::project::EnginePlan) {
        match self {
            Self::Effects(fixed) => plan.stub_closed_effects(&mut fixed.csd_text),
            Self::Routing(routing, fixed, _) => {
                plan.stub_closed_effects(&mut Arc::make_mut(routing).csd_text);
                plan.stub_closed_effects(&mut fixed.csd_text);
            }
        }
    }

    // UnsupportedCapability is conclusive before Play. Never retry a
    // timeout, performer failure or ambiguous reply on a new engine.
    pub(in crate::engine) fn admit<T>(
        &mut self,
        mut start: impl FnMut(&Self) -> Result<T, EngineError>,
    ) -> Result<T, EngineError> {
        let result = start(self);
        if let Err(EngineError::UnsupportedCapability(_)) = result
            && let Self::Routing(_, fixed, _) = self
        {
            *self = Self::Effects(fixed.clone());
            return start(self);
        }
        result
    }
}

#[derive(Default)]
pub(super) enum Mailbox {
    #[default]
    Closed,
    Active(Option<Box<ProjectDocument>>),
}

impl Mailbox {
    pub(super) fn retire(&mut self) -> bool {
        matches!(std::mem::take(self), Self::Active(Some(_)))
    }
}

pub(super) struct RoutingUpdate {
    layout: Arc<LiveMixerRoutingStartup>,
    document: Box<ProjectDocument>,
    desired: Arc<AtomicU32>,
    gate: bool,
    barrier: bool,
}

impl Live {
    pub(super) fn commit_mixer(
        &mut self,
        doc: &ProjectDocument,
        kind: LiveEdit,
    ) -> Result<(), String> {
        if doc.document_id() != self.plan.document || self.revision >= doc.revision() {
            return Err("Stale live mixer edit.".into());
        }
        let routing = self.queue.routing();
        let next = match (kind, &routing) {
            (
                LiveEdit::MixerRouting
                | LiveEdit::MixerEffects
                | LiveEdit::MixerSendAmount
                | LiveEdit::MixerSendEnabled
                | LiveEdit::Bypass
                | LiveEdit::Gates,
                Some(startup),
            ) => startup.installed_controls(&self.plan, doc),
            (LiveEdit::MixerEffects, None) => self.plan.running_state(doc),
            _ => return Err("This change requires a different mixer layout.".into()),
        };
        let snapshot = Box::new(doc.clone());
        let mut desired = self.queue.lock();
        if desired.epoch != self.epoch || !matches!(desired.mixer, Mailbox::Active(_)) {
            return Err("This pass cannot change the live mixer.".into());
        }
        if let Some(layout) = routing {
            // An unconfirmed mute must never be superseded by a later insert
            // or overtaken by a gain increase. Bound the retained snapshots.
            let mut gate = kind == LiveEdit::Gates;
            let barrier = gate || kind == LiveEdit::MixerSendEnabled;
            let mut replace = !barrier
                && matches!(desired.pending.back(), Some(Pending::Routing(previous)) if !previous.barrier);
            let routes = |desired: &super::Desired| {
                desired
                    .pending
                    .iter()
                    .filter(|p| matches!(p, Pending::Routing(_)))
                    .count()
            };
            // Each update holds the whole desired route, so a slow engine
            // only needs the newest. Drop one that the next update follows
            // directly, so no write moves across a route change.
            if !replace && routes(&desired) >= 4 {
                let count = desired.pending.len();
                let routing = |i| matches!(desired.pending.get(i), Some(Pending::Routing(_)));
                let superseded =
                    (0..count).find(|&i| routing(i) && (i + 1 == count || routing(i + 1)));
                if let Some(index) = superseded
                    && let Some(Pending::Routing(dropped)) = desired.pending.remove(index)
                {
                    gate |= dropped.gate;
                }
            }
            if !replace && desired.pending.len() >= 128 {
                return Err("Too many pending live controls.".into());
            }
            if barrier {
                desired.routing_fence = None;
            }
            let fence = desired
                .routing_fence
                .get_or_insert_with(Default::default)
                .clone();
            fence.store(doc.revision(), Ordering::Release);
            replace &= matches!(desired.pending.back(), Some(Pending::Routing(_)));
            let update = Pending::Routing(RoutingUpdate {
                layout,
                document: snapshot,
                gate,
                barrier: barrier || gate,
                desired: fence,
            });
            if barrier {
                desired.routing_fence = None;
            }
            if replace {
                *desired.pending.back_mut().unwrap() = update;
            } else {
                desired.pending.push_back(update);
            }
        } else {
            desired
                .mixer_revision
                .store(doc.revision(), Ordering::Release);
            desired.mixer = Mailbox::Active(Some(snapshot));
        }
        desired.changed |= desired.preview.take().is_some();
        self.revision = doc.revision();
        self.routed = None;
        // Unsupported inserts can introduce new bindings. Undo may return
        // to the startup set. Keep controls fenced until that happens.
        self.bindings_current = next.is_ok();
        // The route owner publishes gates and Sends from the document. Values
        // the writer owns stay to be handed over by the next control commit.
        self.state = Arc::new(match next {
            Ok(next) => next,
            Err(_) => self.state.at_revision(doc.revision()),
        });
        Ok(())
    }
}

impl Queue {
    /// This pass will try to admit a live mixer.
    pub(in crate::engine) fn await_mixer(&self) {
        self.lock().awaiting_mixer = true;
    }

    /// It plays with the ordinary writer after all.
    pub(in crate::engine) fn abandon_mixer(&self) {
        let mut state = self.lock();
        state.awaiting_mixer = false;
        state.unadmitted = None;
    }

    /// The admitted routing. Switches made before admission can't reach it as
    /// ordinary writes, so meanwhile keep the newest project for it to
    /// publish. One lock, so admission can't fall between the two.
    pub(super) fn routing_or_remember(
        &self,
        doc: &ProjectDocument,
        kind: LiveEdit,
    ) -> Option<Arc<LiveMixerRoutingStartup>> {
        let mut state = self.lock();
        let switch = matches!(
            kind,
            LiveEdit::Gates
                | LiveEdit::Bypass
                | LiveEdit::MixerSendEnabled
                | LiveEdit::MixerSendAmount
        );
        if state.awaiting_mixer && (switch || state.unadmitted.is_some()) {
            state.unadmitted = Some(Box::new(doc.clone()));
            #[cfg(test)]
            {
                state.snapshots += 1;
            }
        }
        state.routing.clone()
    }

    pub(super) fn routing(&self) -> Option<Arc<LiveMixerRoutingStartup>> {
        self.lock().routing.clone()
    }

    pub(in crate::engine) fn activate_mixer(&self, startup: &MixerStartup) {
        let mut state = self.lock();
        state.awaiting_mixer = false;
        let unadmitted = state.unadmitted.take();
        let MixerStartup::Routing(route, ..) = startup else {
            if let Some(document) = &unadmitted {
                state
                    .mixer_revision
                    .store(document.revision(), Ordering::Release);
            }
            state.mixer = Mailbox::Active(unadmitted);
            return;
        };
        state.routing = Some(route.clone());
        state.mixer = Mailbox::Active(None);
        // The route owner publishes gates and Sends, not the ordinary writer.
        for edit in &mut state.pending {
            if let Pending::Controls(update) = edit {
                update.gates = None;
                update.values.retain(|value| !route.owns_send(&value.owner));
            }
        }
        if let Some(document) = unadmitted {
            let desired = state.routing_fence.get_or_insert_with(Default::default);
            let desired = desired.clone();
            desired.store(document.revision(), Ordering::Release);
            state.routing_fence = None;
            state.pending.push_back(Pending::Routing(RoutingUpdate {
                layout: route.clone(),
                document,
                desired,
                gate: true,
                barrier: true,
            }));
            state.changed = true;
        }
    }

    pub(in crate::engine) fn flush_mixer(
        &self,
        startup: &MixerStartup,
        session: &mut EngineSession,
        log: &Log,
    ) -> Result<(), String> {
        let desired = self.lock().mixer_revision.clone();
        match startup {
            MixerStartup::Effects(layout) => self.deliver_mixer(
                |doc| doc.live_mixer_candidate(layout),
                log,
                |revision, candidate| session.publish_current_mixer(revision, candidate, desired),
            ),
            MixerStartup::Routing(..) => Ok(()),
        }
    }

    pub(super) fn deliver_routing(
        &self,
        update: RoutingUpdate,
        session: &mut EngineSession,
        log: &Log,
    ) -> Result<(), DeliveryError> {
        self.deliver_routing_with(update, log, |candidate, desired| {
            session.publish_current_routing_and_effect(candidate, desired)
        })
    }

    fn deliver_routing_with(
        &self,
        update: RoutingUpdate,
        log: &Log,
        publish: impl FnOnce(
            blue_data::project::LiveMixerRoutingCandidate,
            Arc<AtomicU32>,
        ) -> Result<Option<blue_host::engine::MixerApplied>, DeliveryError>,
    ) -> Result<(), DeliveryError> {
        let RoutingUpdate {
            layout,
            document,
            desired,
            gate,
            ..
        } = update;
        let revision = document.revision();
        if desired.load(Ordering::Acquire) != revision {
            return Ok(());
        }
        let outcome = document
            .live_mixer_routing_update(&layout)
            .map_err(|error| DeliveryError::InvalidInput(error.to_string()))
            .and_then(|candidate| {
                let sends = candidate
                    .graph()
                    .sends
                    .iter()
                    .map(|send| (send.token, send.amount))
                    .collect();
                publish(candidate, desired.clone()).map(|applied| (applied, sends))
            });
        // What the engine applied is audible even if a newer edit superseded it.
        let outcome = outcome.map(|(applied, sends)| {
            if applied.is_some() {
                self.lock().applied_routed = Some(sends);
            }
            applied
        });
        if desired.load(Ordering::Acquire) != revision
            && !matches!(outcome, Err(DeliveryError::Unresolved(_)))
        {
            return Ok(());
        }
        // A refused gate change keeps the previous mix and is reported below.
        if gate && let Err(error @ DeliveryError::Unresolved(_)) = outcome {
            return Err(DeliveryError::Unresolved(EngineError::Performance(
                format!(
                    "Could not confirm the mixer gates at revision {revision}. Playback stopped. {error}"
                ),
            )));
        }
        self.report_mixer(revision, outcome, log)
    }

    fn deliver_mixer<T, E: std::fmt::Display>(
        &self,
        prepare: impl FnOnce(&ProjectDocument) -> Result<T, E>,
        log: &Log,
        publish: impl FnOnce(u32, T) -> Result<Option<blue_host::engine::MixerApplied>, DeliveryError>,
    ) -> Result<(), String> {
        let snapshot = match &mut self.lock().mixer {
            Mailbox::Active(slot) => slot.take(),
            _ => None,
        };
        let Some(doc) = snapshot else { return Ok(()) };
        let revision = doc.revision();
        let candidate = prepare(&doc);
        if !matches!(self.lock().mixer, Mailbox::Active(None)) {
            return Ok(());
        }
        let outcome = candidate
            .map_err(|e| DeliveryError::InvalidInput(e.to_string()))
            .and_then(|candidate| publish(revision, candidate));
        if !matches!(outcome, Err(DeliveryError::Unresolved(_)))
            && !matches!(self.lock().mixer, Mailbox::Active(None))
        {
            return Ok(());
        }
        self.report_mixer(revision, outcome, log).map_err(|error| {
            format!("Unconfirmed live mixer revision {revision}. {error} Play again.")
        })
    }

    fn report_mixer(
        &self,
        revision: u32,
        outcome: Result<Option<blue_host::engine::MixerApplied>, DeliveryError>,
        log: &Log,
    ) -> Result<(), DeliveryError> {
        match outcome {
            Ok(receipt) => {
                let detail = receipt.map_or_else(
                    || "audio unchanged".to_string(),
                    |applied| {
                        format!(
                            "audible revision {} at frame {}",
                            applied.audible_revision, applied.sample_frame
                        )
                    },
                );
                log.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .notice(format!("Live mixer revision {revision} · {detail}"));
            }
            Err(error @ DeliveryError::Unresolved(_)) => return Err(error),
            Err(error) => {
                self.lock().notice = Some(format!(
                    "Live mixer revision {revision} was not applied. {error} The previous mix continues. Play again to hear committed edits."
                ))
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blue_data::project::{EffectEdit, LiveEdit, MixerEdit, MixerTap, ProjectOperation};

    #[test]
    fn only_a_capability_refusal_can_fall_back_to_fixed_effects() {
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../rust/fixtures/automation-gain.blue").replace(
            "<channel>\n      <name>Master</name>", r#"<channelList list="subChannels"><channel><name>Return</name><outChannel>Master</outChannel><level>-12</level></channel></channelList><channel><name>Master</name>"#);
        assert!(doc.load_xml(&xml, "mix.blue", "test").ok);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let mut startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let mut attempts = 0;
        let error = startup.admit::<()>(|_| {
            attempts += 1;
            Err(EngineError::Timeout("start"))
        });
        assert!(error.is_err());
        assert_eq!(attempts, 1);
        startup
            .admit(|layout| {
                attempts += 1;
                match layout {
                    MixerStartup::Routing(..) => Err(EngineError::UnsupportedCapability("routing")),
                    MixerStartup::Effects(fixed) => {
                        assert!(fixed.matches_plan(&plan));
                        Ok(())
                    }
                }
            })
            .unwrap();
        assert_eq!(attempts, 3);
        assert!(matches!(startup, MixerStartup::Effects(_)));
    }

    // Filling Blue Engine's 128-write queue takes about a second, one round
    // trip at a time, and Csound allows no control period over one second. From
    // 7 to 16 seconds of audio the instrument therefore holds each block for
    // BLOCK of wall time, and the last writes wait until shortly before the
    // next block, so the restore gets through before Delivery gives up at the
    // production drain cadence.
    #[test]
    #[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
    fn a_send_refused_by_the_full_engine_queue_returns_to_its_committed_level() {
        use crate::engine::{Player, live::Delivery};
        use blue_host::engine::{EngineConfig, MixerRouteControlKind, ProjectOutput};
        use std::time::{Duration, Instant};

        const RATE: u64 = 44_100;
        const KSMPS: u64 = 44_100;
        const BLOCK: f64 = 1.5;
        let xml = include_str!("../../../../../rust/fixtures/live-send-study.blue")
            .replace("<ksmps>64</ksmps>", &format!("<ksmps>{KSMPS}</ksmps>"))
            .replace(
                "<csoundBeats>6</csoundBeats>",
                "<csoundBeats>60</csoundBeats>",
            )
            .replace("i1 0 6", "i1 0 60")
            .replace(
                "aTone poscil",
                &format!(
                    "kTime times\nkStart rtclock\nwait:\nkNow rtclock\n\
                     if kTime &gt;= 7 &amp;&amp; kTime &lt; 16 &amp;&amp; \
                     kNow - kStart &lt; {BLOCK} kgoto wait\naTone poscil"
                ),
            );
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "sends.blue", "full-queue").ok);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Routing(layout, ..) = &startup else {
            panic!("the Send study uses routed playback");
        };
        // The routed state, as `routed_send_previews_precede_commit...` builds it.
        let live = Live::new(plan.clone(), layout.live_state(&plan, &doc).unwrap());
        let queue = live.queue();
        let mut player = Player::default();
        player.live = Some(live);
        player.position = Some(0.5);
        let send = doc.mixer_snapshot().channels[0].post[0].clone();
        let token = layout.send_token(&send.id).unwrap();
        let target = |amount| {
            let parameter = send.send.as_ref().unwrap().parameter_id.clone();
            vec![(send.id.clone(), parameter, amount)]
        };

        let dir = tempfile::tempdir().unwrap();
        let capture = dir.path().join("send.pcm");
        let mut config = EngineConfig::new(
            crate::engine::executable().unwrap(),
            std::env::var_os("BLUE_ZMQ_LIBRARY").unwrap().into(),
        );
        config.project = Some(ProjectOutput::default());
        config.capture_path = Some(capture.clone());
        config.paced_capture = true;
        let mut session = EngineSession::start_live_routing(config, &plan, layout, 1).unwrap();
        queue.activate_mixer(&startup);
        let log = Log::default();
        let mut delivery = Delivery::default();
        let render = |session: &mut EngineSession, seconds: f64| {
            let end = session.state().unwrap().sample_frames + (seconds * RATE as f64) as u64;
            let deadline = Instant::now() + Duration::from_secs(40);
            while session.state().unwrap().sample_frames < end {
                assert!(Instant::now() < deadline, "the engine stopped rendering");
                std::thread::sleep(Duration::from_millis(16));
            }
        };
        render(&mut session, 4.0);

        let preview = player
            .preview(&plan.document, plan.revision, target(1.0))
            .unwrap();
        delivery.flush(&plan, &queue, &mut session, &log).unwrap();
        assert_eq!(delivery.sounding_routed[&token], 1.0);
        render(&mut session, 3.0);

        let fill = |session: &mut EngineSession, writes| {
            (0..writes).any(|_| {
                match session.write_mixer_routing_control(token, MixerRouteControlKind::Send, 0.9) {
                    Ok(()) => false,
                    Err(DeliveryError::Rejected(reason)) => {
                        assert!(reason.contains("queue is full"), "{reason}");
                        true
                    }
                    Err(error) => panic!("{error}"),
                }
            })
        };
        // A block can still empty the queue between the fill and the preview
        // write, so repeat until Delivery itself is refused.
        let mut full_queues = 0;
        let mut amount = 1.0;
        let deadline = Instant::now() + Duration::from_secs(30);
        while delivery.refused.is_none() {
            assert!(Instant::now() < deadline, "Delivery was never refused");
            amount = if amount == 1.0 { 0.8 } else { 1.0 };
            assert!(preview.update(target(amount)));
            let frames = session.state().unwrap().sample_frames;
            while session.state().unwrap().sample_frames == frames {
                assert!(Instant::now() < deadline, "the engine stopped rendering");
            }
            let block = Instant::now();
            assert!(!fill(&mut session, 120), "the queue was not empty");
            std::thread::sleep(
                Duration::from_secs_f64(BLOCK)
                    .saturating_sub(block.elapsed() + Duration::from_millis(180)),
            );
            full_queues += usize::from(fill(&mut session, 16));
            delivery.flush(&plan, &queue, &mut session, &log).unwrap();
        }
        let notice = queue.take_notice().expect("the refusal notice");
        assert!(notice.contains("queue is full"), "{notice}");
        assert!(queue.lock().preview.is_none());

        let mut refused_restores = 0;
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            delivery.flush(&plan, &queue, &mut session, &log).unwrap();
            if delivery.refused.is_none() {
                break;
            }
            refused_restores += 1;
            assert!(Instant::now() < deadline, "the Send was never restored");
            std::thread::sleep(Duration::from_millis(16));
        }
        assert_eq!(queue.take_notice(), None, "the restore was abandoned");
        assert_eq!(delivery.sounding_routed, delivery.committed_routed);
        assert_eq!(delivery.sounding_routed[&token], 0.25);
        render(&mut session, 12.0);
        // Cleanup allows 500 ms and STOP waits for the current block, so send
        // it late in a one-second block.
        render(&mut session, 0.5);
        std::thread::sleep(Duration::from_millis(700));
        session.stop().unwrap();

        // Left-channel peak of each tenth of a second.
        let bytes = std::fs::read(&capture).unwrap();
        assert_eq!(&bytes[..8], b"BLUEMAST");
        let (frames, _) = bytes[16..].as_chunks::<16>();
        let peaks: Vec<f64> = frames
            .as_chunks::<{ RATE as usize / 10 }>()
            .0
            .iter()
            .map(|window| {
                window.iter().fold(0.0, |peak: f64, frame| {
                    peak.max(f64::from_le_bytes(frame[..8].try_into().unwrap()).abs())
                })
            })
            .collect();
        let steady = |section: &[f64]| {
            let low = section.iter().copied().fold(f64::MAX, f64::min);
            let high = section.iter().copied().fold(0.0, f64::max);
            assert!(high - low < 1e-4, "unsteady level {low}..{high}");
            high
        };
        let reference = steady(&peaks[3..30]);
        let loudest = peaks.iter().copied().fold(0.0, f64::max);
        let last = steady(&peaks[peaks.len() - 10..]);
        println!(
            "reference {reference:.6} loudest {loudest:.6} final {last:.6}, \
             {full_queues} full queues, {refused_restores} refused restores"
        );
        // 0.16 sine, dry plus Send into Master at -6 dB.
        let expected = |send: f64| 0.16 * (1.0 + send) * 10_f64.powf(-6.0 / 20.0);
        assert!(full_queues > 0);
        assert!((reference - expected(0.25)).abs() < 1e-4);
        assert!(loudest > expected(0.9) - 1e-4, "the preview never sounded");
        assert!((last - reference).abs() < 1e-5);
    }

    #[test]
    fn routed_gates_and_manual_levels_keep_edit_order() {
        use crate::engine::live::{Delivery, Write};

        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../rust/fixtures/automation-gain.blue").replace(
            "<channel>\n      <name>Master</name>",
            r#"<channelList list="subChannels"><channel><name>Return</name><outChannel>Master</outChannel><level>-12</level></channel></channelList><channel><name>Master</name>"#,
        );
        assert!(doc.load_xml(&xml, "mix.blue", "ordered-routing").ok);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
        let queue = live.queue();
        queue.activate_mixer(&MixerStartup::prepare(&doc, &plan).unwrap());
        let source = doc.mixer_snapshot().channels[0].id.clone();
        let gate = |muted| MixerEdit::SetChannelGates {
            target: source.clone(),
            muted: Some(muted),
            solo: None,
        };
        let level = |level| MixerEdit::SetChannelLevel {
            target: source.clone(),
            level,
        };
        for edit in [level(-12.0), gate(true), level(-3.0), gate(false)] {
            let patch = doc.mixer_patch(edit);
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            live.commit(&doc, change.inverse.live_edit().unwrap())
                .unwrap();
        }
        let mut writes = Vec::new();
        Delivery::default()
            .drain(&plan, &queue, |write| {
                match write {
                    Write::Controls(values) => writes.push(values[0].1),
                    Write::Routing(update) => {
                        assert_eq!(
                            update.desired.load(Ordering::Acquire),
                            update.document.revision()
                        );
                        let graph = update
                            .document
                            .live_mixer_routing_candidate(&update.layout)
                            .unwrap();
                        writes.push(graph.strips[0].gate);
                    }
                    _ => panic!("unexpected write"),
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(writes, [-12.0, 0.0, -3.0, 1.0]);

        let unsupported = MixerEdit::AddEffect {
            channel: doc.mixer_snapshot().channels.last().unwrap().id.clone(),
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Unsupported".into(),
                inputs: 2,
                outputs: 2,
                modern: false,
                code: "aout1 = ain1 + ain2 * 0.5\naout2 = ain2".into(),
                comments: String::new(),
            }],
        };
        for edit in [gate(true), unsupported, gate(false), level(0.0)] {
            let patch = doc.mixer_patch(edit);
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            live.commit(&doc, change.inverse.live_edit().unwrap())
                .unwrap();
        }
        let mut gates = Vec::new();
        let result = Delivery::default().drain(&plan, &queue, |write| {
            let Write::Routing(update) = write else {
                panic!("gain overtook unconfirmed gate")
            };
            assert_eq!(
                update.desired.load(Ordering::Acquire),
                update.document.revision()
            );
            if update.gate {
                let candidate = update.document.live_mixer_routing_candidate(&update.layout);
                if candidate.is_err() {
                    return Err(DeliveryError::Rejected("gate refused".into()));
                }
                gates.push(candidate.unwrap().strips[0].gate);
            }
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(gates, [0.0]);
    }

    #[test]
    fn committed_master_insert_reject_undo_redo_and_pass_fences() {
        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../rust/fixtures/automation-gain.blue"),
                "gain.blue",
                "test"
            )
            .ok
        );
        let channel = doc.mixer_snapshot().channels.last().unwrap().id.clone();
        let insert = |doc: &mut ProjectDocument, code: &str| {
            let patch = doc.mixer_patch(MixerEdit::AddEffect {
                channel: channel.clone(),
                tap: MixerTap::Post,
                edits: vec![EffectEdit::Definition {
                    name: "Stereo processor".into(),
                    inputs: 2,
                    outputs: 2,
                    modern: false,
                    code: code.into(),
                    comments: String::new(),
                }],
            });
            doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap()
        };
        insert(&mut doc, "aout1 = ain1 * 0.25\naout2 = ain2 * 0.5");
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let admitted = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Effects(startup) = &admitted else {
            panic!("Master Post uses fixed effects playback");
        };
        assert_eq!(startup.initial().processors.len(), 1);
        let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
        let queue = live.queue();
        let log = Log::default();
        let change = insert(&mut doc, "aout1 = ain2\naout2 = ain1");
        let kind = change.inverse.live_edit().unwrap();
        assert_eq!(kind, LiveEdit::MixerEffects);
        assert!(live.commit(&doc, kind).is_err());
        queue.activate_mixer(&admitted);
        live.commit(&doc, kind).unwrap();
        assert!(live.commit(&doc, kind).is_err());
        queue
            .deliver_mixer(
                |doc| doc.live_mixer_candidate(startup),
                &log,
                |revision, candidate| {
                    assert_eq!(revision, doc.revision());
                    assert_eq!(candidate.processors.len(), 2);
                    assert_eq!(candidate.processors[0], startup.initial().processors[0]);
                    Err(DeliveryError::Rejected("test refusal".into()))
                },
            )
            .unwrap();
        assert!(queue.take_notice().unwrap().contains("test refusal"));
        let redo = doc.replay(&change.inverse).unwrap();
        live.commit(&doc, redo.inverse.live_edit().unwrap())
            .unwrap();
        queue
            .deliver_mixer(
                |doc| doc.live_mixer_candidate(startup),
                &log,
                |_, candidate| {
                    assert_eq!(&candidate, startup.initial());
                    Ok(None)
                },
            )
            .unwrap();
        let undo = doc.replay(&redo.inverse).unwrap();
        live.commit(&doc, undo.inverse.live_edit().unwrap())
            .unwrap();
        let target = doc.mixer_snapshot().channels.last().unwrap().post[1]
            .id
            .clone();
        let op = MixerEdit::MoveEntry {
            target: target.clone(),
            tap: MixerTap::Post,
            index: 0,
        };
        let mut movement = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(op)))
            .unwrap()
            .unwrap();
        for i in 0..3 {
            if i > 0 {
                movement = doc.replay(&movement.inverse).unwrap();
            }
            let kind = movement.inverse.live_edit().unwrap();
            assert_eq!(kind, LiveEdit::MixerEffects);
            live.commit(&doc, kind).unwrap();
            queue
                .deliver_mixer(
                    |doc| doc.live_mixer_candidate(startup),
                    &log,
                    |_, candidate| {
                        assert_eq!(candidate.processors[usize::from(i == 1)].key, target);
                        Ok(None)
                    },
                )
                .unwrap();
        }
        let undo = doc.replay(&movement.inverse).unwrap();
        live.commit(&doc, undo.inverse.live_edit().unwrap())
            .unwrap();
        queue.finish_pass().unwrap();
        // An insert order change is structural: the retired pass refuses it.
        let redo = doc.replay(&undo.inverse).unwrap();
        assert!(
            live.commit(&doc, redo.inverse.live_edit().unwrap())
                .is_err()
        );
    }

    #[test]
    fn rejected_parameterized_paste_preserves_the_installed_fader() {
        let mut source = ProjectDocument::default();
        assert!(
            source
                .load_xml(
                    include_str!("../../../../../rust/fixtures/mixer-insert-study.blue"),
                    "source.blue",
                    "source"
                )
                .ok
        );
        let key = source.mixer_snapshot().channels.last().unwrap().pre[0]
            .id
            .clone();
        let effect = source.copy_effect(&key).unwrap();
        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../rust/fixtures/automation-gain.blue"),
                "gain.blue",
                "test"
            )
            .ok
        );
        let channel = doc.mixer_snapshot().channels.last().unwrap().id.clone();
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let admitted = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Effects(startup) = &admitted else {
            panic!()
        };
        let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
        let queue = live.queue();
        queue.activate_mixer(&admitted);
        let paste = MixerEdit::PasteEffect {
            channel: channel.clone(),
            tap: MixerTap::Post,
            after: None,
            effect: doc.detached_effect_transfer(&effect.xml()).unwrap(),
        };
        let change = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(paste)))
            .unwrap()
            .unwrap();
        assert!(plan.live_state(&doc).is_err());
        assert!(doc.live_mixer_candidate(startup).is_err());
        live.commit(&doc, change.inverse.live_edit().unwrap())
            .unwrap();
        assert!(live.bindings_current);
        let level = MixerEdit::SetChannelLevel {
            target: channel,
            level: -12.,
        };
        let change = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(level)))
            .unwrap()
            .unwrap();
        live.commit(&doc, change.inverse.live_edit().unwrap())
            .unwrap();
        assert!(live.bindings_current);
    }
    #[test]
    fn ordered_send_bypass_and_fader_share_one_route_owner() {
        use crate::engine::live::{Delivery, Write};

        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../rust/fixtures/live-send-study.blue"),
                "sends.blue",
                "ordered-sends",
            )
            .ok
        );
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
        let queue = live.queue();
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        assert!(matches!(startup, MixerStartup::Routing(..)));
        queue.activate_mixer(&startup);
        let channels = doc.mixer_snapshot().channels;
        let send = &channels[0].post[0];
        let entry = send.id.clone();
        for edit in [
            MixerEdit::SetSendAmount {
                target: entry.clone(),
                amount: 0.5,
            },
            MixerEdit::SetEntryEnabled {
                target: entry.clone(),
                enabled: false,
            },
            MixerEdit::SetChannelLevel {
                target: channels[0].id.clone(),
                level: -12.0,
            },
            MixerEdit::SetEntryEnabled {
                target: entry.clone(),
                enabled: true,
            },
            MixerEdit::SetSendDestination {
                target: entry,
                destination: channels[2].id.clone(),
            },
        ] {
            let change = doc
                .submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
                .unwrap()
                .unwrap();
            live.commit(&doc, change.inverse.live_edit().unwrap())
                .unwrap();
        }
        assert!(
            live.state
                .manual_preview(&send.id, &send.send.as_ref().unwrap().parameter_id, 0.75)
                .is_err()
        );
        let mut writes = Vec::new();
        Delivery::default()
            .drain(&plan, &queue, |write| {
                match write {
                    Write::Controls(values) => writes.push((0, values[0].1)),
                    Write::Routing(update) => {
                        assert_eq!(
                            update.desired.load(Ordering::Acquire),
                            update.document.revision()
                        );
                        let graph = update
                            .document
                            .live_mixer_routing_candidate(&update.layout)
                            .unwrap();
                        let send = graph.sends[0];
                        writes.push((
                            send.destination,
                            if send.enabled { send.amount } else { 0.0 },
                        ));
                    }
                    _ => panic!("unexpected write"),
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(writes, [(1, 0.5), (1, 0.0), (0, -12.0), (1, 0.5), (2, 0.5)]);
    }
    #[test]
    fn first_automation_edit_after_route_admission_keeps_bindings() {
        use crate::engine::live::Delivery;
        use blue_data::project::AutomationEdit;

        let xml = include_str!("../../../../../rust/fixtures/live-send-study.blue").replace(
            r#"<soundLayer name="Layer 1">"#,
            r#"<soundLayer name="Layer 1" automationSelectedIndex="0"><parameterId>study-gain</parameterId>"#,
        );
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "sends.blue", "route-automation").ok);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        assert!(matches!(startup, MixerStartup::Routing(..)));
        let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
        let queue = live.queue();
        queue.activate_mixer(&startup);

        let binding = plan
            .controls
            .iter()
            .find(|control| control.parameter_id == "study-gain")
            .unwrap();
        let patch = doc.automation_patch(
            doc.automation_snapshot().layers[0].id.clone(),
            AutomationEdit::Color {
                owner: binding.owner.clone(),
                id: binding.parameter_id.clone(),
                color: 0x3399ff,
            },
        );
        let change = doc
            .submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
        assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Automation));
        live.commit(&doc, LiveEdit::Automation).unwrap();
        assert_eq!(live.revision, doc.revision());
        Delivery::default()
            .drain(&plan, &queue, |_| panic!("color sends no engine write"))
            .unwrap();
        assert!(queue.take_notice().is_none());
        let patch = doc.mixer_patch(MixerEdit::SetSendAmount {
            target: doc.mixer_snapshot().channels[0].post[0].id.clone(),
            amount: 0.5,
        });
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        live.commit(&doc, change.inverse.live_edit().unwrap())
            .unwrap();
        let mut sent = false;
        Delivery::default()
            .drain(&plan, &queue, |write| {
                let crate::engine::live::Write::Routing(update) = write else {
                    panic!("expected a routing revision")
                };
                let graph = update
                    .document
                    .live_mixer_routing_candidate(&update.layout)
                    .unwrap();
                assert_eq!(graph.sends[0].amount, 0.5);
                sent = true;
                Ok(())
            })
            .unwrap();
        assert!(sent);
        assert!(queue.take_notice().is_none());
        queue.finish_pass().unwrap();
    }

    #[test]
    fn routed_send_previews_precede_commit_respect_barriers_restore_and_handle_refusal() {
        use crate::engine::live::{Delivery, Write};

        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../rust/fixtures/live-send-study.blue"),
                "sends.blue",
                "routed-send-preview",
            )
            .ok
        );
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Routing(routing, ..) = &startup else {
            panic!("expected routing startup");
        };
        let mut player = crate::engine::Player::default();
        let live = Live::new(plan.clone(), routing.live_state(&plan, &doc).unwrap());
        let queue = live.queue();
        queue.activate_mixer(&startup);
        player.live = Some(live);
        player.position = Some(0.5);

        let channels = doc.mixer_snapshot().channels;
        let send = &channels[0].post[0];
        let owner = send.id.clone();
        let param = send.send.as_ref().unwrap().parameter_id.clone();
        let token = routing.send_token(&owner).unwrap();
        let committed = routing.graph.sends[0].amount;
        assert_ne!(committed, 0.75);

        let mut delivery = Delivery::default();
        let mut events = Vec::new();

        // 1. Preview then cancel restores committed amount.
        let drag = player
            .preview(
                &plan.document,
                doc.revision(),
                vec![(owner.clone(), param.clone(), 0.75)],
            )
            .unwrap();
        delivery
            .drain(&plan, &queue, |write| {
                match write {
                    Write::RoutingControl(t, v) => events.push(("control", t, v)),
                    other => panic!("unexpected write: {:?}", std::mem::discriminant(&other)),
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(events, [("control", token, 0.75)]);
        drop(drag);
        delivery
            .drain(&plan, &queue, |write| {
                match write {
                    Write::RoutingControl(t, v) => events.push(("restore", t, v)),
                    other => panic!("unexpected write: {:?}", std::mem::discriminant(&other)),
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(
            events,
            [("control", token, 0.75), ("restore", token, committed)]
        );

        // 2. Preview then commit: preview control write precedes committed routing revision.
        events.clear();
        let _drag = player
            .preview(
                &plan.document,
                doc.revision(),
                vec![(owner.clone(), param.clone(), 0.6)],
            )
            .unwrap();
        delivery
            .drain(&plan, &queue, |write| {
                let Write::RoutingControl(t, v) = write else {
                    panic!("expected preview control write");
                };
                events.push(("preview", t, v));
                Ok(())
            })
            .unwrap();
        let patch = doc.mixer_patch(MixerEdit::SetSendAmount {
            target: owner.clone(),
            amount: 0.85,
        });
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
        delivery
            .drain(&plan, &queue, |write| {
                let Write::Routing(update) = write else {
                    panic!("expected routing revision");
                };
                let graph = update
                    .document
                    .live_mixer_routing_candidate(&update.layout)
                    .unwrap();
                events.push(("commit", graph.sends[0].token, graph.sends[0].amount));
                queue.record_applied_routed(&graph);
                Ok(())
            })
            .unwrap();
        assert_eq!(events, [("preview", token, 0.6), ("commit", token, 0.85)]);

        // 3. Barrier exclusion: queued gate or Send toggle blocks preview writes until confirmed.
        events.clear();
        let gate_patch = doc.mixer_patch(MixerEdit::SetChannelGates {
            target: channels[0].id.clone(),
            muted: Some(true),
            solo: None,
        });
        let gate_change = doc
            .submit(ProjectOperation::Mixer(gate_patch))
            .unwrap()
            .unwrap();
        player.reconcile(Some((&doc, gate_change.inverse.live_edit().unwrap())));
        let _after_gate = player
            .preview(
                &plan.document,
                doc.revision(),
                vec![(owner.clone(), param.clone(), 0.4)],
            )
            .unwrap();
        // Also simulate a preview arriving while a barrier is still pending.
        assert!(queue.has_pending());
        // Deliver the gate barrier; while a second barrier is queued mid-drain,
        // the preview must NOT overtake either barrier, and once both confirm,
        // the next drain delivers the preview.
        let mut queued_second = false;
        let mut saw_preview_before_barrier = false;
        delivery
            .drain(&plan, &queue, |write| {
                match write {
                    Write::Routing(update) => {
                        assert!(update.gate);
                        let graph = update
                            .document
                            .live_mixer_routing_candidate(&update.layout)
                            .unwrap();
                        events.push(("gate", graph.sends[0].token, graph.strips[0].gate));
                        queue.record_applied_routed(&graph);
                        if !queued_second {
                            queued_second = true;
                            let unmute = doc.mixer_patch(MixerEdit::SetChannelGates {
                                target: channels[0].id.clone(),
                                muted: Some(false),
                                solo: None,
                            });
                            let change = doc
                                .submit(ProjectOperation::Mixer(unmute))
                                .unwrap()
                                .unwrap();
                            player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
                        }
                    }
                    Write::RoutingControl(t, v) => {
                        saw_preview_before_barrier = true;
                        events.push(("after-gate", t, v));
                    }
                    _ => panic!("unexpected write"),
                }
                Ok(())
            })
            .unwrap();
        assert!(!saw_preview_before_barrier);
        assert_eq!(events, [("gate", token, 0.0)]);
        // Re-start preview after the mid-drain commit cleared the previous overlay,
        // confirm the second barrier, then verify the preview lands after it.
        let _after_unmute = player
            .preview(
                &plan.document,
                doc.revision(),
                vec![(owner.clone(), param.clone(), 0.4)],
            )
            .unwrap();
        delivery
            .drain(&plan, &queue, |write| {
                match write {
                    Write::Routing(update) => {
                        assert!(update.gate);
                        let graph = update
                            .document
                            .live_mixer_routing_candidate(&update.layout)
                            .unwrap();
                        events.push(("unmute", graph.sends[0].token, graph.strips[0].gate));
                        queue.record_applied_routed(&graph);
                    }
                    Write::RoutingControl(t, v) => events.push(("after-gate", t, v)),
                    _ => panic!("unexpected write"),
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(
            events,
            [
                ("gate", token, 0.0),
                ("unmute", token, 1.0),
                ("after-gate", token, 0.4)
            ]
        );

        // Same check for a Send toggle barrier.
        events.clear();
        let toggle_patch = doc.mixer_patch(MixerEdit::SetEntryEnabled {
            target: owner.clone(),
            enabled: false,
        });
        let toggle_change = doc
            .submit(ProjectOperation::Mixer(toggle_patch))
            .unwrap()
            .unwrap();
        player.reconcile(Some((&doc, toggle_change.inverse.live_edit().unwrap())));
        let _after_toggle = player
            .preview(
                &plan.document,
                doc.revision(),
                vec![(owner.clone(), param.clone(), 0.3)],
            )
            .unwrap();
        delivery
            .drain(&plan, &queue, |write| {
                match write {
                    Write::Routing(update) => {
                        assert!(update.barrier);
                        let graph = update
                            .document
                            .live_mixer_routing_candidate(&update.layout)
                            .unwrap();
                        events.push((
                            "toggle",
                            graph.sends[0].token,
                            f64::from(graph.sends[0].enabled),
                        ));
                        queue.record_applied_routed(&graph);
                    }
                    Write::RoutingControl(t, v) => events.push(("after-toggle", t, v)),
                    _ => panic!("unexpected write"),
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(
            events,
            [("toggle", token, 0.0), ("after-toggle", token, 0.3)]
        );

        // 4. Refused preview ends the preview with a notice, leaves history unchanged and stays alive.
        let revision_before = doc.revision();
        let _refused = player
            .preview(&plan.document, doc.revision(), vec![(owner, param, 0.2)])
            .unwrap();
        delivery
            .drain(&plan, &queue, |write| {
                assert!(matches!(write, Write::RoutingControl(_, 0.2)));
                Err(DeliveryError::Rejected("control refused".into()))
            })
            .unwrap();
        assert_eq!(doc.revision(), revision_before);
        assert!(queue.lock().preview.is_none());
        assert!(queue.take_notice().unwrap().contains("control refused"));
    }

    #[test]
    fn a_superseded_applied_revision_still_sets_the_amounts_a_restore_returns_to() {
        use crate::engine::live::{Delivery, Write};

        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../rust/fixtures/live-send-study.blue"),
                "sends.blue",
                "superseded-send",
            )
            .ok
        );
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Routing(routing, ..) = &startup else {
            panic!("expected routing startup");
        };
        let mut live = Live::new(plan.clone(), routing.live_state(&plan, &doc).unwrap());
        let queue = live.queue();
        queue.activate_mixer(&startup);
        let send = doc.mixer_snapshot().channels[0].post[0].clone();
        let parameter = send.send.as_ref().unwrap().parameter_id.clone();
        let amount = |doc: &mut ProjectDocument, live: &mut Live, amount| {
            let patch = doc.mixer_patch(MixerEdit::SetSendAmount {
                target: send.id.clone(),
                amount,
            });
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            live.commit(doc, change.inverse.live_edit().unwrap())
                .unwrap();
        };
        amount(&mut doc, &mut live, 0.85);

        let log = Log::default();
        let mut delivery = Delivery::default();
        // The engine applies 0.85 after a newer edit has already superseded it.
        delivery
            .drain(&plan, &queue, |write| {
                let Write::Routing(update) = write else {
                    panic!("expected a routing revision");
                };
                queue.deliver_routing_with(update, &log, |_, desired| {
                    amount(&mut doc, &mut live, 0.4);
                    Ok(Some(blue_host::engine::MixerApplied {
                        revision: desired.load(Ordering::Acquire),
                        audible_revision: 1,
                        sample_frame: 64,
                        order: 1,
                    }))
                })
            })
            .unwrap();
        // The newer revision is refused, so 0.85 remains the audible amount.
        delivery
            .drain(&plan, &queue, |write| {
                let Write::Routing(update) = write else {
                    panic!("expected a routing revision");
                };
                queue.deliver_routing_with(update, &log, |_, _| {
                    Err(DeliveryError::Rejected("routing refused".into()))
                })
            })
            .unwrap();
        assert!(queue.take_notice().unwrap().contains("routing refused"));

        let mut player = crate::engine::Player::default();
        player.live = Some(live);
        player.position = Some(0.5);
        let drag = player
            .preview(
                &plan.document,
                doc.revision(),
                vec![(send.id.clone(), parameter, 0.6)],
            )
            .unwrap();
        let mut writes = Vec::new();
        let mut record = |delivery: &mut Delivery| {
            delivery
                .drain(&plan, &queue, |write| {
                    let Write::RoutingControl(_, value) = write else {
                        panic!("expected a Send control write");
                    };
                    writes.push(value);
                    Ok(())
                })
                .unwrap();
        };
        record(&mut delivery);
        drop(drag);
        record(&mut delivery);
        assert_eq!(writes, [0.6, 0.85]);
    }

    fn routed() -> (ProjectDocument, Live, MixerStartup, String) {
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../rust/fixtures/live-send-study.blue");
        assert!(doc.load_xml(xml, "sends.blue", "routed").ok);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let MixerStartup::Routing(.., state) = &startup else {
            panic!("the Send study uses routed playback");
        };
        let live = Live::new(plan.clone(), state.as_ref().clone());
        live.queue().await_mixer();
        let source = doc.mixer_snapshot().channels[0].id.clone();
        (doc, live, startup, source)
    }

    fn mute(doc: &mut ProjectDocument, live: &mut Live, target: &str, muted: bool) {
        let patch = doc.mixer_patch(MixerEdit::SetChannelGates {
            target: target.into(),
            muted: Some(muted),
            solo: None,
        });
        doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        live.commit(doc, LiveEdit::Gates).unwrap();
    }

    fn queued_routes(live: &Live) -> Vec<(u32, bool)> {
        live.queue()
            .lock()
            .pending
            .iter()
            .filter_map(|edit| match edit {
                Pending::Routing(update) => Some((update.document.revision(), update.gate)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_gain_write_never_passes_an_earlier_route_change() {
        let (mut doc, mut live, startup, source) = routed();
        live.queue().activate_mixer(&startup);
        for press in 0..4 {
            mute(&mut doc, &mut live, &source, press % 2 == 0);
        }
        let patch = doc.mixer_patch(MixerEdit::SetChannelLevel {
            target: source.clone(),
            level: 3.,
        });
        doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        live.commit(&doc, LiveEdit::Manual).unwrap();
        let held = queued_routes(&live).last().unwrap().0;
        mute(&mut doc, &mut live, &source, true);
        let order: Vec<_> = live
            .queue()
            .lock()
            .pending
            .iter()
            .filter_map(|edit| match edit {
                Pending::Routing(update) => Some(update.document.revision()),
                Pending::Controls(_) => Some(0),
                Pending::Automation(..) => None,
            })
            .collect();
        let write = order.iter().position(|&step| step == 0).unwrap();
        assert_eq!(order[write - 1], held, "{order:?}");
    }

    #[test]
    fn the_project_is_copied_only_while_a_mixer_admission_is_pending() {
        let (mut doc, mut live, _, source) = routed();
        live.queue().abandon_mixer();
        mute(&mut doc, &mut live, &source, true);
        assert_eq!(live.queue().lock().snapshots, 0);
        live.queue().await_mixer();
        mute(&mut doc, &mut live, &source, false);
        assert_eq!(live.queue().lock().snapshots, 1);
        live.queue().abandon_mixer();
        mute(&mut doc, &mut live, &source, true);
        assert_eq!(live.queue().lock().snapshots, 1);
        assert!(live.queue().lock().unadmitted.is_none());
    }

    #[test]
    fn a_mute_made_before_routing_is_admitted_is_published_on_admission() {
        let (mut doc, mut live, startup, source) = routed();
        mute(&mut doc, &mut live, &source, true);
        live.queue().activate_mixer(&startup);
        assert_eq!(queued_routes(&live), [(doc.revision(), true)]);
    }

    #[test]
    fn a_slow_engine_never_loses_the_last_mute() {
        let (mut doc, mut live, startup, source) = routed();
        live.queue().activate_mixer(&startup);
        for press in 0..9 {
            mute(&mut doc, &mut live, &source, press % 2 == 0);
        }
        let routes = queued_routes(&live);
        assert!(routes.len() <= 4, "{routes:?}");
        assert_eq!(routes.last(), Some(&(doc.revision(), true)));
    }
}
