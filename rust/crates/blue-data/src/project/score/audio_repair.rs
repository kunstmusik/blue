//! Project-wide media repair. Match exact authored paths and retain only
//! displaced values for the linear inverse.
use super::{Content, Group, Object};
use crate::project::{
    AudioClipEdit, BlueData, ChangeKind, EditError, ProjectDocument,
    audio_clip::AudioClip,
    clips::Item,
    operation::{named, named_list, named_patch},
    xml::valid_text,
};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

#[derive(Retained, Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AudioRepairReplacement {
    pub original_path: String,
    pub replacement_path: String,
    pub channels: u32,
    pub duration_seconds: f64,
}

#[derive(Retained, Clone, Debug)]
pub struct AudioRepairPatch {
    pub(super) document: String,
    pub(super) revision: u32,
    pub(super) replacements: Vec<AudioRepairReplacement>,
}

named_patch! { AudioRepairPatch {
    #[serde(deserialize_with = "named_list")]
    replacements: Vec<AudioRepairReplacement>,
} }

impl AudioRepairPatch {
    pub(in crate::project) fn into_parts(self) -> (String, u32, AudioRepairAction) {
        (
            self.document,
            self.revision,
            AudioRepairAction::Edit(self.replacements),
        )
    }
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum AudioRepairAction {
    Edit(Vec<AudioRepairReplacement>),
    Restore(Vec<(usize, Stored)>),
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum Stored {
    File(String),
    Clip(Box<AudioClip>),
}

enum Slot<'a> {
    File(&'a mut String),
    Frozen(&'a mut String, Option<i64>),
    Clip(&'a mut AudioClip),
}

impl Slot<'_> {
    fn path(&self) -> &str {
        match self {
            Self::File(path) | Self::Frozen(path, _) => path,
            Self::Clip(clip) => clip.file(),
        }
    }

    fn replace(self, value: &mut Stored) {
        match (self, value) {
            (Self::File(path) | Self::Frozen(path, _), Stored::File(previous)) => {
                std::mem::swap(path, previous)
            }
            (Self::Clip(clip), Stored::Clip(previous)) => std::mem::swap(clip, previous.as_mut()),
            _ => unreachable!("the linear history index preserves the media slot type"),
        }
    }
}

impl ProjectDocument {
    /// First-seen references from the Score, library, Clips and Blue Live.
    /// Include disabled cells and sources that Unfreeze would restore.
    pub fn repairable_audio_paths(&self) -> Vec<String> {
        fn collect<'a>(object: &'a Object, add: &mut impl FnMut(&'a str)) {
            match &object.content {
                Content::Audio { file, .. } => add(file),
                Content::Frozen { file, original, .. } => {
                    add(file);
                    if let Some(original) = original {
                        collect(original, add);
                    }
                }
                Content::Poly(poly) => {
                    for child in poly.layers.iter().flat_map(|layer| &layer.objects) {
                        collect(child, add);
                    }
                }
                _ => {}
            }
        }

        let Some(project) = self.project() else {
            return Vec::new();
        };
        let mut seen = HashSet::new();
        let mut paths = Vec::new();
        let mut add = |file: &str| {
            if !file.trim().is_empty() && seen.insert(file.to_owned()) {
                paths.push(file.to_owned());
            }
        };
        for group in &project.score.groups {
            match group {
                Group::Poly(object) => collect(object, &mut add),
                Group::Tracks { layers, .. } => {
                    for layer in layers {
                        let mut audio = layer.audio.iter().peekable();
                        for (index, object) in layer.objects.iter().enumerate() {
                            while let Some((_, clip)) =
                                audio.next_if(|(before, _)| *before == index)
                            {
                                add(clip.file());
                            }
                            collect(object, &mut add);
                        }
                        for (_, clip) in audio {
                            add(clip.file());
                        }
                    }
                }
                Group::Patterns(group) => {
                    for row in &group.rows {
                        collect(&row.object, &mut add);
                    }
                }
            }
        }
        for (_, object) in &project.score.library {
            collect(object, &mut add);
        }
        if let Some(clips) = &project.clips {
            for item in clips.owned_items() {
                match item {
                    Item::Audio(clip) => add(clip.file()),
                    Item::Sound(object) => collect(object, &mut add),
                }
            }
        }
        for sound in project.live.sounds() {
            collect(sound, &mut add);
        }
        paths
    }

    pub fn audio_repair_patch(
        &self,
        replacements: Vec<AudioRepairReplacement>,
    ) -> AudioRepairPatch {
        AudioRepairPatch {
            document: self.document.clone(),
            revision: self.revision,
            replacements,
        }
    }

    pub(in crate::project) fn swap_audio_repair(
        &mut self,
        action: &mut AudioRepairAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        if let AudioRepairAction::Edit(replacements) = action {
            let mut mappings = HashMap::new();
            for replacement in replacements.iter() {
                if replacement.original_path.trim().is_empty()
                    || !valid_text(&replacement.replacement_path)
                    || replacement.replacement_path.trim().is_empty()
                    || !matches!(replacement.channels, 1 | 2)
                    || !replacement.duration_seconds.is_finite()
                    || replacement.duration_seconds <= 0.
                    || mappings
                        .insert(replacement.original_path.as_str(), replacement)
                        .is_some()
                {
                    return Err(EditError::InvalidAudioRepair);
                }
            }
            let playback = project.track_audio_clock();
            let clock = project.score.context.clone();
            let mut prepared = Vec::new();
            let mut matched = HashSet::new();
            let mut index = 0;
            let result = visit_slots(project, &mut |slot| {
                let position = index;
                index += 1;
                let Some(replacement) = mappings.get(slot.path()) else {
                    return Ok(());
                };
                matched.insert(replacement.original_path.as_str());
                if let Slot::Frozen(_, channels) = &slot
                    && *channels != Some(i64::from(replacement.channels))
                {
                    return Err(EditError::FrozenMediaChannels);
                }
                if replacement.replacement_path != slot.path() {
                    let candidate = match slot {
                        Slot::File(_) | Slot::Frozen(_, _) => {
                            Stored::File(replacement.replacement_path.clone())
                        }
                        Slot::Clip(clip) => Stored::Clip(Box::new(clip.edited(
                            &AudioClipEdit::Relink {
                                path: replacement.replacement_path.clone(),
                                channels: replacement.channels,
                                duration_seconds: replacement.duration_seconds,
                            },
                            &clock,
                            playback.as_ref(),
                        )?)),
                    };
                    prepared.push((position, candidate));
                }
                Ok(())
            });
            result?;
            if matched.len() != mappings.len() {
                return Err(EditError::InvalidAudioRepair);
            }
            if prepared.is_empty() {
                return Ok(None);
            }
            *action = AudioRepairAction::Restore(prepared);
        }
        let AudioRepairAction::Restore(stored) = action else {
            unreachable!("validated or replayed media replacement")
        };
        let mut entries = stored.iter_mut().peekable();
        let mut index = 0;
        visit_slots(project, &mut |slot| {
            if let Some((_, replacement)) = entries.next_if(|entry| entry.0 == index) {
                slot.replace(replacement);
            }
            index += 1;
            Ok(())
        })?;
        debug_assert!(entries.next().is_none());
        Ok(Some(ChangeKind::AudioAssetsRelinked))
    }
}

fn visit_slots(
    project: &mut BlueData,
    visit: &mut impl FnMut(Slot<'_>) -> Result<(), EditError>,
) -> Result<(), EditError> {
    fn walk(
        object: &mut Object,
        visit: &mut impl FnMut(Slot<'_>) -> Result<(), EditError>,
    ) -> Result<(), EditError> {
        match &mut object.content {
            Content::Audio { file, .. } => visit(Slot::File(file))?,
            Content::Frozen {
                file,
                channels,
                original,
            } => {
                visit(Slot::Frozen(file, *channels))?;
                if let Some(original) = original {
                    walk(original, visit)?;
                }
            }
            Content::Poly(poly) => {
                for child in poly.layers.iter_mut().flat_map(|layer| &mut layer.objects) {
                    walk(child, visit)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    for group in &mut project.score.groups {
        match group {
            Group::Poly(object) => walk(object, visit)?,
            Group::Tracks { layers, .. } => {
                for layer in layers {
                    for (_, clip) in &mut layer.audio {
                        visit(Slot::Clip(clip))?;
                    }
                    for object in &mut layer.objects {
                        walk(object, visit)?;
                    }
                }
            }
            Group::Patterns(group) => {
                for row in &mut group.rows {
                    walk(&mut row.object, visit)?;
                }
            }
        }
    }
    for (_, object) in &mut project.score.library {
        walk(object, visit)?;
    }
    if let Some(clips) = &mut project.clips {
        for item in clips.owned_items_mut() {
            match item {
                Item::Audio(clip) => visit(Slot::Clip(clip))?,
                Item::Sound(object) => walk(object, visit)?,
            }
        }
    }
    for sound in project.live.sounds_mut() {
        walk(sound, visit)?;
    }
    Ok(())
}
