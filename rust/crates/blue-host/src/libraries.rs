//! Native client for the fixed Unified Library storage helper.
//!
//! Each client is owned by a background worker. Open, requests, close and
//! drop may block. A cancelled or broken stream is retired before returning
//! to its owner. Reopening requires an explicit decision by the caller.

mod discovery;
mod exchange;
#[cfg(feature = "unified-library")]
mod native;
mod share;
mod transport;
mod wire;

pub use exchange::{
    ExportOutput, ExportPreview, ExportScope, ImportDiagnostic, ImportFolderChoice,
    ImportFolderConflict, ImportPreview, ImportResult, ImportSource, ImportStatus, RecoveryAction,
};
pub use share::{
    ShareAccount, ShareAccountState, ShareCategory, ShareCategoryRef, ShareError, ShareIdentity,
    ShareImport, ShareKey, ShareKind, ShareOutcome, SharePage, ShareRequest, ShareResource,
    ShareResponse, ShareSource,
};
pub use wire::{
    BrowsePage, ItemCounts, ItemPayload, LibraryType, Node, NodeKind, SearchItem, SearchPage,
    Snapshot, SupportStatus,
};

use serde::{Serialize, de::DeserializeOwned};
use std::{
    collections::HashSet,
    fmt, io,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};
use transport::{Budget, Transport};
use wire::{CreateNode, CreatedItem, Operation};

const NO_ARGS: [(); 0] = [];

/// Explicit, trusted application paths. The caller owns runtime discovery.
#[derive(Clone, Debug)]
pub struct Runtime {
    pub node: PathBuf,
    pub helper: PathBuf,
}

/// Paths supplied by the caller to a single repository; startup never falls
/// back to another database or profile.
#[derive(Clone, Debug)]
pub struct Profile {
    pub database: PathBuf,
    pub legacy: PathBuf,
    pub state: PathBuf,
}

#[derive(Debug)]
pub enum Error {
    Configuration(String),
    Launch(io::Error),
    Io(io::Error),
    Protocol(String),
    Rejected(String),
    Cancelled,
    Timeout,
    Closed,
    /// The helper may have committed the edit before the connection failed.
    /// Read the repository through a newly opened client before choosing what to do next.
    UnconfirmedMutation {
        operation: &'static str,
        source: Box<Error>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration(message) => f.write_str(message),
            Self::Launch(error) => write!(f, "Could not launch the library helper: {error}"),
            Self::Io(error) => write!(f, "Library helper I/O failed: {error}"),
            Self::Protocol(message) => write!(f, "Invalid library helper protocol: {message}"),
            Self::Rejected(message) => write!(f, "Library helper rejected the request: {message}"),
            Self::Cancelled => f.write_str("Library operation cancelled"),
            Self::Timeout => f.write_str("Library helper timed out"),
            Self::Closed => f.write_str("Library helper connection is closed"),
            Self::UnconfirmedMutation { operation, source } => {
                write!(f, "Library {operation} may have committed: {source}")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Launch(error) | Self::Io(error) => Some(error),
            Self::UnconfirmedMutation { source, .. } => Some(source),
            _ => None,
        }
    }
}

enum Backend {
    Helper {
        transport: Option<Transport>,
        timeout: Duration,
        cancelled: Arc<AtomicBool>,
        next_id: u64,
    },
    #[cfg(feature = "unified-library")]
    Native(Box<native::NativeClient>),
}

/// Sequential client. A repository refusal leaves the connection usable.
/// A transport or protocol failure closes it and never retries a mutation.
pub struct Client {
    backend: Backend,
}

impl Client {
    /// Open the Unified Library profile natively in Rust without Node.js.
    #[cfg(feature = "unified-library")]
    pub fn open_native(
        profile: &Profile,
        cancelled: Arc<AtomicBool>,
    ) -> Result<(Self, Snapshot), Error> {
        let (native, snapshot) = native::NativeClient::open(profile, cancelled)?;
        Ok((
            Self {
                backend: Backend::Native(Box::new(native)),
            },
            snapshot,
        ))
    }

    /// Launch the app-owned helper and complete its initial snapshot handshake.
    /// The cancellation flag covers this client's entire lifetime.
    pub fn open(
        runtime: &Runtime,
        profile: &Profile,
        timeout: Duration,
        cancelled: Arc<AtomicBool>,
    ) -> Result<(Self, Snapshot), Error> {
        let budget = Budget::new(timeout, &cancelled)?;
        let mut client = Self::launch(runtime, profile, timeout, cancelled, &budget, false)?;
        let snapshot = client.call(Operation::GetSnapshot, &NO_ARGS, budget).map_err(|error| {
            match error {
                Error::Protocol(detail) => Error::Protocol(format!(
                    "{detail}. Check BLUE_LIBRARY_NODE supports node:sqlite and rebuild the library helper."
                )),
                other => other,
            }
        })?;
        Ok((client, snapshot))
    }
    fn launch(
        runtime: &Runtime,
        profile: &Profile,
        timeout: Duration,
        cancelled: Arc<AtomicBool>,
        budget: &Budget,
        recovery_only: bool,
    ) -> Result<Self, Error> {
        budget.check()?;
        validate_path("Node executable", &runtime.node, false)?;
        validate_path("library helper", &runtime.helper, true)?;
        validate_path("library database", &profile.database, true)?;
        validate_path("legacy library directory", &profile.legacy, true)?;
        validate_path("library migration state", &profile.state, true)?;
        if let Some(parent) = profile.database.parent() {
            std::fs::create_dir_all(parent).map_err(Error::Io)?;
        }
        let mut command = Command::new(&runtime.node);
        command.arg(&runtime.helper);
        if recovery_only {
            command.arg("--recover");
        }
        command
            .arg("--database")
            .arg(&profile.database)
            .arg("--legacy")
            .arg(&profile.legacy)
            .arg("--state")
            .arg(&profile.state)
            .env_remove("NODE_OPTIONS")
            .env_remove("NODE_PATH");
        budget.check()?;

        Ok(Self {
            backend: Backend::Helper {
                transport: Some(Transport::spawn(command)?),
                timeout,
                cancelled,
                next_id: 1,
            },
        })
    }

    pub fn get_snapshot(&mut self) -> Result<Snapshot, Error> {
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.get_snapshot(),
            Backend::Helper { .. } => self.request(Operation::GetSnapshot, &NO_ARGS),
        }
    }

    pub fn get_root(&mut self, library_type: LibraryType) -> Result<Node, Error> {
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.get_root(library_type),
            Backend::Helper { .. } => self.request(Operation::GetRoot, &[library_type]),
        }
    }

    pub fn get_node(&mut self, id: &str) -> Result<Node, Error> {
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.get_node(id),
            Backend::Helper { .. } => self.request(Operation::GetNode, &[id]),
        }
    }

    pub fn list_children_page(
        &mut self,
        parent_id: &str,
        offset: u32,
        limit: u32,
    ) -> Result<BrowsePage, Error> {
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.list_children_page(parent_id, offset, limit),
            Backend::Helper { .. } => {
                self.request(Operation::ListChildrenPage, &(parent_id, offset, limit))
            }
        }
    }

    pub fn list_children(&mut self, parent_id: &str) -> Result<Vec<Node>, Error> {
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.list_children(parent_id),
            Backend::Helper { .. } => self.request(Operation::ListChildren, &[parent_id]),
        }
    }

    /// `None` searches all library types.
    pub fn search_items(
        &mut self,
        query: &str,
        library_type: Option<LibraryType>,
        offset: u32,
        limit: u32,
    ) -> Result<SearchPage, Error> {
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.search_items(query, library_type, offset, limit),
            Backend::Helper { .. } => self.request(
                Operation::SearchItems,
                &(
                    query,
                    library_type.map_or("all", LibraryType::as_str),
                    offset,
                    limit,
                ),
            ),
        }
    }

    pub fn get_item_payload(&mut self, node_id: &str) -> Result<ItemPayload, Error> {
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.get_item_payload(node_id),
            Backend::Helper { .. } => self.request(Operation::GetItemPayload, &[node_id]),
        }
    }

    pub fn create_folder(
        &mut self,
        library_type: LibraryType,
        parent_id: &str,
        display_name: &str,
    ) -> Result<Node, Error> {
        self.create_folder_checked(library_type, parent_id, display_name, None)
    }

    pub fn create_folder_at_revision(
        &mut self,
        library_type: LibraryType,
        parent_id: &str,
        display_name: &str,
        expected_content_revision: u64,
    ) -> Result<Node, Error> {
        self.create_folder_checked(
            library_type,
            parent_id,
            display_name,
            Some(expected_content_revision),
        )
    }

    fn create_folder_checked(
        &mut self,
        library_type: LibraryType,
        parent_id: &str,
        display_name: &str,
        expected_content_revision: Option<u64>,
    ) -> Result<Node, Error> {
        check_revision(expected_content_revision)?;
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.create_folder(
                library_type,
                parent_id,
                display_name,
                expected_content_revision,
            ),
            Backend::Helper { .. } => self.confirm_mutation(
                Operation::CreateFolder,
                &[CreateNode {
                    library_type,
                    parent_id,
                    display_name,
                    expected_content_revision,
                }],
                |node: &Node| created_at(node, library_type, NodeKind::Folder, parent_id),
            ),
        }
    }

    pub fn rename_node(
        &mut self,
        node_id: &str,
        expected_revision: u64,
        display_name: &str,
    ) -> Result<Node, Error> {
        check_update_revision(expected_revision)?;
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.rename_node(node_id, expected_revision, display_name),
            Backend::Helper { .. } => self.confirm_mutation(
                Operation::RenameNode,
                &(node_id, expected_revision, display_name),
                |node: &Node| has_next_revision(node, node_id, expected_revision),
            ),
        }
    }

    /// The helper classifies the supplied XML before storing it. The client
    /// does not execute or import the payload into a project.
    pub fn create_item(
        &mut self,
        library_type: LibraryType,
        parent_id: &str,
        display_name: &str,
        payload_xml: &str,
    ) -> Result<Node, Error> {
        self.create_item_checked(library_type, parent_id, display_name, payload_xml, None)
    }

    pub fn create_item_at_revision(
        &mut self,
        library_type: LibraryType,
        parent_id: &str,
        display_name: &str,
        payload_xml: &str,
        expected_content_revision: u64,
    ) -> Result<Node, Error> {
        self.create_item_checked(
            library_type,
            parent_id,
            display_name,
            payload_xml,
            Some(expected_content_revision),
        )
    }

    fn create_item_checked(
        &mut self,
        library_type: LibraryType,
        parent_id: &str,
        display_name: &str,
        payload_xml: &str,
        expected_content_revision: Option<u64>,
    ) -> Result<Node, Error> {
        check_revision(expected_content_revision)?;
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.create_item(
                library_type,
                parent_id,
                display_name,
                payload_xml,
                expected_content_revision,
            ),
            Backend::Helper { .. } => self.confirm_mutation(
                Operation::CreateItem,
                &[CreatedItem {
                    node: CreateNode {
                        library_type,
                        parent_id,
                        display_name,
                        expected_content_revision,
                    },
                    payload_xml,
                }],
                |node: &Node| created_at(node, library_type, NodeKind::Item, parent_id),
            ),
        }
    }

    /// Save an accepted draft and the independent display name at the same revision.
    pub fn update_item(
        &mut self,
        node_id: &str,
        expected_revision: u64,
        display_name: &str,
        payload_xml: &str,
    ) -> Result<Node, Error> {
        check_update_revision(expected_revision)?;
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => {
                native.update_item(node_id, expected_revision, display_name, payload_xml)
            }
            Backend::Helper { .. } => self.confirm_mutation(
                Operation::UpdateItem,
                &(node_id, expected_revision, display_name, payload_xml),
                |node: &Node| {
                    node.node_kind == NodeKind::Item
                        && has_next_revision(node, node_id, expected_revision)
                },
            ),
        }
    }

    /// Move to a zero-based destination index. Indices beyond the last sibling append.
    pub fn move_node(
        &mut self,
        node_id: &str,
        expected_revision: u64,
        parent_id: &str,
        target_index: u32,
        expected_parent_revision: Option<u64>,
        expected_content_revision: Option<u64>,
    ) -> Result<Node, Error> {
        check_update_revision(expected_revision)?;
        check_revision(expected_parent_revision)?;
        check_revision(expected_content_revision)?;
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.move_node(
                node_id,
                expected_revision,
                parent_id,
                target_index,
                expected_parent_revision,
                expected_content_revision,
            ),
            Backend::Helper { .. } => self.confirm_mutation(
                Operation::MoveNode,
                &(
                    node_id,
                    expected_revision,
                    parent_id,
                    target_index,
                    expected_parent_revision,
                    expected_content_revision,
                ),
                |node: &Node| {
                    has_next_revision(node, node_id, expected_revision)
                        && node.parent_id.as_deref() == Some(parent_id)
                },
            ),
        }
    }

    pub fn reorder_node(
        &mut self,
        node_id: &str,
        expected_revision: u64,
        target_index: u32,
        expected_content_revision: Option<u64>,
    ) -> Result<Node, Error> {
        check_update_revision(expected_revision)?;
        check_revision(expected_content_revision)?;
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.reorder_node(
                node_id,
                expected_revision,
                target_index,
                expected_content_revision,
            ),
            Backend::Helper { .. } => self.confirm_mutation(
                Operation::ReorderNode,
                &(
                    node_id,
                    expected_revision,
                    target_index,
                    expected_content_revision,
                ),
                |node: &Node| has_next_revision(node, node_id, expected_revision),
            ),
        }
    }

    /// Copy a node and its contents independently. Omit the parent to copy in place.
    pub fn duplicate_node(
        &mut self,
        node_id: &str,
        expected_revision: u64,
        parent_id: Option<&str>,
        target_index: Option<u32>,
        expected_parent_revision: Option<u64>,
        expected_content_revision: Option<u64>,
    ) -> Result<Node, Error> {
        wire::check_integer(expected_revision)?;
        check_revision(expected_parent_revision)?;
        check_revision(expected_content_revision)?;
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.duplicate_node(
                node_id,
                expected_revision,
                parent_id,
                target_index,
                expected_parent_revision,
                expected_content_revision,
            ),
            Backend::Helper { .. } => self.confirm_mutation(
                Operation::DuplicateNode,
                &(
                    node_id,
                    expected_revision,
                    parent_id,
                    target_index,
                    expected_parent_revision,
                    expected_content_revision,
                ),
                |node: &Node| {
                    is_created(node)
                        && node.id != node_id
                        && node.parent_id.is_some()
                        && parent_id.is_none_or(|parent| node.parent_id.as_deref() == Some(parent))
                },
            ),
        }
    }

    /// Read the exact node IDs to use in a deletion confirmation.
    pub fn list_descendant_node_ids(&mut self, node_id: &str) -> Result<Vec<String>, Error> {
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.list_descendant_node_ids(node_id),
            Backend::Helper { .. } => self.request(Operation::ListDescendantNodeIds, &[node_id]),
        }
    }

    /// Remove only the confirmed subtree at its reviewed store revision.
    /// Its root is included in the returned IDs.
    pub fn delete_node(
        &mut self,
        node_id: &str,
        expected_revision: u64,
        expected_ids: &[String],
        expected_content_revision: u64,
    ) -> Result<Vec<String>, Error> {
        wire::check_integer(expected_revision)?;
        wire::check_integer(expected_content_revision)?;
        let confirmed: HashSet<_> = expected_ids.iter().map(String::as_str).collect();
        if confirmed.len() != expected_ids.len() || !confirmed.contains(node_id) {
            return Err(Error::Configuration(
                "Deletion confirmation must include the root and distinct descendant IDs".into(),
            ));
        }
        match &self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.delete_node(
                node_id,
                expected_revision,
                expected_ids,
                expected_content_revision,
            ),
            Backend::Helper { .. } => self.confirm_mutation(
                Operation::DeleteNode,
                &(
                    node_id,
                    expected_revision,
                    expected_ids,
                    expected_content_revision,
                ),
                |ids: &Vec<String>| {
                    ids.len() == confirmed.len()
                        && ids.iter().map(String::as_str).collect::<HashSet<_>>() == confirmed
                },
            ),
        }
    }

    /// Request a clean SQLite shutdown, then wait for the process to exit.
    /// Dropping a client or failing shutdown instead retires the child.
    pub fn close(mut self) -> Result<(), Error> {
        match self.backend {
            #[cfg(feature = "unified-library")]
            Backend::Native(native) => native.close(),
            Backend::Helper {
                ref mut transport,
                timeout,
                ref cancelled,
                ref mut next_id,
            } => {
                let budget = Budget::new(timeout, cancelled)?;
                call_helper::<(), _>(
                    transport,
                    next_id,
                    Operation::Close,
                    &NO_ARGS,
                    budget.clone(),
                )?;
                transport.as_mut().ok_or(Error::Closed)?.wait(&budget)
            }
        }
    }

    fn confirm_mutation<T: DeserializeOwned, A: Serialize>(
        &mut self,
        operation: Operation,
        args: &A,
        matches: impl FnOnce(&T) -> bool,
    ) -> Result<T, Error> {
        let receipt = self.request(operation, args)?;
        if !matches(&receipt) {
            match &mut self.backend {
                Backend::Helper { transport, .. } => {
                    transport.take();
                }
                #[cfg(feature = "unified-library")]
                Backend::Native(_) => {}
            }
            return Err(Error::UnconfirmedMutation {
                operation: operation.name(),
                source: Box::new(Error::Protocol(
                    "Mutation receipt differs from the request".into(),
                )),
            });
        }
        Ok(receipt)
    }

    fn request<T: DeserializeOwned, A: Serialize>(
        &mut self,
        operation: Operation,
        args: &A,
    ) -> Result<T, Error> {
        match &mut self.backend {
            Backend::Helper {
                transport,
                timeout,
                cancelled,
                next_id,
            } => {
                let budget = Budget::new(*timeout, cancelled)?;
                call_helper(transport, next_id, operation, args, budget)
            }
            #[cfg(feature = "unified-library")]
            Backend::Native(_) => Err(Error::Configuration(
                "Operation requires the library helper backend.".into(),
            )),
        }
    }

    fn call<T: DeserializeOwned, A: Serialize>(
        &mut self,
        operation: Operation,
        args: &A,
        budget: Budget,
    ) -> Result<T, Error> {
        match &mut self.backend {
            Backend::Helper {
                transport, next_id, ..
            } => call_helper(transport, next_id, operation, args, budget),
            #[cfg(feature = "unified-library")]
            Backend::Native(_) => Err(Error::Configuration(
                "Operation requires the library helper backend.".into(),
            )),
        }
    }
}

fn call_helper<T: DeserializeOwned, A: Serialize>(
    transport_slot: &mut Option<Transport>,
    next_id: &mut u64,
    operation: Operation,
    args: &A,
    budget: Budget,
) -> Result<T, Error> {
    let transport = transport_slot.as_mut().ok_or(Error::Closed)?;
    if let Err(error) = budget.check() {
        transport_slot.take();
        return Err(error);
    }
    let id = *next_id;
    wire::check_integer(id)?;
    let request = wire::encode(id, operation, args)?;
    if let Err(error) = budget.check() {
        transport_slot.take();
        return Err(error);
    }

    *next_id += 1;
    if let Err(error) = transport.send(request, budget.clone()) {
        transport_slot.take();
        return Err(error);
    }
    let result = transport
        .receive(&budget)
        .and_then(|reply| wire::decode(&reply, id))
        .and_then(|reply| budget.check().map(|()| reply));
    match result {
        Ok(result) => result.map_err(Error::Rejected),
        Err(error) => {
            transport_slot.take();
            if operation.mutates() {
                return Err(Error::UnconfirmedMutation {
                    operation: operation.name(),
                    source: Box::new(error),
                });
            }
            Err(error)
        }
    }
}

fn is_created(node: &Node) -> bool {
    !node.id.trim().is_empty() && node.revision == 1 && node.node_kind != NodeKind::Root
}

fn created_at(node: &Node, library_type: LibraryType, kind: NodeKind, parent_id: &str) -> bool {
    is_created(node)
        && node.id != parent_id
        && node.library_type == library_type
        && node.node_kind == kind
        && node.parent_id.as_deref() == Some(parent_id)
}

fn check_update_revision(expected_revision: u64) -> Result<(), Error> {
    wire::check_integer(expected_revision.saturating_add(1))
}

fn has_next_revision(node: &Node, id: &str, previous: u64) -> bool {
    node.id == id && node.revision == previous + 1 && node.node_kind != NodeKind::Root
}

fn check_revision(revision: Option<u64>) -> Result<(), Error> {
    if let Some(revision) = revision {
        wire::check_integer(revision)?;
    }
    Ok(())
}

fn validate_path(label: &str, path: &Path, node_argument: bool) -> Result<(), Error> {
    if !path.is_absolute() {
        return Err(Error::Configuration(format!(
            "{label} requires an absolute path"
        )));
    }
    // Node's argv is text. Reject a path it would otherwise decode lossily
    // while passing valid paths to Command in their native form.
    if node_argument && path.to_str().is_none() {
        return Err(Error::Configuration(format!(
            "{label} cannot be represented in Node arguments"
        )));
    }
    Ok(())
}
