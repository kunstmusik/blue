//! Revision-bound edits of ordered processor chains and detached presets.
mod value;
pub use value::{NoteProcessor, NoteProcessorKind, NoteProcessorTuning};

use super::{
    super::{
        Content, Group, Object, Score,
        nodes::{ScoreNodeKind, ScoreNodeMut},
    },
    Chain,
};
use crate::project::{
    ChangeKind, EditError, ProjectDocument,
    editing::{identity::Kind, target_key},
    operation::{named, named_list, named_patch},
    valid_text,
};
use serde::{Deserialize, Serialize};
use std::{mem, sync::Arc};

#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum NoteProcessorTarget {
    #[serde(deserialize_with = "super::super::object_properties::empty_edit")]
    Score,
    Group {
        target: String,
    },
    Layer {
        target: String,
    },
    Placement {
        target: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NoteProcessorPreset {
    pub name: String,
    pub processors: Vec<NoteProcessor>,
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum NoteProcessorEdit {
    SavePreset {
        name: String,
        #[serde(deserialize_with = "named_list")]
        processors: Vec<NoteProcessor>,
    },
    Replace {
        #[serde(deserialize_with = "named_list")]
        processors: Vec<NoteProcessor>,
        #[serde(skip_serializing_if = "Option::is_none")]
        save_preset: Option<String>,
    },
}

impl NoteProcessorEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::SavePreset { .. } => "Save Note Processor Preset",
            Self::Replace { .. } => "Edit Note Processors",
        }
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
pub struct NoteProcessorPatch {
    pub document: String,
    pub revision: u32,
    pub target: NoteProcessorTarget,
    pub op: NoteProcessorEdit,
}

named_patch! { NoteProcessorPatch {
    #[serde(deserialize_with = "named")]
    target: NoteProcessorTarget,
    #[serde(deserialize_with = "named")]
    op: NoteProcessorEdit,
} }

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum NoteProcessorAction {
    Edit(NoteProcessorEdit),
    Restore(Arc<RestoredChains>),
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct RestoredChains {
    chain: Option<Chain>,
    preset: Option<PresetSwap>,
}

#[derive(Retained, Clone, Debug)]
struct PresetSwap {
    slot: usize,
    name: String,
    expected_present: bool,
    value: Option<Chain>,
}

impl PresetSwap {
    fn applicable(&self, presets: &[(String, Chain)]) -> bool {
        if self.expected_present {
            presets
                .get(self.slot)
                .is_some_and(|(name, _)| *name == self.name)
        } else {
            self.slot <= presets.len() && !presets.iter().any(|(name, _)| *name == self.name)
        }
    }

    fn swap(mut self, presets: &mut Vec<(String, Chain)>) -> Self {
        let next_present = self.value.is_some();
        let old = match (self.expected_present, self.value.take()) {
            (true, Some(new)) => Some(mem::replace(&mut presets[self.slot].1, new)),
            (true, None) => Some(presets.remove(self.slot).1),
            (false, Some(new)) => {
                presets.insert(self.slot, (self.name.clone(), new));
                None
            }
            (false, None) => None,
        };
        self.expected_present = next_present;
        self.value = old;
        self
    }
}

impl ProjectDocument {
    pub fn note_processor_chain(
        &self,
        target: &NoteProcessorTarget,
    ) -> Result<Vec<NoteProcessor>, EditError> {
        Ok(snapshot(self.processor_chain(target)?))
    }

    pub fn note_processor_count(&self, target: &NoteProcessorTarget) -> Result<usize, EditError> {
        Ok(self.processor_chain(target)?.0.len())
    }

    pub fn note_processor_presets(&self) -> Vec<NoteProcessorPreset> {
        self.project()
            .into_iter()
            .flat_map(|project| &project.score.presets)
            .map(|(name, chain)| NoteProcessorPreset {
                name: name.clone(),
                processors: snapshot(chain),
            })
            .collect()
    }

    pub fn note_processor_patch(
        &self,
        target: NoteProcessorTarget,
        op: NoteProcessorEdit,
    ) -> NoteProcessorPatch {
        NoteProcessorPatch {
            document: self.document.clone(),
            revision: self.revision,
            target,
            op,
        }
    }

    fn processor_chain(&self, target: &NoteProcessorTarget) -> Result<&Chain, EditError> {
        let score = &self.project().ok_or(EditError::NoProject)?.score;
        let path = self.note_processor_path(target)?;
        score.processor_chain(target, path.as_deref())
    }

    fn note_processor_path(
        &self,
        target: &NoteProcessorTarget,
    ) -> Result<Option<Vec<usize>>, EditError> {
        let (key, kind) = match target {
            NoteProcessorTarget::Score => return Ok(None),
            NoteProcessorTarget::Group { target } => {
                if let Some(id) = target.strip_prefix("group:") {
                    (Some(id), Kind::Group)
                } else {
                    (target.strip_prefix("placement:"), Kind::Placement)
                }
            }
            NoteProcessorTarget::Layer { target } => (target.strip_prefix("layer:"), Kind::Layer),
            NoteProcessorTarget::Placement { target } => {
                (target.strip_prefix("placement:"), Kind::Placement)
            }
        };
        let key = key
            .and_then(|id| target_key(&self.document, id))
            .ok_or(EditError::InvalidNoteProcessorTarget)?;
        self.identities
            .score_path(key, kind)
            .map(Some)
            .ok_or(EditError::MissingNoteProcessorTarget)
    }

    pub(in crate::project) fn swap_note_processors(
        &mut self,
        target: &NoteProcessorTarget,
        action: &mut NoteProcessorAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let path = self.note_processor_path(target)?;
        let score = &mut self.current.as_mut().ok_or(EditError::NoProject)?.score;
        let current = score.processor_chain(target, path.as_deref())?;
        let (chain, preset) = match action {
            NoteProcessorAction::Edit(op) => {
                let (processors, save_preset, replace) = match &*op {
                    NoteProcessorEdit::Replace {
                        processors,
                        save_preset,
                    } => (processors, save_preset.as_ref(), true),
                    NoteProcessorEdit::SavePreset { processors, name } => {
                        if processors.is_empty() {
                            return Err(EditError::EmptyNoteProcessorPreset);
                        }
                        (processors, Some(name), false)
                    }
                };
                let original = snapshot(current);
                let existing = if let Some(name) = save_preset {
                    if name.trim().is_empty() || !valid_text(name) {
                        return Err(EditError::InvalidNoteProcessorPresetName);
                    }
                    score.presets.iter().position(|(key, _)| key == name)
                } else {
                    None
                };
                let mut retained = Vec::new();
                // Preserve exact imported rows without permitting a new
                // out-of-range SubList or a new nonnumeric replacement.
                if processors.iter().any(|processor| {
                    processor.requires_retention() && !original.contains(processor)
                }) {
                    retained.extend(score.presets.iter().flat_map(|(_, chain)| snapshot(chain)));
                }
                let authored = Chain(
                    processors
                        .iter()
                        .enumerate()
                        .map(|(index, processor)| {
                            let preserved = processor.requires_retention()
                                && (original.contains(processor) || retained.contains(processor));
                            processor
                                .prepare(preserved)
                                .ok_or(EditError::InvalidNoteProcessor { index })
                        })
                        .collect::<Result<_, _>>()?,
                );
                // Different spellings of a signed seed can represent the same
                // stored value. A no-op must leave the redo branch available.
                let normalized = snapshot(&authored);
                let chain_changed = replace && normalized != original;
                let preset_changed = save_preset.is_some()
                    && existing.is_none_or(|slot| snapshot(&score.presets[slot].1) != normalized);
                if !chain_changed && !preset_changed {
                    return Ok(None);
                }
                if chain_changed
                    && let Some((_, parent)) = path.as_deref().and_then(<[usize]>::split_last)
                    && !parent.is_empty()
                    && !score.accepts_phrase_depth(parent, authored.phrase_xml_depth())
                {
                    return Err(EditError::NoteProcessorXmlLimit);
                }
                let preset = save_preset
                    .filter(|_| preset_changed)
                    .map(|name| PresetSwap {
                        slot: existing.unwrap_or(score.presets.len()),
                        name: name.clone(),
                        expected_present: existing.is_some(),
                        value: Some(authored.clone()),
                    });
                (chain_changed.then_some(authored), preset)
            }
            NoteProcessorAction::Restore(restored) => {
                (restored.chain.clone(), restored.preset.clone())
            }
        };
        if preset
            .as_ref()
            .is_some_and(|preset| !preset.applicable(&score.presets))
        {
            return Err(EditError::HistoryStateMismatch);
        }
        let chain = if let Some(chain) = chain {
            let destination = score.processor_chain_mut(target, path.as_deref())?;
            Some(mem::replace(destination, chain))
        } else {
            None
        };
        let preset = preset.map(|preset| preset.swap(&mut score.presets));
        *action = NoteProcessorAction::Restore(Arc::new(RestoredChains { chain, preset }));
        Ok(Some(ChangeKind::NoteProcessors))
    }
}

fn snapshot(chain: &Chain) -> Vec<NoteProcessor> {
    chain.0.iter().map(NoteProcessor::snapshot).collect()
}

fn group_placement(object: &Object) -> bool {
    matches!(object.content, Content::Poly(_))
}

fn eligible_placement(object: &Object) -> bool {
    match &object.content {
        Content::Comment(_)
        | Content::EmbeddedCsd(_)
        | Content::Audio { .. }
        | Content::Frozen { .. }
        | Content::Lines(_)
        | Content::Zak { .. } => false,
        Content::Machine(machine) => machine.output != "AUDIO",
        _ => true,
    }
}

impl Score {
    fn processor_chain(
        &self,
        target: &NoteProcessorTarget,
        path: Option<&[usize]>,
    ) -> Result<&Chain, EditError> {
        let Some(path) = path else {
            return Ok(&self.chain);
        };
        use NoteProcessorTarget as T;
        let node = self
            .node(path)
            .ok_or(EditError::MissingNoteProcessorTarget)?;
        Ok(match (target, node.0) {
            (T::Group { .. }, ScoreNodeKind::Group(Group::Poly(object))) => &object.basic.chain,
            (T::Group { .. }, ScoreNodeKind::Group(Group::Patterns(patterns))) => &patterns.chain,
            (T::Group { .. }, ScoreNodeKind::Placement(object)) if group_placement(object) => {
                &object.basic.chain
            }
            (T::Layer { .. }, ScoreNodeKind::Layer(layer)) => &layer.chain,
            (T::Placement { .. }, ScoreNodeKind::Placement(object))
                if !self.in_pattern_group(path) && eligible_placement(object) =>
            {
                &object.basic.chain
            }
            _ => return Err(EditError::UnsupportedNoteProcessorTarget),
        })
    }

    fn processor_chain_mut(
        &mut self,
        target: &NoteProcessorTarget,
        path: Option<&[usize]>,
    ) -> Result<&mut Chain, EditError> {
        let Some(path) = path else {
            return Ok(&mut self.chain);
        };
        use NoteProcessorTarget as T;
        let pattern = self.in_pattern_group(path);
        let node = self
            .node_mut(path)
            .ok_or(EditError::MissingNoteProcessorTarget)?;
        Ok(match (target, node) {
            (T::Group { .. }, ScoreNodeMut::Group(Group::Poly(object))) => &mut object.basic.chain,
            (T::Group { .. }, ScoreNodeMut::Group(Group::Patterns(patterns))) => {
                &mut patterns.chain
            }
            (T::Group { .. }, ScoreNodeMut::Placement(object)) if group_placement(object) => {
                &mut object.basic.chain
            }
            (T::Layer { .. }, ScoreNodeMut::Layer(layer)) => &mut layer.chain,
            (T::Placement { .. }, ScoreNodeMut::Placement(object))
                if !pattern && eligible_placement(object) =>
            {
                &mut object.basic.chain
            }
            _ => return Err(EditError::UnsupportedNoteProcessorTarget),
        })
    }
}
