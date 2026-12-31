//! Native Rust client for Unified Library storage and Blue Share.
//!
//! Each client is owned by a background worker. Open, requests, close and drop
//! may block. Reopening after close or cancellation requires an explicit caller
//! decision.

mod discovery;
#[cfg(feature = "unified-library")]
mod exchange;
#[cfg(feature = "unified-library")]
mod payload;
#[cfg(feature = "unified-library")]
mod recovery;
#[cfg(feature = "unified-library")]
mod repository;
#[cfg(feature = "unified-library")]
mod schema;
mod share;
#[cfg(feature = "unified-library")]
mod share_transport;
#[cfg(feature = "unified-library")]
mod startup;
#[cfg(feature = "unified-library")]
mod state;
mod types;

pub use share::{
    ShareAccount, ShareAccountState, ShareCategory, ShareCategoryRef, ShareError, ShareIdentity,
    ShareImport, ShareKey, ShareKind, ShareOutcome, SharePage, ShareRequest, ShareResource,
    ShareResponse, ShareSource,
};
pub use types::{
    BrowsePage, ExportOutput, ExportPreview, ExportScope, ImportDiagnostic, ImportFolderChoice,
    ImportFolderConflict, ImportPreview, ImportResult, ImportSource, ImportStatus, ItemCounts,
    ItemPayload, LibraryType, Node, NodeKind, RecoveryAction, SearchItem, SearchPage, Snapshot,
    SupportStatus,
};

use std::{fmt, io, path::PathBuf};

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
    Io(io::Error),
    Rejected(String),
    Cancelled,
    Closed,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration(message) => f.write_str(message),
            Self::Io(error) => write!(f, "Library I/O failed: {error}"),
            Self::Rejected(message) => write!(f, "Library request rejected: {message}"),
            Self::Cancelled => f.write_str("Library operation cancelled"),
            Self::Closed => f.write_str("Library connection is closed"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(feature = "unified-library")]
pub(crate) fn db_err(error: rusqlite::Error) -> Error {
    Error::Rejected(format!("Library database error: {error}"))
}

#[cfg(feature = "unified-library")]
mod client {
    use super::{
        BrowsePage, Error, ExportPreview, ExportScope, ImportPreview, ImportResult, ItemPayload,
        LibraryType, Node, Profile, RecoveryAction, SearchPage, ShareError, ShareRequest,
        ShareResponse, Snapshot,
        exchange::ExchangeState,
        payload::{classify_library_payload, validate_library_item_xml, validate_tree_name},
        repository::{PayloadInput, Repository},
        share::ShareState,
        startup, types,
    };
    use std::{
        collections::{BTreeMap, HashSet},
        path::{Path, PathBuf},
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
    };

    /// Sequential native client owning the SQLite lifetime lease and Blue Share
    /// session for its lifetime.
    pub struct Client {
        repo: Option<Repository>,
        profile: Profile,
        migration_warning: Option<String>,
        exchange: ExchangeState,
        share: ShareState,
        cancelled: Arc<AtomicBool>,
    }

    impl Client {
        /// Open the Unified Library profile and hold its lifetime lease.
        pub fn open(
            profile: &Profile,
            cancelled: Arc<AtomicBool>,
        ) -> Result<(Self, Snapshot), Error> {
            let opened = startup::open_repository(profile, &cancelled, None)?;
            Self::finish_open(profile, cancelled, opened)
        }

        /// Open a profile for an explicitly authorized recovery action.
        pub fn recover(
            profile: &Profile,
            cancelled: Arc<AtomicBool>,
            action: RecoveryAction<'_>,
        ) -> Result<(Self, Snapshot), Error> {
            let backup = match action {
                RecoveryAction::Retry => return Self::open(profile, cancelled),
                RecoveryAction::Fresh => None,
                RecoveryAction::Restore(path) => Some(path),
            };
            let opened = startup::recover_library(profile, &cancelled, backup)?;
            Self::finish_open(profile, cancelled, opened)
        }

        fn finish_open(
            profile: &Profile,
            cancelled: Arc<AtomicBool>,
            opened: startup::StartupOpen,
        ) -> Result<(Self, Snapshot), Error> {
            let (content_revision, item_counts) = opened.repository.get_snapshot()?;
            let snapshot = Snapshot {
                content_revision,
                item_counts,
                migration_warning: opened.migration_warning.clone(),
            };
            Ok((
                Self {
                    repo: Some(opened.repository),
                    profile: profile.clone(),
                    migration_warning: opened.migration_warning,
                    exchange: ExchangeState::new(),
                    share: ShareState::new(),
                    cancelled,
                },
                snapshot,
            ))
        }

        /// Restrict Blue Share requests on this client to a loopback test server
        /// matching `http://127.0.0.1:<port>`.
        pub fn set_loopback_share_origin(&mut self, origin: &str) -> Result<(), Error> {
            self.share.set_loopback_origin(origin)
        }

        fn repo(&self) -> Result<&Repository, Error> {
            if self.cancelled.load(Ordering::Acquire) {
                return Err(Error::Cancelled);
            }
            self.repo.as_ref().ok_or(Error::Closed)
        }

        pub fn get_snapshot(&mut self) -> Result<Snapshot, Error> {
            let (content_revision, item_counts) = self.repo()?.get_snapshot()?;
            Ok(Snapshot {
                content_revision,
                item_counts,
                migration_warning: self.migration_warning.clone(),
            })
        }

        pub fn get_root(&mut self, library_type: LibraryType) -> Result<Node, Error> {
            self.repo()?.get_root(library_type)
        }

        pub fn get_node(&mut self, id: &str) -> Result<Node, Error> {
            self.repo()?.get_node(id)
        }

        pub fn list_children_page(
            &mut self,
            parent_id: &str,
            offset: u32,
            limit: u32,
        ) -> Result<BrowsePage, Error> {
            self.repo()?.list_children_page(parent_id, offset, limit)
        }

        pub fn list_children(&mut self, parent_id: &str) -> Result<Vec<Node>, Error> {
            self.repo()?.list_children(parent_id)
        }

        /// `None` searches all library types.
        pub fn search_items(
            &mut self,
            query: &str,
            library_type: Option<LibraryType>,
            offset: u32,
            limit: u32,
        ) -> Result<SearchPage, Error> {
            self.repo()?
                .search_items(query, library_type, offset, limit)
        }

        pub fn get_item_payload(&mut self, node_id: &str) -> Result<ItemPayload, Error> {
            self.repo()?.get_item_payload(node_id)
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
            let name = validate_tree_name(display_name)?;
            self.repo()?
                .create_folder(library_type, parent_id, &name, expected_content_revision)
        }

        pub fn rename_node(
            &mut self,
            node_id: &str,
            expected_revision: u64,
            display_name: &str,
        ) -> Result<Node, Error> {
            check_update_revision(expected_revision)?;
            let name = validate_tree_name(display_name)?;
            self.repo()?.rename_node(node_id, expected_revision, &name)
        }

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
            let name = validate_tree_name(display_name)?;
            validate_library_item_xml(library_type, payload_xml)?;
            let classified = classify_library_payload(
                library_type,
                payload_xml,
                "in-memory library",
                &format!("/{}", super::payload::expected_root_element(library_type)),
            )?;
            let input = PayloadInput {
                embedded_name: classified.embedded_name,
                object_type: classified.object_type,
                support_status: classified.support_status,
                support_reason_code: classified.support_reason_code,
                support_message: classified.support_message,
                payload_xml: classified.raw_xml,
                raw_hash: classified.raw_hash,
                canonical_content_hash: classified.canonical_content_hash,
                serializer_revision: Some("1".to_owned()),
                preview_json: classified.preview_json,
                dependency_json: classified.dependency_json,
                metadata_revision: 1,
            };
            self.repo()?.create_item(
                library_type,
                parent_id,
                &name,
                &input,
                expected_content_revision,
            )
        }

        pub fn update_item(
            &mut self,
            node_id: &str,
            expected_revision: u64,
            display_name: &str,
            payload_xml: &str,
        ) -> Result<Node, Error> {
            check_update_revision(expected_revision)?;
            let name = validate_tree_name(display_name)?;
            let repo = self.repo()?;
            let existing = repo.get_node(node_id)?;
            validate_library_item_xml(existing.library_type, payload_xml)?;
            let classified = classify_library_payload(
                existing.library_type,
                payload_xml,
                "in-memory library",
                &format!(
                    "/{}",
                    super::payload::expected_root_element(existing.library_type)
                ),
            )?;
            let input = PayloadInput {
                embedded_name: classified.embedded_name,
                object_type: classified.object_type,
                support_status: classified.support_status,
                support_reason_code: classified.support_reason_code,
                support_message: classified.support_message,
                payload_xml: classified.raw_xml,
                raw_hash: classified.raw_hash,
                canonical_content_hash: classified.canonical_content_hash,
                serializer_revision: Some("1".to_owned()),
                preview_json: classified.preview_json,
                dependency_json: classified.dependency_json,
                metadata_revision: 1,
            };
            repo.update_item(node_id, expected_revision, &name, &input)
        }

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
            self.repo()?.move_node(
                node_id,
                expected_revision,
                parent_id,
                target_index,
                expected_parent_revision,
                expected_content_revision,
            )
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
            self.repo()?.reorder_node(
                node_id,
                expected_revision,
                target_index,
                expected_content_revision,
            )
        }

        pub fn duplicate_node(
            &mut self,
            node_id: &str,
            expected_revision: u64,
            parent_id: Option<&str>,
            target_index: Option<u32>,
            expected_parent_revision: Option<u64>,
            expected_content_revision: Option<u64>,
        ) -> Result<Node, Error> {
            types::check_integer(expected_revision)?;
            check_revision(expected_parent_revision)?;
            check_revision(expected_content_revision)?;
            self.repo()?.duplicate_node(
                node_id,
                expected_revision,
                parent_id,
                target_index,
                expected_parent_revision,
                expected_content_revision,
            )
        }

        pub fn list_descendant_node_ids(&mut self, node_id: &str) -> Result<Vec<String>, Error> {
            self.repo()?.list_descendant_node_ids(node_id)
        }

        pub fn delete_node(
            &mut self,
            node_id: &str,
            expected_revision: u64,
            expected_ids: &[String],
            expected_content_revision: u64,
        ) -> Result<Vec<String>, Error> {
            types::check_integer(expected_revision)?;
            types::check_integer(expected_content_revision)?;
            let confirmed: HashSet<_> = expected_ids.iter().map(String::as_str).collect();
            if confirmed.len() != expected_ids.len() || !confirmed.contains(node_id) {
                return Err(Error::Configuration(
                    "Deletion confirmation must include the root and distinct descendant IDs"
                        .into(),
                ));
            }
            self.repo()?.delete_node(
                node_id,
                expected_revision,
                expected_ids,
                expected_content_revision,
            )
        }

        pub fn preview_import(&mut self, paths: &[PathBuf]) -> Result<ImportPreview, Error> {
            if self.cancelled.load(Ordering::Acquire) {
                return Err(Error::Cancelled);
            }
            let repo = self.repo.as_ref().ok_or(Error::Closed)?;
            self.exchange.preview_import(repo, paths)
        }

        pub fn apply_import(
            &mut self,
            preview_token: &str,
            folder_selections: &BTreeMap<String, String>,
        ) -> Result<ImportResult, Error> {
            if self.cancelled.load(Ordering::Acquire) {
                return Err(Error::Cancelled);
            }
            let repo = self.repo.as_ref().ok_or(Error::Closed)?;
            self.exchange
                .apply_import(repo, preview_token, folder_selections)
        }

        pub fn preview_export(
            &mut self,
            scope: ExportScope,
            destination: &Path,
        ) -> Result<ExportPreview, Error> {
            if self.cancelled.load(Ordering::Acquire) {
                return Err(Error::Cancelled);
            }
            let repo = self.repo.as_ref().ok_or(Error::Closed)?;
            self.exchange
                .preview_export(repo, &self.profile, scope, destination)
        }

        pub fn apply_export(&mut self, preview_token: &str) -> Result<(), Error> {
            if self.cancelled.load(Ordering::Acquire) {
                return Err(Error::Cancelled);
            }
            let repo = self.repo.as_ref().ok_or(Error::Closed)?;
            self.exchange
                .apply_export(repo, &self.profile, preview_token)
        }

        /// Perform one Blue Share interaction on this client's session and repository.
        pub fn share(
            &mut self,
            request: ShareRequest,
        ) -> Result<Result<ShareResponse, ShareError>, Error> {
            if self.cancelled.load(Ordering::Acquire) {
                return Err(Error::Cancelled);
            }
            if let ShareRequest::Prepare {
                expected_revision, ..
            } = &request
            {
                types::check_integer(*expected_revision)?;
            }
            let repo = self.repo.as_ref().ok_or(Error::Closed)?;
            self.share.handle(repo, request)
        }

        /// Cleanly close the SQLite connection and release the lifetime lease.
        pub fn close(mut self) -> Result<(), Error> {
            if let Some(repo) = self.repo.take() {
                repo.close()?;
            }
            Ok(())
        }
    }

    fn check_update_revision(expected_revision: u64) -> Result<(), Error> {
        types::check_integer(expected_revision.saturating_add(1))
    }

    fn check_revision(revision: Option<u64>) -> Result<(), Error> {
        if let Some(revision) = revision {
            types::check_integer(revision)?;
        }
        Ok(())
    }
}

#[cfg(feature = "unified-library")]
pub use client::Client;
