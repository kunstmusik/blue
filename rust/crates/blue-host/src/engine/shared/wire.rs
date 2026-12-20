//! Protocol v2 scheduled shared Score subset. Based on the in-tree MIT
//! RuntimeScoreProtocol.cpp, runtime-score-shared-protocol.ts and shared-playback-wire.tsv.
use super::ScheduledTransport;
use crate::engine::EngineError;
use blue_data::{
    project::{PreparedTrackScore, ScheduledScore},
    time::{Curve, TempoPoint},
};
use std::collections::HashSet;

const MAX_BYTES: usize = 4 * 1024 * 1024;
const MAX_EVENTS: usize = 8192;
const MAX_TEMPO: usize = 1024;
const MAX_RECORDS: usize = 32;
const MAX_VOICES: usize = 4096;
const MAX_TRACKS: usize = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Owner {
    pub session: u64,
    pub generation: u64,
}

fn owner_bytes(bytes: &mut Vec<u8>, owner: Owner) {
    bytes.extend_from_slice(&owner.session.to_le_bytes());
    bytes.extend_from_slice(&owner.generation.to_le_bytes());
}

pub(crate) fn read(owner: Owner, after: u64) -> Vec<u8> {
    if owner == Owner::default() {
        return Vec::new();
    }
    let mut bytes = Vec::with_capacity(24);
    owner_bytes(&mut bytes, owner);
    bytes.extend_from_slice(&after.to_le_bytes());
    bytes
}

#[derive(Clone, Copy)]
pub(crate) enum Control {
    Play { start: f64, end: Option<f64> },
    Pause,
    Resume,
    Stop,
}

impl Control {
    pub(crate) fn kind(self) -> u8 {
        match self {
            Self::Play { .. } => 1,
            Self::Pause => 2,
            Self::Resume => 3,
            Self::Stop => 6,
        }
    }
}

pub(crate) fn control(
    owner: Owner,
    command: u64,
    revision: u64,
    run: u64,
    action: Control,
) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(58);
    owner_bytes(&mut bytes, owner);
    for field in [command, revision, run] {
        bytes.extend_from_slice(&field.to_le_bytes());
    }
    bytes.push(action.kind());
    if let Control::Play { start, end } = action {
        bytes.extend_from_slice(&start.to_le_bytes());
        bytes.push(u8::from(end.is_some()));
        if let Some(end) = end {
            bytes.extend_from_slice(&end.to_le_bytes());
        }
    }
    bytes
}

pub(crate) fn publish(
    owner: Owner,
    revision: u64,
    expected_applied: u64,
    score: &ScheduledScore,
    limits: Limits,
) -> Result<Vec<u8>, EngineError> {
    let bad = |message: &str| EngineError::InvalidInput(message.into());
    if revision <= expected_applied || owner.session == 0 || owner.generation == 0 {
        return Err(bad("Invalid shared Score publication identity"));
    }
    if !score.start_beat.is_finite()
        || !score.end_beat.is_finite()
        || score.start_beat < 0.
        || score.end_beat <= score.start_beat
        || !(0. ..=60.).contains(&score.tail_seconds)
        || score.tempo.len() != 1
        || score.events.len() > limits.events
        || score.events.len() > MAX_EVENTS
    {
        return Err(bad(
            "Shared Score range or candidate exceeds negotiated limits",
        ));
    }

    let mut bytes = vec![0; 4];
    owner_bytes(&mut bytes, owner);
    bytes.extend_from_slice(&revision.to_le_bytes());
    bytes.extend_from_slice(&expected_applied.to_le_bytes());
    bytes.extend_from_slice(&score.end_beat.to_le_bytes());
    bytes.extend_from_slice(&score.tail_seconds.to_le_bytes());
    bytes.extend_from_slice(&(score.tempo.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&(score.events.len() as u32).to_le_bytes());
    let mut previous = -1.;
    for tempo in &score.tempo {
        if !is_beat(tempo.beat)
            || tempo.beat <= previous
            || (previous == -1. && tempo.beat != 0.)
            || !tempo.bpm.is_finite()
            || tempo.bpm <= 0.
        {
            return Err(bad("Invalid shared Score tempo point"));
        }
        bytes.extend_from_slice(&tempo.beat.to_le_bytes());
        bytes.extend_from_slice(&tempo.bpm.to_le_bytes());
        bytes.push(0); // The scheduled shared host admits one constant tempo.
        previous = tempo.beat;
    }
    let mut previous = -1.;
    let mut keys = HashSet::new();
    let mut order = HashSet::new();
    for event in &score.events {
        if event.key == 0
            || !keys.insert(event.key)
            || !order.insert(event.source_order)
            || !is_beat(event.start_beat)
            || !is_beat(event.end_beat)
            || event.start_beat < previous
            || event.end_beat <= event.start_beat
            || !(3..=64).contains(&event.pfields.len())
            || event.pfields.iter().any(|value| !value.is_finite())
            || !score
                .instrument_numbers
                .iter()
                .any(|&id| f64::from(id) == event.pfields[0])
            || event.pfields[1] < 0.
            || event.pfields[2] <= 0.
        {
            return Err(bad("Invalid shared Score event"));
        }
        bytes.extend_from_slice(&event.key.to_le_bytes());
        bytes.extend_from_slice(&event.start_beat.to_le_bytes());
        bytes.extend_from_slice(&event.end_beat.to_le_bytes());
        bytes.push(event.pfields.len() as u8);
        for field in &event.pfields {
            bytes.extend_from_slice(&field.to_le_bytes());
        }
        if bytes.len() > limits.bytes {
            return Err(bad(
                "Shared Score candidate exceeds the negotiated byte budget",
            ));
        }
        previous = event.start_beat;
    }
    bytes.extend_from_slice(&0_u16.to_le_bytes()); // No scheduled automation.
    let body = (bytes.len() - 4) as u32;
    bytes[..4].copy_from_slice(&body.to_le_bytes());
    bytes.extend_from_slice(&0_u16.to_le_bytes()); // No Track keys.
    for event in &score.events {
        bytes.extend_from_slice(&0_u32.to_le_bytes());
        bytes.extend_from_slice(&event.source_order.to_le_bytes());
    }
    bytes.extend_from_slice(&0_u16.to_le_bytes()); // No readers.
    if bytes.len() > limits.bytes || bytes.len() > MAX_BYTES {
        return Err(bad(
            "Shared Score candidate exceeds the negotiated byte budget",
        ));
    }
    Ok(bytes)
}

pub(crate) fn validate_stock_tempo(tempo: &[TempoPoint]) -> Result<(), EngineError> {
    if !matches!(tempo.first(), Some(point) if point.beat == 0.)
        || tempo.len() > MAX_TEMPO
        || tempo.windows(2).any(|pair| pair[0].beat >= pair[1].beat)
        || tempo
            .iter()
            .any(|point| !is_beat(point.beat) || !point.bpm.is_finite() || point.bpm <= 0.)
    {
        return Err(EngineError::InvalidInput(
            "Invalid shared stock Score tempo map".into(),
        ));
    }
    Ok(())
}

/// The stock Csound Score owns events and completion. This candidate owns
/// only the native transport and installs no runtime events or bindings.
pub(crate) fn publish_stock(
    owner: Owner,
    revision: u64,
    end_beat: f64,
    tempo: &[TempoPoint],
    limits: Limits,
) -> Result<Vec<u8>, EngineError> {
    const OVERHEAD: usize = 58 + 8;
    let length = OVERHEAD + tempo.len() * 17;
    if length > limits.bytes || length > MAX_BYTES {
        return Err(EngineError::UnsupportedCapability(
            "Shared stock Score clock exceeds the negotiated byte limit",
        ));
    }
    let mut bytes = Vec::with_capacity(length);
    bytes.extend_from_slice(&((length - 8) as u32).to_le_bytes());
    owner_bytes(&mut bytes, owner);
    bytes.extend_from_slice(&revision.to_le_bytes());
    bytes.extend_from_slice(&0_u64.to_le_bytes()); // No previous revision.
    bytes.extend_from_slice(&end_beat.to_le_bytes());
    bytes.extend_from_slice(&0_f64.to_le_bytes()); // Csound owns its full Score tail.
    bytes.extend_from_slice(&(tempo.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes()); // No scheduled events.
    for point in tempo {
        bytes.extend_from_slice(&point.beat.to_le_bytes());
        bytes.extend_from_slice(&point.bpm.to_le_bytes());
        bytes.push(u8::from(point.curve == Curve::Linear));
    }
    bytes.extend_from_slice(&0_u16.to_le_bytes()); // No candidate automation.
    bytes.extend_from_slice(&0_u16.to_le_bytes()); // No Track keys.
    bytes.extend_from_slice(&0_u16.to_le_bytes()); // No readers.
    Ok(bytes)
}

pub(crate) fn publish_track(
    owner: Owner,
    revision: u64,
    score: &PreparedTrackScore,
    path: &str,
    limits: Limits,
) -> Result<Vec<u8>, EngineError> {
    let event = &score.event;
    let mut fields = event.pfields.clone();
    let path = std::path::Path::new(path);
    if !path.is_absolute() || fields.len() != 14 {
        return Err(EngineError::InvalidInput(
            "Invalid prepared Track reader binding".into(),
        ));
    }
    let path = path.as_os_str().as_encoded_bytes();
    if path.len() > usize::from(u8::MAX) - fields.len() || path.contains(&0) {
        return Err(EngineError::UnsupportedCapability(
            "Prepared recording path exceeds the wire limit",
        ));
    }
    if limits.tracks == 0
        || limits.readers == 0
        || limits.events == 0
        || limits.due == 0
        || limits.voices == 0
        || limits.terminal == 0
    {
        return Err(EngineError::UnsupportedCapability(
            "The engine cannot schedule a Track reader",
        ));
    }
    let invalid =
        || EngineError::InvalidInput("Invalid scheduled Track media timing or binding".into());
    let [tempo] = score.tempo.as_slice() else {
        return Err(invalid());
    };
    if tempo.beat != 0.
        || tempo.linear
        || !tempo.bpm.is_finite()
        || tempo.bpm <= 0.
        || !is_beat(score.start_beat)
        || !is_beat(score.end_beat)
        || score.end_beat <= score.start_beat
        || !(0. ..=60.).contains(&score.tail_seconds)
        || !is_beat(event.start_beat)
        || !is_beat(event.end_beat)
        || event.end_beat <= event.start_beat
        || event.start_beat >= score.end_beat
        || event.end_beat <= score.start_beat
        || event.key == 0
        || event.track_key == 0
        || event.rendered_start > event.entry_frame
        || event.entry_frame >= event.rendered_end
        || fields.iter().any(|value| !value.is_finite())
        || fields[0] <= 0.
        || fields[1] < 0.
        || fields[2] <= 0.
    {
        return Err(invalid());
    }
    fields[3] = path.len() as f64;
    fields.splice(12..12, path.iter().map(|&byte| f64::from(byte)));

    let mut bytes = vec![0; 4];
    owner_bytes(&mut bytes, owner);
    bytes.extend_from_slice(&revision.to_le_bytes());
    bytes.extend_from_slice(&0_u64.to_le_bytes()); // Fresh candidate.
    bytes.extend_from_slice(&score.end_beat.to_le_bytes());
    bytes.extend_from_slice(&score.tail_seconds.to_le_bytes());
    bytes.extend_from_slice(&1_u32.to_le_bytes()); // Tempo points.
    bytes.extend_from_slice(&1_u32.to_le_bytes()); // Score events.
    bytes.extend_from_slice(&tempo.beat.to_le_bytes());
    bytes.extend_from_slice(&tempo.bpm.to_le_bytes());
    bytes.push(0); // Constant tempo.
    bytes.extend_from_slice(&event.key.to_le_bytes());
    bytes.extend_from_slice(&event.start_beat.to_le_bytes());
    bytes.extend_from_slice(&event.end_beat.to_le_bytes());
    bytes.push(fields.len() as u8);
    for value in fields {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&0_u16.to_le_bytes()); // No automation.
    let body = (bytes.len() - 4) as u32;
    bytes[..4].copy_from_slice(&body.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes()); // One Track.
    bytes.extend_from_slice(&event.track_key.to_le_bytes());
    bytes.extend_from_slice(&event.track_key.to_le_bytes()); // Event owner.
    bytes.extend_from_slice(&event.source_order.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes()); // One reader.
    for value in [
        0, // Score, not a launcher Clip.
        event.key,
        1, // The only private media ID on this private owner.
        revision,
        event.rendered_start,
        event.rendered_end,
        event.entry_frame,
    ] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    if bytes.len() > limits.bytes {
        return Err(EngineError::UnsupportedCapability(
            "Prepared Track media exceeds the wire byte limit",
        ));
    }
    Ok(bytes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Readiness {
    Ready,
    NoEngine,
    IncompatibleRuntime,
    UnsupportedProgram,
    UnavailableDevice,
    ProfileMismatch,
    StaleOwner,
    HostFault,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResultCode {
    Reserved,
    Ready,
    Applied,
    Cancelled,
    Missed,
    Rejected,
    Stale,
    Expired,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Receipt {
    pub identity: u64,
    pub kind: u8,
    pub code: ResultCode,
    pub run: u64,
    pub revision: u64,
    pub reason: u8,
    pub effective: Option<(u64, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Limits {
    pub bytes: usize,
    pub events: usize,
    pub pending: usize,
    pub commands: usize,
    pub due: usize,
    pub wraps: usize,
    pub voices: usize,
    pub terminal: usize,
    pub generations: usize,
    pub tracks: usize,
    pub clips: usize,
    pub readers: usize,
    pub records: usize,
}

#[derive(Debug)]
pub(crate) struct Snapshot {
    pub readiness: Readiness,
    pub owner: Owner,
    pub accepted: u64,
    pub applied: u64,
    pub frame: u64,
    pub last_command: u64,
    pub run: u64,
    pub beat: f64,
    pub pass: u64,
    pub transport: ScheduledTransport,
    pub participating: bool,
    pub rate: f64,
    pub quantum: u32,
    pub limits: Limits,
    pub commands: Vec<Receipt>,
    pub overflow: bool,
    pub records: Vec<(u64, Receipt)>,
    pub track_keys: Vec<u32>,
    pub score_tracks_only: bool,
    pub score_readers: Option<Vec<(u64, u64)>>,
}

struct Reader<'a>(&'a [u8]);
type Parsed<T> = Result<T, EngineError>;

fn malformed() -> EngineError {
    EngineError::Protocol("malformed shared Score response")
}

fn expect(valid: bool) -> Parsed<()> {
    if valid { Ok(()) } else { Err(malformed()) }
}

fn is_beat(value: f64) -> bool {
    value.is_finite() && value >= 0.
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Parsed<[u8; N]> {
        let (head, tail) = self.0.split_first_chunk::<N>().ok_or_else(malformed)?;
        self.0 = tail;
        Ok(*head)
    }

    fn byte(&mut self) -> Parsed<u8> {
        Ok(u8::from_le_bytes(self.take()?))
    }
    fn u16(&mut self) -> Parsed<usize> {
        Ok(u16::from_le_bytes(self.take()?).into())
    }
    fn u32(&mut self) -> Parsed<u32> {
        Ok(u32::from_le_bytes(self.take()?))
    }
    fn u64(&mut self) -> Parsed<u64> {
        Ok(u64::from_le_bytes(self.take()?))
    }
    fn float(&mut self) -> Parsed<f64> {
        Ok(f64::from_le_bytes(self.take()?))
    }

    fn tag<T: Copy>(&mut self, tags: &[T]) -> Parsed<T> {
        tags.get(usize::from(self.byte()?))
            .copied()
            .ok_or_else(malformed)
    }

    fn flag(&mut self) -> Parsed<bool> {
        self.tag(&[false, true])
    }

    fn beat(&mut self) -> Parsed<f64> {
        let beat = self.float()?;
        expect(is_beat(beat))?;
        Ok(beat)
    }

    fn source(&mut self) -> Parsed<u8> {
        let kind = self.byte()?;
        let instance = self.u64()?;
        expect(kind <= 2 && (kind == 1) == (instance != 0))?;
        Ok(kind)
    }

    fn crossing(&mut self) -> Parsed<Option<u64>> {
        if self.flag()? {
            self.beat()?;
            self.u64()?;
            Ok(Some(self.u64()?))
        } else {
            Ok(None)
        }
    }

    fn count(&mut self, limit: usize) -> Parsed<usize> {
        let count = self.u16()?;
        expect(count <= limit)?;
        Ok(count)
    }

    fn done(&self) -> Parsed<()> {
        expect(self.0.is_empty())
    }

    fn receipt(&mut self) -> Parsed<Receipt> {
        let identity = self.u64()?;
        let kind = self.byte()?;
        use ResultCode::*;
        let code = self.tag(&[
            Reserved,
            Ready,
            Applied,
            Cancelled,
            Missed,
            Rejected,
            Stale,
            Expired,
            Unavailable,
        ])?;
        let run = self.u64()?;
        let revision = self.u64()?;
        let command = self.u64()?;
        let reason = self.byte()?;
        let crossing = self.crossing()?;
        let effective = if self.flag()? {
            Some((self.u64()?, self.u32()?))
        } else {
            None
        };
        expect(
            identity != 0
                && kind <= 12
                && reason <= 11
                && (code != Applied || effective.is_some())
                && (effective.is_none() || code == Applied || reason == 8)
                && (matches!(kind, 9 | 10) == (command != 0))
                && command != identity
                && (reason == 8
                    || crossing
                        .zip(effective)
                        .is_none_or(|(frame, (actual, _))| frame == actual)),
        )?;
        let mut members = HashSet::new();
        for _ in 0..self.count(MAX_TRACKS)? {
            let track = self.u32()?;
            expect(track != 0 && members.insert(track))?;
            self.source()?;
            self.beat()?;
        }
        Ok(Receipt {
            identity,
            kind,
            code,
            run,
            revision,
            reason,
            effective,
        })
    }
}

pub(crate) fn receipt(bytes: &[u8]) -> Parsed<Receipt> {
    let mut reader = Reader(bytes);
    let result = reader.receipt()?;
    if !reader.0.is_empty() {
        expect(result.kind == 0 && result.code == ResultCode::Rejected && result.reason == 6)?;
        expect(reader.byte()? <= 5)?;
        let track = reader.u32()?;
        expect(reader.u64()? == 0 || track != 0)?;
        expect(reader.u64()? != 0)?;
    }
    reader.done()?;
    Ok(result)
}

pub(crate) fn snapshot(bytes: &[u8], clip_phase: bool) -> Parsed<Snapshot> {
    let mut r = Reader(bytes);
    use Readiness::*;
    let readiness = r.tag(&[
        Ready,
        NoEngine,
        IncompatibleRuntime,
        UnsupportedProgram,
        UnavailableDevice,
        ProfileMismatch,
        StaleOwner,
        HostFault,
    ])?;
    let owner = Owner {
        session: r.u64()?,
        generation: r.u64()?,
    };
    let accepted = r.u64()?;
    let applied = r.u64()?;
    let last_command = r.u64()?;
    let frame = r.u64()?;
    let run = r.u64()?;
    let beat = r.beat()?;
    let pass = r.u64()?;
    use ScheduledTransport::*;
    let transport = r.tag(&[Parked, Playing, Paused, Draining, Completed])?;
    let participating = r.flag()?;
    let rate = r.float()?;
    let quantum = r.u32()?;
    let mut limit = |max| -> Parsed<usize> {
        let value = r.u32()? as usize;
        expect(value <= max)?;
        Ok(value)
    };
    let limits = Limits {
        bytes: limit(MAX_BYTES)?,
        events: limit(MAX_EVENTS)?,
        pending: limit(16)?,
        commands: limit(MAX_RECORDS)?,
        due: limit(64)?,
        wraps: limit(1)?,
        voices: limit(MAX_VOICES)?,
        terminal: limit(MAX_VOICES)?,
        generations: limit(2)?,
        tracks: limit(MAX_TRACKS)?,
        clips: limit(MAX_TRACKS)?,
        readers: limit(MAX_EVENTS)?,
        records: limit(MAX_RECORDS)?,
    };
    expect(
        accepted >= applied
            && (owner.session == 0 || owner.generation != 0)
            && rate.is_finite()
            && rate >= 0.
            && (!matches!(readiness, Ready | HostFault)
                || owner.generation != 0 && rate > 0. && quantum > 0),
    )?;

    let track_count = r.count(limits.tracks)?;
    let mut tracks = HashSet::new();
    let mut track_keys = Vec::with_capacity(track_count);
    let mut score_tracks_only = true;
    for _ in 0..track_count {
        let key = r.u32()?;
        expect(key != 0 && tracks.insert(key))?;
        track_keys.push(key);
        let source = r.source()?;
        score_tracks_only &= source == 0;
        if r.flag()? {
            score_tracks_only = false;
            expect(r.u64()? != 0)?;
            r.source()?;
            r.crossing()?;
        }
        if clip_phase && r.flag()? {
            let phase = r.float()?;
            let length = r.float()?;
            expect(
                readiness == Ready
                    && source == 1
                    && matches!(transport, Playing | Paused)
                    && length <= (1_u64 << 52) as f64
                    && phase >= 0.
                    && phase < length,
            )?;
        }
    }
    let mut commands = Vec::new();
    let mut command_ids = HashSet::new();
    for _ in 0..r.count(limits.commands)? {
        let result = r.receipt()?;
        expect(
            result.kind != 0
                && result.identity <= last_command
                && command_ids.insert(result.identity),
        )?;
        commands.push(result);
    }
    let overflow = r.flag()?;
    let mut records = Vec::new();
    let mut previous_id = 0;
    let mut previous_frame = None;
    for _ in 0..r.count(limits.records)? {
        let id = r.u64()?;
        let result = r.receipt()?;
        let effective = result.effective.ok_or_else(malformed)?;
        expect(id > previous_id && previous_frame.is_none_or(|prior| effective > prior))?;
        previous_id = id;
        previous_frame = Some(effective);
        let releases = r.u32()? as usize;
        expect(releases <= limits.voices && releases <= r.0.len() / 20)?;
        for _ in 0..releases {
            r.u32()?;
            expect(r.u64()? != 0)?;
            expect(r.u64()? != 0)?;
        }
        let loop_code = r.byte()?;
        expect(loop_code <= 2 && (loop_code != 0) == (result.kind == 5))?;
        if loop_code == 1 {
            let start = r.beat()?;
            expect(r.beat()? > start)?;
        }
        records.push((id, result));
    }
    let mut score_readers = None;
    if !r.0.is_empty() {
        expect(readiness == Ready && r.u64()? <= last_command)?;
        retention(&mut r, limits.voices + limits.tracks * 3, false)?;
        if !r.0.is_empty() {
            score_readers = Some(retention(&mut r, 4 * MAX_EVENTS + MAX_VOICES, true)?);
        }
    }
    r.done()?;
    Ok(Snapshot {
        readiness,
        owner,
        accepted,
        applied,
        frame,
        last_command,
        run,
        beat,
        pass,
        transport,
        participating,
        rate,
        quantum,
        limits,
        commands,
        overflow,
        records,
        track_keys,
        score_tracks_only,
        score_readers,
    })
}

fn retention(r: &mut Reader<'_>, limit: usize, require_revision: bool) -> Parsed<Vec<(u64, u64)>> {
    let count = r.count(limit)?;
    expect(count <= r.0.len() / 16)?;
    let mut previous = (0, 0);
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let entry = (r.u64()?, r.u64()?);
        expect(entry.0 != 0 && (!require_revision || entry.1 != 0) && entry > previous)?;
        previous = entry;
        entries.push(entry);
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!(
        "../../../../../../native/blue-engine/tests/fixtures/shared-playback-wire.tsv"
    );

    fn hex_bytes(hex: &str) -> Vec<u8> {
        hex.as_bytes()
            .chunks_exact(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }

    #[test]
    fn scoped_play_and_reads_match_shared_request_fixture() {
        use crate::engine::protocol::{Request, request};
        let fixture = |name| {
            FIXTURE
                .lines()
                .find_map(|row| {
                    let [label, kind, valid, hex] =
                        row.split('\t').collect::<Vec<_>>().try_into().ok()?;
                    (label == name && kind == "request" && valid == "1").then(|| hex_bytes(hex))
                })
                .unwrap()
        };
        let owner = Owner {
            session: 0x0020_0000_0000_0001,
            generation: 0xfedc_ba98_7654_3210,
        };
        assert_eq!(
            request(Request::SharedRead, &read(Owner::default(), 0)).unwrap(),
            fixture("read-current")
        );
        assert_eq!(
            request(Request::SharedRead, &read(owner, 0xf000_0000_0000_0001)).unwrap(),
            fixture("read-after")
        );
        let play = control(
            owner,
            u64::MAX - 1,
            0x0020_0000_0000_0007,
            0,
            Control::Play {
                start: 0.,
                end: Some(8.),
            },
        );
        assert_eq!(
            request(Request::SharedControl, &play).unwrap(),
            fixture("resume-parked")
        );
    }

    #[test]
    fn shared_fixture_accepts_exact_receipts_and_snapshots() {
        for row in FIXTURE.lines().filter(|line| !line.starts_with('#')) {
            let fields = row.split('\t').collect::<Vec<_>>();
            let [label, kind, valid, hex] = &fields[..] else {
                panic!("{row}");
            };
            if *kind != "snapshot" && *kind != "result" {
                continue;
            }
            let bytes = hex_bytes(hex);
            let parsed = if *kind == "snapshot" {
                snapshot(&bytes, *label == "snapshot-clip-phase").map(|_| ())
            } else {
                receipt(&bytes).map(|_| ())
            };
            assert_eq!(parsed.is_ok(), *valid == "1", "{label}: {parsed:?}");
        }
    }
}
