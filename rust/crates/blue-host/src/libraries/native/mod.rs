//! Native Rust Unified Library backend replacing the Node.js storage helper
//! for library browsing, editing, migration, exchange, and recovery.
mod exchange;
mod payload;
mod recovery;
mod repository;
mod schema;
mod startup;
mod state;

use crate::libraries::{
    BrowsePage, Error, ExportPreview, ExportScope, ImportPreview, ImportResult, ItemPayload,
    LibraryType, Node, Profile, RecoveryAction, SearchPage, Snapshot,
};
use exchange::ExchangeState;
use payload::{classify_library_payload, validate_library_item_xml, validate_tree_name};
use repository::{NativeRepository, PayloadInput};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) fn db_err(error: rusqlite::Error) -> Error {
    Error::Rejected(format!("Library database error: {error}"))
}

pub(super) struct NativeClient {
    repo: Option<NativeRepository>,
    profile: Profile,
    migration_warning: Option<String>,
    exchange: ExchangeState,
    cancelled: Arc<AtomicBool>,
}

impl NativeClient {
    pub(super) fn open(
        profile: &Profile,
        cancelled: Arc<AtomicBool>,
    ) -> Result<(Self, Snapshot), Error> {
        let opened = startup::open_repository(profile, &cancelled, None)?;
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
                cancelled,
            },
            snapshot,
        ))
    }

    pub(super) fn recover(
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
                cancelled,
            },
            snapshot,
        ))
    }

    fn repo(&self) -> Result<&NativeRepository, Error> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        self.repo.as_ref().ok_or(Error::Closed)
    }

    pub(super) fn get_snapshot(&self) -> Result<Snapshot, Error> {
        let (content_revision, item_counts) = self.repo()?.get_snapshot()?;
        Ok(Snapshot {
            content_revision,
            item_counts,
            migration_warning: self.migration_warning.clone(),
        })
    }

    pub(super) fn get_root(&self, library_type: LibraryType) -> Result<Node, Error> {
        self.repo()?.get_root(library_type)
    }

    pub(super) fn get_node(&self, id: &str) -> Result<Node, Error> {
        self.repo()?.get_node(id)
    }

    pub(super) fn list_children_page(
        &self,
        parent_id: &str,
        offset: u32,
        limit: u32,
    ) -> Result<BrowsePage, Error> {
        self.repo()?.list_children_page(parent_id, offset, limit)
    }

    pub(super) fn list_children(&self, parent_id: &str) -> Result<Vec<Node>, Error> {
        self.repo()?.list_children(parent_id)
    }

    pub(super) fn search_items(
        &self,
        query: &str,
        library_type: Option<LibraryType>,
        offset: u32,
        limit: u32,
    ) -> Result<SearchPage, Error> {
        self.repo()?
            .search_items(query, library_type, offset, limit)
    }

    pub(super) fn get_item_payload(&self, node_id: &str) -> Result<ItemPayload, Error> {
        self.repo()?.get_item_payload(node_id)
    }

    pub(super) fn create_folder(
        &self,
        library_type: LibraryType,
        parent_id: &str,
        display_name: &str,
        expected_content_revision: Option<u64>,
    ) -> Result<Node, Error> {
        let name = validate_tree_name(display_name)?;
        self.repo()?
            .create_folder(library_type, parent_id, &name, expected_content_revision)
    }

    pub(super) fn rename_node(
        &self,
        node_id: &str,
        expected_revision: u64,
        display_name: &str,
    ) -> Result<Node, Error> {
        let name = validate_tree_name(display_name)?;
        self.repo()?.rename_node(node_id, expected_revision, &name)
    }

    pub(super) fn create_item(
        &self,
        library_type: LibraryType,
        parent_id: &str,
        display_name: &str,
        payload_xml: &str,
        expected_content_revision: Option<u64>,
    ) -> Result<Node, Error> {
        let name = validate_tree_name(display_name)?;
        validate_library_item_xml(library_type, payload_xml)?;
        let classified = classify_library_payload(
            library_type,
            payload_xml,
            "in-memory library",
            &format!("/{}", payload::expected_root_element(library_type)),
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

    pub(super) fn update_item(
        &self,
        node_id: &str,
        expected_revision: u64,
        display_name: &str,
        payload_xml: &str,
    ) -> Result<Node, Error> {
        let name = validate_tree_name(display_name)?;
        let repo = self.repo()?;
        let existing = repo.get_node(node_id)?;
        validate_library_item_xml(existing.library_type, payload_xml)?;
        let classified = classify_library_payload(
            existing.library_type,
            payload_xml,
            "in-memory library",
            &format!("/{}", payload::expected_root_element(existing.library_type)),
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

    pub(super) fn move_node(
        &self,
        node_id: &str,
        expected_revision: u64,
        parent_id: &str,
        target_index: u32,
        expected_parent_revision: Option<u64>,
        expected_content_revision: Option<u64>,
    ) -> Result<Node, Error> {
        self.repo()?.move_node(
            node_id,
            expected_revision,
            parent_id,
            target_index,
            expected_parent_revision,
            expected_content_revision,
        )
    }

    pub(super) fn reorder_node(
        &self,
        node_id: &str,
        expected_revision: u64,
        target_index: u32,
        expected_content_revision: Option<u64>,
    ) -> Result<Node, Error> {
        self.repo()?.reorder_node(
            node_id,
            expected_revision,
            target_index,
            expected_content_revision,
        )
    }

    pub(super) fn duplicate_node(
        &self,
        node_id: &str,
        expected_revision: u64,
        parent_id: Option<&str>,
        target_index: Option<u32>,
        expected_parent_revision: Option<u64>,
        expected_content_revision: Option<u64>,
    ) -> Result<Node, Error> {
        self.repo()?.duplicate_node(
            node_id,
            expected_revision,
            parent_id,
            target_index,
            expected_parent_revision,
            expected_content_revision,
        )
    }

    pub(super) fn list_descendant_node_ids(&self, node_id: &str) -> Result<Vec<String>, Error> {
        self.repo()?.list_descendant_node_ids(node_id)
    }

    pub(super) fn delete_node(
        &self,
        node_id: &str,
        expected_revision: u64,
        expected_ids: &[String],
        expected_content_revision: u64,
    ) -> Result<Vec<String>, Error> {
        self.repo()?.delete_node(
            node_id,
            expected_revision,
            expected_ids,
            expected_content_revision,
        )
    }

    pub(super) fn preview_import(&mut self, paths: &[PathBuf]) -> Result<ImportPreview, Error> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        let repo = self.repo.as_ref().ok_or(Error::Closed)?;
        self.exchange.preview_import(repo, paths)
    }

    pub(super) fn apply_import(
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

    pub(super) fn preview_export(
        &mut self,
        scope: ExportScope,
        destination: &std::path::Path,
    ) -> Result<ExportPreview, Error> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        let repo = self.repo.as_ref().ok_or(Error::Closed)?;
        self.exchange
            .preview_export(repo, &self.profile, scope, destination)
    }

    pub(super) fn apply_export(&mut self, preview_token: &str) -> Result<(), Error> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        let repo = self.repo.as_ref().ok_or(Error::Closed)?;
        self.exchange
            .apply_export(repo, &self.profile, preview_token)
    }

    pub(super) fn close(mut self) -> Result<(), Error> {
        if let Some(repo) = self.repo.take() {
            repo.close()?;
        }
        Ok(())
    }
}
