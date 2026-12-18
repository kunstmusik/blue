//! Detached authored geometry. Nested rows keep their own local beat origin.
use super::super::ProjectDocument;
use super::{Content, Group, Object, SoundLayer};
use serde::Serialize;

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TimelineGroup {
    pub name: String,
    pub kind: &'static str,
    pub layers: Vec<TimelineLayer>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TimelineLayer {
    pub name: String,
    pub muted: bool,
    pub solo: bool,
    pub audio_clip_count: usize,
    pub objects: Vec<TimelineObject>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TimelineObject {
    pub name: String,
    pub kind: &'static str,
    pub start_beat: f64,
    pub duration_beats: f64,
    pub color: i32,
    pub target: Option<String>,
    pub layers: Vec<TimelineLayer>,
}

impl ProjectDocument {
    /// Visit GenericScores in the same depth-first order as Score::phrases.
    pub fn score_timeline(&self) -> Vec<TimelineGroup> {
        let Some(project) = &self.current else {
            return vec![];
        };
        let mut ids = (0..).map(|index| self.target_id(index));
        project
            .score
            .groups
            .iter()
            .map(|group| match group {
                Group::Poly(root) => TimelineGroup {
                    name: root.basic.name.clone(),
                    kind: "poly",
                    layers: root.timeline_layers(&mut ids),
                },
                Group::Tracks { name, layers, .. } => TimelineGroup {
                    name: name.clone(),
                    kind: "tracks",
                    layers: timeline_layers(layers, &mut ids),
                },
                Group::Patterns(patterns) => TimelineGroup {
                    name: patterns.name.clone(),
                    kind: "patterns",
                    layers: patterns
                        .rows
                        .iter()
                        .map(|row| TimelineLayer {
                            name: row.name.clone(),
                            muted: row.muted,
                            solo: row.solo,
                            audio_clip_count: 0,
                            objects: vec![row.object.timeline_object(&mut ids)],
                        })
                        .collect(),
                },
            })
            .collect()
    }
}

fn timeline_layers(
    layers: &[SoundLayer],
    ids: &mut impl Iterator<Item = String>,
) -> Vec<TimelineLayer> {
    layers
        .iter()
        .map(|layer| TimelineLayer {
            name: layer.name.clone(),
            muted: layer.muted,
            solo: layer.solo,
            audio_clip_count: layer.audio.len(),
            objects: layer
                .objects
                .iter()
                .map(|object| object.timeline_object(ids))
                .collect(),
        })
        .collect()
}

impl Object {
    fn timeline_layers(&self, ids: &mut impl Iterator<Item = String>) -> Vec<TimelineLayer> {
        match &self.content {
            Content::Poly(poly) => timeline_layers(&poly.layers, ids),
            _ => vec![],
        }
    }

    fn timeline_object(&self, ids: &mut impl Iterator<Item = String>) -> TimelineObject {
        TimelineObject {
            name: self.basic.name.clone(),
            kind: self.kind(),
            start_beat: self.basic.start.beats,
            duration_beats: self.basic.duration.beats,
            color: self.basic.background_color,
            target: if matches!(self.content, Content::Generic(_)) {
                ids.next()
            } else {
                None
            },
            layers: self.timeline_layers(ids),
        }
    }
}
