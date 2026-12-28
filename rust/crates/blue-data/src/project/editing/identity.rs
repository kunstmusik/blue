//! The document owns these keys independently of its authored project data.
use crate::project::EditError;
use std::collections::{HashMap, HashSet};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use crate::project::{
    BlueData,
    mixer::{Entry, MixerChannelSlot, MixerTap},
    score::nodes::ScoreNode,
};

macro_rules! document_key {
    ($name:ident, $prefix:literal) => {
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub struct $name {
            document: Arc<str>,
            node: NodeId,
        }

        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.to_opaque_id())
            }
        }

        impl $name {
            pub(in crate::project) fn new(document: &Arc<str>, node: NodeId) -> Self {
                Self {
                    document: Arc::clone(document),
                    node,
                }
            }

            /// An opaque runtime identifier, valid only in its originating document.
            pub fn to_opaque_id(&self) -> String {
                format!(concat!($prefix, ":{}:{}"), self.document, self.node.0)
            }
        }
    };
}

document_key!(GroupKey, "group");
document_key!(LayerKey, "layer");
document_key!(PlacementKey, "placement");
document_key!(ClipKey, "clip");
document_key!(PianoNoteKey, "piano-note");
document_key!(AssignmentKey, "instrument");

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::project) struct NodeId(pub(super) u64);

impl NodeId {
    /// Session-local numeric identity for a bounded scheduled event.
    pub(in crate::project) fn scheduled_event_id(self) -> u64 {
        self.0
    }

    pub(in crate::project) fn score_target_id(self, document: &str) -> String {
        format!("{document}:{}", self.0)
    }
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::project) enum Kind {
    Group,
    Layer,
    Placement,
    Assignment,
    Clip,
}

#[derive(Retained, Clone, Debug)]
struct Node {
    kind: Kind,
    parent: Option<NodeId>,
    slot: usize,
    children: Vec<NodeId>,
    note_keys: Vec<NodeId>,
    opcode_keys: Vec<NodeId>,
}

/// A new or removed subtree owns its keys until attached. The allocation
/// counter belongs to the live index and never travels with this payload.
#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct DetachedKeys {
    id: NodeId,
    kind: Kind,
    children: Vec<Self>,
    note_keys: Vec<NodeId>,
    opcode_keys: Vec<NodeId>,
}

impl DetachedKeys {
    pub(in crate::project) fn id(&self) -> NodeId {
        self.id
    }

    fn allocate(kind: Kind, next: &mut u64) -> Result<Self, EditError> {
        Ok(Self {
            id: allocate_id(next)?,
            kind,
            children: vec![],
            note_keys: vec![],
            opcode_keys: vec![],
        })
    }

    pub(in crate::project) fn score_node(
        node: ScoreNode<'_>,
        next: &mut u64,
    ) -> Result<Self, EditError> {
        let mut branch = Self::allocate(node.kind(), next)?;
        branch.children = node
            .children()
            .map(|child| Self::score_node(child, next))
            .collect::<Result<_, _>>()?;
        branch.note_keys = (0..node.piano_note_count())
            .map(|_| allocate_id(next))
            .collect::<Result<_, _>>()?;
        branch.opcode_keys = allocate_opcode_keys(next, node.opcode_count())?;
        Ok(branch)
    }
}

pub(in crate::project) fn allocate_id(next: &mut u64) -> Result<NodeId, EditError> {
    let id = NodeId(*next);
    *next = next
        .checked_add(1)
        .ok_or(EditError::NodeIdentityExhausted)?;
    Ok(id)
}

/// Split the allocation frontier from the mutable note sequence. Both
/// Score and Clips rolls allocate in the same document namespace.
pub(in crate::project) struct NoteAllocator<'a>(&'a AtomicU64);

impl<'a> NoteAllocator<'a> {
    pub(in crate::project) fn detached(next: &'a AtomicU64) -> Self {
        Self(next)
    }

    pub(in crate::project) fn one(&self) -> Result<NodeId, EditError> {
        allocate_from(self.0, allocate_id)
    }

    pub(in crate::project) fn many(&self, count: usize) -> Result<Vec<NodeId>, EditError> {
        allocate_from(self.0, |next| {
            (0..count).map(|_| allocate_id(next)).collect()
        })
    }
}

fn allocate_from<T>(
    next_id: &AtomicU64,
    build: impl Fn(&mut u64) -> Result<T, EditError>,
) -> Result<T, EditError> {
    let mut base = next_id.load(Ordering::Relaxed);
    loop {
        let mut next = base;
        let branch = build(&mut next)?;
        match next_id.compare_exchange_weak(base, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return Ok(branch),
            Err(actual) => base = actual,
        }
    }
}

pub(in crate::project) fn allocate_opcode_keys(
    next: &mut u64,
    count: usize,
) -> Result<Vec<NodeId>, EditError> {
    (0..count).map(|_| allocate_id(next)).collect()
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::project) struct MixerEntryLocation {
    pub channel: MixerChannelSlot,
    pub tap: MixerTap,
    pub index: usize,
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct MixerChannelKeys {
    pub key: NodeId,
    chains: [Vec<NodeId>; 2],
    effect_opcodes: HashMap<NodeId, Vec<NodeId>>,
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq)]
struct EntryPlace {
    channel: NodeId,
    tap: MixerTap,
    index: usize,
}

#[derive(Retained, Clone, Debug, Default)]
struct MixerEntries {
    sources: Vec<NodeId>,
    subs: Vec<NodeId>,
    master: Option<NodeId>,
    channel_slots: HashMap<NodeId, MixerChannelSlot>,
    order: HashMap<NodeId, [Vec<NodeId>; 2]>,
    locations: HashMap<NodeId, EntryPlace>,
    // Nonempty lists only. A move keeps this ownership keyed by the entry.
    effect_opcodes: HashMap<NodeId, Vec<NodeId>>,
}

impl MixerEntries {
    fn channel_key(&self, channel: MixerChannelSlot) -> NodeId {
        match channel {
            MixerChannelSlot::Source(i) => self.sources[i],
            MixerChannelSlot::Submix(i) => self.subs[i],
            MixerChannelSlot::Master => self.master.expect("master channel key"),
        }
    }

    fn channel_slot(&self, key: NodeId) -> Option<MixerChannelSlot> {
        self.channel_slots.get(&key).copied()
    }

    fn keys(&self, channel: MixerChannelSlot, tap: MixerTap) -> &[NodeId] {
        let key = self.channel_key(channel);
        &self.order[&key][tap.slot()]
    }

    fn insert(&mut self, at: MixerEntryLocation, key: NodeId) {
        let channel = self.channel_key(at.channel);
        self.order.get_mut(&channel).unwrap()[at.tap.slot()].insert(at.index, key);
        let old = self.locations.insert(
            key,
            EntryPlace {
                channel,
                tap: at.tap,
                index: at.index,
            },
        );
        debug_assert!(old.is_none());
        self.update_slots(channel, at.tap, at.index + 1);
    }

    fn remove(&mut self, at: MixerEntryLocation) -> NodeId {
        let channel = self.channel_key(at.channel);
        let key = self.order.get_mut(&channel).unwrap()[at.tap.slot()].remove(at.index);
        self.locations.remove(&key);
        self.update_slots(channel, at.tap, at.index);
        key
    }

    fn update_slots(&mut self, channel: NodeId, tap: MixerTap, start: usize) {
        let keys = &self.order[&channel][tap.slot()];
        for (index, key) in keys.iter().enumerate().skip(start) {
            self.locations.get_mut(key).unwrap().index = index;
        }
    }
}

/// Ordered siblings and their reverse locators. Slots never leave the document.
/// A clone retains its logical keys. The monotonic frontier is shared because
/// snapshots of the same document can otherwise allocate colliding keys.
#[derive(Retained, Clone, Debug, Default)]
pub(in crate::project) struct IdentityIndex {
    next: Arc<AtomicU64>,
    // These identifiers were authored before this document's allocator started.
    // Removing a definition must not allow a queued link to resolve to a new one.
    loaded_definition_ids: Arc<HashSet<u64>>,
    loaded_clips_ids: Arc<HashSet<String>>,
    loaded_live_ids: Arc<HashSet<String>>,
    groups: Vec<NodeId>,
    assignments: Vec<NodeId>,
    mixer_entries: MixerEntries,
    project_opcodes: Vec<NodeId>,
    nodes: HashMap<NodeId, Node>,
    /// Tracks whose instrument was replaced or removed since loading. Keys are
    /// never reused, so a removed Track keeps its entry for undo.
    track_marks: HashMap<NodeId, NodeId>,
    /// An assignment keeps its key across conversion and replacement. Only
    /// these operations change the voice behind the key. Detached assignments
    /// carry their marks in history until reattached.
    assignment_marks: HashMap<NodeId, NodeId>,
}

impl IdentityIndex {
    pub(in crate::project) fn loaded_clips_id(&self, id: &str) -> bool {
        self.loaded_clips_ids.contains(id)
    }

    /// A preview in a separate document namespace can allocate independently.
    pub(in crate::project) fn detach_allocator(&mut self) {
        self.next = Arc::new(AtomicU64::new(self.next.load(Ordering::Relaxed)));
    }

    pub(in crate::project) fn allocate_mixer_entry(
        &self,
        opcode_count: usize,
    ) -> Result<(NodeId, Vec<NodeId>), EditError> {
        self.allocate(|next| {
            Ok((
                allocate_id(next)?,
                allocate_opcode_keys(next, opcode_count)?,
            ))
        })
    }

    pub(in crate::project) fn allocate_mixer_channel(&self) -> Result<MixerChannelKeys, EditError> {
        let key = self.allocate(allocate_id)?;
        Ok(MixerChannelKeys {
            key,
            chains: Default::default(),
            effect_opcodes: Default::default(),
        })
    }

    pub(in crate::project) fn allocate_score_branch_with_mixer_channel(
        &self,
        node: ScoreNode<'_>,
        with_mixer_channel: bool,
    ) -> Result<(DetachedKeys, Option<MixerChannelKeys>), EditError> {
        self.allocate(|next| {
            let branch = DetachedKeys::score_node(node, next)?;
            let channel = if with_mixer_channel {
                Some(MixerChannelKeys {
                    key: allocate_id(next)?,
                    chains: Default::default(),
                    effect_opcodes: Default::default(),
                })
            } else {
                None
            };
            Ok((branch, channel))
        })
    }

    pub(in crate::project) fn insert_mixer_channel(&mut self, slot: usize, keys: MixerChannelKeys) {
        self.insert_mixer_list_channel(slot, keys, false);
    }

    pub(in crate::project) fn insert_mixer_source_channel(
        &mut self,
        slot: usize,
        keys: MixerChannelKeys,
    ) {
        self.insert_mixer_list_channel(slot, keys, true);
    }

    fn insert_mixer_list_channel(&mut self, slot: usize, keys: MixerChannelKeys, is_source: bool) {
        let entries = &mut self.mixer_entries;
        let list = if is_source {
            &mut entries.sources
        } else {
            &mut entries.subs
        };
        list.insert(slot, keys.key);
        for (i, &key) in list.iter().enumerate().skip(slot) {
            let location = if is_source {
                MixerChannelSlot::Source(i)
            } else {
                MixerChannelSlot::Submix(i)
            };
            entries.channel_slots.insert(key, location);
        }
        for (tap, chain) in MixerTap::ALL.into_iter().zip(&keys.chains) {
            for (index, &key) in chain.iter().enumerate() {
                let old = entries.locations.insert(
                    key,
                    EntryPlace {
                        channel: keys.key,
                        tap,
                        index,
                    },
                );
                debug_assert!(old.is_none());
            }
        }
        entries.effect_opcodes.extend(keys.effect_opcodes);
        let old = entries.order.insert(keys.key, keys.chains);
        debug_assert!(old.is_none());
    }

    pub(in crate::project) fn remove_mixer_channel(&mut self, slot: usize) -> MixerChannelKeys {
        self.remove_mixer_list_channel(slot, false)
    }

    pub(in crate::project) fn remove_mixer_source_channel(
        &mut self,
        slot: usize,
    ) -> MixerChannelKeys {
        self.remove_mixer_list_channel(slot, true)
    }

    fn remove_mixer_list_channel(&mut self, slot: usize, is_source: bool) -> MixerChannelKeys {
        let entries = &mut self.mixer_entries;
        let list = if is_source {
            &mut entries.sources
        } else {
            &mut entries.subs
        };
        let key = list.remove(slot);
        entries.channel_slots.remove(&key);
        for (i, &key) in list.iter().enumerate().skip(slot) {
            let location = if is_source {
                MixerChannelSlot::Source(i)
            } else {
                MixerChannelSlot::Submix(i)
            };
            entries.channel_slots.insert(key, location);
        }
        let chains = entries.order.remove(&key).expect("channel chain keys");
        let mut effect_opcodes = HashMap::new();
        for &entry in chains.iter().flatten() {
            entries.locations.remove(&entry);
            if let Some(keys) = entries.effect_opcodes.remove(&entry) {
                effect_opcodes.insert(entry, keys);
            }
        }
        MixerChannelKeys {
            key,
            chains,
            effect_opcodes,
        }
    }

    pub(in crate::project) fn build(project: &mut BlueData) -> Result<Self, EditError> {
        let loaded_definition_ids = project
            .score
            .shared_sound_object_ids()
            .filter_map(|id| {
                let suffix = id.strip_prefix("lib_")?;
                let number = suffix.parse::<u64>().ok()?;
                (suffix == number.to_string()).then_some(number)
            })
            .collect();
        let mut index = Self {
            loaded_definition_ids: Arc::new(loaded_definition_ids),
            loaded_clips_ids: Arc::new(
                project
                    .clips
                    .iter()
                    .flat_map(|clips| clips.reserved_ids())
                    .map(str::to_owned)
                    .collect(),
            ),
            loaded_live_ids: Arc::new(project.live.reserved_ids().map(str::to_owned).collect()),
            ..Self::default()
        };
        for node in project.score.group_nodes() {
            let branch = index.allocate_score_branch(node)?;
            index.insert(None, index.groups.len(), branch);
        }
        for (slot, assignment) in project.assignment.iter().enumerate() {
            let branch = index.allocate_assignment(assignment.instrument.opcodes.len())?;
            index.insert(None, slot, branch);
        }
        for (channel, model) in project.mixer.channels() {
            let (channel_key, chains, effect_opcodes) = index.allocate(|next| {
                let channel_key = allocate_id(next)?;
                let mut keys = [vec![], vec![]];
                let mut effect_opcodes = HashMap::new();
                for (chain, entries) in keys.iter_mut().zip(&model.chains) {
                    for entry in entries {
                        let key = allocate_id(next)?;
                        chain.push(key);
                        if let Entry::Effect(effect) = entry
                            && effect.opcodes.len() != 0
                        {
                            effect_opcodes
                                .insert(key, allocate_opcode_keys(next, effect.opcodes.len())?);
                        }
                    }
                }
                Ok((channel_key, keys, effect_opcodes))
            })?;
            index.mixer_entries.effect_opcodes.extend(effect_opcodes);
            match channel {
                MixerChannelSlot::Source(_) => index.mixer_entries.sources.push(channel_key),
                MixerChannelSlot::Submix(_) => index.mixer_entries.subs.push(channel_key),
                MixerChannelSlot::Master => index.mixer_entries.master = Some(channel_key),
            }
            index
                .mixer_entries
                .channel_slots
                .insert(channel_key, channel);
            for (tap, keys) in MixerTap::ALL.into_iter().zip(&chains) {
                for (index_in_chain, &key) in keys.iter().enumerate() {
                    index.mixer_entries.locations.insert(
                        key,
                        EntryPlace {
                            channel: channel_key,
                            tap,
                            index: index_in_chain,
                        },
                    );
                }
            }
            index.mixer_entries.order.insert(channel_key, chains);
        }
        index.project_opcodes = index.allocate(|next| {
            (0..project.opcodes.len())
                .map(|_| allocate_id(next))
                .collect::<Result<_, _>>()
        })?;
        if let Some(clips) = &mut project.clips {
            clips.allocate_note_keys(&index)?;
        }
        project.live.allocate_note_keys(&index)?;
        index.debug_validate(project);
        Ok(index)
    }

    pub(in crate::project) fn allocate_assignment(
        &self,
        opcode_count: usize,
    ) -> Result<DetachedKeys, EditError> {
        self.allocate(|next| {
            let mut keys = DetachedKeys::allocate(Kind::Assignment, next)?;
            keys.opcode_keys = (0..opcode_count)
                .map(|_| allocate_id(next))
                .collect::<Result<_, _>>()?;
            Ok(keys)
        })
    }

    pub(in crate::project) fn allocate_live_object(&self) -> Result<String, EditError> {
        self.allocate(|next| {
            loop {
                let id = format!("live-{}", allocate_id(next)?.0);
                if !self.loaded_live_ids.contains(&id) {
                    return Ok(id);
                }
            }
        })
    }

    pub(in crate::project) fn allocate_shared_definition(&self) -> Result<String, EditError> {
        self.allocate(|next| {
            loop {
                let id = allocate_id(next)?.0;
                if !self.loaded_definition_ids.contains(&id) {
                    return Ok(format!("lib_{id}"));
                }
            }
        })
    }

    pub(in crate::project) fn allocate_score_branch(
        &self,
        node: ScoreNode<'_>,
    ) -> Result<DetachedKeys, EditError> {
        self.allocate(|next| DetachedKeys::score_node(node, next))
    }

    pub(in crate::project) fn allocate_score_branches<'a>(
        &self,
        nodes: impl Iterator<Item = ScoreNode<'a>> + Clone,
    ) -> Result<Vec<DetachedKeys>, EditError> {
        self.allocate(|next| {
            nodes
                .clone()
                .map(|node| DetachedKeys::score_node(node, next))
                .collect()
        })
    }

    pub(in crate::project) fn note_allocator(&self) -> NoteAllocator<'_> {
        NoteAllocator(&self.next)
    }

    pub(in crate::project) fn allocate<T>(
        &self,
        build: impl Fn(&mut u64) -> Result<T, EditError>,
    ) -> Result<T, EditError> {
        allocate_from(&self.next, build)
    }

    /// Publish the keys of a prepared splice after its model slot is validated.
    pub(in crate::project) fn insert(
        &mut self,
        parent: Option<NodeId>,
        slot: usize,
        branch: DetachedKeys,
    ) {
        let id = branch.id;
        let kind = branch.kind;
        debug_assert!(match parent.map(|parent| self.nodes[&parent].kind) {
            None => matches!(kind, Kind::Group | Kind::Assignment),
            Some(Kind::Group | Kind::Placement) => kind == Kind::Layer,
            Some(Kind::Layer) => matches!(kind, Kind::Placement | Kind::Clip),
            Some(Kind::Assignment | Kind::Clip) => false,
        });
        match parent {
            Some(parent) => self
                .nodes
                .get_mut(&parent)
                .unwrap()
                .children
                .insert(slot, id),
            None if kind == Kind::Assignment => self.assignments.insert(slot, id),
            None => self.groups.insert(slot, id),
        }
        self.attach(branch, parent, slot);
        self.update_slots(parent, kind, slot + 1);
    }

    fn attach(&mut self, branch: DetachedKeys, parent: Option<NodeId>, slot: usize) {
        let DetachedKeys {
            id,
            kind,
            children,
            note_keys,
            opcode_keys,
        } = branch;
        let record = Node {
            kind,
            parent,
            slot,
            children: children.iter().map(|child| child.id).collect(),
            note_keys,
            opcode_keys,
        };
        let previous = self.nodes.insert(id, record);
        debug_assert!(previous.is_none());
        for (slot, child) in children.into_iter().enumerate() {
            self.attach(child, Some(id), slot);
        }
    }

    fn siblings(&self, parent: Option<NodeId>, kind: Kind) -> &[NodeId] {
        match parent {
            Some(parent) => self.children(parent),
            None if kind == Kind::Assignment => &self.assignments,
            None => &self.groups,
        }
    }

    fn update_slots(&mut self, parent: Option<NodeId>, kind: Kind, start: usize) {
        for slot in start..self.siblings(parent, kind).len() {
            let id = self.siblings(parent, kind)[slot];
            self.nodes.get_mut(&id).unwrap().slot = slot;
        }
    }

    pub(in crate::project) fn remove(&mut self, id: NodeId) -> Option<DetachedKeys> {
        let &Node {
            kind, parent, slot, ..
        } = self.nodes.get(&id)?;
        match parent {
            Some(parent) => self.nodes.get_mut(&parent).unwrap().children.remove(slot),
            None if kind == Kind::Assignment => self.assignments.remove(slot),
            None => self.groups.remove(slot),
        };
        self.update_slots(parent, kind, slot);
        Some(self.detach(id))
    }

    /// Replace one validated leaf without renumbering any sibling.
    pub(in crate::project) fn swap_track_clip(
        &mut self,
        layer: NodeId,
        slot: usize,
        keys: DetachedKeys,
    ) -> DetachedKeys {
        let key = self.children(layer)[slot];
        debug_assert_eq!(self.nodes[&key].kind, Kind::Clip);
        debug_assert_eq!(keys.kind, Kind::Clip);
        self.nodes.get_mut(&layer).unwrap().children[slot] = keys.id;
        let previous = self.detach(key);
        self.attach(keys, Some(layer), slot);
        previous
    }

    fn detach(&mut self, id: NodeId) -> DetachedKeys {
        let node = self.nodes.remove(&id).unwrap();
        DetachedKeys {
            id,
            kind: node.kind,
            note_keys: node.note_keys,
            opcode_keys: node.opcode_keys,
            children: node
                .children
                .into_iter()
                .map(|child| self.detach(child))
                .collect(),
        }
    }

    pub(in crate::project) fn mixer_channel_key(&self, channel: MixerChannelSlot) -> NodeId {
        self.mixer_entries.channel_key(channel)
    }

    pub(in crate::project) fn mixer_channel_slot(&self, key: NodeId) -> Option<MixerChannelSlot> {
        self.mixer_entries.channel_slot(key)
    }

    pub(in crate::project) fn mixer_entry_keys(
        &self,
        channel: MixerChannelSlot,
        tap: MixerTap,
    ) -> &[NodeId] {
        self.mixer_entries.keys(channel, tap)
    }

    pub(in crate::project) fn mixer_entry_location(
        &self,
        key: NodeId,
    ) -> Option<MixerEntryLocation> {
        let place = self.mixer_entries.locations.get(&key).copied()?;
        let channel = self.mixer_entries.channel_slot(place.channel)?;
        Some(MixerEntryLocation {
            channel,
            tap: place.tap,
            index: place.index,
        })
    }

    pub(in crate::project) fn insert_mixer_entry(&mut self, at: MixerEntryLocation, key: NodeId) {
        self.mixer_entries.insert(at, key);
    }

    pub(in crate::project) fn remove_mixer_entry(&mut self, at: MixerEntryLocation) -> NodeId {
        self.mixer_entries.remove(at)
    }

    pub(in crate::project) fn effect_opcodes(&self, owner: NodeId) -> &[NodeId] {
        self.mixer_entries
            .effect_opcodes
            .get(&owner)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub(in crate::project) fn replace_effect_opcodes(
        &mut self,
        owner: NodeId,
        keys: Vec<NodeId>,
    ) -> Vec<NodeId> {
        let lists = &mut self.mixer_entries.effect_opcodes;
        if keys.is_empty() {
            lists.remove(&owner).unwrap_or_default()
        } else {
            lists.insert(owner, keys).unwrap_or_default()
        }
    }

    pub(in crate::project) fn groups(&self) -> &[NodeId] {
        &self.groups
    }

    pub(in crate::project) fn project_opcodes(&self) -> &[NodeId] {
        &self.project_opcodes
    }

    pub(in crate::project) fn project_opcode_slot(&self, key: NodeId) -> Option<usize> {
        self.project_opcodes.iter().position(|&id| id == key)
    }

    pub(in crate::project) fn project_opcodes_mut(&mut self) -> &mut Vec<NodeId> {
        &mut self.project_opcodes
    }

    pub(in crate::project) fn track_marks(&self) -> impl Iterator<Item = (NodeId, NodeId)> + '_ {
        self.track_marks.iter().map(|(&track, &mark)| (track, mark))
    }

    pub(in crate::project) fn set_track_instrument_mark(
        &mut self,
        track: NodeId,
        mark: Option<NodeId>,
    ) -> Option<NodeId> {
        match mark {
            Some(mark) => self.track_marks.insert(track, mark),
            None => self.track_marks.remove(&track),
        }
    }

    pub(in crate::project) fn assignment_mark(&self, key: NodeId) -> Option<NodeId> {
        self.assignment_marks.get(&key).copied()
    }

    pub(in crate::project) fn swap_assignment_mark(
        &mut self,
        key: NodeId,
        mark: Option<NodeId>,
    ) -> Option<NodeId> {
        match mark {
            Some(mark) => self.assignment_marks.insert(key, mark),
            None => self.assignment_marks.remove(&key),
        }
    }

    pub(in crate::project) fn assignment_opcodes(&self, assignment: NodeId) -> &[NodeId] {
        &self.nodes[&assignment].opcode_keys
    }

    pub(in crate::project) fn assignment_opcodes_mut(
        &mut self,
        assignment: NodeId,
    ) -> &mut Vec<NodeId> {
        &mut self
            .nodes
            .get_mut(&assignment)
            .expect("resolved assignment key")
            .opcode_keys
    }

    pub(in crate::project) fn machine_opcodes(&self, placement: NodeId) -> &[NodeId] {
        &self.nodes[&placement].opcode_keys
    }

    pub(in crate::project) fn machine_opcodes_mut(
        &mut self,
        placement: NodeId,
    ) -> &mut Vec<NodeId> {
        &mut self
            .nodes
            .get_mut(&placement)
            .expect("resolved Machine placement")
            .opcode_keys
    }

    pub(in crate::project) fn assignments(&self) -> &[NodeId] {
        &self.assignments
    }

    pub(in crate::project) fn children(&self, key: NodeId) -> &[NodeId] {
        &self.nodes[&key].children
    }

    pub(in crate::project) fn piano_note_keys(&self, placement: NodeId) -> &[NodeId] {
        &self.nodes[&placement].note_keys
    }

    pub(in crate::project) fn piano_notes_mut(
        &mut self,
        placement: NodeId,
    ) -> (NoteAllocator<'_>, &mut Vec<NodeId>) {
        let node = self
            .nodes
            .get_mut(&placement)
            .expect("validated piano roll");
        debug_assert_eq!(node.kind, Kind::Placement);
        (NoteAllocator(&self.next), &mut node.note_keys)
    }

    pub(in crate::project) fn contains(&self, key: NodeId) -> bool {
        self.nodes.contains_key(&key)
    }

    pub(in crate::project) fn placement_slot(&self, key: NodeId) -> Option<(NodeId, usize)> {
        let node = self.nodes.get(&key)?;
        let parent = node.parent?;
        (node.kind == Kind::Placement && self.nodes[&parent].kind == Kind::Layer)
            .then_some((parent, node.slot))
    }

    pub(in crate::project) fn layer_slot(&self, key: NodeId) -> Option<(NodeId, usize)> {
        let node = self.nodes.get(&key)?;
        (node.kind == Kind::Layer).then_some((node.parent?, node.slot))
    }

    /// Move a score group or layer within its current parent without detaching its subtree.
    pub(in crate::project) fn move_score_node(&mut self, key: NodeId, to: usize) {
        let Node {
            parent,
            slot: from,
            kind,
            ..
        } = self.nodes[&key];
        debug_assert!(matches!(kind, Kind::Group | Kind::Layer));
        let siblings = match parent {
            Some(parent) => {
                &mut self
                    .nodes
                    .get_mut(&parent)
                    .expect("resolved parent")
                    .children
            }
            None => &mut self.groups,
        };
        siblings.remove(from);
        siblings.insert(to, key);
        self.update_slots(parent, kind, from.min(to));
    }

    /// Apply a prepared permutation and report the corresponding model swaps.
    pub(in crate::project) fn reorder_assignments(
        &mut self,
        order: &[NodeId],
        mut swap: impl FnMut(usize, usize),
    ) {
        debug_assert_eq!(self.assignments.len(), order.len());
        for (slot, &key) in order.iter().enumerate() {
            let current = self.nodes[&key].slot;
            if current != slot {
                let displaced = self.assignments[slot];
                self.assignments.swap(current, slot);
                self.nodes.get_mut(&key).unwrap().slot = slot;
                self.nodes.get_mut(&displaced).unwrap().slot = current;
                swap(current, slot);
            }
        }
    }

    pub(in crate::project) fn assignment_slot(&self, key: NodeId) -> Option<usize> {
        let node = self.nodes.get(&key)?;
        (node.kind == Kind::Assignment).then_some(node.slot)
    }

    pub(in crate::project) fn assignment_key_at(&self, slot: usize) -> Option<u64> {
        self.assignments.get(slot).map(|id| id.0)
    }

    /// Positional lookup is private and computed from the current reverse
    /// locators. Long-lived callers retain the document-qualified key.
    pub(in crate::project) fn score_path(&self, key: NodeId, kind: Kind) -> Option<Vec<usize>> {
        let mut node = self.nodes.get(&key)?;
        if node.kind != kind || kind == Kind::Assignment {
            return None;
        }
        let mut path = vec![node.slot];
        while let Some(parent) = node.parent {
            node = &self.nodes[&parent];
            path.push(node.slot);
        }
        path.reverse();
        Some(path)
    }

    pub(in crate::project) fn debug_validate(&self, project: &BlueData) {
        #[cfg(any(debug_assertions, test))]
        self.validate(project);
        #[cfg(not(any(debug_assertions, test)))]
        let _ = project;
    }

    #[cfg(any(debug_assertions, test))]
    fn validate(&self, project: &BlueData) {
        use std::collections::HashSet;

        fn visit(
            index: &IdentityIndex,
            model: ScoreNode<'_>,
            id: NodeId,
            parent: Option<NodeId>,
            slot: usize,
            seen: &mut HashSet<NodeId>,
            live_score_rows: &mut usize,
        ) {
            let record = &index.nodes[&id];
            assert!(seen.insert(id));
            assert_eq!(
                (record.kind, record.parent, record.slot),
                (model.kind(), parent, slot)
            );
            assert_eq!(record.children.len(), model.child_count());
            assert_eq!(record.note_keys.len(), model.piano_note_count());
            assert_eq!(record.opcode_keys.len(), model.opcode_count());
            for &key in record.note_keys.iter().chain(&record.opcode_keys) {
                assert!(seen.insert(key));
            }
            *live_score_rows += record.note_keys.len() + record.opcode_keys.len();
            for (slot, (child, child_id)) in model.children().zip(&record.children).enumerate() {
                visit(
                    index,
                    child,
                    *child_id,
                    Some(id),
                    slot,
                    seen,
                    live_score_rows,
                );
            }
        }

        let mut seen = HashSet::new();
        let mut live_score_rows = 0;
        assert_eq!(self.groups.len(), project.score.group_nodes().len());
        for (slot, (group, id)) in project.score.group_nodes().zip(&self.groups).enumerate() {
            visit(
                self,
                group,
                *id,
                None,
                slot,
                &mut seen,
                &mut live_score_rows,
            );
        }
        assert_eq!(self.assignments.len(), project.assignment.iter().len());
        let mut live_instrument_opcodes = 0;
        for (slot, id) in self.assignments.iter().enumerate() {
            assert!(seen.insert(*id));
            let node = &self.nodes[id];
            assert_eq!(
                (node.kind, node.parent, node.slot),
                (Kind::Assignment, None, slot)
            );
            assert!(node.children.is_empty());
            assert!(node.note_keys.is_empty());
            assert_eq!(
                node.opcode_keys.len(),
                project.assignment.iter().as_slice()[slot]
                    .instrument
                    .opcodes
                    .len()
            );
            for &key in &node.opcode_keys {
                assert!(seen.insert(key));
                live_instrument_opcodes += 1;
            }
        }
        let mut live_channels = 0;
        let mut live_entries = 0;
        let mut live_effect_opcodes = 0;
        let mut effect_opcode_lists = 0;
        assert_eq!(
            self.mixer_entries.sources.len(),
            project.mixer.sources.len()
        );
        assert_eq!(self.mixer_entries.subs.len(), project.mixer.subs.len());
        assert!(self.mixer_entries.master.is_some());
        assert_eq!(
            self.mixer_entries.order.len(),
            project.mixer.channels().count()
        );
        for (channel, model) in project.mixer.channels() {
            let channel_key = self.mixer_channel_key(channel);
            assert!(seen.insert(channel_key));
            assert_eq!(self.mixer_channel_slot(channel_key), Some(channel));
            live_channels += 1;
            for tap in MixerTap::ALL {
                let keys = self.mixer_entry_keys(channel, tap);
                assert_eq!(keys.len(), model.chains[tap.slot()].len());
                for (index, &key) in keys.iter().enumerate() {
                    assert!(seen.insert(key));
                    assert_eq!(
                        self.mixer_entry_location(key),
                        Some(MixerEntryLocation {
                            channel,
                            tap,
                            index
                        })
                    );
                    live_entries += 1;
                    let opcode_keys = self.effect_opcodes(key);
                    let opcode_count = match &model.chains[tap.slot()][index] {
                        Entry::Effect(effect) => effect.opcodes.len(),
                        Entry::Send(_) => 0,
                    };
                    assert_eq!(opcode_keys.len(), opcode_count);
                    effect_opcode_lists += usize::from(!opcode_keys.is_empty());
                    for &opcode in opcode_keys {
                        assert!(seen.insert(opcode));
                        live_effect_opcodes += 1;
                    }
                }
            }
        }
        assert_eq!(self.mixer_entries.channel_slots.len(), live_channels);
        assert_eq!(self.mixer_entries.locations.len(), live_entries);
        assert_eq!(self.mixer_entries.effect_opcodes.len(), effect_opcode_lists);
        assert_eq!(self.project_opcodes.len(), project.opcodes.len());
        for &key in &self.project_opcodes {
            assert!(seen.insert(key));
        }
        assert_eq!(
            self.nodes.len()
                + live_score_rows
                + live_channels
                + live_entries
                + live_effect_opcodes
                + live_instrument_opcodes
                + self.project_opcodes.len(),
            seen.len()
        );
        if let Some(clips) = &project.clips {
            clips.validate_note_keys(&mut seen);
        }
        project.live.validate_note_keys(&mut seen);
        let frontier = self.next.load(Ordering::Relaxed);
        assert!(seen.iter().all(|id| id.0 < frontier));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtree_allocation_failure_leaves_the_counter_and_index_intact() {
        let mut doc = crate::project::ProjectDocument::default();
        let report = doc.load_xml(
            include_str!("../../../../../fixtures/targets.blue"),
            "fixture",
            "seed",
        );
        assert!(report.ok, "{report:?}");
        let project = doc.project().unwrap();
        let index = IdentityIndex {
            next: Arc::new(AtomicU64::new(u64::MAX - 1)),
            ..IdentityIndex::default()
        };
        assert!(
            index
                .allocate_score_branch(project.score.group_nodes().next().unwrap())
                .is_err()
        );
        assert_eq!(index.next.load(Ordering::Relaxed), u64::MAX - 1);
        assert!(
            index
                .allocate_score_branch_with_mixer_channel(
                    project.score.group_nodes().next().unwrap(),
                    true,
                )
                .is_err()
        );
        assert_eq!(index.next.load(Ordering::Relaxed), u64::MAX - 1);
        assert!(index.nodes.is_empty());
    }

    #[test]
    fn later_mixer_opcode_exhaustion_consumes_no_entry_or_opcode_keys() {
        use crate::project::{MixerEdit, MixerEntryTransfer, ProjectDocument, ProjectOperation};

        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(
            include_str!("../../../../../fixtures/mixer-insert-study.blue"),
            "fixture",
            "seed",
        );
        assert!(report.ok, "{report:?}");
        let before = doc.mixer_snapshot();
        let master = before.channels.last().unwrap();
        let member = MixerEntryTransfer::Effect {
            effect: doc.copy_effect(&master.pre[0].id).unwrap(),
        };
        let patch = doc.mixer_patch(MixerEdit::PasteChainEntries {
            channel: master.id.clone(),
            tap: MixerTap::Pre,
            after: None,
            entries: vec![member.clone(), member],
        });
        // Both entries fit, but the second private opcode does not.
        doc.identities.next.store(u64::MAX - 3, Ordering::Relaxed);
        assert!(matches!(
            doc.submit(ProjectOperation::Mixer(patch)),
            Err(EditError::NodeIdentityExhausted)
        ));
        assert_eq!(doc.identities.next.load(Ordering::Relaxed), u64::MAX - 3);
        assert_eq!(doc.mixer_snapshot(), before);
    }

    #[test]
    fn assignment_key_resolves_after_slot_swap_and_public_id_change() {
        use crate::project::{InstrumentEdit, ProjectDocument, ProjectEdit};

        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../fixtures/targets.blue").replace(
            "</arrangement>",
            r#"<instrumentAssignment arrangementId="1" isEnabled="false">
              <instrument type="blue.orchestra.GenericInstrument"><name>Sine</name></instrument>
            </instrumentAssignment></arrangement>"#,
        );
        let report = doc.load_xml(&xml, "fixture", "seed");
        assert!(report.ok, "{report:?}");
        let before = doc.instrument_targets();
        let second = doc.identities.assignments()[1];
        let keys = doc.identities.remove(second).unwrap();
        doc.identities.insert(None, 0, keys);
        let project = doc.current.as_mut().unwrap();
        let mut assignments = project.assignment.iter_mut();
        let first = assignments.next().unwrap();
        let second = assignments.next().unwrap();
        std::mem::swap(first, second);
        first.id = "5".into();
        doc.identities.debug_validate(doc.project().unwrap());

        let edited = "outs 0, 0";
        doc.edit(ProjectEdit {
            instrument: Some(InstrumentEdit {
                target: before[1].id.clone(),
                text: edited.into(),
                ..Default::default()
            }),
            ..Default::default()
        })
        .unwrap();
        let after = doc.instrument_targets();
        assert_eq!(after[0].id, before[1].id);
        assert_eq!(after[0].arrangement_id, "5");
        assert_eq!(after[0].text.as_deref(), Some(edited));
        assert!(!after[0].enabled);
        assert_eq!(after[1], before[0]);
    }
}
