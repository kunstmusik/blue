//! Native Blue Share contracts and client state machine.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ShareKind {
    Instrument,
    Effect,
    SoundObject,
}

impl ShareKind {
    #[cfg(feature = "unified-library")]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Instrument => "instrument",
            Self::Effect => "effect",
            Self::SoundObject => "soundObject",
        }
    }

    #[cfg(feature = "unified-library")]
    pub(super) fn library_type(self) -> super::LibraryType {
        match self {
            Self::Instrument => super::LibraryType::Instrument,
            Self::Effect => super::LibraryType::Effect,
            Self::SoundObject => super::LibraryType::SoundObject,
        }
    }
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

#[cfg(feature = "unified-library")]
mod imp {
    use super::super::{
        Error, SupportStatus,
        payload::{classify_library_payload, resource_kind, uuid_v4},
        repository::{PayloadInput, Repository},
        share_transport::{Method, ShareTransport, parse_json_response},
    };
    use super::*;
    use blue_data::project::{ResourceOrigin, ResourceSource, read_resource_xml};
    use serde_json::{Value, json};
    use std::collections::{HashMap, HashSet};

    const MAX_RESOURCE_ID: u32 = i32::MAX as u32;
    const MAX_PAGE_SIZE: usize = 25;
    const MAX_LATEST_SIZE: usize = 10;
    const MAX_LOGIN_JSON_BYTES: usize = 16 * 1024;
    const MAX_PUBLISH_JSON_BYTES: usize = 16 * 1024 * 1024;
    const MAX_PUBLISH_XML_BYTES: usize = 2 * 1024 * 1024;
    const MAX_PUBLISH_DESCRIPTION_BYTES: usize = 64 * 1024;
    const MAX_XML_DEPTH: usize = 128;
    const MAX_XML_ELEMENTS: usize = 100_000;

    struct PublishSnapshot {
        token: String,
        account_epoch: u64,
        kind: ShareKind,
        node_id: String,
        expected_revision: u64,
        name: String,
        blue_type: Option<String>,
        xml: String,
    }

    struct ReconciliationTraversal {
        generation: u64,
        kind: ShareKind,
        next_before_id: Option<u32>,
    }

    pub(in crate::libraries) struct ShareState {
        transport: ShareTransport,
        opened: bool,
        account_state: ShareAccountState,
        current_user: Option<ShareIdentity>,
        expires_at: Option<String>,
        account_epoch: u64,
        publish_source: Option<PublishSnapshot>,
        protected_write_generation: u64,
        reconciliation_traversal: Option<ReconciliationTraversal>,
        uncertain_publish_token: Option<String>,
        uncertain_publish_kind: Option<ShareKind>,
        uncertain_publish_reconciled: bool,
        uncertain_remove_key: Option<ShareKey>,
        uncertain_remove_reconciled: bool,
    }

    impl ShareState {
        pub(in crate::libraries) fn new() -> Self {
            Self {
                transport: ShareTransport::new(),
                opened: false,
                account_state: ShareAccountState::SignedOut,
                current_user: None,
                expires_at: None,
                account_epoch: 0,
                publish_source: None,
                protected_write_generation: 0,
                reconciliation_traversal: None,
                uncertain_publish_token: None,
                uncertain_publish_kind: None,
                uncertain_publish_reconciled: false,
                uncertain_remove_key: None,
                uncertain_remove_reconciled: false,
            }
        }

        pub(in crate::libraries) fn set_loopback_origin(
            &mut self,
            origin: &str,
        ) -> Result<(), Error> {
            self.transport.set_loopback_origin(origin)
        }

        fn account_snapshot(&self) -> ShareAccount {
            ShareAccount {
                state: self.account_state,
                user: self.current_user.clone(),
                expires_at: self.expires_at.clone(),
                account_epoch: self.account_epoch,
            }
        }

        fn clear_fences_for_account_change(&mut self) {
            self.publish_source = None;
            self.reconciliation_traversal = None;
            self.uncertain_publish_token = None;
            self.uncertain_publish_kind = None;
            self.uncertain_publish_reconciled = false;
            self.uncertain_remove_key = None;
            self.uncertain_remove_reconciled = false;
        }

        fn expire_account(&mut self) {
            self.account_epoch += 1;
            self.account_state = ShareAccountState::SignedOut;
            self.current_user = None;
            self.expires_at = None;
            self.transport.rotate_session();
            self.clear_fences_for_account_change();
        }

        pub(in crate::libraries) fn handle(
            &mut self,
            repo: &Repository,
            request: ShareRequest,
        ) -> Result<Result<ShareResponse, ShareError>, Error> {
            if matches!(request, ShareRequest::Open) {
                self.opened = true;
                return Ok(Ok(ShareResponse::Open(self.account_snapshot())));
            }
            if !self.opened {
                return Ok(Err(rejected("closed", "The Blue Share dialog is closed.")));
            }
            Ok(match request {
                ShareRequest::Open => unreachable!(),
                ShareRequest::Close => {
                    // Preserve account ownership and reconciliation fences across modal close/reopen.
                    self.publish_source = None;
                    self.opened = false;
                    Ok(ShareResponse::Closed)
                }
                ShareRequest::Account => Ok(ShareResponse::Account(self.account_snapshot())),
                ShareRequest::SignIn { email, password } => self.sign_in(&email, &password),
                ShareRequest::SignOut => Ok(self.sign_out()),
                ShareRequest::Categories { kind } => self.categories(kind),
                ShareRequest::List {
                    kind,
                    category_id,
                    before_id,
                } => self.list_resources(kind, category_id, before_id),
                ShareRequest::Latest { kind } => self.latest(kind),
                ShareRequest::Detail { key } => self.detail(key),
                ShareRequest::Import { key } => self.import_resource(repo, key),
                ShareRequest::Prepare {
                    kind,
                    node_id,
                    expected_revision,
                } => self.prepare(repo, kind, &node_id, expected_revision),
                ShareRequest::Reset => {
                    self.publish_source = None;
                    Ok(ShareResponse::Reset)
                }
                ShareRequest::Publish {
                    source_token,
                    category_id,
                    name,
                    description,
                } => self.publish(
                    repo,
                    &source_token,
                    category_id,
                    &name,
                    description.as_deref(),
                ),
                ShareRequest::Mine { kind, before_id } => self.mine(kind, before_id),
                ShareRequest::Remove { key } => self.remove(key),
            })
        }

        fn sign_in(&mut self, email: &str, password: &str) -> Result<ShareResponse, ShareError> {
            let trimmed_email = email.trim();
            if trimmed_email.is_empty() || !email.contains('@') {
                return Err(rejected(
                    "validation_error",
                    "Login request failed validation",
                ));
            }
            if password.is_empty() {
                return Err(rejected(
                    "validation_error",
                    "Login request failed validation",
                ));
            }
            let body = serde_json::to_string(&json!({
                "email": trimmed_email,
                "password": password,
            }))
            .map_err(|_| rejected("validation_error", "Login request failed validation"))?;
            if body.len() > MAX_LOGIN_JSON_BYTES {
                return Err(rejected(
                    "validation_error",
                    "Login request failed validation",
                ));
            }

            self.account_epoch += 1;
            self.account_state = ShareAccountState::SigningIn;
            self.current_user = None;
            self.expires_at = None;
            self.clear_fences_for_account_change();
            self.transport.rotate_session();

            let response =
                match self
                    .transport
                    .send(Method::Post, "/session", &[], Some(&body), false)
                {
                    Ok(resp) => resp,
                    Err(err) => {
                        self.account_state = ShareAccountState::SignedOut;
                        self.transport.rotate_session();
                        return Err(ShareError {
                            outcome: Some(ShareOutcome::Rejected),
                            ..err
                        });
                    }
                };

            let parsed = match parse_json_response(&response, Some(200)) {
                Ok(v) => v,
                Err(err) => {
                    self.account_state = ShareAccountState::SignedOut;
                    self.transport.rotate_session();
                    return Err(err);
                }
            };

            let Some((user, expires_at)) = parse_session_response(&parsed, false) else {
                self.account_state = ShareAccountState::SignedOut;
                self.transport.rotate_session();
                return Err(rejected(
                    "invalid_payload",
                    "Server returned a success status but payload failed validation",
                ));
            };
            self.account_state = ShareAccountState::SignedIn;
            self.current_user = Some(user);
            self.expires_at = expires_at;
            Ok(ShareResponse::Account(self.account_snapshot()))
        }

        fn sign_out(&mut self) -> ShareResponse {
            let had_verified_session = self.account_state == ShareAccountState::SignedIn;
            self.account_epoch += 1;
            self.account_state = ShareAccountState::SigningOut;
            self.current_user = None;
            self.expires_at = None;
            self.clear_fences_for_account_change();

            self.transport.detach_session();
            let mut remote_revocation_confirmed = false;
            if let Ok(response) = self
                .transport
                .send(Method::Delete, "/session", &[], None, true)
                && response.status == 200
                && let Ok(parsed) = parse_json_response(&response, Some(200))
                && parsed
                    .as_object()
                    .and_then(|o| o.get("signedOut"))
                    .and_then(Value::as_bool)
                    == Some(true)
            {
                remote_revocation_confirmed = had_verified_session;
            }
            self.transport.clear_detached();
            self.account_state = ShareAccountState::SignedOut;
            ShareResponse::SignedOut {
                remote_revocation_confirmed,
            }
        }

        fn categories(&mut self, kind: ShareKind) -> Result<ShareResponse, ShareError> {
            let route = format!("/{}/categories", kind.as_str());
            let response = self.transport.send(Method::Get, &route, &[], None, false)?;
            let parsed = parse_json_response(&response, Some(200))?;
            let Some(items) = parsed
                .as_object()
                .and_then(|o| o.get("items"))
                .and_then(Value::as_array)
            else {
                return Err(rejected(
                    "invalid_categories_payload",
                    "Expected items array in categories response",
                ));
            };
            let mut categories = Vec::with_capacity(items.len());
            for item in items {
                let Some(cat) = parse_category(item, kind) else {
                    return Err(rejected(
                        "invalid_category_item",
                        "Server returned a malformed category item",
                    ));
                };
                categories.push(cat);
            }
            let flattened = validate_and_flatten_categories(&categories)?;
            Ok(ShareResponse::Categories(flattened))
        }

        fn list_resources(
            &mut self,
            kind: ShareKind,
            category_id: Option<u32>,
            before_id: Option<u32>,
        ) -> Result<ShareResponse, ShareError> {
            if let Some(id) = category_id {
                validate_resource_id(id)?;
            }
            if let Some(id) = before_id {
                validate_resource_id(id)?;
            }
            let mut query = vec![("limit", "25".to_owned())];
            if let Some(id) = category_id {
                query.push(("categoryId", id.to_string()));
            }
            if let Some(id) = before_id {
                query.push(("beforeId", id.to_string()));
            }
            let route = format!("/{}/resources", kind.as_str());
            let response = self
                .transport
                .send(Method::Get, &route, &query, None, false)?;
            let parsed = parse_json_response(&response, Some(200))?;
            let page = parse_resource_page(&parsed, kind, category_id, before_id)?;
            Ok(ShareResponse::Page(page))
        }

        fn latest(&mut self, kind: ShareKind) -> Result<ShareResponse, ShareError> {
            let route = format!("/{}/latest", kind.as_str());
            let response = self.transport.send(Method::Get, &route, &[], None, false)?;
            let parsed = parse_json_response(&response, Some(200))?;
            let items = parse_latest_result(&parsed, kind)?;
            Ok(ShareResponse::Page(SharePage {
                items,
                next_before_id: None,
            }))
        }

        fn detail(&mut self, key: ShareKey) -> Result<ShareResponse, ShareError> {
            let (summary, _xml) = self.fetch_resource_detail(key)?;
            Ok(ShareResponse::Detail(summary))
        }

        fn fetch_resource_detail(
            &mut self,
            key: ShareKey,
        ) -> Result<(ShareResource, String), ShareError> {
            validate_resource_id(key.id)?;
            let route = format!("/{}/resources/{}", key.kind.as_str(), key.id);
            let response = self.transport.send(Method::Get, &route, &[], None, false)?;
            let parsed = parse_json_response(&response, Some(200))?;
            let (summary, xml) = parse_resource_detail(&parsed, key.kind, Some(key.id))?;
            Ok((summary, xml))
        }

        fn import_resource(
            &mut self,
            repo: &Repository,
            key: ShareKey,
        ) -> Result<ShareResponse, ShareError> {
            let (summary, xml) = self.fetch_resource_detail(key)?;
            let lib_type = key.kind.library_type();
            let source_label = format!("{}/{}/{}", key.kind.as_str(), key.id, summary.name);
            let source = ResourceSource {
                kind: resource_kind(lib_type),
                origin: ResourceOrigin::BlueShare,
                label: source_label.clone(),
                id_prefix: "blueshare".to_owned(),
            };
            let loaded = read_resource_xml(&xml, &source);
            if loaded.value.is_none() {
                return Err(rejected(
                    "validation_failed",
                    "The downloaded resource XML could not be validated.",
                ));
            }
            let classified = classify_library_payload(
                lib_type,
                &xml,
                &source_label,
                &format!("/{}", key.kind.as_str()),
            )
            .map_err(|_| {
                rejected(
                    "validation_failed",
                    "The downloaded resource XML could not be validated.",
                )
            })?;
            if classified.support_status != SupportStatus::Supported {
                return Err(rejected(
                    "validation_failed",
                    "The downloaded resource type is unsupported.",
                ));
            }
            let display_name = classified
                .embedded_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| summary.name.trim())
                .to_owned();
            let input = PayloadInput {
                embedded_name: classified.embedded_name,
                object_type: classified.object_type,
                support_status: classified.support_status,
                support_reason_code: classified.support_reason_code,
                support_message: classified.support_message,
                payload_xml: xml,
                raw_hash: classified.raw_hash,
                canonical_content_hash: classified.canonical_content_hash,
                serializer_revision: Some("1".to_owned()),
                preview_json: classified.preview_json,
                dependency_json: classified.dependency_json,
                metadata_revision: 1,
            };
            let before = repo.get_snapshot().map(|(rev, _)| rev).unwrap_or(0);
            let item = repo
                .import_resource(lib_type, &display_name, &input)
                .map_err(|_| ShareError {
                    code: "library_error".into(),
                    message: "BlueShare import failed. Check the library before trying again."
                        .into(),
                    outcome: Some(ShareOutcome::Unknown),
                    status: None,
                    retry_after_seconds: None,
                })?;
            let content_revision = repo
                .get_snapshot()
                .map(|(rev, _)| rev)
                .unwrap_or(before.saturating_add(1));
            Ok(ShareResponse::Imported(ShareImport {
                content_revision,
                node_id: item.id,
                display_name: item.display_name,
            }))
        }

        fn prepare(
            &mut self,
            repo: &Repository,
            kind: ShareKind,
            node_id: &str,
            expected_revision: u64,
        ) -> Result<ShareResponse, ShareError> {
            if expected_revision < 1 {
                self.publish_source = None;
                return Err(rejected(
                    "invalid_revision",
                    "The expected library revision is invalid.",
                ));
            }
            if self.account_state != ShareAccountState::SignedIn || self.current_user.is_none() {
                return Err(ShareError {
                    code: "unauthorized".into(),
                    message: "Sign-in required to publish a resource".into(),
                    outcome: Some(ShareOutcome::Rejected),
                    status: Some(401),
                    retry_after_seconds: None,
                });
            }
            if self.uncertain_publish_token.is_some() && !self.uncertain_publish_reconciled {
                return Err(ShareError {
                    code: "reconciliation_required".into(),
                    message: "Publication outcome is uncertain. Please check My Submissions before re-selecting a library item.".into(),
                    outcome: Some(ShareOutcome::Unknown),
                    status: None,
                    retry_after_seconds: None,
                });
            }
            self.uncertain_publish_token = None;
            self.uncertain_publish_kind = None;
            self.uncertain_publish_reconciled = false;
            self.publish_source = None;

            let (node, payload) = repo
                .capture_publish_source(node_id, expected_revision)
                .map_err(|_| {
                    rejected(
                        "invalid-request",
                        "The requested library item or revision is unavailable.",
                    )
                })?;
            if node.library_type != kind.library_type() {
                return Err(rejected(
                    "invalid-request",
                    "The requested library item or revision is unavailable.",
                ));
            }
            let xml = payload.payload_xml;
            if payload.support_status != SupportStatus::Supported
                || xml.len() > MAX_PUBLISH_XML_BYTES
            {
                return Err(rejected(
                    "invalid-request",
                    "Publication requires a supported library item of at most 2 MiB.",
                ));
            }
            let source = ResourceSource {
                kind: resource_kind(kind.library_type()),
                origin: ResourceOrigin::Library,
                label: node.display_name.clone(),
                id_prefix: "library".to_owned(),
            };
            let loaded = read_resource_xml(&xml, &source);
            let Some(resource) = loaded.value else {
                return Err(rejected(
                    "validation-failed",
                    "The stored resource XML could not be validated.",
                ));
            };
            let description_seed = extract_comment_from_canonical_xml(&resource.save_xml());
            let blue_type = if kind == ShareKind::Effect {
                None
            } else {
                let raw_type = roxmltree::Document::parse(&xml)
                    .ok()
                    .and_then(|d| d.root_element().attribute("type").map(str::to_owned))
                    .unwrap_or(payload.object_type);
                let trimmed = raw_type.trim();
                if trimmed.is_empty() {
                    return Err(rejected(
                        "invalid-request",
                        "The resource has no Blue type.",
                    ));
                }
                Some(trimmed.to_owned())
            };

            let token = uuid_v4()
                .map_err(|_| rejected("library_error", "Could not prepare publish source."))?;
            let byte_length = xml.len() as u32;
            let snapshot = PublishSnapshot {
                token: token.clone(),
                account_epoch: self.account_epoch,
                kind,
                node_id: node.id,
                expected_revision: node.revision,
                name: node.display_name,
                blue_type: blue_type.clone(),
                xml,
            };
            let seed = ShareSource {
                source_token: token,
                kind,
                name: snapshot.name.clone(),
                blue_type,
                description_seed,
                byte_length,
            };
            self.publish_source = Some(snapshot);
            Ok(ShareResponse::Prepared(seed))
        }

        fn publish(
            &mut self,
            repo: &Repository,
            source_token: &str,
            category_id: u32,
            name: &str,
            description: Option<&str>,
        ) -> Result<ShareResponse, ShareError> {
            if self.account_state != ShareAccountState::SignedIn || self.current_user.is_none() {
                return Err(ShareError {
                    code: "unauthorized".into(),
                    message: "Sign-in required to publish a resource".into(),
                    outcome: Some(ShareOutcome::Rejected),
                    status: Some(401),
                    retry_after_seconds: None,
                });
            }
            let Some(ref snapshot) = self.publish_source else {
                return Err(rejected(
                    "invalid_source_token",
                    "Publish source snapshot is invalid or expired. Please re-select the library item.",
                ));
            };
            if snapshot.token != source_token {
                return Err(rejected(
                    "invalid_source_token",
                    "Publish source snapshot is invalid or expired. Please re-select the library item.",
                ));
            }
            if self.uncertain_publish_token.as_deref() == Some(source_token)
                && !self.uncertain_publish_reconciled
            {
                return Err(ShareError {
                    code: "reconciliation_required".into(),
                    message: "Publication outcome is uncertain. Please check My Submissions before retrying to verify whether the resource committed.".into(),
                    outcome: Some(ShareOutcome::Unknown),
                    status: None,
                    retry_after_seconds: None,
                });
            }
            if snapshot.account_epoch != self.account_epoch {
                self.publish_source = None;
                return Err(rejected(
                    "fenced",
                    "Publish source belongs to a different account session.",
                ));
            }
            let kind = snapshot.kind;
            let node_id = snapshot.node_id.clone();
            let expected_revision = snapshot.expected_revision;
            let blue_type = snapshot.blue_type.clone();
            let xml = snapshot.xml.clone();
            let fallback_name = snapshot.name.clone();

            self.protected_write_generation += 1;
            self.reconciliation_traversal = None;

            if repo
                .capture_publish_source(&node_id, expected_revision)
                .is_err()
            {
                self.publish_source = None;
                return Err(rejected(
                    "stale_source",
                    "Source library item was modified or deleted since review. Please review and export again.",
                ));
            }

            let effective_name = if name.is_empty() {
                fallback_name.trim()
            } else {
                name.trim()
            };
            validate_publish_payload(
                kind,
                category_id,
                effective_name,
                description,
                blue_type.as_deref(),
                &xml,
            )?;

            let body = serde_json::to_string(&json!({
                "categoryId": category_id,
                "name": effective_name,
                "description": description,
                "blueType": blue_type,
                "xml": xml,
            }))
            .map_err(|_| rejected("validation_error", "Publish request failed validation"))?;
            if body.len() > MAX_PUBLISH_JSON_BYTES {
                return Err(rejected(
                    "validation_error",
                    "Publish payload must not exceed 16 MiB",
                ));
            }

            let route = format!("/{}/resources", kind.as_str());
            let response = match self
                .transport
                .send(Method::Post, &route, &[], Some(&body), false)
            {
                Ok(resp) => resp,
                Err(err) => {
                    self.mark_publish_uncertain(source_token, kind);
                    return Err(ShareError {
                        outcome: Some(ShareOutcome::Unknown),
                        ..err
                    });
                }
            };

            if response.status != 201 {
                let is_ambiguous = (200..300).contains(&response.status)
                    || response.status >= 500
                    || response.status == 408;
                let parsed_err = parse_json_response(&response, Some(201)).err();
                if is_ambiguous {
                    self.mark_publish_uncertain(source_token, kind);
                }
                if response.status == 401 {
                    self.expire_account();
                }
                return Err(if (200..300).contains(&response.status) {
                    ShareError {
                        code: "unexpected_status".into(),
                        message: format!(
                            "Expected HTTP 201 Created for publish, but received HTTP {}",
                            response.status
                        ),
                        outcome: Some(ShareOutcome::Unknown),
                        status: Some(response.status),
                        retry_after_seconds: response.retry_after_seconds,
                    }
                } else if let Some(err) = parsed_err {
                    ShareError {
                        outcome: Some(if is_ambiguous {
                            ShareOutcome::Unknown
                        } else {
                            ShareOutcome::Rejected
                        }),
                        ..err
                    }
                } else {
                    ShareError {
                        code: format!("http_{}", response.status),
                        message: format!("Server error (status {})", response.status),
                        outcome: Some(if is_ambiguous {
                            ShareOutcome::Unknown
                        } else {
                            ShareOutcome::Rejected
                        }),
                        status: Some(response.status),
                        retry_after_seconds: response.retry_after_seconds,
                    }
                });
            }

            let parsed = match parse_json_response(&response, Some(201)) {
                Ok(v) => v,
                Err(err) => {
                    self.mark_publish_uncertain(source_token, kind);
                    return Err(ShareError {
                        outcome: Some(ShareOutcome::Unknown),
                        ..err
                    });
                }
            };

            let detail = parse_resource_detail(&parsed, kind, None);
            let current_user = self.current_user.as_ref();
            let valid = detail.ok().filter(|(summary, _)| {
                summary.category.id == category_id
                    && current_user.is_some_and(|u| {
                        summary.author.id == u.id && summary.author.username == u.username
                    })
            });
            let Some((summary, _)) = valid else {
                self.mark_publish_uncertain(source_token, kind);
                return Err(ShareError {
                    code: "invalid_response".into(),
                    message: "Server returned 201 Created but payload failed validation or did not match expected kind, category, or owner".into(),
                    outcome: Some(ShareOutcome::Unknown),
                    status: Some(201),
                    retry_after_seconds: response.retry_after_seconds,
                });
            };

            self.uncertain_publish_token = None;
            self.uncertain_publish_kind = None;
            self.uncertain_publish_reconciled = false;
            if self
                .publish_source
                .as_ref()
                .is_some_and(|s| s.token == source_token)
            {
                self.publish_source = None;
            }
            Ok(ShareResponse::Published(summary))
        }

        fn mark_publish_uncertain(&mut self, source_token: &str, kind: ShareKind) {
            self.uncertain_publish_token = Some(source_token.to_owned());
            self.uncertain_publish_kind = Some(kind);
            self.uncertain_publish_reconciled = false;
        }

        fn mine(
            &mut self,
            kind: ShareKind,
            before_id: Option<u32>,
        ) -> Result<ShareResponse, ShareError> {
            if self.account_state != ShareAccountState::SignedIn {
                return Err(ShareError {
                    code: "unauthorized".into(),
                    message: "You must be signed in to view your submissions".into(),
                    outcome: Some(ShareOutcome::Rejected),
                    status: Some(401),
                    retry_after_seconds: None,
                });
            }
            if let Some(id) = before_id {
                validate_resource_id(id)?;
            }
            let write_generation = self.protected_write_generation;
            if before_id.is_none() {
                self.reconciliation_traversal = Some(ReconciliationTraversal {
                    generation: write_generation,
                    kind,
                    next_before_id: None,
                });
            }
            let mut query = vec![("limit", "25".to_owned())];
            if let Some(id) = before_id {
                query.push(("beforeId", id.to_string()));
            }
            let route = format!("/{}/mine", kind.as_str());
            let response = self
                .transport
                .send(Method::Get, &route, &query, None, false)?;
            if response.status == 401 {
                self.expire_account();
                return Err(ShareError {
                    code: "unauthorized".into(),
                    message: "Session expired while fetching submissions".into(),
                    outcome: Some(ShareOutcome::Rejected),
                    status: Some(401),
                    retry_after_seconds: response.retry_after_seconds,
                });
            }
            let parsed = parse_json_response(&response, Some(200))?;
            let page = parse_resource_page(&parsed, kind, None, before_id)?;

            if let Some(traversal) = self.reconciliation_traversal.as_mut()
                && traversal.generation == write_generation
                && traversal.kind == kind
                && traversal.next_before_id == before_id
            {
                let complete = page.next_before_id.is_none();
                traversal.next_before_id = page.next_before_id;
                if complete
                    && self.uncertain_publish_token.is_some()
                    && self.uncertain_publish_kind == Some(kind)
                {
                    self.uncertain_publish_reconciled = true;
                }
                if let Some(remove_key) = self.uncertain_remove_key
                    && remove_key.kind == kind
                    && (complete
                        || page
                            .items
                            .iter()
                            .any(|item| item.kind == kind && item.id == remove_key.id))
                {
                    self.uncertain_remove_reconciled = true;
                }
            }
            Ok(ShareResponse::Page(page))
        }

        fn remove(&mut self, key: ShareKey) -> Result<ShareResponse, ShareError> {
            validate_resource_id(key.id)?;
            if self.account_state != ShareAccountState::SignedIn || self.current_user.is_none() {
                return Err(ShareError {
                    code: "unauthorized".into(),
                    message: "Sign-in required to remove a resource".into(),
                    outcome: Some(ShareOutcome::Rejected),
                    status: Some(401),
                    retry_after_seconds: None,
                });
            }
            if self.uncertain_remove_key.is_some() && !self.uncertain_remove_reconciled {
                return Err(ShareError {
                    code: "reconciliation_required".into(),
                    message: "Removal outcome is uncertain. Please refresh My Submissions to verify whether the resource was removed before retrying.".into(),
                    outcome: Some(ShareOutcome::Unknown),
                    status: None,
                    retry_after_seconds: None,
                });
            }
            self.protected_write_generation += 1;
            self.reconciliation_traversal = None;

            let route = format!("/{}/resources/{}", key.kind.as_str(), key.id);
            let response = match self
                .transport
                .send(Method::Delete, &route, &[], None, false)
            {
                Ok(resp) => resp,
                Err(err) => {
                    self.uncertain_remove_key = Some(key);
                    self.uncertain_remove_reconciled = false;
                    return Err(ShareError {
                        outcome: Some(ShareOutcome::Unknown),
                        ..err
                    });
                }
            };

            if response.status >= 500 || response.status == 408 {
                self.uncertain_remove_key = Some(key);
                self.uncertain_remove_reconciled = false;
                let parsed_err = parse_json_response(&response, Some(200)).err();
                return Err(parsed_err.map_or_else(
                    || ShareError {
                        code: if response.status == 504 {
                            "gateway_timeout".into()
                        } else {
                            "service_unavailable".into()
                        },
                        message: "Removal outcome uncertain due to network timeout or server error"
                            .into(),
                        outcome: Some(ShareOutcome::Unknown),
                        status: Some(response.status),
                        retry_after_seconds: response.retry_after_seconds,
                    },
                    |err| ShareError {
                        outcome: Some(ShareOutcome::Unknown),
                        ..err
                    },
                ));
            }

            if response.status == 410 {
                self.uncertain_remove_key = None;
                self.uncertain_remove_reconciled = false;
                return Ok(ShareResponse::Removed {
                    kind: key.kind,
                    id: key.id,
                    removed: true,
                    already_removed: true,
                });
            }

            if response.status == 200 {
                let parsed = match parse_json_response(&response, Some(200)) {
                    Ok(v) => v,
                    Err(err) => {
                        self.uncertain_remove_key = Some(key);
                        self.uncertain_remove_reconciled = false;
                        return Err(ShareError {
                            outcome: Some(ShareOutcome::Unknown),
                            ..err
                        });
                    }
                };
                let obj = parsed.as_object();
                let matches_kind = obj.and_then(|o| o.get("kind")).and_then(Value::as_str)
                    == Some(key.kind.as_str());
                let matches_id = obj.and_then(|o| o.get("id")).and_then(Value::as_u64)
                    == Some(u64::from(key.id));
                let is_removed =
                    obj.and_then(|o| o.get("removed")).and_then(Value::as_bool) == Some(true);
                let already_removed = match obj.and_then(|o| o.get("alreadyRemoved")) {
                    None => Some(false),
                    Some(v) => v.as_bool(),
                };
                if !matches_kind || !matches_id || !is_removed || already_removed.is_none() {
                    self.uncertain_remove_key = Some(key);
                    self.uncertain_remove_reconciled = false;
                    return Err(ShareError {
                        code: "invalid_response".into(),
                        message: "Server returned HTTP 200 for removal but receipt failed validation (wrong key, removed !== true, or invalid alreadyRemoved)".into(),
                        outcome: Some(ShareOutcome::Unknown),
                        status: Some(200),
                        retry_after_seconds: response.retry_after_seconds,
                    });
                }
                self.uncertain_remove_key = None;
                self.uncertain_remove_reconciled = false;
                return Ok(ShareResponse::Removed {
                    kind: key.kind,
                    id: key.id,
                    removed: true,
                    already_removed: already_removed.unwrap_or(false),
                });
            }

            if (200..300).contains(&response.status) {
                self.uncertain_remove_key = Some(key);
                self.uncertain_remove_reconciled = false;
                return Err(ShareError {
                    code: "unexpected_status".into(),
                    message: format!(
                        "Expected HTTP 200 for removal, but received HTTP {}",
                        response.status
                    ),
                    outcome: Some(ShareOutcome::Unknown),
                    status: Some(response.status),
                    retry_after_seconds: response.retry_after_seconds,
                });
            }

            let err = parse_json_response(&response, Some(200)).unwrap_err();
            if response.status == 401 {
                self.expire_account();
            }
            Err(err)
        }
    }

    fn rejected(code: &str, message: &str) -> ShareError {
        ShareError {
            code: code.to_owned(),
            message: message.to_owned(),
            outcome: Some(ShareOutcome::Rejected),
            status: None,
            retry_after_seconds: None,
        }
    }

    fn validate_resource_id(id: u32) -> Result<(), ShareError> {
        if !(1..=MAX_RESOURCE_ID).contains(&id) {
            return Err(rejected(
                "invalid_request",
                "Invalid Blue Share resource ID.",
            ));
        }
        Ok(())
    }

    fn parse_kind(value: &Value) -> Option<ShareKind> {
        match value.as_str()? {
            "instrument" => Some(ShareKind::Instrument),
            "effect" => Some(ShareKind::Effect),
            "soundObject" => Some(ShareKind::SoundObject),
            _ => None,
        }
    }

    fn parse_u32_id(value: &Value) -> Option<u32> {
        let n = value.as_u64()?;
        if n < 1 || n > u64::from(MAX_RESOURCE_ID) {
            return None;
        }
        Some(n as u32)
    }

    fn parse_identity(value: &Value) -> Option<ShareIdentity> {
        let obj = value.as_object()?;
        if !obj
            .keys()
            .all(|k| matches!(k.as_str(), "id" | "name" | "username"))
        {
            return None;
        }
        let id = obj.get("id")?.as_str()?;
        let name = obj.get("name")?.as_str()?;
        let username = obj.get("username")?.as_str()?;
        if id.is_empty()
            || id.len() > 256
            || name.is_empty()
            || name.len() > 1000
            || username.is_empty()
            || username.len() > 256
        {
            return None;
        }
        Some(ShareIdentity {
            id: id.to_owned(),
            name: name.to_owned(),
            username: username.to_owned(),
        })
    }

    fn parse_session_response(
        value: &Value,
        require_expiry: bool,
    ) -> Option<(ShareIdentity, Option<String>)> {
        let obj = value.as_object()?;
        if !obj
            .keys()
            .all(|k| matches!(k.as_str(), "user" | "expiresAt"))
        {
            return None;
        }
        let user = parse_identity(obj.get("user")?)?;
        let expires_at = match obj.get("expiresAt") {
            None if !require_expiry => None,
            Some(v) => {
                let s = v.as_str()?;
                if !is_valid_iso_utc_date(s) {
                    return None;
                }
                Some(s.to_owned())
            }
            _ => return None,
        };
        Some((user, expires_at))
    }

    fn parse_category(value: &Value, expected_kind: ShareKind) -> Option<ShareCategory> {
        let obj = value.as_object()?;
        let kind = parse_kind(obj.get("kind")?)?;
        if kind != expected_kind {
            return None;
        }
        let id = parse_u32_id(obj.get("id")?)?;
        let parent_id = match obj.get("parentId")? {
            Value::Null => None,
            v => Some(parse_u32_id(v)?),
        };
        let name = obj.get("name")?.as_str()?;
        if name.trim().is_empty() {
            return None;
        }
        let description = match obj.get("description")? {
            Value::Null => None,
            Value::String(s) => Some(s.clone()),
            _ => return None,
        };
        Some(ShareCategory {
            id,
            kind,
            parent_id,
            name: name.to_owned(),
            description,
        })
    }

    fn validate_and_flatten_categories(
        categories: &[ShareCategory],
    ) -> Result<Vec<ShareCategory>, ShareError> {
        let mut by_id: HashMap<u32, &ShareCategory> = HashMap::with_capacity(categories.len());
        for cat in categories {
            if by_id.insert(cat.id, cat).is_some() {
                return Err(rejected(
                    "duplicate_category_id",
                    &format!("Duplicate category ID detected: {}", cat.id),
                ));
            }
        }
        for cat in categories {
            if let Some(parent_id) = cat.parent_id {
                if parent_id == cat.id {
                    return Err(rejected(
                        "category_cycle",
                        &format!("Self-referencing cycle detected in category ID: {}", cat.id),
                    ));
                }
                if !by_id.contains_key(&parent_id) {
                    return Err(rejected(
                        "orphan_category",
                        &format!(
                            "Category {} references non-existent parent ID: {parent_id}",
                            cat.id
                        ),
                    ));
                }
            }
        }
        for cat in categories {
            let mut visited = HashSet::new();
            visited.insert(cat.id);
            let mut curr = cat.parent_id;
            while let Some(pid) = curr {
                if !visited.insert(pid) {
                    return Err(rejected(
                        "category_cycle",
                        &format!("Cycle detected in category hierarchy involving ID: {pid}"),
                    ));
                }
                curr = by_id.get(&pid).and_then(|c| c.parent_id);
            }
        }
        let mut children: HashMap<Option<u32>, Vec<&ShareCategory>> = HashMap::new();
        for cat in categories {
            children.entry(cat.parent_id).or_default().push(cat);
        }
        for list in children.values_mut() {
            list.sort_by_key(|c| c.id);
        }
        fn traverse(
            parent_id: Option<u32>,
            children: &HashMap<Option<u32>, Vec<&ShareCategory>>,
            out: &mut Vec<ShareCategory>,
        ) {
            if let Some(list) = children.get(&parent_id) {
                for cat in list {
                    out.push((*cat).clone());
                    traverse(Some(cat.id), children, out);
                }
            }
        }
        let mut flattened = Vec::with_capacity(categories.len());
        traverse(None, &children, &mut flattened);
        Ok(flattened)
    }

    fn parse_resource_summary(
        value: &Value,
        expected_kind: ShareKind,
        allow_xml: bool,
    ) -> Option<ShareResource> {
        let obj = value.as_object()?;
        if !obj.keys().all(|k| {
            matches!(
                k.as_str(),
                "kind"
                    | "id"
                    | "name"
                    | "description"
                    | "blueType"
                    | "createdAt"
                    | "category"
                    | "author"
            ) || (allow_xml && k == "xml")
        }) {
            return None;
        }
        let kind = parse_kind(obj.get("kind")?)?;
        if kind != expected_kind {
            return None;
        }
        let id = parse_u32_id(obj.get("id")?)?;
        let name = obj.get("name")?.as_str()?;
        if name.trim().is_empty() {
            return None;
        }
        let description = match obj.get("description")? {
            Value::Null => None,
            Value::String(s) => Some(s.clone()),
            _ => return None,
        };
        let blue_type = match obj.get("blueType")? {
            Value::Null => None,
            Value::String(s) if kind != ShareKind::Effect && !s.trim().is_empty() => {
                Some(s.clone())
            }
            _ => return None,
        };
        let created_at = match obj.get("createdAt")? {
            Value::Null => None,
            Value::String(s) if is_valid_iso_utc_date(s) => Some(s.clone()),
            _ => return None,
        };
        let cat_obj = obj.get("category")?.as_object()?;
        if !cat_obj.keys().all(|k| matches!(k.as_str(), "id" | "name")) {
            return None;
        }
        let cat_id = parse_u32_id(cat_obj.get("id")?)?;
        let cat_name = cat_obj.get("name")?.as_str()?;
        if cat_name.trim().is_empty() {
            return None;
        }
        let author = parse_identity(obj.get("author")?)?;
        Some(ShareResource {
            kind,
            id,
            name: name.to_owned(),
            description,
            blue_type,
            created_at,
            category: ShareCategoryRef {
                id: cat_id,
                name: cat_name.to_owned(),
            },
            author,
        })
    }

    fn parse_resource_detail(
        value: &Value,
        expected_kind: ShareKind,
        expected_id: Option<u32>,
    ) -> Result<(ShareResource, String), ShareError> {
        let Some(summary) = parse_resource_summary(value, expected_kind, true) else {
            return Err(rejected(
                "invalid_payload",
                "Server returned a success status but payload failed validation",
            ));
        };
        if let Some(id) = expected_id
            && summary.id != id
        {
            return Err(rejected(
                "mismatched_resource_detail",
                &format!(
                    "Server returned resource {:?}:{} for requested {:?}:{id}",
                    summary.kind, summary.id, expected_kind
                ),
            ));
        }
        let Some(xml) = value
            .as_object()
            .and_then(|o| o.get("xml"))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty() && s.len() <= MAX_PUBLISH_XML_BYTES)
        else {
            return Err(rejected(
                "invalid_payload",
                "Server returned a success status but payload failed validation",
            ));
        };
        Ok((summary, xml.to_owned()))
    }

    fn parse_resource_page(
        value: &Value,
        expected_kind: ShareKind,
        expected_category_id: Option<u32>,
        before_id_constraint: Option<u32>,
    ) -> Result<SharePage, ShareError> {
        let invalid = || {
            rejected(
                "invalid_payload",
                "Server returned a success status but payload failed validation",
            )
        };
        let obj = value.as_object().ok_or_else(invalid)?;
        let raw_items = obj
            .get("items")
            .and_then(Value::as_array)
            .ok_or_else(invalid)?;
        if raw_items.len() > MAX_PAGE_SIZE {
            return Err(invalid());
        }
        let next_before_id = match obj.get("nextBeforeId").ok_or_else(invalid)? {
            Value::Null => None,
            v => Some(parse_u32_id(v).ok_or_else(invalid)?),
        };
        if raw_items.is_empty() && next_before_id.is_some() {
            return Err(invalid());
        }
        let mut items = Vec::with_capacity(raw_items.len());
        let mut prev_id: Option<u32> = None;
        let mut seen = HashSet::new();
        for raw in raw_items {
            let item = parse_resource_summary(raw, expected_kind, false).ok_or_else(invalid)?;
            if let Some(cat) = expected_category_id
                && item.category.id != cat
            {
                return Err(invalid());
            }
            if let Some(before) = before_id_constraint
                && item.id >= before
            {
                return Err(invalid());
            }
            if !seen.insert((item.kind, item.id)) {
                return Err(invalid());
            }
            if prev_id.is_some_and(|prev| item.id >= prev) {
                return Err(invalid());
            }
            prev_id = Some(item.id);
            items.push(item);
        }
        if let Some(next) = next_before_id {
            let lowest = items.last().ok_or_else(invalid)?.id;
            if next > lowest || before_id_constraint.is_some_and(|b| next >= b) {
                return Err(invalid());
            }
        }
        Ok(SharePage {
            items,
            next_before_id,
        })
    }

    fn parse_latest_result(
        value: &Value,
        expected_kind: ShareKind,
    ) -> Result<Vec<ShareResource>, ShareError> {
        let invalid = || {
            rejected(
                "invalid_payload",
                "Server returned a success status but payload failed validation",
            )
        };
        let obj = value.as_object().ok_or_else(invalid)?;
        let raw_items = obj
            .get("items")
            .and_then(Value::as_array)
            .ok_or_else(invalid)?;
        if raw_items.len() > MAX_LATEST_SIZE {
            return Err(invalid());
        }
        let mut items = Vec::with_capacity(raw_items.len());
        let mut seen = HashSet::new();
        for raw in raw_items {
            let item = parse_resource_summary(raw, expected_kind, false).ok_or_else(invalid)?;
            if !seen.insert((item.kind, item.id)) {
                return Err(invalid());
            }
            items.push(item);
        }
        // Latest ordering: created_at descending, nulls last, ID descending on ties.
        for pair in items.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            match (a.created_at.as_deref(), b.created_at.as_deref()) {
                (Some(da), Some(db)) => {
                    let ta = iso_utc_key(da);
                    let tb = iso_utc_key(db);
                    if ta < tb || (ta == tb && a.id <= b.id) {
                        return Err(invalid());
                    }
                }
                (None, Some(_)) => return Err(invalid()),
                (None, None) if a.id <= b.id => return Err(invalid()),
                _ => {}
            }
        }
        Ok(items)
    }

    fn iso_utc_key(s: &str) -> (u32, u32, u32, u32, u32, u32, u32) {
        let bytes = s.as_bytes();
        let num = |range: std::ops::Range<usize>| -> u32 {
            std::str::from_utf8(&bytes[range])
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(0)
        };
        let frac = s
            .split_once('.')
            .and_then(|(_, rest)| rest.strip_suffix('Z'))
            .map(|digits| {
                let mut padded = [b'0'; 9];
                for (i, b) in digits.bytes().take(9).enumerate() {
                    padded[i] = b;
                }
                std::str::from_utf8(&padded)
                    .ok()
                    .and_then(|p| p.parse().ok())
                    .unwrap_or(0)
            })
            .unwrap_or(0);
        (
            num(0..4),
            num(5..7),
            num(8..10),
            num(11..13),
            num(14..16),
            num(17..19),
            frac,
        )
    }

    fn is_valid_iso_utc_date(s: &str) -> bool {
        let b = s.as_bytes();
        if b.len() < 20 || !s.ends_with('Z') {
            return false;
        }
        if b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
            return false;
        }
        let digit_ranges = [0..4, 5..7, 8..10, 11..13, 14..16, 17..19];
        if !digit_ranges
            .iter()
            .all(|r| b[r.clone()].iter().all(u8::is_ascii_digit))
        {
            return false;
        }
        if b.len() > 20 {
            if b[19] != b'.' {
                return false;
            }
            let frac = &b[20..b.len() - 1];
            if frac.is_empty() || frac.len() > 9 || !frac.iter().all(u8::is_ascii_digit) {
                return false;
            }
        }
        let (y, m, d, hh, mm, ss, _) = iso_utc_key(s);
        if !(1..=12).contains(&m) || hh > 23 || mm > 59 || ss > 59 {
            return false;
        }
        let max_day = match m {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => {
                let leap = (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400);
                if leap { 29 } else { 28 }
            }
            _ => return false,
        };
        (1..=max_day).contains(&d)
    }

    fn strip_comments_and_cdata(xml: &str) -> String {
        let mut out = String::with_capacity(xml.len());
        let mut rest = xml;
        while !rest.is_empty() {
            let next_comment = rest.find("<!--");
            let next_cdata = rest.find("<![CDATA[");
            match (next_comment, next_cdata) {
                (Some(c), Some(d)) if c < d => {
                    out.push_str(&rest[..c]);
                    rest = rest[c + 4..]
                        .find("-->")
                        .map_or("", |end| &rest[c + 4 + end + 3..]);
                }
                (Some(c), None) => {
                    out.push_str(&rest[..c]);
                    rest = rest[c + 4..]
                        .find("-->")
                        .map_or("", |end| &rest[c + 4 + end + 3..]);
                }
                (_, Some(d)) => {
                    out.push_str(&rest[..d]);
                    rest = rest[d + 9..]
                        .find("]]>")
                        .map_or("", |end| &rest[d + 9 + end + 3..]);
                }
                (None, None) => {
                    out.push_str(rest);
                    break;
                }
            }
        }
        out
    }

    fn validate_publish_payload(
        kind: ShareKind,
        category_id: u32,
        name: &str,
        description: Option<&str>,
        blue_type: Option<&str>,
        xml: &str,
    ) -> Result<(), ShareError> {
        let err = |msg: &str| rejected("validation_error", msg);
        validate_resource_id(category_id).map_err(|_| err("Publish request failed validation"))?;
        let name_len = name.chars().count();
        if !(1..=255).contains(&name_len) {
            return Err(err("Name must be between 1 and 255 characters"));
        }
        if let Some(desc) = description
            && desc.len() > MAX_PUBLISH_DESCRIPTION_BYTES
        {
            return Err(err("Description must not exceed 64 KiB"));
        }
        match kind {
            ShareKind::Effect => {
                if blue_type.is_some() {
                    return Err(err("Effects must not have a blueType"));
                }
            }
            ShareKind::Instrument | ShareKind::SoundObject => {
                let prefix = if kind == ShareKind::Instrument {
                    "blue.orchestra."
                } else {
                    "blue.soundObject."
                };
                let Some(bt) = blue_type else {
                    return Err(err("Type is required for this resource kind"));
                };
                if bt.is_empty()
                    || bt.len() > 255
                    || !bt.bytes().all(|b| (0x20..=0x7E).contains(&b))
                    || !bt.starts_with(prefix)
                    || bt.len() <= prefix.len()
                {
                    return Err(err("Type is invalid for this resource kind"));
                }
            }
        }
        if xml.trim().is_empty() || xml.len() > MAX_PUBLISH_XML_BYTES {
            return Err(err("XML content is required and must not exceed 2 MiB"));
        }
        let decl_view = strip_comments_and_cdata(xml).to_ascii_uppercase();
        if decl_view.contains("<!DOCTYPE") || decl_view.contains("<!ENTITY") {
            return Err(err(
                "XML must not contain DOCTYPE, ENTITY, or XInclude declarations",
            ));
        }
        let doc = roxmltree::Document::parse_with_options(
            xml,
            roxmltree::ParsingOptions {
                allow_dtd: false,
                nodes_limit: MAX_XML_ELEMENTS as u32,
                ..Default::default()
            },
        )
        .map_err(|_| err("XML is malformed or contains unsupported declarations"))?;
        let root = doc.root_element();
        if root.tag_name().name() != kind.as_str() {
            return Err(err("XML root element does not match resource kind"));
        }
        match kind {
            ShareKind::Instrument | ShareKind::SoundObject => {
                let root_type = root.attribute("type").unwrap_or("").trim();
                if root_type.is_empty() || Some(root_type) != blue_type {
                    return Err(err("XML root type attribute does not match blueType"));
                }
            }
            ShareKind::Effect => {
                if root.attribute("type").is_some() {
                    return Err(err("Effect XML root must not have a type attribute"));
                }
            }
        }
        let mut stack = vec![(root, 1usize)];
        let mut count = 0usize;
        while let Some((node, depth)) = stack.pop() {
            count += 1;
            if count > MAX_XML_ELEMENTS || depth > MAX_XML_DEPTH {
                return Err(err("XML exceeds maximum element or depth limit"));
            }
            let tag = node.tag_name().name().to_ascii_lowercase();
            if tag == "include"
                || tag.ends_with(":include")
                || node
                    .namespaces()
                    .any(|ns| ns.uri() == "http://www.w3.org/2001/XInclude")
            {
                return Err(err(
                    "XML must not contain DOCTYPE, ENTITY, or XInclude declarations",
                ));
            }
            for child in node.children().filter(|c| c.is_element()) {
                stack.push((child, depth + 1));
            }
        }
        Ok(())
    }

    fn extract_comment_from_canonical_xml(xml: &str) -> String {
        let Ok(doc) = roxmltree::Document::parse(xml) else {
            return String::new();
        };
        let root = doc.root_element();
        for name in ["comment", "comments", "commentText"] {
            if let Some(child) = root
                .children()
                .find(|c| c.is_element() && c.tag_name().name() == name)
                && let Some(text) = child.text()
            {
                return text.to_owned();
            }
        }
        String::new()
    }

    pub(in crate::libraries) use ShareState as State;
}

#[cfg(feature = "unified-library")]
pub(super) use imp::State as ShareState;
