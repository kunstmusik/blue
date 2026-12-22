//! Own the parked stock Csound Score on the engine worker. The shared
//! revision carries the clock while the unchanged Score text makes sound.
use super::{
    EngineError, EngineProgram, Peer, Request, TICK, protocol,
    scheduled::{
        check_identity, check_owned_snapshot, check_snapshot, expect_revision, next_id, rejected,
        wire_revision,
    },
};
use crate::engine::{
    ScheduledState, ScheduledTransport, StockAction,
    shared::{
        StockPreparation,
        wire::{self, Control, Owner, ResultCode, Snapshot},
    },
};
use ScheduledTransport::{Completed, Parked, Paused, Playing};
use std::{thread, time::Instant};

pub(super) struct Session {
    owner: Owner,
    start: f64,
    revision: u32,
    rate: f64,
    quantum: u32,
    anchor: u64,
    record: u64,
    command: u64,
    run: u64,
    frame: u64,
    transport: ScheduledTransport,
}

impl Peer<'_> {
    pub(super) fn admit_stock(
        &mut self,
        score: StockPreparation,
        program: &EngineProgram,
        deadline: Instant,
    ) -> Result<(), EngineError> {
        protocol::ack(self.send(Request::Score, program.score.as_bytes(), deadline)?)?;
        let initial = self.shared_read(Owner::default(), 0, deadline)?;
        // Evidence of another pass must never be mistaken for a capability
        // refusal, even when that pass also reports an incompatible layout.
        if initial.owner.session != 0 || initial.applied != 0 || initial.accepted != 0 {
            return Err(EngineError::WrongPeer);
        }
        expect_revision(
            initial.frame == 0
                && initial.run == 0
                && initial.last_command == 0
                && initial.pass == 0
                && !initial.participating
                && !initial.overflow
                && initial.records.is_empty()
                && initial.transport == Parked,
        )?;
        check_snapshot(&initial, score.rate, score.quantum)?;
        let mut nonce = [0; 8];
        nonce.copy_from_slice(&self.private.writer[..8]);
        let owner = Owner {
            session: u64::from_le_bytes(nonce).max(1),
            generation: initial.owner.generation,
        };
        let revision = wire_revision(score.revision);
        let payload =
            wire::publish_stock(owner, revision, score.end, &score.tempo, initial.limits)?;
        let receipt = self
            .send(Request::SharedPublish, &payload, deadline)
            .and_then(wire::receipt)?;
        check_identity(receipt, 0, revision)?;
        if receipt.code != ResultCode::Ready {
            return Err(rejected("initial shared stock Score publication", receipt));
        }
        expect_revision(receipt.revision == revision && receipt.run == 0 && receipt.reason == 0)?;
        let writer = self.private.writer;
        protocol::ack(self.send(Request::StartShared, &writer, deadline)?)?;

        // Native adopts the initial revision without advancing Csound.
        let record = loop {
            let snapshot = self.shared_read(owner, 0, deadline)?;
            check_owned_snapshot(&snapshot, score.rate, score.quantum)?;
            expect_revision(
                !snapshot.overflow
                    && snapshot.accepted == revision
                    && snapshot.frame == 0
                    && snapshot.run == 0
                    && snapshot.last_command == 0
                    && snapshot.pass == 0
                    && snapshot.transport == Parked
                    && !snapshot.participating,
            )?;
            match snapshot.records.as_slice() {
                [(sequence, proof)] => {
                    check_identity(*proof, 0, revision)?;
                    expect_revision(
                        snapshot.applied == revision
                            && proof.code == ResultCode::Applied
                            && proof.run == 0
                            && proof.reason == 0
                            && proof.revision == revision
                            && proof.effective.is_some_and(|(frame, _)| frame == 0),
                    )?;
                    break *sequence;
                }
                [] => expect_revision(snapshot.applied == 0)?,
                _ => {
                    return Err(EngineError::Protocol(
                        "unexpected stock Score publication records",
                    ));
                }
            }
            thread::sleep(TICK);
        };
        self.stock = Some(Session {
            owner,
            start: score.start,
            revision: score.revision,
            rate: score.rate,
            quantum: score.quantum,
            anchor: 0,
            record,
            command: 0,
            run: 0,
            frame: 0,
            transport: Parked,
        });
        Ok(())
    }

    pub(super) fn stock_action(
        &mut self,
        action: StockAction,
        deadline: Instant,
    ) -> Result<ScheduledState, EngineError> {
        let mut session = self.stock.take().ok_or(EngineError::UnsupportedCapability(
            "This pass has no shared stock Score transport",
        ))?;
        let result = self.apply_stock_action(&mut session, action, deadline);
        self.stock = Some(session);
        result
    }

    fn apply_stock_action(
        &mut self,
        session: &mut Session,
        action: StockAction,
        deadline: Instant,
    ) -> Result<ScheduledState, EngineError> {
        let mut snapshot = self.observe_stock(session, deadline)?;
        let control = match (action, snapshot.transport) {
            (StockAction::State, _) => None,
            (StockAction::Play, Parked) => Some(Control::Play {
                start: session.start,
                end: None,
            }),
            (StockAction::Pause, Playing) => Some(Control::Pause),
            (StockAction::Resume, Paused) => Some(Control::Resume),
            (_, Completed) => {
                return Err(EngineError::InvalidInput(
                    "The shared stock Score completed. Replay requires a fresh performance.".into(),
                ));
            }
            _ => {
                return Err(EngineError::InvalidInput(
                    "The shared stock Score cannot perform that action in its current state."
                        .into(),
                ));
            }
        };
        if let Some(control) = control {
            snapshot = self.stock_control(session, &snapshot, control, deadline)?;
        }
        let tail = &self.child.tail;
        let output = tail[tail.len() - self.child.pending..].to_vec();
        self.child.pending = 0;
        let (meters, meters_unavailable) = self.meters.observe(
            snapshot.run,
            snapshot.transport != Completed,
            Instant::now(),
        );
        Ok(ScheduledState {
            orchestra: None,
            frame: snapshot.frame,
            origin_frame: session.anchor,
            run_token: snapshot.run,
            beat: snapshot.beat,
            pass: snapshot.pass,
            requested_revision: session.revision,
            applied_revision: session.revision,
            sample_rate: snapshot.rate,
            ksmps: snapshot.quantum,
            transport: snapshot.transport,
            output,
            meters,
            meters_unavailable,
        })
    }

    fn observe_stock(
        &mut self,
        session: &mut Session,
        deadline: Instant,
    ) -> Result<Snapshot, EngineError> {
        let snapshot = self.shared_read(session.owner, session.record, deadline)?;
        session.check(&snapshot)?;
        expect_revision(
            snapshot.last_command == session.command
                && snapshot.records.is_empty()
                && ((snapshot.run == session.run && snapshot.transport == session.transport)
                    || session.completed(&snapshot)),
        )?;
        if matches!(snapshot.transport, Parked | Paused | Completed)
            && snapshot.transport == session.transport
        {
            expect_revision(snapshot.frame == session.frame)?;
        }
        session.update(&snapshot);
        Ok(snapshot)
    }

    fn stock_control(
        &mut self,
        session: &mut Session,
        before: &Snapshot,
        action: Control,
        deadline: Instant,
    ) -> Result<Snapshot, EngineError> {
        let id = next_id(before)?;
        let kind = action.kind();
        let revision = wire_revision(session.revision);
        let payload = wire::control(session.owner, id, revision, before.run, action);
        // A mutation with an uncertain result retires the worker. Never
        // resend the command or start an ordinary performer after this point.
        let admission = self
            .send(Request::SharedControl, &payload, deadline)
            .and_then(wire::receipt)?;
        check_identity(admission, kind, id)?;
        let admitted = admission.code == ResultCode::Ready;
        let completed_race = |snapshot: &Snapshot| {
            before.transport == Playing
                && session.completed(snapshot)
                && if admitted {
                    snapshot.last_command == id
                        && snapshot.commands.iter().any(|proof| {
                            proof.identity == id
                                && proof.kind == kind
                                && proof.code == ResultCode::Stale
                                && proof.reason == 2
                                && proof.run == snapshot.run
                                && proof.revision == revision
                        })
                } else {
                    admission.code == ResultCode::Stale
                        && admission.reason == 2
                        && admission.run == snapshot.run
                        && snapshot.last_command == before.last_command
                }
        };
        expect_revision(admission.revision == revision)?;
        if admitted {
            expect_revision(admission.run == before.run && admission.reason == 0)?;
        } else if admission.code != ResultCode::Stale || admission.reason != 2 {
            return Err(rejected("shared stock Score transport", admission));
        }

        loop {
            let snapshot = self.shared_read(session.owner, session.record, deadline)?;
            session.check(&snapshot)?;
            if let [(sequence, proof)] = snapshot.records.as_slice() {
                check_identity(*proof, kind, id)?;
                let (frame, _) = proof.effective.ok_or(EngineError::Protocol(
                    "missing shared stock Score transport frame",
                ))?;
                expect_revision(
                    admitted
                        && snapshot.last_command == id
                        && proof.code == ResultCode::Applied
                        && proof.reason == 0
                        && proof.revision == revision
                        && frame >= before.frame
                        && validate_transition(before, &snapshot, action, proof.run, frame),
                )?;
                if matches!(action, Control::Play { .. }) {
                    session.anchor = frame;
                }
                session.record = *sequence;
                session.update(&snapshot);
                return Ok(snapshot);
            }
            expect_revision(snapshot.records.is_empty())?;
            if completed_race(&snapshot) {
                session.update(&snapshot);
                return Ok(snapshot);
            }
            if let Some(result) = snapshot
                .commands
                .iter()
                .find(|result| result.identity == id)
                && result.code != ResultCode::Ready
            {
                return Err(rejected("shared stock Score transport", *result));
            }
            expect_revision(
                admitted
                    && snapshot.last_command == id
                    && snapshot.run == before.run
                    && snapshot.transport == before.transport,
            )?;
            thread::sleep(TICK);
        }
    }

    pub(super) fn stop_stock(&mut self, deadline: Instant) -> Result<(), EngineError> {
        let Some(mut session) = self.stock.take() else {
            return Ok(());
        };
        let snapshot = self.observe_stock(&mut session, deadline)?;
        if matches!(snapshot.transport, Playing | Paused) {
            self.stock_control(&mut session, &snapshot, Control::Stop, deadline)?;
        }
        Ok(())
    }
}

impl Session {
    fn check(&self, snapshot: &Snapshot) -> Result<(), EngineError> {
        check_owned_snapshot(snapshot, self.rate, self.quantum)?;
        let revision = wire_revision(self.revision);
        expect_revision(
            snapshot.owner == self.owner
                && !snapshot.overflow
                && snapshot.accepted == revision
                && snapshot.applied == revision
                && snapshot.frame >= self.frame
                && snapshot.pass == 0
                && snapshot.participating == matches!(snapshot.transport, Playing | Paused),
        )
    }

    fn completed(&self, snapshot: &Snapshot) -> bool {
        self.transport == Playing
            && snapshot.transport == Completed
            && self.run.checked_add(1) == Some(snapshot.run)
    }

    fn update(&mut self, snapshot: &Snapshot) {
        self.command = snapshot.last_command;
        self.run = snapshot.run;
        self.frame = snapshot.frame;
        self.transport = snapshot.transport;
    }
}

fn validate_transition(
    before: &Snapshot,
    after: &Snapshot,
    action: Control,
    run: u64,
    frame: u64,
) -> bool {
    match action {
        Control::Play { .. } | Control::Resume => {
            let new_run = matches!(action, Control::Play { .. });
            before.run.checked_add(u64::from(new_run)) == Some(run)
                && (!new_run || frame == 0)
                && (if after.transport == Completed {
                    run.checked_add(1) == Some(after.run)
                } else {
                    after.transport == Playing && after.run == run
                })
        }
        Control::Pause => {
            before.run == run
                && after.run == run
                && after.transport == Paused
                && after.frame == frame
        }
        Control::Stop => {
            before.run.checked_add(1) == Some(run)
                && (after.run == run || run.checked_add(1) == Some(after.run))
                && after.transport == Parked
                && after.frame == frame
        }
    }
}
