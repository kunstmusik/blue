//! The document owns these keys independently of its authored project data.
use std::collections::HashMap;
use std::sync::Arc;

use crate::project::{BlueData, score::nodes::ScoreNode};

macro_rules! document_key {
    ($name:ident, $prefix:literal) => {
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub struct $name {
            document: Arc<str>,
            node: NodeId,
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
document_key!(AssignmentKey, "instrument");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::project) struct NodeId(pub(super) u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::project) enum Kind {
    Group,
    Layer,
    Placement,
    Assignment,
}

#[derive(Clone, Debug)]
struct Node {
    kind: Kind,
    parent: Option<NodeId>,
    slot: usize,
    children: Vec<NodeId>,
}

/// A new or removed subtree owns its keys until attached. The allocation
/// counter belongs to the live index and never travels with this payload.
pub(in crate::project) struct DetachedKeys {
    id: NodeId,
    kind: Kind,
    children: Vec<Self>,
}

impl DetachedKeys {
    fn allocate(kind: Kind, next: &mut u64) -> Result<Self, &'static str> {
        let id = NodeId(*next);
        *next = next
            .checked_add(1)
            .ok_or("Project node identity exhausted")?;
        Ok(Self {
            id,
            kind,
            children: vec![],
        })
    }

    fn score_node(node: ScoreNode<'_>, next: &mut u64) -> Result<Self, &'static str> {
        let mut branch = Self::allocate(node.kind(), next)?;
        branch.children = node
            .children()
            .map(|child| Self::score_node(child, next))
            .collect::<Result<_, _>>()?;
        Ok(branch)
    }
}

/// Ordered siblings and their reverse locators. Slots never leave the document.
/// Only the live document may allocate keys. A clone is a snapshot of the
/// same document and retains its logical keys.
#[derive(Clone, Debug, Default)]
pub(in crate::project) struct IdentityIndex {
    next: u64,
    groups: Vec<NodeId>,
    assignments: Vec<NodeId>,
    nodes: HashMap<NodeId, Node>,
}

impl IdentityIndex {
    pub(in crate::project) fn build(project: &BlueData) -> Result<Self, &'static str> {
        let mut index = Self::default();
        for node in project.score.group_nodes() {
            let branch = index.allocate_score_branch(node)?;
            index.insert(None, index.groups.len(), branch);
        }
        for slot in 0..project.assignment.iter().len() {
            let branch = DetachedKeys::allocate(Kind::Assignment, &mut index.next)?;
            index.insert(None, slot, branch);
        }
        index.debug_validate(project);
        Ok(index)
    }

    pub(in crate::project) fn allocate_score_branch(
        &mut self,
        node: ScoreNode<'_>,
    ) -> Result<DetachedKeys, &'static str> {
        let mut next = self.next;
        let branch = DetachedKeys::score_node(node, &mut next)?;
        self.next = next;
        Ok(branch)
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
            Some(Kind::Layer) => kind == Kind::Placement,
            Some(Kind::Assignment) => false,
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
        let DetachedKeys { id, kind, children } = branch;
        let record = Node {
            kind,
            parent,
            slot,
            children: children.iter().map(|child| child.id).collect(),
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

    #[cfg(test)]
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

    #[cfg(test)]
    fn detach(&mut self, id: NodeId) -> DetachedKeys {
        let node = self.nodes.remove(&id).unwrap();
        DetachedKeys {
            id,
            kind: node.kind,
            children: node
                .children
                .into_iter()
                .map(|child| self.detach(child))
                .collect(),
        }
    }

    pub(in crate::project) fn groups(&self) -> &[NodeId] {
        &self.groups
    }

    pub(in crate::project) fn assignments(&self) -> &[NodeId] {
        &self.assignments
    }

    pub(in crate::project) fn children(&self, key: NodeId) -> &[NodeId] {
        &self.nodes[&key].children
    }

    pub(in crate::project) fn assignment_slot(&self, key: NodeId) -> Option<usize> {
        let node = self.nodes.get(&key)?;
        (node.kind == Kind::Assignment).then_some(node.slot)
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
        ) {
            let record = &index.nodes[&id];
            assert!(seen.insert(id));
            assert_eq!(
                (record.kind, record.parent, record.slot),
                (model.kind(), parent, slot)
            );
            assert_eq!(record.children.len(), model.child_count());
            for (slot, (child, child_id)) in model.children().zip(&record.children).enumerate() {
                visit(index, child, *child_id, Some(id), slot, seen);
            }
        }

        let mut seen = HashSet::new();
        assert_eq!(self.groups.len(), project.score.group_nodes().len());
        for (slot, (group, id)) in project.score.group_nodes().zip(&self.groups).enumerate() {
            visit(self, group, *id, None, slot, &mut seen);
        }
        assert_eq!(self.assignments.len(), project.assignment.iter().len());
        for (slot, id) in self.assignments.iter().enumerate() {
            assert!(seen.insert(*id));
            let node = &self.nodes[id];
            assert_eq!(
                (node.kind, node.parent, node.slot),
                (Kind::Assignment, None, slot)
            );
            assert!(node.children.is_empty());
        }
        assert_eq!(self.nodes.len(), seen.len());
        assert!(seen.iter().all(|id| id.0 < self.next));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtree_allocation_failure_leaves_the_counter_and_index_intact() {
        let mut doc = crate::project::ProjectDocument::default();
        let report = doc.load_xml(
            include_str!("../../../tests/targets.blue"),
            "fixture",
            "seed",
        );
        assert!(report.ok, "{report:?}");
        let project = doc.project().unwrap();
        let mut index = IdentityIndex {
            next: u64::MAX - 1,
            ..IdentityIndex::default()
        };
        assert!(
            index
                .allocate_score_branch(project.score.group_nodes().next().unwrap())
                .is_err()
        );
        assert_eq!(index.next, u64::MAX - 1);
        assert!(index.nodes.is_empty());
    }

    #[test]
    fn assignment_key_resolves_after_slot_swap_and_public_id_change() {
        use crate::project::{InstrumentEdit, ProjectDocument, ProjectEdit};

        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../tests/targets.blue").replace(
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
