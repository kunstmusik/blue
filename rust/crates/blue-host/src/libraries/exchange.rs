//! Typed review and confirmation of one helper-owned file exchange.
use super::{Client, Error, LibraryType, Profile, Runtime, Snapshot, wire::Operation};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub preview_token: String,
    pub expires_at: u64,
    pub content_revision: u64,
    pub sources: Vec<ImportSource>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportSource {
    pub source_path: PathBuf,
    pub source_hash: String,
    pub library_type: Option<LibraryType>,
    pub folder_count: u64,
    pub item_count: u64,
    pub unsupported_count: u64,
    pub exact_duplicate_count: u64,
    pub alias_conflict_count: u64,
    pub ambiguous_folder_count: u64,
    pub folder_conflicts: Vec<ImportFolderConflict>,
    #[serde(default)]
    pub diagnostics: Vec<ImportDiagnostic>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportFolderConflict {
    pub conflict_id: String,
    pub source_breadcrumb: Vec<String>,
    pub candidates: Vec<ImportFolderChoice>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportFolderChoice {
    pub node_id: String,
    pub breadcrumb: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct ImportDiagnostic {
    pub code: String,
    pub severity: String,
    pub path: String,
    pub message: String,
    pub recovery: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ImportStatus {
    Completed,
    Partial,
    Failed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub batch_id: String,
    pub status: ImportStatus,
    pub created_node_count: u64,
    pub exact_duplicate_count: u64,
    pub alias_count: u64,
    #[serde(default)]
    pub diagnostics: Vec<ImportDiagnostic>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExportScope {
    Current(LibraryType),
    All,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExportPreview {
    pub preview_token: String,
    pub content_revision: u64,
    pub outputs: Vec<ExportOutput>,
    pub unrepresentable_count: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExportOutput {
    pub library_type: LibraryType,
    pub target_path: PathBuf,
    pub item_count: u64,
    pub unsupported_preserved_count: u64,
    pub overwrites_existing: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum RecoveryAction<'a> {
    Retry,
    Fresh,
    Restore(&'a Path),
}

impl Client {
    /// Recover a Unified Library profile natively in Rust without Node.js.
    #[cfg(feature = "unified-library")]
    pub fn recover_native(
        profile: &Profile,
        cancelled: Arc<AtomicBool>,
        action: RecoveryAction<'_>,
    ) -> Result<(Self, Snapshot), Error> {
        let (native, snapshot) = super::native::NativeClient::recover(profile, cancelled, action)?;
        Ok((
            Self {
                backend: super::Backend::Native(Box::new(native)),
            },
            snapshot,
        ))
    }

    /// Open a new helper for an explicitly authorized recovery operation. A
    /// retry uses ordinary startup. Replacement takes an exclusive profile lease.
    pub fn recover(
        runtime: &Runtime,
        profile: &Profile,
        timeout: Duration,
        cancelled: Arc<AtomicBool>,
        action: RecoveryAction<'_>,
    ) -> Result<(Self, Snapshot), Error> {
        let (operation, args) = match action {
            RecoveryAction::Retry => return Self::open(runtime, profile, timeout, cancelled),
            RecoveryAction::Fresh => (Operation::RecoverFresh, vec![]),
            RecoveryAction::Restore(path) => (Operation::RecoverBackup, vec![path_argument(path)?]),
        };
        let budget = super::Budget::new(timeout, &cancelled)?;
        let mut client = Self::launch(runtime, profile, timeout, cancelled, &budget, true)?;
        let snapshot = client.call(operation, &args, budget)?;
        Ok((client, snapshot))
    }

    /// The review is valid only in this helper, at the reviewed store revision.
    pub fn preview_import(&mut self, paths: &[PathBuf]) -> Result<ImportPreview, Error> {
        match &mut self.backend {
            #[cfg(feature = "unified-library")]
            super::Backend::Native(native) => native.preview_import(paths),
            super::Backend::Helper { .. } => {
                let paths = paths
                    .iter()
                    .map(|path| path_argument(path))
                    .collect::<Result<Vec<_>, _>>()?;
                self.request(Operation::PreviewImport, &[paths])
            }
        }
    }

    pub fn apply_import(
        &mut self,
        preview_token: &str,
        folder_selections: &BTreeMap<String, String>,
    ) -> Result<ImportResult, Error> {
        match &mut self.backend {
            #[cfg(feature = "unified-library")]
            super::Backend::Native(native) => native.apply_import(preview_token, folder_selections),
            super::Backend::Helper { .. } => {
                self.request(Operation::ApplyImport, &(preview_token, folder_selections))
            }
        }
    }

    /// Review a single library file or all libraries in an existing directory.
    pub fn preview_export(
        &mut self,
        scope: ExportScope,
        destination: &Path,
    ) -> Result<ExportPreview, Error> {
        match &mut self.backend {
            #[cfg(feature = "unified-library")]
            super::Backend::Native(native) => native.preview_export(scope, destination),
            super::Backend::Helper { .. } => {
                let scope = match scope {
                    ExportScope::Current(kind) => kind.as_str(),
                    ExportScope::All => "all",
                };
                self.request(
                    Operation::PreviewExport,
                    &(scope, path_argument(destination)?),
                )
            }
        }
    }

    /// Confirm exactly the reviewed files, including any recorded overwrites.
    pub fn apply_export(&mut self, preview_token: &str) -> Result<(), Error> {
        match &mut self.backend {
            #[cfg(feature = "unified-library")]
            super::Backend::Native(native) => native.apply_export(preview_token),
            super::Backend::Helper { .. } => self.request(Operation::ApplyExport, &[preview_token]),
        }
    }
}

fn path_argument(path: &Path) -> Result<&str, Error> {
    super::validate_path("Library file", path, true)?;
    path.to_str()
        .filter(|text| !text.contains('\0'))
        .ok_or_else(|| Error::Configuration("Library file cannot be represented as a path".into()))
}
