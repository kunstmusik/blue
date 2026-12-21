//! Conversion copies authored inputs without invoking a host runtime.
use super::{GenericInstrument, Machine};
use crate::project::{EditError, score::Content};

impl Machine {
    pub(in crate::project::score) fn from_score_object(
        source: &Content,
    ) -> Result<Self, EditError> {
        let (language, code, command) = match source {
            Content::Script {
                kind: "blue.soundObject.PythonObject",
                code,
                ..
            } => ("PYTHON", code.as_str(), ""),
            Content::External { text, command, .. } => {
                ("EXTERNAL", text.as_str(), command.as_str())
            }
            _ => return Err(EditError::UnsupportedSoundObjectContent),
        };
        Ok(Self {
            output: "SCORE".into(),
            language: language.into(),
            code: code.into(),
            command: command.into(),
            ..Self::authored()
        })
    }

    pub(in crate::project::score) fn from_bsb(template: GenericInstrument) -> Self {
        Self {
            comment: template.comment.clone(),
            template,
            output: "AUDIO".into(),
            scripted: true,
            language: "PYTHON".into(),
            code: String::new(),
            notes: String::new(),
            command: String::new(),
        }
    }
}
