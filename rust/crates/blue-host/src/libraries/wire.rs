//! Wire shapes follow the fixed version 1 helper and the Unified Library
//! repository in packages/blue-app/src/main/unified-library/repository.ts.

use super::Error;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use std::io::{self, Write};

pub(super) const MAX_FRAME: usize = 16 * 1024 * 1024;
const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;
const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LibraryType {
    Instrument,
    Udo,
    SoundObject,
    Effect,
}

impl LibraryType {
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CreateNode<'a> {
    pub library_type: LibraryType,
    pub parent_id: &'a str,
    pub display_name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_content_revision: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CreatedItem<'a> {
    #[serde(flatten)]
    pub node: CreateNode<'a>,
    pub payload_xml: &'a str,
}

#[derive(Clone, Copy)]
pub(super) enum Operation {
    GetSnapshot,
    GetRoot,
    GetNode,
    ListChildrenPage,
    ListChildren,
    SearchItems,
    GetItemPayload,
    CreateFolder,
    RenameNode,
    CreateItem,
    UpdateItem,
    MoveNode,
    ReorderNode,
    DuplicateNode,
    ListDescendantNodeIds,
    DeleteNode,
    PreviewImport,
    ApplyImport,
    PreviewExport,
    ApplyExport,
    RecoverFresh,
    RecoverBackup,
    ShareRead,
    ShareWrite,
    Close,
}

impl Operation {
    pub(super) fn mutates(self) -> bool {
        matches!(
            self,
            Self::CreateFolder
                | Self::RenameNode
                | Self::CreateItem
                | Self::UpdateItem
                | Self::MoveNode
                | Self::ReorderNode
                | Self::DuplicateNode
                | Self::DeleteNode
                | Self::ApplyImport
                | Self::ApplyExport
                | Self::RecoverFresh
                | Self::RecoverBackup
                | Self::ShareWrite
        )
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::GetSnapshot => "getSnapshot",
            Self::GetRoot => "getRoot",
            Self::GetNode => "getNode",
            Self::ListChildrenPage => "listChildrenPage",
            Self::ListChildren => "listChildren",
            Self::SearchItems => "searchItems",
            Self::GetItemPayload => "getItemPayload",
            Self::CreateFolder => "createFolder",
            Self::RenameNode => "renameNode",
            Self::CreateItem => "createItem",
            Self::UpdateItem => "updateItem",
            Self::MoveNode => "moveNode",
            Self::ReorderNode => "reorderNode",
            Self::DuplicateNode => "duplicateNode",
            Self::ListDescendantNodeIds => "listDescendantNodeIds",
            Self::DeleteNode => "deleteNode",
            Self::PreviewImport => "previewImport",
            Self::ApplyImport => "applyImport",
            Self::PreviewExport => "previewExport",
            Self::ApplyExport => "applyExport",
            Self::RecoverFresh => "recoverFresh",
            Self::RecoverBackup => "recoverBackup",
            Self::ShareRead | Self::ShareWrite => "share",
            Self::Close => "close",
        }
    }
}

#[derive(Serialize)]
struct Request<'a, A> {
    version: u32,
    id: u64,
    operation: &'static str,
    args: &'a A,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Reply<T> {
    Success(Success<T>),
    Failure(Failure),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Success<T> {
    version: u32,
    id: u64,
    ok: bool,
    value: T,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Failure {
    version: u32,
    id: u64,
    ok: bool,
    error: String,
}

pub(super) fn check_integer(value: u64) -> Result<(), Error> {
    if value > MAX_SAFE_INTEGER {
        return Err(Error::Configuration(
            "Library integer exceeds the helper's safe range".into(),
        ));
    }
    Ok(())
}

pub(super) fn encode<A: Serialize>(
    id: u64,
    operation: Operation,
    args: &A,
) -> Result<Vec<u8>, Error> {
    let request = Request {
        version: VERSION,
        id,
        operation: operation.name(),
        args,
    };
    let mut frame = RequestFrame(Vec::new());
    serde_json::to_writer(&mut frame, &request)
        .map_err(|error| Error::Configuration(error.to_string()))?;
    frame.0.push(b'\n');
    Ok(frame.0)
}

struct RequestFrame(Vec<u8>);

impl Write for RequestFrame {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_FRAME - self.0.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Library request exceeds 16 MiB",
            ));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn decode<T: DeserializeOwned>(
    bytes: &[u8],
    expected_id: u64,
) -> Result<Result<T, String>, Error> {
    let reply = serde_json::from_slice::<Reply<T>>(bytes)
        .map_err(|error| Error::Protocol(error.to_string()))?;
    let (version, id, result) = match reply {
        Reply::Success(reply) if reply.ok => (reply.version, reply.id, Ok(reply.value)),
        Reply::Failure(reply) if !reply.ok => (reply.version, reply.id, Err(reply.error)),
        _ => return Err(Error::Protocol("inconsistent reply status".into())),
    };
    if version != VERSION {
        return Err(Error::Protocol(format!("unsupported version {version}")));
    }
    if id != expected_id {
        return Err(Error::Protocol(format!(
            "unexpected reply ID {id}, expected {expected_id}"
        )));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_envelope_requires_version_sequence_types_and_matching_status() {
        for invalid in [
            &br#"{"version":2,"id":2,"ok":true,"value":null}"#[..],
            br#"{"version":1,"id":1,"ok":true,"value":null}"#,
            br#"{"version":1,"id":2,"ok":true,"value":[]}"#,
            br#"{"version":1,"id":2,"ok":true,"error":"failed"}"#,
            br#"{"version":1,"id":2,"ok":false,"value":null}"#,
            br#"{"version":1,"id":2,"ok":true,"value":null,"error":"extra"}"#,
            br#"{"version":1,"id":2,"id":2,"ok":true,"value":null}"#,
            br#"{"version":1,"id":2,"ok":true}"#,
            b"{",
        ] {
            assert!(
                matches!(decode::<()>(invalid, 2), Err(Error::Protocol(_))),
                "{invalid:?}"
            );
        }
        assert!(
            decode::<()>(br#"{"version":1,"id":2,"ok":true,"value":null}"#, 2)
                .unwrap()
                .is_ok()
        );
        assert_eq!(
            decode::<()>(br#"{"version":1,"id":2,"ok":false,"error":"stale"}"#, 2).unwrap(),
            Err("stale".into())
        );
    }

    #[test]
    fn encoding_caps_bytes_and_uses_explicit_json_fields() {
        assert_eq!(
            encode(1, Operation::GetRoot, &[LibraryType::SoundObject]).unwrap(),
            b"{\"version\":1,\"id\":1,\"operation\":\"getRoot\",\"args\":[\"soundObject\"]}\n"
        );
        let xml = "x".repeat(MAX_FRAME);
        assert!(matches!(
            encode(1, Operation::CreateItem, &[xml]),
            Err(Error::Configuration(_))
        ));
    }
}
