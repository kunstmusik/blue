//! Revision-bound edits of a single Track AudioClip.
use super::{AudioClip, AudioClipSpeedMode, Excerpt, settings::Calibration};
use crate::{
    project::{
        ChangeKind, EditError, ProjectDocument,
        editing::identity::{DetachedKeys, NodeId},
        operation::{named, named_patch},
        timing::{authored_time_for_beat, time_base},
        xml::{Element, valid_text},
    },
    time::{TimeContext, TimeInput, TimePosition, TimeValue},
};
use serde::{Deserialize, Serialize};

// Only string names are valid on the document wire, even inside a tagged edit.
fn speed_mode_name<'de, D: serde::Deserializer<'de>>(d: D) -> Result<AudioClipSpeedMode, D::Error> {
    use serde::de::IntoDeserializer;
    AudioClipSpeedMode::deserialize(String::deserialize(d)?.into_deserializer())
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum AudioClipEdit {
    Create {
        name: String,
        path: String,
        channels: u32,
        duration_seconds: f64,
        start_beat: f64,
    },
    Relink {
        path: String,
        channels: u32,
        duration_seconds: f64,
    },
    Rename {
        name: String,
    },
    Move {
        start_beat: f64,
    },
    MoveToTrack {
        layer: String,
        start_beat: f64,
    },
    TrimLeft {
        start_beat: f64,
    },
    TrimRight {
        end_beat: f64,
    },
    SetSourceRange {
        start_seconds: f64,
        /// Keep a bounded end, or keep a legacy looping clip unbounded.
        /// A legacy one-shot resolves an omitted end from its recording length.
        end_seconds: Option<f64>,
    },
    FitToBeats {
        beats: f64,
    },
    SetBpm {
        bpm: f64,
    },
    /// Resize a bounded Original-speed pass from its audible start.
    SetDuration {
        seconds: f64,
    },
    SetSpeedMode {
        #[serde(deserialize_with = "speed_mode_name")]
        mode: AudioClipSpeedMode,
    },
    FadeIn {
        seconds: f64,
    },
    FadeOut {
        seconds: f64,
    },
    /// Place a copied `audioClip` element on a Track layer.
    Paste {
        xml: String,
        start_beat: f64,
    },
}

impl AudioClipEdit {
    pub fn relink_path(&self) -> Option<&str> {
        match self {
            Self::Relink { path, .. } => Some(path),
            _ => None,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Create { .. } => "Add Audio Clip",
            Self::Paste { .. } => "Paste Audio Clip",
            Self::Relink { .. } => "Replace Audio Clip File",
            Self::Rename { .. } => "Rename Audio Clip",
            Self::Move { .. } | Self::MoveToTrack { .. } => "Move Audio Clip",
            Self::TrimLeft { .. }
            | Self::TrimRight { .. }
            | Self::SetSourceRange { .. }
            | Self::SetDuration { .. } => "Trim Audio Clip",
            Self::FitToBeats { .. } | Self::SetBpm { .. } => "Fit Audio Clip to Beats",
            Self::SetSpeedMode { .. } => "Change Audio Clip Speed Mode",
            Self::FadeIn { .. } => "Edit Audio Clip Fade In",
            Self::FadeOut { .. } => "Edit Audio Clip Fade Out",
        }
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
pub struct AudioClipPatch {
    pub document: String,
    pub revision: u32,
    /// A Track layer key for creation, or a clip key for other edits.
    pub target: String,
    pub op: AudioClipEdit,
}

named_patch! { AudioClipPatch {
    target: String,
    #[serde(deserialize_with = "named")]
    op: AudioClipEdit,
} }

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum AudioClipAction {
    Edit(AudioClipEdit),
    Restore {
        clip: Box<AudioClip>,
        media_change: bool,
    },
    Reinsert {
        track: NodeId,
        keys: DetachedKeys,
        clip: Box<AudioClip>,
    },
    Remove {
        track: NodeId,
        key: NodeId,
    },
    Relocate {
        track: NodeId,
        audio_index: usize,
        before_objects: usize,
        start: TimeValue,
    },
}

impl AudioClipAction {
    pub(in crate::project) fn swap(
        &mut self,
        clip: &mut AudioClip,
        clock: &TimeContext,
        playback: Option<&crate::time::TempoMap>,
    ) -> Result<Option<ChangeKind>, EditError> {
        let (replacement, media_change) = match self {
            Self::Edit(edit) => (
                clip.edited(edit, clock, playback)?,
                matches!(edit, AudioClipEdit::Relink { .. }),
            ),
            Self::Restore { clip, media_change } => (clip.as_ref().clone(), *media_change),
            _ => unreachable!("structural clip changes are handled by the score"),
        };
        if replacement == *clip {
            return Ok(None);
        }
        let change = if media_change {
            ChangeKind::AudioClipMedia {
                previous: clip.file.clone(),
                current: replacement.file.clone(),
            }
        } else {
            ChangeKind::AudioClip
        };
        *self = Self::Restore {
            clip: Box::new(std::mem::replace(clip, replacement)),
            media_change,
        };
        Ok(Some(change))
    }
}

impl AudioClip {
    pub(in crate::project) fn from_buffer(xml: &str) -> Result<Self, EditError> {
        Element::parse(xml)
            .ok()
            .filter(|node| node.name == "audioClip")
            .and_then(|node| Self::read(&node).ok())
            .filter(|clip| !clip.file.trim().is_empty())
            .ok_or(EditError::InvalidClipContent)
    }

    pub(in crate::project) fn from_audio_edit(edit: &AudioClipEdit) -> Result<Self, EditError> {
        if let AudioClipEdit::Paste { xml, start_beat } = edit {
            let mut clip = Self::from_buffer(xml)?;
            // The score's bounds check refuses a bad start.
            clip.set_clip_start(*start_beat);
            return Ok(clip);
        }
        let AudioClipEdit::Create {
            name,
            path,
            channels,
            duration_seconds,
            start_beat,
        } = edit
        else {
            unreachable!("clip creation needs source and placement")
        };
        check_media(path, *channels, *duration_seconds)?;
        if name.trim().is_empty()
            || !valid_text(name)
            || !start_beat.is_finite()
            || *start_beat < 0.
        {
            return Err(EditError::InvalidAudioClipGeometry);
        }
        Ok(Self {
            name: name.clone(),
            file: path.clone(),
            channels: i64::from(*channels),
            audio_duration: *duration_seconds,
            file_start: 0.,
            start: TimeValue::Beats(*start_beat),
            duration: TimeValue::Seconds(*duration_seconds),
            excerpt: Some(Excerpt::original(*duration_seconds)),
            processing: Default::default(),
            fade_in: 0.,
            fade_out: 0.,
            in_type: "Linear",
            out_type: "Linear",
            looping: false,
            color: 0x404040,
        })
    }

    pub(in crate::project) fn edited(
        &self,
        edit: &AudioClipEdit,
        clock: &TimeContext,
        playback: Option<&crate::time::TempoMap>,
    ) -> Result<Self, EditError> {
        let mut candidate = self.clone();
        match edit {
            AudioClipEdit::Rename { name } => {
                if !valid_text(name) {
                    return Err(EditError::InvalidProjectText);
                }
                candidate.name.clone_from(name);
                return Ok(candidate);
            }
            AudioClipEdit::Relink {
                path,
                channels,
                duration_seconds,
            } => {
                check_media(path, *channels, *duration_seconds)?;
                if self.file_start >= *duration_seconds
                    || self
                        .excerpt
                        .as_ref()
                        .is_some_and(|excerpt| excerpt.source_end_seconds() > *duration_seconds)
                {
                    return Err(EditError::AudioClipMediaTooShort);
                }
                candidate.file.clone_from(path);
                candidate.channels = i64::from(*channels);
                candidate.audio_duration = *duration_seconds;
                return Ok(candidate);
            }
            AudioClipEdit::Move { start_beat } | AudioClipEdit::MoveToTrack { start_beat, .. } => {
                let (start, _) = self.track_edit_bounds(clock, playback)?;
                if *start_beat == start {
                    return Ok(candidate);
                }
                candidate.start = start_at(self.start, *start_beat, clock)?;
            }
            AudioClipEdit::TrimLeft { start_beat } => {
                let (start, duration) = self.track_edit_bounds(clock, playback)?;
                let end = start + duration;
                if *start_beat == start {
                    return Ok(candidate);
                }
                candidate.start = start_at(self.start, *start_beat, clock)?;
                let new_start = position(candidate.start, clock)?;
                candidate.trim(start, end, new_start, end, clock, playback)?;
            }
            AudioClipEdit::TrimRight { end_beat } => {
                let (start, duration) = self.track_edit_bounds(clock, playback)?;
                let end = start + duration;
                if *end_beat == end {
                    return Ok(candidate);
                }
                candidate.trim(start, end, start, *end_beat, clock, playback)?;
            }
            AudioClipEdit::SetSourceRange {
                start_seconds,
                end_seconds,
            } => candidate.set_source_range(*start_seconds, *end_seconds)?,
            AudioClipEdit::FitToBeats { beats } => {
                candidate.apply_speed(self.fit_mode(), Calibration::Beats(*beats))?;
            }
            AudioClipEdit::SetBpm { bpm } => {
                candidate.apply_speed(self.fit_mode(), Calibration::Bpm(*bpm))?;
            }
            AudioClipEdit::SetDuration { seconds } => candidate.set_duration_seconds(*seconds)?,
            AudioClipEdit::SetSpeedMode { mode } => {
                if self
                    .excerpt
                    .as_ref()
                    .map_or(AudioClipSpeedMode::Original, Excerpt::mode)
                    == *mode
                {
                    return Ok(candidate);
                }
                let calibration = if *mode == AudioClipSpeedMode::Original
                    || self.excerpt.as_ref().and_then(Excerpt::bpm).is_some()
                {
                    Calibration::Retain
                } else {
                    Calibration::Beats(self.track_edit_bounds(clock, playback)?.1)
                };
                candidate.apply_speed(*mode, calibration)?;
            }
            AudioClipEdit::FadeIn { seconds } => candidate.fade_in = *seconds,
            AudioClipEdit::FadeOut { seconds } => candidate.fade_out = *seconds,
            AudioClipEdit::Create { .. } | AudioClipEdit::Paste { .. } => {
                unreachable!("creation is handled by the score")
            }
        }
        let (start, duration) = candidate.track_edit_bounds(clock, playback)?;
        candidate.validate_output(start, duration, playback.unwrap_or(&clock.tempo))?;
        Ok(candidate)
    }

    pub(in crate::project) fn replacement_at(
        &self,
        destination: &Self,
        context: &TimeContext,
        playback: Option<&crate::time::TempoMap>,
        old_duration: f64,
    ) -> Result<(Self, f64), EditError> {
        let mut candidate = self.clone();
        candidate.start = destination.start;
        if candidate.excerpt.is_none() {
            candidate.duration = destination.duration;
        }
        let (start, duration) = candidate.track_edit_bounds(context, playback)?;
        // An Original excerpt follows playback tempo, but a plain seconds
        // duration follows project time. Equal authored units can still resize.
        // Compare endpoints. For a bounded target, computing (end - start)
        // may lose a fraction of a beat even when its end is identical.
        if candidate.excerpt.is_none() && start + duration != start + old_duration {
            return Err(EditError::InvalidAudioClipGeometry);
        }
        let clock = playback.unwrap_or(&context.tempo);
        candidate.validate_output(start, duration, clock)?;
        let source_end = candidate.excerpt_end().unwrap_or_else(|| {
            candidate.file_start
                + (clock.beats_to_seconds(start + duration) - clock.beats_to_seconds(start))
        });
        if candidate.file_start < 0.
            || !source_end.is_finite()
            || candidate.recording_duration_seconds().is_some_and(|limit| {
                candidate.file_start >= limit
                    || ((candidate.excerpt.is_some() || !candidate.looping)
                        && source_end > limit + 1e-9)
            })
        {
            return Err(EditError::InvalidAudioClipGeometry);
        }
        Ok((candidate, duration))
    }

    fn validate_output(
        &self,
        start: f64,
        duration: f64,
        clock: &crate::time::TempoMap,
    ) -> Result<(), EditError> {
        // Original excerpts save their exact source span. The XML loader
        // checks that span with its duration tolerance.
        let (output, fade_tolerance) = match self.original_excerpt_seconds() {
            Some(seconds) => (seconds, super::settings::duration_tolerance(seconds)),
            None => (
                clock.beats_to_seconds(start + duration) - clock.beats_to_seconds(start),
                1e-9,
            ),
        };
        if !output.is_finite() || output <= 0. {
            return Err(EditError::InvalidAudioClipGeometry);
        }
        if !self.fade_in.is_finite()
            || !self.fade_out.is_finite()
            || self.fade_in < 0.
            || self.fade_out < 0.
            || self.fade_in + self.fade_out > output + fade_tolerance
        {
            return Err(EditError::InvalidAudioClipFades);
        }
        Ok(())
    }

    pub(in crate::project) fn plan_track_move(
        &self,
        beat: f64,
        context: &TimeContext,
        playback: Option<&crate::time::TempoMap>,
    ) -> Result<(TimeValue, f64, f64), EditError> {
        let mut candidate = self.clone();
        if beat != self.track_edit_bounds(context, playback)?.0 {
            candidate.start = start_at(self.start, beat, context)?;
        }
        let (start, duration) = candidate.track_edit_bounds(context, playback)?;
        candidate.validate_output(start, duration, playback.unwrap_or(&context.tempo))?;
        Ok((candidate.start, start, duration))
    }

    fn excerpt_end(&self) -> Option<f64> {
        self.excerpt.as_ref().map(Excerpt::source_end_seconds)
    }

    fn source_limit(&self) -> Option<f64> {
        self.recording_duration_seconds()
            .or_else(|| self.excerpt_end())
    }

    fn set_source_range(&mut self, start: f64, end: Option<f64>) -> Result<(), EditError> {
        let invalid = EditError::InvalidAudioClipGeometry;
        if !start.is_finite() || start < 0. {
            return Err(invalid);
        }
        let limit = self.source_limit();
        if end.is_none() && self.excerpt.is_none() && self.looping {
            if limit.is_some_and(|limit| start >= limit) {
                return Err(invalid);
            }
            self.file_start = start;
            return Ok(());
        }
        let mut end = end
            .or_else(|| self.excerpt_end())
            .or(limit)
            .ok_or(invalid)?;
        if !end.is_finite() {
            return Err(invalid);
        }
        if let Some(limit) = limit {
            // Allow a rounded editor value to name the exact recording end.
            if end > limit + 1e-6 {
                return Err(invalid);
            }
            end = end.min(limit);
        }
        if end <= start {
            return Err(invalid);
        }
        self.file_start = start;
        let excerpt = self.excerpt.get_or_insert_with(|| Excerpt::original(end));
        self.duration = excerpt.set_source_end(start, end);
        Ok(())
    }

    fn set_duration_seconds(&mut self, seconds: f64) -> Result<(), EditError> {
        let invalid = EditError::InvalidAudioClipGeometry;
        let Some(excerpt) = self.excerpt.as_ref() else {
            return Err(invalid);
        };
        let Some(previous) = excerpt.original_length(self.file_start) else {
            return Err(invalid);
        };
        if !seconds.is_finite() || seconds <= 0. {
            return Err(invalid);
        }
        if seconds == previous {
            return Ok(());
        }
        let end = excerpt.source_end_seconds();
        let reverse = self.processing.reverse();
        let available = if reverse {
            end
        } else {
            self.source_limit().unwrap_or(end) - self.file_start
        };
        if seconds > available + 1e-6 {
            return Err(invalid);
        }
        let seconds = seconds.min(available);
        if reverse {
            self.set_source_range(end - seconds, Some(end))
        } else {
            self.set_source_range(self.file_start, Some(self.file_start + seconds))
        }
    }

    fn fit_mode(&self) -> AudioClipSpeedMode {
        if self
            .excerpt
            .as_ref()
            .is_some_and(|excerpt| excerpt.mode() == AudioClipSpeedMode::Repitch)
        {
            AudioClipSpeedMode::Repitch
        } else {
            AudioClipSpeedMode::Sync
        }
    }

    fn apply_speed(
        &mut self,
        mode: AudioClipSpeedMode,
        calibration: Calibration,
    ) -> Result<(), EditError> {
        let end = self
            .excerpt_end()
            .or_else(|| self.recording_duration_seconds())
            .ok_or(EditError::InvalidAudioClipSpeed)?;
        if !matches!(calibration, Calibration::Retain) {
            self.set_source_range(self.file_start, Some(end))?;
        }
        let excerpt = self.excerpt.get_or_insert_with(|| Excerpt::original(end));
        self.duration = excerpt
            .set_mode(self.file_start, mode, calibration)
            .ok_or(EditError::InvalidAudioClipSpeed)?;
        Ok(())
    }

    pub(in crate::project) fn track_edit_bounds(
        &self,
        clock: &TimeContext,
        playback: Option<&crate::time::TempoMap>,
    ) -> Result<(f64, f64), EditError> {
        let (start, duration) = self
            .track_bounds(clock, playback)
            .map_err(|_| EditError::InvalidAudioClipGeometry)?;
        if start < 0.
            || duration <= 0.
            || !start.is_finite()
            || !(start + duration).is_finite()
            || start + duration <= start
        {
            return Err(EditError::InvalidAudioClipGeometry);
        }
        Ok((start, duration))
    }

    fn trim(
        &mut self,
        old_start: f64,
        old_end: f64,
        start: f64,
        end: f64,
        clock: &TimeContext,
        playback: Option<&crate::time::TempoMap>,
    ) -> Result<(), EditError> {
        if !start.is_finite() || !end.is_finite() || start < 0. || end <= start {
            return Err(EditError::InvalidAudioClipGeometry);
        }
        let duration_known = self.audio_duration > 0.;
        // Without a recording length, the existing pass bounds the trim.
        if !duration_known && (start < old_start || end > old_end) {
            return Err(EditError::InvalidAudioClipGeometry);
        }
        let seconds = |beat| playback.unwrap_or(&clock.tempo).beats_to_seconds(beat);
        if let Some(excerpt) = &mut self.excerpt {
            let beginning =
                excerpt.source_delta(start - old_start, seconds(start) - seconds(old_start));
            let ending = excerpt.source_delta(end - old_end, seconds(end) - seconds(old_end));
            let (source_start, source_end) = if self.processing.reverse() {
                (
                    self.file_start - ending,
                    excerpt.source_end_seconds() - beginning,
                )
            } else {
                (
                    self.file_start + beginning,
                    excerpt.source_end_seconds() + ending,
                )
            };
            if !source_start.is_finite()
                || !source_end.is_finite()
                || source_start < -1e-9
                || (duration_known && source_end > self.audio_duration + 1e-9)
            {
                return Err(EditError::InvalidAudioClipGeometry);
            }
            let source_start = source_start.max(0.);
            let source_end = if duration_known {
                source_end.min(self.audio_duration)
            } else {
                source_end
            };
            if source_start >= source_end {
                return Err(EditError::InvalidAudioClipGeometry);
            }
            self.file_start = source_start;
            self.duration = excerpt.set_source_end(source_start, source_end);
        } else {
            let delta = seconds(start) - seconds(old_start);
            let offset = self.file_start + delta;
            let length = seconds(end) - seconds(start);
            let wraps = self.looping && duration_known;
            if !offset.is_finite()
                || !length.is_finite()
                || (!wraps && offset < -1e-9)
                || (duration_known && !self.looping && offset + length > self.audio_duration + 1e-9)
            {
                return Err(EditError::InvalidAudioClipGeometry);
            }
            self.file_start = if wraps && delta != 0. {
                offset.rem_euclid(self.audio_duration)
            } else {
                offset.max(0.)
            };
            self.duration =
                authored_time_for_beat(end - start, time_base(self.duration), true, clock)
                    .map_err(|_| EditError::InvalidAudioClipGeometry)?;
        }
        Ok(())
    }
}

fn position(value: TimeValue, clock: &TimeContext) -> Result<f64, EditError> {
    clock
        .resolve(TimeInput::Position(TimePosition(value)), None)
        .map(|position| position.beats)
        .map_err(|_| EditError::InvalidAudioClipGeometry)
}

fn start_at(old: TimeValue, beat: f64, clock: &TimeContext) -> Result<TimeValue, EditError> {
    if beat < 0. || !beat.is_finite() {
        return Err(EditError::InvalidAudioClipGeometry);
    }
    authored_time_for_beat(beat, time_base(old), false, clock)
        .map_err(|_| EditError::InvalidAudioClipGeometry)
}

fn check_media(path: &str, channels: u32, duration: f64) -> Result<(), EditError> {
    if path.trim().is_empty()
        || !valid_text(path)
        || !matches!(channels, 1 | 2)
        || !duration.is_finite()
        || duration <= 0.
    {
        Err(EditError::InvalidAudioClipMedia)
    } else {
        Ok(())
    }
}

impl ProjectDocument {
    pub fn audio_clip_patch(&self, target: String, op: AudioClipEdit) -> AudioClipPatch {
        AudioClipPatch {
            document: self.document.clone(),
            revision: self.revision,
            target,
            op,
        }
    }
}
