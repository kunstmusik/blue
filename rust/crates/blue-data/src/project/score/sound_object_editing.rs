//! Authored payloads for placed SoundObjects. Reading and editing them
//! does not resolve media, evaluate source code, or invoke a host.
use super::{
    Content,
    line_editing::{NamedScoreLine, ZakScoreLine, named_list, prepare_named, prepare_zak},
    nodes::ScoreNodeMut,
};
use crate::project::{
    ChangeKind, EditError, ProjectDocument,
    operation::{named, named_patch},
    valid_text,
};
use serde::{Deserialize, Serialize};
use std::{mem, sync::Arc};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    LineObject {
        #[serde(deserialize_with = "named_list")]
        lines: Vec<NamedScoreLine>,
    },
    ZakLineObject {
        zak_space: i64,
        #[serde(deserialize_with = "named_list")]
        lines: Vec<ZakScoreLine>,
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
            Content::Lines(lines) => Self::LineObject {
                lines: lines
                    .iter()
                    .map(|line| NamedScoreLine {
                        name: line.name.clone(),
                        line: line.into(),
                    })
                    .collect(),
            },
            Content::Zak { space, lines } => Self::ZakLineObject {
                zak_space: *space,
                lines: lines
                    .iter()
                    .map(|(channel, line)| ZakScoreLine {
                        channel: *channel,
                        line: line.into(),
                    })
                    .collect(),
            },
            _ => return Err(EditError::UnsupportedSoundObjectContent),
        })
    }

    fn prepare(&self, previous: &Self) -> Result<Content, EditError> {
        match (self, previous) {
            (Self::Comment { text }, Self::Comment { .. }) => {
                check_text(&[text])?;
                Ok(Content::Comment(text.clone()))
            }
            (
                Self::AudioFile {
                    file_path,
                    csound_post_code,
                },
                Self::AudioFile { .. },
            ) => {
                check_text(&[file_path, csound_post_code])?;
                Ok(Content::Audio {
                    file: file_path.clone(),
                    post: csound_post_code.clone(),
                })
            }
            (
                Self::External {
                    command_line,
                    score_text,
                    syntax_type,
                },
                Self::External { .. },
            ) => {
                check_text(&[command_line, score_text, syntax_type])?;
                Ok(Content::External {
                    text: score_text.clone(),
                    command: command_line.clone(),
                    syntax: syntax_type.clone(),
                })
            }
            (Self::LineObject { lines }, Self::LineObject { lines: old }) => {
                Ok(Content::Lines(prepare_named(lines, old)?))
            }
            (Self::ZakLineObject { zak_space, lines }, Self::ZakLineObject { lines: old, .. }) => {
                if !(0..=i64::from(i32::MAX)).contains(zak_space) {
                    return Err(EditError::InvalidZakSpace);
                }
                Ok(Content::Zak {
                    space: *zak_space,
                    lines: prepare_zak(lines, old)?,
                })
            }
            _ => Err(EditError::UnsupportedSoundObjectContent),
        }
    }
}

fn check_text(fields: &[&str]) -> Result<(), EditError> {
    if fields.iter().any(|text| !valid_text(text)) {
        Err(EditError::InvalidProjectText)
    } else {
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
            Self::SetContent {
                content:
                    SoundObjectContent::LineObject { .. } | SoundObjectContent::ZakLineObject { .. },
            } => "Edit Line",
            Self::ReplaceAudioFileSource { .. } => "Replace Audio File",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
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
    content: Content,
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
        let (content, name) = match action {
            SoundObjectAction::Edit(SoundObjectEdit::SetContent { content }) => {
                let previous = SoundObjectContent::capture(&object.content)?;
                if *content == previous {
                    return Ok(None);
                }
                let replacement = content.prepare(&previous)?;
                // Decimal resolution can canonicalize to the value already authored.
                if SoundObjectContent::capture(&replacement)? == previous {
                    return Ok(None);
                }
                (replacement, None)
            }
            SoundObjectAction::Edit(SoundObjectEdit::ReplaceAudioFileSource {
                file_path,
                name,
            }) => {
                let Content::Audio { file, post } = &object.content else {
                    return Err(EditError::UnsupportedSoundObjectContent);
                };
                check_text(&[file_path, name])?;
                if file_path == file && *name == object.basic.name {
                    return Ok(None);
                }
                (
                    Content::Audio {
                        file: file_path.clone(),
                        post: post.clone(),
                    },
                    Some(name.clone()),
                )
            }
            SoundObjectAction::Restore(value) => (value.content.clone(), value.name.clone()),
        };
        let name = name.filter(|name| name != &object.basic.name);
        let previous = mem::replace(&mut object.content, content);
        let name = name.map(|name| mem::replace(&mut object.basic.name, name));
        *action = SoundObjectAction::Restore(Arc::new(RestoredSoundObject {
            content: previous,
            name,
        }));
        Ok(Some(ChangeKind::SoundObject))
    }
}
