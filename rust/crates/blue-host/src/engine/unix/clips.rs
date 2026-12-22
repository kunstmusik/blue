//! One worker owns the compiled launcher, its transport and all mutations.
use super::{
    EngineError, EngineProgram, Peer, Request, TICK, protocol,
    scheduled::{
        check_identity, check_layout, check_readiness, check_shared_layout, expect_revision,
        rejected, wire_revision,
    },
};
use crate::engine::{
    ClipCrossing, ClipEffect, ClipEntry, ClipSessionState, ClipSource, ClipTicket, DeliveryError,
    ScheduledTransport,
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
    owner: Owner,
    revision: u32,
    tracks: Vec<u32>,
    clips: HashMap<u64, u32>,
    rate: f64,
    quantum: u32,
    limits: Limits,
    record: u64,
    frame: u64,
    clock: ObservedClock,
    score_range: Option<ScoreRange>,
    next_id: u64,
    issued: HashMap<u64, Issued>,
    tx: SharedAuditionState,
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
    run: u64,
    frame: u64,
    parked: bool,
    crossing: Option<ClipCrossing>,
}

impl Peer<'_> {
    pub(super) fn admit_clips(
        &mut self,
        score: PreparedClipScore,
        loop_range: Option<(f64, f64)>,
        program: &EngineProgram,
        deadline: Instant,
    ) -> Result<(), EngineError> {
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
        let payload = wire::publish_clips(owner, revision, &score, loop_range, initial.limits)?;
        if let Some((start, end)) = loop_range
            && (end - start) * (60. / score.tempo[0].bpm) * rate < f64::from(quantum)
        {
            return Err(EngineError::UnsupportedCapability(
                "The saved Score loop is shorter than one engine control period",
            ));
        }
        let reply = wire::clip_receipt(self.send(Request::SharedPublish, &payload, deadline)?)?;
        check_identity(reply.proof, 0, revision)?;
        if reply.proof.code != ResultCode::Ready {
            return Err(rejected("initial Clip graph publication", reply.proof));
        }
        expect_revision(
            reply.proof.revision == revision && reply.proof.run == 0 && reply.proof.reason == 0,
        )?;
        let writer = self.private.writer;
        protocol::ack(self.send(Request::StartShared, &writer, deadline)?)?;
        let mut tracks = score.tracks;
        tracks.sort_unstable();
        let mut session = Session {
            owner,
            revision: score.revision,
            tracks,
            clips: score
                .clips
                .iter()
                .map(|clip| (clip.instance_id, clip.track_key))
                .collect(),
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
        self.install_managed_input(owner, rate, session.revision);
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
            orchestra: 0,
            mixer: 0,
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
            orchestra: 0,
            mixer: 0,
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
            orchestra: 0,
            mixer: 0,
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

    fn run_clips_state(
        &mut self,
        session: &mut Session,
        deadline: Instant,
    ) -> Result<ClipSessionState, EngineError> {
        if session.tx.active_candidate.is_some() {
            let tx_snap = self.read_tx(session, deadline)?;
            match tx_snap.mode {
                TxMode::Audition => {
                    let tail = &self.child.tail;
                    let output = tail[tail.len() - self.child.pending..].to_vec();
                    self.child.pending = 0;
                    let (meters, meters_unavailable) =
                        self.meters.observe(tx_snap.run, true, Instant::now());
                    return Ok(ClipSessionState {
                        frame: tx_snap.frame,
                        run_token: tx_snap.run,
                        beat: tx_snap.beat,
                        pass: 0,
                        applied_revision: session.revision,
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
        if let Some((record, _)) = snapshot.records.last() {
            session.record = *record;
        }
        let tail = &self.child.tail;
        let output = tail[tail.len() - self.child.pending..].to_vec();
        self.child.pending = 0;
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
        let (meters, meters_unavailable) =
            self.meters.observe(snapshot.run, rendering, Instant::now());
        Ok(ClipSessionState {
            frame: snapshot.frame,
            run_token: snapshot.run,
            beat: snapshot.beat,
            pass: snapshot.pass,
            applied_revision: session.revision,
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

    pub(super) fn command_clips(
        &mut self,
        action: ClipAction,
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
        let result = self.submit_clip_command(&mut session, action, deadline);
        self.clips = Some(session);
        if retiring {
            self.meters.retire(Instant::now());
        }
        result
    }

    fn submit_clip_command(
        &mut self,
        session: &mut Session,
        action: ClipAction,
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
        session.prune(&before);
        let revision = wire_revision(session.revision);
        let id = session.next_id;
        session.next_id = id
            .checked_add(1)
            .ok_or_else(|| unresolved(EngineError::Protocol("Clip command IDs exhausted")))?;
        let payload = wire::clip_control(session.owner, id, revision, before.run, &action);
        let admission = self
            .send(Request::SharedControl, &payload, deadline)
            .and_then(wire::clip_receipt)
            .map_err(unresolved)?;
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
        let ticket =
            self.command_clips(ClipAction::Stop, deadline)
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
        self.check_layout(snapshot)?;
        let revision = wire_revision(self.revision);
        expect_revision(
            snapshot.accepted == revision
                && snapshot.applied == revision
                && snapshot.track_keys == self.tracks
                && snapshot.last_command < self.next_id
                && snapshot.clip_retirement.is_some(),
        )?;
        for track in &snapshot.clip_tracks {
            let known_source = |source| match source {
                ClipSource::Clip(id) => self.clips.get(&id) == Some(&track.track_key),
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
                && proof.revision == wire_revision(self.revision)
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
