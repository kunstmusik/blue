//! Revision-bound edits of a single Track AudioClip.
use super::{AudioClip, AudioClipSpeedMode, Excerpt};
use crate::{
    project::{
        ChangeKind, EditError, ProjectDocument,
        editing::identity::{DetachedKeys, NodeId},
        operation::{named, named_patch},
        timing::{authored_time_for_beat, time_base},
        xml::valid_text,
    },
    time::{TimeContext, TimeInput, TimePosition, TimeValue},
};
use serde::{Deserialize, Serialize};

// Only string names are valid on the document wire, even inside a tagged edit.
fn speed_mode_name<'de, D: serde::Deserializer<'de>>(d: D) -> Result<AudioClipSpeedMode, D::Error> {
    use serde::de::IntoDeserializer;
    AudioClipSpeedMode::deserialize(String::deserialize(d)?.into_deserializer())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    Move {
        start_beat: f64,
    },
    TrimLeft {
        start_beat: f64,
    },
    TrimRight {
        end_beat: f64,
    },
    FitToBeats {
        beats: f64,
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
            Self::Relink { .. } => "Replace Audio Clip File",
            Self::Move { .. } => "Move Audio Clip",
            Self::TrimLeft { .. } | Self::TrimRight { .. } => "Trim Audio Clip",
            Self::FitToBeats { .. } => "Fit Audio Clip to Beats",
            Self::SetSpeedMode { .. } => "Change Audio Clip Speed Mode",
            Self::FadeIn { .. } => "Edit Audio Clip Fade In",
            Self::FadeOut { .. } => "Edit Audio Clip Fade Out",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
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

#[derive(Clone, Debug)]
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
}

impl AudioClipAction {
    pub(in crate::project) fn swap(
        &mut self,
        clip: &mut AudioClip,
        clock: &TimeContext,
    ) -> Result<Option<ChangeKind>, EditError> {
        let (replacement, media_change) = match self {
            Self::Edit(edit) => (
                clip.edited(edit, clock)?,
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
    pub(in crate::project) fn from_audio_edit(edit: &AudioClipEdit) -> Result<Self, EditError> {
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
    ) -> Result<Self, EditError> {
        let mut candidate = self.clone();
        match edit {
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
            AudioClipEdit::Move { start_beat } => {
                let (start, _) = self.edit_bounds(clock)?;
                if *start_beat == start {
                    return Ok(candidate);
                }
                candidate.start = start_at(self.start, *start_beat, clock)?;
            }
            AudioClipEdit::TrimLeft { start_beat } => {
                let (start, duration) = self.edit_bounds(clock)?;
                let end = start + duration;
                if *start_beat == start {
                    return Ok(candidate);
                }
                candidate.start = start_at(self.start, *start_beat, clock)?;
                let new_start = position(candidate.start, clock)?;
                candidate.trim(start, end, new_start, end, clock)?;
            }
            AudioClipEdit::TrimRight { end_beat } => {
                let (start, duration) = self.edit_bounds(clock)?;
                let end = start + duration;
                if *end_beat == end {
                    return Ok(candidate);
                }
                candidate.trim(start, end, start, *end_beat, clock)?;
            }
            AudioClipEdit::FitToBeats { beats } => {
                let mode = if self
                    .excerpt
                    .as_ref()
                    .is_some_and(|excerpt| excerpt.mode() == AudioClipSpeedMode::Repitch)
                {
                    AudioClipSpeedMode::Repitch
                } else {
                    AudioClipSpeedMode::Sync
                };
                candidate.apply_speed(mode, Some(*beats))?;
            }
            AudioClipEdit::SetSpeedMode { mode } => {
                if self
                    .excerpt
                    .as_ref()
                    .map_or(AudioClipSpeedMode::Original, Excerpt::mode)
                    == *mode
                {
                    return Ok(candidate);
                }
                candidate.apply_speed(*mode, None)?;
            }
            AudioClipEdit::FadeIn { seconds } => candidate.fade_in = *seconds,
            AudioClipEdit::FadeOut { seconds } => candidate.fade_out = *seconds,
            AudioClipEdit::Create { .. } => unreachable!("creation is handled by the score"),
        }
        let (start, duration) = candidate.edit_bounds(clock)?;
        let output = clock.seconds_at_beat(start + duration) - clock.seconds_at_beat(start);
        if !output.is_finite() || output <= 0. {
            return Err(EditError::InvalidAudioClipGeometry);
        }
        if !candidate.fade_in.is_finite()
            || !candidate.fade_out.is_finite()
            || candidate.fade_in < 0.
            || candidate.fade_out < 0.
            || candidate.fade_in + candidate.fade_out > output + 1e-9
        {
            return Err(EditError::InvalidAudioClipFades);
        }
        Ok(candidate)
    }

    fn apply_speed(
        &mut self,
        mode: AudioClipSpeedMode,
        beats: Option<f64>,
    ) -> Result<(), EditError> {
        let excerpt = self
            .excerpt
            .as_mut()
            .ok_or(EditError::InvalidAudioClipSpeed)?;
        self.duration = excerpt
            .set_mode(self.file_start, mode, beats)
            .ok_or(EditError::InvalidAudioClipSpeed)?;
        Ok(())
    }

    pub(in crate::project) fn edit_bounds(
        &self,
        clock: &TimeContext,
    ) -> Result<(f64, f64), EditError> {
        let (start, duration) = self
            .bounds(clock)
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
    ) -> Result<(), EditError> {
        if !start.is_finite() || !end.is_finite() || start < 0. || end <= start {
            return Err(EditError::InvalidAudioClipGeometry);
        }
        let duration_known = self.audio_duration > 0.;
        // Without a recording length, the existing pass bounds the trim.
        if !duration_known && (start < old_start || end > old_end) {
            return Err(EditError::InvalidAudioClipGeometry);
        }
        let seconds = |beat| clock.seconds_at_beat(beat);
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
