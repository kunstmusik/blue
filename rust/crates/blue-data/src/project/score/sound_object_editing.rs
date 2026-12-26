//! Authored payloads for placed SoundObjects. Reading and editing them
//! does not resolve media, evaluate source code, or invoke a host.
use super::{
    Content,
    jmask::{JMask, editing::JMaskContent},
    line_editing::{NamedScoreLine, ZakScoreLine, prepare_named, prepare_zak},
    machine::editing::{MachineEdit, MachineUndo},
    nodes::ScoreNodeMut,
    script_editing::ScoreScriptLanguage,
    tracker::editing::TrackerContent,
};
use crate::project::{
    ChangeKind, EditError, ProjectDocument,
    operation::{named, named_list, named_patch, string_enum},
    valid_text,
};
use serde::{Deserialize, Serialize};
use std::{mem, sync::Arc};

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    JMask {
        #[serde(deserialize_with = "named")]
        settings: JMaskContent,
    },
    TrackerObject {
        #[serde(deserialize_with = "named")]
        grid: TrackerContent,
    },
    Script {
        #[serde(deserialize_with = "string_enum")]
        language: ScoreScriptLanguage,
        text: String,
        on_load_processable: bool,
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
            Content::JMask(jmask) => Self::JMask {
                settings: jmask.editor_content(),
            },
            Content::Tracker(tracker) => Self::TrackerObject {
                grid: tracker.editor_content(),
            },
            Content::Script {
                kind,
                code,
                on_load,
                ..
            } => Self::Script {
                language: ScoreScriptLanguage::from_type(kind)
                    .ok_or(EditError::UnsupportedSoundObjectContent)?,
                text: code.clone(),
                on_load_processable: *on_load,
            },
            _ => return Err(EditError::UnsupportedSoundObjectContent),
        })
    }

    fn prepare(&self, previous: &Self, source: &Content) -> Result<Content, EditError> {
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
            (Self::JMask { settings }, Self::JMask { settings: old }) => Ok(Content::JMask(
                JMask::prepare_editor_content(settings, old)?,
            )),
            (Self::TrackerObject { grid }, Self::TrackerObject { grid: old }) => {
                let Content::Tracker(tracker) = source else {
                    return Err(EditError::UnsupportedSoundObjectContent);
                };
                Ok(Content::Tracker(Box::new(
                    tracker.prepare_editor_content(grid, old)?,
                )))
            }
            (
                Self::Script {
                    language,
                    text,
                    on_load_processable,
                },
                Self::Script {
                    language: expected, ..
                },
            ) if language == expected => {
                check_text(&[text])?;
                Ok(language.content(text.clone(), *on_load_processable))
            }
            _ => Err(EditError::UnsupportedSoundObjectContent),
        }
    }
}

impl super::Object {
    pub(in crate::project) fn library_text_content(&self) -> Option<SoundObjectContent> {
        match &self.content {
            Content::Comment(_)
            | Content::Audio { .. }
            | Content::External { .. }
            | Content::Script { .. } => SoundObjectContent::capture(&self.content).ok(),
            _ => None,
        }
    }

    pub(in crate::project) fn edit_library_text_content(
        &mut self,
        next: SoundObjectContent,
    ) -> Result<(), EditError> {
        let old = self
            .library_text_content()
            .ok_or(EditError::UnsupportedSoundObjectContent)?;
        self.content = next.prepare(&old, &self.content)?;
        Ok(())
    }

    pub(in crate::project) fn library_score_text(&self) -> Option<&str> {
        match &self.content {
            Content::Generic(text) => Some(text),
            _ => None,
        }
    }

    pub(in crate::project) fn edit_library_score_text(
        &mut self,
        replacement: &str,
    ) -> Result<(), EditError> {
        let Content::Generic(text) = &mut self.content else {
            return Err(EditError::UnsupportedSoundObjectContent);
        };
        check_text(&[replacement])?;
        *text = replacement.into();
        Ok(())
    }
}

fn check_text(fields: &[&str]) -> Result<(), EditError> {
    if fields.iter().any(|text| !valid_text(text)) {
        Err(EditError::InvalidProjectText)
    } else {
        Ok(())
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SoundObjectEdit {
    Machine {
        #[serde(deserialize_with = "named")]
        edit: MachineEdit,
    },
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
            Self::SetContent {
                content: SoundObjectContent::JMask { .. },
            } => "Edit JMask",
            Self::SetContent {
                content: SoundObjectContent::TrackerObject { .. },
            } => "Edit Tracker",
            Self::SetContent {
                content: SoundObjectContent::Script { .. },
            } => "Edit Score Script",
            Self::ReplaceAudioFileSource { .. } => "Replace Audio File",
            Self::Machine { edit } => edit.label(),
        }
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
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

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum SoundObjectAction {
    Edit(SoundObjectEdit),
    Restore(Arc<RestoredSoundObject>),
    RestoreMachine(MachineUndo),
}

#[derive(Retained, Debug)]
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

    pub(super) fn sound_object_path(&self, target: &str) -> Result<Vec<usize>, EditError> {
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
        if let SoundObjectAction::Edit(SoundObjectEdit::Machine {
            edit: MachineEdit::Opcode { edit },
        }) = action
        {
            let Some(mut saved) = self.prepare_machine_opcode(target, edit)? else {
                return Ok(None);
            };
            self.swap_machine_opcode(target, &mut saved, true)?;
            *action = SoundObjectAction::RestoreMachine(saved);
            return Ok(Some(ChangeKind::SoundObject));
        }
        if let SoundObjectAction::RestoreMachine(saved) = action
            && saved.is_opcode()
        {
            self.swap_machine_opcode(target, saved, false)?;
            return Ok(Some(ChangeKind::SoundObject));
        }
        let path = self.sound_object_path(target)?;
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let channels = match action {
            SoundObjectAction::Edit(SoundObjectEdit::Machine {
                edit: MachineEdit::SetParameterValue { .. } | MachineEdit::Bsb { .. },
            }) => crate::project::bsb::editing::subchannels(project),
            _ => Vec::new(),
        };
        if let SoundObjectAction::Edit(SoundObjectEdit::SetContent {
            content: SoundObjectContent::TrackerObject { grid },
        }) = action
            && let Some((_, layer)) = path.split_last()
            && !project.score.accepts_phrase_depth(layer, grid.xml_depth())
        {
            return Err(EditError::TrackerGridLimit);
        }
        let Some(ScoreNodeMut::Placement(object)) = project.score.node_mut(&path) else {
            return Err(EditError::MissingSoundObjectTarget);
        };
        let (content, name) = match action {
            SoundObjectAction::Edit(SoundObjectEdit::SetContent { content }) => {
                let previous = SoundObjectContent::capture(&object.content)?;
                if *content == previous {
                    return Ok(None);
                }
                let replacement = content.prepare(&previous, &object.content)?;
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
            SoundObjectAction::Edit(SoundObjectEdit::Machine { edit }) => {
                let Content::Machine(machine) = &mut object.content else {
                    return Err(EditError::UnsupportedSoundObjectContent);
                };
                let Some(mut saved) = machine.edit(edit, channels, &mut object.basic.behavior)?
                else {
                    return Ok(None);
                };
                if matches!(edit, MachineEdit::Bsb { .. }) && project.checked_save_xml().is_err() {
                    let Some(ScoreNodeMut::Placement(object)) = project.score.node_mut(&path)
                    else {
                        unreachable!("Machine edit keeps placement")
                    };
                    let Content::Machine(machine) = &mut object.content else {
                        unreachable!("Machine edit keeps type")
                    };
                    machine.restore(&mut saved, &mut object.basic.behavior);
                    return Err(EditError::InvalidBsbDesign);
                }
                *action = SoundObjectAction::RestoreMachine(saved);
                return Ok(Some(ChangeKind::SoundObject));
            }
            SoundObjectAction::RestoreMachine(saved) => {
                let Content::Machine(machine) = &mut object.content else {
                    return Err(EditError::UnsupportedSoundObjectContent);
                };
                machine.restore(saved, &mut object.basic.behavior);
                return Ok(Some(ChangeKind::SoundObject));
            }
            SoundObjectAction::Restore(value) => (value.content.clone(), value.name.clone()),
        };
        let name = name.filter(|name| name != &object.basic.name);
        // Typed generator tables can grow both the depth and node count of an
        // otherwise valid placement. Validate the proposed project before publication.
        let xml_limit = match (&action, &content) {
            (SoundObjectAction::Edit(_), Content::Tracker(_)) => Some(EditError::TrackerGridLimit),
            (SoundObjectAction::Edit(_), Content::JMask(_)) => Some(EditError::JMaskXmlLimit),
            _ => None,
        };
        let previous = mem::replace(&mut object.content, content);
        let name = name.map(|name| mem::replace(&mut object.basic.name, name));
        if let Some(error) = xml_limit
            && self
                .current
                .as_ref()
                .is_some_and(|project| project.checked_save_xml().is_err())
        {
            let score = &mut self.current.as_mut().expect("loaded project").score;
            let Some(ScoreNodeMut::Placement(object)) = score.node_mut(&path) else {
                unreachable!("content replacement retains path")
            };
            object.content = previous;
            return Err(error);
        }
        *action = SoundObjectAction::Restore(Arc::new(RestoredSoundObject {
            content: previous,
            name,
        }));
        Ok(Some(ChangeKind::SoundObject))
    }
}
