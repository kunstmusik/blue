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

fn is_zero(value: &u64) -> bool {
    *value == 0
}

/// Document-local view for editors. Keys survive changes to score order.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyedTimelineGroup {
    pub key: GroupKey,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern_beats_length: Option<u32>,
    pub name: String,
    pub kind: &'static str,
    pub layers: Vec<KeyedTimelineLayer>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyedTimelineLayer {
    pub key: LayerKey,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub active_steps: Vec<u32>,
    #[serde(skip_serializing_if = "is_zero")]
    pub pattern_end_beat: u64,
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
    /// The name, or else the type, of a Track's own instrument.
    #[serde(skip)]
    pub instrument: Option<String>,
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
    /// Active Frozen wrapper only. The private original is never a timeline source.
    #[serde(skip)]
    pub frozen_wave: Option<(String, Option<i64>)>,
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

/// An authored placement's metadata, without references to media. Only a
/// GenericScore carries its text.
#[derive(Clone, Debug, PartialEq)]
pub struct ScoreLayerEntry<'a> {
    pub object_index: usize,
    pub kind: &'static str,
    pub name: &'a str,
    pub start_beat: f64,
    pub duration_beats: f64,
    pub text: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScoreEntryTarget {
    Object {
        target: String,
        /// Present for a GenericScore.
        text_target: Option<String>,
        /// The `layer:` target that holds it.
        layer: String,
    },
    Clip {
        target: String,
        start_beat: Option<f64>,
        name: String,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScoreLayerInspectionError {
    MissingLayer,
    TooManyObjects,
    InvalidTiming,
}

impl ProjectDocument {
    /// Read one layer. Entry indices account for the authored interleaving of Track clips.
    /// Group paths start at a score root and alternate layer and PolyObject indices.
    pub fn score_layer_entries(
        &self,
        group_path: &[usize],
        layer_index: usize,
        scan_limit: usize,
    ) -> Result<Vec<ScoreLayerEntry<'_>>, ScoreLayerInspectionError> {
        use ScoreLayerInspectionError::{InvalidTiming, MissingLayer, TooManyObjects};

        let project = self.current.as_ref().ok_or(MissingLayer)?;
        let score = &project.score;
        if group_path.len() % 2 != 1
            || (group_path.len() > 1
                && !matches!(
                    score.node(&group_path[..1]).map(|node| node.0),
                    Some(ScoreNodeKind::Group(Group::Poly(_)))
                ))
        {
            return Err(MissingLayer);
        }
        let mut path = group_path.to_vec();
        path.push(layer_index);
        let node = score.node(&path).ok_or(MissingLayer)?;
        let layer = match node.0 {
            ScoreNodeKind::Layer(layer) => layer,
            ScoreNodeKind::Pattern(_) => return Ok(vec![]),
            _ => return Err(MissingLayer),
        };
        if node.child_count() > scan_limit {
            return Err(TooManyObjects);
        }
        let mut entries = Vec::with_capacity(node.child_count());
        for (placement, object) in layer.objects.iter().enumerate() {
            let clips_before = layer
                .audio
                .partition_point(|(before, _)| *before <= placement);
            entries.push(ScoreLayerEntry {
                object_index: placement + clips_before,
                kind: object.kind(),
                name: &object.basic.name,
                start_beat: object.basic.start.beats,
                duration_beats: object.basic.duration.beats,
                text: match &object.content {
                    Content::Generic(text) => Some(text),
                    _ => None,
                },
            });
        }
        let playback = if layer.audio.is_empty() {
            None
        } else {
            project.track_audio_clock()
        };
        for (clip_index, (before, clip)) in layer.audio.iter().enumerate() {
            let (start, duration) = clip
                .track_bounds(score.time_context(), playback.as_ref())
                .map_err(|_| InvalidTiming)?;
            entries.push(ScoreLayerEntry {
                object_index: before + clip_index,
                kind: "blue.soundObject.AudioClip",
                name: clip.name(),
                start_beat: start,
                duration_beats: duration,
                text: None,
            });
        }
        if entries
            .iter()
            .any(|entry| !entry.start_beat.is_finite() || !entry.duration_beats.is_finite())
        {
            return Err(InvalidTiming);
        }
        Ok(entries)
    }

    /// The editing identity of one entry of [`Self::score_layer_entries`]. A
    /// pattern row has none.
    pub fn score_layer_target(
        &self,
        group_path: &[usize],
        layer_index: usize,
        object_index: usize,
    ) -> Option<ScoreEntryTarget> {
        let score = &self.current.as_ref()?.score;
        let mut groups = score.keyed_groups(&self.identities);
        let mut node = groups.nth(*group_path.first()?)?;
        for &slot in group_path[1..].iter().chain([&layer_index]) {
            node = node.children().nth(slot)?;
        }
        let ScoreNodeKind::Layer(layer) = node.node.0 else {
            return None;
        };
        let holder = format!("layer:{}", self.target_id(node.key));
        let document = Arc::from(self.document.as_str());
        node.children()
            .enumerate()
            .find_map(|(index, child)| match child.node.0 {
                ScoreNodeKind::Clip { clip, slot } => {
                    (slot == object_index).then(|| ScoreEntryTarget::Clip {
                        target: ClipKey::new(&document, child.key).to_opaque_id(),
                        start_beat: clip
                            .bounds(score.time_context())
                            .ok()
                            .map(|(start, _)| start),
                        name: clip.name().to_owned(),
                    })
                }
                _ => {
                    let clips_before = layer.audio.partition_point(|(before, _)| *before <= index);
                    (index + clips_before == object_index).then(|| ScoreEntryTarget::Object {
                        target: PlacementKey::new(&document, child.key).to_opaque_id(),
                        text_target: child.node.phrase().map(|_| self.target_id(child.key)),
                        layer: holder.clone(),
                    })
                }
            })
    }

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
        let playback = if project.score.has_tracks() {
            project.track_audio_clock()
        } else {
            None
        };
        project
            .score
            .keyed_groups(&self.identities)
            .map(|node| self.timeline_group(project, &document, node, playback.as_ref()))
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
        playback: Option<&crate::time::TempoMap>,
    ) -> KeyedTimelineGroup {
        let (name, kind) = match node.node.0 {
            ScoreNodeKind::Group(Group::Poly(root)) => (&root.basic.name, "poly"),
            ScoreNodeKind::Group(Group::Tracks { name, .. }) => (name, "tracks"),
            ScoreNodeKind::Group(Group::Patterns(patterns)) => (&patterns.name, "patterns"),
            _ => unreachable!("a score root is a group"),
        };
        KeyedTimelineGroup {
            key: GroupKey::new(document, node.key),
            pattern_beats_length: match node.node.0 {
                ScoreNodeKind::Group(Group::Patterns(patterns)) => Some(patterns.length as u32),
                _ => None,
            },
            name: name.clone(),
            kind,
            layers: node
                .children()
                .map(|child| self.timeline_layer(project, document, child, playback))
                .collect(),
        }
    }

    fn timeline_layer(
        &self,
        project: &BlueData,
        document: &Arc<str>,
        node: KeyedNode<'_>,
        playback: Option<&crate::time::TempoMap>,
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
                    let bounds = clip
                        .track_bounds(project.score.time_context(), playback)
                        .ok();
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
        let mut active_steps = Vec::new();
        let mut pattern_end_beat = 0;
        if let ScoreNodeKind::Pattern(row) = node.node.0 {
            let Group::Patterns(group) = &project.score.groups[path[0]] else {
                unreachable!("pattern rows belong to pattern groups")
            };
            // XML offsets fit u32. A u32 cell count plus one times a
            // validated positive i32 step length fits u64, even for old rows.
            active_steps.extend(
                row.steps.match_indices('1').map(|(slot, _)| {
                    u32::try_from(slot).expect("pattern offset fits the XML input")
                }),
            );
            if let Some(&last) = active_steps.last() {
                pattern_end_beat = (u64::from(last) + 1) * group.length as u64;
            }
        }
        KeyedTimelineLayer {
            active_steps,
            pattern_end_beat,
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
            instrument: match node.node.0 {
                ScoreNodeKind::Layer(layer) => layer.instrument_label(),
                _ => None,
            },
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
            frozen_wave: match &object.content {
                Content::Frozen { file, channels, .. } => Some((file.clone(), *channels)),
                _ => None,
            },
            can_remove_object: direct_placement && object.can_remove_structure(),
            layers: node
                .children()
                .map(|child| self.timeline_layer(project, document, child, None))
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
