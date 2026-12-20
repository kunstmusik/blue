//! Authored payloads for placed SoundObjects. Reading and editing them
//! does not resolve media, evaluate source code, or invoke a host.
use super::{Content, nodes::ScoreNodeMut};
use crate::project::{
    ChangeKind, EditError, ProjectDocument,
    operation::{named, named_patch},
    valid_text,
};
use serde::{Deserialize, Serialize};
use std::{mem, sync::Arc};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SoundObjectContent {
    Comment {
        text: String,
    },
    AudioFile {
        file_path: String,
        csound_post_code: String,
    },
    External {
        command_line: String,
        score_text: String,
        syntax_type: String,
    },
}

impl SoundObjectContent {
    fn capture(content: &Content) -> Result<Self, EditError> {
        Ok(match content {
            Content::Comment(text) => Self::Comment { text: text.clone() },
            Content::Audio { file, post } => Self::AudioFile {
                file_path: file.clone(),
                csound_post_code: post.clone(),
            },
            Content::External {
                text,
                command,
                syntax,
            } => Self::External {
                command_line: command.clone(),
                score_text: text.clone(),
                syntax_type: syntax.clone(),
            },
            _ => return Err(EditError::UnsupportedSoundObjectContent),
        })
    }

    fn matches(&self, content: &Content) -> bool {
        matches!(
            (self, content),
            (Self::Comment { .. }, Content::Comment(_))
                | (Self::AudioFile { .. }, Content::Audio { .. })
                | (Self::External { .. }, Content::External { .. })
        )
    }

    fn valid(&self) -> bool {
        match self {
            Self::Comment { text } => valid_text(text),
            Self::AudioFile {
                file_path,
                csound_post_code,
            } => valid_text(file_path) && valid_text(csound_post_code),
            Self::External {
                command_line,
                score_text,
                syntax_type,
            } => valid_text(command_line) && valid_text(score_text) && valid_text(syntax_type),
        }
    }

    fn into_content(self) -> Content {
        match self {
            Self::Comment { text } => Content::Comment(text),
            Self::AudioFile {
                file_path,
                csound_post_code,
            } => Content::Audio {
                file: file_path,
                post: csound_post_code,
            },
            Self::External {
                command_line,
                score_text,
                syntax_type,
            } => Content::External {
                text: score_text,
                command: command_line,
                syntax: syntax_type,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SoundObjectEdit {
    SetContent {
        #[serde(deserialize_with = "named")]
        content: SoundObjectContent,
    },
    /// Persist the authored path and the name chosen by the editor. The
    /// resolved file, metadata, and permission remain owned by the host.
    ReplaceAudioFileSource { file_path: String, name: String },
}

impl SoundObjectEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::SetContent {
                content: SoundObjectContent::Comment { .. },
            } => "Edit Comment",
            Self::SetContent {
                content: SoundObjectContent::AudioFile { .. },
            } => "Edit Audio File",
            Self::SetContent {
                content: SoundObjectContent::External { .. },
            } => "Edit External Score",
            Self::ReplaceAudioFileSource { .. } => "Replace Audio File",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SoundObjectPatch {
    pub document: String,
    pub revision: u32,
    pub target: String,
    pub op: SoundObjectEdit,
}

named_patch! { SoundObjectPatch {
    target: String,
    #[serde(deserialize_with = "named")]
    op: SoundObjectEdit,
} }

#[derive(Clone, Debug)]
pub(in crate::project) enum SoundObjectAction {
    Edit(SoundObjectEdit),
    Restore(Arc<RestoredSoundObject>),
}

#[derive(Debug)]
pub(in crate::project) struct RestoredSoundObject {
    content: SoundObjectContent,
    name: Option<String>,
}

impl ProjectDocument {
    pub fn sound_object_content(&self, target: &str) -> Result<SoundObjectContent, EditError> {
        let path = self.sound_object_path(target)?;
        let score = &self.project().ok_or(EditError::NoProject)?.score;
        let object = score
            .placed_object(&path)
            .ok_or(EditError::MissingSoundObjectTarget)?;
        SoundObjectContent::capture(&object.content)
    }

    pub fn sound_object_patch(&self, target: String, op: SoundObjectEdit) -> SoundObjectPatch {
        SoundObjectPatch {
            document: self.document.clone(),
            revision: self.revision,
            target,
            op,
        }
    }

    fn sound_object_path(&self, target: &str) -> Result<Vec<usize>, EditError> {
        self.placed_object_path(
            target,
            EditError::InvalidSoundObjectTarget,
            EditError::MissingSoundObjectTarget,
            EditError::PatternPlacement,
        )
    }

    pub(in crate::project) fn swap_sound_object(
        &mut self,
        target: &str,
        action: &mut SoundObjectAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let path = self.sound_object_path(target)?;
        let score = &mut self.current.as_mut().ok_or(EditError::NoProject)?.score;
        let Some(ScoreNodeMut::Placement(object)) = score.node_mut(&path) else {
            return Err(EditError::MissingSoundObjectTarget);
        };
        let previous = SoundObjectContent::capture(&object.content)?;
        let (content, name) = match action {
            SoundObjectAction::Edit(SoundObjectEdit::SetContent { content }) => {
                if !content.matches(&object.content) {
                    return Err(EditError::UnsupportedSoundObjectContent);
                }
                if !content.valid() {
                    return Err(EditError::InvalidProjectText);
                }
                (content.clone(), None)
            }
            SoundObjectAction::Edit(SoundObjectEdit::ReplaceAudioFileSource {
                file_path,
                name,
            }) => {
                let SoundObjectContent::AudioFile {
                    csound_post_code, ..
                } = &previous
                else {
                    return Err(EditError::UnsupportedSoundObjectContent);
                };
                if !valid_text(file_path) || !valid_text(name) {
                    return Err(EditError::InvalidProjectText);
                }
                (
                    SoundObjectContent::AudioFile {
                        file_path: file_path.clone(),
                        csound_post_code: csound_post_code.clone(),
                    },
                    Some(name.clone()),
                )
            }
            SoundObjectAction::Restore(value) => (value.content.clone(), value.name.clone()),
        };
        let name = name.filter(|name| name != &object.basic.name);
        if content == previous && name.is_none() {
            return Ok(None);
        }
        object.content = content.into_content();
        let name = name.map(|name| mem::replace(&mut object.basic.name, name));
        *action = SoundObjectAction::Restore(Arc::new(RestoredSoundObject {
            content: previous,
            name,
        }));
        Ok(Some(ChangeKind::SoundObject))
    }
}
