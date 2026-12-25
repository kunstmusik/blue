//! Immutable private recordings for one verified shared playback revision.
use super::{
    EngineError, EngineProgram, Peer, Request, TICK, protocol,
    scheduled::{
        check_identity, check_layout, check_shared_layout, expect_revision, next_id, rejected,
        wire_revision,
    },
};
use crate::{
    PreparedTrackMedia,
    engine::{
        ScheduledState, ScheduledTransport,
        shared::wire::{self, Control, Owner, ResultCode, Snapshot},
    },
};
use ScheduledTransport::{Completed, Draining, Parked, Paused, Playing};
use std::{
    collections::{BTreeMap, HashSet},
    fs::OpenOptions,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    thread,
    time::Instant,
};

pub(super) struct Session {
    owner: Owner,
    revision: u32,
    tracks: Vec<u32>,
    readers: Vec<(u64, u64)>,
    rate: f64,
    quantum: u32,
    clock: Clock,
    anchor: u64,
    run: u64,
    command: u64,
    record: u64,
    frame: u64,
    paused_at: Option<u64>,
    paused_frames: u64,
}

struct Clock {
    start: f64,
    end: f64,
    seconds_per_beat: f64,
    frame_count: u64,
}

const STALE_RUN_REASON: u8 = 4;

impl Peer<'_> {
    pub(super) fn admit_track_media(
        &mut self,
        media: PreparedTrackMedia,
        program: &EngineProgram,
        deadline: Instant,
    ) -> Result<(), EngineError> {
        let score = &media.score;
        let (rate, quantum) = check_layout(program)?;
        let targets: HashSet<_> = program
            .orchestra
            .lines()
            .find_map(|line| line.strip_prefix(";@blue-shared-prepared-readers "))
            .into_iter()
            .flat_map(str::split_ascii_whitespace)
            .filter_map(|target| target.parse::<u32>().ok())
            .collect();
        for event in &score.events {
            if !event.pfields.first().is_some_and(|target| {
                let id = *target as u32;
                f64::from(id) == *target && targets.contains(&id)
            }) {
                return Err(EngineError::UnsupportedCapability(
                    "The Score has no declared prepared Track reader",
                ));
            }
        }
        protocol::ack(self.send(Request::Score, program.score.as_bytes(), deadline)?)?;
        let initial = self.shared_read(Owner::default(), 0, deadline)?;
        if initial.owner.session != 0 || initial.applied != 0 || initial.accepted != 0 {
            return Err(EngineError::WrongPeer);
        }
        expect_revision(
            !initial.overflow
                && initial.run == 0
                && initial.last_command == 0
                && initial.frame == 0
                && initial.pass == 0
                && initial.beat == 0.
                && initial.transport == Parked
                && !initial.participating
                && initial.records.is_empty()
                && initial.commands.is_empty()
                && initial.track_keys.is_empty()
                && initial.score_readers.as_ref().is_none_or(Vec::is_empty),
        )?;
        check_shared_layout(&initial, rate, quantum, &[])?;
        let mut nonce = [0; 8];
        nonce.copy_from_slice(&self.private.writer[..8]);
        let owner = Owner {
            session: u64::from_le_bytes(nonce).max(1),
            generation: initial.owner.generation,
        };
        let revision = wire_revision(score.revision);
        let paths: BTreeMap<_, _> = score
            .events
            .iter()
            .map(|event| {
                let id = event.media_id;
                (id, self.private.dir.join(format!("m{id:x}.wav")))
            })
            .collect();
        let publication = wire::publish_track(owner, revision, score, &paths, initial.limits)?;
        let clock = Clock::new(
            score.start_beat,
            score.end_beat,
            score.tempo[0].bpm,
            score.tail_seconds,
            rate,
            quantum,
        )?;
        self.stage_recordings(&media, &paths, deadline)?;
        media.verify_sources(|| self.check(false, deadline, "verify Track recording"))?;
        let receipt = self
            .send(Request::SharedPublish, &publication.bytes, deadline)
            .and_then(wire::receipt)?;
        check_identity(receipt, 0, revision)?;
        if receipt.code != ResultCode::Ready {
            return Err(rejected(
                "initial prepared Track media publication",
                receipt,
            ));
        }
        expect_revision(
            receipt.revision == revision && receipt.run == initial.run && receipt.reason == 0,
        )?;
        let writer = self.private.writer;
        protocol::ack(self.send(Request::StartShared, &writer, deadline)?)?;

        let mut session = Session {
            owner,
            revision: score.revision,
            tracks: publication.tracks,
            readers: publication.readers,
            rate,
            quantum,
            clock,
            anchor: 0,
            run: initial.run,
            command: 0,
            record: 0,
            frame: 0,
            paused_at: None,
            paused_frames: 0,
        };
        let parked = loop {
            let snapshot = self.shared_read(owner, 0, deadline)?;
            let applied = snapshot.applied == revision;
            session.check(&snapshot, if applied { &session.tracks } else { &[] })?;
            expect_revision(
                snapshot.accepted == revision
                    && snapshot.run == initial.run
                    && snapshot.last_command == 0
                    && snapshot.commands.is_empty()
                    && snapshot.beat == 0.
                    && snapshot.transport == Parked
                    && !snapshot.participating,
            )?;
            if applied {
                let [(sequence, proof)] = snapshot.records.as_slice() else {
                    return Err(EngineError::Protocol(
                        "missing prepared Track publication record",
                    ));
                };
                check_identity(*proof, 0, revision)?;
                expect_revision(
                    proof.code == ResultCode::Applied
                        && proof.revision == revision
                        && proof.run == initial.run
                        && proof.reason == 0
                        && snapshot.score_readers.as_deref() == Some(session.readers.as_slice()),
                )?;
                session.record = *sequence;
                break snapshot;
            }
            expect_revision(snapshot.applied == 0 && snapshot.records.is_empty())?;
            // The ordinary shared performer renders idle blocks while parked.
            session.frame = snapshot.frame;
            thread::sleep(TICK);
        };
        let action = Control::Play {
            start: score.start_beat,
            end: score.bounded.then_some(score.end_beat),
        };
        let (started, proof) = self
            .control_track(&mut session, &parked, action, deadline)?
            .ok_or(EngineError::Protocol("missing prepared Track Play proof"))?;
        session.run = proof.run;
        expect_revision(parked.run.checked_add(1) == Some(proof.run))?;
        session.anchor = proof
            .effective
            .ok_or(EngineError::Protocol("missing prepared Track Play frame"))?
            .0;
        session.validate_playback(&started)?;
        session.update(&started);
        self.track_media = Some(session);
        Ok(())
    }

    fn stage_recordings(
        &mut self,
        media: &PreparedTrackMedia,
        paths: &BTreeMap<u64, PathBuf>,
        deadline: Instant,
    ) -> Result<(), EngineError> {
        for (&id, path) in paths {
            let recording = media
                .recording(id)
                .ok_or(EngineError::Protocol("missing prepared Track recording"))?;
            self.check(false, deadline, "stage Track recording")?;
            let mut staged = OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o400)
                .open(path)
                .map_err(|error| EngineError::Io("Stage private Track recording", error))?;
            self.private.remember_recording(path.clone(), &staged)?;
            for chunk in recording.chunks() {
                self.check(false, deadline, "stage Track recording")?;
                staged
                    .write_all(chunk)
                    .map_err(|error| EngineError::Io("Write private Track recording", error))?;
            }
        }
        Ok(())
    }

    fn control_track(
        &mut self,
        session: &mut Session,
        before: &Snapshot,
        action: Control,
        deadline: Instant,
    ) -> Result<Option<(Snapshot, wire::Receipt)>, EngineError> {
        let id = next_id(before)?;
        let kind = action.kind();
        let revision = wire_revision(session.revision);
        let can_complete_race = matches!(action, Control::Stop | Control::Pause | Control::Resume);
        let next_run = before.run.checked_add(1);
        let payload = wire::control(session.owner, id, revision, before.run, action);
        let admission = self
            .send(Request::SharedControl, &payload, deadline)
            .and_then(wire::receipt)?;
        check_identity(admission, kind, id)?;
        if admission.code == ResultCode::Stale
            && admission.reason == STALE_RUN_REASON
            && can_complete_race
        {
            let after = self.shared_read(session.owner, session.record, deadline)?;
            session.check(&after, &session.tracks)?;
            if session.completed(&after)? && session.has_retirement_proof(&after) {
                return Ok(None);
            }
            return Err(rejected("prepared Track transport", admission));
        }
        if admission.code != ResultCode::Ready {
            return Err(rejected("prepared Track transport", admission));
        }
        expect_revision(
            admission.revision == revision
                && admission.reason == 0
                && (admission.run == before.run
                    || can_complete_race && next_run == Some(admission.run)),
        )?;
        // Record the admitted command id immediately so a boundary rejection
        // keeps `last_command` synchronized for subsequent state polls.
        session.command = id;
        loop {
            let after = self.shared_read(session.owner, session.record, deadline)?;
            session.check(&after, &session.tracks)?;
            expect_revision(
                after.last_command == id && after.accepted == revision && after.applied == revision,
            )?;
            if let [(_, proof)] = after.records.as_slice() {
                check_identity(*proof, kind, id)?;
                expect_revision(
                    proof.revision == revision
                        && admission.run == before.run
                        && proof.reason == 0
                        && proof.code == ResultCode::Applied
                        && proof.effective.is_some_and(|(frame, _)| {
                            frame >= before.frame && frame % u64::from(session.quantum) == 0
                        }),
                )?;
                let proof = *proof;
                return Ok(Some((after, proof)));
            }
            expect_revision(after.records.is_empty())?;
            let completed = can_complete_race && session.completed(&after)?;
            if let Some(result) = after.commands.iter().find(|result| result.identity == id) {
                check_identity(*result, kind, id)?;
                if completed
                    && result.code == ResultCode::Stale
                    && result.reason == STALE_RUN_REASON
                    && result.revision == revision
                    && result.run == after.run
                    && result.effective.is_none()
                {
                    expect_revision(session.has_retirement_proof(&after))?;
                    return Ok(None);
                }
                if result.code != ResultCode::Ready {
                    return Err(rejected("prepared Track transport", *result));
                }
            }
            expect_revision(after.run == before.run || completed)?;
            thread::sleep(TICK);
        }
    }

    pub(super) fn pause_track_media(
        &mut self,
        deadline: Instant,
    ) -> Result<ScheduledState, EngineError> {
        self.control_track_media(Control::Pause, deadline)
    }

    pub(super) fn resume_track_media(
        &mut self,
        deadline: Instant,
    ) -> Result<ScheduledState, EngineError> {
        self.control_track_media(Control::Resume, deadline)
    }

    fn control_track_media(
        &mut self,
        action: Control,
        deadline: Instant,
    ) -> Result<ScheduledState, EngineError> {
        let mut session = self
            .track_media
            .take()
            .ok_or(EngineError::UnsupportedCapability(
                "This pass has no prepared Track media transport",
            ))?;
        let result = self.apply_track_media_control(&mut session, action, deadline);
        self.track_media = Some(session);
        result
    }

    fn apply_track_media_control(
        &mut self,
        session: &mut Session,
        action: Control,
        deadline: Instant,
    ) -> Result<ScheduledState, EngineError> {
        let before = self.read_track_playback(session, deadline)?;
        if session.completed(&before)? {
            return Err(EngineError::InvalidInput(
                "The prepared Track Score completed. Replay requires a fresh performance.".into(),
            ));
        }
        // Match RuntimeScoreTransport.cpp:272-275: Pause is only valid from Playing (not Draining).
        let valid = match action {
            Control::Pause => session.paused_at.is_none() && before.transport == Playing,
            Control::Resume => session.paused_at.is_some() && before.transport == Paused,
            _ => false,
        };
        if !valid {
            return Err(EngineError::InvalidInput(
                "The prepared Track Score cannot perform that action in its current state.".into(),
            ));
        }
        let Some((after, proof)) = self.control_track(session, &before, action, deadline)? else {
            session.paused_at = None;
            let after = self.read_track_playback(session, deadline)?;
            let tail = &self.child.tail;
            let output = tail[tail.len() - self.child.pending..].to_vec();
            self.child.pending = 0;
            let (meters, meters_unavailable) =
                self.meters.observe(after.run, false, Instant::now());
            return Ok(ScheduledState {
                orchestra: None,
                frame: after.frame.min(session.terminal_frame()?),
                origin_frame: session.anchor.saturating_add(session.paused_frames),
                run_token: after.run,
                beat: session.clock.end,
                pass: after.pass,
                requested_revision: session.revision,
                applied_revision: session.revision,
                sample_rate: after.rate,
                ksmps: after.quantum,
                transport: Completed,
                output,
                meters,
                meters_unavailable,
            });
        };
        let (effective_frame, _) = proof.effective.ok_or(EngineError::Protocol(
            "missing prepared Track transport frame",
        ))?;
        let completed = match action {
            Control::Pause => {
                expect_revision(
                    after.run == session.run && after.participating && after.transport == Paused,
                )?;
                session.paused_at = Some(effective_frame);
                false
            }
            Control::Resume => {
                let pause_frame = session
                    .paused_at
                    .take()
                    .ok_or(EngineError::Protocol("missing prepared Track pause frame"))?;
                session.paused_frames = session
                    .paused_frames
                    .saturating_add(effective_frame.saturating_sub(pause_frame));
                let completed = session.completed(&after)? && session.has_retirement_proof(&after);
                expect_revision(
                    completed
                        || (after.run == session.run
                            && after.participating
                            && matches!(after.transport, Playing | Draining)),
                )?;
                completed
            }
            _ => return Err(EngineError::Protocol("unexpected Track transport action")),
        };
        session.update(&after);
        let tail = &self.child.tail;
        let output = tail[tail.len() - self.child.pending..].to_vec();
        self.child.pending = 0;
        let (meters, meters_unavailable) =
            self.meters.observe(after.run, !completed, Instant::now());
        let (frame, beat) = if let Some(pause_frame) = session.paused_at {
            (
                pause_frame.min(session.terminal_frame()?),
                session.beat_at_frame(pause_frame),
            )
        } else if completed {
            (
                after.frame.min(session.terminal_frame()?),
                session.clock.end,
            )
        } else {
            (
                after.frame.min(session.terminal_frame()?),
                after.beat.clamp(session.clock.start, session.clock.end),
            )
        };
        Ok(ScheduledState {
            orchestra: None,
            frame,
            origin_frame: session.anchor.saturating_add(session.paused_frames),
            run_token: after.run,
            beat,
            pass: after.pass,
            requested_revision: session.revision,
            applied_revision: session.revision,
            sample_rate: after.rate,
            ksmps: after.quantum,
            transport: if completed {
                Completed
            } else {
                after.transport
            },
            output,
            meters,
            meters_unavailable,
        })
    }

    pub(super) fn track_media_state(
        &mut self,
        deadline: Instant,
    ) -> Result<ScheduledState, EngineError> {
        let mut session = self.track_media.take().ok_or(EngineError::Worker)?;
        let snapshot = self.read_track_playback(&mut session, deadline)?;
        let tail = &self.child.tail;
        let output = tail[tail.len() - self.child.pending..].to_vec();
        self.child.pending = 0;
        let completed = session.completed(&snapshot)?;
        let (meters, meters_unavailable) =
            self.meters
                .observe(snapshot.run, !completed, Instant::now());
        let (frame, beat) = if let Some(pause_frame) = session.paused_at {
            (
                pause_frame.min(session.terminal_frame()?),
                session.beat_at_frame(pause_frame),
            )
        } else if completed {
            (
                snapshot.frame.min(session.terminal_frame()?),
                session.clock.end,
            )
        } else {
            (
                snapshot.frame.min(session.terminal_frame()?),
                snapshot.beat.clamp(session.clock.start, session.clock.end),
            )
        };
        let state = ScheduledState {
            orchestra: None,
            frame,
            origin_frame: session.anchor.saturating_add(session.paused_frames),
            run_token: snapshot.run,
            beat,
            pass: snapshot.pass,
            requested_revision: session.revision,
            applied_revision: session.revision,
            sample_rate: snapshot.rate,
            ksmps: snapshot.quantum,
            transport: if completed {
                Completed
            } else {
                snapshot.transport
            },
            output,
            meters,
            meters_unavailable,
        };
        self.track_media = Some(session);
        Ok(state)
    }

    fn read_track_playback(
        &mut self,
        session: &mut Session,
        deadline: Instant,
    ) -> Result<Snapshot, EngineError> {
        let snapshot = self.shared_read(session.owner, session.record, deadline)?;
        session.check(&snapshot, &session.tracks)?;
        session.validate_playback(&snapshot)?;
        expect_revision(snapshot.records.is_empty())?;
        session.update(&snapshot);
        Ok(snapshot)
    }

    pub(super) fn stop_track_media(&mut self, deadline: Instant) -> Result<(), EngineError> {
        let Some(mut session) = self.track_media.take() else {
            return Ok(());
        };
        let before = self.read_track_playback(&mut session, deadline)?;
        if session.completed(&before)? {
            return Ok(());
        }
        let Some((stopped, proof)) =
            self.control_track(&mut session, &before, Control::Stop, deadline)?
        else {
            return Ok(());
        };
        expect_revision(
            stopped.transport == Parked
                && !stopped.participating
                && before.run.checked_add(1) == Some(proof.run)
                && stopped.run == proof.run
                && session.has_retirement_proof(&stopped),
        )
    }
}

impl Session {
    fn check(&self, snapshot: &Snapshot, tracks: &[u32]) -> Result<(), EngineError> {
        check_shared_layout(snapshot, self.rate, self.quantum, tracks).map_err(
            |error| match error {
                EngineError::UnsupportedCapability(reason) => {
                    EngineError::Performance(reason.into())
                }
                other => other,
            },
        )?;
        expect_revision(
            !snapshot.overflow
                && snapshot.pass == 0
                && snapshot.frame >= self.frame
                && snapshot.frame.is_multiple_of(u64::from(self.quantum))
                && snapshot.owner == self.owner,
        )
    }

    fn beat_at_frame(&self, frame: u64) -> f64 {
        let active_frames = frame
            .saturating_sub(self.anchor)
            .saturating_sub(self.paused_frames);
        let elapsed = active_frames as f64 / self.rate;
        ((self.clock.start * self.clock.seconds_per_beat + elapsed) / self.clock.seconds_per_beat)
            .min(self.clock.end)
    }

    fn validate_playback(&self, snapshot: &Snapshot) -> Result<(), EngineError> {
        let revision = wire_revision(self.revision);
        expect_revision(
            snapshot.accepted == revision
                && snapshot.applied == revision
                && snapshot.last_command == self.command
                && snapshot.frame >= self.anchor,
        )?;
        if let Some(pause_frame) = self.paused_at {
            return expect_revision(
                snapshot.run == self.run
                    && snapshot.participating
                    && snapshot.transport == Paused
                    && snapshot.frame >= pause_frame
                    && self
                        .clock
                        .matches_beat(snapshot.beat, self.beat_at_frame(pause_frame))
                    && snapshot.score_readers.as_deref() == Some(self.readers.as_slice()),
            );
        }
        if self.completed(snapshot)? {
            return expect_revision(self.has_retirement_proof(snapshot));
        }
        let beat = if snapshot.transport == Draining {
            self.clock.end
        } else {
            self.beat_at_frame(snapshot.frame)
        };
        expect_revision(
            snapshot.run == self.run
                && snapshot.participating
                && matches!(snapshot.transport, Playing | Draining)
                && self.clock.matches_beat(snapshot.beat, beat)
                && snapshot.score_readers.as_deref() == Some(self.readers.as_slice()),
        )
    }

    fn has_retirement_proof(&self, snapshot: &Snapshot) -> bool {
        snapshot.score_readers.as_ref().is_some_and(|retained| {
            retained
                .iter()
                .all(|reader| self.readers.binary_search(reader).is_ok())
        })
    }

    fn completed(&self, snapshot: &Snapshot) -> Result<bool, EngineError> {
        if self.paused_at.is_some() {
            return Ok(false);
        }
        let parked = self.run.checked_add(1) == Some(snapshot.run)
            && matches!(snapshot.transport, Parked | Completed)
            && !snapshot.participating;
        Ok(parked
            && snapshot.frame >= self.terminal_frame()?
            && self.clock.matches_beat(snapshot.beat, self.clock.end))
    }

    fn terminal_frame(&self) -> Result<u64, EngineError> {
        self.anchor
            .checked_add(self.clock.frame_count)
            .and_then(|end| end.checked_add(self.paused_frames))
            .ok_or(EngineError::Protocol(
                "prepared Track terminal frame overflow",
            ))
    }

    fn update(&mut self, snapshot: &Snapshot) {
        self.frame = snapshot.frame;
        if let Some((record, _)) = snapshot.records.last() {
            self.record = *record;
        }
    }
}

impl Clock {
    fn new(
        start: f64,
        end: f64,
        bpm: f64,
        tail: f64,
        rate: f64,
        quantum: u32,
    ) -> Result<Self, EngineError> {
        let seconds_per_beat = 60. / bpm;
        // Native shared playback rounds the nominal end plus its tail to the
        // nearest control period. The live host can still run idle blocks
        // after that point, so its later stream frame is no longer position.
        let frames =
            (end * seconds_per_beat * rate - start * seconds_per_beat * rate) + tail * rate;
        let periods = (frames / f64::from(quantum) + 0.5).floor();
        if !seconds_per_beat.is_finite() || !(0. ..=(1_u64 << 52) as f64).contains(&frames) {
            return Err(EngineError::InvalidInput(
                "Invalid prepared Track clock".into(),
            ));
        }
        Ok(Self {
            start,
            end,
            seconds_per_beat,
            frame_count: periods as u64 * u64::from(quantum),
        })
    }

    fn matches_beat(&self, actual: f64, expected: f64) -> bool {
        // Beat-to-frame conversion can round independently on the two sides.
        (actual - expected).abs() <= 8. * f64::EPSILON * self.end.max(1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::shared::wire::{Limits, Readiness};

    fn sample_snapshot(
        owner: Owner,
        command: u64,
        frame: u64,
        beat: f64,
        transport: ScheduledTransport,
        readers: Vec<(u64, u64)>,
    ) -> Snapshot {
        let revision = wire_revision(1);
        Snapshot {
            readiness: Readiness::Ready,
            owner,
            accepted: revision,
            applied: revision,
            frame,
            last_command: command,
            run: if transport == Parked { 2 } else { 1 },
            beat,
            pass: 0,
            transport,
            participating: matches!(transport, Playing | Paused | Draining),
            rate: 48_000.,
            quantum: 64,
            limits: Limits {
                bytes: 4096,
                events: 16,
                pending: 4,
                commands: 8,
                due: 4,
                wraps: 1,
                voices: 16,
                terminal: 16,
                generations: 2,
                tracks: 4,
                clips: 4,
                readers: 16,
                records: 8,
            },
            commands: vec![],
            overflow: false,
            records: vec![],
            track_keys: vec![1],
            score_tracks_only: true,
            score_readers: Some(readers),
            clip_tracks: vec![],
            clip_retirement: None,
            retained_clips: vec![],
            clip_commands: vec![],
            clip_records: vec![],
        }
    }

    #[test]
    fn terminal_clock_rounds_the_authored_end_and_tail_together() {
        assert_eq!(
            Clock::new(1.25, 1.625, 60., 0., 48_000., 64)
                .unwrap()
                .frame_count,
            17_984
        );
        assert_eq!(
            Clock::new(1.25, 1.625, 60., 0.042, 48_000., 64)
                .unwrap()
                .frame_count,
            20_032
        );
    }

    #[test]
    fn paused_track_media_freezes_beat_and_shifts_terminal_frame_on_resume() {
        let owner = Owner {
            session: 7,
            generation: 3,
        };
        let clock = Clock::new(0., 1., 60., 0., 48_000., 64).unwrap();
        assert_eq!(clock.frame_count, 48_000);
        let mut session = Session {
            owner,
            revision: 1,
            tracks: vec![1],
            readers: vec![(11, 2)],
            rate: 48_000.,
            quantum: 64,
            clock,
            anchor: 64,
            run: 1,
            command: 2,
            record: 2,
            frame: 12_064,
            paused_at: Some(12_064),
            paused_frames: 0,
        };
        let pause_beat = session.beat_at_frame(12_064);
        assert!((pause_beat - 0.25).abs() < 1e-6);

        // Wall-clock frames may advance far past the unshifted end while paused.
        let paused_snap = sample_snapshot(owner, 2, 60_064, pause_beat, Paused, vec![(11, 2)]);
        assert!(!session.completed(&paused_snap).unwrap());
        session.validate_playback(&paused_snap).unwrap();

        // Resume at frame 60_064: paused_frames shifts by 48_000.
        let pause_frame = session.paused_at.take().unwrap();
        session.paused_frames = session
            .paused_frames
            .saturating_add(60_064_u64.saturating_sub(pause_frame));
        assert_eq!(session.paused_frames, 48_000);
        assert_eq!(session.terminal_frame().unwrap(), 64 + 48_000 + 48_000);

        // Playing at frame 60_064 still reports beat 0.25 and has not completed.
        let resumed_snap = sample_snapshot(owner, 3, 60_064, 0.25, Playing, vec![(11, 2)]);
        session.command = 3;
        assert!(!session.completed(&resumed_snap).unwrap());
        session.validate_playback(&resumed_snap).unwrap();

        // Completion triggers only once frame reaches the shifted terminal frame.
        let early_parked = sample_snapshot(owner, 3, 60_064, 1.0, Parked, vec![]);
        assert!(!session.completed(&early_parked).unwrap());
        let shifted_end = sample_snapshot(owner, 3, 96_064, 1.0, Parked, vec![]);
        assert!(session.completed(&shifted_end).unwrap());
    }

    #[test]
    fn multiple_pause_resume_cycles_keep_exact_origin_frame() {
        let owner = Owner {
            session: 9,
            generation: 4,
        };
        let clock = Clock::new(0., 2., 60., 0., 48_000., 64).unwrap();
        let mut session = Session {
            owner,
            revision: 1,
            tracks: vec![1],
            readers: vec![(11, 2)],
            rate: 48_000.,
            quantum: 64,
            clock,
            anchor: 64,
            run: 1,
            command: 1,
            record: 1,
            frame: 64,
            paused_at: None,
            paused_frames: 0,
        };
        // Cycle 1: play 1280 frames, pause at 1344, resume at 5344 (paused 4000 frames).
        session.paused_at = Some(1344);
        let p1 = session.paused_at.take().unwrap();
        session.paused_frames += 5344 - p1;
        assert_eq!(session.paused_frames, 4000);
        // Cycle 2: play 640 more frames to 5984, pause at 5984, resume at 11984 (paused 6000 frames).
        session.paused_at = Some(5984);
        let p2 = session.paused_at.take().unwrap();
        session.paused_frames += 11_984 - p2;
        assert_eq!(session.paused_frames, 10_000);
        // Active frame = 11_984 - (64 + 10_000) = 1920 == 1280 + 640 with zero drift.
        assert_eq!(
            11_984_u64 - session.anchor.saturating_add(session.paused_frames),
            1920
        );
        assert_eq!(session.terminal_frame().unwrap(), 64 + 96_000 + 10_000);
    }
}
