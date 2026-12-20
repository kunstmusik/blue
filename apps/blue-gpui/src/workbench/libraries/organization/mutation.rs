//! Owning worker executes these bounded library requests serially.
use blue_host::libraries::{Client, Error, LibraryType, Node};

#[derive(Clone, Debug)]
pub(in crate::workbench) enum Mutation {
    Insert {
        kind: LibraryType,
        parent: String,
        name: String,
        xml: String,
    },
    CreateFolder {
        kind: LibraryType,
        parent: String,
        name: String,
    },
    Rename {
        id: String,
        revision: u64,
        name: String,
    },
    Duplicate {
        id: String,
        revision: u64,
    },
    Move {
        id: String,
        revision: u64,
        destination: String,
        destination_revision: u64,
    },
    Reorder {
        id: String,
        revision: u64,
        index: u32,
    },
    PrepareDelete {
        id: String,
        revision: u64,
    },
    Delete {
        id: String,
        revision: u64,
        expected_ids: Vec<String>,
    },
}

#[derive(Debug)]
pub(in crate::workbench) enum MutationResult {
    Node(Node),
    PreparedDelete(Vec<String>),
    Deleted(Vec<String>),
}

#[derive(Clone, Debug)]
pub(in crate::workbench) struct MutationRequest {
    pub ticket: u64,
    pub store_revision: u64,
    pub mutation: Mutation,
}

impl Mutation {
    pub(in crate::workbench) fn is_write(&self) -> bool {
        !matches!(self, Self::PrepareDelete { .. })
    }

    pub(in crate::workbench) fn conflicts_with_draft(&self, draft_id: &str) -> bool {
        match self {
            Self::Rename { id, .. } | Self::Move { id, .. } | Self::Reorder { id, .. } => {
                id == draft_id
            }
            Self::Delete { expected_ids, .. } => expected_ids.iter().any(|id| id == draft_id),
            _ => false,
        }
    }
}

impl MutationRequest {
    pub(in crate::workbench) fn execute(
        &self,
        client: &mut Client,
    ) -> Result<MutationResult, Error> {
        let revision = Some(self.store_revision);
        let node = match &self.mutation {
            Mutation::Insert {
                kind,
                parent,
                name,
                xml,
            } => client.create_item_at_revision(*kind, parent, name, xml, self.store_revision)?,
            Mutation::CreateFolder { kind, parent, name } => {
                client.create_folder_at_revision(*kind, parent, name, self.store_revision)?
            }
            Mutation::Rename { id, revision, name } => client.rename_node(id, *revision, name)?,
            Mutation::Duplicate {
                id, revision: node, ..
            } => client.duplicate_node(id, *node, None, None, None, revision)?,
            Mutation::Move {
                id,
                revision: node,
                destination,
                destination_revision,
            } => client.move_node(
                id,
                *node,
                destination,
                u32::MAX,
                Some(*destination_revision),
                revision,
            )?,
            Mutation::Reorder {
                id,
                revision: node,
                index,
            } => client.reorder_node(id, *node, *index, revision)?,
            Mutation::PrepareDelete { id, revision: node } => {
                let latest = client.get_node(id)?;
                if latest.revision != *node
                    || client.get_snapshot()?.content_revision != self.store_revision
                {
                    return Err(Error::Rejected(
                        "The library changed. Refresh before deleting.".into(),
                    ));
                }
                let ids = client.list_descendant_node_ids(id)?;
                if client.get_snapshot()?.content_revision != self.store_revision
                    || !ids.iter().any(|affected| affected == id)
                {
                    return Err(Error::Rejected(
                        "The library changed. Refresh before deleting.".into(),
                    ));
                }
                return Ok(MutationResult::PreparedDelete(ids));
            }
            Mutation::Delete {
                id,
                revision: node,
                expected_ids,
            } => {
                return client
                    .delete_node(id, *node, expected_ids, self.store_revision)
                    .map(MutationResult::Deleted);
            }
        };
        Ok(MutationResult::Node(node))
    }
}
