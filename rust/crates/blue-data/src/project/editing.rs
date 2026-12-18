//! Session identities never enter BlueData or XML. Only text changes are
//! supported, so depth-first ordinals stay stable until document replacement.
use super::{ProjectDocument, ProjectEdit, valid_text};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicUsize, Ordering};

pub(super) fn document_id(prefix: &str) -> String {
    // Also distinguish repeated loads with the same host seed in this runtime.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    format!("{}:{prefix}", NEXT.fetch_add(1, Ordering::Relaxed))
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
        {
            return Err("Project text contains a character forbidden in XML 1.0");
        }
        let project = self.current.as_mut().ok_or("No project loaded")?;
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
        if let Some(value) = &mut edit.title {
            std::mem::swap(&mut project.properties.title, value);
        }
        self.revision = revision;
        patch.revision = revision;
        Ok(patch)
    }
}
