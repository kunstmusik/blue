//! Track layout uses authored references and host-provided counts.
mod placement;
use super::{
    Group, Score, SoundLayer,
    nodes::{ScoreNode, ScoreNodeKind},
};
use crate::project::{
    BlueData, ChangeKind, EditError, ProjectDocument, SelectionChange,
    audio_clip::{AudioClip, AudioClipAction, AudioClipEdit, AudioClipMediaView},
    clips::Item,
    editing::{identity::Kind, target_key},
    mixer::Entry,
};
use crate::time::TimeValue;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// The authored timing and source of one placed Track clip.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackClipDetails {
    pub start: TimeValue,
    pub duration: TimeValue,
    pub elapsed_seconds: Option<f64>,
    /// The persisted recording length. A legacy zero means it is unknown.
    pub recording_duration_seconds: Option<f64>,
    pub media: AudioClipMediaView,
}

impl ProjectDocument {
    pub fn track_clip_details(&self, target: &str) -> Option<TrackClipDetails> {
        let (_, path) = self.placed_clip_address(target).ok()?;
        let score = &self.project()?.score;
        let clip = score.placed_clip(&path)?;
        let context = score.time_context();
        let (start, duration) = clip.authored_placement();
        let elapsed_seconds = clip.bounds(context).ok().map(|(beat, length)| {
            context.seconds_at_beat(beat + length) - context.seconds_at_beat(beat)
        });
        Some(TrackClipDetails {
            start,
            duration,
            elapsed_seconds: elapsed_seconds.filter(|value| value.is_finite() && *value >= 0.),
            recording_duration_seconds: clip.recording_duration_seconds(),
            media: clip.media_view(),
        })
    }

    /// Resolve one current Track placement, including a newly restored clip.
    pub fn audio_clip_path(&self, target: &str) -> Option<&str> {
        let (_, path) = self.placed_clip_address(target).ok()?;
        Some(self.project()?.score.placed_clip(&path)?.file())
    }

    pub fn preview_audio_clip(
        &self,
        target: &str,
        edit: &AudioClipEdit,
    ) -> Result<((f64, f64), AudioClipMediaView), EditError> {
        if matches!(
            edit,
            AudioClipEdit::Create { .. } | AudioClipEdit::Paste { .. }
        ) {
            return Err(EditError::InvalidClipTarget);
        }
        let (_, path) = self.placed_clip_address(target)?;
        if let AudioClipEdit::MoveToTrack { layer, .. } = edit {
            self.audio_clip_destination(layer)?;
        }
        let score = &self.project().ok_or(EditError::NoProject)?.score;
        let context = score.time_context();
        let clip = score
            .placed_clip(&path)
            .ok_or(EditError::MissingClipTarget)?;
        let replacement = clip.edited(edit, context)?;
        Ok((replacement.edit_bounds(context)?, replacement.media_view()))
    }

    pub(in crate::project) fn swap_audio_clip(
        &mut self,
        target: &str,
        action: &mut AudioClipAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        if matches!(
            action,
            AudioClipAction::Edit(AudioClipEdit::MoveToTrack { .. })
                | AudioClipAction::Relocate { .. }
        ) {
            return self.relocate_audio_clip(target, action);
        }
        let document = Arc::from(self.document.as_str());
        let fresh = matches!(
            action,
            AudioClipAction::Edit(AudioClipEdit::Create { .. } | AudioClipEdit::Paste { .. })
        );
        let (track, keys, clip) = match action {
            AudioClipAction::Edit(
                edit @ (AudioClipEdit::Create { .. } | AudioClipEdit::Paste { .. }),
            ) => {
                let score = &self.project().ok_or(EditError::NoProject)?.score;
                let track = target
                    .strip_prefix("layer:")
                    .and_then(|id| target_key(&self.document, id))
                    .ok_or(EditError::InvalidLayerTarget)?;
                let path = self
                    .identities
                    .score_path(track, Kind::Layer)
                    .ok_or(EditError::MissingLayerTarget)?;
                if !matches!(path.as_slice(), [group, _] if matches!(score.groups.get(*group), Some(Group::Tracks { .. })))
                {
                    return Err(EditError::InvalidLayerTarget);
                }
                let clip = AudioClip::from_audio_edit(edit)?;
                clip.edit_bounds(score.time_context())?;
                let keys =
                    self.identities
                        .allocate_score_branch(ScoreNode(ScoreNodeKind::Clip {
                            clip: &clip,
                            slot: 0,
                        }))?;
                (track, keys, Box::new(clip))
            }
            AudioClipAction::Reinsert { track, keys, clip } => (*track, keys.clone(), clip.clone()),
            AudioClipAction::Remove { track, key } => {
                let project = self.current.as_mut().ok_or(EditError::NoProject)?;
                let (keys, clip, target) = project.score.detach_clip_copy(
                    &mut self.identities,
                    &document,
                    *track,
                    *key,
                    true,
                );
                let Item::Audio(clip) = clip else {
                    unreachable!("history owns an AudioClip")
                };
                *action = AudioClipAction::Reinsert {
                    track: *track,
                    keys,
                    clip,
                };
                self.identities.debug_validate(project);
                return Ok(Some(ChangeKind::Selection(SelectionChange::Removed {
                    targets: vec![target],
                })));
            }
            _ => {
                let (_, path) = self.placed_clip_address(target)?;
                let project = self.current.as_mut().ok_or(EditError::NoProject)?;
                let clock = project.score.context.clone();
                let clip = project
                    .score
                    .placed_clip_mut(&path)
                    .ok_or(EditError::MissingClipTarget)?;
                return action.swap(clip, &clock);
            }
        };
        let key = keys.id();
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let target = project.score.append_clip_copy(
            &mut self.identities,
            &document,
            track,
            keys,
            Item::Audio(clip),
        );
        if fresh && project.checked_save_xml().is_err() {
            project
                .score
                .detach_clip_copy(&mut self.identities, &document, track, key, true);
            self.identities.debug_validate(project);
            return Err(EditError::InvalidAudioClipGeometry);
        }
        self.identities.debug_validate(project);
        *action = AudioClipAction::Remove { track, key };
        Ok(Some(ChangeKind::Selection(SelectionChange::Added {
            targets: vec![target],
        })))
    }

    /// Distinct authored Track audio paths in score order.
    pub fn track_audio_paths(&self) -> Vec<String> {
        let Some(project) = self.project() else {
            return Vec::new();
        };
        let mut seen = HashSet::new();
        project
            .score
            .track_layers()
            .flat_map(|layer| &layer.audio)
            .map(|(_, clip)| clip.file())
            .filter(|path| seen.insert(*path))
            .map(str::to_owned)
            .collect()
    }

    /// Linked source-strip associations whose signal is known to be mono.
    /// A missing or unsupported host observation counts as unknown.
    pub fn mono_track_associations(&self, channels: &HashMap<String, u32>) -> HashSet<String> {
        self.project()
            .map(|project| project.mono_track_associations(channels))
            .unwrap_or_default()
    }
}

impl BlueData {
    pub(in crate::project) fn mono_track_associations(
        &self,
        channels: &HashMap<String, u32>,
    ) -> HashSet<String> {
        if channels.is_empty() {
            return HashSet::new();
        }
        let tracks: HashMap<_, _> = self
            .score
            .track_layers()
            .filter_map(|layer| Some((layer.id.as_deref()?, layer)))
            .collect();
        let mut seen = HashSet::new();
        let mut mono = HashSet::new();
        for channel in &self.mixer.sources {
            let id = channel.association.as_str();
            if !seen.insert(id) {
                // An ambiguous association cannot guarantee one mono source.
                mono.remove(id);
                continue;
            }
            if channel
                .chains
                .iter()
                .flatten()
                .any(|entry| matches!(entry, Entry::Effect(effect) if effect.enabled))
            {
                continue;
            }
            if tracks.get(id).is_some_and(|layer| {
                layer.objects.is_empty()
                    && !layer.audio.is_empty()
                    && layer.audio.iter().all(|(_, clip)| {
                        let path = clip.file();
                        channels.get(path).or_else(|| {
                            channels
                                .get(&path.replace('\\', "/"))
                                .or_else(|| channels.get(&path.replace('/', "\\")))
                        }) == Some(&1)
                    })
            }) {
                mono.insert(id.to_owned());
            }
        }
        mono
    }
}

impl Score {
    fn track_layers(&self) -> impl Iterator<Item = &SoundLayer> {
        self.groups
            .iter()
            .filter_map(|group| match group {
                Group::Tracks { layers, .. } => Some(layers),
                _ => None,
            })
            .flatten()
    }
}
