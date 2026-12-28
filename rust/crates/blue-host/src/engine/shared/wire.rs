//! Protocol v2 scheduled shared Score subset. Based on the in-tree MIT
//! RuntimeScoreProtocol.cpp, runtime-score-shared-protocol.ts and shared-playback-wire.tsv.
use super::{
    ScheduledTransport,
    clips::{
        ClipAction, ClipCrossing, ClipMember, ClipPending, ClipReceipt, ClipSource, ClipTrackState,
    },
};
use crate::engine::EngineError;
use blue_data::{
    project::{PreparedClipScore, PreparedTrackEvent, PreparedTrackScore, ScheduledScore},
    time::{Curve, TempoPoint},
};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::PathBuf,
};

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

pub(crate) fn clip_read(owner: Owner, after: u64) -> Vec<u8> {
    let mut bytes = read(owner, after);
    if owner != Owner::default() {
        bytes.push(1);
    }
    bytes
}

pub(crate) fn clip_control(
    owner: Owner,
    command: u64,
    revision: u64,
    run: u64,
    action: &ClipAction,
    pending: &[u64],
) -> Vec<u8> {
    let mut bytes = Vec::new();
    owner_bytes(&mut bytes, owner);
    for field in [command, revision, run] {
        bytes.extend_from_slice(&field.to_le_bytes());
    }
    bytes.push(action.kind());
    match action {
        ClipAction::Reserve(launches, grid, ready) => {
            bytes.push(*grid as u8);
            bytes.push((u8::from(*ready) << 1) | (u8::from(!pending.is_empty()) << 2));
            bytes.extend_from_slice(&(launches.len() as u16).to_le_bytes());
            for launch in launches {
                bytes.extend_from_slice(&launch.track_key.to_le_bytes());
                let (kind, instance) = launch.source.wire();
                bytes.push(kind);
                bytes.extend_from_slice(&instance.to_le_bytes());
                bytes.push(launch.entry as u8);
            }
        }
        ClipAction::Ready(ticket) | ClipAction::Cancel(ticket, _) => {
            bytes.extend_from_slice(&ticket.id.to_le_bytes());
            if let ClipAction::Cancel(_, track) = action {
                bytes.extend_from_slice(&u16::from(track.is_some()).to_le_bytes());
                if let Some(track) = track {
                    bytes.extend_from_slice(&track.to_le_bytes());
                }
            }
        }
        ClipAction::StopClip { track, instance } => {
            bytes.extend_from_slice(&track.to_le_bytes());
            bytes.extend_from_slice(&instance.to_le_bytes());
        }
        ClipAction::StopAll(grid) => bytes.push(*grid as u8),
        ClipAction::StartScore { start, end } => {
            bytes.extend_from_slice(&start.to_le_bytes());
            bytes.push(u8::from(end.is_some()));
            if let Some(end) = end {
                bytes.extend_from_slice(&end.to_le_bytes());
            }
        }
        ClipAction::Seek(beat) => bytes.extend_from_slice(&beat.to_le_bytes()),
        ClipAction::SetLoop(range) => {
            bytes.push(u8::from(range.is_some()));
            if let Some((start, end)) = range {
                bytes.extend_from_slice(&start.to_le_bytes());
                bytes.extend_from_slice(&end.to_le_bytes());
            }
        }
        ClipAction::PlayScore
        | ClipAction::JoinScore
        | ClipAction::Pause(_)
        | ClipAction::Resume(_)
        | ClipAction::Park(_)
        | ClipAction::Stop => {}
    }
    for id in pending {
        bytes.extend_from_slice(&id.to_le_bytes());
    }
    bytes
}

pub(crate) fn publish_clips(
    owner: Owner,
    revision: u64,
    score: &PreparedClipScore,
    loop_range: Option<(f64, f64)>,
    limits: Limits,
) -> Result<Vec<u8>, EngineError> {
    publish_clips_revision(owner, revision, 0, score, loop_range, limits)
}

pub(crate) fn publish_clips_revision(
    owner: Owner,
    revision: u64,
    expected_applied: u64,
    score: &PreparedClipScore,
    loop_range: Option<(f64, f64)>,
    limits: Limits,
) -> Result<Vec<u8>, EngineError> {
    encode_clips(
        owner,
        revision,
        expected_applied,
        score,
        loop_range,
        limits,
        (&BTreeMap::new(), 0),
    )
}

/// In a mixed pass the authored instrument precedes the generated readers.
/// Check both declarations, including uniqueness, against the compiled graph.
pub(crate) fn audio_targets_match(
    score: &PreparedClipScore,
    readers: usize,
    orchestra: &str,
) -> bool {
    let mixed = readers < score.clips.len();
    if score.tracks.len() > MAX_TRACKS
        || score
            .tracks
            .iter()
            .copied()
            .ne(1..=score.tracks.len() as u32)
    {
        return false;
    }
    let targets = score
        .tracks
        .iter()
        .map(|key| (key + u32::from(mixed)).to_string())
        .collect::<Vec<_>>()
        .join(" ");
    let prefix = if mixed { "1 " } else { "" };
    let matches = |marker: &str, expected: &str| {
        orchestra
            .lines()
            .filter_map(|line| line.strip_prefix(marker))
            .eq([expected])
    };
    matches(";@blue-clip-targets ", &format!("{prefix}{targets}"))
        && matches(";@blue-shared-prepared-readers ", &targets)
}

/// Native peakVoiceRecords retains each event for two extra control
/// periods. Bound every event separately, then charge only the densest
/// cell on each Track. Use the higher count at floating-point boundaries.
/// A valid looping cell covers at least one control period.
fn check_audio_capacity(
    score: &PreparedClipScore,
    limits: Limits,
    rate: u32,
    quantum: u32,
) -> Result<(), EngineError> {
    let [tempo] = score.tempo.as_slice() else {
        return Err(EngineError::InvalidInput(
            "Missing audio launch tempo".into(),
        ));
    };
    let frames = f64::from(rate) * 60. / tempo.bpm;
    if quantum == 0 || !frames.is_finite() || frames <= 0. {
        return Err(EngineError::InvalidInput(
            "Invalid audio launch clock".into(),
        ));
    }
    let mut costs = BTreeMap::<u32, (usize, usize)>::new();
    for bin in &score.clips {
        let period = bin.length_beats * frames;
        let voices = bin
            .events
            .iter()
            .map(|event| {
                if !bin.looping {
                    return 1;
                }
                let retained =
                    (event.end_beat - event.start_beat) * frames + 2. * f64::from(quantum);
                let margin = 16. * f64::EPSILON * period;
                if retained + margin < period {
                    1
                } else if retained + margin < 2. * period {
                    2
                } else {
                    3
                }
            })
            .sum::<usize>();
        let cost = costs.entry(bin.track_key).or_default();
        cost.0 = cost.0.max(bin.events.len());
        cost.1 = cost.1.max(voices);
    }
    if costs.values().map(|c| c.0).sum::<usize>() > limits.due
        || costs.values().map(|c| c.1).sum::<usize>() > limits.voices
    {
        return Err(EngineError::UnsupportedCapability(
            "The audio scene exceeds the engine’s simultaneous event or retained voice capacity",
        ));
    }
    Ok(())
}

pub(crate) fn publish_audio_clip(
    owner: Owner,
    revision: u64,
    score: &PreparedClipScore,
    limits: Limits,
    quantum: u32,
    readers: &[PreparedTrackEvent],
    paths: &BTreeMap<u64, PathBuf>,
) -> Result<Vec<u8>, EngineError> {
    publish_audio_revision(
        owner,
        AudioRevision {
            revision,
            expected_applied: 0,
            media: revision,
        },
        score,
        limits,
        quantum,
        readers,
        paths,
    )
}

pub(crate) struct AudioRevision {
    pub revision: u64,
    pub expected_applied: u64,
    pub media: u64,
}

pub(crate) fn publish_audio_revision(
    owner: Owner,
    generation: AudioRevision,
    score: &PreparedClipScore,
    limits: Limits,
    quantum: u32,
    readers: &[PreparedTrackEvent],
    paths: &BTreeMap<u64, PathBuf>,
) -> Result<Vec<u8>, EngineError> {
    let invalid = || EngineError::InvalidInput("Invalid compiled launcher graph".into());
    if readers.len() > limits.readers {
        return Err(EngineError::UnsupportedCapability(
            "The engine has too few shared audio reader slots",
        ));
    }
    if readers.is_empty()
        || readers.len() > score.clips.len()
        || paths.len() != readers.len()
        || !score.events.is_empty()
        || !audio_targets_match(score, readers.len(), &score.startup.csd_text)
    {
        return Err(invalid());
    }
    let mixed = readers.len() < score.clips.len();
    check_audio_capacity(score, limits, readers[0].sample_rate, quantum)?;
    let mut bindings = readers.iter();
    let mut audio = BTreeMap::new();
    for bin in &score.clips {
        // Only an all-numeric instrument cell may omit a reader binding.
        // A missing path or binding cannot turn a reader into a synth note.
        if mixed
            && bin.events.iter().all(|event| {
                event
                    .pfields
                    .first()
                    .is_some_and(|p1| (1.0..2.0).contains(p1))
            })
        {
            continue;
        }
        let binding = bindings.next().ok_or_else(invalid)?;
        let path = paths.get(&binding.media_id).ok_or_else(invalid)?;
        let [event] = bin.events.as_slice() else {
            return Err(invalid());
        };
        if event.start_beat != 0.
            || event.end_beat != bin.length_beats
            || binding.track_key != bin.track_key
            || binding.key != event.key
            || binding.start_beat != 0.
            || binding.end_beat != event.end_beat
            || binding.media_id == 0
            || binding.media_id != bin.instance_id
            || binding.source_order != event.source_order
            || binding.entry_frame != 0
            || binding.rendered_start != 0
            || binding.rendered_end == 0
            || binding.pfields != event.pfields
            || binding.pfields.len() != 14
            || binding.pfields[0] != f64::from(bin.track_key) + f64::from(u32::from(mixed))
            || binding.pfields[11] != 0.
            || !path.is_absolute()
        {
            return Err(invalid());
        }
        let mut fields = binding.pfields.clone();
        bind_recording_path(&mut fields, path)?;
        if audio.insert(bin.instance_id, (binding, fields)).is_some() {
            return Err(invalid());
        }
    }
    if bindings.next().is_some() {
        return Err(invalid());
    }
    encode_clips(
        owner,
        generation.revision,
        generation.expected_applied,
        score,
        None,
        limits,
        (&audio, generation.media),
    )
}

type ReaderBindings<'a> = BTreeMap<u64, (&'a PreparedTrackEvent, Vec<f64>)>;

fn encode_clips(
    owner: Owner,
    revision: u64,
    expected_applied: u64,
    score: &PreparedClipScore,
    loop_range: Option<(f64, f64)>,
    limits: Limits,
    (audio, media_revision): (&ReaderBindings<'_>, u64),
) -> Result<Vec<u8>, EngineError> {
    let invalid = || EngineError::InvalidInput("Invalid compiled launcher graph".into());
    let allow_empty_clips = expected_applied > 0;
    let tracks: HashSet<_> = score.tracks.iter().copied().collect();
    if revision == 0
        || revision <= expected_applied
        || owner.session == 0
        || owner.generation == 0
        || tracks.len() != score.tracks.len()
        || tracks.contains(&0)
        || (expected_applied == 0 && tracks.is_empty() != score.clips.is_empty())
        || (tracks.is_empty()
            && (score.events.is_empty()
                || !score.grid.is_empty()
                || score.end_beat <= score.start_beat))
        || score.score_track_keys.len() != score.events.len()
        || score
            .score_track_keys
            .iter()
            .any(|key| *key != 0 && !tracks.contains(key))
        || !is_beat(score.start_beat)
        || !is_beat(score.end_beat)
        || score.end_beat < score.start_beat
        || loop_range.is_some_and(|(start, end)| {
            score.events.is_empty()
                || !is_beat(start)
                || !is_beat(end)
                || start >= end
                || end > score.end_beat
        })
        || !(0. ..=60.).contains(&score.tail_seconds)
    {
        return Err(invalid());
    }
    let [tempo] = score.tempo.as_slice() else {
        return Err(invalid());
    };
    if tempo.beat != 0. || tempo.linear || !tempo.bpm.is_finite() || tempo.bpm <= 0. {
        return Err(invalid());
    }
    let event_count = score.events.len().saturating_add(
        score
            .clips
            .iter()
            .map(|clip| clip.events.len())
            .sum::<usize>(),
    );
    if event_count > MAX_EVENTS || event_count > limits.events {
        return Err(EngineError::UnsupportedCapability(
            "The compiled launcher exceeds negotiated engine event limits",
        ));
    }
    if score.clips.len() > limits.clips {
        return Err(EngineError::UnsupportedCapability(
            "The compiled launcher exceeds negotiated engine clip limits",
        ));
    }
    if tracks.len() > limits.tracks
        || limits.commands == 0
        || limits.records == 0
        || limits.pending == 0
    {
        return Err(EngineError::UnsupportedCapability(
            "The compiled launcher exceeds negotiated engine limits",
        ));
    }

    let mut bytes = vec![0; 4];
    owner_bytes(&mut bytes, owner);
    bytes.extend_from_slice(&revision.to_le_bytes());
    bytes.extend_from_slice(&expected_applied.to_le_bytes());
    bytes.extend_from_slice(&score.end_beat.to_le_bytes());
    bytes.extend_from_slice(&score.tail_seconds.to_le_bytes());
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    bytes.extend_from_slice(&(score.events.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&tempo.beat.to_le_bytes());
    bytes.extend_from_slice(&tempo.bpm.to_le_bytes());
    bytes.push(0);
    let mut keys = HashSet::new();
    let mut order = HashSet::new();
    let mut prior = -1.;
    for event in &score.events {
        if event.pfields.len() > 64
            || !keys.insert(event.key)
            || !order.insert(event.source_order)
            || event.start_beat < prior
        {
            return Err(invalid());
        }
        append_clip_event(
            &mut bytes,
            event.key,
            event.start_beat,
            event.end_beat,
            &event.pfields,
        )?;
        prior = event.start_beat;
    }
    // Candidate automation is evaluated in project beats. Only a sealed
    // compiled strip can contribute here. Send writers have separate ports.
    let saved_level = score.saved_subchannel_level();
    if let Some(level) = saved_level {
        if tracks.is_empty() {
            return Err(invalid());
        }
        use crate::engine::protocol;
        let lane = level.automation.as_ref().ok_or_else(invalid)?;
        let curve = crate::engine::Curve::projected(lane, &level.resolution);
        protocol::validate_curve(&level.channel, &curve).map_err(EngineError::InvalidInput)?;
        if curve.points.len() > protocol::MAX_POINTS
            || curve.points.windows(2).any(|pair| pair[0].0 >= pair[1].0)
        {
            return Err(invalid());
        }
        bytes.extend(protocol::automations(&[(&level.channel, &curve)]));
    } else {
        bytes.extend_from_slice(&0_u16.to_le_bytes());
    }
    let has_grid = !score.grid.is_empty();
    let flags = u8::from(loop_range.is_some())
        | if saved_level.is_some() { 128 } else { 0 }
        | if tracks.is_empty() { 0 } else { 16 | 64 }
        | if has_grid { 32 } else { 0 };
    if flags != 0 {
        bytes.push(flags);
    }
    if let Some((start, end)) = loop_range {
        bytes.extend_from_slice(&start.to_le_bytes());
        bytes.extend_from_slice(&end.to_le_bytes());
    }
    if !tracks.is_empty() {
        bytes.push(0); // Default entry from start.
        bytes.extend_from_slice(&(score.clips.len() as u16).to_le_bytes());
        let mut identities = HashSet::new();
        for clip in &score.clips {
            if clip.instance_id == 0
                || !identities.insert(clip.instance_id)
                || !tracks.contains(&clip.track_key)
                || !(0. ..=65_536.).contains(&clip.length_beats)
                || clip.length_beats == 0.
                || (!allow_empty_clips && clip.events.is_empty())
            {
                return Err(invalid());
            }
            bytes.extend_from_slice(&clip.instance_id.to_le_bytes());
            bytes.extend_from_slice(&clip.length_beats.to_le_bytes());
            let reader = audio.get(&clip.instance_id);
            // RuntimeScoreClip has independent loop and audio reader bits.
            bytes.push(u8::from(clip.looping) | (u8::from(reader.is_some()) << 1));
            bytes.extend_from_slice(&clip.track_key.to_le_bytes());
            if has_grid {
                bytes.extend_from_slice(&0_u64.to_le_bytes()); // No deprecated staged stop.
            }
            bytes.extend_from_slice(&(clip.events.len() as u32).to_le_bytes());
            keys.clear();
            prior = -1.;
            for event in &clip.events {
                if !keys.insert(event.key)
                    || event.start_beat < prior
                    || event.end_beat > clip.length_beats
                {
                    return Err(invalid());
                }
                if reader.is_none() && event.pfields.len() > 64 {
                    return Err(invalid());
                }
                append_clip_event(
                    &mut bytes,
                    event.key,
                    event.start_beat,
                    event.end_beat,
                    reader.map_or(&event.pfields, |(_, fields)| fields),
                )?;
                prior = event.start_beat;
            }
        }
        if has_grid {
            if score.grid.len() > MAX_TEMPO || score.grid[0].0 != 0. {
                return Err(invalid());
            }
            bytes.extend_from_slice(&(score.grid.len() as u16).to_le_bytes());
            prior = -1.;
            for &(beat, interval) in &score.grid {
                if !is_beat(beat) || beat <= prior || !interval.is_finite() || interval <= 0. {
                    return Err(invalid());
                }
                bytes.extend_from_slice(&beat.to_le_bytes());
                bytes.extend_from_slice(&interval.to_le_bytes());
                prior = beat;
            }
        }
    }
    let len = (bytes.len() - 4) as u32;
    bytes[..4].copy_from_slice(&len.to_le_bytes());
    bytes.extend_from_slice(&(score.tracks.len() as u16).to_le_bytes());
    for key in &score.tracks {
        bytes.extend_from_slice(&key.to_le_bytes());
    }
    for (event, track) in score.events.iter().zip(&score.score_track_keys) {
        bytes.extend_from_slice(&track.to_le_bytes());
        bytes.extend_from_slice(&event.source_order.to_le_bytes());
    }
    bytes.extend_from_slice(
        &u16::try_from(audio.len())
            .map_err(|_| invalid())?
            .to_le_bytes(),
    );
    for (&instance_id, (event, _)) in audio {
        for value in [
            instance_id,
            event.key,
            event.media_id,
            media_revision,
            event.rendered_start,
            event.rendered_end,
            event.entry_frame,
        ] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    if bytes.len() > limits.bytes || bytes.len() > MAX_BYTES {
        return Err(EngineError::UnsupportedCapability(
            "The compiled launcher exceeds the wire byte budget",
        ));
    }
    Ok(bytes)
}

fn bind_recording_path(fields: &mut Vec<f64>, path: &std::path::Path) -> Result<(), EngineError> {
    let path = path
        .to_str()
        .ok_or(EngineError::UnsupportedCapability(
            "The private Track recording path is not Unicode",
        ))?
        .as_bytes();
    if path.len() > usize::from(u8::MAX) - fields.len() || path.contains(&0) {
        return Err(EngineError::UnsupportedCapability(
            "Prepared recording path exceeds the wire limit",
        ));
    }
    fields[3] = path.len() as f64;
    fields.splice(12..12, path.iter().map(|&byte| f64::from(byte)));

    Ok(())
}

fn append_clip_event(
    bytes: &mut Vec<u8>,
    key: u64,
    start: f64,
    end: f64,
    fields: &[f64],
) -> Result<(), EngineError> {
    if key == 0
        || !is_beat(start)
        || !is_beat(end)
        || end <= start
        || !(3..=usize::from(u8::MAX)).contains(&fields.len())
        || fields.iter().any(|value| !value.is_finite())
        || fields[0] <= 0.
        || fields[1] < 0.
        || fields[2] <= 0.
    {
        return Err(EngineError::InvalidInput(
            "Invalid compiled launcher event".into(),
        ));
    }
    bytes.extend_from_slice(&key.to_le_bytes());
    bytes.extend_from_slice(&start.to_le_bytes());
    bytes.extend_from_slice(&end.to_le_bytes());
    bytes.push(fields.len() as u8);
    for field in fields {
        bytes.extend_from_slice(&field.to_le_bytes());
    }
    Ok(())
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

pub(crate) struct TrackPublication {
    pub bytes: Vec<u8>,
    pub tracks: Vec<u32>,
    pub readers: Vec<(u64, u64)>,
}

pub(crate) fn publish_track(
    owner: Owner,
    revision: u64,
    score: &PreparedTrackScore,
    paths: &BTreeMap<u64, PathBuf>,
    limits: Limits,
) -> Result<TrackPublication, EngineError> {
    let invalid =
        || EngineError::InvalidInput("Invalid scheduled Track media timing or binding".into());
    let [tempo] = score.tempo.as_slice() else {
        return Err(invalid());
    };
    if owner.session == 0
        || owner.generation == 0
        || revision == 0
        || score.events.is_empty()
        || tempo.beat != 0.
        || tempo.linear
        || !tempo.bpm.is_finite()
        || tempo.bpm <= 0.
        || !is_beat(score.start_beat)
        || !is_beat(score.end_beat)
        || score.end_beat <= score.start_beat
        || !(0. ..=60.).contains(&score.tail_seconds)
    {
        return Err(invalid());
    }

    let tracks: BTreeSet<_> = score.events.iter().map(|event| event.track_key).collect();
    if score.events.len() > limits.events.min(limits.readers).min(MAX_EVENTS)
        || tracks.len() > limits.tracks.min(MAX_TRACKS)
        || limits.due == 0
        || limits.voices == 0
        || limits.terminal == 0
    {
        return Err(EngineError::UnsupportedCapability(
            "Prepared Track Score exceeds the engine’s reader or event limits",
        ));
    }
    let tracks: Vec<_> = tracks.into_iter().collect();
    let mut bytes = vec![0; 4];
    owner_bytes(&mut bytes, owner);
    bytes.extend_from_slice(&revision.to_le_bytes());
    bytes.extend_from_slice(&0_u64.to_le_bytes()); // Fresh candidate.
    bytes.extend_from_slice(&score.end_beat.to_le_bytes());
    bytes.extend_from_slice(&score.tail_seconds.to_le_bytes());
    bytes.extend_from_slice(&1_u32.to_le_bytes()); // Tempo points.
    bytes.extend_from_slice(&(score.events.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&tempo.beat.to_le_bytes());
    bytes.extend_from_slice(&tempo.bpm.to_le_bytes());
    bytes.push(0); // Constant preparation tempo.

    let max_bytes = limits.bytes.min(MAX_BYTES);
    let exceeds_bytes =
        || EngineError::UnsupportedCapability("Prepared Track media exceeds the wire byte limit");
    let mut previous = -1.;
    let mut keys = HashSet::new();
    let mut order = HashSet::new();
    let mut readers = BTreeSet::new();
    for event in &score.events {
        let mut fields = event.pfields.clone();
        if fields.len() != 14
            || !is_beat(event.start_beat)
            || !is_beat(event.end_beat)
            || event.start_beat < previous
            || event.end_beat <= event.start_beat
            || event.start_beat >= score.end_beat
            || event.end_beat <= score.start_beat
            || event.key == 0
            || !keys.insert(event.key)
            || !order.insert(event.source_order)
            || event.track_key == 0
            || event.media_id == 0
            || event.rendered_start > event.entry_frame
            || event.entry_frame >= event.rendered_end
            || fields.iter().any(|value| !value.is_finite())
            || fields[0] <= 0.
            || fields[1] < 0.
            || fields[2] <= 0.
        {
            return Err(invalid());
        }
        let path = paths
            .get(&event.media_id)
            .filter(|path| path.is_absolute())
            .ok_or_else(invalid)?;
        bind_recording_path(&mut fields, path)?;
        bytes.extend_from_slice(&event.key.to_le_bytes());
        bytes.extend_from_slice(&event.start_beat.to_le_bytes());
        bytes.extend_from_slice(&event.end_beat.to_le_bytes());
        bytes.push(fields.len() as u8);
        for value in fields {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        if bytes.len() > max_bytes {
            return Err(exceeds_bytes());
        }
        readers.insert((event.media_id, revision));
        previous = event.start_beat;
    }

    bytes.extend_from_slice(&0_u16.to_le_bytes()); // No automation.
    let body = (bytes.len() - 4) as u32;
    bytes[..4].copy_from_slice(&body.to_le_bytes());
    bytes.extend_from_slice(&(tracks.len() as u16).to_le_bytes());
    for track in &tracks {
        bytes.extend_from_slice(&track.to_le_bytes());
    }
    for event in &score.events {
        bytes.extend_from_slice(&event.track_key.to_le_bytes());
        bytes.extend_from_slice(&event.source_order.to_le_bytes());
    }
    // Two events may share a prepared recording but dispatch independent
    // readers, each with its own cursor, entry frame and stop boundary.
    bytes.extend_from_slice(&(score.events.len() as u16).to_le_bytes());
    for event in &score.events {
        for value in [
            0, // Score, not a launcher Clip.
            event.key,
            event.media_id,
            revision,
            event.rendered_start,
            event.rendered_end,
            event.entry_frame,
        ] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    if bytes.len() > max_bytes {
        return Err(exceeds_bytes());
    }
    Ok(TrackPublication {
        bytes,
        tracks,
        readers: readers.into_iter().collect(),
    })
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

pub(crate) use super::clips::ClipResultCode as ResultCode;

#[derive(Debug)]
pub(crate) struct ClipDetails {
    pub proof: Receipt,
    pub crossing: Option<ClipCrossing>,
    pub target: Option<u64>,
    pub members: Vec<ClipMember>,
    pub loop_range: Option<(f64, f64)>,
}

impl ClipDetails {
    pub(crate) fn view(self) -> ClipReceipt {
        ClipReceipt {
            command_id: self.proof.identity,
            code: self.proof.code,
            reason_code: self.proof.reason,
            frame_order: self.proof.effective,
            crossing: self.crossing,
            run_token: self.proof.run,
            members: self.members,
            target_command: self.target,
        }
    }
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
    pub clip_tracks: Vec<ClipTrackState>,
    pub clip_retirement: Option<u64>,
    pub retained_clips: Vec<u64>,
    pub clip_commands: Vec<ClipDetails>,
    pub clip_records: Vec<(u64, ClipDetails, u32)>,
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

    fn source(&mut self) -> Parsed<ClipSource> {
        match (self.byte()?, self.u64()?) {
            (0, 0) => Ok(ClipSource::Score),
            (1, instance) if instance != 0 => Ok(ClipSource::Clip(instance)),
            (2, 0) => Ok(ClipSource::Stopped),
            _ => Err(malformed()),
        }
    }

    fn crossing(&mut self) -> Parsed<Option<ClipCrossing>> {
        if self.flag()? {
            Ok(Some(ClipCrossing {
                beat: self.beat()?,
                pass: self.u64()?,
                frame: self.u64()?,
            }))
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

    fn receipt(&mut self) -> Parsed<ClipDetails> {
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
                        .is_none_or(|(position, (actual, _))| position.frame == actual)),
        )?;
        let mut tracks = HashSet::new();
        let mut members = Vec::new();
        for _ in 0..self.count(MAX_TRACKS)? {
            let track_key = self.u32()?;
            expect(track_key != 0 && tracks.insert(track_key))?;
            members.push(ClipMember {
                track_key,
                source: self.source()?,
                entry_beat: self.beat()?,
            });
        }
        Ok(ClipDetails {
            proof: Receipt {
                identity,
                kind,
                code,
                run,
                revision,
                reason,
                effective,
            },
            crossing,
            target: (command != 0).then_some(command),
            members,
            loop_range: None,
        })
    }
}

pub(crate) fn receipt(bytes: &[u8]) -> Parsed<Receipt> {
    Ok(clip_receipt(bytes)?.proof)
}

pub(crate) fn clip_receipt(bytes: &[u8]) -> Parsed<ClipDetails> {
    let mut reader = Reader(bytes);
    let result = reader.receipt()?;
    let header = result.proof;
    if !reader.0.is_empty() {
        expect(header.kind == 0 && header.code == ResultCode::Rejected && header.reason == 6)?;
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
    let mut clip_tracks = Vec::new();
    for _ in 0..track_count {
        let key = r.u32()?;
        expect(key != 0 && tracks.insert(key))?;
        track_keys.push(key);
        let source = r.source()?;
        let pending = if r.flag()? {
            let command_id = r.u64()?;
            expect(command_id != 0 && command_id <= last_command)?;
            Some(ClipPending {
                command_id,
                source: r.source()?,
                crossing: r.crossing()?,
            })
        } else {
            None
        };
        score_tracks_only &= source == ClipSource::Score && pending.is_none();
        if clip_phase {
            let phase_frames = if r.flag()? {
                let phase = r.float()?;
                let length = r.float()?;
                expect(
                    readiness == Ready
                        && matches!(source, ClipSource::Clip(_))
                        && matches!(transport, Playing | Paused)
                        && length <= (1_u64 << 52) as f64
                        && phase >= 0.
                        && phase < length,
                )?;
                Some((phase, length))
            } else {
                None
            };
            clip_tracks.push(ClipTrackState {
                track_key: key,
                source,
                pending,
                phase_frames,
            });
        }
    }
    let mut commands = Vec::new();
    let mut command_ids = HashSet::new();
    let mut clip_commands = Vec::new();
    for _ in 0..r.count(limits.commands)? {
        let details = r.receipt()?;
        let result = details.proof;
        expect(
            result.kind != 0
                && result.identity <= last_command
                && command_ids.insert(result.identity),
        )?;
        commands.push(result);
        if clip_phase {
            clip_commands.push(details);
        }
    }
    let overflow = r.flag()?;
    let mut records = Vec::new();
    let mut previous_id = 0;
    let mut clip_records = Vec::new();
    let mut previous_frame = None;
    for _ in 0..r.count(limits.records)? {
        let id = r.u64()?;
        let mut details = r.receipt()?;
        let result = details.proof;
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
            let end = r.beat()?;
            expect(end > start)?;
            details.loop_range = Some((start, end));
        }
        records.push((id, result));
        if clip_phase {
            clip_records.push((id, details, releases as u32));
        }
    }
    let mut score_readers = None;
    let mut clip_retirement = None;
    let mut retained_clips = Vec::new();
    if !r.0.is_empty() {
        let retirement = r.u64()?;
        expect(readiness == Ready && retirement <= last_command)?;
        if clip_phase {
            clip_retirement = Some(retirement);
        }
        let retained = retention(&mut r, limits.voices + limits.tracks * 3, false)?;
        retained_clips = retained.into_iter().map(|(id, _)| id).collect();
        retained_clips.dedup();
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
        clip_tracks,
        clip_retirement,
        retained_clips,
        clip_commands,
        clip_records,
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

    #[cfg(unix)]
    fn audio_limits(count: usize) -> Limits {
        Limits {
            bytes: MAX_BYTES,
            events: count,
            pending: 4,
            commands: 8,
            due: 16,
            wraps: 8,
            voices: 128,
            terminal: 32,
            generations: 1,
            tracks: count,
            clips: count,
            readers: count,
            records: MAX_RECORDS,
        }
    }

    #[test]
    #[cfg(unix)]
    fn audio_scene_requires_each_distinct_reader_in_the_same_publication() {
        let mut doc = blue_data::project::ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../tests/fixtures/audio-scene.blue"),
                "scene.blue",
                "wire"
            )
            .ok
        );
        let (score, mut track) = doc
            .prepare_audio_bin(false, &mut |_| {
                Ok(blue_data::project::HostReply::Audio {
                    path: "/source.wav".into(),
                    channels: 2,
                    sample_rate: 48000,
                    frames: 48000,
                })
            })
            .unwrap();
        let paths = BTreeMap::from([(1, PathBuf::from("/m1.wav")), (2, PathBuf::from("/m2.wav"))]);
        let encode = |events: &[PreparedTrackEvent], limits| {
            publish_audio_clip(
                Owner {
                    session: 1,
                    generation: 2,
                },
                3,
                &score,
                limits,
                64,
                events,
                &paths,
            )
        };
        let limits = Limits {
            voices: 4,
            due: 2,
            ..audio_limits(2)
        };
        assert!(
            encode(
                &track.events,
                Limits {
                    voices: 3,
                    ..limits
                }
            )
            .is_err()
        );
        let bytes = encode(&track.events, limits).unwrap();
        let tail = &bytes[bytes.len() - (2 + 2 * 56)..];
        assert_eq!(&tail[..2], &2u16.to_le_bytes());
        for (row, event) in tail[2..].chunks_exact(56).zip(&track.events) {
            let values = row
                .chunks_exact(8)
                .map(|v| u64::from_le_bytes(v.try_into().unwrap()))
                .collect::<Vec<_>>();
            assert_eq!(
                values,
                [
                    event.media_id,
                    event.key,
                    event.media_id,
                    3,
                    0,
                    event.rendered_end,
                    0
                ]
            );
        }
        assert!(matches!(
            encode(
                &track.events,
                Limits {
                    readers: 1,
                    ..limits
                }
            ),
            Err(EngineError::UnsupportedCapability(_))
        ));
        assert!(matches!(
            encode(&track.events, Limits { due: 1, ..limits }),
            Err(EngineError::UnsupportedCapability(_))
        ));
        assert!(encode(&track.events[..1], limits).is_err());
        track.events.swap(0, 1);
        assert!(encode(&track.events, limits).is_err());
        track.events.swap(0, 1);
        track.events[1].media_id = 1;
        assert!(encode(&track.events, limits).is_err());
    }

    #[test]
    #[cfg(unix)]
    fn mixed_scene_requires_exactly_the_prepared_subset_and_combined_capacity() {
        let mut doc = blue_data::project::ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../tests/fixtures/mixed-scene.blue"),
                "mixed.blue",
                "wire",
            )
            .ok
        );
        let (mut score, track) = doc
            .prepare_audio_bin(false, &mut |_| {
                Ok(blue_data::project::HostReply::Audio {
                    path: "/source.wav".into(),
                    channels: 2,
                    sample_rate: 48000,
                    frames: 48000,
                })
            })
            .unwrap();
        let encode = |graph: &PreparedClipScore, readers: &[PreparedTrackEvent], limits| {
            let paths = readers
                .iter()
                .map(|e| (e.media_id, PathBuf::from(format!("/m{}.wav", e.media_id))))
                .collect();
            publish_audio_clip(
                Owner {
                    session: 1,
                    generation: 2,
                },
                3,
                graph,
                limits,
                64,
                readers,
                &paths,
            )
        };
        let limits = Limits {
            readers: 2,
            due: 3,
            voices: 5,
            ..audio_limits(3)
        };
        let payload = encode(&score, &track.events, limits).unwrap();
        let paths = track
            .events
            .iter()
            .map(|e| (e.media_id, PathBuf::from(format!("/m{}.wav", e.media_id))))
            .collect();
        let next = publish_audio_revision(
            Owner {
                session: 1,
                generation: 2,
            },
            AudioRevision {
                revision: 7,
                expected_applied: 5,
                media: 3,
            },
            &score,
            limits,
            64,
            &track.events,
            &paths,
        )
        .unwrap();
        // Graph and expected revisions advance. Binding keys and private
        // reader revisions stay byte-identical to the installed payload.
        assert_ne!(next, payload);
        assert_eq!(next[next.len() - 114..], payload[payload.len() - 114..]);
        let tail = &payload[payload.len() - (2 + 2 * 56)..];
        assert_eq!(&tail[..2], &2u16.to_le_bytes());
        for (row, event) in tail[2..].chunks_exact(56).zip(&track.events) {
            assert_eq!(&row[..8], &event.media_id.to_le_bytes());
        }
        assert!(encode(&score, &track.events[..1], limits).is_err());
        for short in [
            Limits { due: 2, ..limits },
            Limits {
                voices: 4,
                ..limits
            },
            Limits {
                readers: 1,
                ..limits
            },
            Limits {
                events: 2,
                ..limits
            },
        ] {
            assert!(encode(&score, &track.events, short).is_err());
        }
        // A 96-frame full-length note overlaps two previous cycles.
        let mut short = score.clone();
        let pulse = short
            .clips
            .iter_mut()
            .find(|c| c.clip_id == "pulse")
            .unwrap();
        let beats = 96. / 48000.;
        pulse.length_beats = beats;
        pulse.events[0].end_beat = beats;
        pulse.events[0].pfields[2] = beats;
        assert!(
            encode(
                &short,
                &track.events,
                Limits {
                    voices: 6,
                    ..limits
                }
            )
            .is_err()
        );
        assert!(
            encode(
                &short,
                &track.events,
                Limits {
                    voices: 7,
                    ..limits
                }
            )
            .is_ok()
        );
        let mut bad = score.clone();
        bad.startup.csd_text = bad
            .startup
            .csd_text
            .replace("prepared-readers 2 3 4", "prepared-readers 1 2 3");
        assert!(encode(&bad, &track.events, limits).is_err());
        let note = score
            .clips
            .iter_mut()
            .find(|c| c.clip_id == "pulse")
            .unwrap();
        note.events[0].pfields[0] = 3.;
        assert!(encode(&score, &track.events, limits).is_err());
    }

    #[test]
    #[cfg(unix)]
    fn one_audio_bin_matches_electron_and_respects_negotiated_limits() {
        let mut doc = blue_data::project::ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../tests/fixtures/audio-bin.blue"),
                "audio-bin.blue",
                "wire"
            )
            .ok
        );
        let (mut score, track) = doc
            .prepare_audio_bin(false, &mut |_| {
                Ok(blue_data::project::HostReply::Audio {
                    path: "/source.wav".into(),
                    channels: 2,
                    sample_rate: 48000,
                    frames: 48000,
                })
            })
            .unwrap();
        let event = &track.events[0];
        let owner = Owner {
            session: 1,
            generation: 2,
        };
        let limits = audio_limits(1);
        let encode = |score: &PreparedClipScore, event: &PreparedTrackEvent, limits| {
            publish_audio_clip(
                owner,
                3,
                score,
                limits,
                64,
                std::slice::from_ref(event),
                &BTreeMap::from([(1, PathBuf::from("/t.wav"))]),
            )
        };
        // encodeRuntimeScoreSharedPublish without the five-byte request header.
        let expected = hex_bytes(
            "3b010000010000000000000002000000000000000300000000000000000000000000000000000000000000000000000000000000010000000000000000000000000000000000000000004e40000000700001000100000000000000000000000000e03f020100000000000000000000000100000001000000000000000000000000000000000000000000e03f14000000000000f03f0000000000000000000000000000e03f0000000000001840000000000000d03f0000000000000000000000000000e03f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000008047400000000000005d4000000000000047400000000000c05d4000000000004058400000000000805d400000000000000000000000000000f03f010000000000000000000000000000001040010001000000010001000000000000000100000000000000010000000000000003000000000000000000000000000000c05d0000000000000000000000000000",
        );
        assert_eq!(encode(&score, event, limits).unwrap(), expected);
        score.clips[0].looping = true;
        let mut looping = expected.clone();
        // The playback byte follows the first clip's instance ID and duration.
        assert_eq!(looping[99], 2);
        looping[99] = 3;
        assert_eq!(encode(&score, event, limits).unwrap(), looping);
        assert!(
            encode(
                &score,
                event,
                Limits {
                    readers: 0,
                    ..limits
                }
            )
            .is_err()
        );
        score.clips[0].looping = false;
        for limited in [
            Limits {
                readers: 0,
                ..limits
            },
            Limits {
                bytes: expected.len() - 1,
                ..limits
            },
        ] {
            assert!(encode(&score, event, limited).is_err());
        }
        for bad in [
            PreparedTrackEvent {
                entry_frame: 24000,
                ..event.clone()
            },
            PreparedTrackEvent {
                track_key: 2,
                ..event.clone()
            },
            PreparedTrackEvent {
                media_id: 0,
                ..event.clone()
            },
        ] {
            assert!(encode(&score, &bad, limits).is_err());
        }
        let duplicate = score.clips[0].events[0].clone();
        score.clips[0].events.push(duplicate);
        assert!(
            encode(
                &score,
                event,
                Limits {
                    events: 2,
                    ..limits
                }
            )
            .is_err()
        );
    }

    #[test]
    fn parked_participant_preserves_the_scheduled_score_wire_format() {
        let mut doc = blue_data::project::ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../fixtures/scheduled-piano-roll.blue"),
                "score.blue",
                "wire"
            )
            .ok
        );
        let scheduled = doc.prepare_scheduled_score().unwrap();
        let owner = Owner {
            session: 4,
            generation: 3,
        };
        let limits = Limits {
            bytes: MAX_BYTES,
            events: MAX_EVENTS,
            pending: 4,
            commands: 8,
            due: 16,
            wraps: 8,
            voices: 128,
            terminal: 32,
            generations: 1,
            tracks: 16,
            clips: 8,
            readers: 0,
            records: MAX_RECORDS,
        };
        let expected = publish(owner, 2, 0, &scheduled, limits).unwrap();
        let mut graph: PreparedClipScore = scheduled.into();
        let encode = |graph: &PreparedClipScore| publish_clips(owner, 2, graph, None, limits);
        assert_eq!(encode(&graph).unwrap(), expected);
        let range = (graph.start_beat, graph.end_beat);
        let base_end = 4 + u32::from_le_bytes(expected[..4].try_into().unwrap()) as usize;
        let mut expected_loop = expected[..base_end].to_vec();
        expected_loop.push(1);
        expected_loop.extend_from_slice(&range.0.to_le_bytes());
        expected_loop.extend_from_slice(&range.1.to_le_bytes());
        let base_len = (expected_loop.len() - 4) as u32;
        expected_loop[..4].copy_from_slice(&base_len.to_le_bytes());
        expected_loop.extend_from_slice(&expected[base_end..]);
        assert_eq!(
            publish_clips(owner, 2, &graph, Some(range), limits).unwrap(),
            expected_loop
        );
        for invalid in [(range.1, range.1), (-1., range.1), (range.0, range.1 + 1.)] {
            assert!(publish_clips(owner, 2, &graph, Some(invalid), limits).is_err());
        }

        graph.grid.push((0., 4.));
        assert!(encode(&graph).is_err());
        graph.grid.clear();
        graph.score_track_keys[0] = 1;
        assert!(encode(&graph).is_err());
        graph.score_track_keys[0] = 0;
        let end = graph.end_beat;
        graph.end_beat = graph.start_beat;
        assert!(encode(&graph).is_err());
        graph.end_beat = end;
        graph.events.clear();
        graph.score_track_keys.clear();
        assert!(encode(&graph).is_err());
    }

    #[test]
    fn later_clip_revision_allows_empty_clips_sets_expected_applied_and_enforces_limits() {
        let owner = Owner {
            session: 9,
            generation: 5,
        };
        let limits = Limits {
            bytes: MAX_BYTES,
            events: MAX_EVENTS,
            pending: 4,
            commands: 8,
            due: 16,
            wraps: 8,
            voices: 128,
            terminal: 32,
            generations: 2,
            tracks: 16,
            clips: 8,
            readers: 0,
            records: MAX_RECORDS,
        };
        let mut doc = blue_data::project::ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../fixtures/scheduled-piano-roll.blue"),
                "score.blue",
                "wire"
            )
            .ok
        );
        let mut graph: PreparedClipScore = doc.prepare_scheduled_score().unwrap().into();
        graph.tracks = vec![1];
        graph.events.clear();
        graph.score_track_keys.clear();
        graph.end_beat = 0.;
        graph.clips = vec![blue_data::project::PreparedClip {
            clip_id: "c1".into(),
            instance_id: 1,
            track_key: 1,
            length_beats: 2.,
            looping: true,
            events: vec![],
        }];

        // Initial revision rejects empty clips; later revision allows them.
        assert!(publish_clips(owner, 2, &graph, None, limits).is_err());
        let bytes = publish_clips_revision(owner, 3, 2, &graph, None, limits).unwrap();
        assert_eq!(u64::from_le_bytes(bytes[20..28].try_into().unwrap()), 3);
        assert_eq!(u64::from_le_bytes(bytes[28..36].try_into().unwrap()), 2);

        // Enforce exact wire byte boundary: exact len succeeds, len - 1 fails.
        let mut exact_bytes = limits;
        exact_bytes.bytes = bytes.len();
        assert!(publish_clips_revision(owner, 3, 2, &graph, None, exact_bytes).is_ok());
        let mut one_short = limits;
        one_short.bytes = bytes.len() - 1;
        let err = publish_clips_revision(owner, 3, 2, &graph, None, one_short).unwrap_err();
        assert!(err.to_string().contains("byte"), "{err}");

        // Must strictly advance past expected_applied.
        assert!(publish_clips_revision(owner, 2, 2, &graph, None, limits).is_err());

        // Enforce clip limit.
        let mut tight_clips = limits;
        tight_clips.clips = 0;
        let err = publish_clips_revision(owner, 3, 2, &graph, None, tight_clips).unwrap_err();
        assert!(err.to_string().contains("clip"), "{err}");

        // Enforce event limit.
        graph.clips[0]
            .events
            .push(blue_data::project::PreparedClipEvent {
                key: 1,
                source_order: 0,
                start_beat: 0.,
                end_beat: 1.,
                pfields: vec![1., 0., 1., 440.],
            });
        let mut tight_events = limits;
        tight_events.events = 0;
        let err = publish_clips_revision(owner, 3, 2, &graph, None, tight_events).unwrap_err();
        assert!(err.to_string().contains("event"), "{err}");

        // Enforce byte limit.
        let mut tight_bytes = limits;
        tight_bytes.bytes = 16;
        let err = publish_clips_revision(owner, 3, 2, &graph, None, tight_bytes).unwrap_err();
        assert!(err.to_string().contains("byte"), "{err}");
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
        let stop = ClipAction::StopClip {
            track: 8,
            instance: 0x8000_0000_0000_0002,
        };
        let returning = ClipAction::Reserve(
            vec![crate::engine::ClipChange {
                track_key: 7,
                source: ClipSource::Score,
                entry: crate::engine::ClipEntry::FromStart,
            }],
            crate::engine::ClipGrid::Immediate,
            true,
        );
        for (name, action) in [("stop-clip", stop), ("prepared-return", returning)] {
            let encode = |ids: &[u64]| {
                clip_control(
                    owner,
                    u64::MAX - 1,
                    0x0020_0000_0000_0007,
                    0x8000_0000_0000_0015,
                    &action,
                    ids,
                )
            };
            let mut original = encode(&[]);
            assert_eq!(
                request(Request::SharedControl, &original).unwrap(),
                fixture(name)
            );
            if name == "prepared-return" {
                original[42] |= 4;
            }
            original.extend_from_slice(&21u64.to_le_bytes());
            assert_eq!(encode(&[21]), original);
        }
        let scene = ClipAction::Reserve(
            [7, 8]
                .map(|track_key| crate::engine::ClipChange {
                    track_key,
                    source: ClipSource::Stopped,
                    entry: crate::engine::ClipEntry::FromStart,
                })
                .to_vec(),
            crate::engine::ClipGrid::Immediate,
            true,
        );
        let guarded = clip_control(owner, 22, 1, 3, &scene, &[0, 21]);
        assert_eq!(guarded[42], 6);
        assert_eq!(&guarded[73..81], &0u64.to_le_bytes());
        assert_eq!(&guarded[81..], &21u64.to_le_bytes());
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

pub(crate) mod orchestra;
