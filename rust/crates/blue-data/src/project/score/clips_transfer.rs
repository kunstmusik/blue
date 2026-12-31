//! Root Track ownership and ordered Score splicing for Clips transfers.

use super::{
    Group, Object, Score, SoundLayer,
    nodes::{ScoreNode, ScoreNodeKind},
    placement::Coordinate,
    structure::edit_layer,
};
use crate::project::{
    ClipKey, EditError, PlacementKey,
    audio_clip::AudioClip,
    clips::Item,
    editing::{
        identity::{DetachedKeys, IdentityIndex, Kind, NodeId},
        target_key,
    },
};
use std::sync::Arc;

pub(in crate::project) struct ClipTrack<'a> {
    pub key: NodeId,
    pub path: [usize; 2],
    pub group_id: &'a str,
    pub track_id: &'a str,
    pub track_name: &'a str,
    layer: &'a SoundLayer,
}

#[derive(Clone, Copy)]
pub(in crate::project) enum TrackItemRef<'a> {
    Sound(&'a Object),
    Audio(&'a AudioClip),
}

impl<'a> TrackItemRef<'a> {
    pub fn copy(self) -> Item {
        match self {
            Self::Sound(object) => Item::Sound(Box::new(object.clone())),
            Self::Audio(audio) => Item::Audio(Box::new(audio.clone())),
        }
    }

    pub fn name(self) -> String {
        match self {
            Self::Sound(object) => object.clip_metadata().0,
            Self::Audio(audio) => audio.name(),
        }
        .to_owned()
    }

    pub fn score_node(self) -> ScoreNode<'a> {
        let kind = match self {
            Self::Sound(object) => ScoreNodeKind::Placement(object),
            Self::Audio(clip) => ScoreNodeKind::Clip { clip, slot: 0 },
        };
        ScoreNode(kind)
    }
}

impl<'a> ClipTrack<'a> {
    pub fn items(&self) -> impl Iterator<Item = TrackItemRef<'a>> {
        self.layer.objects.iter().map(TrackItemRef::Sound).chain(
            self.layer
                .audio
                .iter()
                .map(|(_, audio)| TrackItemRef::Audio(audio)),
        )
    }
}

impl Score {
    pub(in crate::project) fn clip_tracks<'a>(
        &'a self,
        index: &'a IdentityIndex,
    ) -> impl Iterator<Item = ClipTrack<'a>> {
        self.groups
            .iter()
            .zip(index.groups())
            .enumerate()
            .filter_map(|(group, (entry, key))| match entry {
                Group::Tracks { layers, id, .. } => Some((group, layers, id, key)),
                _ => None,
            })
            .flat_map(|(group, layers, id, key)| {
                layers
                    .iter()
                    .zip(index.children(*key))
                    .enumerate()
                    .filter_map(move |(row, (layer, key))| {
                        Some(ClipTrack {
                            key: *key,
                            path: [group, row],
                            group_id: id,
                            track_id: layer.id.as_deref()?,
                            track_name: &layer.name,
                            layer,
                        })
                    })
            })
    }

    pub(in crate::project) fn copy_root_track_item(
        &self,
        index: &IdentityIndex,
        document: &str,
        target: &str,
        destination: Option<(&str, &str)>,
    ) -> Result<Item, EditError> {
        let (opaque, kind) = if let Some(id) = target.strip_prefix("clip:") {
            (id, Kind::Clip)
        } else {
            // The existing GenericScore editor also exposes the legacy text key.
            (
                target.strip_prefix("placement:").unwrap_or(target),
                Kind::Placement,
            )
        };
        let key = target_key(document, opaque).ok_or(EditError::InvalidClipsTransferSource)?;
        let path = index
            .score_path(key, kind)
            .ok_or(EditError::InvalidClipsTransferSource)?;
        let [group_slot, track_slot, _] = path.as_slice() else {
            return Err(EditError::InvalidClipsTransferSource);
        };
        let Some(Group::Tracks { id, layers, .. }) = self.groups.get(*group_slot) else {
            return Err(EditError::InvalidClipsTransferSource);
        };
        if let Some((group, track)) = destination
            && (id != group
                || layers
                    .get(*track_slot)
                    .and_then(|layer| layer.id.as_deref())
                    != Some(track))
        {
            return Err(EditError::InvalidClipsDestination);
        }
        let item = if kind == Kind::Clip {
            self.placed_clip(&path).map(TrackItemRef::Audio)
        } else {
            self.placed_object(&path).map(TrackItemRef::Sound)
        };
        item.map(TrackItemRef::copy)
            .ok_or(EditError::InvalidClipsTransferSource)
    }

    pub(in crate::project) fn append_clip_copy(
        &mut self,
        index: &mut IdentityIndex,
        document: &Arc<str>,
        track: NodeId,
        keys: DetachedKeys,
        item: Item,
    ) -> String {
        let layer = edit_layer(self, index, track).expect("validated Clip destination Track");
        let id = keys.id();
        let (slot, target) = match item {
            Item::Sound(object) => {
                let position = layer.append_position();
                let target = if object.clip_score_text().is_some() {
                    id.score_target_id(document)
                } else {
                    PlacementKey::new(document, id).to_opaque_id()
                };
                layer.insert_placement(position, *object);
                (position.slot, target)
            }
            Item::Audio(clip) => {
                let slot = layer.objects.len() + layer.audio.len();
                layer.audio.push((layer.objects.len(), *clip));
                (slot, ClipKey::new(document, id).to_opaque_id())
            }
        };
        index.insert(Some(track), slot, keys);
        target
    }

    /// Transfers always append in authored order, and replay removes that
    /// batch in reverse. This leaves preceding mixed audio/object gaps intact.
    pub(in crate::project) fn detach_clip_copy(
        &mut self,
        index: &mut IdentityIndex,
        document: &Arc<str>,
        track: NodeId,
        key: NodeId,
        audio: bool,
    ) -> (DetachedKeys, Item, String) {
        let layer = edit_layer(self, index, track).expect("linear history owns the Track");
        let (item, slot, target) = if audio {
            let (_, clip) = layer
                .audio
                .pop()
                .expect("linear history owns the appended clip");
            (
                Item::Audio(Box::new(clip)),
                layer.objects.len() + layer.audio.len(),
                ClipKey::new(document, key).to_opaque_id(),
            )
        } else {
            let slot = layer.objects.len() - 1;
            let (_, object) = layer.remove_placement(slot);
            let target = if object.clip_score_text().is_some() {
                key.score_target_id(document)
            } else {
                PlacementKey::new(document, key).to_opaque_id()
            };
            (Item::Sound(Box::new(object)), slot, target)
        };
        assert_eq!(
            index.children(track)[slot],
            key,
            "linear history detaches the authored Track slot"
        );
        let keys = index
            .remove(key)
            .expect("linear history owns the placement");
        (keys, item, target)
    }
}

impl Object {
    pub(in crate::project) fn start_clip_copy(&mut self, beat: f64) {
        self.basic.start = Coordinate::beats(beat);
    }
}
