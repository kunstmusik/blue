//! Blue Share contracts for the application-owned library helper.

use super::{Client, Error, Operation, wire};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ShareKind {
    Instrument,
    Effect,
    SoundObject,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct ShareKey {
    pub kind: ShareKind,
    pub id: u32,
}

// The sign-in variant carries credentials. Keep requests out of debug output.
#[derive(Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ShareRequest {
    Open,
    Close,
    Account,
    SignIn {
        email: String,
        password: String,
    },
    SignOut,
    Categories {
        kind: ShareKind,
    },
    List {
        kind: ShareKind,
        category_id: Option<u32>,
        before_id: Option<u32>,
    },
    Latest {
        kind: ShareKind,
    },
    Detail {
        key: ShareKey,
    },
    Import {
        key: ShareKey,
    },
    Prepare {
        kind: ShareKind,
        node_id: String,
        expected_revision: u64,
    },
    Reset,
    Publish {
        source_token: String,
        category_id: u32,
        name: String,
        description: Option<String>,
    },
    Mine {
        kind: ShareKind,
        before_id: Option<u32>,
    },
    Remove {
        key: ShareKey,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ShareResponse {
    Open(ShareAccount),
    Closed,
    Account(ShareAccount),
    SignedOut {
        remote_revocation_confirmed: bool,
    },
    Categories(Vec<ShareCategory>),
    Page(SharePage),
    Detail(ShareResource),
    Imported(ShareImport),
    Prepared(ShareSource),
    Reset,
    Published(ShareResource),
    Removed {
        kind: ShareKind,
        id: u32,
        removed: bool,
        already_removed: bool,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShareAccount {
    pub state: ShareAccountState,
    pub user: Option<ShareIdentity>,
    pub expires_at: Option<String>,
    pub account_epoch: u64,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ShareAccountState {
    SignedOut,
    SigningIn,
    SignedIn,
    SigningOut,
    Unavailable,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct ShareIdentity {
    pub id: String,
    pub name: String,
    pub username: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShareCategory {
    pub id: u32,
    pub kind: ShareKind,
    pub parent_id: Option<u32>,
    pub name: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SharePage {
    pub items: Vec<ShareResource>,
    pub next_before_id: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShareResource {
    pub kind: ShareKind,
    pub id: u32,
    pub name: String,
    pub description: Option<String>,
    pub blue_type: Option<String>,
    pub created_at: Option<String>,
    pub category: ShareCategoryRef,
    pub author: ShareIdentity,
}

impl ShareResource {
    pub fn key(&self) -> ShareKey {
        ShareKey {
            kind: self.kind,
            id: self.id,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct ShareCategoryRef {
    pub id: u32,
    pub name: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShareImport {
    pub content_revision: u64,
    pub node_id: String,
    pub display_name: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShareSource {
    pub source_token: String,
    pub kind: ShareKind,
    pub name: String,
    pub blue_type: Option<String>,
    pub description_seed: String,
    pub byte_length: u32,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShareError {
    pub code: String,
    pub message: String,
    pub outcome: Option<ShareOutcome>,
    pub status: Option<u16>,
    pub retry_after_seconds: Option<u32>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ShareOutcome {
    Rejected,
    Unknown,
}

#[derive(Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
enum ShareReply {
    Response(ShareResponse),
    Error(ShareError),
}

impl Client {
    /// Perform one interaction with the share dialog. The client owns the
    /// account for its lifetime. No command is retried after dispatch.
    pub fn share(
        &mut self,
        request: ShareRequest,
    ) -> Result<Result<ShareResponse, ShareError>, Error> {
        #[cfg(feature = "unified-library")]
        if matches!(self.backend, super::Backend::Native(_)) {
            return Err(Error::Configuration(
                "Blue Share requires the library helper backend.".into(),
            ));
        }
        if let ShareRequest::Prepare {
            expected_revision, ..
        } = &request
        {
            wire::check_integer(*expected_revision)?;
        }
        let operation = match request {
            ShareRequest::Import { .. }
            | ShareRequest::Publish { .. }
            | ShareRequest::Remove { .. } => Operation::ShareWrite,
            _ => Operation::ShareRead,
        };
        let reply = if operation.mutates() {
            self.confirm_mutation(operation, &[&request], |reply| {
                matches_receipt(&request, reply)
            })?
        } else {
            self.request(operation, &[&request])?
        };
        Ok(match reply {
            ShareReply::Response(response) => Ok(response),
            ShareReply::Error(error) => Err(error),
        })
    }
}

fn matches_receipt(request: &ShareRequest, reply: &ShareReply) -> bool {
    let ShareReply::Response(receipt) = reply else {
        return true;
    };
    match (request, receipt) {
        (ShareRequest::Import { .. }, ShareResponse::Imported(imported)) => {
            imported.content_revision > 0 && !imported.node_id.trim().is_empty()
        }
        (ShareRequest::Publish { category_id, .. }, ShareResponse::Published(published)) => {
            published.category.id == *category_id && published.id > 0
        }
        (
            ShareRequest::Remove { key },
            ShareResponse::Removed {
                kind, id, removed, ..
            },
        ) => key.kind == *kind && key.id == *id && *removed,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, to_value};

    #[test]
    fn share_wire_uses_named_fields_and_preserves_unknown_outcomes() {
        let request = ShareRequest::List {
            kind: ShareKind::SoundObject,
            category_id: Some(19),
            before_id: None,
        };
        assert_eq!(
            to_value(request).unwrap(),
            json!({
                "type": "list",
                "kind": "soundObject",
                "categoryId": 19,
                "beforeId": null
            })
        );
        let reply: ShareReply = serde_json::from_value(json!({
            "type": "error",
            "value": {
                "code": "network_error",
                "message": "BlueShare network request failed",
                "outcome": "unknown"
            }
        }))
        .unwrap();
        assert!(matches!(
            reply,
            ShareReply::Error(ShareError {
                outcome: Some(ShareOutcome::Unknown),
                ..
            })
        ));
    }

    #[test]
    fn removal_receipt_must_match_the_reviewed_item() {
        let request = ShareRequest::Remove {
            key: ShareKey {
                kind: ShareKind::Effect,
                id: 8,
            },
        };
        let reply: ShareReply = serde_json::from_value(json!({
            "type": "response",
            "value": {
                "type": "removed",
                "value": {"kind": "effect", "id": 9, "removed": true, "alreadyRemoved": false}
            }
        }))
        .unwrap();
        assert!(!matches_receipt(&request, &reply));
    }
}
