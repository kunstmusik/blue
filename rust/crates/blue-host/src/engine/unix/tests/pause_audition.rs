use super::*;
use crate::engine::shared::transaction::{
    RECEIPT_BYTES, SHARED_TX_VERSION, SNAPSHOT_HEADER_BYTES, TxAction, TxMode, TxOutcome, TxReason,
    TxReceipt,
};
use crate::engine::shared::wire::Owner;
use crate::engine::{ClipSource, EngineSession, ScheduledTransport};
use blue_data::project::{PianoRollEdit, ProjectDocument, ProjectOperation};

pub(super) fn capabilities(mode: &str) -> Vec<u8> {
    let mut data: serde_json::Value = serde_json::from_str(protocol::CAPABILITIES).unwrap();
    let features = data["features"].as_array_mut().unwrap();
    features.push("runtime-score-shared-v1".into());
    if mode.starts_with("clips-audition-bin-") && !mode.ends_with("-no-wide") {
        features.push("runtime-score-wide-pfields-v1".into());
    }
    if mode.ends_with("-catalog") {
        features.push("batch-channels-v1".into());
        features.push("batch-gate-writes-v1".into());
    }
    if mode.starts_with("clips-audition-") || mode.starts_with("meters-") {
        features.push("runtime-score-shared-clip-phase-v1".into());
        if mode != "clips-audition-old" {
            features.push("runtime-score-shared-audition-v1".into());
        }
    }
    serde_json::to_vec(&data).unwrap()
}

const GENERATION: u64 = 29;
const RATE: f64 = 48_000.;
const QUANTUM: u32 = 64;

fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap())
}

fn push_limits(out: &mut Vec<u8>) {
    for limit in [
        4 * 1024 * 1024_u32,
        8192,
        16,
        32,
        64,
        1,
        4096,
        4096,
        2,
        128,
        128,
        8192,
        32,
    ] {
        out.extend_from_slice(&limit.to_le_bytes());
    }
}

fn encode_receipt_wire(r: TxReceipt) -> Vec<u8> {
    let mut out = Vec::with_capacity(RECEIPT_BYTES);
    out.push(SHARED_TX_VERSION);
    out.push(r.outcome as u8);
    out.push(r.reason as u8);
    for field in [
        r.command,
        r.candidate,
        r.sequence,
        r.frame,
        r.run,
        r.project,
    ] {
        out.extend_from_slice(&field.to_le_bytes());
    }
    out
}

fn encode_tx_snapshot(script: &Script, mode: TxMode, receipts: &[TxReceipt]) -> Vec<u8> {
    let mut out = Vec::with_capacity(SNAPSHOT_HEADER_BYTES + RECEIPT_BYTES * receipts.len());
    out.push(SHARED_TX_VERSION);
    out.push(TxOutcome::Applied as u8);
    for field in [script.revision, script.tx_pending, script.run, script.frame] {
        out.extend_from_slice(&field.to_le_bytes());
    }
    out.push(mode as u8);
    out.extend_from_slice(&(script.frame as f64 / RATE).to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&(u32::from(script.tx_pending != 0)).to_le_bytes());
    out.extend_from_slice(&(receipts.len() as u16).to_le_bytes());
    for &r in receipts {
        out.extend_from_slice(&encode_receipt_wire(r));
    }
    out
}

fn shared_result(
    id: u64,
    kind: u8,
    code: u8,
    run: u64,
    revision: u64,
    frame: Option<u64>,
) -> Vec<u8> {
    let mut bytes = id.to_le_bytes().to_vec();
    bytes.extend_from_slice(&[kind, code]);
    for field in [run, revision, 0] {
        bytes.extend_from_slice(&field.to_le_bytes());
    }
    bytes.extend_from_slice(&[0, 0, u8::from(frame.is_some())]);
    if let Some(frame) = frame {
        bytes.extend_from_slice(&frame.to_le_bytes());
        bytes.extend_from_slice(&0_u32.to_le_bytes());
    }
    bytes.extend_from_slice(&0_u16.to_le_bytes());
    bytes
}

fn shared_snapshot(
    script: &Script,
    records: &[(u64, Vec<u8>)],
    include_retirement: Option<u64>,
) -> Vec<u8> {
    let mut out = vec![0]; // Readiness::Ready
    for value in [
        script.owner,
        GENERATION,
        script.revision,
        script.revision,
        script.command,
        script.frame,
        script.run,
    ] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&(script.frame as f64 / RATE).to_le_bytes());
    out.extend_from_slice(&0_u64.to_le_bytes()); // pass
    out.push(script.transport);
    out.push(u8::from(script.participating));
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&QUANTUM.to_le_bytes());
    push_limits(&mut out);
    out.extend_from_slice(&(script.tracks.len() as u16).to_le_bytes());
    for &key in &script.tracks {
        out.extend_from_slice(&key.to_le_bytes());
        out.push(0); // ClipSource::Score
        out.extend_from_slice(&0_u64.to_le_bytes());
        out.push(0); // no pending
        out.push(0); // no clip phase
    }
    out.extend_from_slice(&(script.commands.len() as u16).to_le_bytes()); // commands
    for cmd_receipt in &script.commands {
        out.extend_from_slice(cmd_receipt);
    }
    out.push(0); // no overflow
    out.extend_from_slice(&(records.len() as u16).to_le_bytes());
    for (seq, receipt) in records {
        out.extend_from_slice(&seq.to_le_bytes());
        out.extend_from_slice(receipt);
        out.extend_from_slice(&0_u32.to_le_bytes()); // releases
        out.push(0); // no loop
    }
    if let Some(fence) = include_retirement {
        out.extend_from_slice(&fence.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes()); // clip retention
    }
    out
}

#[derive(Default)]
pub(super) struct Script {
    owner: u64,
    revision: u64,
    command: u64,
    frame: u64,
    run: u64,
    transport: u8,
    participating: bool,
    records: Vec<(u64, Vec<u8>)>,
    tracks: Vec<u32>,
    tx_mode: u8, // 0=Project, 1=Audition, 2=Parked
    tx_seq: u64,
    tx_pending: u64,
    tx_receipts: Vec<TxReceipt>,
    cancels: usize,
    audition_reads: usize,
    stop_wait_polls: usize,
    tx_pass: u64,
    pause_reject_next: bool,
    paused_frame_ticks: u64,
    commands: Vec<Vec<u8>>,
}

impl Script {
    /// The native engine publishes meters only while a run is sounding.
    pub(super) fn playing(&self) -> bool {
        self.transport == 1 && self.participating
    }

    /// Park the run at the Score's end as natural completion does. The
    /// scripted beat is the frame position in seconds.
    pub(super) fn complete(&mut self, end_beat: f64) {
        self.frame = (end_beat * RATE) as u64;
        self.run += 1;
        self.transport = 0;
        self.participating = false;
    }

    /// The last published Score revision, which the native Orchestra receipt
    /// reports as its score fence.
    pub(super) fn revision(&self) -> u64 {
        self.revision
    }

    pub(super) fn reply(&mut self, mode: &str, code: u8, payload: &[u8]) -> Vec<u8> {
        match code {
            0x36 => {
                if self.owner == 0 {
                    self.owner = u64_at(payload, 4);
                }
                let rev = u64_at(payload, 20);
                match mode {
                    "clips-audition-bin-wrong" => {
                        return shared_result(rev + 1, 0, 1, 0, rev, None);
                    }
                    "clips-audition-bin-lost" => thread::sleep(Duration::from_secs(2)),
                    "clips-audition-bin-exit" => std::process::exit(1),
                    _ => {}
                }
                self.revision = rev;
                let body_size = u32::from_le_bytes(payload[..4].try_into().unwrap()) as usize;
                let meta = &payload[4 + body_size..];
                let track_count = u16::from_le_bytes(meta[..2].try_into().unwrap()) as usize;
                self.tracks = meta[2..2 + track_count * 4]
                    .chunks_exact(4)
                    .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
                    .collect();
                self.tracks.sort_unstable();
                if mode.starts_with("clips-audition-") {
                    self.records
                        .push((1, shared_result(rev, 0, 2, 0, rev, Some(0))));
                }
                shared_result(rev, 0, 1, 0, rev, None)
            }
            0x37 => {
                let cmd = u64_at(payload, 16);
                let kind = payload[40];
                // Mirror RuntimeScoreSharedSession.cpp:1597-1600: while auditionOwnsTransport()
                // (mode != Project), every non-Stop control is rejected as STALE_RUN.
                if mode.starts_with("clips-audition-")
                    && self.tx_mode != TxMode::Project as u8
                    && kind != 6
                {
                    self.command = cmd;
                    return shared_result(cmd, kind, 6, self.run, self.revision, None);
                }
                self.command = cmd;
                let admitted_run = self.run;
                self.frame += QUANTUM as u64;
                let seq = self.records.last().map_or(1, |(id, _)| id + 1);
                match kind {
                    1 => {
                        self.run += 1;
                        self.transport = 1; // Playing
                        self.participating = true;
                        if mode == "clips-audition-nonzero-pass" {
                            self.tx_pass = 2;
                        }
                    }
                    2 => {
                        if mode == "scheduled-pause-reject" && !self.pause_reject_next {
                            self.pause_reject_next = true;
                            // Admission succeeds, then boundary rejects in `commands` (no `effective`) — last_command stays `cmd`.
                            self.commands.push(shared_result(
                                cmd,
                                kind,
                                5,
                                self.run,
                                self.revision,
                                None,
                            ));
                            return shared_result(cmd, kind, 1, admitted_run, self.revision, None);
                        }
                        self.transport = 2; // Paused
                    }
                    3 => {
                        self.transport = 1; // Playing
                    }
                    4 => {
                        // Seek increments pass.
                        self.tx_pass += 1;
                    }
                    6 => {
                        self.run += 1;
                        self.transport = 0; // Parked
                        self.participating = false;
                        self.tx_pass = 0;
                    }
                    11 => {} // StopAll stops Clips and leaves the run
                    _ => unreachable!("unexpected control kind {kind}"),
                }
                self.records.push((
                    seq,
                    shared_result(cmd, kind, 2, self.run, self.revision, Some(self.frame)),
                ));
                shared_result(cmd, kind, 1, admitted_run, self.revision, None)
            }
            0x38 => {
                let (after, include_phase) = if payload.is_empty() {
                    (0, false)
                } else {
                    (u64_at(payload, 16), payload.len() == 25)
                };
                // Advance wall-clock frames while Paused on non-stock scheduled sessions.
                if mode.starts_with("scheduled-pause") && self.transport == 2 {
                    self.paused_frame_ticks += 1;
                    self.frame += 1024;
                }
                let records: Vec<_> = self
                    .records
                    .iter()
                    .filter(|(id, _)| *id > after)
                    .cloned()
                    .collect();
                let retirement = include_phase.then_some(0);
                let mut snap = shared_snapshot(self, &records, retirement);
                // Overwrite pass field (offset 65..73) if nonzero.
                if self.tx_pass != 0 {
                    snap[65..73].copy_from_slice(&self.tx_pass.to_le_bytes());
                }
                snap
            }
            0x65 => {
                // SHARED_TRANSACTION_STAGE
                assert_eq!(payload[0], SHARED_TX_VERSION);
                assert_eq!(payload[1], 0); // Audition
                let command = u64_at(payload, 18);
                let candidate = u64_at(payload, 34);
                let (outcome, reason) = if mode == "clips-audition-reject-stage" {
                    (TxOutcome::Rejected, TxReason::Capacity)
                } else {
                    self.tx_pending = candidate;
                    (TxOutcome::Staged, TxReason::None)
                };
                encode_receipt_wire(TxReceipt {
                    outcome,
                    reason,
                    command,
                    candidate,
                    sequence: 0,
                    frame: self.frame,
                    run: self.run,
                    project: self.revision,
                })
            }
            0x66 => {
                // SHARED_TRANSACTION_DECIDE
                assert_eq!(payload.len(), 90);
                assert_eq!(payload[0], SHARED_TX_VERSION);
                let action = payload[1];
                let command = u64_at(payload, 18);
                let candidate = u64_at(payload, 34);
                match action {
                    x if x == TxAction::Cancel as u8 => {
                        assert_ne!(candidate, 0);
                        self.cancels += 1;
                        self.tx_pending = 0;
                        encode_receipt_wire(TxReceipt {
                            outcome: TxOutcome::Cancelled,
                            reason: TxReason::None,
                            command,
                            candidate,
                            sequence: 0,
                            frame: self.frame,
                            run: self.run,
                            project: self.revision,
                        })
                    }
                    x if x == TxAction::Adopt as u8 => {
                        assert_ne!(candidate, 0);
                        if mode == "clips-audition-reject-adopt" {
                            self.tx_seq += 1;
                            self.tx_receipts.push(TxReceipt {
                                outcome: TxOutcome::Rejected,
                                reason: TxReason::Dependency,
                                command,
                                candidate,
                                sequence: self.tx_seq,
                                frame: self.frame,
                                run: self.run,
                                project: self.revision,
                            });
                            return encode_receipt_wire(TxReceipt {
                                outcome: TxOutcome::Queued,
                                reason: TxReason::None,
                                command,
                                candidate,
                                sequence: 0,
                                frame: self.frame,
                                run: self.run,
                                project: self.revision,
                            });
                        }
                        self.frame += QUANTUM as u64;
                        self.run += 1;
                        self.tx_mode = TxMode::Audition as u8;
                        self.tx_pass = 0;
                        self.tx_pending = 0;
                        self.tx_seq += 1;
                        self.tx_receipts.push(TxReceipt {
                            outcome: TxOutcome::Applied,
                            reason: TxReason::None,
                            command,
                            candidate,
                            sequence: self.tx_seq,
                            frame: self.frame,
                            run: self.run,
                            project: self.revision,
                        });
                        encode_receipt_wire(TxReceipt {
                            outcome: TxOutcome::Queued,
                            reason: TxReason::None,
                            command,
                            candidate,
                            sequence: 0,
                            frame: self.frame,
                            run: self.run,
                            project: self.revision,
                        })
                    }
                    x if x == TxAction::Stop as u8 => {
                        assert_eq!(candidate, 0);
                        if mode == "clips-audition-race" {
                            // Natural completion won the race before Stop executed.
                            self.tx_mode = TxMode::Parked as u8;
                            self.run += 1;
                            self.frame += QUANTUM as u64;
                            return encode_receipt_wire(TxReceipt {
                                outcome: TxOutcome::Stale,
                                reason: TxReason::Dependency,
                                command,
                                candidate: 0,
                                sequence: 0,
                                frame: self.frame,
                                run: self.run,
                                project: self.revision,
                            });
                        }
                        if mode == "clips-audition-stop-wait" {
                            // Transition to Project only after the second READ, ensuring client
                            // waits for the queued Stop receipt rather than returning early.
                            self.stop_wait_polls = 2;
                            self.tx_seq += 1;
                            self.tx_receipts.push(TxReceipt {
                                outcome: TxOutcome::Applied,
                                reason: TxReason::None,
                                command,
                                candidate: 0,
                                sequence: self.tx_seq,
                                frame: self.frame + QUANTUM as u64,
                                run: self.run + 1,
                                project: self.revision,
                            });
                            return encode_receipt_wire(TxReceipt {
                                outcome: TxOutcome::Queued,
                                reason: TxReason::None,
                                command,
                                candidate: 0,
                                sequence: 0,
                                frame: self.frame,
                                run: self.run,
                                project: self.revision,
                            });
                        }
                        self.frame += QUANTUM as u64;
                        self.run += 1;
                        self.tx_mode = TxMode::Project as u8;
                        self.transport = 0;
                        self.participating = false;
                        self.tx_pass = 0;
                        self.tx_seq += 1;
                        self.tx_receipts.push(TxReceipt {
                            outcome: TxOutcome::Applied,
                            reason: TxReason::None,
                            command,
                            candidate: 0,
                            sequence: self.tx_seq,
                            frame: self.frame,
                            run: self.run,
                            project: self.revision,
                        });
                        encode_receipt_wire(TxReceipt {
                            outcome: TxOutcome::Queued,
                            reason: TxReason::None,
                            command,
                            candidate: 0,
                            sequence: 0,
                            frame: self.frame,
                            run: self.run,
                            project: self.revision,
                        })
                    }
                    _ => unreachable!("unexpected tx action {action}"),
                }
            }
            0x67 => {
                // SHARED_TRANSACTION_READ
                assert_eq!(payload.len(), 25);
                assert_eq!(payload[0], SHARED_TX_VERSION);
                let after = u64_at(payload, 17);
                if mode == "clips-audition-natural-end" && self.tx_mode == TxMode::Audition as u8 {
                    self.audition_reads += 1;
                    if self.audition_reads >= 3 {
                        // Mirror RuntimeScoreSharedSession.cpp:2119-2124:
                        // finishAudition(TxMode::Parked) does NOT increment state.run!
                        self.tx_mode = TxMode::Parked as u8;
                        self.frame += QUANTUM as u64;
                        self.tx_seq += 1;
                        self.tx_receipts.push(TxReceipt {
                            outcome: TxOutcome::Ended,
                            reason: TxReason::None,
                            command: 0,
                            candidate: 0,
                            sequence: self.tx_seq,
                            frame: self.frame,
                            run: self.run,
                            project: self.revision,
                        });
                    }
                }
                if mode == "clips-audition-stop-wait" && self.stop_wait_polls > 0 {
                    self.stop_wait_polls -= 1;
                    if self.stop_wait_polls == 0 {
                        self.frame += QUANTUM as u64;
                        self.run += 1;
                        self.tx_mode = TxMode::Project as u8;
                        self.tx_pass = 0;
                    } else {
                        // First poll: mode already Parked, receipt intentionally withheld!
                        self.tx_mode = TxMode::Parked as u8;
                        return encode_tx_snapshot(self, TxMode::Parked, &[]);
                    }
                }
                if mode == "clips-audition-read-stale" && self.tx_mode == TxMode::Audition as u8 {
                    self.audition_reads += 1;
                    if self.audition_reads >= 2 {
                        let mut out = encode_tx_snapshot(self, TxMode::Parked, &[]);
                        out[1] = TxOutcome::Stale as u8;
                        return out;
                    }
                }
                let tx_mode = match self.tx_mode {
                    1 => TxMode::Audition,
                    2 => TxMode::Parked,
                    _ => TxMode::Project,
                };
                let receipts: Vec<_> = self
                    .tx_receipts
                    .iter()
                    .copied()
                    .filter(|r| r.sequence > after)
                    .collect();
                encode_tx_snapshot(self, tx_mode, &receipts)
            }
            _ => unreachable!("unexpected code {code:#x}"),
        }
    }
}

pub(super) fn scheduled_score() -> (ProjectDocument, blue_data::project::ScheduledScore) {
    let xml = include_str!("../../../../../../fixtures/scheduled-piano-roll.blue")
        .replace("<duration>0.75</duration>", "<duration>0.5</duration>");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "scheduled.blue", "pause-test").ok);
    let score = doc.prepare_scheduled_score().unwrap();
    (doc, score)
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn scheduled_pause_resume_rejects_live_publish_and_stops_cleanly() {
    let private = Private::new().unwrap();
    let (mut doc, initial) = scheduled_score();
    let roll = doc.piano_roll_targets()[0].id.clone();
    let note = doc.piano_roll(&roll).unwrap().notes[1].clone();
    let edit = doc.piano_roll_patch(
        roll,
        PianoRollEdit::MoveNote {
            index: 1,
            start: 11.,
            octave: note.octave,
            scale_degree: note.scale_degree,
        },
    );
    doc.submit(ProjectOperation::PianoRoll(edit))
        .unwrap()
        .unwrap();
    let candidate = doc.prepare_scheduled_score().unwrap();

    let (config, trace) = scripted(&private, "scheduled-pause");
    let mut session = EngineSession::start_scheduled(config, &initial, 1).unwrap();
    let before_pause = session.scheduled_state().unwrap();
    let paused = session.pause_scheduled().unwrap();
    assert_eq!(paused.transport, ScheduledTransport::Paused);
    let paused_elapsed = paused.frame - paused.origin_frame;
    let paused_poll = session.scheduled_state().unwrap();
    assert_eq!(paused_poll.transport, ScheduledTransport::Paused);
    // Displayed position stays frozen at the Pause proof frame even as wall-clock frames advance.
    assert_eq!(paused_poll.frame - paused_poll.origin_frame, paused_elapsed);
    let _ = before_pause;
    assert!(matches!(
        session.publish_scheduled(candidate.clone()),
        Err(DeliveryError::Rejected(msg)) if msg.contains("Resume playback")
    ));
    let resumed = session.resume_scheduled().unwrap();
    assert_eq!(resumed.transport, ScheduledTransport::Playing);
    assert!(resumed.origin_frame > before_pause.origin_frame);
    let resumed_poll = session.scheduled_state().unwrap();
    assert_eq!(resumed_poll.transport, ScheduledTransport::Playing);
    session.stop().unwrap();
    let wire = fs::read(trace).unwrap();
    assert_eq!(wire.iter().filter(|&&c| c == 0x37).count(), 4); // Play, Pause, Resume, Stop

    // Boundary-rejected Pause keeps `last_command` synchronized for subsequent polls.
    let (config, _) = scripted(&private, "scheduled-pause-reject");
    let mut session = EngineSession::start_scheduled(config, &initial, 1).unwrap();
    let rejected_pause = session.pause_scheduled();
    assert!(
        matches!(rejected_pause, Err(EngineError::Rejected { .. })),
        "{rejected_pause:?}"
    );
    assert_eq!(
        session.scheduled_state().unwrap().transport,
        ScheduledTransport::Playing
    );
    session.stop().unwrap();

    // Stop directly from Paused.
    let (config, _) = scripted(&private, "scheduled-pause");
    let mut session = EngineSession::start_scheduled(config, &initial, 1).unwrap();
    assert_eq!(
        session.pause_scheduled().unwrap().transport,
        ScheduledTransport::Paused
    );
    session.stop().unwrap();
    fs::remove_dir_all(&private.dir).unwrap();
}

fn mixer_score() -> (
    ProjectDocument,
    blue_data::project::EnginePlan,
    blue_data::project::ScheduledScore,
) {
    let xml = include_str!("../../../../../../fixtures/scheduled-parameter-mixer.blue");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(xml, "mixer.blue", "catalog").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let score = doc.prepare_scheduled_score().unwrap();
    (doc, plan, score)
}

#[test]
fn a_catalog_that_differs_from_the_shared_startup_is_refused_before_launch() {
    use blue_data::project::{MixerEdit, ProjectOperation};
    let (mut doc, plan, score) = mixer_score();
    // Nothing is launched, so a missing executable is never reached.
    let refused = |plan: &blue_data::project::EnginePlan,
                   score: &blue_data::project::ScheduledScore| {
        let config = EngineConfig::new("/missing/blue-engine".into(), "/missing/zmq".into());
        let result = EngineSession::start_scheduled_with_plan(config, score, plan, 1);
        assert!(
            matches!(result, Err(EngineError::InvalidInput(_))),
            "{result:?}"
        );
    };
    let mut renamed = score.clone();
    renamed.document.push('x');
    refused(&plan, &renamed);
    let mut later = score.clone();
    later.revision += 1;
    refused(&plan, &later);
    let edits: [fn(&mut blue_data::project::PlaybackParameter); 6] = [
        |parameter| parameter.unique_id.push('x'),
        |parameter| parameter.compilation_var_name.push('x'),
        |parameter| parameter.name.push('x'),
        |parameter| parameter.value += 0.25,
        |parameter| parameter.resolution = 0.5,
        |parameter| parameter.automation_enabled = true,
    ];
    for edit in edits {
        let mut changed = score.clone();
        edit(&mut changed.startup.parameters[1]);
        refused(&plan, &changed);
    }
    let mut ranged = plan.clone();
    ranged.controls[1].max -= 1.;
    refused(&ranged, &score);
    let mut regated = score.clone();
    regated
        .startup
        .mixer_gate_bindings
        .as_mut()
        .unwrap()
        .signature
        .push('x');
    refused(&plan, &regated);
    let mut repanned = score.clone();
    repanned
        .startup
        .panner_bindings
        .as_mut()
        .unwrap()
        .channels
        .pop();
    refused(&plan, &repanned);
    // A newer authored level belongs to a different pair.
    let target = doc.mixer_snapshot().channels[0].id.clone();
    let patch = doc.mixer_patch(MixerEdit::SetChannelLevel { target, level: -9. });
    doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    refused(&plan, &doc.prepare_scheduled_score().unwrap());
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn a_shared_score_accepts_control_and_gate_writes_while_playing_and_paused() {
    let private = Private::new().unwrap();
    let (_, plan, score) = mixer_score();
    let level = plan
        .controls
        .iter()
        .find(|control| control.parameter_id == "source-level")
        .unwrap()
        .channel
        .clone();
    let signature = plan
        .playback
        .mixer_gate_bindings
        .as_ref()
        .unwrap()
        .signature
        .clone();

    let (config, trace) = scripted(&private, "scheduled-pause-catalog");
    let mut session = EngineSession::start_scheduled_with_plan(config, &score, &plan, 1).unwrap();
    session.write_controls(vec![(level.clone(), -12.)]).unwrap();
    assert!(matches!(
        session.write_controls(vec![("gk_other".into(), 0.)]),
        Err(DeliveryError::InvalidInput(_))
    ));
    assert_eq!(
        session.pause_scheduled().unwrap().transport,
        ScheduledTransport::Paused
    );
    session.write_controls(vec![(level, -6.)]).unwrap();
    session.publish_gates(signature, vec![0, 1]).unwrap();
    assert_eq!(
        session.scheduled_state().unwrap().transport,
        ScheduledTransport::Paused
    );
    session.stop().unwrap();
    let wire = fs::read(trace).unwrap();
    assert!(wire.contains(&0x16));
    // Play, Pause and Stop. No write resumed the Score.
    assert_eq!(wire.iter().filter(|&&code| code == 0x37).count(), 3);

    // An engine without ordered writes refuses before Play.
    let (config, trace) = scripted(&private, "scheduled-pause");
    let error = EngineSession::start_scheduled_with_plan(config, &score, &plan, 2).unwrap_err();
    assert!(
        matches!(error, EngineError::UnsupportedCapability(_)),
        "{error}"
    );
    assert!(!fs::read(trace).unwrap().contains(&0x37));
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn shared_audition_lifecycle_race_and_rejection_keep_clips_session_usable() {
    let private = Private::new().unwrap();
    let (_, audition_score) = scheduled_score();
    let mut clip_doc = ProjectDocument::default();
    assert!(
        clip_doc
            .load_xml(
                include_str!("../../../../tests/fixtures/clips-launcher.blue"),
                "clips.blue",
                "audition-test"
            )
            .ok
    );
    let clips = clip_doc.prepare_clip_score().unwrap();

    // Missing capability reports false and refuses start_shared_audition.
    let (config, _) = scripted(&private, "clips-audition-old");
    let mut session = EngineSession::prepare_clips(config, &clips, 1).unwrap();
    assert!(!session.supports_shared_audition().unwrap());
    assert!(matches!(
        session.start_shared_audition(&audition_score),
        Err(EngineError::UnsupportedCapability(_))
    ));
    session.stop().unwrap();

    // Start, observe audition_active, stop, and observe normal clips_state().
    let (config, trace) = scripted(&private, "clips-audition-valid");
    let mut session = EngineSession::prepare_clips(config, &clips, 1).unwrap();
    assert!(session.supports_shared_audition().unwrap());
    let candidate = session.start_shared_audition(&audition_score).unwrap();
    assert!(candidate > 0);
    let during = session.clips_state().unwrap();
    assert!(during.audition_active);
    assert_eq!(during.transport, ScheduledTransport::Playing);
    assert!(!during.score_participating);
    assert!(during.tracks.is_empty());
    session.stop_shared_audition().unwrap();
    let after = session.clips_state().unwrap();
    assert!(!after.audition_active);
    assert_eq!(after.transport, ScheduledTransport::Parked);
    assert_eq!(after.run_token, during.run_token + 1);
    session.stop().unwrap();
    let wire = fs::read(trace).unwrap();
    assert!(wire.contains(&0x65) && wire.contains(&0x66) && wire.contains(&0x67));

    // Natural completion parks in TxMode::Parked without bumping run;
    // clips_state() must send TxAction::Stop to restore TxMode::Project so playback works again.
    let score_clips: blue_data::project::PreparedClipScore = audition_score.clone().into();
    let (config, trace) = scripted(&private, "clips-audition-natural-end");
    let mut session = EngineSession::prepare_clips(config, &score_clips, 1).unwrap();
    session.start_shared_audition(&audition_score).unwrap();
    let during_end = session.clips_state().unwrap();
    assert!(during_end.audition_active);
    let ended = session.clips_state().unwrap();
    assert!(!ended.audition_active);
    assert_eq!(ended.transport, ScheduledTransport::Parked);
    assert_eq!(ended.run_token, during_end.run_token + 1);
    let wire = fs::read(trace).unwrap();
    assert!(
        wire.contains(&0x66),
        "expected Stop decision to exit TxMode::Parked"
    );
    // Confirm C++'s auditionOwnsTransport() guard is cleared by starting Score playback again.
    session.play_shared_score().unwrap();
    let resumed = session.clips_state().unwrap();
    assert!(!resumed.audition_active);
    assert!(resumed.score_participating);
    assert_eq!(resumed.transport, ScheduledTransport::Playing);
    session.stop().unwrap();

    // Nonzero pass before audition resets clock.pass = 0 on audition entry and exit.
    let (config, _) = scripted(&private, "clips-audition-nonzero-pass");
    let mut session = EngineSession::prepare_clips(config, &score_clips, 1).unwrap();
    session.play_shared_score().unwrap();
    let playing = session.clips_state().unwrap();
    assert_eq!(playing.pass, 2);
    session.start_shared_audition(&audition_score).unwrap();
    assert!(session.clips_state().unwrap().audition_active);
    session.stop_shared_audition().unwrap();
    let back = session.clips_state().unwrap();
    assert!(!back.audition_active);
    assert_eq!(back.pass, 0);
    assert_eq!(back.transport, ScheduledTransport::Parked);
    session.stop().unwrap();

    // Wait for queued Stop receipt even if mode already appears Parked.
    let (config, _) = scripted(&private, "clips-audition-stop-wait");
    let mut session = EngineSession::prepare_clips(config, &clips, 1).unwrap();
    session.start_shared_audition(&audition_score).unwrap();
    session.stop_shared_audition().unwrap();
    let after_wait = session.clips_state().unwrap();
    assert!(!after_wait.audition_active);
    assert_eq!(after_wait.transport, ScheduledTransport::Parked);
    session.stop().unwrap();

    // read_tx() rejects TxOutcome::Stale instead of accepting all-zero fields.
    let (config, _) = scripted(&private, "clips-audition-read-stale");
    let mut session = EngineSession::prepare_clips(config, &clips, 1).unwrap();
    session.start_shared_audition(&audition_score).unwrap();
    assert!(matches!(
        session.clips_state(),
        Err(EngineError::Rejected {
            command: "SHARED_TRANSACTION_READ",
            ..
        })
    ));

    // Stop racing with natural completion (Stale receipt while still Parked) surfaces error cleanly.
    let (config, _) = scripted(&private, "clips-audition-race");
    let mut session = EngineSession::prepare_clips(config, &clips, 1).unwrap();
    session.start_shared_audition(&audition_score).unwrap();
    assert!(matches!(
        session.stop_shared_audition(),
        Err(EngineError::Rejected { .. })
    ));

    // Rejection on stage or adopt returns Rejected, cancels pending adopt candidate, and keeps session usable.
    for mode in ["clips-audition-reject-stage", "clips-audition-reject-adopt"] {
        let (config, _) = scripted(&private, mode);
        let mut session = EngineSession::prepare_clips(config, &clips, 1).unwrap();
        assert!(matches!(
            session.start_shared_audition(&audition_score),
            Err(EngineError::Rejected { .. })
        ));
        let ok = session.clips_state().unwrap();
        assert!(!ok.audition_active);
        assert!(ok.tracks.iter().all(|t| t.source == ClipSource::Score));
        session.stop().unwrap();
    }
    let _ = Owner::default();
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn audio_bin_requires_the_reader_and_its_exact_install_receipt() {
    let private = Private::new().unwrap();
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(
            include_str!("../../../../tests/fixtures/audio-bin.blue"),
            "take.blue",
            "reader"
        )
        .ok
    );
    fs::write(
        private.dir.join("take.wav"),
        crate::audio_bin::stereo_take(),
    )
    .unwrap();
    let options = crate::Options {
        audio_root: Some(private.dir.clone()),
        ..Default::default()
    };
    let (_, _, media) = crate::prepare_launcher(&doc, false, &options).unwrap();
    let media = media.unwrap();
    for case in ["no-wide", "undeclared", "synth", "wrong", "lost", "exit"] {
        let name = format!("clips-audition-bin-{case}");
        let (config, trace) = scripted(&private, &name);
        let mut trial = media.clone();
        if matches!(case, "undeclared" | "synth") {
            let startup = trial.launcher.startup.csd_text.replace(
                ";@blue-shared-prepared-readers 1",
                if case == "undeclared" {
                    ""
                } else {
                    ";@blue-shared-prepared-readers 2"
                },
            );
            trial.launcher.startup.csd_text = startup.clone();
            trial.recording.score.startup.csd_text = startup;
        }
        let err = EngineSession::prepare_audio_clip(config, &trial, 1).unwrap_err();
        let requests = fs::read(&trace).unwrap();
        let publications = requests.iter().filter(|&&c| c == 0x36).count();
        assert_eq!(
            publications,
            usize::from(matches!(case, "wrong" | "lost" | "exit")),
            "{case}: {err}"
        );
        assert!(
            !requests.contains(&5),
            "{case}: start requested without install"
        );
        let address = fs::read(trace.with_extension("control")).unwrap();
        let socket = std::path::Path::new(std::ffi::OsStr::from_bytes(&address[b"ipc://".len()..]));
        assert!(
            !socket.parent().unwrap().exists(),
            "{case}: stale private copy"
        );
    }
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn a_writable_orchestra_requires_confirmed_writes_before_play() {
    let xml = include_str!("../../../../../../fixtures/scheduled-parameter-mixer.blue")
        .replace("<enabled>true</enabled>", "<enabled>false</enabled>")
        .replace("blueMixerOut aTone, aTone", "outs aTone, aTone");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "voice.blue", "voice").ok);
    let writer = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_writable_live_orchestra(&writer, false).unwrap();
    // This peer offers live Orchestra but no ordered control writes.
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, "meters-orchestra");
    let error =
        EngineSession::start_live_orchestra_with_plan(config, &startup, &writer, 1).unwrap_err();
    assert!(
        matches!(error, EngineError::UnsupportedCapability(message)
        if message.contains("confirmed live writes")),
        "{error}"
    );
    assert!(!fs::read(trace).unwrap().contains(&0x37));
    fs::remove_dir_all(&private.dir).unwrap();
}
