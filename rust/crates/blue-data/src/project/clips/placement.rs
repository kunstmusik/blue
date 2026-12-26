//! Finite placement of dormant Clips into their owning root Score Tracks.
//! Preview computes geometry and blockers. Commit resolves the same request
//! at the captured revision and publishes the entire batch.

use super::{Clip, ClipMode, Item};
use crate::project::{
    ChangeKind, EditError, ProjectDocument, SelectionChange,
    editing::identity::{DetachedKeys, NodeId},
    operation::{named, named_patch},
    score::{ClipTrack, Score, TrackItemRef},
    xml::{MAX_NODES, Writer},
};
use crate::time::{TempoMap, TimeInput, TimePosition, TimeValue};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};

const MAX_PLACEMENTS: usize = 100_000;
// Preview also bounds the duplicated payload, since a small interval can
// contain a large script, piano roll or nested instance representation.
const MAX_COPIED_XML_BYTES: usize = 32 * 1024 * 1024;
const RELATIVE_TIMING_TOLERANCE: f64 = 1.4901161193847656e-8; // sqrt(epsilon)

#[derive(Retained, Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipsPlacementRequest {
    pub scene_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clip_id: Option<String>,
    pub start_beat: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_beats: Option<f64>,
}

impl<'de> Deserialize<'de> for ClipsPlacementRequest {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Fields {
            scene_id: String,
            clip_id: Option<String>,
            start_beat: f64,
            duration_beats: Option<f64>,
        }
        let Fields {
            scene_id,
            clip_id,
            start_beat,
            duration_beats,
        } = named(deserializer)?;
        Ok(Self {
            scene_id,
            clip_id,
            start_beat,
            duration_beats,
        })
    }
}

#[derive(Retained, Clone, Debug, Serialize)]
pub struct ClipsPlacementPatch {
    pub document: String,
    pub revision: u32,
    pub request: ClipsPlacementRequest,
}

named_patch! { ClipsPlacementPatch {
    #[serde(deserialize_with = "named")]
    request: ClipsPlacementRequest,
} }

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipsPlacementPreview {
    pub document: String,
    pub revision: u32,
    pub request: ClipsPlacementRequest,
    pub start_beat: f64,
    pub duration_beats: f64,
    pub placements: Vec<ClipsPlacementRow>,
    pub blockers: Vec<String>,
}

impl ClipsPlacementPreview {
    pub fn patch(&self) -> ClipsPlacementPatch {
        ClipsPlacementPatch {
            document: self.document.clone(),
            revision: self.revision,
            request: self.request.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipsPlacementRow {
    pub group_id: String,
    pub track_id: String,
    pub track_name: String,
    pub clip_id: String,
    pub clip_name: String,
    pub start_beat: f64,
    pub duration_beats: f64,
    pub partial: bool,
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum ClipsPlacementAction {
    Prepare(ClipsPlacementRequest),
    Insert(Arc<[Detached]>),
    Remove(Arc<[Attached]>),
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct Detached {
    track: NodeId,
    keys: DetachedKeys,
    item: Item,
}

#[derive(Retained, Clone, Copy, Debug)]
pub(in crate::project) struct Attached {
    track: NodeId,
    key: NodeId,
    audio: bool,
}

// Original excerpts use the authored Score clock only when the project
// tempo map is disabled. Render-range slicing does not affect placement.
fn score_clock(text: &str) -> Option<TempoMap> {
    let masked = crate::project::opcode::active_code(text);
    let mut tempo = None;
    for line in masked.lines().map(str::trim).filter(|s| !s.is_empty()) {
        let mut chars = line.chars();
        let first = chars.next()?;
        if "#{}$".contains(first) {
            return None;
        }
        if chars
            .next()
            .is_some_and(|c| !c.is_whitespace() && !c.is_ascii_digit() && !"+-.".contains(c))
        {
            continue;
        }
        if "aBbemnrsvwx".contains(first) {
            return None;
        }
        if first == 't' {
            if tempo.is_some() {
                return None;
            }
            tempo = Some(crate::project::csd::authored_tempo(&format!(
                "t {}",
                line[1..].trim()
            ))?);
        }
    }
    tempo
}

impl crate::project::BlueData {
    /// A disabled project map allows a supported Global Score tempo to
    /// determine elapsed audio. Authored positions still use the Score clock.
    pub(in crate::project) fn track_audio_clock(&self) -> Option<TempoMap> {
        if self.score.timing.tempo_enabled() {
            None
        } else {
            score_clock(&self.global_sco)
        }
    }
}

impl ProjectDocument {
    pub fn preview_clips_placement(
        &self,
        request: &ClipsPlacementRequest,
    ) -> Result<ClipsPlacementPreview, EditError> {
        self.prepare_clips_placement(request)
            .map(|plan| plan.preview)
    }

    pub(in crate::project) fn swap_clips_placement(
        &mut self,
        action: &mut ClipsPlacementAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let prepared = match action {
            ClipsPlacementAction::Prepare(request) => {
                let plan = self.prepare_clips_placement(request)?;
                if !plan.preview.blockers.is_empty() {
                    return Err(EditError::ClipsPlacementBlocked);
                }
                let copies = plan
                    .recipes
                    .iter()
                    .map(Recipe::copy)
                    .collect::<Result<Vec<_>, _>>()?;
                let keys = self.identities.allocate_score_branches(
                    copies.iter().map(|(item, _)| item.borrowed().score_node()),
                )?;
                copies
                    .into_iter()
                    .zip(keys)
                    .map(|((item, track), keys)| Detached { item, track, keys })
                    .collect::<Vec<_>>()
            }
            ClipsPlacementAction::Insert(copies) => copies.to_vec(),
            ClipsPlacementAction::Remove(copies) => {
                let document = Arc::from(self.document.as_str());
                let project = self.current.as_mut().ok_or(EditError::NoProject)?;
                let mut restored = Vec::with_capacity(copies.len());
                let mut targets = Vec::with_capacity(copies.len());
                for &Attached { track, key, audio } in copies.iter().rev() {
                    let (keys, item, target) = project.score.detach_clip_copy(
                        &mut self.identities,
                        &document,
                        track,
                        key,
                        audio,
                    );
                    restored.push(Detached { track, keys, item });
                    targets.push(target);
                }
                restored.reverse();
                targets.reverse();
                self.identities.debug_validate(project);
                *action = ClipsPlacementAction::Insert(restored.into());
                return Ok(Some(ChangeKind::Selection(SelectionChange::Removed {
                    targets,
                })));
            }
        };
        let document = Arc::from(self.document.as_str());
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let mut attached = Vec::with_capacity(prepared.len());
        let mut targets = Vec::with_capacity(prepared.len());
        for Detached { item, track, keys } in prepared {
            attached.push(Attached {
                track,
                key: keys.id(),
                audio: matches!(item, Item::Audio(_)),
            });
            targets.push(project.score.append_clip_copy(
                &mut self.identities,
                &document,
                track,
                keys,
                item,
            ));
        }
        // The per-transfer estimate cannot account for the existing XML
        // or final path lengths. Check once on commit, never on a drag.
        if matches!(action, ClipsPlacementAction::Prepare(_)) && project.checked_save_xml().is_err()
        {
            for Attached { track, key, audio } in attached.into_iter().rev() {
                project
                    .score
                    .detach_clip_copy(&mut self.identities, &document, track, key, audio);
            }
            self.identities.debug_validate(project);
            return Err(EditError::ClipsPlacementBlocked);
        }
        self.identities.debug_validate(project);
        *action = ClipsPlacementAction::Remove(attached.into());
        Ok(Some(ChangeKind::Selection(SelectionChange::Added {
            targets,
        })))
    }

    fn prepare_clips_placement(
        &self,
        request: &ClipsPlacementRequest,
    ) -> Result<Plan<'_>, EditError> {
        let invalid_time = EditError::InvalidClipsPlacementTime;
        if !request.start_beat.is_finite() || request.start_beat < 0. {
            return Err(invalid_time);
        }
        let data = self.current.as_ref().ok_or(EditError::NoProject)?;
        let global = data.track_audio_clock();
        let clock = global.as_ref().unwrap_or(&data.score.time_context().tempo);
        // The canvas snaps pointer drops. Preserve explicit dialog values.
        let start = request.start_beat;
        let scene = data
            .clips
            .as_ref()
            .and_then(|clips| {
                clips
                    .scenes
                    .iter()
                    .find(|scene| scene.id == request.scene_id)
            })
            .ok_or(EditError::MissingClipsScene)?;
        let mut cells: HashMap<_, _> = scene
            .cells
            .iter()
            .filter_map(|cell| {
                let clip = cell.clip.as_ref()?;
                request
                    .clip_id
                    .as_ref()
                    .is_none_or(|id| *id == clip.id)
                    .then_some(((cell.group.as_str(), cell.track.as_str()), clip))
            })
            .collect();
        if cells.is_empty() {
            return Err(EditError::EmptyClipsPlacement);
        }
        let mut sources = vec![];
        let mut duration = 0_f64;
        for track in data.score.clip_tracks(&self.identities) {
            if let Some(clip) = cells.remove(&(track.group_id, track.track_id)) {
                let period = Period::from_item(clip.item.borrowed(), &data.score)?;
                duration = duration.max(if period.in_seconds {
                    period.beat_at(clock, start, period.length) - start
                } else {
                    period.length
                });
                sources.push((track, clip, period));
            }
        }
        if !cells.is_empty() {
            return Err(EditError::MissingClipsTrack);
        }
        let duration = request.duration_beats.unwrap_or(duration);
        let end = start + duration;
        if !duration.is_finite() || !end.is_finite() || end <= start {
            return Err(invalid_time);
        }
        let mut plan = Plan {
            preview: ClipsPlacementPreview {
                document: self.document.clone(),
                revision: self.revision,
                request: request.clone(),
                start_beat: start,
                duration_beats: duration,
                placements: vec![],
                blockers: vec![],
            },
            recipes: vec![],
            copied_nodes: 0,
            copied_bytes: 0,
        };
        for (track, clip, period) in sources {
            plan.add_track(&data.score, clock, track, clip, period, end)?;
        }
        Ok(plan)
    }
}

impl Item {
    fn borrowed(&self) -> TrackItemRef<'_> {
        match self {
            Self::Sound(object) => TrackItemRef::Sound(object),
            Self::Audio(clip) => TrackItemRef::Audio(clip),
        }
    }
}

#[derive(Clone, Copy)]
struct Period {
    length: f64,
    in_seconds: bool,
}

impl Period {
    fn from_item(item: TrackItemRef<'_>, score: &Score) -> Result<Self, EditError> {
        let (length, in_seconds) = match item {
            TrackItemRef::Sound(object) => (object.duration(), false),
            TrackItemRef::Audio(clip) => {
                if let Some(seconds) = clip.original_excerpt_seconds() {
                    (seconds, true)
                } else {
                    let (_, beats) = clip
                        .bounds(score.time_context())
                        .map_err(|_| EditError::InvalidClipContent)?;
                    (beats, false)
                }
            }
        };
        if !length.is_finite() || length <= 0. {
            return Err(EditError::InvalidClipContent);
        }
        Ok(Self { length, in_seconds })
    }

    fn beat_at(self, clock: &TempoMap, start: f64, offset: f64) -> f64 {
        if self.in_seconds && offset != 0. {
            clock.seconds_to_beats(clock.beats_to_seconds(start) + offset)
        } else {
            start + offset
        }
    }

    fn elapsed(self, clock: &TempoMap, start: f64, end: f64) -> f64 {
        if self.in_seconds {
            clock.beats_to_seconds(end) - clock.beats_to_seconds(start)
        } else {
            end - start
        }
    }

    fn cycle(self, clock: &TempoMap, start: f64, end: f64, span: f64) -> Option<f64> {
        let ratio = span / self.length;
        let nearest = ratio.round();
        if nearest < 1. {
            return None;
        }
        let close = if self.in_seconds {
            let end = clock.beats_to_seconds(end);
            let boundary = clock.beats_to_seconds(start) + nearest * self.length;
            (boundary - end).abs()
                <= (4. * f64::EPSILON * end.abs()).min(self.length * RELATIVE_TIMING_TOLERANCE)
        } else {
            (nearest * self.length - span).abs()
                <= (4. * f64::EPSILON * span.abs()).min(self.length * RELATIVE_TIMING_TOLERANCE)
        };
        close.then_some(nearest)
    }
}

#[derive(Clone, Copy)]
struct Interval {
    start: f64,
    end: f64,
}

struct Recipe<'a> {
    track: NodeId,
    item: TrackItemRef<'a>,
    interval: Interval,
    partial_seconds: Option<f64>,
}

impl Recipe<'_> {
    fn copy(&self) -> Result<(Item, NodeId), EditError> {
        let mut item = self.item.copy();
        match &mut item {
            Item::Sound(object) => {
                if self.partial_seconds.is_some() {
                    return Err(EditError::ClipsPlacementBlocked);
                }
                object.start_clip_copy(self.interval.start);
            }
            Item::Audio(clip) => {
                clip.set_clip_start(self.interval.start);
                if let Some(seconds) = self.partial_seconds
                    && !clip.cut_clip_prefix(self.interval.end - self.interval.start, seconds)
                {
                    return Err(EditError::ClipsPlacementBlocked);
                }
            }
        }
        Ok((item, self.track))
    }
}

struct Plan<'a> {
    preview: ClipsPlacementPreview,
    recipes: Vec<Recipe<'a>>,
    copied_nodes: usize,
    copied_bytes: usize,
}

impl<'a> Plan<'a> {
    fn add_track(
        &mut self,
        score: &Score,
        clock: &TempoMap,
        track: ClipTrack<'a>,
        clip: &'a Clip,
        period: Period,
        end: f64,
    ) -> Result<(), EditError> {
        let start = self.preview.start_beat;
        let item = clip.item.borrowed();
        let name = item.name();
        let span = if period.in_seconds {
            period.elapsed(clock, start, end)
        } else {
            self.preview.duration_beats
        };
        let cycle = period.cycle(clock, start, end, span);
        let count = if clip.mode == ClipMode::Loop {
            cycle.unwrap_or_else(|| (span / period.length).ceil())
        } else {
            1.
        };
        if !span.is_finite()
            || span <= 0.
            || !(1. ..=(MAX_PLACEMENTS - self.recipes.len()) as f64).contains(&count)
        {
            self.preview.blockers.push(format!(
                "{}: choose a shorter, representable placement span.",
                track.track_name
            ));
            return Ok(());
        }
        let count = count as usize;
        let mut writer = Writer::default();
        match item {
            TrackItemRef::Sound(source) => source.write_live(&mut writer),
            TrackItemRef::Audio(source) => source.write(&mut writer),
        }
        let xml = writer.finish();
        let nodes = roxmltree::Document::parse(&xml)
            .map_err(|_| EditError::InvalidClipContent)?
            .descendants()
            .count()
            .saturating_mul(count);
        // Rows own their display strings as well as the cloned project payload.
        let bytes = [
            xml.len(),
            track.group_id.len(),
            track.track_id.len(),
            track.track_name.len(),
            clip.id.len(),
            name.len(),
        ]
        .into_iter()
        .fold(0usize, usize::saturating_add)
        .saturating_mul(count);
        if self.copied_nodes.saturating_add(nodes) > MAX_NODES as usize
            || self.copied_bytes.saturating_add(bytes) > MAX_COPIED_XML_BYTES
        {
            self.preview.blockers.push(format!(
                "{}: shorten the passage to fit the copied Score content limit.",
                track.track_name
            ));
            return Ok(());
        }
        self.copied_nodes += nodes;
        self.copied_bytes += bytes;
        if let TrackItemRef::Sound(source) = item {
            let mut first = source.clone();
            first.start_clip_copy(start);
            if let Err(error) = score.validate_clip_placement(&first, &track.path) {
                self.preview
                    .blockers
                    .push(format!("{}: {error}.", track.track_name));
                return Ok(());
            }
        }
        let first_index = self.recipes.len();
        for i in 0..count {
            let offset = i as f64 * period.length;
            let onset = period.beat_at(clock, start, offset);
            let whole_end = period.beat_at(clock, onset, period.length);
            let last = i + 1 == count;
            let partial = last && cycle.is_none() && (i + 1) as f64 * period.length > span;
            let boundary = if partial || (last && cycle == Some(count as f64)) {
                end
            } else {
                period.beat_at(clock, start, (i + 1) as f64 * period.length)
            };
            let actual_end = if partial { end } else { whole_end };
            let length = if partial {
                span - offset
            } else {
                period.length
            };
            let tolerance = length * RELATIVE_TIMING_TOLERANCE;
            if [onset, boundary, actual_end].into_iter().any(|beat| {
                score
                    .time_context()
                    .resolve(
                        TimeInput::Position(TimePosition(TimeValue::Beats(beat))),
                        None,
                    )
                    .is_err()
            }) || !onset.is_finite()
                || !boundary.is_finite()
                || !actual_end.is_finite()
                || boundary <= onset
                || onset >= end
                || (period.elapsed(clock, boundary, actual_end)).abs() > tolerance
                || (period.elapsed(clock, onset, actual_end) - length).abs() > tolerance
            {
                self.preview.blockers.push(format!(
                    "{}: the repeat at beat {onset} is not representable.",
                    track.track_name
                ));
                break;
            }
            let interval = Interval {
                start: onset,
                end: boundary,
            };
            let recipe = Recipe {
                track: track.key,
                item,
                interval,
                partial_seconds: partial
                    .then(|| clock.beats_to_seconds(boundary) - clock.beats_to_seconds(onset)),
            };
            if partial && recipe.copy().is_err() {
                self.preview.blockers.push(format!(
                    "{}: the partial clip “{name}” ending at beat {boundary} cannot be copied faithfully.",
                    track.track_name
                ));
            }
            self.preview.placements.push(ClipsPlacementRow {
                group_id: track.group_id.into(),
                track_id: track.track_id.into(),
                track_name: track.track_name.into(),
                clip_id: clip.id.clone(),
                clip_name: name.clone(),
                start_beat: onset,
                duration_beats: boundary - onset,
                partial,
            });
            self.recipes.push(recipe);
        }
        for existing in track.items() {
            if let Some(reason) = conflict(existing, score, clock, &self.recipes[first_index..]) {
                self.preview
                    .blockers
                    .push(format!("{}: {reason}", track.track_name));
                break;
            }
        }
        Ok(())
    }
}

fn conflict(
    existing: TrackItemRef<'_>,
    score: &Score,
    clock: &TempoMap,
    upcoming: &[Recipe<'_>],
) -> Option<String> {
    let invalid_timing = || {
        format!(
            "Correct the timing of “{}” before placing clips.",
            existing.name()
        )
    };
    let (start, period) = match existing {
        TrackItemRef::Sound(object) => (
            object.start(),
            Period {
                length: object.duration(),
                in_seconds: false,
            },
        ),
        TrackItemRef::Audio(clip) => match clip.bounds(score.time_context()) {
            Ok((start, beats)) => {
                let period = clip.original_excerpt_seconds().map_or(
                    Period {
                        length: beats,
                        in_seconds: false,
                    },
                    |seconds| Period {
                        length: seconds,
                        in_seconds: true,
                    },
                );
                (start, period)
            }
            Err(_) => return Some(invalid_timing()),
        },
    };
    let end = period.beat_at(clock, start, period.length);
    if !start.is_finite()
        || !end.is_finite()
        || period.length < 0.
        || (period.length > 0. && end <= start)
    {
        return Some(invalid_timing());
    }
    if end == start {
        return None;
    }
    let existing_span = Interval { start, end };
    let candidate =
        upcoming.partition_point(|recipe| !starts_before_end(start, recipe.interval, end - start));
    upcoming
        .get(candidate)
        .filter(|recipe| {
            starts_before_end(
                recipe.interval.start,
                existing_span,
                recipe.interval.end - recipe.interval.start,
            )
        })
        .map(|_| {
            format!(
                "Placement overlaps “{}” at beats {start}–{end}.",
                existing.name()
            )
        })
}

fn starts_before_end(beat: f64, interval: Interval, other_duration: f64) -> bool {
    let roundoff = (f64::EPSILON * interval.end.abs())
        .min((interval.end - interval.start).min(other_duration) * RELATIVE_TIMING_TOLERANCE);
    interval.end - beat > roundoff
}
