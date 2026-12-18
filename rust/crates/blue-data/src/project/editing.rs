//! Session identities never enter BlueData or XML.
pub(super) mod identity;
use super::instrument::GENERIC;
use super::{ProjectDocument, ProjectEdit, valid_text};
use identity::{AssignmentKey, Kind, NodeId};
use serde::{Deserialize, Serialize};
use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub(super) fn document_id(prefix: &str) -> Result<String, &'static str> {
    // Also distinguish repeated loads with the same host seed in this runtime.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    // The rustup toolchain used for WebAssembly predates AtomicUsize::try_update.
    #[allow(deprecated)]
    let sequence = NEXT
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
            next.checked_add(1)
        })
        .map_err(|_| "Project document identity exhausted")?;
    Ok(format!("{sequence}:{prefix}"))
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

fn instrument_id(document: &str, key: NodeId) -> String {
    format!("instrument:{document}:{}", key.0)
}

fn target_key(document: &str, id: &str) -> Option<NodeId> {
    let (doc, number) = id.rsplit_once(':')?;
    let key: u64 = number.parse().ok()?;
    (doc == document && key.to_string() == number).then_some(NodeId(key))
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

    pub(super) fn target_id(&self, key: NodeId) -> String {
        format!("{}:{}", self.document, key.0)
    }

    /// Resolve an instrument target in the current document.
    pub fn assignment_key(&self, target: &str) -> Option<AssignmentKey> {
        let key = target_key(&self.document, target.strip_prefix("instrument:")?)?;
        self.identities.assignment_slot(key)?;
        Some(AssignmentKey::new(&Arc::from(self.document.as_str()), key))
    }

    pub fn instrument_targets(&self) -> Vec<InstrumentTarget> {
        let Some(project) = &self.current else {
            return vec![];
        };
        project
            .assignment
            .iter()
            .zip(self.identities.assignments())
            .map(|(assignment, &key)| {
                let voice = &assignment.instrument;
                InstrumentTarget {
                    id: instrument_id(&self.document, key),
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
        let mut targets = vec![];
        let _: ControlFlow<()> = project.score.visit_keyed_nodes(&self.identities, |node| {
            if let Some((name, text)) = node.node.phrase() {
                targets.push(ScoreTarget {
                    id: self.target_id(node.key),
                    name: name.into(),
                    text: text.into(),
                });
            }
            ControlFlow::Continue(())
        });
        targets
    }

    fn first_score_target(&self) -> Option<String> {
        let project = self.current.as_ref()?;
        match project.score.visit_keyed_nodes(&self.identities, |node| {
            if node.node.phrase().is_some() {
                ControlFlow::Break(node.key)
            } else {
                ControlFlow::Continue(())
            }
        }) {
            ControlFlow::Break(key) => Some(self.target_id(key)),
            ControlFlow::Continue(()) => None,
        }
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
        let target = edit
            .score_text
            .as_ref()
            .and_then(|_| self.first_score_target());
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
            let key = change
                .target
                .strip_prefix("instrument:")
                .and_then(|target| target_key(&self.document, target))
                .ok_or("Invalid instrument target")?;
            let index = self
                .identities
                .assignment_slot(key)
                .ok_or("Missing GenericInstrument target")?;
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
            let key = target_key(&self.document, id).ok_or("Invalid GenericScore target")?;
            let path = self
                .identities
                .score_path(key, Kind::Placement)
                .ok_or("Missing GenericScore target")?;
            let text = project
                .score
                .keyed_phrase_mut(&path)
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
