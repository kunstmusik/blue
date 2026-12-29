//! One worker owns the compiled launcher, its transport and all mutations.
use super::{
    EngineError, EngineProgram, EngineState, Peer, Request, TICK, protocol,
    scheduled::{
        check_identity, check_layout, check_readiness, check_shared_layout, expect_revision,
        rejected, wire_revision,
    },
};
use crate::engine::{
    ClipCrossing, ClipEffect, ClipEntry, ClipLimits, ClipSessionState, ClipSource, ClipTicket,
    DeliveryError, ScheduledTransport,
    shared::{
        clips::ClipAction,
        transaction::{self as tx, TxAction, TxHeader, TxMode, TxOutcome, TxReason, TxSnapshot},
        wire::{self, ClipDetails, Limits, Owner, ResultCode, Snapshot},
    },
};
use blue_data::project::{PreparedClipScore, ScheduledScore};
use std::{
    collections::{HashMap, HashSet},
    thread,
    time::Instant,
};

pub(super) struct Session {
    mixed: Option<Box<PreparedClipScore>>,
    media: Option<Box<crate::PreparedTrackMedia>>,
    pub(super) owner: Owner,
    revision: u32,
    pub(super) wire_revision: u64,
    pub(super) orchestra:
        Option<super::orchestra::Session<blue_data::project::SharedOrchestraBank>>,
    next_wire_revision: u64,
    tracks: Vec<u32>,
    clips: HashMap<u64, u32>,
    retained_clips: Vec<u64>,
    rate: f64,
    quantum: u32,
    limits: Limits,
    record: u64,
    frame: u64,
    gain_clock: Option<GainClock>,
    clock: ObservedClock,
    score_range: Option<ScoreRange>,
    next_id: u64,
    issued: HashMap<u64, Issued>,
    tx: SharedAuditionState,
}

// Event-only refreshes may shed the compiler graph. Keep the original
// project clock independently of those mutable events and transport runs.
#[derive(PartialEq)]
struct GainClock {
    document: String,
    // ClipGraphState keeps this launch revision while the wire revision
    // and the latest edited document revision advance independently.
    revision: u32,
    bpm: f64,
    range: (f64, f64, bool),
}

impl GainClock {
    fn from_score(score: &PreparedClipScore) -> Option<Self> {
        let [tempo] = score.tempo.as_slice() else {
            return None;
        };
        (tempo.beat == 0. && !tempo.linear && !score.requires_send_automation()).then(|| Self {
            document: score.document.clone(),
            revision: score.revision,
            bpm: tempo.bpm,
            range: (score.start_beat, score.end_beat, score.bounded),
        })
    }
}

impl Session {
    pub(super) fn audition_active(&self) -> bool {
        self.tx.active_candidate.is_some()
    }

    pub(super) fn supports_gain(&self, rate: u32, quantum: u32) -> bool {
        self.gain_clock.is_some()
            && self.tx.active_candidate.is_none()
            && self.rate == f64::from(rate)
            && self.quantum == quantum
    }

    fn refreshed_gain_clock(
        &self,
        score: &PreparedClipScore,
        installed: bool,
    ) -> Result<Option<GainClock>, DeliveryError> {
        let next =
            GainClock::from_score(score).filter(|clock| self.gain_clock.as_ref() == Some(clock));
        if installed && next.is_none() {
            return Err(DeliveryError::Rejected(
                "Replay to change the inserted gain's project clock.".into(),
            ));
        }
        Ok(next)
    }
}

#[derive(Debug, Default)]
struct SharedAuditionState {
    epoch: u64,
    next_command: u64,
    next_candidate: u64,
    tx_sequence: u64,
    active_candidate: Option<u64>,
}

#[derive(Debug, Default, Clone, Copy)]
struct ObservedClock {
    run: u64,
    pass: u64,
    score: bool,
    launcher: bool,
    bounded: bool,
    paused: bool,
    loop_range: Option<(f64, f64)>,
}

struct ScoreRange {
    start: f64,
    end: f64,
    bounded: bool,
}

struct Issued {
    action: ClipAction,
    revision: u64,
    run: u64,
    frame: u64,
    parked: bool,
    crossing: Option<ClipCrossing>,
}

fn clip_limits(limits: Limits) -> ClipLimits {
    ClipLimits {
        bytes: limits.bytes,
        events: limits.events,
        clips: limits.clips,
        tracks: limits.tracks,
    }
}

// Only the event list and duration of an installed synth loop may vary.
// Rebuild from the host-owned score so an edit cannot supply a new reader,
// clock, startup, private path or launch mode.
fn mixed_revision(
    installed: &PreparedClipScore,
    edited: &PreparedClipScore,
    media: &crate::PreparedTrackMedia,
) -> Result<PreparedClipScore, DeliveryError> {
    let restart =
        || DeliveryError::Rejected("Stop and start a fresh audio bin pass to hear edits.".into());
    if !media.grant_current()
        || installed.document != edited.document
        || installed.revision != edited.revision
        || installed.grid != edited.grid
        || installed.tempo != edited.tempo
        || installed.tracks != edited.tracks
        || installed.clips.len() != edited.clips.len()
        || !edited.events.is_empty()
        || installed.start_beat != edited.start_beat
        || installed.end_beat != edited.end_beat
        || installed.bounded != edited.bounded
        || installed.tail_seconds != edited.tail_seconds
        || !edited.score_track_keys.is_empty()
        || (!edited.startup.csd_text.is_empty()
            && edited.startup.csd_text != installed.startup.csd_text)
    {
        return Err(restart());
    }
    let mut next = installed.clone();
    for (bin, change) in next.clips.iter_mut().zip(&edited.clips) {
        if !bin.looping
            || media
                .score
                .events
                .iter()
                .any(|event| event.media_id == bin.instance_id)
        {
            if bin != change {
                return Err(restart());
            }
        } else {
            if bin.instance_id != change.instance_id
                || bin.track_key != change.track_key
                || bin.clip_id != change.clip_id
                || !change.looping
                || change.events.is_empty()
                || change.events.iter().any(|event| {
                    !event
                        .pfields
                        .first()
                        .is_some_and(|p1| (1.0..2.0).contains(p1))
                })
            {
                return Err(restart());
            }
            bin.length_beats = change.length_beats;
            bin.events.clone_from(&change.events);
        }
    }
    Ok(next)
}

// Local encoding can decline the negotiated limits. Once SharedPublish
// might have reached the engine, even a Mixer refusal must stop this launch.
pub(super) fn publish_prepared(
    prepared: Result<(Session, Vec<u8>), EngineError>,
    publish: impl FnOnce(Session, &[u8]) -> Result<EngineState, EngineError>,
) -> Result<EngineState, EngineError> {
    let (session, payload) = prepared?;
    publish(session, &payload).map_err(|error| match error {
        EngineError::UnsupportedCapability(reason) => EngineError::Protocol(reason),
        other => other,
    })
}

impl Peer<'_> {
    // Recheck on every would-block retry. Once the engine accepts the
    // request, always drain its receipt, even if Save As retires the grant.
    fn send_clip_request(
        &mut self,
        kind: Request,
        payload: &[u8],
        deadline: Instant,
        media: Option<&crate::PreparedTrackMedia>,
    ) -> Result<Option<&[u8]>, EngineError> {
        self.request_while(
            kind,
            payload,
            deadline.min(Instant::now() + self.deadline),
            false,
            &|| media.is_none_or(crate::PreparedTrackMedia::grant_current),
            TICK,
        )
    }

    pub(super) fn prepare_clips(
        &mut self,
        score: PreparedClipScore,
        loop_range: Option<(f64, f64)>,
        media: Option<Box<crate::PreparedTrackMedia>>,
        program: &EngineProgram,
        deadline: Instant,
    ) -> Result<(Session, Vec<u8>), EngineError> {
        let (rate, quantum) = check_layout(program)?;
        protocol::ack(self.send(Request::Score, program.score.as_bytes(), deadline)?)?;
        let initial = self.shared_read(Owner::default(), 0, deadline)?;
        if initial.owner.session != 0 || initial.accepted != 0 || initial.applied != 0 {
            return Err(EngineError::WrongPeer);
        }
        expect_revision(
            initial.run == 0
                && initial.frame == 0
                && initial.pass == 0
                && initial.last_command == 0
                && !initial.participating
                && !initial.overflow
                && initial.commands.is_empty()
                && initial.records.is_empty()
                && initial.track_keys.is_empty()
                && initial.transport == ScheduledTransport::Parked,
        )?;
        check_shared_layout(&initial, rate, quantum, &[])?;
        let mut nonce = [0; 8];
        nonce.copy_from_slice(&self.private.writer[..8]);
        let owner = Owner {
            session: u64::from_le_bytes(nonce).max(1),
            generation: initial.owner.generation,
        };
        let revision = wire_revision(score.revision);
        let payload = if let Some(media) = &media {
            if loop_range.is_some()
                || score.document != media.score.document
                || score.revision != media.score.revision
                || score.startup.csd_text != media.score.startup.csd_text
                || media
                    .score
                    .events
                    .iter()
                    .any(|event| rate != f64::from(event.sample_rate))
                || !wire::audio_targets_match(&score, media.score.events.len(), &program.orchestra)
            {
                return Err(EngineError::UnsupportedCapability(
                    "The launcher has no matching prepared audio reader",
                ));
            }
            let paths = self.recording_paths(media);
            let payload = wire::publish_audio_clip(
                owner,
                revision,
                &score,
                initial.limits,
                quantum,
                &media.score.events,
                &paths,
            )?;
            self.stage_recordings(media, &paths, deadline)?;
            media.verify_sources(|| self.check(false, deadline, "verify audio bin"))?;
            payload
        } else {
            if program
                .orchestra
                .lines()
                .any(|line| line.starts_with(";@blue-shared-prepared-readers "))
            {
                return Err(EngineError::UnsupportedCapability(
                    "A prepared audio bin requires an authorized recording",
                ));
            }
            wire::publish_clips(owner, revision, &score, loop_range, initial.limits)?
        };
        if let Some((start, end)) = loop_range
            && (end - start) * (60. / score.tempo[0].bpm) * rate < f64::from(quantum)
        {
            return Err(EngineError::UnsupportedCapability(
                "The saved Score loop is shorter than one engine control period",
            ));
        }
        let mixed = (media.is_some() && score.compiled_graph.is_some()).then(|| {
            let mut base = score.clone();
            base.compiled_graph = None;
            Box::new(base)
        });
        let gain_clock = if media.is_none() {
            GainClock::from_score(&score)
        } else {
            None
        };
        let mut tracks = score.tracks;
        tracks.sort_unstable();
        let session = Session {
            gain_clock,
            mixed,
            media,
            owner,
            revision: score.revision,
            wire_revision: revision,
            orchestra: None,
            next_wire_revision: revision.saturating_add(1),
            tracks,
            clips: score
                .clips
                .iter()
                .map(|clip| (clip.instance_id, clip.track_key))
                .collect(),
            retained_clips: Vec::new(),
            rate,
            quantum,
            limits: initial.limits,
            record: 0,
            frame: 0,
            clock: ObservedClock {
                loop_range,
                ..ObservedClock::default()
            },
            score_range: (!score.events.is_empty()).then_some(ScoreRange {
                start: score.start_beat,
                end: score.end_beat,
                bounded: score.bounded,
            }),
            next_id: 1,
            issued: HashMap::new(),
            tx: SharedAuditionState {
                epoch: 0,
                next_command: 1,
                next_candidate: revision.saturating_add(1),
                tx_sequence: 0,
                active_candidate: None,
            },
        };
        Ok((session, payload))
    }

    pub(super) fn publish_initial_clips(
        &mut self,
        mut session: Session,
        payload: &[u8],
        deadline: Instant,
    ) -> Result<(), EngineError> {
        let owner = session.owner;
        let revision = session.wire_revision;
        // SharedPublish installs the prepared reader. Only an exact Ready
        // receipt followed by the matching Applied record can arm a launch.
        let receipt = self
            .send_clip_request(
                Request::SharedPublish,
                payload,
                deadline,
                session.media.as_deref(),
            )?
            .ok_or_else(|| {
                EngineError::InvalidInput("Audio folder access has been withdrawn.".into())
            })?;
        let reply = wire::clip_receipt(receipt)?;
        expect_revision(
            reply.members.is_empty()
                && reply.target.is_none()
                && reply.crossing.is_none()
                && reply.loop_range.is_none(),
        )?;
        check_identity(reply.proof, 0, revision)?;
        if reply.proof.code != ResultCode::Ready {
            return Err(rejected("initial Clip graph publication", reply.proof));
        }
        expect_revision(
            reply.proof.revision == revision && reply.proof.run == 0 && reply.proof.reason == 0,
        )?;
        let writer = self.private.writer;
        protocol::ack(self.send(Request::StartShared, &writer, deadline)?)?;
        loop {
            let snapshot = self.read_clips(owner, 0, deadline)?;
            session.check_layout(&snapshot)?;
            expect_revision(
                snapshot.accepted == revision
                    && snapshot.run == 0
                    && snapshot.last_command == 0
                    && snapshot.commands.is_empty()
                    && !snapshot.participating
                    && snapshot.transport == ScheduledTransport::Parked
                    && snapshot.score_tracks_only,
            )?;
            if snapshot.applied == revision {
                let [(sequence, proof)] = snapshot.records.as_slice() else {
                    return Err(EngineError::Protocol("missing Clip graph adoption record"));
                };
                check_identity(*proof, 0, revision)?;
                expect_revision(
                    snapshot.track_keys == session.tracks
                        && snapshot.clip_retirement == Some(0)
                        && proof.code == ResultCode::Applied
                        && proof.revision == revision
                        && proof.run == 0
                        && proof.reason == 0,
                )?;
                session.record = *sequence;
                session.frame = snapshot.frame;
                break;
            }
            expect_revision(
                snapshot.applied == 0
                    && snapshot.records.is_empty()
                    && snapshot.track_keys.is_empty(),
            )?;
            session.frame = snapshot.frame;
            thread::sleep(TICK);
        }
        if session.media.is_none() {
            self.install_managed_input(owner, session.rate, session.revision);
        }
        self.clips = Some(session);
        Ok(())
    }

    fn read_clips(
        &mut self,
        owner: Owner,
        after: u64,
        deadline: Instant,
    ) -> Result<Snapshot, EngineError> {
        let bytes = self.send(
            Request::SharedRead,
            &wire::clip_read(owner, after),
            deadline,
        )?;
        let snapshot = wire::snapshot(bytes, true)?;
        if snapshot.owner != owner {
            return Err(EngineError::WrongPeer);
        }
        expect_revision(snapshot.records.iter().all(|(id, proof)| {
            *id > after
                && proof
                    .effective
                    .is_some_and(|(frame, _)| frame <= snapshot.frame)
        }))?;
        Ok(snapshot)
    }

    fn read_tx(
        &mut self,
        session: &mut Session,
        deadline: Instant,
    ) -> Result<TxSnapshot, EngineError> {
        let payload = tx::read(session.owner, session.tx.tx_sequence)?;
        let bytes = self.send(Request::SharedTransactionRead, &payload, deadline)?;
        let snap = tx::parse_snapshot(bytes)?;
        for receipt in &snap.receipts {
            session.tx.tx_sequence = session.tx.tx_sequence.max(receipt.sequence);
        }
        session.frame = session.frame.max(snap.frame);
        match snap.outcome {
            TxOutcome::RuntimeFault => {
                return Err(EngineError::Performance(format!(
                    "Shared audition transaction fault at frame {}",
                    snap.frame
                )));
            }
            TxOutcome::Stale | TxOutcome::Unavailable | TxOutcome::Expired => {
                return Err(rejected_tx(
                    "SHARED_TRANSACTION_READ",
                    snap.outcome,
                    TxReason::None,
                ));
            }
            _ => {}
        }
        Ok(snap)
    }

    // An earlier attack may have rolled back an acknowledged definition.
    // Refresh before each new transaction. Adopt and cancel retain the exact
    // dependencies of the staged candidate.
    fn audition_orchestra(
        &mut self,
        session: &mut Session,
        deadline: Instant,
    ) -> Result<u64, EngineError> {
        match &mut session.orchestra {
            Some(live) => self.observe_orchestra_revision(
                live,
                session.owner,
                session.wire_revision,
                deadline,
            ),
            None => Ok(0),
        }
    }

    fn cancel_tx_candidate(
        &mut self,
        session: &mut Session,
        epoch: u64,
        candidate: u64,
        run: u64,
        project: u64,
        deadline: Instant,
    ) {
        let command = session.tx.next_command;
        session.tx.next_command = command.saturating_add(1);
        let header = TxHeader {
            owner: session.owner,
            command,
            epoch,
            candidate,
            run,
            project,
            orchestra: session.orchestra.as_ref().map_or(0, |live| live.revision()),
            mixer: self
                .routing
                .as_ref()
                .map_or(0, |route| route.applied_revision()),
            dependency: 0,
        };
        if let Ok(payload) = tx::decide(TxAction::Cancel, header, 0.0) {
            let _ = self.send(Request::SharedTransactionDecide, &payload, deadline);
        }
    }

    pub(super) fn start_shared_audition(
        &mut self,
        score: &ScheduledScore,
        deadline: Instant,
    ) -> Result<u64, EngineError> {
        if !self.audition_capable {
            return Err(EngineError::UnsupportedCapability(
                "The engine lacks shared in-engine audition",
            ));
        }
        let mut session = self.clips.take().ok_or(EngineError::UnsupportedCapability(
            "This pass has no shared Clip launcher",
        ))?;
        let result = self.run_start_shared_audition(&mut session, score, deadline);
        self.clips = Some(session);
        result
    }

    fn run_start_shared_audition(
        &mut self,
        session: &mut Session,
        score: &ScheduledScore,
        deadline: Instant,
    ) -> Result<u64, EngineError> {
        if self
            .routing
            .as_ref()
            .is_some_and(|routing| routing.has_shared_gain())
        {
            return Err(EngineError::UnsupportedCapability(
                "Shared audition cannot replace the inserted gain's project clock",
            ));
        }
        if session.media.is_some() {
            return Err(EngineError::UnsupportedCapability(
                "Audio bins do not support shared audition",
            ));
        }
        if !score.start_beat.is_finite()
            || !score.end_beat.is_finite()
            || score.start_beat < 0.
            || score.end_beat <= score.start_beat
        {
            return Err(EngineError::InvalidInput(
                "Invalid shared audition range".into(),
            ));
        }
        let (rate, quantum) = score_layout(&score.startup.csd_text)?;
        if rate != session.rate || quantum != session.quantum {
            return Err(EngineError::InvalidInput(
                "Shared audition audio layout does not match the active session".into(),
            ));
        }
        if score.events.iter().any(|event| {
            event.start_beat < score.start_beat
                || event.start_beat >= score.end_beat
                || event.end_beat > score.end_beat
        }) {
            return Err(EngineError::InvalidInput(
                "Shared audition events must lie within [start_beat, end_beat]".into(),
            ));
        }
        // Drain and verify any unread SharedRead records before leaving Project mode.
        if session.tx.active_candidate.is_none() {
            let before = self.read_clips(session.owner, session.record, deadline)?;
            session.clock = session.verify_snapshot(&before)?;
            session.prune(&before);
            session.frame = before.frame;
            if let Some((record, _)) = before.records.last() {
                session.record = *record;
            }
        }
        let initial_tx = self.read_tx(session, deadline)?;
        let epoch = session
            .tx
            .epoch
            .checked_add(1)
            .ok_or(EngineError::Protocol("shared audition epoch exhausted"))?;
        let stage_command = session.tx.next_command;
        let candidate = session.tx.next_candidate;
        let decide_command = stage_command
            .checked_add(1)
            .ok_or(EngineError::Protocol("shared audition command exhausted"))?;
        let next_command = decide_command
            .checked_add(1)
            .ok_or(EngineError::Protocol("shared audition command exhausted"))?;
        let next_candidate = candidate
            .checked_add(1)
            .ok_or(EngineError::Protocol("shared audition candidate exhausted"))?;
        let score_wire = wire::publish(session.owner, candidate, 0, score, session.limits)?;
        let stage_header = TxHeader {
            owner: session.owner,
            command: stage_command,
            epoch,
            candidate,
            run: initial_tx.run,
            project: initial_tx.project,
            orchestra: self.audition_orchestra(session, deadline)?,
            mixer: self
                .routing
                .as_ref()
                .map_or(0, |route| route.applied_revision()),
            dependency: 0,
        };
        let stage_payload = tx::stage_audition(
            stage_header,
            score.start_beat,
            score.end_beat,
            score.tail_seconds,
            &score_wire,
        )?;
        session.tx.epoch = epoch;
        session.tx.next_command = next_command;
        session.tx.next_candidate = next_candidate;

        let stage_receipt = self
            .send(Request::SharedTransactionStage, &stage_payload, deadline)
            .and_then(tx::parse_receipt)?;
        if stage_receipt.command != stage_command || stage_receipt.candidate != candidate {
            return Err(EngineError::Protocol(
                "shared audition stage receipt mismatch",
            ));
        }
        if stage_receipt.outcome != TxOutcome::Staged {
            return Err(rejected_tx(
                "SHARED_TRANSACTION_STAGE",
                stage_receipt.outcome,
                stage_receipt.reason,
            ));
        }

        let adopt_header = TxHeader {
            command: decide_command,
            ..stage_header
        };
        let adopt_payload = tx::decide(TxAction::Adopt, adopt_header, 0.0)?;
        let adopt_receipt = self
            .send(Request::SharedTransactionDecide, &adopt_payload, deadline)
            .and_then(tx::parse_receipt)?;
        if adopt_receipt.command != decide_command || adopt_receipt.candidate != candidate {
            self.cancel_tx_candidate(
                session,
                epoch,
                candidate,
                initial_tx.run,
                initial_tx.project,
                deadline,
            );
            return Err(EngineError::Protocol(
                "shared audition adopt receipt mismatch",
            ));
        }
        if adopt_receipt.outcome == TxOutcome::Applied {
            session.tx.active_candidate = Some(candidate);
            session.clock.run = adopt_receipt.run;
            session.clock.pass = 0;
            session.clock.score = false;
            session.clock.launcher = false;
            session.clock.paused = false;
            session.clock.bounded = false;
            session.frame = session.frame.max(adopt_receipt.frame);
            return Ok(candidate);
        }
        if adopt_receipt.outcome != TxOutcome::Queued {
            self.cancel_tx_candidate(
                session,
                epoch,
                candidate,
                initial_tx.run,
                initial_tx.project,
                deadline,
            );
            return Err(rejected_tx(
                "SHARED_TRANSACTION_DECIDE",
                adopt_receipt.outcome,
                adopt_receipt.reason,
            ));
        }

        loop {
            let snap = self.read_tx(session, deadline)?;
            if let Some(receipt) = snap
                .receipts
                .iter()
                .find(|receipt| receipt.command == decide_command)
            {
                if receipt.outcome == TxOutcome::Applied {
                    session.tx.active_candidate = Some(candidate);
                    session.clock.run = receipt.run;
                    session.clock.pass = 0;
                    session.clock.score = false;
                    session.clock.launcher = false;
                    session.clock.paused = false;
                    session.clock.bounded = false;
                    return Ok(candidate);
                }
                if snap.pending == candidate {
                    self.cancel_tx_candidate(
                        session,
                        epoch,
                        candidate,
                        snap.run,
                        snap.project,
                        deadline,
                    );
                }
                return Err(rejected_tx(
                    "SHARED_TRANSACTION_DECIDE",
                    receipt.outcome,
                    receipt.reason,
                ));
            }
            thread::sleep(TICK);
        }
    }

    pub(super) fn stop_shared_audition(&mut self, deadline: Instant) -> Result<(), EngineError> {
        let Some(mut session) = self.clips.take() else {
            return Ok(());
        };
        let result = self.run_stop_shared_audition(&mut session, deadline);
        self.clips = Some(session);
        result
    }

    fn run_stop_shared_audition(
        &mut self,
        session: &mut Session,
        deadline: Instant,
    ) -> Result<(), EngineError> {
        let snap = self.read_tx(session, deadline)?;
        // In C++, auditionOwnsTransport() is `mode != TxMode::Project` (covers both Audition and Parked).
        if snap.mode == TxMode::Project {
            sync_project_clock(session, snap.run);
            return Ok(());
        }
        let command = session.tx.next_command;
        session.tx.next_command = command
            .checked_add(1)
            .ok_or(EngineError::Protocol("shared audition command exhausted"))?;
        let epoch = session.tx.epoch.max(1);
        session.tx.epoch = epoch;
        let header = TxHeader {
            owner: session.owner,
            command,
            epoch,
            candidate: 0,
            run: snap.run,
            project: snap.project,
            orchestra: self.audition_orchestra(session, deadline)?,
            mixer: self
                .routing
                .as_ref()
                .map_or(0, |route| route.applied_revision()),
            dependency: 0,
        };
        let payload = tx::decide(TxAction::Stop, header, 0.0)?;
        let receipt = self
            .send(Request::SharedTransactionDecide, &payload, deadline)
            .and_then(tx::parse_receipt)?;
        if receipt.command != command {
            return Err(EngineError::Protocol(
                "shared audition stop receipt mismatch",
            ));
        }
        if receipt.outcome == TxOutcome::Applied {
            let after = self.read_tx(session, deadline)?;
            if after.mode != TxMode::Project {
                return Err(rejected_tx(
                    "SHARED_TRANSACTION_DECIDE",
                    after.outcome,
                    TxReason::Dependency,
                ));
            }
            sync_project_clock(session, after.run);
            session.frame = session.frame.max(receipt.frame);
            return Ok(());
        }
        if receipt.outcome == TxOutcome::Stale {
            let after = self.read_tx(session, deadline)?;
            if after.mode == TxMode::Project {
                sync_project_clock(session, after.run);
                return Ok(());
            }
            return Err(rejected_tx(
                "SHARED_TRANSACTION_DECIDE",
                receipt.outcome,
                receipt.reason,
            ));
        }
        if receipt.outcome != TxOutcome::Queued {
            return Err(rejected_tx(
                "SHARED_TRANSACTION_DECIDE",
                receipt.outcome,
                receipt.reason,
            ));
        }
        loop {
            let after = self.read_tx(session, deadline)?;
            if let Some(done) = after
                .receipts
                .iter()
                .find(|r| r.command == command && r.outcome != TxOutcome::Retired)
            {
                if matches!(done.outcome, TxOutcome::Applied | TxOutcome::Stale)
                    && after.mode == TxMode::Project
                {
                    sync_project_clock(session, after.run);
                    return Ok(());
                }
                return Err(rejected_tx(
                    "SHARED_TRANSACTION_DECIDE",
                    done.outcome,
                    done.reason,
                ));
            }
            thread::sleep(TICK);
        }
    }

    pub(super) fn clips_state(
        &mut self,
        deadline: Instant,
    ) -> Result<ClipSessionState, EngineError> {
        let mut session = self.clips.take().ok_or(EngineError::Worker)?;
        let result = self.run_clips_state(&mut session, deadline);
        self.clips = Some(session);
        result
    }

    fn observe_clip_meters(
        &mut self,
        run: u64,
        rendering: bool,
    ) -> (Option<crate::engine::MeterWindow>, bool) {
        let now = Instant::now();
        if let Some(returns) = &mut self.shared_returns {
            returns.sync_transport(run, rendering, now);
        }
        self.meters.observe(run, rendering, now)
    }

    fn run_clips_state(
        &mut self,
        session: &mut Session,
        deadline: Instant,
    ) -> Result<ClipSessionState, EngineError> {
        if session.tx.active_candidate.is_some() {
            let tx_snap = self.read_tx(session, deadline)?;
            match tx_snap.mode {
                TxMode::Audition => {
                    let output = self.child.take_output();
                    let (meters, meters_unavailable) = self.observe_clip_meters(tx_snap.run, true);
                    return Ok(ClipSessionState {
                        frame: tx_snap.frame,
                        run_token: tx_snap.run,
                        beat: tx_snap.beat,
                        pass: 0,
                        applied_revision: session.revision,
                        applied_wire_revision: session.wire_revision,
                        limits: clip_limits(session.limits),
                        retained_clips: session.retained_clips.clone(),
                        commands_in_flight: false,
                        sample_rate: session.rate,
                        ksmps: session.quantum,
                        transport: ScheduledTransport::Playing,
                        score_participating: false,
                        audition_active: true,
                        loop_range: session.clock.loop_range,
                        tracks: Vec::new(),
                        results: Vec::new(),
                        effects: Vec::new(),
                        output,
                        meters,
                        meters_unavailable,
                    });
                }
                // Natural completion parks in TxMode::Parked where auditionOwnsTransport() is still true.
                // Send Stop to restore TxMode::Project and fixedChannels before reading clips.
                TxMode::Parked => {
                    self.run_stop_shared_audition(session, deadline)?;
                }
                TxMode::Project => {
                    sync_project_clock(session, tx_snap.run);
                }
            }
        }
        let snapshot = self.read_clips(session.owner, session.record, deadline)?;
        session.clock = session.verify_snapshot(&snapshot)?;
        session.prune(&snapshot);
        session.frame = snapshot.frame;
        session.retained_clips = snapshot.retained_clips.clone();
        if let Some((record, _)) = snapshot.records.last() {
            session.record = *record;
        }
        let output = self.child.take_output();
        // A frame published just before a park can still be queued on the
        // subscriber, so only a session that still renders may report it.
        let sounding = snapshot
            .clip_tracks
            .iter()
            .any(|track| track.source != ClipSource::Stopped);
        let rendering = ClipSessionState::meters_reporting(
            snapshot.transport,
            self.managed_input.is_some(),
            sounding,
        );
        let (meters, meters_unavailable) = self.observe_clip_meters(snapshot.run, rendering);
        Ok(ClipSessionState {
            frame: snapshot.frame,
            run_token: snapshot.run,
            beat: snapshot.beat,
            pass: snapshot.pass,
            applied_revision: session.revision,
            applied_wire_revision: session.wire_revision,
            limits: clip_limits(session.limits),
            retained_clips: snapshot.retained_clips,
            commands_in_flight: snapshot
                .clip_retirement
                .is_none_or(|fence| fence < snapshot.last_command),
            sample_rate: snapshot.rate,
            ksmps: snapshot.quantum,
            transport: snapshot.transport,
            score_participating: snapshot.participating,
            audition_active: false,
            loop_range: session.clock.loop_range,
            tracks: snapshot.clip_tracks,
            results: snapshot
                .clip_commands
                .into_iter()
                .map(ClipDetails::view)
                .collect(),
            effects: snapshot
                .clip_records
                .into_iter()
                .map(|(sequence, proof, releases)| ClipEffect {
                    sequence,
                    receipt: proof.view(),
                    releases,
                })
                .collect(),
            output,
            meters,
            meters_unavailable,
        })
    }

    pub(super) fn publish_clips_revision(
        &mut self,
        score: PreparedClipScore,
        loop_range: Option<(f64, f64)>,
        deadline: Instant,
    ) -> Result<u64, DeliveryError> {
        let Some(mut session) = self.clips.take() else {
            return Err(DeliveryError::Unsupported);
        };
        let result = self.run_publish_clips_revision(&mut session, score, loop_range, deadline);
        self.clips = Some(session);
        result
    }

    fn run_publish_clips_revision(
        &mut self,
        session: &mut Session,
        score: PreparedClipScore,
        loop_range: Option<(f64, f64)>,
        deadline: Instant,
    ) -> Result<u64, DeliveryError> {
        // Only the launcher wire counter advances on an event refresh.
        // A different project or startup cannot inherit the live voice.
        if session.orchestra.is_some()
            && (score.revision != session.revision
                || self
                    .routing
                    .as_ref()
                    .is_none_or(|route| route.document() != score.document))
        {
            return Err(DeliveryError::InvalidInput(
                "The Clip update belongs to a different shared Orchestra launch.".into(),
            ));
        }
        if session
            .orchestra
            .as_ref()
            .is_some_and(|live| !live.accepts_events(&score))
        {
            return Err(DeliveryError::InvalidInput(
                "Clip events must match the shared Orchestra instrument and required p-fields."
                    .into(),
            ));
        }
        if session.media.is_some() && (session.mixed.is_none() || loop_range.is_some()) {
            return Err(DeliveryError::Rejected(
                "Stop and start a fresh audio bin pass to hear edits.".into(),
            ));
        }
        if session.tx.active_candidate.is_some() {
            return Err(DeliveryError::Rejected(
                "Wait for the active audition to finish before updating Clips.".into(),
            ));
        }
        let gain_clock = session.refreshed_gain_clock(
            &score,
            self.routing
                .as_ref()
                .is_some_and(|routing| routing.has_shared_gain()),
        )?;
        let mut tracks = score.tracks.clone();
        tracks.sort_unstable();
        if tracks != session.tracks {
            return Err(DeliveryError::InvalidInput(
                "Clip update Tracks do not match the running performance.".into(),
            ));
        }
        let old_revision = session.wire_revision;
        let revision = session.next_wire_revision;
        let next_after =
            revision
                .checked_add(1)
                .ok_or(DeliveryError::Unresolved(EngineError::Protocol(
                    "Clip wire revisions exhausted",
                )))?;
        let payload = if let Some(media) = session.media.as_deref() {
            let base = session.mixed.as_deref().ok_or(DeliveryError::Unsupported)?;
            let next = mixed_revision(base, &score, media)?;
            wire::publish_audio_revision(
                session.owner,
                wire::AudioRevision {
                    revision,
                    expected_applied: old_revision,
                    media: wire_revision(session.revision),
                },
                &next,
                session.limits,
                session.quantum,
                &media.score.events,
                &self.recording_paths(media),
            )
        } else {
            wire::publish_clips_revision(
                session.owner,
                revision,
                old_revision,
                &score,
                loop_range,
                session.limits,
            )
        }
        .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;

        let before = self
            .read_clips(session.owner, session.record, deadline)
            .map_err(DeliveryError::Unresolved)?;
        session.clock = session.publication_clock(&before)?;
        session.prune(&before);
        session.frame = before.frame;
        session.retained_clips = before.retained_clips.clone();

        // Reserve this wire revision before sending so even a rejected or
        // uncertain reply never reuses it (Blue Engine records highestRevision_).
        session.next_wire_revision = next_after;
        session.tx.next_candidate = session.tx.next_candidate.max(next_after);

        let send_deadline = self.recovery_deadline(deadline);
        let response = match self.send_clip_request(
            Request::SharedPublish,
            &payload,
            send_deadline,
            session.media.as_deref(),
        ) {
            Ok(Some(receipt)) => wire::clip_receipt(receipt),
            Ok(None) => {
                return Err(DeliveryError::Rejected(
                    "Audio folder access has been withdrawn.".into(),
                ));
            }
            Err(error) => Err(error),
        };
        let mut admission = match classify_publish_reply(revision, response) {
            PublishReplyOutcome::Proceed(state) => state,
            PublishReplyOutcome::Rejected(message) => return Err(DeliveryError::Rejected(message)),
            PublishReplyOutcome::Timeout(error) => {
                if !self.use_standby() {
                    return Err(DeliveryError::Unresolved(error));
                }
                PublishAdmission::Unknown
            }
            PublishReplyOutcome::Unresolved(error) => return Err(DeliveryError::Unresolved(error)),
        };

        // Poll engine state until the engine either adopts `revision` or
        // confirms a boundary rejection. On an uncertain timeout reply, stay
        // fenced until `accepted == revision` or the deadline elapses (never
        // assume an immediate `old_revision` read means it was dropped).
        loop {
            let snapshot = self
                .read_clips(session.owner, session.record, deadline)
                .map_err(DeliveryError::Unresolved)?;
            let expected_rev = if snapshot.applied == revision {
                revision
            } else {
                old_revision
            };
            let clock = session
                .verify_snapshot_for(&snapshot, old_revision, revision)
                .map_err(DeliveryError::Unresolved)?;
            session.clock = clock;
            session.prune(&snapshot);
            session.frame = snapshot.frame;
            session.retained_clips = snapshot.retained_clips.clone();
            if let Some((record, _)) = snapshot.records.last() {
                session.record = *record;
            }
            match confirm_clip_publication(&snapshot, revision, old_revision, &mut admission)? {
                ClipPollOutcome::Pending => {
                    if expected_rev == revision {
                        return Err(DeliveryError::Unresolved(EngineError::Protocol(
                            "unexpected Clip graph revision state during readback",
                        )));
                    }
                    thread::sleep(TICK);
                }
                ClipPollOutcome::Applied => {
                    // An incompatible refresh forfeits new beat writers only
                    // once confirmed. A rejected refresh leaves the clock intact.
                    session.gain_clock = gain_clock;
                    session.wire_revision = revision;
                    session.clips = score
                        .clips
                        .iter()
                        .map(|clip| (clip.instance_id, clip.track_key))
                        .collect();
                    return Ok(revision);
                }
                ClipPollOutcome::Rejected(message) => {
                    return Err(DeliveryError::Rejected(message));
                }
            }
        }
    }

    pub(super) fn command_clips(
        &mut self,
        action: ClipAction,
        observed: Option<&ClipSessionState>,
        deadline: Instant,
    ) -> Result<ClipTicket, DeliveryError> {
        let Some(mut session) = self.clips.take() else {
            return Err(DeliveryError::Unsupported);
        };
        // A parked or stopped transport must never report earlier readings.
        let retiring = matches!(
            action,
            ClipAction::Park(_) | ClipAction::StopAll(_) | ClipAction::Stop
        );
        let result = self.submit_clip_command(&mut session, action, observed, deadline);
        self.clips = Some(session);
        if retiring {
            self.retire_meters();
        }
        result
    }

    fn submit_clip_command(
        &mut self,
        session: &mut Session,
        action: ClipAction,
        observed: Option<&ClipSessionState>,
        deadline: Instant,
    ) -> Result<ClipTicket, DeliveryError> {
        if session.tx.active_candidate.is_some() {
            return Err(DeliveryError::Fenced);
        }
        let unresolved = DeliveryError::Unresolved;
        let before = self
            .read_clips(session.owner, session.record, deadline)
            .map_err(unresolved)?;
        let clock = session.verify_snapshot(&before).map_err(unresolved)?;
        // Commands belong to the last snapshot exposed to the caller. Reading
        // a newly parked clock here must not turn a late launch into a restart.
        if (clock.run != session.clock.run && !matches!(action, ClipAction::Stop))
            || action.expected_run().is_some_and(|run| run != clock.run)
        {
            return Err(DeliveryError::Fenced);
        }
        let action = session.resolve_action(&before, action)?;
        session.validate_action(&before, clock, &action)?;
        let pending = match observed {
            Some(state) => pending_fence(state, &before, &action, self.pending_fence)?,
            None => Vec::new(),
        };
        let mut launch = false;
        if let Some(media) = &session.media {
            // A cancellation or superseding reservation can leave just Stop
            // members. The original request still governs until a snapshot
            // confirms which Tracks survived for this ticket.
            let mut stops_only = false;
            let media_action = match &action {
                ClipAction::Ready(ticket) => {
                    let original = &session
                        .issued
                        .get(&ticket.id)
                        .ok_or(DeliveryError::Fenced)?
                        .action;
                    let ClipAction::Reserve(changes, ..) = original else {
                        return Err(DeliveryError::Fenced);
                    };
                    for track in &before.clip_tracks {
                        if let Some(pending) = track.pending.filter(|p| p.command_id == ticket.id) {
                            if !changes.iter().any(|change| {
                                change.track_key == track.track_key
                                    && change.source == pending.source
                            }) {
                                return Err(DeliveryError::Fenced);
                            }
                            stops_only = pending.source == ClipSource::Stopped;
                            if !stops_only {
                                break;
                            }
                        }
                    }
                    original
                }
                _ => &action,
            };
            match media_action {
                ClipAction::Reserve(changes, ..)
                    if changes.iter().any(|c| {
                        c.source == ClipSource::Score || c.entry != ClipEntry::FromStart
                    }) =>
                {
                    return Err(DeliveryError::Unsupported);
                }
                ClipAction::Reserve(changes, ..)
                    if !stops_only
                        && changes
                            .iter()
                            .any(|c| matches!(c.source, ClipSource::Clip(_))) =>
                {
                    media
                        .verify_sources(|| self.check(false, deadline, "verify audio bin"))
                        .map_err(|e| DeliveryError::Rejected(e.to_string()))?;
                    launch = true;
                }
                ClipAction::PlayScore
                | ClipAction::StartScore { .. }
                | ClipAction::JoinScore
                | ClipAction::Seek(_)
                | ClipAction::SetLoop(_) => return Err(DeliveryError::Unsupported),
                _ => {}
            }
        }
        session.prune(&before);
        let revision = session.wire_revision;
        let id = session.next_id;
        session.next_id = id
            .checked_add(1)
            .ok_or_else(|| unresolved(EngineError::Protocol("Clip command IDs exhausted")))?;
        let payload =
            wire::clip_control(session.owner, id, revision, before.run, &action, &pending);
        let receipt = self
            .send_clip_request(
                Request::SharedControl,
                &payload,
                deadline,
                session.media.as_deref().filter(|_| launch),
            )
            .map_err(unresolved)?
            .ok_or_else(|| {
                DeliveryError::Rejected("Audio folder access has been withdrawn.".into())
            })?;
        let admission = wire::clip_receipt(receipt).map_err(unresolved)?;
        let proof = admission.proof;
        check_identity(proof, action.kind(), id).map_err(unresolved)?;
        let advanced = before.run.checked_add(1) == Some(proof.run);
        let check_retirement = advanced && !matches!(action, ClipAction::Stop);
        expect_revision(
            proof.revision == revision
                && (proof.run == before.run || advanced)
                && admission.target == action.target().map(|ticket| ticket.id)
                && admission.members.is_empty()
                && proof.effective.is_none(),
        )
        .map_err(unresolved)?;
        match proof.code {
            ResultCode::Reserved | ResultCode::Ready | ResultCode::Missed => {}
            ResultCode::Rejected => {
                return Err(DeliveryError::Rejected(
                    rejected("Clip request", proof).to_string(),
                ));
            }
            _ => return Err(unresolved(rejected("Clip request", proof))),
        }
        session.issued.insert(
            id,
            Issued {
                action,
                revision,
                run: before.run,
                frame: before.frame,
                parked: before.transport == ScheduledTransport::Parked,
                crossing: admission.crossing,
            },
        );
        if check_retirement {
            // The bounded end may fall between observation and admission.
            // Register the old-run command first: a STALE_RUN result can be
            // present in this very snapshot or arrive on a later poll.
            let after = self
                .read_clips(session.owner, session.record, deadline)
                .map_err(unresolved)?;
            let confirmed = session.verify_snapshot(&after).map_err(unresolved)?;
            expect_revision(
                confirmed.run == proof.run
                    && after.transport == ScheduledTransport::Parked
                    && !confirmed.score,
            )
            .map_err(unresolved)?;
            return Err(DeliveryError::Fenced);
        }
        Ok(ClipTicket {
            owner: session.owner.session,
            generation: session.owner.generation,
            id,
            run: before.run,
            kind: proof.kind,
            crossing: admission.crossing,
        })
    }

    pub(super) fn stop_clips(&mut self, deadline: Instant) -> Result<(), EngineError> {
        if self.clips.is_none() {
            return Ok(());
        }
        if self
            .clips
            .as_ref()
            .is_some_and(|session| session.tx.active_candidate.is_some())
        {
            self.stop_shared_audition(deadline)?;
        }
        let ticket = self
            .command_clips(ClipAction::Stop, None, deadline)
            .map_err(|error| match error {
                DeliveryError::Unresolved(error) => error,
                other => EngineError::Performance(other.to_string()),
            })?;
        loop {
            let state = self.clips_state(deadline)?;
            let applied = state
                .effects
                .iter()
                .any(|effect| effect.receipt.command_id == ticket.id);
            let terminal_race = state.results.iter().any(|proof| {
                proof.command_id == ticket.id
                    && proof.run_token == state.run_token
                    && proof.code == ResultCode::Stale
                    && proof.reason_code == 4 // Native STALE_RUN.
                    && proof.frame_order.is_none()
            });
            if applied || terminal_race {
                return expect_revision(
                    state.transport == ScheduledTransport::Parked
                        && !state.score_participating
                        && ticket.run.checked_add(1) == Some(state.run_token)
                        && state.tracks.iter().all(|track| {
                            track.pending.is_none() && track.source == ClipSource::Score
                        }),
                );
            }
            thread::sleep(TICK);
        }
    }
}

impl Session {
    fn check_layout(&self, snapshot: &Snapshot) -> Result<(), EngineError> {
        check_readiness(snapshot, self.rate, self.quantum).map_err(|error| match error {
            EngineError::UnsupportedCapability(reason) => EngineError::Performance(reason.into()),
            other => other,
        })?;
        expect_revision(
            !snapshot.overflow
                && snapshot.frame >= self.frame
                && snapshot.frame.is_multiple_of(u64::from(self.quantum)),
        )
    }

    fn verify_snapshot(&self, snapshot: &Snapshot) -> Result<ObservedClock, EngineError> {
        self.verify_snapshot_for(snapshot, self.wire_revision, self.wire_revision)
    }

    fn publication_clock(&self, before: &Snapshot) -> Result<ObservedClock, DeliveryError> {
        let clock = self
            .verify_snapshot(before)
            .map_err(DeliveryError::Unresolved)?;
        // A consumed reservation still needs the revision that accepted it,
        // even after Ready or a partial cancellation. If the crossing raced
        // this read, leave the clock and record cursor for clips_state so the
        // caller sees its effect before retrying the update.
        if before
            .clip_retirement
            .is_none_or(|fence| fence < before.last_command)
            || before
                .clip_tracks
                .iter()
                .any(|track| track.pending.is_some())
            || !before.records.is_empty()
        {
            return Err(DeliveryError::Fenced);
        }
        Ok(clock)
    }

    fn verify_snapshot_for(
        &self,
        snapshot: &Snapshot,
        old_revision: u64,
        new_revision: u64,
    ) -> Result<ObservedClock, EngineError> {
        self.check_layout(snapshot)?;
        expect_revision(
            (snapshot.accepted == old_revision || snapshot.accepted == new_revision)
                && (snapshot.applied == old_revision || snapshot.applied == new_revision)
                && snapshot.track_keys == self.tracks
                && snapshot.last_command < self.next_id
                && snapshot.clip_retirement.is_some(),
        )?;
        for track in &snapshot.clip_tracks {
            let known_source = |source| match source {
                ClipSource::Clip(id) => {
                    new_revision != old_revision || self.clips.get(&id) == Some(&track.track_key)
                }
                _ => true,
            };
            expect_revision(
                known_source(track.source)
                    && track.pending.is_none_or(|pending| {
                        known_source(pending.source)
                            && self.issued.contains_key(&pending.command_id)
                    }),
            )?;
        }
        for packet in &snapshot.clip_commands {
            self.verify_command(packet)?;
        }
        let mut clock = self.clock;
        for (_, packet, _) in &snapshot.clip_records {
            if packet.proof.kind == 0 {
                expect_revision(
                    packet.proof.code == ResultCode::Applied
                        && packet.proof.reason == 0
                        && packet.proof.revision == packet.proof.identity
                        && packet.proof.revision <= new_revision
                        && packet.proof.run == clock.run,
                )?;
                continue;
            }
            let issued = self.verify_command(packet)?;
            let proof = packet.proof;
            let starts_run = matches!(issued.action, ClipAction::StartScore { .. })
                || issued.parked && matches!(issued.action, ClipAction::Reserve(..));
            let retires_run = matches!(issued.action, ClipAction::Park(_) | ClipAction::Stop);
            expect_revision(
                proof.code == ResultCode::Applied
                    && proof.reason == 0
                    && issued.run == clock.run
                    && clock.run.checked_add(u64::from(starts_run || retires_run))
                        == Some(proof.run),
            )?;
            match &issued.action {
                ClipAction::StartScore { end, .. } => {
                    clock.score = true;
                    clock.bounded = end.is_some();
                    clock.pass = 0;
                }
                ClipAction::JoinScore => {
                    clock.score = true;
                    clock.bounded = false;
                }
                ClipAction::Reserve(_, _, _)
                    if packet
                        .members
                        .iter()
                        .any(|member| matches!(member.source, ClipSource::Clip(_))) =>
                {
                    clock.launcher = true;
                    if starts_run {
                        clock.pass = 0;
                    }
                }
                ClipAction::SetLoop(range) => {
                    expect_revision(packet.loop_range == *range)?;
                    clock.loop_range = *range;
                }
                ClipAction::Seek(beat) => {
                    let position = packet
                        .crossing
                        .ok_or(EngineError::Protocol("missing shared Score Seek position"))?;
                    expect_revision(position.pass > clock.pass && same_beat(position.beat, *beat))?;
                    clock.pass = position.pass;
                }
                ClipAction::Pause(_) => {
                    expect_revision(!clock.paused && packet.crossing.is_some())?;
                    clock.paused = true;
                }
                ClipAction::Resume(_) => {
                    expect_revision(clock.paused && packet.crossing.is_some())?;
                    clock.paused = false;
                }
                ClipAction::Park(_) | ClipAction::Stop => {
                    clock.paused = false;
                    clock.score = false;
                    clock.launcher = false;
                    clock.bounded = false;
                }
                _ => {}
            }
            clock.run = proof.run;
        }
        if snapshot.run != clock.run {
            let end = self.score_range.as_ref().map(|range| range.end);
            // A bounded Score ends the run at its confirmed end even when
            // Clips are playing. Native parks without a client command record.
            expect_revision(
                clock.score
                    && !clock.paused
                    && (!clock.launcher || clock.bounded)
                    && clock.loop_range.is_none()
                    && clock.run.checked_add(1) == Some(snapshot.run)
                    && !snapshot.participating
                    && snapshot.transport == ScheduledTransport::Parked
                    && end.is_some_and(|beat| same_beat(snapshot.beat, beat))
                    && snapshot
                        .clip_tracks
                        .iter()
                        .all(|track| track.source == ClipSource::Score && track.pending.is_none()),
            )?;
            clock.run = snapshot.run;
            clock.score = false;
            clock.launcher = false;
            clock.bounded = false;
        }
        expect_revision(
            snapshot.participating == clock.score
                && snapshot.pass >= clock.pass
                && (snapshot.transport == ScheduledTransport::Paused) == clock.paused,
        )?;
        clock.pass = snapshot.pass;
        Ok(clock)
    }

    fn verify_command(&self, packet: &ClipDetails) -> Result<&Issued, EngineError> {
        let proof = packet.proof;
        let issued = self
            .issued
            .get(&proof.identity)
            .ok_or(EngineError::Protocol("unknown Clip receipt"))?;
        let members_valid = match &issued.action {
            ClipAction::Reserve(launches, ..) => {
                let valid = packet.members.iter().all(|member| {
                    launches.iter().any(|launch| {
                        launch.track_key == member.track_key && member.source == launch.source
                    })
                });
                valid && (proof.code != ResultCode::Applied || !packet.members.is_empty())
            }
            ClipAction::StopClip { track, .. } => {
                packet.members.iter().all(|member| {
                    member.track_key == *track && member.source == ClipSource::Stopped
                }) && (proof.code != ResultCode::Applied || packet.members.len() == 1)
            }
            ClipAction::StopAll(_) => packet.members.iter().all(|member| {
                member.source == ClipSource::Stopped && self.tracks.contains(&member.track_key)
            }),
            ClipAction::Cancel(ticket, track) => {
                packet.members.is_empty()
                    || self.issued.get(&ticket.id).is_some_and(|target| {
                        packet.members.iter().all(|member| {
                            track.is_none_or(|key| member.track_key == key)
                                && match &target.action {
                                    ClipAction::Reserve(launches, ..) => {
                                        launches.iter().any(|launch| {
                                            launch.track_key == member.track_key
                                                && member.source == launch.source
                                        })
                                    }
                                    ClipAction::StopAll(_) => {
                                        member.source == ClipSource::Stopped
                                            && self.tracks.contains(&member.track_key)
                                    }
                                    _ => false,
                                }
                        })
                    })
            }
            ClipAction::Ready(_)
            | ClipAction::PlayScore
            | ClipAction::StartScore { .. }
            | ClipAction::JoinScore
            | ClipAction::Pause(_)
            | ClipAction::Resume(_)
            | ClipAction::Park(_)
            | ClipAction::Seek(_)
            | ClipAction::SetLoop(_)
            | ClipAction::Stop => packet.members.is_empty(),
        };
        expect_revision(
            proof.kind == issued.action.kind()
                && proof.revision == issued.revision
                && packet.target == issued.action.target().map(|ticket| ticket.id)
                && (proof.code != ResultCode::Applied
                    || issued
                        .crossing
                        .is_none_or(|crossing| packet.crossing == Some(crossing)))
                && proof.effective.is_none_or(|(frame, _)| {
                    frame >= issued.frame && frame % u64::from(self.quantum) == 0
                })
                && members_valid,
        )?;
        Ok(issued)
    }

    fn prune(&mut self, snapshot: &Snapshot) {
        let Some(fence) = snapshot.clip_retirement else {
            return;
        };
        self.issued.retain(|id, _| {
            *id > fence
                || snapshot
                    .clip_commands
                    .iter()
                    .any(|packet| packet.proof.identity == *id || packet.target == Some(*id))
                || snapshot
                    .clip_records
                    .iter()
                    .any(|(_, packet, _)| packet.proof.identity == *id)
                || snapshot.clip_tracks.iter().any(|track| {
                    track
                        .pending
                        .is_some_and(|pending| pending.command_id == *id)
                })
        });
    }

    fn resolve_action(
        &self,
        snapshot: &Snapshot,
        action: ClipAction,
    ) -> Result<ClipAction, DeliveryError> {
        if !matches!(action, ClipAction::PlayScore) {
            return Ok(action);
        }
        let Some(range) = self.score_range.as_ref() else {
            return Err(DeliveryError::Unsupported);
        };
        match (snapshot.transport, snapshot.participating) {
            (ScheduledTransport::Parked, false) => Ok(ClipAction::StartScore {
                start: range.start,
                end: range.bounded.then_some(range.end),
            }),
            (ScheduledTransport::Playing, false) => Ok(ClipAction::JoinScore),
            _ => Err(DeliveryError::Rejected(
                "The Score cannot join this transport state".into(),
            )),
        }
    }

    fn validate_action(
        &self,
        snapshot: &Snapshot,
        clock: ObservedClock,
        action: &ClipAction,
    ) -> Result<(), DeliveryError> {
        let invalid =
            || DeliveryError::InvalidInput("Clip request does not match the prepared graph".into());
        match action {
            ClipAction::Reserve(launches, ..) => {
                let mut seen = HashSet::new();
                if launches.is_empty()
                    || launches.len() > snapshot.limits.tracks
                    || launches.iter().any(|launch| {
                        !seen.insert(launch.track_key)
                            || match launch.source {
                                ClipSource::Clip(instance) => {
                                    self.clips.get(&instance) != Some(&launch.track_key)
                                }
                                ClipSource::Stopped => {
                                    !self.tracks.contains(&launch.track_key)
                                        || launch.entry != ClipEntry::FromStart
                                }
                                ClipSource::Score => {
                                    !self.tracks.contains(&launch.track_key)
                                        || launch.entry != ClipEntry::FromStart
                                }
                            }
                    })
                {
                    return Err(invalid());
                }
                if snapshot.transport == ScheduledTransport::Parked
                    && !launches
                        .iter()
                        .any(|change| matches!(change.source, ClipSource::Clip(_)))
                {
                    return Err(invalid());
                }
            }
            ClipAction::Ready(ticket) | ClipAction::Cancel(ticket, _) => {
                if let ClipAction::Cancel(_, Some(track)) = action
                    && !self.tracks.contains(track)
                {
                    return Err(invalid());
                }
                if ticket.owner != self.owner.session
                    || ticket.generation != self.owner.generation
                    || ticket.run != snapshot.run
                    || !(ticket.kind == 8
                        || (ticket.kind == 11 && matches!(action, ClipAction::Cancel(..))))
                    || !self.issued.contains_key(&ticket.id)
                    || (snapshot
                        .clip_retirement
                        .is_some_and(|fence| fence >= ticket.id)
                        && !snapshot.clip_tracks.iter().any(|track| {
                            track
                                .pending
                                .is_some_and(|pending| pending.command_id == ticket.id)
                        }))
                {
                    return Err(DeliveryError::Fenced);
                }
            }
            ClipAction::Pause(_) if snapshot.transport != ScheduledTransport::Playing => {
                return Err(DeliveryError::Rejected(
                    "Shared transport is not playing".into(),
                ));
            }
            ClipAction::Resume(_) if snapshot.transport != ScheduledTransport::Paused => {
                return Err(DeliveryError::Rejected(
                    "Shared transport is not paused".into(),
                ));
            }
            ClipAction::Park(_) if snapshot.transport == ScheduledTransport::Parked => {
                return Err(DeliveryError::Rejected(
                    "Shared transport is already parked".into(),
                ));
            }
            ClipAction::Seek(beat) => {
                let Some(range) = self.score_range.as_ref() else {
                    return Err(DeliveryError::Unsupported);
                };
                let within_loop = clock
                    .loop_range
                    .is_none_or(|(start, end)| (start..end).contains(beat));
                if !matches!(
                    snapshot.transport,
                    ScheduledTransport::Playing | ScheduledTransport::Paused
                ) || !snapshot.participating
                    || !beat.is_finite()
                    || *beat < 0.
                    || *beat >= range.end
                    || !within_loop
                {
                    return Err(DeliveryError::InvalidInput(
                        "Seek outside the active Score range or loop".into(),
                    ));
                }
            }
            ClipAction::SetLoop(Some((start, end))) => {
                let Some(range) = self.score_range.as_ref() else {
                    return Err(DeliveryError::Unsupported);
                };
                if !start.is_finite()
                    || !end.is_finite()
                    || *start < 0.
                    || start >= end
                    || *end > range.end
                {
                    return Err(DeliveryError::InvalidInput(
                        "Invalid shared Score loop range".into(),
                    ));
                }
            }
            ClipAction::StopClip { track, instance } if self.clips.get(instance) != Some(track) => {
                return Err(invalid());
            }
            _ => {}
        }
        Ok(())
    }
}

/// The launcher is the sole control producer and polls before each job.
/// With the queue retired, only an existing reservation can retrigger a
/// Track before consumption. Carry those IDs through media checks and IPC.
fn pending_fence(
    observed: &ClipSessionState,
    before: &Snapshot,
    action: &ClipAction,
    supported: bool,
) -> Result<Vec<u64>, DeliveryError> {
    if observed.run_token != before.run
        || observed.commands_in_flight
        || before
            .clip_retirement
            .is_none_or(|through| through < before.last_command)
    {
        return Err(DeliveryError::Fenced);
    }
    let check = |key| {
        let old = observed
            .tracks
            .iter()
            .find(|t| t.track_key == key)
            .ok_or(DeliveryError::Fenced)?;
        let now = before
            .clip_tracks
            .iter()
            .find(|t| t.track_key == key)
            .ok_or(DeliveryError::Fenced)?;
        // The host reads from the last poll's record cursor. Even if the
        // source is identical, a new member effect invalidates this gesture.
        if old.source != now.source
            || old.pending != now.pending
            || before
                .clip_records
                .iter()
                .any(|(_, packet, _)| packet.members.iter().any(|member| member.track_key == key))
        {
            return Err(DeliveryError::Fenced);
        }
        Ok(now.pending.map_or(0, |p| p.command_id))
    };
    let mut ids = match action {
        ClipAction::Reserve(changes, ..) => changes
            .iter()
            .map(|change| check(change.track_key))
            .collect::<Result<Vec<_>, _>>()?,
        ClipAction::StopClip { track, .. } => vec![check(*track)?],
        _ => return Err(DeliveryError::Fenced),
    };
    if ids.iter().all(|id| *id == 0) {
        ids.clear();
    } else if !supported {
        return Err(DeliveryError::Unsupported);
    }
    Ok(ids)
}

fn same_beat(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 8. * f64::EPSILON * expected.abs().max(1.)
}

fn score_layout(csd: &str) -> Result<(f64, u32), EngineError> {
    let header = csd
        .split_once("<CsInstruments>")
        .map(|(_, rest)| rest)
        .unwrap_or(csd);
    let value = |label: &str| {
        header.lines().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == label).then_some(value.trim())
        })
    };
    let rate = value("sr")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|r| r.is_finite() && *r > 0.)
        .ok_or_else(|| EngineError::InvalidInput("Invalid shared audition sample rate".into()))?;
    let quantum = value("ksmps")
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|&k| k > 0)
        .ok_or_else(|| EngineError::InvalidInput("Invalid shared audition ksmps".into()))?;
    Ok((rate, quantum))
}

fn sync_project_clock(session: &mut Session, run: u64) {
    session.tx.active_candidate = None;
    session.clock.run = run;
    session.clock.pass = 0;
    session.clock.score = false;
    session.clock.launcher = false;
    session.clock.paused = false;
    session.clock.bounded = false;
}

fn rejected_tx(command: &'static str, outcome: TxOutcome, reason: TxReason) -> EngineError {
    EngineError::Rejected {
        command,
        message: format!("{outcome:?}: {reason:?}"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PublishAdmission {
    Unknown,
    Admitted,
    ReportedApplied,
}

#[derive(Debug)]
enum PublishReplyOutcome {
    Proceed(PublishAdmission),
    Rejected(String),
    Timeout(EngineError),
    Unresolved(EngineError),
}

#[derive(Debug, PartialEq, Eq)]
enum ClipPollOutcome {
    Pending,
    Applied,
    Rejected(String),
}

fn classify_publish_reply(
    revision: u64,
    response: Result<ClipDetails, EngineError>,
) -> PublishReplyOutcome {
    match response {
        Ok(details) => {
            let proof = details.proof;
            if proof.kind != 0 || proof.identity != revision || proof.revision != revision {
                return PublishReplyOutcome::Unresolved(EngineError::Protocol(
                    "mismatched Clip graph publication receipt",
                ));
            }
            match proof.code {
                ResultCode::Ready => PublishReplyOutcome::Proceed(PublishAdmission::Admitted),
                ResultCode::Applied => {
                    PublishReplyOutcome::Proceed(PublishAdmission::ReportedApplied)
                }
                // STALE_OWNER means our session no longer owns the engine.
                ResultCode::Stale if proof.reason == 2 => {
                    PublishReplyOutcome::Unresolved(rejected("Clip graph update", proof))
                }
                ResultCode::Rejected
                | ResultCode::Stale
                | ResultCode::Missed
                | ResultCode::Cancelled
                | ResultCode::Expired => {
                    PublishReplyOutcome::Rejected(rejected("Clip graph update", proof).to_string())
                }
                _ => PublishReplyOutcome::Unresolved(rejected("Clip graph update", proof)),
            }
        }
        Err(EngineError::Rejected { message, .. }) => PublishReplyOutcome::Rejected(message),
        Err(error @ EngineError::Timeout(_)) => PublishReplyOutcome::Timeout(error),
        Err(error) => PublishReplyOutcome::Unresolved(error),
    }
}

fn confirm_clip_publication(
    snapshot: &Snapshot,
    revision: u64,
    old_revision: u64,
    admission: &mut PublishAdmission,
) -> Result<ClipPollOutcome, DeliveryError> {
    if snapshot.applied == revision {
        let adopted = snapshot.records.iter().any(|(_, proof)| {
            proof.kind == 0
                && proof.code == ResultCode::Applied
                && proof.revision == revision
                && proof.reason == 0
        });
        if !adopted {
            return Err(DeliveryError::Unresolved(EngineError::Protocol(
                "missing Clip graph revision adoption record",
            )));
        }
        return Ok(ClipPollOutcome::Applied);
    }
    if snapshot.accepted == old_revision && snapshot.applied == old_revision {
        return match *admission {
            PublishAdmission::Admitted => Ok(ClipPollOutcome::Rejected(
                "Blue Engine rejected the Clip update; the previous version keeps playing.".into(),
            )),
            PublishAdmission::ReportedApplied => Err(DeliveryError::Unresolved(
                EngineError::Protocol("Clip graph reported Applied but snapshot stayed behind"),
            )),
            // Timed-out request may still be in flight: wait until it appears or times out.
            PublishAdmission::Unknown => Ok(ClipPollOutcome::Pending),
        };
    }
    if snapshot.accepted == revision {
        *admission = PublishAdmission::Admitted;
        return Ok(ClipPollOutcome::Pending);
    }
    Err(DeliveryError::Unresolved(EngineError::Protocol(
        "unexpected Clip graph revision state during readback",
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::shared::wire::{Readiness, Receipt};

    fn base_session() -> Session {
        Session {
            gain_clock: None,
            mixed: None,
            media: None,
            owner: Owner {
                session: 1,
                generation: 1,
            },
            revision: 1,
            wire_revision: 2,
            orchestra: None,
            next_wire_revision: 3,
            tracks: vec![1],
            clips: HashMap::from([(1, 1)]),
            retained_clips: vec![],
            rate: 48_000.,
            quantum: 64,
            limits: Limits {
                bytes: 4 * 1024 * 1024,
                events: 8192,
                pending: 4,
                commands: 8,
                due: 16,
                wraps: 1,
                voices: 128,
                terminal: 32,
                generations: 2,
                tracks: 16,
                clips: 16,
                readers: 0,
                records: 32,
            },
            record: 1,
            frame: 0,
            clock: ObservedClock::default(),
            score_range: None,
            next_id: 2,
            issued: HashMap::new(),
            tx: SharedAuditionState::default(),
        }
    }

    #[test]
    fn inserted_gain_requires_the_original_project_clock_even_after_clip_refresh() {
        let mut doc = blue_data::project::ProjectDocument::default();
        let xml = include_str!("../../../tests/fixtures/clips-launcher.blue");
        assert!(doc.load_xml(xml, "launcher.blue", "gain-clock").ok);
        let (mut score, _) = doc.prepare_clips(false, Default::default()).unwrap();
        let mut session = base_session();
        session.gain_clock = GainClock::from_score(&score);
        assert!(session.supports_gain(48000, 64));
        assert!(!session.supports_gain(44100, 64));
        assert!(!session.supports_gain(48000, 32));
        session.tx.active_candidate = Some(1);
        assert!(!session.supports_gain(48000, 64));
        session.tx.active_candidate = None;
        score.compiled_graph = None;
        score.startup.csd_text.clear();
        score.clips[0].events[0].pfields[0] = 3.;
        session.wire_revision += 1;
        // A new run, park and relaunch on the same performer retain the
        // original beat domain independently of transport participation.
        session.clock.launcher = true;
        session.clock.run += 1;
        assert!(session.supports_gain(48000, 64));
        let next_run = session.clock.run + 1;
        sync_project_clock(&mut session, next_run);
        assert!(session.supports_gain(48000, 64));
        session.clock.launcher = true;
        session.clock.run += 1;
        assert!(
            session
                .refreshed_gain_clock(&score, true)
                .unwrap()
                .is_some()
        );
        let mut changed = score.clone();
        changed.tempo[0].bpm *= 2.;
        assert!(session.refreshed_gain_clock(&changed, true).is_err());
        changed = score.clone();
        changed.revision += 1;
        assert!(session.refreshed_gain_clock(&changed, true).is_err());
        changed = score.clone();
        changed.document.push('x');
        assert!(session.refreshed_gain_clock(&changed, true).is_err());
        changed = score.clone();
        changed.start_beat += 1.;
        assert!(session.refreshed_gain_clock(&changed, true).is_err());
        assert!(session.supports_gain(48000, 64));
        session.gain_clock = session.refreshed_gain_clock(&changed, false).unwrap();
        assert!(!session.supports_gain(48000, 64));
        assert!(
            session
                .refreshed_gain_clock(&score, false)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn negotiated_track_limit_declines_before_publication() {
        let mut doc = blue_data::project::ProjectDocument::default();
        let xml = include_str!("../../../tests/fixtures/clips-launcher.blue");
        assert!(doc.load_xml(xml, "launcher.blue", "limits").ok);
        let (mut score, _) = doc.prepare_clips(false, Default::default()).unwrap();
        let mut session = base_session();
        session.limits.tracks = 128;
        let encode = |score: &PreparedClipScore| {
            wire::publish_clips(
                session.owner,
                session.wire_revision,
                score,
                None,
                session.limits,
            )
        };
        score.tracks = (1..=128).collect();
        encode(&score).unwrap();
        score.tracks.push(129);
        let prepared = encode(&score).map(|payload| (session, payload));
        let result = publish_prepared(prepared, |_, _| panic!("must not publish"));
        assert!(matches!(result, Err(EngineError::UnsupportedCapability(_))));
    }

    #[test]
    fn refusal_after_publication_never_permits_another_launch() {
        let result = publish_prepared(Ok((base_session(), vec![])), |_, _| {
            Err(EngineError::UnsupportedCapability("late routing refusal"))
        });
        assert!(matches!(
            result,
            Err(EngineError::Protocol("late routing refusal"))
        ));
    }

    fn poll() -> ClipSessionState {
        use crate::engine::ClipTrackState;
        let session = base_session();
        ClipSessionState {
            frame: 64,
            run_token: 1,
            beat: 0.,
            pass: 0,
            applied_revision: 1,
            applied_wire_revision: 2,
            limits: ClipLimits::default(),
            retained_clips: vec![11],
            commands_in_flight: false,
            sample_rate: session.rate,
            ksmps: session.quantum,
            transport: ScheduledTransport::Playing,
            score_participating: true,
            audition_active: false,
            loop_range: None,
            tracks: vec![ClipTrackState {
                track_key: 1,
                source: ClipSource::Clip(11),
                pending: None,
                phase_frames: None,
            }],
            results: vec![],
            effects: vec![],
            output: vec![],
            meters: None,
            meters_unavailable: false,
        }
    }

    #[test]
    fn failed_saved_send_bootstrap_retires_the_parked_worker_before_handoff() {
        use crate::engine::{
            Command, Curve, CurveKind, Delivery, DynamicMixerControl, test_engine_session,
        };
        use blue_data::project::{DynamicMixerKind, DynamicMixerTarget};
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc::sync_channel,
        };
        let target = DynamicMixerTarget {
            owner: "source-send".into(),
            parameter_id: "gain".into(),
            token: 1024,
            incarnation: 1,
            amount: 0.375,
            kind: DynamicMixerKind::Send,
        };
        let curve = || Curve {
            kind: CurveKind::Linear,
            resolution: "-1".into(),
            points: vec![(0., 0.125), (2., 0.75)],
        };
        for receipt in [
            None,
            Some(DynamicMixerTarget {
                owner: "other".into(),
                ..target.clone()
            }),
            Some(DynamicMixerTarget {
                incarnation: 2,
                ..target.clone()
            }),
        ] {
            let (tx, rx) = sync_channel(1);
            let mut session = test_engine_session(tx);
            session.dynamic_controls =
                receipt.map(|value| vec![DynamicMixerControl(Arc::new(value))].into());
            let dropped = session.dropped.clone();
            drop(rx); // A poll would produce Worker instead of Protocol.
            assert!(matches!(
                session.install_saved_sends(
                    1,
                    std::slice::from_ref(&target),
                    vec![(&target, curve())],
                    &AtomicBool::new(false)
                ),
                Err(EngineError::Protocol(_))
            ));
            assert!(dropped.load(Ordering::Acquire));
        }
        #[derive(Clone, Copy, Debug)]
        enum Fault {
            Playing,
            Unsupported,
            Rejected,
            SecondRejected,
            Uncertain,
            Cancelled,
            Stale,
        }
        for fault in [
            Fault::Playing,
            Fault::Unsupported,
            Fault::Rejected,
            Fault::SecondRejected,
            Fault::Uncertain,
            Fault::Cancelled,
            Fault::Stale,
        ] {
            let (tx, rx) = sync_channel(1);
            let mut session = test_engine_session(tx);
            let cancelled = Arc::new(AtomicBool::new(false));
            let retire = cancelled.clone();
            let dropped = session.dropped.clone();
            let handle = DynamicMixerControl(Arc::new(target.clone()));
            let first = DynamicMixerTarget {
                owner: "pre-send".into(),
                parameter_id: "pre-gain".into(),
                token: 1025,
                ..target.clone()
            };
            let mut curves = vec![(&target, curve())];
            let mut controls = vec![handle.clone()];
            if matches!(fault, Fault::SecondRejected) {
                curves.insert(0, (&first, curve()));
            }
            // Rejected has an independently manual first receipt. The
            // attempted write must still name the second receipt below.
            if matches!(fault, Fault::Rejected | Fault::SecondRejected) {
                controls.insert(0, DynamicMixerControl(Arc::new(first.clone())));
            }
            let targets: Vec<_> = controls.iter().map(|c| c.target().clone()).collect();
            session.dynamic_controls = Some(controls.into());
            let worker = thread::spawn(move || {
                let state = |playing: bool, stale: bool| {
                    let Command::ClipsState(reply) = rx.recv().unwrap() else {
                        panic!("expected a poll")
                    };
                    let mut snapshot = poll();
                    if !playing {
                        snapshot.transport = ScheduledTransport::Parked;
                        snapshot.score_participating = false;
                        snapshot.tracks.clear();
                    }
                    if stale {
                        snapshot.applied_revision += 1;
                    }
                    reply.send(Ok((snapshot, None))).unwrap();
                };
                state(matches!(fault, Fault::Playing), false);
                if matches!(fault, Fault::SecondRejected) {
                    let Command::Delivery(Delivery::RouteAutomation(bound, Some(_)), reply) =
                        rx.recv().unwrap()
                    else {
                        panic!("missing first curve")
                    };
                    assert_eq!(bound.target().token, 1025);
                    reply.send(Ok(())).unwrap();
                    state(false, false);
                }
                if !matches!(fault, Fault::Playing) {
                    let Command::Delivery(
                        Delivery::RouteAutomation(bound, Some(definition)),
                        reply,
                    ) = rx.recv().unwrap()
                    else {
                        panic!("expected only a saved Send curve")
                    };
                    assert!(Arc::ptr_eq(&bound.0, &handle.0));
                    assert_eq!(definition.points, curve().points);
                    let result = match fault {
                        Fault::Playing => unreachable!(),
                        Fault::Unsupported => Err(DeliveryError::Unsupported),
                        Fault::Rejected | Fault::SecondRejected => {
                            Err(DeliveryError::Rejected("full".into()))
                        }
                        Fault::Uncertain => Err(DeliveryError::Unresolved(EngineError::WrongPeer)),
                        Fault::Cancelled => {
                            retire.store(true, Ordering::Release);
                            Ok(())
                        }
                        Fault::Stale => Ok(()),
                    };
                    reply.send(result).unwrap();
                    if matches!(fault, Fault::Cancelled | Fault::Stale) {
                        state(false, true);
                    }
                }
                assert!(rx.recv().is_err(), "unexpected command after failure");
            });
            let error = session
                .install_saved_sends(1, &targets, curves, &cancelled)
                .err()
                .unwrap();
            assert!(dropped.load(Ordering::Acquire));
            worker.join().unwrap();
            assert!(
                matches!(
                    (fault, &error),
                    (
                        Fault::Playing | Fault::Unsupported | Fault::Stale,
                        EngineError::Protocol(_)
                    ) | (
                        Fault::Rejected | Fault::SecondRejected,
                        EngineError::Rejected { .. }
                    ) | (Fault::Uncertain, EngineError::WrongPeer)
                        | (Fault::Cancelled, EngineError::Cancelled)
                ),
                "{fault:?}: {error}"
            );
        }
    }

    #[test]
    fn observed_commands_require_the_latest_poll_of_the_same_session() {
        use crate::engine::{Command, test_engine_session};
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let mut first = test_engine_session(tx.clone());
        let mut second = test_engine_session(tx);
        let worker = std::thread::spawn(move || {
            for turn in 0..4 {
                if turn == 3 {
                    let Command::PublishClipsRevision(_, _, answer) = rx.recv().unwrap() else {
                        panic!("expected a publication")
                    };
                    answer.send(Err(DeliveryError::Fenced)).unwrap();
                }
                let Command::ClipsState(answer) = rx.recv().unwrap() else {
                    panic!("unexpected command")
                };
                answer.send(Ok((poll(), None))).unwrap();
            }
        });
        let (a, _) = first.observe_clips_with_meters().unwrap();
        let b = first.observe_clips().unwrap();
        let foreign = second.observe_clips().unwrap();
        let mut doc = blue_data::project::ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../fixtures/scheduled-piano-roll.blue"),
                "score.blue",
                "poll"
            )
            .ok
        );
        let graph = doc.prepare_scheduled_score().unwrap().into();
        assert!(matches!(
            second.publish_clips_revision(graph, None),
            Err(DeliveryError::Fenced)
        ));
        assert!(matches!(
            second.stop_observed_clip(1, 11, foreign.clone()),
            Err(DeliveryError::Fenced)
        ));
        let other = second.observe_clips().unwrap();
        worker.join().unwrap();
        for stale in [a, foreign, other] {
            assert!(matches!(
                first.stop_observed_clip(1, 11, stale),
                Err(DeliveryError::Fenced)
            ));
        }
        // Only this poll can reach the now-disconnected command channel.
        assert!(matches!(
            first.stop_observed_clip(1, 11, b.clone()),
            Err(DeliveryError::Unresolved(_))
        ));
        assert!(matches!(
            first.stop_observed_clip(1, 11, b),
            Err(DeliveryError::Fenced)
        ));
    }

    #[test]
    fn pending_fence_checks_the_second_snapshot_even_when_the_instance_is_reused() {
        use crate::engine::{ClipChange, ClipGrid, ClipMember, ClipPending, ClipTrackState};
        let session = base_session();
        let mut observed = poll();
        let mut before = Snapshot {
            readiness: Readiness::Ready,
            owner: session.owner,
            accepted: 2,
            applied: 2,
            frame: 128,
            last_command: 9,
            run: 1,
            beat: 0.1,
            pass: 0,
            transport: ScheduledTransport::Playing,
            participating: true,
            rate: session.rate,
            quantum: session.quantum,
            limits: session.limits,
            commands: vec![],
            overflow: false,
            records: vec![],
            track_keys: vec![1],
            score_tracks_only: false,
            score_readers: None,
            clip_tracks: observed.tracks.clone(),
            clip_retirement: Some(9),
            retained_clips: vec![11],
            clip_commands: vec![],
            clip_records: vec![],
        };
        let stop = ClipAction::StopClip {
            track: 1,
            instance: 11,
        };
        let scene = |source| {
            ClipAction::Reserve(
                vec![ClipChange {
                    track_key: 1,
                    source,
                    entry: ClipEntry::FromStart,
                }],
                ClipGrid::Immediate,
                true,
            )
        };
        assert!(
            pending_fence(&observed, &before, &stop, false)
                .unwrap()
                .is_empty()
        );
        before.clip_retirement = Some(8);
        assert!(matches!(
            pending_fence(&observed, &before, &stop, true),
            Err(DeliveryError::Fenced)
        ));
        before.clip_retirement = Some(9);
        before.clip_records.push((
            7,
            ClipDetails {
                proof: Receipt {
                    kind: 8,
                    code: ResultCode::Applied,
                    identity: 9,
                    run: 1,
                    revision: 2,
                    reason: 0,
                    effective: Some((128, 1)),
                },
                crossing: None,
                target: None,
                loop_range: None,
                members: vec![ClipMember {
                    track_key: 1,
                    source: ClipSource::Clip(11),
                    entry_beat: 0.,
                }],
            },
            0,
        ));
        for action in [
            &stop,
            &scene(ClipSource::Stopped),
            &scene(ClipSource::Score),
            &scene(ClipSource::Clip(11)),
        ] {
            assert!(matches!(
                pending_fence(&observed, &before, action, true),
                Err(DeliveryError::Fenced)
            ));
        }
        before.clip_records[0].1.members[0].track_key = 2;
        assert!(
            pending_fence(&observed, &before, &stop, false)
                .unwrap()
                .is_empty()
        );
        observed.tracks[0].pending = Some(ClipPending {
            command_id: 10,
            source: ClipSource::Clip(11),
            crossing: None,
        });
        assert!(matches!(
            pending_fence(&observed, &before, &stop, true),
            Err(DeliveryError::Fenced)
        ));
        before.last_command = 10;
        before.clip_retirement = Some(10);
        before.clip_records.clear();
        observed.tracks.push(ClipTrackState {
            track_key: 2,
            source: ClipSource::Score,
            pending: None,
            phase_frames: None,
        });
        before.clip_tracks.clone_from(&observed.tracks);
        let mixed = ClipAction::Reserve(
            [2, 1]
                .map(|track_key| ClipChange {
                    track_key,
                    source: ClipSource::Stopped,
                    entry: ClipEntry::FromStart,
                })
                .to_vec(),
            ClipGrid::Immediate,
            true,
        );
        assert_eq!(
            pending_fence(&observed, &before, &mixed, true).unwrap(),
            vec![0, 10]
        );
        assert!(matches!(
            pending_fence(&observed, &before, &stop, false),
            Err(DeliveryError::Unsupported)
        ));
        assert_eq!(
            pending_fence(&observed, &before, &stop, true).unwrap(),
            vec![10]
        );
    }

    #[test]
    fn verify_snapshot_accepts_publish_record_and_mixed_revision_commands() {
        let mut session = base_session();
        // Command 1 was issued on wire revision 2 before graph moved to 3.
        session.issued.insert(
            1,
            Issued {
                action: ClipAction::StopAll(crate::engine::ClipGrid::Immediate),
                revision: 2,
                run: 0,
                frame: 0,
                parked: false,
                crossing: None,
            },
        );
        // Graph revision 3 is now applied.
        session.wire_revision = 3;
        session.next_wire_revision = 4;

        let publish_proof = Receipt {
            kind: 0,
            code: ResultCode::Applied,
            identity: 3,
            run: 0,
            revision: 3,
            reason: 0,
            effective: Some((64, 0)),
        };
        let old_command_proof = Receipt {
            kind: 11,
            code: ResultCode::Applied,
            identity: 1,
            run: 0,
            revision: 2,
            reason: 0,
            effective: Some((128, 0)),
        };
        let snapshot = Snapshot {
            readiness: Readiness::Ready,
            owner: session.owner,
            accepted: 3,
            applied: 3,
            frame: 128,
            last_command: 1,
            run: 0,
            beat: 0.,
            pass: 0,
            transport: ScheduledTransport::Parked,
            participating: false,
            rate: 48_000.,
            quantum: 64,
            limits: session.limits,
            commands: vec![old_command_proof],
            overflow: false,
            records: vec![(2, publish_proof), (3, old_command_proof)],
            track_keys: vec![1],
            score_tracks_only: false,
            score_readers: None,
            clip_tracks: vec![],
            clip_retirement: Some(1),
            retained_clips: vec![1],
            clip_commands: vec![ClipDetails {
                proof: old_command_proof,
                crossing: None,
                target: None,
                members: vec![],
                loop_range: None,
            }],
            clip_records: vec![
                (
                    2,
                    ClipDetails {
                        proof: publish_proof,
                        crossing: None,
                        target: None,
                        members: vec![],
                        loop_range: None,
                    },
                    0,
                ),
                (
                    3,
                    ClipDetails {
                        proof: old_command_proof,
                        crossing: None,
                        target: None,
                        members: vec![],
                        loop_range: None,
                    },
                    0,
                ),
            ],
        };
        assert!(session.verify_snapshot(&snapshot).is_ok());
        // Valid receipts that arrived between observations still belong to
        // the caller. Preserve the cursor even when no Track is pending.
        assert!(matches!(
            session.publication_clock(&snapshot),
            Err(DeliveryError::Fenced)
        ));
        let mut observed = snapshot;
        observed.clip_records.clear();
        observed.records.clear();
        assert!(session.publication_clock(&observed).is_ok());
        // Retained results alone do not fence refresh, but a rewritten
        // crossing proof must never be accepted on the current revision.
        observed.clip_commands[0].proof.revision = session.wire_revision;
        assert!(matches!(
            session.publication_clock(&observed),
            Err(DeliveryError::Unresolved(_))
        ));

        // Recreate the earlier, consumed Stop All before it crossed.
        session.wire_revision = 2;
        observed.accepted = 2;
        observed.applied = 2;
        observed.clip_commands.clear();
        observed.commands.clear();
        observed.clip_tracks.push(crate::engine::ClipTrackState {
            track_key: 1,
            source: ClipSource::Clip(1),
            pending: Some(crate::engine::ClipPending {
                command_id: 1,
                source: ClipSource::Stopped,
                crossing: None,
            }),
            phase_frames: None,
        });
        assert!(matches!(
            session.publication_clock(&observed),
            Err(DeliveryError::Fenced)
        ));
        observed.clip_tracks[0].pending = None;
        assert!(session.publication_clock(&observed).is_ok());
    }

    #[test]
    fn publish_reply_and_readback_handle_rejected_stale_owner_and_timeout_safely() {
        let details = |code, reason, revision| ClipDetails {
            proof: Receipt {
                kind: 0,
                code,
                identity: revision,
                run: 0,
                revision,
                reason,
                effective: None,
            },
            crossing: None,
            target: None,
            members: vec![],
            loop_range: None,
        };
        assert!(matches!(
            classify_publish_reply(3, Ok(details(ResultCode::Ready, 0, 3))),
            PublishReplyOutcome::Proceed(PublishAdmission::Admitted)
        ));
        assert!(matches!(
            classify_publish_reply(3, Ok(details(ResultCode::Applied, 0, 3))),
            PublishReplyOutcome::Proceed(PublishAdmission::ReportedApplied)
        ));
        assert!(matches!(
            classify_publish_reply(3, Ok(details(ResultCode::Rejected, 0, 3))),
            PublishReplyOutcome::Rejected(_)
        ));
        assert!(matches!(
            classify_publish_reply(3, Ok(details(ResultCode::Stale, 1, 3))),
            PublishReplyOutcome::Rejected(_)
        ));
        // STALE_OWNER (reason == 2) must fail closed as Unresolved.
        assert!(matches!(
            classify_publish_reply(3, Ok(details(ResultCode::Stale, 2, 3))),
            PublishReplyOutcome::Unresolved(_)
        ));
        // Timeout must go through standby switch + readback, never direct rejection.
        assert!(matches!(
            classify_publish_reply(3, Err(EngineError::Timeout("timed out"))),
            PublishReplyOutcome::Timeout(_)
        ));

        let session = base_session();
        let make_snap = |accepted, applied, records| Snapshot {
            readiness: Readiness::Ready,
            owner: session.owner,
            accepted,
            applied,
            frame: 128,
            last_command: 0,
            run: 0,
            beat: 0.,
            pass: 0,
            transport: ScheduledTransport::Parked,
            participating: false,
            rate: 48_000.,
            quantum: 64,
            limits: session.limits,
            commands: vec![],
            overflow: false,
            records,
            track_keys: vec![1],
            score_tracks_only: false,
            score_readers: None,
            clip_tracks: vec![],
            clip_retirement: Some(0),
            retained_clips: vec![],
            clip_commands: vec![],
            clip_records: vec![],
        };

        // Timeout (Unknown) stays Pending on old_revision instead of assuming rejection.
        let mut unknown = PublishAdmission::Unknown;
        assert_eq!(
            confirm_clip_publication(&make_snap(2, 2, vec![]), 3, 2, &mut unknown).unwrap(),
            ClipPollOutcome::Pending
        );
        // Once engine accepts rev 3, Unknown promotes to Admitted.
        assert_eq!(
            confirm_clip_publication(&make_snap(3, 2, vec![]), 3, 2, &mut unknown).unwrap(),
            ClipPollOutcome::Pending
        );
        assert_eq!(unknown, PublishAdmission::Admitted);
        // Boundary rejection reverts accepted back to old_revision -> Rejected.
        assert!(matches!(
            confirm_clip_publication(&make_snap(2, 2, vec![]), 3, 2, &mut unknown).unwrap(),
            ClipPollOutcome::Rejected(_)
        ));
        // Applied without adoption record fails closed as Unresolved.
        let mut admitted = PublishAdmission::Admitted;
        assert!(matches!(
            confirm_clip_publication(&make_snap(3, 3, vec![]), 3, 2, &mut admitted),
            Err(DeliveryError::Unresolved(_))
        ));
        // Applied with adoption record succeeds.
        let record = (
            2,
            Receipt {
                kind: 0,
                code: ResultCode::Applied,
                identity: 3,
                run: 0,
                revision: 3,
                reason: 0,
                effective: Some((128, 0)),
            },
        );
        assert_eq!(
            confirm_clip_publication(&make_snap(3, 3, vec![record]), 3, 2, &mut admitted).unwrap(),
            ClipPollOutcome::Applied
        );
    }
}
