//! Detached authored geometry. Nested rows keep their own local beat origin.
use super::super::ProjectDocument;
use super::Group;
use super::nodes::{KeyedNode, ScoreNodeKind};
use crate::project::{GroupKey, LayerKey, PlacementKey};
use serde::Serialize;
use std::sync::Arc;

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

/// Document-local view for native editors. Keys survive changes to score order.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyedTimelineGroup {
    pub key: GroupKey,
    pub name: String,
    pub kind: &'static str,
    pub layers: Vec<KeyedTimelineLayer>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyedTimelineLayer {
    pub key: LayerKey,
    pub accepts_new_phrase: bool,
    pub name: String,
    pub muted: bool,
    pub solo: bool,
    pub audio_clip_count: usize,
    pub objects: Vec<KeyedTimelineObject>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyedTimelineObject {
    pub key: PlacementKey,
    pub name: String,
    pub kind: &'static str,
    pub start_beat: f64,
    pub duration_beats: f64,
    pub color: i32,
    pub target: Option<String>,
    pub layers: Vec<KeyedTimelineLayer>,
}

impl ProjectDocument {
    pub fn keyed_score_timeline(&self) -> Vec<KeyedTimelineGroup> {
        let Some(project) = &self.current else {
            return vec![];
        };
        let document = Arc::from(self.document.as_str());
        project
            .score
            .keyed_groups(&self.identities)
            .map(|node| self.timeline_group(&document, node))
            .collect()
    }

    /// The legacy projection omits container and placement keys. Its editable
    /// text target IDs come from the same walk as the native view.
    pub fn score_timeline(&self) -> Vec<TimelineGroup> {
        self.keyed_score_timeline()
            .into_iter()
            .map(Into::into)
            .collect()
    }

    fn timeline_group(&self, document: &Arc<str>, node: KeyedNode<'_>) -> KeyedTimelineGroup {
        let (name, kind) = match node.node.0 {
            ScoreNodeKind::Group(Group::Poly(root)) => (&root.basic.name, "poly"),
            ScoreNodeKind::Group(Group::Tracks { name, .. }) => (name, "tracks"),
            ScoreNodeKind::Group(Group::Patterns(patterns)) => (&patterns.name, "patterns"),
            _ => unreachable!("a score root is a group"),
        };
        KeyedTimelineGroup {
            key: GroupKey::new(document, node.key),
            name: name.clone(),
            kind,
            layers: node
                .children()
                .map(|child| self.timeline_layer(document, child))
                .collect(),
        }
    }

    fn timeline_layer(&self, document: &Arc<str>, node: KeyedNode<'_>) -> KeyedTimelineLayer {
        let (name, muted, solo, audio_clip_count) = match node.node.0 {
            ScoreNodeKind::Layer(layer) => {
                (&layer.name, layer.muted, layer.solo, layer.audio.len())
            }
            ScoreNodeKind::Pattern(row) => (&row.name, row.muted, row.solo, 0),
            _ => unreachable!("a container's child is a layer or pattern row"),
        };
        KeyedTimelineLayer {
            key: LayerKey::new(document, node.key),
            accepts_new_phrase: self
                .identities
                .score_path(node.key, crate::project::editing::identity::Kind::Layer)
                .is_some_and(|path| {
                    self.project()
                        .is_some_and(|p| p.score.accepts_new_phrase(&path))
                }),
            name: name.clone(),
            muted,
            solo,
            audio_clip_count,
            objects: node
                .children()
                .map(|child| self.timeline_object(document, child))
                .collect(),
        }
    }

    fn timeline_object(&self, document: &Arc<str>, node: KeyedNode<'_>) -> KeyedTimelineObject {
        let ScoreNodeKind::Placement(object) = node.node.0 else {
            unreachable!("a row's child is a placement");
        };
        KeyedTimelineObject {
            key: PlacementKey::new(document, node.key),
            name: object.basic.name.clone(),
            kind: object.kind(),
            start_beat: object.basic.start.beats,
            duration_beats: object.basic.duration.beats,
            color: object.basic.background_color,
            target: node.node.phrase().map(|_| self.target_id(node.key)),
            layers: node
                .children()
                .map(|child| self.timeline_layer(document, child))
                .collect(),
        }
    }
}

impl From<KeyedTimelineGroup> for TimelineGroup {
    fn from(group: KeyedTimelineGroup) -> Self {
        Self {
            name: group.name,
            kind: group.kind,
            layers: group.layers.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<KeyedTimelineLayer> for TimelineLayer {
    fn from(layer: KeyedTimelineLayer) -> Self {
        Self {
            name: layer.name,
            muted: layer.muted,
            solo: layer.solo,
            audio_clip_count: layer.audio_clip_count,
            objects: layer.objects.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<KeyedTimelineObject> for TimelineObject {
    fn from(object: KeyedTimelineObject) -> Self {
        Self {
            name: object.name,
            kind: object.kind,
            start_beat: object.start_beat,
            duration_beats: object.duration_beats,
            color: object.color,
            target: object.target,
            layers: object.layers.into_iter().map(Into::into).collect(),
        }
    }
}
