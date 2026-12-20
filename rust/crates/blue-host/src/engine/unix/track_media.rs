//! One private recording and one verified shared playback revision.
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
use ScheduledTransport::{Completed, Draining, Parked, Playing};
use std::{
    fs::OpenOptions, io::Write, os::unix::fs::OpenOptionsExt, path::PathBuf, thread, time::Instant,
};

pub(super) struct Session {
    owner: Owner,
    revision: u32,
    track: u32,
    rate: f64,
    quantum: u32,
    clock: Clock,
    anchor: u64,
    run: u64,
    command: u64,
    record: u64,
    frame: u64,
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
        let Some(target) = score.event.pfields.first() else {
            return Err(EngineError::InvalidInput(
                "Missing prepared Track target".into(),
            ));
        };
        let declaration = format!(";@blue-shared-prepared-readers {target}");
        if !program.orchestra.lines().any(|line| line == declaration) {
            return Err(EngineError::UnsupportedCapability(
                "The Score has no declared prepared Track reader",
            ));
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
        let path = self.stage_recording(&media, deadline)?;
        let path = path.to_str().ok_or(EngineError::UnsupportedCapability(
            "The private Track recording path is not Unicode",
        ))?;
        let payload = wire::publish_track(owner, revision, score, path, initial.limits)?;
        let clock = Clock::new(
            score.start_beat,
            score.end_beat,
            score.tempo[0].bpm,
            score.tail_seconds,
            rate,
            quantum,
        )?;
        media
            .source
            .verify(|| self.check(false, deadline, "verify Track recording"))?;
        let receipt = self
            .send(Request::SharedPublish, &payload, deadline)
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
            track: score.event.track_key,
            rate,
            quantum,
            clock,
            anchor: 0,
            run: initial.run,
            command: 0,
            record: 0,
            frame: 0,
        };
        let parked = loop {
            let snapshot = self.shared_read(owner, 0, deadline)?;
            let tracks = [session.track];
            let applied = snapshot.applied == revision;
            session.check(&snapshot, if applied { &tracks } else { &[] })?;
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
                        && snapshot.score_readers.as_deref() == Some(&[(1, revision)]),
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
            .control_track(&session, &parked, action, deadline)?
            .ok_or(EngineError::Protocol("missing prepared Track Play proof"))?;
        session.run = proof.run;
        session.command = started.last_command;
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

    fn stage_recording(
        &mut self,
        media: &PreparedTrackMedia,
        deadline: Instant,
    ) -> Result<PathBuf, EngineError> {
        let path = self.private.dir.join("m.wav");
        let mut staged = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o400)
            .open(&path)
            .map_err(|error| EngineError::Io("Stage private Track recording", error))?;
        self.private.remember_recording(path.clone(), &staged)?;
        for chunk in media.source.chunks() {
            self.check(false, deadline, "stage Track recording")?;
            staged
                .write_all(chunk)
                .map_err(|error| EngineError::Io("Write private Track recording", error))?;
        }
        Ok(path)
    }

    fn control_track(
        &mut self,
        session: &Session,
        before: &Snapshot,
        action: Control,
        deadline: Instant,
    ) -> Result<Option<(Snapshot, wire::Receipt)>, EngineError> {
        let id = next_id(before)?;
        let kind = action.kind();
        let revision = wire_revision(session.revision);
        let is_stop = matches!(action, Control::Stop);
        let next_run = before.run.checked_add(1);
        let payload = wire::control(session.owner, id, revision, before.run, action);
        let admission = self
            .send(Request::SharedControl, &payload, deadline)
            .and_then(wire::receipt)?;
        check_identity(admission, kind, id)?;
        if admission.code != ResultCode::Ready {
            return Err(rejected("prepared Track transport", admission));
        }
        expect_revision(
            admission.revision == revision
                && admission.reason == 0
                && (admission.run == before.run || is_stop && next_run == Some(admission.run)),
        )?;
        loop {
            let after = self.shared_read(session.owner, session.record, deadline)?;
            session.check(&after, &[session.track])?;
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
            let completed = is_stop && session.completed(&after)?;
            if let Some(result) = after.commands.iter().find(|result| result.identity == id) {
                check_identity(*result, kind, id)?;
                if completed
                    && result.code == ResultCode::Stale
                    && result.reason == STALE_RUN_REASON
                    && result.revision == revision
                    && result.run == after.run
                    && result.effective.is_none()
                {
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
        let state = ScheduledState {
            orchestra: None,
            frame: snapshot.frame.min(session.terminal_frame()?),
            origin_frame: session.anchor,
            run_token: snapshot.run,
            beat: if completed {
                session.clock.end
            } else {
                snapshot.beat.clamp(session.clock.start, session.clock.end)
            },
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
        session.check(&snapshot, &[session.track])?;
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
            self.control_track(&session, &before, Control::Stop, deadline)?
        else {
            return Ok(());
        };
        expect_revision(
            stopped.transport == Parked
                && !stopped.participating
                && before.run.checked_add(1) == Some(proof.run)
                && stopped.run == proof.run,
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

    fn validate_playback(&self, snapshot: &Snapshot) -> Result<(), EngineError> {
        let revision = wire_revision(self.revision);
        expect_revision(
            snapshot.accepted == revision
                && snapshot.applied == revision
                && snapshot.last_command == self.command
                && snapshot.frame >= self.anchor,
        )?;
        if self.completed(snapshot)? {
            return Ok(());
        }
        let elapsed = (snapshot.frame - self.anchor) as f64 / self.rate;
        let beat = if snapshot.transport == Draining {
            self.clock.end
        } else {
            ((self.clock.start * self.clock.seconds_per_beat + elapsed)
                / self.clock.seconds_per_beat)
                .min(self.clock.end)
        };
        expect_revision(
            snapshot.run == self.run
                && snapshot.participating
                && matches!(snapshot.transport, Playing | Draining)
                && self.clock.matches_beat(snapshot.beat, beat)
                && snapshot.score_readers.as_deref() == Some(&[(1, revision)]),
        )
    }

    fn completed(&self, snapshot: &Snapshot) -> Result<bool, EngineError> {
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
    use super::Clock;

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
}
