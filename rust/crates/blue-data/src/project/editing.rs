//! Session identities never enter BlueData or XML. Only text changes are
//! supported, so depth-first ordinals stay stable until document replacement.
use super::instrument::GENERIC;
use super::{ProjectDocument, ProjectEdit, valid_text};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicUsize, Ordering};

pub(super) fn document_id(prefix: &str) -> String {
    // Also distinguish repeated loads with the same host seed in this runtime.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    format!("{}:{prefix}", NEXT.fetch_add(1, Ordering::Relaxed))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstrumentTarget {
    pub id: String,
    pub arrangement_id: String,
    pub name: String,
    pub kind: &'static str,
    pub enabled: bool,
    pub text: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct InstrumentEdit {
    pub target: String,
    pub text: String,
}

// serde's derived struct decoder also accepts [target, text]. An edit must
// name both fields so an array can never change a project or cancel a run.
impl<'de> Deserialize<'de> for InstrumentEdit {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Object;
        impl<'de> serde::de::Visitor<'de> for Object {
            type Value = InstrumentEdit;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an instrument edit object")
            }

            fn visit_map<M: serde::de::MapAccess<'de>>(
                self,
                map: M,
            ) -> Result<Self::Value, M::Error> {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Fields {
                    target: String,
                    text: String,
                }
                let Fields { target, text } =
                    Fields::deserialize(serde::de::value::MapAccessDeserializer::new(map))?;
                Ok(InstrumentEdit { target, text })
            }
        }
        deserializer.deserialize_map(Object)
    }
}

fn instrument_id(document: &str, index: usize) -> String {
    format!("instrument:{document}:{index}")
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ScoreTarget {
    pub id: String,
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ProjectPatch {
    pub document: String,
    pub revision: u32,
    pub target: Option<String>,
    pub edit: ProjectEdit,
}

impl ProjectDocument {
    pub fn revision(&self) -> u32 {
        self.revision
    }

    pub(super) fn target_id(&self, index: usize) -> String {
        format!("{}:{index}", self.document)
    }

    pub fn instrument_targets(&self) -> Vec<InstrumentTarget> {
        let Some(project) = &self.current else {
            return vec![];
        };
        project
            .assignment
            .iter()
            .enumerate()
            .map(|(index, assignment)| {
                let voice = &assignment.instrument;
                InstrumentTarget {
                    id: instrument_id(&self.document, index),
                    arrangement_id: assignment.id.clone(),
                    name: voice.name.clone(),
                    kind: voice.kind,
                    enabled: assignment.enabled,
                    text: (voice.kind == GENERIC).then(|| voice.text.clone()),
                }
            })
            .collect()
    }

    pub fn score_targets(&self) -> Vec<ScoreTarget> {
        let Some(project) = &self.current else {
            return vec![];
        };
        project
            .score
            .phrases()
            .enumerate()
            .map(|(index, (name, text))| ScoreTarget {
                id: self.target_id(index),
                name: name.into(),
                text: text.into(),
            })
            .collect()
    }

    /// Capture the base revision when opening a draft.
    pub fn patch(&self, target: Option<String>, edit: ProjectEdit) -> ProjectPatch {
        ProjectPatch {
            document: self.document.clone(),
            revision: self.revision,
            target,
            edit,
        }
    }

    /// Compatibility operation for the first GenericScore.
    pub fn edit(&mut self, edit: ProjectEdit) -> Result<ProjectEdit, &'static str> {
        let target = edit.score_text.as_ref().map(|_| self.target_id(0));
        self.apply_patch(self.patch(target, edit))
            .map(|inverse| inverse.edit)
    }

    /// Returns the inverse at the new revision. Only the owner of a linear
    /// undo stack may refresh older inverses after intervening undos.
    pub fn apply_patch(&mut self, mut patch: ProjectPatch) -> Result<ProjectPatch, &'static str> {
        if patch.document != self.document {
            return Err("Wrong document");
        }
        if patch.revision != self.revision {
            return Err("Stale project revision");
        }
        let revision = self
            .revision
            .checked_add(1)
            .ok_or("Project revision exhausted")?;
        let edit = &mut patch.edit;
        if edit.title.as_deref().is_some_and(|s| !valid_text(s))
            || edit.score_text.as_deref().is_some_and(|s| !valid_text(s))
            || edit
                .instrument
                .as_ref()
                .is_some_and(|e| !valid_text(&e.text))
        {
            return Err("Project text contains a character forbidden in XML 1.0");
        }
        let project = self.current.as_mut().ok_or("No project loaded")?;
        let instrument = if let Some(change) = &mut edit.instrument {
            let index = change
                .target
                .rsplit_once(':')
                .and_then(|(_, n)| n.parse::<usize>().ok())
                .filter(|&index| instrument_id(&self.document, index) == change.target)
                .ok_or("Invalid instrument target")?;
            let assignment = project
                .assignment
                .iter_mut()
                .nth(index)
                .filter(|a| a.instrument.kind == GENERIC)
                .ok_or("Missing GenericInstrument target")?;
            Some((&mut assignment.instrument.text, &mut change.text))
        } else {
            None
        };
        if let Some(id) = &patch.target {
            let index = id
                .rsplit_once(':')
                .and_then(|(doc, n)| {
                    let index = n.parse::<usize>().ok()?;
                    (doc == self.document && index.to_string() == n).then_some(index)
                })
                .ok_or("Invalid GenericScore target")?;
            let text = project
                .score
                .phrase_mut(index)
                .ok_or("Missing GenericScore target")?;
            if let Some(value) = &mut edit.score_text {
                std::mem::swap(text, value);
            }
        } else if edit.score_text.is_some() {
            return Err("Missing GenericScore target");
        }
        if let Some((text, value)) = instrument {
            std::mem::swap(text, value);
        }
        if let Some(value) = &mut edit.title {
            std::mem::swap(&mut project.properties.title, value);
        }
        self.revision = revision;
        patch.revision = revision;
        Ok(patch)
    }
}
