//! Score AudioClip media relinking preserves the authored excerpt and placement.
use super::AudioClip;
use crate::project::{
    ChangeKind, EditError, ProjectDocument,
    operation::{named, named_patch},
    xml::valid_text,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum AudioClipEdit {
    Relink {
        path: String,
        channels: u32,
        duration_seconds: f64,
    },
}

impl AudioClipEdit {
    pub fn relink_path(&self) -> Option<&str> {
        match self {
            Self::Relink { path, .. } => Some(path),
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Relink { .. } => "Replace Audio Clip File",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AudioClipPatch {
    pub document: String,
    pub revision: u32,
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
    RestoreMedia(MediaFields),
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::project) struct MediaFields {
    path: String,
    channels: i64,
    duration_seconds: f64,
}

impl AudioClipAction {
    pub(in crate::project) fn swap(
        &mut self,
        clip: &mut AudioClip,
    ) -> Result<Option<ChangeKind>, EditError> {
        let media = match self {
            Self::Edit(AudioClipEdit::Relink {
                path,
                channels,
                duration_seconds,
            }) => {
                if path.trim().is_empty()
                    || !valid_text(path)
                    || !matches!(channels, 1 | 2)
                    || !duration_seconds.is_finite()
                    || *duration_seconds <= 0.
                {
                    return Err(EditError::InvalidAudioClipMedia);
                }
                if clip.file_start >= *duration_seconds
                    || clip
                        .excerpt
                        .as_ref()
                        .is_some_and(|excerpt| excerpt.source_end_seconds() > *duration_seconds)
                {
                    return Err(EditError::AudioClipMediaTooShort);
                }
                MediaFields {
                    path: path.clone(),
                    channels: i64::from(*channels),
                    duration_seconds: *duration_seconds,
                }
            }
            Self::RestoreMedia(media) => media.clone(),
        };
        if clip.file == media.path
            && clip.channels == media.channels
            && clip.audio_duration == media.duration_seconds
        {
            return Ok(None);
        }
        let change = ChangeKind::AudioClipMedia {
            previous: clip.file.clone(),
            current: media.path.clone(),
        };
        *self = Self::RestoreMedia(MediaFields {
            path: std::mem::replace(&mut clip.file, media.path),
            channels: std::mem::replace(&mut clip.channels, media.channels),
            duration_seconds: std::mem::replace(&mut clip.audio_duration, media.duration_seconds),
        });
        Ok(Some(change))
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
