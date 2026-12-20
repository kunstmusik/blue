//! Track layout uses authored references and host-provided counts.
use super::{Group, Score, SoundLayer};
use crate::project::{
    BlueData, ChangeKind, EditError, ProjectDocument, audio_clip::AudioClipAction, mixer::Entry,
};
use std::collections::{HashMap, HashSet};

impl ProjectDocument {
    pub(in crate::project) fn swap_audio_clip(
        &mut self,
        target: &str,
        action: &mut AudioClipAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let (_, path) = self.placed_clip_address(target)?;
        let clip = self
            .current
            .as_mut()
            .ok_or(EditError::NoProject)?
            .score
            .placed_clip_mut(&path)
            .ok_or(EditError::MissingClipTarget)?;
        action.swap(clip)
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
