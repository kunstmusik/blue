//! Shared Score admission and adoption on the same owned worker as ordinary
//! playback. A transport command result never advances a published revision.
use super::{EngineError, EngineProgram, Peer, Request, TICK, protocol};
use crate::engine::{
    DeliveryError, ScheduledApplied, ScheduledState, ScheduledTransport,
    shared::wire::{self, Control, Limits, Owner, Readiness, Receipt, ResultCode, Snapshot},
};
use blue_data::{
    project::{LiveOrchestraPlan, ScheduledScore},
    time::{Curve, TempoMap, TempoPoint},
};
use std::{ops::Range, thread, time::Instant};

pub(super) struct Session {
    pub(super) owner: Owner,
    pub(super) score: ScheduledScore,
    pub(super) orchestra: Option<super::orchestra::Session>,
    clock: TempoMap,
    limits: Limits,
    anchor: u64,
    run: u64,
    play_command: u64,
    last_record: u64,
    pub(super) requested: u32,
    last_frame: u64,
    rate: f64,
    quantum: u32,
    paused: bool,
    paused_at: Option<u64>,
    paused_frames: u64,
}

impl Peer<'_> {
    pub(super) fn admit_scheduled(
        &mut self,
        score: ScheduledScore,
        program: &EngineProgram,
        orchestra: Option<LiveOrchestraPlan>,
        play_score: bool,
        deadline: Instant,
    ) -> Result<(), EngineError> {
        let (rate, quantum) = check_layout(program)?;
        let clock = TempoMap::new(
            true,
            score
                .tempo
                .iter()
                .map(|point| TempoPoint {
                    beat: point.beat,
                    bpm: point.bpm,
                    curve: if point.linear {
                        Curve::Linear
                    } else {
                        Curve::Constant
                    },
                })
                .collect(),
        )
        .map_err(|error| EngineError::InvalidInput(error.into()))?;
        protocol::ack(self.send(Request::Score, program.score.as_bytes(), deadline)?)?;
        let initial = self.shared_read(Owner::default(), 0, deadline)?;
        if initial.owner.session != 0 || initial.applied != 0 || initial.accepted != 0 {
            return Err(EngineError::WrongPeer);
        }
        check_snapshot(&initial, rate, quantum)?;
        let mut nonce = [0; 8];
        nonce.copy_from_slice(&self.private.writer[..8]);
        let owner = Owner {
            session: u64::from_le_bytes(nonce).max(1),
            generation: initial.owner.generation,
        };
        let revision = wire_revision(score.revision);
        if score.events.len() > initial.limits.events {
            return Err(EngineError::UnsupportedCapability(
                "The initial Score exceeds the engine's scheduled event limit",
            ));
        }
        check_capacity(&score, &clock, rate, quantum, initial.limits)?;
        let payload = wire::publish(
            owner,
            revision,
            0,
            &score,
            Limits {
                bytes: protocol::MAX_REQUEST,
                ..initial.limits
            },
        )?;
        if payload.len() > initial.limits.bytes {
            return Err(EngineError::UnsupportedCapability(
                "The initial Score exceeds the engine's scheduled byte limit",
            ));
        }
        let receipt = self
            .send(Request::SharedPublish, &payload, deadline)
            .and_then(wire::receipt)?;
        check_identity(receipt, 0, revision)?;
        if !matches!(
            receipt.code,
            ResultCode::Ready | ResultCode::Reserved | ResultCode::Applied
        ) {
            return Err(rejected("initial shared Score publication", receipt));
        }
        let writer = self.private.writer;
        protocol::ack(self.send(Request::StartShared, &writer, deadline)?)?;

        let snapshot = loop {
            let snapshot = self.shared_read(owner, 0, deadline)?;
            check_owned_snapshot(&snapshot, rate, quantum)?;
            if snapshot.applied == revision {
                break snapshot;
            }
            expect_revision(snapshot.accepted == revision && snapshot.applied == 0)?;
            thread::sleep(TICK);
        };
        if !play_score {
            expect_revision(
                snapshot.accepted == revision
                    && snapshot.transport == ScheduledTransport::Parked
                    && !snapshot.participating
                    && snapshot.run == 0,
            )?;
            self.install_managed_input(owner, rate, score.revision);
            return Ok(());
        }
        let orchestra = orchestra
            .map(|plan| self.admit_orchestra(plan, owner, revision, deadline))
            .transpose()?;
        let last_record = snapshot.records.last().map_or(0, |(sequence, _)| *sequence);
        let play_id = next_id(&snapshot)?;
        let play = wire::control(
            owner,
            play_id,
            revision,
            snapshot.run,
            Control::Play {
                start: score.start_beat,
                end: score.bounded.then_some(score.end_beat),
            },
        );
        let receipt = self
            .send(Request::SharedControl, &play, deadline)
            .and_then(wire::receipt)?;
        check_identity(receipt, 1, play_id)?;
        if !matches!(
            receipt.code,
            ResultCode::Ready | ResultCode::Reserved | ResultCode::Applied
        ) {
            return Err(rejected("shared Score Play", receipt));
        }
        let (started, record) = self.wait_for_control(owner, last_record, play_id, 1, deadline)?;
        check_owned_snapshot(&started, rate, quantum)?;
        let running = started.run == record.run
            && started.participating
            && matches!(
                started.transport,
                ScheduledTransport::Playing | ScheduledTransport::Draining
            );
        expect_revision(
            started.accepted == revision
                && started.applied == revision
                && started.last_command == play_id
                && started.pass == 0
                && record.revision == revision
                && record.run != 0
                && (running || natural_completion(&started, owner, record.run, revision, play_id)),
        )?;
        let anchor = record
            .effective
            .ok_or(EngineError::Protocol("missing shared Play frame"))?
            .0;
        self.install_managed_input(owner, rate, score.revision);
        self.scheduled = Some(Session {
            owner,
            requested: score.revision,
            score,
            orchestra,
            clock,
            limits: initial.limits,
            anchor,
            run: record.run,
            play_command: play_id,
            last_frame: started.frame,
            last_record: started
                .records
                .last()
                .map_or(last_record, |(sequence, _)| *sequence),
            rate,
            quantum,
            paused: false,
            paused_at: None,
            paused_frames: 0,
        });
        Ok(())
    }

    pub(super) fn scheduled_state(
        &mut self,
        deadline: Instant,
    ) -> Result<ScheduledState, EngineError> {
        let mut session = self
            .scheduled
            .take()
            .ok_or(EngineError::UnsupportedCapability(
                "This pass has no shared Score transport",
            ))?;
        let snapshot = self.shared_read(session.owner, session.last_record, deadline)?;
        session.observe(&snapshot)?;
        expect_revision(
            snapshot.accepted == wire_revision(session.score.revision)
                && snapshot.applied == wire_revision(session.score.revision),
        )?;
        let transport = if session.completed(&snapshot) {
            ScheduledTransport::Completed
        } else {
            snapshot.transport
        };
        session.advance_records(&snapshot);
        let orchestra = session
            .orchestra
            .as_mut()
            .map(|live| self.observe_orchestra(live, session.owner, snapshot.applied, deadline))
            .transpose()?;
        let output = self.child.take_output();
        let (meters, meters_unavailable) = self.meters.observe(
            snapshot.run,
            transport != ScheduledTransport::Completed,
            Instant::now(),
        );
        let state = ScheduledState {
            frame: session.paused_at.unwrap_or(snapshot.frame),
            origin_frame: session.anchor.saturating_add(session.paused_frames),
            run_token: snapshot.run,
            beat: snapshot.beat,
            pass: snapshot.pass,
            requested_revision: session.requested,
            applied_revision: session.score.revision,
            sample_rate: snapshot.rate,
            ksmps: snapshot.quantum,
            transport,
            output,
            orchestra,
            meters,
            meters_unavailable,
        };
        self.scheduled = Some(session);
        Ok(state)
    }

    pub(super) fn pause_scheduled(
        &mut self,
        deadline: Instant,
    ) -> Result<ScheduledState, EngineError> {
        self.control_scheduled(Control::Pause, deadline)
    }

    pub(super) fn resume_scheduled(
        &mut self,
        deadline: Instant,
    ) -> Result<ScheduledState, EngineError> {
        self.control_scheduled(Control::Resume, deadline)
    }

    fn control_scheduled(
        &mut self,
        action: Control,
        deadline: Instant,
    ) -> Result<ScheduledState, EngineError> {
        let mut session = self
            .scheduled
            .take()
            .ok_or(EngineError::UnsupportedCapability(
                "This pass has no shared Score transport",
            ))?;
        let result = self.apply_scheduled_control(&mut session, action, deadline);
        self.scheduled = Some(session);
        result
    }

    fn apply_scheduled_control(
        &mut self,
        session: &mut Session,
        action: Control,
        deadline: Instant,
    ) -> Result<ScheduledState, EngineError> {
        let before = self.shared_read(session.owner, session.last_record, deadline)?;
        session.observe(&before)?;
        let revision = wire_revision(session.score.revision);
        expect_revision(before.accepted == revision && before.applied == revision)?;
        if session.completed(&before) {
            return Err(EngineError::InvalidInput(
                "The shared Score completed. Replay requires a fresh performance.".into(),
            ));
        }
        // Match RuntimeScoreTransport.cpp:272-275: Pause is only valid from Playing (not Draining).
        let valid = match action {
            Control::Pause => !session.paused && before.transport == ScheduledTransport::Playing,
            Control::Resume => session.paused && before.transport == ScheduledTransport::Paused,
            _ => false,
        };
        if !valid {
            return Err(EngineError::InvalidInput(
                "The shared Score cannot perform that action in its current state.".into(),
            ));
        }
        let id = next_id(&before)?;
        let kind = action.kind();
        let payload = wire::control(session.owner, id, revision, before.run, action);
        let admission = self
            .send(Request::SharedControl, &payload, deadline)
            .and_then(wire::receipt)?;
        check_identity(admission, kind, id)?;
        expect_revision(admission.revision == revision)?;
        if admission.code == ResultCode::Stale && matches!(admission.reason, 2 | 4) {
            let after = self.shared_read(session.owner, session.last_record, deadline)?;
            check_owned_snapshot(&after, session.rate, session.quantum)?;
            if natural_completion(
                &after,
                session.owner,
                session.run,
                revision,
                before.last_command,
            ) {
                session.paused = false;
                session.paused_at = None;
                session.last_frame = after.frame;
                session.advance_records(&after);
                return self.scheduled_state_from(
                    session,
                    &after,
                    ScheduledTransport::Completed,
                    None,
                );
            }
            return Err(rejected("shared Score transport", admission));
        }
        if !matches!(
            admission.code,
            ResultCode::Ready | ResultCode::Reserved | ResultCode::Applied
        ) {
            return Err(rejected("shared Score transport", admission));
        }
        // Record the admitted command id immediately so a boundary rejection
        // keeps `last_command` synchronized for subsequent state polls.
        session.play_command = id;
        let (after, record) =
            match self.wait_for_control_or_completion(session, id, kind, revision, deadline)? {
                Some(pair) => pair,
                None => {
                    let after = self.shared_read(session.owner, session.last_record, deadline)?;
                    check_owned_snapshot(&after, session.rate, session.quantum)?;
                    session.paused = false;
                    session.paused_at = None;
                    session.last_frame = after.frame;
                    session.advance_records(&after);
                    return self.scheduled_state_from(
                        session,
                        &after,
                        ScheduledTransport::Completed,
                        None,
                    );
                }
            };
        check_owned_snapshot(&after, session.rate, session.quantum)?;
        expect_revision(
            after.accepted == revision
                && after.applied == revision
                && after.last_command == id
                && after.pass == 0
                && record.revision == revision,
        )?;
        let (effective_frame, _) = record.effective.ok_or(EngineError::Protocol(
            "missing shared Score transport frame",
        ))?;
        let completed = matches!(action, Control::Resume)
            && natural_completion(&after, session.owner, session.run, revision, id);
        let expected_transport = match action {
            Control::Pause => {
                after.run == session.run
                    && record.run == session.run
                    && after.participating
                    && after.transport == ScheduledTransport::Paused
            }
            Control::Resume => {
                completed
                    || (after.run == session.run
                        && record.run == session.run
                        && after.participating
                        && matches!(
                            after.transport,
                            ScheduledTransport::Playing | ScheduledTransport::Draining
                        ))
            }
            _ => false,
        };
        expect_revision(expected_transport)?;
        match action {
            Control::Pause => {
                session.paused = true;
                session.paused_at = Some(effective_frame);
            }
            Control::Resume => {
                let pause_frame = session
                    .paused_at
                    .take()
                    .ok_or(EngineError::Protocol("missing shared Score pause frame"))?;
                session.paused_frames = session
                    .paused_frames
                    .saturating_add(effective_frame.saturating_sub(pause_frame));
                session.paused = false;
            }
            _ => {
                return Err(EngineError::Protocol(
                    "unexpected shared Score transport action",
                ));
            }
        }
        session.last_frame = after.frame;
        session.advance_records(&after);
        let orchestra = session
            .orchestra
            .as_mut()
            .map(|live| self.observe_orchestra(live, session.owner, after.applied, deadline))
            .transpose()?;
        let transport = if completed {
            ScheduledTransport::Completed
        } else {
            after.transport
        };
        self.scheduled_state_from(session, &after, transport, orchestra)
    }

    fn wait_for_control_or_completion(
        &mut self,
        session: &Session,
        id: u64,
        kind: u8,
        revision: u64,
        deadline: Instant,
    ) -> Result<Option<(Snapshot, Receipt)>, EngineError> {
        loop {
            let state = self.shared_read(session.owner, session.last_record, deadline)?;
            expect_revision(!state.overflow && state.readiness == Readiness::Ready)?;
            if let Some((_, receipt)) = state
                .records
                .iter()
                .find(|(_, receipt)| receipt.kind == kind && receipt.identity == id)
            {
                let receipt = *receipt;
                if receipt.code == ResultCode::Applied
                    && receipt.reason == 0
                    && receipt.effective.is_some()
                {
                    return Ok(Some((state, receipt)));
                }
                return Err(rejected("shared Score transport", receipt));
            }
            if let Some(receipt) = state.commands.iter().find(|receipt| receipt.identity == id) {
                if receipt.code == ResultCode::Stale
                    && matches!(receipt.reason, 2 | 4)
                    && natural_completion(&state, session.owner, session.run, revision, id)
                {
                    return Ok(None);
                }
                if !matches!(
                    receipt.code,
                    ResultCode::Reserved | ResultCode::Ready | ResultCode::Applied
                ) {
                    return Err(rejected("shared Score transport", *receipt));
                }
            }
            thread::sleep(TICK);
        }
    }

    fn scheduled_state_from(
        &mut self,
        session: &Session,
        snapshot: &Snapshot,
        transport: ScheduledTransport,
        orchestra: Option<crate::engine::OrchestraState>,
    ) -> Result<ScheduledState, EngineError> {
        let output = self.child.take_output();
        let (meters, meters_unavailable) = self.meters.observe(
            snapshot.run,
            transport != ScheduledTransport::Completed,
            Instant::now(),
        );
        Ok(ScheduledState {
            frame: session.paused_at.unwrap_or(snapshot.frame),
            origin_frame: session.anchor.saturating_add(session.paused_frames),
            run_token: snapshot.run,
            beat: snapshot.beat,
            pass: snapshot.pass,
            requested_revision: session.requested,
            applied_revision: session.score.revision,
            sample_rate: snapshot.rate,
            ksmps: snapshot.quantum,
            transport,
            output,
            orchestra,
            meters,
            meters_unavailable,
        })
    }

    pub(super) fn publish_scheduled(
        &mut self,
        candidate: ScheduledScore,
        deadline: Instant,
    ) -> Result<ScheduledApplied, DeliveryError> {
        let Some(mut session) = self.scheduled.take() else {
            return Err(DeliveryError::Unsupported);
        };
        let result = self.apply_note_move(&mut session, candidate, deadline);
        self.scheduled = Some(session);
        result
    }

    fn apply_note_move(
        &mut self,
        session: &mut Session,
        candidate: ScheduledScore,
        deadline: Instant,
    ) -> Result<ScheduledApplied, DeliveryError> {
        if session.paused {
            return Err(DeliveryError::Rejected(
                "Resume playback before publishing live Score edits.".into(),
            ));
        }
        if session
            .orchestra
            .as_ref()
            .is_some_and(|live| !live.permits_note_move(candidate.revision))
        {
            return Err(DeliveryError::InvalidInput(
                "The live Orchestra owner changed before this note move.".into(),
            ));
        }
        let note = candidate
            .note_move_from(&session.score)
            .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
        if candidate.revision <= session.requested {
            return Err(DeliveryError::InvalidInput(
                "Shared Score revision has already been requested".into(),
            ));
        }
        let cutoff = session
            .onset_cutoff(note.old_start_beat.min(note.new_start_beat))
            .ok_or_else(|| {
                DeliveryError::InvalidInput("The note onset is outside the sounding run".into())
            })?;
        let revision = wire_revision(candidate.revision);
        let base = wire_revision(session.score.revision);
        check_capacity(
            &candidate,
            &session.clock,
            session.rate,
            session.quantum,
            session.limits,
        )
        .map_err(|e| DeliveryError::InvalidInput(e.to_string()))?;
        let payload = wire::publish(session.owner, revision, base, &candidate, session.limits)
            .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
        session.requested = candidate.revision;
        let before = self
            .shared_read(session.owner, session.last_record, deadline)
            .map_err(DeliveryError::Unresolved)?;
        session
            .observe(&before)
            .map_err(DeliveryError::Unresolved)?;
        expect_revision(before.accepted == base && before.applied == base)
            .map_err(DeliveryError::Unresolved)?;
        session.advance_records(&before);
        if before.transport != ScheduledTransport::Playing
            || !before.participating
            || before.frame >= cutoff
            || before.beat >= note.old_start_beat.min(note.new_start_beat)
        {
            return Err(DeliveryError::Rejected(
                "The note move missed its playback window. Replay to hear the edit.".into(),
            ));
        }
        let first = self.recovery_deadline(deadline);
        let response = self
            .send(Request::SharedPublish, &payload, first)
            .and_then(wire::receipt);
        let mut admission = match response {
            Ok(receipt) => {
                check_identity(receipt, 0, revision).map_err(DeliveryError::Unresolved)?;
                expect_revision(receipt.revision == revision && receipt.run == session.run)
                    .map_err(DeliveryError::Unresolved)?;
                match receipt.code {
                    ResultCode::Rejected => {
                        return Err(DeliveryError::Rejected(
                            rejected("shared Score update", receipt).to_string(),
                        ));
                    }
                    ResultCode::Reserved | ResultCode::Ready => Admission::Admitted,
                    ResultCode::Applied => Admission::ReportedApplied,
                    _ => {
                        return Err(DeliveryError::Unresolved(rejected(
                            "shared Score update",
                            receipt,
                        )));
                    }
                }
            }
            Err(EngineError::Rejected { message, .. }) => {
                return Err(DeliveryError::Rejected(message));
            }
            Err(EngineError::Timeout(_)) if self.use_standby() => Admission::Unknown,
            Err(error) => return Err(DeliveryError::Unresolved(error)),
        };
        loop {
            let snapshot = self
                .shared_read(session.owner, session.last_record, deadline)
                .map_err(DeliveryError::Unresolved)?;
            session
                .observe(&snapshot)
                .map_err(DeliveryError::Unresolved)?;
            let applied = confirm_publication(
                &snapshot,
                session.run,
                revision,
                base,
                before.frame..cutoff,
                &mut admission,
            );
            session.advance_records(&snapshot);
            if let Some(frame) = applied? {
                let revision = candidate.revision;
                session.score = candidate;
                return Ok(ScheduledApplied { revision, frame });
            }
            thread::sleep(TICK);
        }
    }

    pub(super) fn stop_scheduled(&mut self, deadline: Instant) -> Result<(), EngineError> {
        let Some(session) = self.scheduled.take() else {
            return Ok(());
        };
        let snapshot = self.shared_read(session.owner, session.last_record, deadline)?;
        if matches!(
            snapshot.transport,
            ScheduledTransport::Completed | ScheduledTransport::Parked
        ) {
            return Ok(());
        }
        let stop_id = next_id(&snapshot)?;
        let payload = wire::control(
            session.owner,
            stop_id,
            snapshot.applied,
            snapshot.run,
            Control::Stop,
        );
        let receipt = self
            .send(Request::SharedControl, &payload, deadline)
            .and_then(wire::receipt)?;
        check_identity(receipt, 6, stop_id)?;
        if receipt.code == ResultCode::Stale && matches!(receipt.reason, 2 | 4) {
            let after = self.shared_read(session.owner, session.last_record, deadline)?;
            return expect_revision(matches!(
                after.transport,
                ScheduledTransport::Parked | ScheduledTransport::Completed
            ));
        }
        if !matches!(
            receipt.code,
            ResultCode::Reserved | ResultCode::Ready | ResultCode::Applied
        ) {
            return Err(rejected("shared Score Stop", receipt));
        }
        let stopped = match self.wait_for_control_or_completion(
            &session,
            stop_id,
            6,
            snapshot.applied,
            deadline,
        )? {
            Some((stopped, _)) => stopped,
            None => self.shared_read(session.owner, session.last_record, deadline)?,
        };
        expect_revision(matches!(
            stopped.transport,
            ScheduledTransport::Parked | ScheduledTransport::Completed
        ))
    }

    pub(super) fn shared_read(
        &mut self,
        owner: Owner,
        after: u64,
        deadline: Instant,
    ) -> Result<Snapshot, EngineError> {
        let bytes = self.send(Request::SharedRead, &wire::read(owner, after), deadline)?;
        let snapshot = wire::snapshot(bytes, false)?;
        if owner != Owner::default() && snapshot.owner != owner {
            return Err(EngineError::WrongPeer);
        }
        expect_revision(snapshot.records.iter().all(|(id, receipt)| {
            *id > after
                && receipt
                    .effective
                    .is_some_and(|(frame, _)| frame <= snapshot.frame)
        }))?;
        Ok(snapshot)
    }

    pub(super) fn wait_for_control(
        &mut self,
        owner: Owner,
        after: u64,
        id: u64,
        kind: u8,
        deadline: Instant,
    ) -> Result<(Snapshot, Receipt), EngineError> {
        loop {
            let state = self.shared_read(owner, after, deadline)?;
            expect_revision(!state.overflow && state.readiness == Readiness::Ready)?;
            if let Some((_, receipt)) = state
                .records
                .iter()
                .find(|(_, receipt)| receipt.kind == kind && receipt.identity == id)
            {
                let receipt = *receipt;
                if receipt.code == ResultCode::Applied
                    && receipt.reason == 0
                    && receipt.effective.is_some()
                {
                    return Ok((state, receipt));
                }
                return Err(rejected("shared Score transport", receipt));
            }
            if let Some(receipt) = state.commands.iter().find(|receipt| receipt.identity == id)
                && !matches!(
                    receipt.code,
                    ResultCode::Reserved | ResultCode::Ready | ResultCode::Applied
                )
            {
                return Err(rejected("shared Score transport", *receipt));
            }
            thread::sleep(TICK);
        }
    }
}

impl Session {
    fn observe(&mut self, state: &Snapshot) -> Result<(), EngineError> {
        check_owned_snapshot(state, self.rate, self.quantum)?;
        expect_revision(
            !state.overflow
                && state.frame >= self.last_frame
                && state.last_command == self.play_command
                && state.pass == 0
                && if self.paused {
                    state.run == self.run
                        && state.participating
                        && state.transport == ScheduledTransport::Paused
                } else {
                    state.run == self.run || self.completed(state)
                },
        )?;
        self.last_frame = state.frame;
        Ok(())
    }

    fn completed(&self, state: &Snapshot) -> bool {
        !self.paused
            && natural_completion(
                state,
                self.owner,
                self.run,
                wire_revision(self.score.revision),
                self.play_command,
            )
    }

    fn advance_records(&mut self, snapshot: &Snapshot) {
        if let Some((id, _)) = snapshot.records.last() {
            self.last_record = *id;
        }
    }

    fn onset_cutoff(&self, beat: f64) -> Option<u64> {
        let elapsed =
            self.clock.beats_to_seconds(beat) - self.clock.beats_to_seconds(self.score.start_beat);
        let periods = elapsed * self.rate / f64::from(self.quantum);
        if !periods.is_finite() || periods <= 1. || periods >= (1_u64 << 52) as f64 {
            return None;
        }
        // Use the preceding complete block. Native stock timing rounds to
        // nearest; the extra block leaves room for clock rounding.
        let frames = (periods.floor() as u64 - 1).checked_mul(self.quantum.into())?;
        self.anchor
            .checked_add(self.paused_frames)?
            .checked_add(frames)
    }
}

// Shared Score reserves a voice through the block following note-off. Check
// before publication, while ordinary playback is still a safe fallback.
fn check_capacity(
    score: &ScheduledScore,
    clock: &TempoMap,
    rate: f64,
    quantum: u32,
    limits: Limits,
) -> Result<(), EngineError> {
    let frame = |beat| clock.beats_to_seconds(beat) * rate;
    let block = f64::from(quantum);
    let events = &score.events;
    if events
        .windows(limits.due + 1)
        .any(|group| frame(group[limits.due].start_beat) - frame(group[0].start_beat) < block)
    {
        return Err(EngineError::UnsupportedCapability(
            "The Score exceeds the scheduled starts per block",
        ));
    }
    let capacity = limits.voices.min(limits.terminal);
    if events.len() > capacity {
        let mut releases: Vec<_> = events
            .iter()
            .map(|event| frame(event.end_beat) + block)
            .collect();
        releases.sort_unstable_by(f64::total_cmp);
        for (index, event) in events.iter().enumerate().skip(capacity) {
            // At least index + 1 - capacity voices must already have retired.
            if releases[index - capacity] > frame(event.start_beat) {
                return Err(EngineError::UnsupportedCapability(
                    "The Score exceeds the scheduled voice limit",
                ));
            }
        }
    }
    Ok(())
}

pub(super) fn check_layout(program: &EngineProgram) -> Result<(f64, u32), EngineError> {
    let header = program
        .orchestra
        .split_once(";@blue-score-host-v1")
        .ok_or(EngineError::Protocol(
            "missing shared Score host declarations",
        ))?
        .0;
    let value = |label| {
        header.lines().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == label).then_some(value.trim())
        })
    };
    let rate: f64 = value("sr")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.);
    let quantum: u32 = value("ksmps")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let channels: u32 = value("nchnls")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    if !program
        .orchestra
        .lines()
        .any(|line| line == ";@blue-score-shared-v1")
        || program
            .orchestra
            .lines()
            .any(|line| line == ";@blue-score-shared-stock-v1")
        || !rate.is_finite()
        || rate <= 0.
        || quantum == 0
        || !(1..=256).contains(&channels)
        || u64::from(quantum) * u64::from(channels) > i32::MAX as u64
    {
        return Err(EngineError::UnsupportedCapability(
            "Incompatible shared Score startup layout",
        ));
    }
    Ok((rate, quantum))
}

pub(super) fn check_snapshot(
    snapshot: &Snapshot,
    rate: f64,
    quantum: u32,
) -> Result<(), EngineError> {
    check_shared_layout(snapshot, rate, quantum, &[])
}

pub(super) fn check_shared_layout(
    snapshot: &Snapshot,
    rate: f64,
    quantum: u32,
    tracks: &[u32],
) -> Result<(), EngineError> {
    check_readiness(snapshot, rate, quantum)?;
    if snapshot.track_keys != tracks || !snapshot.score_tracks_only {
        return Err(EngineError::UnsupportedCapability(
            "Shared Score layout differs from compilation",
        ));
    }
    Ok(())
}

pub(super) fn check_readiness(
    snapshot: &Snapshot,
    rate: f64,
    quantum: u32,
) -> Result<(), EngineError> {
    let reason = match snapshot.readiness {
        Readiness::Ready => {
            if snapshot.rate != rate || snapshot.quantum != quantum {
                return Err(EngineError::UnsupportedCapability(
                    "Shared Score layout differs from compilation",
                ));
            }
            return Ok(());
        }
        Readiness::NoEngine => "No shared Score engine is available",
        Readiness::IncompatibleRuntime => "Csound cannot host the shared Score runtime",
        Readiness::UnsupportedProgram => "The startup program cannot use shared Score playback",
        Readiness::UnavailableDevice => {
            "The selected audio device cannot host shared Score playback"
        }
        Readiness::ProfileMismatch => "The device rejected the shared Score layout",
        Readiness::StaleOwner => return Err(EngineError::WrongPeer),
        Readiness::HostFault => {
            return Err(EngineError::Performance(format!(
                "Shared Score failed at frame {}",
                snapshot.frame
            )));
        }
    };
    Err(EngineError::UnsupportedCapability(reason))
}

pub(super) fn check_owned_snapshot(
    snapshot: &Snapshot,
    rate: f64,
    quantum: u32,
) -> Result<(), EngineError> {
    check_snapshot(snapshot, rate, quantum).map_err(|error| match error {
        // Startup fallback is available only before the first publication.
        EngineError::UnsupportedCapability(reason) => EngineError::Performance(reason.into()),
        other => other,
    })
}

fn natural_completion(
    snapshot: &Snapshot,
    owner: Owner,
    run: u64,
    revision: u64,
    play: u64,
) -> bool {
    snapshot.readiness == Readiness::Ready
        && snapshot.owner == owner
        && snapshot.track_keys.is_empty()
        && !snapshot.overflow
        && snapshot.pass == 0
        && snapshot.accepted == revision
        && snapshot.applied == revision
        && snapshot.last_command == play
        && run.checked_add(1) == Some(snapshot.run)
        && !snapshot.participating
        && matches!(
            snapshot.transport,
            ScheduledTransport::Parked | ScheduledTransport::Completed
        )
}

pub(super) fn check_identity(receipt: Receipt, kind: u8, id: u64) -> Result<(), EngineError> {
    expect_revision(receipt.identity == id && receipt.kind == kind)
}

pub(super) fn expect_revision(valid: bool) -> Result<(), EngineError> {
    if valid {
        Ok(())
    } else {
        Err(EngineError::Protocol(
            "shared Score response did not match its run and revision",
        ))
    }
}

pub(super) fn rejected(command: &'static str, receipt: Receipt) -> EngineError {
    EngineError::Rejected {
        command,
        message: format!(
            "{:?}: {}",
            receipt.code,
            [
                "no diagnostic supplied",
                "the candidate exceeds engine capacity",
                "the engine owner changed",
                "the applied revision changed",
                "the transport run changed",
                "the revision conflicts with a retained candidate",
                "an engine binding is missing",
                "the candidate or transport is invalid",
                "the engine performance failed",
                "the engine is not ready",
                "another request superseded this one",
                "the sounding source changed",
            ]
            .get(usize::from(receipt.reason))
            .copied()
            .unwrap_or("unknown reason")
        ),
    }
}

pub(super) fn next_id(snapshot: &Snapshot) -> Result<u64, EngineError> {
    snapshot
        .last_command
        .checked_add(1)
        .ok_or(EngineError::Protocol(
            "shared transport command IDs exhausted",
        ))
}

pub(super) fn wire_revision(revision: u32) -> u64 {
    u64::from(revision) + 1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Admission {
    Unknown,
    Admitted,
    ReportedApplied,
}

fn confirm_publication(
    snapshot: &Snapshot,
    run: u64,
    revision: u64,
    base: u64,
    window: Range<u64>,
    admission: &mut Admission,
) -> Result<Option<u64>, DeliveryError> {
    let unresolved = DeliveryError::Unresolved;
    expect_revision(
        !snapshot.overflow
            && snapshot.run == run
            && snapshot.pass == 0
            && (snapshot.applied == base || snapshot.applied == revision)
            && (snapshot.accepted == base || snapshot.accepted == revision),
    )
    .map_err(unresolved)?;
    if let Some((_, receipt)) = snapshot
        .records
        .iter()
        .find(|(_, receipt)| receipt.kind == 0 && receipt.identity == revision)
    {
        let frame = receipt
            .effective
            .ok_or_else(|| {
                unresolved(EngineError::Protocol(
                    "missing shared Score publication frame",
                ))
            })?
            .0;
        expect_revision(
            receipt.run == run
                && receipt.revision == revision
                && receipt.code == ResultCode::Applied
                && receipt.reason == 0
                && frame <= snapshot.frame
                && frame >= window.start
                && snapshot.applied == revision
                && snapshot.accepted == revision,
        )
        .map_err(unresolved)?;
        if frame >= window.end {
            return Err(unresolved(EngineError::Protocol(
                "shared Score revision applied after the safe onset window",
            )));
        }
        return Ok(Some(frame));
    }
    if snapshot.accepted == base && snapshot.applied == base && *admission == Admission::Admitted {
        // Native reclaims a boundary-rejected candidate by reverting
        // acceptedRevision to appliedRevision without an applied record.
        return Err(DeliveryError::Rejected(
            "Blue Engine rejected the prepared note move at the playback boundary. The previous revision is still active.".into(),
        ));
    }
    if snapshot.applied == revision
        || snapshot.frame >= window.end
        || *admission == Admission::ReportedApplied
    {
        return Err(unresolved(EngineError::Protocol(
            "shared Score adoption could not be confirmed before the note onset",
        )));
    }
    if snapshot.accepted == revision {
        *admission = Admission::Admitted;
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepared_tracks_must_remain_on_score_with_no_pending_switch() {
        let (mut snapshot, _) = publication();
        snapshot.track_keys.push(7);
        assert!(check_shared_layout(&snapshot, 48000., 32, &[7]).is_ok());
        snapshot.score_tracks_only = false;
        assert!(check_shared_layout(&snapshot, 48000., 32, &[7]).is_err());
    }

    fn publication() -> (Snapshot, Receipt) {
        let receipt = Receipt {
            identity: 9,
            kind: 0,
            code: ResultCode::Applied,
            run: 3,
            revision: 9,
            reason: 0,
            effective: Some((96, 0)),
        };
        (
            Snapshot {
                readiness: Readiness::Ready,
                owner: Owner {
                    session: 1,
                    generation: 2,
                },
                accepted: 9,
                applied: 9,
                frame: 128,
                last_command: 9,
                run: 3,
                beat: 1.,
                pass: 0,
                transport: ScheduledTransport::Playing,
                participating: true,
                rate: 48_000.,
                quantum: 32,
                limits: Limits {
                    bytes: 4 * 1024 * 1024,
                    events: 8192,
                    pending: 16,
                    commands: 32,
                    due: 64,
                    wraps: 1,
                    voices: 4096,
                    terminal: 4096,
                    generations: 2,
                    tracks: 128,
                    clips: 128,
                    readers: 8192,
                    records: 32,
                },
                commands: vec![Receipt { kind: 1, ..receipt }],
                overflow: false,
                records: vec![(2, receipt)],
                track_keys: vec![],
                score_tracks_only: true,
                score_readers: None,
                clip_tracks: vec![],
                clip_retirement: None,
                retained_clips: vec![],
                clip_commands: vec![],
                clip_records: vec![],
            },
            receipt,
        )
    }

    #[test]
    fn requires_exact_publication_record_before_both_onsets() {
        let (mut snapshot, receipt) = publication();
        let confirm = |snapshot: &Snapshot, run, window| {
            confirm_publication(snapshot, run, 9, 8, window, &mut Admission::Unknown)
        };
        assert_eq!(confirm(&snapshot, 3, 64..160).unwrap(), Some(96));
        assert!(confirm(&snapshot, 3, 64..96).is_err());
        assert!(confirm(&snapshot, 3, 97..160).is_err());
        assert!(confirm(&snapshot, 4, 64..160).is_err());
        snapshot.pass = 1;
        assert!(confirm(&snapshot, 3, 64..160).is_err());
        snapshot.pass = 0;
        snapshot.overflow = true;
        assert!(confirm(&snapshot, 3, 64..160).is_err());
        snapshot.overflow = false;
        snapshot.records = vec![(2, Receipt { kind: 1, ..receipt })];
        assert!(confirm(&snapshot, 3, 64..160).is_err());
        snapshot.applied = 8;
        assert_eq!(confirm(&snapshot, 3, 64..160).unwrap(), None);
        assert!(confirm(&snapshot, 3, 64..128).is_err());
    }

    #[test]
    fn return_to_previous_revision_requires_evidence_the_candidate_was_admitted() {
        let (mut snapshot, _) = publication();
        snapshot.records.clear();
        snapshot.applied = 8;
        snapshot.accepted = 8;
        let mut admission = Admission::Unknown;
        assert_eq!(
            confirm_publication(&snapshot, 3, 9, 8, 64..160, &mut admission).unwrap(),
            None
        );
        snapshot.accepted = 9;
        assert_eq!(
            confirm_publication(&snapshot, 3, 9, 8, 64..160, &mut admission).unwrap(),
            None
        );
        assert_eq!(admission, Admission::Admitted);
        snapshot.accepted = 8;
        assert!(matches!(
            confirm_publication(&snapshot, 3, 9, 8, 64..128, &mut admission),
            Err(DeliveryError::Rejected(_))
        ));
        assert!(matches!(
            confirm_publication(&snapshot, 3, 9, 8, 64..160, &mut Admission::ReportedApplied),
            Err(DeliveryError::Unresolved(_))
        ));
    }

    #[test]
    fn parked_score_completes_only_after_its_own_uncontested_play() {
        let (mut snapshot, _) = publication();
        let owner = snapshot.owner;
        snapshot.transport = ScheduledTransport::Parked;
        snapshot.participating = false;
        snapshot.run = 4;
        assert!(natural_completion(&snapshot, owner, 3, 9, 9));
        assert!(!natural_completion(&snapshot, Owner::default(), 3, 9, 9));
        assert!(!natural_completion(&snapshot, owner, 3, 8, 9));
        assert!(!natural_completion(&snapshot, owner, 3, 9, 8));
        snapshot.participating = true;
        assert!(!natural_completion(&snapshot, owner, 3, 9, 9));
    }
}
