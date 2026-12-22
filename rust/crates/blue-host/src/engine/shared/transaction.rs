//! Protocol v1 shared playback transaction codec.
//! Matches `native/blue-engine/src/protocol/RuntimeScoreProtocol.{h,cpp}`.
use super::wire::Owner;
use crate::engine::{EngineError, protocol::MAX_REQUEST};

pub(crate) const SHARED_TX_VERSION: u8 = 1;
pub(crate) const MAX_TAIL_SECONDS: f64 = 60.;
pub(crate) const HEADER_BYTES: usize = 80;
pub(crate) const DECIDE_BYTES: usize = 90;
pub(crate) const READ_BYTES: usize = 25;
pub(crate) const RECEIPT_BYTES: usize = 51;
pub(crate) const SNAPSHOT_HEADER_BYTES: usize = 53;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum TxPurpose {
    Audition = 0,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum TxAction {
    Adopt = 0,
    Cancel = 1,
    Stop = 2,
    Return = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum TxOutcome {
    Unavailable = 0,
    Staged = 1,
    Queued = 2,
    Applied = 3,
    Rejected = 4,
    Cancelled = 5,
    Stale = 6,
    Ended = 7,
    Retired = 8,
    Expired = 9,
    RuntimeFault = 10,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum TxReason {
    None = 0,
    Owner = 1,
    Dependency = 2,
    Capacity = 3,
    Unsupported = 4,
    Conflict = 5,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum TxMode {
    Project = 0,
    Audition = 1,
    Parked = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TxHeader {
    pub owner: Owner,
    pub command: u64,
    pub epoch: u64,
    pub candidate: u64,
    pub run: u64,
    pub project: u64,
    pub orchestra: u64,
    pub mixer: u64,
    pub dependency: u64,
}

impl TxHeader {
    fn encode(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.owner.session.to_le_bytes());
        out.extend_from_slice(&self.owner.generation.to_le_bytes());
        for field in [
            self.command,
            self.epoch,
            self.candidate,
            self.run,
            self.project,
            self.orchestra,
            self.mixer,
            self.dependency,
        ] {
            out.extend_from_slice(&field.to_le_bytes());
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TxReceipt {
    pub outcome: TxOutcome,
    pub reason: TxReason,
    pub command: u64,
    pub candidate: u64,
    pub sequence: u64,
    pub frame: u64,
    pub run: u64,
    pub project: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TxSnapshot {
    pub outcome: TxOutcome,
    pub project: u64,
    pub pending: u64,
    pub run: u64,
    pub frame: u64,
    pub mode: TxMode,
    pub beat: f64,
    pub voice_count: u32,
    pub pending_count: u32,
    pub receipts: Vec<TxReceipt>,
}

fn is_beat(value: f64) -> bool {
    value.is_finite() && value >= 0.
}

fn invalid_input(message: &'static str) -> EngineError {
    EngineError::InvalidInput(message.into())
}

fn malformed() -> EngineError {
    EngineError::Protocol("malformed shared transaction response")
}

fn valid_owner(owner: Owner) -> bool {
    owner.session != 0 && owner.generation != 0
}

pub(crate) fn stage_audition(
    header: TxHeader,
    start_beat: f64,
    end_beat: f64,
    tail_seconds: f64,
    score_wire: &[u8],
) -> Result<Vec<u8>, EngineError> {
    if !valid_owner(header.owner)
        || header.command == 0
        || header.epoch == 0
        || header.candidate == 0
        || header.dependency != 0
    {
        return Err(invalid_input("invalid shared transaction audition header"));
    }
    if !is_beat(start_beat)
        || !is_beat(end_beat)
        || end_beat <= start_beat
        || !is_beat(tail_seconds)
        || tail_seconds > MAX_TAIL_SECONDS
    {
        return Err(invalid_input("invalid shared transaction audition range"));
    }
    let score_len = u32::try_from(score_wire.len())
        .ok()
        .filter(|&len| len > 0)
        .ok_or_else(|| invalid_input("invalid shared transaction audition score"))?;
    let total = 2 + HEADER_BYTES + 1 + 1 + 4 + 24 + 1 + 4 + score_wire.len();
    if total > MAX_REQUEST {
        return Err(invalid_input(
            "shared transaction audition exceeds 4 MiB wire budget",
        ));
    }
    let mut out = Vec::with_capacity(total);
    out.push(SHARED_TX_VERSION);
    out.push(TxPurpose::Audition as u8);
    header.encode(&mut out);
    out.push(2); // Two sections: timing window (tag 1) and shared candidate score (tag 2).
    out.push(1);
    out.extend_from_slice(&24_u32.to_le_bytes());
    out.extend_from_slice(&start_beat.to_le_bytes());
    out.extend_from_slice(&end_beat.to_le_bytes());
    out.extend_from_slice(&tail_seconds.to_le_bytes());
    out.push(2);
    out.extend_from_slice(&score_len.to_le_bytes());
    out.extend_from_slice(score_wire);
    Ok(out)
}

pub(crate) fn decide(
    action: TxAction,
    header: TxHeader,
    anchor_beat: f64,
) -> Result<Vec<u8>, EngineError> {
    if !valid_owner(header.owner) || header.command == 0 || header.epoch == 0 {
        return Err(invalid_input("invalid shared transaction decision header"));
    }
    let needs_candidate = matches!(action, TxAction::Adopt | TxAction::Cancel);
    if needs_candidate != (header.candidate != 0) {
        return Err(invalid_input(
            "shared transaction candidate presence does not match action",
        ));
    }
    if !is_beat(anchor_beat) || (action != TxAction::Return && anchor_beat != 0.0) {
        return Err(invalid_input(
            "invalid shared transaction anchor beat for action",
        ));
    }
    let mut out = Vec::with_capacity(DECIDE_BYTES);
    out.push(SHARED_TX_VERSION);
    out.push(action as u8);
    header.encode(&mut out);
    out.extend_from_slice(&anchor_beat.to_le_bytes());
    debug_assert_eq!(out.len(), DECIDE_BYTES);
    Ok(out)
}

pub(crate) fn read(owner: Owner, after_sequence: u64) -> Result<Vec<u8>, EngineError> {
    if !valid_owner(owner) {
        return Err(invalid_input("invalid shared transaction read owner"));
    }
    let mut out = Vec::with_capacity(READ_BYTES);
    out.push(SHARED_TX_VERSION);
    out.extend_from_slice(&owner.session.to_le_bytes());
    out.extend_from_slice(&owner.generation.to_le_bytes());
    out.extend_from_slice(&after_sequence.to_le_bytes());
    debug_assert_eq!(out.len(), READ_BYTES);
    Ok(out)
}

fn parse_outcome(byte: u8) -> Result<TxOutcome, EngineError> {
    Ok(match byte {
        0 => TxOutcome::Unavailable,
        1 => TxOutcome::Staged,
        2 => TxOutcome::Queued,
        3 => TxOutcome::Applied,
        4 => TxOutcome::Rejected,
        5 => TxOutcome::Cancelled,
        6 => TxOutcome::Stale,
        7 => TxOutcome::Ended,
        8 => TxOutcome::Retired,
        9 => TxOutcome::Expired,
        10 => TxOutcome::RuntimeFault,
        _ => return Err(malformed()),
    })
}

fn parse_reason(byte: u8) -> Result<TxReason, EngineError> {
    Ok(match byte {
        0 => TxReason::None,
        1 => TxReason::Owner,
        2 => TxReason::Dependency,
        3 => TxReason::Capacity,
        4 => TxReason::Unsupported,
        5 => TxReason::Conflict,
        _ => return Err(malformed()),
    })
}

fn parse_mode(byte: u8) -> Result<TxMode, EngineError> {
    Ok(match byte {
        0 => TxMode::Project,
        1 => TxMode::Audition,
        2 => TxMode::Parked,
        _ => return Err(malformed()),
    })
}

struct Cursor<'a>(&'a [u8]);

impl Cursor<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], EngineError> {
        let (head, tail) = self.0.split_first_chunk::<N>().ok_or_else(malformed)?;
        self.0 = tail;
        Ok(*head)
    }

    fn byte(&mut self) -> Result<u8, EngineError> {
        Ok(self.take::<1>()?[0])
    }

    fn u16(&mut self) -> Result<u16, EngineError> {
        Ok(u16::from_le_bytes(self.take()?))
    }

    fn u32(&mut self) -> Result<u32, EngineError> {
        Ok(u32::from_le_bytes(self.take()?))
    }

    fn u64(&mut self) -> Result<u64, EngineError> {
        Ok(u64::from_le_bytes(self.take()?))
    }

    fn f64(&mut self) -> Result<f64, EngineError> {
        Ok(f64::from_le_bytes(self.take()?))
    }
}

fn read_receipt(cursor: &mut Cursor<'_>) -> Result<TxReceipt, EngineError> {
    if cursor.byte()? != SHARED_TX_VERSION {
        return Err(malformed());
    }
    let outcome = parse_outcome(cursor.byte()?)?;
    let reason = parse_reason(cursor.byte()?)?;
    Ok(TxReceipt {
        outcome,
        reason,
        command: cursor.u64()?,
        candidate: cursor.u64()?,
        sequence: cursor.u64()?,
        frame: cursor.u64()?,
        run: cursor.u64()?,
        project: cursor.u64()?,
    })
}

pub(crate) fn parse_receipt(bytes: &[u8]) -> Result<TxReceipt, EngineError> {
    if bytes.len() != RECEIPT_BYTES {
        return Err(malformed());
    }
    let mut cursor = Cursor(bytes);
    let receipt = read_receipt(&mut cursor)?;
    if !cursor.0.is_empty() {
        return Err(malformed());
    }
    Ok(receipt)
}

pub(crate) fn parse_snapshot(bytes: &[u8]) -> Result<TxSnapshot, EngineError> {
    if bytes.len() < SNAPSHOT_HEADER_BYTES {
        return Err(malformed());
    }
    let mut cursor = Cursor(bytes);
    if cursor.byte()? != SHARED_TX_VERSION {
        return Err(malformed());
    }
    let outcome = parse_outcome(cursor.byte()?)?;
    let project = cursor.u64()?;
    let pending = cursor.u64()?;
    let run = cursor.u64()?;
    let frame = cursor.u64()?;
    let mode = parse_mode(cursor.byte()?)?;
    let beat = cursor.f64()?;
    if !is_beat(beat) {
        return Err(malformed());
    }
    let voice_count = cursor.u32()?;
    let pending_count = cursor.u32()?;
    let receipt_count = usize::from(cursor.u16()?);
    let expected_remaining = receipt_count
        .checked_mul(RECEIPT_BYTES)
        .ok_or_else(malformed)?;
    if cursor.0.len() != expected_remaining {
        return Err(malformed());
    }
    let mut receipts = Vec::with_capacity(receipt_count);
    for _ in 0..receipt_count {
        receipts.push(read_receipt(&mut cursor)?);
    }
    Ok(TxSnapshot {
        outcome,
        project,
        pending,
        run,
        frame,
        mode,
        beat,
        voice_count,
        pending_count,
        receipts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_header(candidate: u64) -> TxHeader {
        TxHeader {
            owner: Owner {
                session: 0x11,
                generation: 0x22,
            },
            command: 0x33,
            epoch: 0x44,
            candidate,
            run: 0x55,
            project: 0x66,
            orchestra: 0,
            mixer: 0,
            dependency: 0,
        }
    }

    fn encode_receipt(receipt: TxReceipt) -> Vec<u8> {
        let mut out = Vec::with_capacity(RECEIPT_BYTES);
        out.push(SHARED_TX_VERSION);
        out.push(receipt.outcome as u8);
        out.push(receipt.reason as u8);
        for field in [
            receipt.command,
            receipt.candidate,
            receipt.sequence,
            receipt.frame,
            receipt.run,
            receipt.project,
        ] {
            out.extend_from_slice(&field.to_le_bytes());
        }
        assert_eq!(out.len(), RECEIPT_BYTES);
        out
    }

    fn encode_snapshot(snap: &TxSnapshot) -> Vec<u8> {
        let mut out =
            Vec::with_capacity(SNAPSHOT_HEADER_BYTES + RECEIPT_BYTES * snap.receipts.len());
        out.push(SHARED_TX_VERSION);
        out.push(snap.outcome as u8);
        for field in [snap.project, snap.pending, snap.run, snap.frame] {
            out.extend_from_slice(&field.to_le_bytes());
        }
        out.push(snap.mode as u8);
        out.extend_from_slice(&snap.beat.to_le_bytes());
        out.extend_from_slice(&snap.voice_count.to_le_bytes());
        out.extend_from_slice(&snap.pending_count.to_le_bytes());
        out.extend_from_slice(&(snap.receipts.len() as u16).to_le_bytes());
        for &receipt in &snap.receipts {
            out.extend_from_slice(&encode_receipt(receipt));
        }
        out
    }

    #[test]
    fn stage_audition_encodes_exact_v1_layout_and_validates_inputs() {
        let header = sample_header(7);
        let score_wire = [0xaa, 0xbb, 0xcc, 0xdd];
        let encoded = stage_audition(header, 1.0, 3.5, 0.25, &score_wire).unwrap();
        assert_eq!(encoded.len(), 2 + HEADER_BYTES + 1 + 1 + 4 + 24 + 1 + 4 + 4);
        assert_eq!(encoded[0], SHARED_TX_VERSION);
        assert_eq!(encoded[1], TxPurpose::Audition as u8);
        assert_eq!(u64::from_le_bytes(encoded[2..10].try_into().unwrap()), 0x11);
        assert_eq!(
            u64::from_le_bytes(encoded[10..18].try_into().unwrap()),
            0x22
        );
        assert_eq!(
            u64::from_le_bytes(encoded[18..26].try_into().unwrap()),
            0x33
        );
        assert_eq!(
            u64::from_le_bytes(encoded[26..34].try_into().unwrap()),
            0x44
        );
        assert_eq!(u64::from_le_bytes(encoded[34..42].try_into().unwrap()), 7);
        assert_eq!(
            u64::from_le_bytes(encoded[42..50].try_into().unwrap()),
            0x55
        );
        assert_eq!(
            u64::from_le_bytes(encoded[50..58].try_into().unwrap()),
            0x66
        );
        assert_eq!(encoded[82], 2); // section count
        assert_eq!(encoded[83], 1); // timing section tag
        assert_eq!(u32::from_le_bytes(encoded[84..88].try_into().unwrap()), 24);
        assert_eq!(f64::from_le_bytes(encoded[88..96].try_into().unwrap()), 1.0);
        assert_eq!(
            f64::from_le_bytes(encoded[96..104].try_into().unwrap()),
            3.5
        );
        assert_eq!(
            f64::from_le_bytes(encoded[104..112].try_into().unwrap()),
            0.25
        );
        assert_eq!(encoded[112], 2); // score section tag
        assert_eq!(u32::from_le_bytes(encoded[113..117].try_into().unwrap()), 4);
        assert_eq!(&encoded[117..], &score_wire);

        assert!(stage_audition(header, 2.0, 2.0, 0.0, &score_wire).is_err());
        assert!(stage_audition(header, 3.0, 2.0, 0.0, &score_wire).is_err());
        assert!(stage_audition(header, 0.0, f64::NAN, 0.0, &score_wire).is_err());
        assert!(stage_audition(header, 0.0, 1.0, 61.0, &score_wire).is_err());
        assert!(stage_audition(header, 0.0, 1.0, 0.0, &[]).is_err());
        assert!(stage_audition(sample_header(0), 0.0, 1.0, 0.0, &score_wire).is_err());
        let mut zero_cmd = header;
        zero_cmd.command = 0;
        assert!(stage_audition(zero_cmd, 0.0, 1.0, 0.0, &score_wire).is_err());
        let mut zero_epoch = header;
        zero_epoch.epoch = 0;
        assert!(stage_audition(zero_epoch, 0.0, 1.0, 0.0, &score_wire).is_err());
    }

    #[test]
    fn decide_and_read_enforce_exact_lengths_and_action_rules() {
        let adopt = decide(TxAction::Adopt, sample_header(9), 0.0).unwrap();
        assert_eq!(adopt.len(), DECIDE_BYTES);
        assert_eq!(adopt[0], SHARED_TX_VERSION);
        assert_eq!(adopt[1], TxAction::Adopt as u8);
        assert_eq!(u64::from_le_bytes(adopt[34..42].try_into().unwrap()), 9);
        assert_eq!(f64::from_le_bytes(adopt[82..90].try_into().unwrap()), 0.0);

        let cancel = decide(TxAction::Cancel, sample_header(9), 0.0).unwrap();
        assert_eq!(cancel.len(), DECIDE_BYTES);
        assert_eq!(cancel[1], TxAction::Cancel as u8);

        let stop = decide(TxAction::Stop, sample_header(0), 0.0).unwrap();
        assert_eq!(stop.len(), DECIDE_BYTES);
        assert_eq!(stop[1], TxAction::Stop as u8);
        assert_eq!(u64::from_le_bytes(stop[34..42].try_into().unwrap()), 0);

        let ret = decide(TxAction::Return, sample_header(0), 2.5).unwrap();
        assert_eq!(ret.len(), DECIDE_BYTES);
        assert_eq!(ret[1], TxAction::Return as u8);
        assert_eq!(f64::from_le_bytes(ret[82..90].try_into().unwrap()), 2.5);

        // Adopt/Cancel require candidate != 0; Stop/Return require candidate == 0.
        assert!(decide(TxAction::Adopt, sample_header(0), 0.0).is_err());
        assert!(decide(TxAction::Cancel, sample_header(0), 0.0).is_err());
        assert!(decide(TxAction::Stop, sample_header(1), 0.0).is_err());
        assert!(decide(TxAction::Return, sample_header(1), 0.0).is_err());
        // Anchor beat must be 0.0 unless Return, and always finite non-negative.
        assert!(decide(TxAction::Adopt, sample_header(1), 1.0).is_err());
        assert!(decide(TxAction::Stop, sample_header(0), 1.0).is_err());
        assert!(decide(TxAction::Return, sample_header(0), -1.0).is_err());
        assert!(decide(TxAction::Return, sample_header(0), f64::INFINITY).is_err());

        let query = read(
            Owner {
                session: 0x0102,
                generation: 0x0304,
            },
            0x0506,
        )
        .unwrap();
        assert_eq!(query.len(), READ_BYTES);
        assert_eq!(query[0], SHARED_TX_VERSION);
        assert_eq!(u64::from_le_bytes(query[1..9].try_into().unwrap()), 0x0102);
        assert_eq!(u64::from_le_bytes(query[9..17].try_into().unwrap()), 0x0304);
        assert_eq!(
            u64::from_le_bytes(query[17..25].try_into().unwrap()),
            0x0506
        );
        assert!(read(Owner::default(), 0).is_err());
    }

    #[test]
    fn receipt_and_snapshot_round_trip_and_reject_malformed_bytes() {
        let receipt = TxReceipt {
            outcome: TxOutcome::Applied,
            reason: TxReason::None,
            command: 12,
            candidate: 7,
            sequence: 3,
            frame: 1024,
            run: 5,
            project: 2,
        };
        let raw_receipt = encode_receipt(receipt);
        assert_eq!(parse_receipt(&raw_receipt).unwrap(), receipt);

        let mut bad = raw_receipt.clone();
        bad[0] = 2; // bad version
        assert!(parse_receipt(&bad).is_err());
        let mut bad = raw_receipt.clone();
        bad[1] = 11; // unknown outcome
        assert!(parse_receipt(&bad).is_err());
        let mut bad = raw_receipt.clone();
        bad[2] = 6; // unknown reason
        assert!(parse_receipt(&bad).is_err());
        assert!(parse_receipt(&raw_receipt[..RECEIPT_BYTES - 1]).is_err());
        let mut trailing = raw_receipt.clone();
        trailing.push(0);
        assert!(parse_receipt(&trailing).is_err());

        let snapshot = TxSnapshot {
            outcome: TxOutcome::Applied,
            project: 2,
            pending: 0,
            run: 5,
            frame: 2048,
            mode: TxMode::Audition,
            beat: 1.5,
            voice_count: 3,
            pending_count: 0,
            receipts: vec![receipt],
        };
        let raw_snap = encode_snapshot(&snapshot);
        assert_eq!(raw_snap.len(), SNAPSHOT_HEADER_BYTES + RECEIPT_BYTES);
        assert_eq!(parse_snapshot(&raw_snap).unwrap(), snapshot);

        let mut bad = raw_snap.clone();
        bad[0] = 0; // bad version
        assert!(parse_snapshot(&bad).is_err());
        let mut bad = raw_snap.clone();
        bad[34] = 3; // unknown mode
        assert!(parse_snapshot(&bad).is_err());
        let mut bad = raw_snap.clone();
        bad[35..43].copy_from_slice(&(-0.5_f64).to_le_bytes()); // negative beat
        assert!(parse_snapshot(&bad).is_err());
        let mut bad = raw_snap.clone();
        bad[35..43].copy_from_slice(&f64::NAN.to_le_bytes()); // non-finite beat
        assert!(parse_snapshot(&bad).is_err());
        let mut trailing = raw_snap.clone();
        trailing.push(0);
        assert!(parse_snapshot(&trailing).is_err());
        assert!(parse_snapshot(&raw_snap[..SNAPSHOT_HEADER_BYTES]).is_err());
    }
}
