//! Authoring for the three project-owned Csound text fields.
use super::{
    ChangeKind, EditError, ProjectDocument,
    operation::{named, named_patch},
    valid_text,
};
use serde::{Deserialize, Serialize};

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "String")]
pub enum ProjectCodeField {
    Tables,
    GlobalOrchestra,
    GlobalScore,
}

// Raw WASM patches must use the same string discriminator as the typed API.
// Serde's default unit-enum decoder also accepts a single-key object.
impl TryFrom<String> for ProjectCodeField {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "tables" => Ok(Self::Tables),
            "globalOrchestra" => Ok(Self::GlobalOrchestra),
            "globalScore" => Ok(Self::GlobalScore),
            _ => Err("Unknown project code field"),
        }
    }
}

impl ProjectCodeField {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tables => "Edit Tables",
            Self::GlobalOrchestra => "Edit Global Orchestra",
            Self::GlobalScore => "Edit Global Score",
        }
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProjectCodePatch {
    pub document: String,
    pub revision: u32,
    pub field: ProjectCodeField,
    pub text: String,
}

named_patch! { ProjectCodePatch {
    field: ProjectCodeField,
    text: String,
} }

impl ProjectDocument {
    /// Return the authored project text, before any compilation substitutions.
    pub fn project_code(&self, field: ProjectCodeField) -> Result<&str, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        Ok(match field {
            ProjectCodeField::Tables => &project.tables,
            ProjectCodeField::GlobalOrchestra => &project.global_orc,
            ProjectCodeField::GlobalScore => &project.global_sco,
        })
    }

    pub fn project_code_patch(&self, field: ProjectCodeField, text: String) -> ProjectCodePatch {
        ProjectCodePatch {
            document: self.document.clone(),
            revision: self.revision,
            field,
            text,
        }
    }

    /// Check a draft before publishing a group of independent editor commands.
    pub fn validate_project_code(&self, patch: &ProjectCodePatch) -> Result<(), EditError> {
        self.checked_revision(&patch.document, Some(patch.revision))?;
        validate_text(&patch.text)?;
        self.project_code(patch.field)?;
        Ok(())
    }

    pub(super) fn swap_project_code(
        &mut self,
        field: ProjectCodeField,
        text: &mut String,
    ) -> Result<Option<ChangeKind>, EditError> {
        validate_text(text)?;
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let current = match field {
            ProjectCodeField::Tables => &mut project.tables,
            ProjectCodeField::GlobalOrchestra => &mut project.global_orc,
            ProjectCodeField::GlobalScore => &mut project.global_sco,
        };
        if current == text {
            return Ok(None);
        }
        std::mem::swap(current, text);
        Ok(Some(ChangeKind::ProjectCode(field)))
    }
}

fn validate_text(text: &str) -> Result<(), EditError> {
    valid_text(text)
        .then_some(())
        .ok_or(EditError::InvalidProjectText)
}
