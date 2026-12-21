//! Detached authored geometry. Nested rows keep their own local beat origin.
use super::super::{BlueData, ProjectDocument};
use super::layers::LayerMuteSoloAuthority;
use super::nodes::{KeyedNode, ScoreNodeKind};
use super::structure::NewPlacement;
use super::{Content, Group};
use crate::project::{AudioClipMediaView, ClipKey, GroupKey, LayerKey, PlacementKey};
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

/// Document-local view for editors. Keys survive changes to score order.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyedTimelineGroup {
    pub key: GroupKey,
    pub name: String,
    pub kind: &'static str,
    pub layers: Vec<KeyedTimelineLayer>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyedTimelineLayer {
    pub key: LayerKey,
    pub accepts_new_phrase: bool,
    #[serde(skip)]
    pub accepts_new_piano_roll: bool,
    #[serde(skip)]
    pub accepts_new_pattern_object: bool,
    #[serde(skip)]
    pub accepts_new_poly_object: bool,
    pub name: String,
    pub muted: bool,
    pub solo: bool,
    pub mute_solo_authority: LayerMuteSoloAuthority,
    pub height: u64,
    pub default_height: Option<u64>,
    pub background_color: i32,
    pub audio_clip_count: usize,
    pub objects: Vec<KeyedTimelineObject>,
    pub clips: Vec<KeyedTimelineClip>,
    #[serde(skip)]
    authored_flags: (bool, bool),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyedTimelineObject {
    pub key: PlacementKey,
    pub name: String,
    pub kind: &'static str,
    pub start_beat: f64,
    pub duration_beats: f64,
    pub color: i32,
    pub target: Option<String>,
    /// A non-GenericScore placement eligible for the structural Remove command.
    #[serde(skip)]
    pub can_remove_object: bool,
    pub layers: Vec<KeyedTimelineLayer>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyedTimelineClip {
    pub key: ClipKey,
    pub name: String,
    /// Index among both clips and placements in the authored Track.
    pub slot: usize,
    /// Bounds are absent when the authored timing cannot be resolved.
    pub start_beat: Option<f64>,
    pub duration_beats: Option<f64>,
    pub color: i32,
    #[serde(skip)]
    pub media: AudioClipMediaView,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PolyObjectChild {
    pub name: String,
    pub kind: &'static str,
    pub layer: String,
    pub start_beat: f64,
    pub duration_beats: f64,
}

impl ProjectDocument {
    /// Read only the selected PolyObject's immediate child placements.
    pub fn poly_object_children(&self, target: &str) -> Option<Vec<PolyObjectChild>> {
        use crate::project::editing::{identity::Kind, target_key};

        let project = self.current.as_ref()?;
        let target = target.strip_prefix("placement:").unwrap_or(target);
        let key = target_key(&self.document, target)?;
        let path = self.identities.score_path(key, Kind::Placement)?;
        let Content::Poly(poly) = &project.score.placed_object(&path)?.content else {
            return None;
        };
        Some(
            poly.layers
                .iter()
                .enumerate()
                .flat_map(|(index, layer)| {
                    layer.objects.iter().map(move |object| PolyObjectChild {
                        name: object.basic.name.clone(),
                        kind: object.kind(),
                        layer: if layer.name.is_empty() {
                            format!("Layer {}", index + 1)
                        } else {
                            layer.name.clone()
                        },
                        start_beat: object.basic.start.beats,
                        duration_beats: object.basic.duration.beats,
                    })
                })
                .collect(),
        )
    }

    pub fn keyed_score_timeline(&self) -> Vec<KeyedTimelineGroup> {
        let Some(project) = &self.current else {
            return vec![];
        };
        let document = Arc::from(self.document.as_str());
        project
            .score
            .keyed_groups(&self.identities)
            .map(|node| self.timeline_group(project, &document, node))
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

    fn timeline_group(
        &self,
        project: &BlueData,
        document: &Arc<str>,
        node: KeyedNode<'_>,
    ) -> KeyedTimelineGroup {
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
                .map(|child| self.timeline_layer(project, document, child))
                .collect(),
        }
    }

    fn timeline_layer(
        &self,
        project: &BlueData,
        document: &Arc<str>,
        node: KeyedNode<'_>,
    ) -> KeyedTimelineLayer {
        let path = self
            .identities
            .score_path(node.key, crate::project::editing::identity::Kind::Layer)
            .expect("a keyed layer has a current path");
        let controls = project
            .score
            .layer_controls(node.node.0, &path, &project.mixer)
            .expect("a container's child is a layer or pattern row");
        let direct_placements = !project.score.in_pattern_group(&path);
        let mut objects = vec![];
        let mut clips = vec![];
        for child in node.children() {
            match child.node.0 {
                ScoreNodeKind::Clip { clip, slot } => {
                    let bounds = clip.bounds(project.score.time_context()).ok();
                    clips.push(KeyedTimelineClip {
                        key: ClipKey::new(document, child.key),
                        name: clip.name().to_owned(),
                        slot,
                        start_beat: bounds.map(|(start, _)| start),
                        duration_beats: bounds.map(|(_, duration)| duration),
                        color: clip.color(),
                        media: clip.media_view(),
                    });
                }
                ScoreNodeKind::Placement(_) => {
                    objects.push(self.timeline_object(project, document, child, direct_placements));
                }
                _ => unreachable!("a row contains only placements and clips"),
            }
        }
        let (muted, solo) = controls.effective_flags;
        let accepts = |kind| project.score.check_new_placement(&path, kind).is_ok();
        KeyedTimelineLayer {
            key: LayerKey::new(document, node.key),
            accepts_new_phrase: accepts(NewPlacement::Generic),
            accepts_new_piano_roll: accepts(NewPlacement::PianoRoll),
            accepts_new_pattern_object: accepts(NewPlacement::PatternObject),
            accepts_new_poly_object: accepts(NewPlacement::PolyObject),
            name: controls.name.to_owned(),
            muted,
            solo,
            mute_solo_authority: controls.authority,
            height: controls.height,
            default_height: controls.default_height,
            background_color: controls.background_color,
            audio_clip_count: clips.len(),
            objects,
            clips,
            authored_flags: controls.authored_flags,
        }
    }

    fn timeline_object(
        &self,
        project: &BlueData,
        document: &Arc<str>,
        node: KeyedNode<'_>,
        direct_placement: bool,
    ) -> KeyedTimelineObject {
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
            can_remove_object: direct_placement && object.can_remove_structure(),
            layers: node
                .children()
                .map(|child| self.timeline_layer(project, document, child))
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
            muted: layer.authored_flags.0,
            solo: layer.authored_flags.1,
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
