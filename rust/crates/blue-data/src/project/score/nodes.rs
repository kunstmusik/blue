//! Shared topology for identity allocation, projections and target resolution.
use super::{Content, Group, Object, Score, SoundLayer, patterns::Row};
use crate::project::{
    EditError, PlacementKey, ProjectDocument,
    audio_clip::AudioClip,
    editing::{
        identity::{IdentityIndex, Kind, NodeId},
        target_key,
    },
};
use std::{ops::ControlFlow, sync::Arc};

#[derive(Clone, Copy)]
pub(in crate::project) struct ScoreNode<'a>(pub(super) ScoreNodeKind<'a>);

#[derive(Clone, Copy)]
pub(super) enum ScoreNodeKind<'a> {
    Group(&'a Group),
    Layer(&'a SoundLayer),
    Pattern(&'a Row),
    Placement(&'a Object),
    Clip { clip: &'a AudioClip, slot: usize },
}

impl<'a> ScoreNode<'a> {
    pub(in crate::project) fn kind(self) -> Kind {
        match self.0 {
            ScoreNodeKind::Group(_) => Kind::Group,
            ScoreNodeKind::Layer(_) | ScoreNodeKind::Pattern(_) => Kind::Layer,
            ScoreNodeKind::Placement(_) => Kind::Placement,
            ScoreNodeKind::Clip { .. } => Kind::Clip,
        }
    }

    pub(in crate::project) fn piano_note_count(self) -> usize {
        match self.0 {
            ScoreNodeKind::Placement(Object {
                content: Content::Piano(piano),
                ..
            }) => piano.note_count(),
            _ => 0,
        }
    }

    /// Local UDOs held by this node's Machine or Track instrument.
    pub(in crate::project) fn opcode_count(self) -> usize {
        match self.0 {
            ScoreNodeKind::Layer(layer) => layer.instrument.as_ref().map_or(0, |i| i.opcodes.len()),
            ScoreNodeKind::Placement(Object {
                content: Content::Machine(machine),
                ..
            }) => machine.template.opcodes.len(),
            _ => 0,
        }
    }

    pub(in crate::project) fn child_count(self) -> usize {
        match self.0 {
            ScoreNodeKind::Group(Group::Patterns(patterns)) => patterns.rows.len(),
            ScoreNodeKind::Layer(layer) => layer.objects.len() + layer.audio.len(),
            ScoreNodeKind::Pattern(_) => 1,
            _ => self.layers().len(),
        }
    }

    pub(in crate::project) fn children(self) -> impl ExactSizeIterator<Item = Self> {
        (0..self.child_count()).map(move |slot| self.child(slot).unwrap())
    }

    fn child(self, slot: usize) -> Option<Self> {
        match self.0 {
            ScoreNodeKind::Group(Group::Patterns(patterns)) => {
                patterns.rows.get(slot).map(ScoreNodeKind::Pattern)
            }
            // The identity walk keeps the object-only slots used by nested paths
            // and history. Clips follow those slots in backing-store order.
            ScoreNodeKind::Layer(layer) => {
                if let Some(object) = layer.objects.get(slot) {
                    Some(ScoreNodeKind::Placement(object))
                } else {
                    let index = slot - layer.objects.len();
                    layer
                        .audio
                        .get(index)
                        .map(|(before, clip)| ScoreNodeKind::Clip {
                            clip,
                            slot: before + index,
                        })
                }
            }
            ScoreNodeKind::Pattern(row) => {
                (slot == 0).then_some(ScoreNodeKind::Placement(&row.object))
            }
            _ => self.layers().get(slot).map(ScoreNodeKind::Layer),
        }
        .map(Self)
    }

    fn layers(self) -> &'a [SoundLayer] {
        let object = match self.0 {
            ScoreNodeKind::Group(Group::Tracks { layers, .. }) => return layers,
            ScoreNodeKind::Group(Group::Poly(object)) => object.as_ref(),
            ScoreNodeKind::Placement(object) => object,
            _ => return &[],
        };
        match &object.content {
            Content::Poly(poly) => &poly.layers,
            _ => &[],
        }
    }

    pub(in crate::project) fn phrase(self) -> Option<(&'a str, &'a str)> {
        let ScoreNodeKind::Placement(object) = self.0 else {
            return None;
        };
        match &object.content {
            Content::Generic(text) => Some((&object.basic.name, text)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::project) struct KeyedNode<'a> {
    pub(in crate::project) node: ScoreNode<'a>,
    pub(in crate::project) key: NodeId,
    index: &'a IdentityIndex,
}

impl<'a> KeyedNode<'a> {
    pub(in crate::project) fn children(self) -> impl Iterator<Item = Self> {
        self.node
            .children()
            .zip(self.index.children(self.key))
            .map(move |(node, &key)| Self {
                node,
                key,
                index: self.index,
            })
    }

    pub(super) fn visit<B>(
        self,
        visitor: &mut impl FnMut(Self) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        visitor(self)?;
        for child in self.children() {
            child.visit(visitor)?;
        }
        ControlFlow::Continue(())
    }
}

impl Score {
    pub(in crate::project) fn group_nodes(&self) -> impl ExactSizeIterator<Item = ScoreNode<'_>> {
        self.groups
            .iter()
            .map(|group| ScoreNode(ScoreNodeKind::Group(group)))
    }

    pub(in crate::project) fn keyed_groups<'a>(
        &'a self,
        index: &'a IdentityIndex,
    ) -> impl Iterator<Item = KeyedNode<'a>> {
        self.group_nodes()
            .zip(index.groups())
            .map(move |(node, &key)| KeyedNode { node, key, index })
    }

    pub(in crate::project) fn visit_keyed_nodes<'a, B>(
        &'a self,
        index: &'a IdentityIndex,
        mut visitor: impl FnMut(KeyedNode<'a>) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        for group in self.keyed_groups(index) {
            group.visit(&mut visitor)?;
        }
        ControlFlow::Continue(())
    }

    pub(in crate::project) fn keyed_phrase_mut(&mut self, path: &[usize]) -> Option<&mut String> {
        let ScoreNodeMut::Placement(object) = self.node_mut(path)? else {
            return None;
        };
        match &mut object.content {
            Content::Generic(text) => Some(text),
            _ => None,
        }
    }

    pub(super) fn generic_placement(
        &self,
        path: &[usize],
    ) -> Result<&super::SoundObjectFields, EditError> {
        Ok(&self.generic_object(path)?.basic)
    }

    pub(super) fn generic_object(&self, path: &[usize]) -> Result<&Object, EditError> {
        if self.in_pattern_group(path) {
            return Err(EditError::PatternPlacement);
        }
        match self.placed_object(path) {
            Some(object) if matches!(object.content, Content::Generic(_)) => Ok(object),
            _ => Err(EditError::MissingScoreTarget),
        }
    }

    pub(super) fn node(&self, path: &[usize]) -> Option<ScoreNode<'_>> {
        let (&slot, rest) = path.split_first()?;
        let mut node = ScoreNode(ScoreNodeKind::Group(self.groups.get(slot)?));
        for &slot in rest {
            node = node.child(slot)?;
        }
        Some(node)
    }

    pub(super) fn placed_object(&self, path: &[usize]) -> Option<&Object> {
        match self.node(path)?.0 {
            ScoreNodeKind::Placement(object) => Some(object),
            _ => None,
        }
    }

    pub(super) fn placed_clip(&self, path: &[usize]) -> Option<&AudioClip> {
        match self.node(path)?.0 {
            ScoreNodeKind::Clip { clip, .. } => Some(clip),
            _ => None,
        }
    }

    pub(super) fn placed_clip_mut(&mut self, path: &[usize]) -> Option<&mut AudioClip> {
        let (&slot, layer_path) = path.split_last()?;
        let layer = self.sound_layer_mut(layer_path).ok()?;
        let index = slot.checked_sub(layer.objects.len())?;
        layer.audio.get_mut(index).map(|(_, clip)| clip)
    }

    pub(in crate::project) fn has_keyed_phrase(&self, path: &[usize]) -> bool {
        self.placed_object(path)
            .is_some_and(|object| matches!(object.content, Content::Generic(_)))
    }

    pub(super) fn in_pattern_group(&self, path: &[usize]) -> bool {
        let group = path.first().and_then(|&slot| self.groups.get(slot));
        matches!(group, Some(Group::Patterns(_)))
    }

    pub(super) fn sound_layer_mut(&mut self, path: &[usize]) -> Result<&mut SoundLayer, EditError> {
        if self.in_pattern_group(path) {
            return Err(EditError::PatternPlacement);
        }
        match self.node_mut(path) {
            Some(ScoreNodeMut::Layer(layer)) => Ok(layer),
            _ => Err(EditError::MissingLayerTarget),
        }
    }

    pub(super) fn generic_placement_mut(
        &mut self,
        path: &[usize],
    ) -> Result<&mut super::SoundObjectFields, EditError> {
        if self.in_pattern_group(path) {
            return Err(EditError::PatternPlacement);
        }
        let Some(ScoreNodeMut::Placement(object)) = self.node_mut(path) else {
            return Err(EditError::MissingScoreTarget);
        };
        if !matches!(object.content, Content::Generic(_)) {
            return Err(EditError::MissingScoreTarget);
        }
        Ok(&mut object.basic)
    }

    pub(super) fn layer_default_height_index(&self, path: &[usize]) -> Option<i64> {
        let (&group, path) = path.split_first()?;
        let (_, ancestors) = path.split_last()?;
        let mut node = ScoreNode(ScoreNodeKind::Group(self.groups.get(group)?));
        for &slot in ancestors {
            node = node.child(slot)?;
        }
        let object = match node.0 {
            ScoreNodeKind::Group(Group::Tracks { height, .. }) => return Some(*height),
            ScoreNodeKind::Group(Group::Poly(object)) => object.as_ref(),
            ScoreNodeKind::Placement(object) => object,
            _ => return None,
        };
        match &object.content {
            Content::Poly(poly) => Some(poly.default_height_index),
            _ => None,
        }
    }

    pub(super) fn node_mut(&mut self, path: &[usize]) -> Option<ScoreNodeMut<'_>> {
        let (&group, path) = path.split_first()?;
        let mut node = ScoreNodeMut::Group(self.groups.get_mut(group)?);
        for &slot in path {
            node = node.child(slot)?;
        }
        Some(node)
    }
}

impl ProjectDocument {
    /// Collect placed editor targets in score order, omitting pattern sources.
    pub(super) fn placed_object_targets<T>(
        &self,
        mut project_target: impl FnMut(PlacementKey, &Object) -> Option<T>,
    ) -> Vec<T> {
        let Some(project) = self.project() else {
            return vec![];
        };
        let mut targets = vec![];
        let document = Arc::from(self.document.as_str());
        for group in project.score.keyed_groups(&self.identities) {
            if matches!(group.node.0, ScoreNodeKind::Group(Group::Patterns(_))) {
                continue;
            }
            let _: ControlFlow<()> = group.visit(&mut |node| {
                if let ScoreNodeKind::Placement(object) = node.node.0
                    && let Some(target) =
                        project_target(PlacementKey::new(&document, node.key), object)
                {
                    targets.push(target);
                }
                ControlFlow::Continue(())
            });
        }
        targets
    }

    pub(super) fn placed_clip_address(
        &self,
        target: &str,
    ) -> Result<(NodeId, Vec<usize>), EditError> {
        let key = target
            .strip_prefix("clip:")
            .and_then(|id| target_key(&self.document, id))
            .ok_or(EditError::InvalidClipTarget)?;
        let path = self
            .identities
            .score_path(key, Kind::Clip)
            .ok_or(EditError::MissingClipTarget)?;
        Ok((key, path))
    }

    /// A Pattern row owns exactly one direct source. Nested objects inside
    /// that source and ordinary layer placements cannot use this address.
    pub(super) fn pattern_source_address(
        &self,
        row: &str,
        target: &str,
    ) -> Result<(NodeId, Vec<usize>), EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let resolve = |value: &str, prefix: &str, kind| {
            let key = value
                .strip_prefix(prefix)
                .and_then(|id| target_key(&self.document, id))
                .ok_or(EditError::InvalidPatternGridTarget)?;
            self.identities
                .score_path(key, kind)
                .map(|path| (key, path))
                .ok_or(EditError::MissingPatternGridTarget)
        };
        let (_, owner) = resolve(row, "layer:", Kind::Layer)?;
        let (placement, path) = resolve(target, "placement:", Kind::Placement)?;
        if path.split_last() != Some((&0, owner.as_slice()))
            || !matches!(
                project.score.node(&owner),
                Some(ScoreNode(ScoreNodeKind::Pattern(_)))
            )
        {
            return Err(EditError::UnsupportedPatternGridTarget);
        }
        Ok((placement, path))
    }

    pub(super) fn pattern_source_path(
        &self,
        row: &str,
        target: &str,
    ) -> Result<Vec<usize>, EditError> {
        self.pattern_source_address(row, target)
            .map(|(_, path)| path)
    }

    /// Resolve a placed editor target outside pattern source groups. Each
    /// editor retains its own diagnostic for the three rejection cases.
    pub(super) fn placed_object_path(
        &self,
        target: &str,
        invalid: EditError,
        missing: EditError,
        pattern_source: EditError,
    ) -> Result<Vec<usize>, EditError> {
        self.placed_object_address(target, invalid, missing, pattern_source)
            .map(|(_, path)| path)
    }

    pub(super) fn placed_object_address(
        &self,
        target: &str,
        invalid: EditError,
        missing: EditError,
        pattern_source: EditError,
    ) -> Result<(NodeId, Vec<usize>), EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let key = target
            .strip_prefix("placement:")
            .and_then(|id| target_key(&self.document, id))
            .ok_or(invalid)?;
        let path = self
            .identities
            .score_path(key, Kind::Placement)
            .ok_or(missing)?;
        if project.score.in_pattern_group(&path) {
            return Err(pattern_source);
        }
        Ok((key, path))
    }
}

pub(super) enum ScoreNodeMut<'a> {
    Group(&'a mut Group),
    Layer(&'a mut SoundLayer),
    Pattern(&'a mut Row),
    Placement(&'a mut Object),
}

impl<'a> ScoreNodeMut<'a> {
    fn child(self, slot: usize) -> Option<Self> {
        let object = match self {
            Self::Group(Group::Patterns(patterns)) => {
                return patterns.rows.get_mut(slot).map(Self::Pattern);
            }
            Self::Group(Group::Tracks { layers, .. }) => {
                return layers.get_mut(slot).map(Self::Layer);
            }
            Self::Layer(layer) => {
                return layer.objects.get_mut(slot).map(Self::Placement);
            }
            Self::Pattern(row) => {
                return (slot == 0).then_some(Self::Placement(&mut row.object));
            }
            Self::Group(Group::Poly(object)) => object.as_mut(),
            Self::Placement(object) => object,
        };
        match &mut object.content {
            Content::Poly(poly) => poly.layers.get_mut(slot).map(Self::Layer),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
