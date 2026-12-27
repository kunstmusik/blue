//! Detached views of the definitions shared by one project.
pub(super) mod edit;
use super::{
    Content, Object, Score,
    nodes::{ScoreNode, ScoreNodeKind},
};
use crate::{
    project::{
        EditError, ProjectDocument, ResourcePreview,
        editing::{identity::Kind, target_key},
        xml::{Writer, number},
    },
    time::TimeValue,
};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSoundObject {
    /// Persisted definition ID, scoped to its project.
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    /// Stored Instance wrappers across the score, Live, Clips and library.
    pub linked_instance_count: usize,
    /// The authored duration resolved in this project's timing context.
    pub duration_beats: Option<f64>,
}

impl Score {
    pub(in crate::project) fn shared_sound_object_ids(&self) -> impl Iterator<Item = &str> {
        self.library.iter().map(|(id, _)| id.as_str())
    }
}

impl ProjectDocument {
    /// Describe the accepted definitions in library order.
    pub fn project_sound_objects(&self) -> Vec<ProjectSoundObject> {
        let Some(project) = self.project() else {
            return vec![];
        };
        let library = &project.score.library;
        if library.is_empty() {
            return vec![];
        }

        // Like Electron's findSharedInstanceUses, count authored edges once.
        // Following them would count a definition's children at every use.
        let mut counts = HashMap::new();
        for root in project.stored_score_roots() {
            count_instances(root, &mut counts);
        }
        library
            .iter()
            .map(|(id, object)| {
                let duration = object.duration();
                ProjectSoundObject {
                    id: id.clone(),
                    name: object.basic.name.clone(),
                    kind: object.kind(),
                    linked_instance_count: counts.get(id.as_str()).copied().unwrap_or(0),
                    duration_beats: duration.is_finite().then_some(duration),
                }
            })
            .collect()
    }

    /// Inspect an accepted definition with its project links intact.
    pub fn project_sound_object_preview(&self, id: &str) -> Option<ResourcePreview> {
        self.library_object(id).map(Object::preview)
    }

    /// Detach the original model without a lossy standalone XML round trip.
    pub fn project_sound_object_resource(&self, id: &str) -> Option<crate::project::Resource> {
        Some(crate::project::Resource::project_sound(
            self.library_object(id)?,
            self.project()?.score.context.clone(),
            &self.project()?.score.timing.state,
        ))
    }

    /// Inspect the canonical object XML as text. References still use this
    /// project's definition IDs, so the text may need this project's context.
    pub fn project_sound_object_xml(&self, id: &str) -> Option<String> {
        let mut writer = Writer::default();
        self.library_object(id)?.write(&mut writer, None);
        Some(writer.finish())
    }

    /// Export an independent item for another library. Project-local
    /// Instance wrappers and automation bindings cannot travel as XML alone.
    pub fn detached_project_sound_object_xml(&self, id: &str) -> Result<String, EditError> {
        let object = self
            .library_object(id)
            .ok_or(EditError::MissingSharedSoundObject)?;
        let project = self.project().ok_or(EditError::NoProject)?;
        edit::standalone_xml(object, &project.score.context)
    }

    /// Serialize a detached placement with its project's timing context.
    pub fn placed_sound_object_xml(&self, target: &str) -> Result<String, EditError> {
        let object = self.placement_for_transfer(target)?;
        let project = self.project().ok_or(EditError::NoProject)?;
        edit::standalone_xml(object, &project.score.context)
    }

    /// A standalone file carries no source timing maps. Require the authored
    /// coordinates to resolve to the same beats in the resource reader.
    pub fn check_standalone_timing(&self, target: &str) -> Result<(), EditError> {
        super::timing_geometry::check_standalone_timing(self.placement_for_transfer(target)?)
    }

    fn placement_for_transfer(&self, target: &str) -> Result<&Object, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let id = target.strip_prefix("placement:").unwrap_or(target);
        let key = target_key(&self.document, id).ok_or(EditError::InvalidScoreTarget)?;
        let path = self
            .identities
            .score_path(key, Kind::Placement)
            .ok_or(EditError::MissingScoreTarget)?;
        if project.score.in_pattern_group(&path) {
            return Err(EditError::PatternPlacement);
        }
        project
            .score
            .placed_object(&path)
            .ok_or(EditError::MissingScoreTarget)
    }

    fn library_object(&self, id: &str) -> Option<&Object> {
        self.project()?
            .score
            .library
            .iter()
            .find(|(candidate, _)| candidate == id)
            .map(|(_, object)| object)
    }
}

impl Object {
    pub(in crate::project) fn preview(&self) -> ResourcePreview {
        let mut fields = vec![
            ("Start".into(), display_time(self.basic.start.authored)),
            (
                "Duration".into(),
                display_time(self.basic.duration.authored),
            ),
        ];
        let (code, comments) = match &self.content {
            Content::Generic(text) | Content::Script { code: text, .. } => {
                (Some(text.clone()), None)
            }
            Content::External {
                text,
                command,
                syntax,
            } => {
                fields.push(("Command".into(), command.clone()));
                fields.push(("Syntax".into(), syntax.clone()));
                (Some(text.clone()), None)
            }
            Content::Comment(text) => (None, Some(text.clone())),
            Content::Audio { file, post } => {
                fields.push(("File".into(), file.clone()));
                (Some(post.clone()), None)
            }
            Content::Frozen { file, .. } => {
                fields.push(("File".into(), file.clone()));
                (None, None)
            }
            Content::Instance(id) if id != "null" => {
                fields.push(("Definition ID".into(), id.clone()));
                (None, None)
            }
            _ => (None, None),
        };
        ResourcePreview {
            name: self.basic.name.clone(),
            object_type: self.kind().into(),
            code,
            comments,
            fields,
        }
    }
}

fn display_time(time: TimeValue) -> String {
    match time {
        TimeValue::Beats(beats) => format!("{} beats", number(beats)),
        TimeValue::Seconds(seconds) => format!("{} seconds", number(seconds)),
        TimeValue::Frame(frames) => format!("{frames} frames"),
        TimeValue::Time(h, m, s, ms) => format!("{h}:{m:02}:{s:02}.{ms:03}"),
        TimeValue::Bbt(bar, beat, tick) => format!("{bar}:{beat}:{tick} BBT"),
        TimeValue::Bbst(bar, beat, sixteenth, tick) => {
            format!("{bar}:{beat}:{sixteenth}:{tick} BBST")
        }
        TimeValue::Bbf(bar, beat, fraction) => format!("{bar}:{beat}.{fraction:02} BBF"),
    }
}

fn count_instances<'a>(node: ScoreNode<'a>, counts: &mut HashMap<&'a str, usize>) {
    if let ScoreNodeKind::Placement(object) = node.0
        && let Content::Instance(id) = &object.content
        && id != "null"
    {
        *counts.entry(id).or_default() += 1;
    }
    for child in node.stored_children() {
        count_instances(child, counts);
    }
}
