//! Shared Unified Library domain types and integer bounds.

#[cfg(feature = "unified-library")]
use super::Error;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

#[cfg(feature = "unified-library")]
const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LibraryType {
    Instrument,
    Udo,
    SoundObject,
    Effect,
}

impl LibraryType {
    #[cfg(feature = "unified-library")]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Instrument => "instrument",
            Self::Udo => "udo",
            Self::SoundObject => "soundObject",
            Self::Effect => "effect",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum NodeKind {
    Root,
    Folder,
    Item,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum SupportStatus {
    Supported,
    Unsupported,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: String,
    pub library_type: LibraryType,
    pub node_kind: NodeKind,
    pub parent_id: Option<String>,
    pub display_name: String,
    pub search_name: String,
    pub sort_index: u64,
    pub revision: u64,
    pub created_at: String,
    pub updated_at: String,
    pub created_by_import_batch_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub content_revision: u64,
    pub item_counts: ItemCounts,
    pub migration_warning: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ItemCounts {
    pub instrument: u64,
    pub udo: u64,
    pub sound_object: u64,
    pub effect: u64,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ItemPayload {
    pub node_id: String,
    pub embedded_name: Option<String>,
    pub object_type: String,
    pub support_status: SupportStatus,
    pub support_reason_code: Option<String>,
    pub support_message: Option<String>,
    pub payload_xml: String,
    pub raw_hash: String,
    pub canonical_content_hash: String,
    pub serializer_revision: Option<String>,
    pub preview: Map<String, Value>,
    pub dependencies: Map<String, Value>,
    pub metadata_revision: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchItem {
    pub node: Node,
    pub object_type: String,
    pub support_status: SupportStatus,
    pub breadcrumb: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BrowsePage {
    pub nodes: Vec<Node>,
    pub has_more: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub items: Vec<SearchItem>,
    pub has_more: bool,
    pub total: u64,
}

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

#[cfg(feature = "unified-library")]
pub(super) fn check_integer(value: u64) -> Result<(), Error> {
    if value > MAX_SAFE_INTEGER {
        return Err(Error::Configuration(
            "Library integer exceeds the safe integer range".into(),
        ));
    }
    Ok(())
}
