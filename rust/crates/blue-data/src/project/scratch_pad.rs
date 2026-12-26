//! Revision-bound edits to the project's existing scratch notes and wrap flag.
use super::{
    ChangeKind, EditError, ProjectDocument, operation::named, operation::named_patch, valid_text,
};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScratchPadSnapshot<'a> {
    pub text: &'a str,
    pub word_wrap_enabled: bool,
}

#[derive(Retained, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScratchPadEdit {
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub text: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub word_wrap_enabled: Option<bool>,
}

// Missing fields leave the project unchanged. An explicit null is invalid.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScratchPadPatch {
    pub document: String,
    pub revision: u32,
    pub edit: ScratchPadEdit,
}

named_patch! { ScratchPadPatch {
    #[serde(deserialize_with = "named")]
    edit: ScratchPadEdit,
} }

impl ProjectDocument {
    pub fn scratch_pad(&self) -> Result<ScratchPadSnapshot<'_>, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        Ok(ScratchPadSnapshot {
            text: &project.scratch_text,
            word_wrap_enabled: project.word_wrap,
        })
    }

    pub fn scratch_pad_patch(&self, edit: ScratchPadEdit) -> ScratchPadPatch {
        ScratchPadPatch {
            document: self.document_id().to_owned(),
            revision: self.revision(),
            edit,
        }
    }

    pub(super) fn swap_scratch_pad(
        &mut self,
        edit: &mut ScratchPadEdit,
    ) -> Result<Option<ChangeKind>, EditError> {
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        if edit.text.as_deref().is_some_and(|text| !valid_text(text)) {
            return Err(EditError::InvalidProjectText);
        }

        // Keep only the previous values of changed fields in history.
        edit.text = edit
            .text
            .take()
            .filter(|text| *text != project.scratch_text)
            .map(|text| std::mem::replace(&mut project.scratch_text, text));
        edit.word_wrap_enabled = edit
            .word_wrap_enabled
            .take()
            .filter(|wrap| *wrap != project.word_wrap)
            .map(|wrap| std::mem::replace(&mut project.word_wrap, wrap));
        Ok((edit.text.is_some() || edit.word_wrap_enabled.is_some())
            .then_some(ChangeKind::ScratchPad))
    }
}
