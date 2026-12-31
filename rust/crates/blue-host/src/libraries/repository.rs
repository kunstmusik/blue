//! Native SQLite repository implementing the Unified Library v2 contract.
use super::{
    payload::{
        classify_library_payload, iso_now, normalize_search_name, uuid_v4, validate_display_name,
    },
    schema::initialize_schema,
};
use crate::libraries::{
    BrowsePage, Error, ItemCounts, ItemPayload, LibraryType, Node, NodeKind, SearchItem,
    SearchPage, SupportStatus,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Map, Value};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

#[derive(Clone, Debug)]
pub(super) struct PayloadInput {
    pub embedded_name: Option<String>,
    pub object_type: String,
    pub support_status: SupportStatus,
    pub support_reason_code: Option<String>,
    pub support_message: Option<String>,
    pub payload_xml: String,
    pub raw_hash: String,
    pub canonical_content_hash: String,
    pub serializer_revision: Option<String>,
    pub preview_json: String,
    pub dependency_json: String,
    pub metadata_revision: i64,
}

#[derive(Clone, Debug)]
pub(super) enum LegacyTreeNode {
    Folder {
        name: String,
        source_index: i64,
        children: Vec<LegacyTreeNode>,
    },
    Item {
        display_name: String,
        source_index: i64,
        payload: Box<super::payload::ClassifiedPayload>,
    },
}

#[derive(Clone, Debug)]
pub(super) struct LegacyDocumentPlan {
    pub library_type: LibraryType,
    pub root_name: String,
    pub children: Vec<LegacyTreeNode>,
    pub folder_count: u64,
    pub item_count: u64,
    pub unsupported_count: u64,
    pub diagnostics: Vec<Value>,
    pub source_raw_hash: String,
}

#[derive(Debug)]
pub(super) struct ImportSourceResult {
    pub created_node_ids: Vec<String>,
    pub folder_count: u64,
    pub item_count: u64,
    pub unsupported_count: u64,
    pub exact_duplicate_count: u64,
    pub alias_count: u64,
}

pub(super) struct Repository {
    db: Connection,
    // Holds the shared read lock on `<db>.lease.sqlite` for this client's lifetime.
    lease: Option<Connection>,
}

impl Repository {
    pub(super) fn open(database_path: &Path) -> Result<Self, Error> {
        let db = Connection::open(database_path).map_err(super::db_err)?;
        let quick: String = db
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .map_err(super::db_err)?;
        if quick != "ok" {
            return Err(Error::Rejected(
                "Unified Library integrity check failed".into(),
            ));
        }
        initialize_schema(&db, true)?;
        let mut repo = Self { db, lease: None };
        repo.refresh_unsupported_classifications()?;
        Ok(repo)
    }

    pub(super) fn hold_lifetime_lease(&mut self, lease: Connection) {
        self.lease = Some(lease);
    }

    pub(super) fn close(self) -> Result<(), Error> {
        // Keep self.lease alive until SQLite finishes closing and checkpointing the WAL.
        self.db.close().map_err(|(_, err)| super::db_err(err))
    }

    fn with_tx<T>(
        &self,
        mode: &str,
        f: impl FnOnce(&Connection) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.db.execute_batch(mode).map_err(super::db_err)?;
        match f(&self.db) {
            Ok(val) => {
                self.db.execute_batch("COMMIT").map_err(super::db_err)?;
                Ok(val)
            }
            Err(err) => {
                let _ = self.db.execute_batch("ROLLBACK");
                Err(err)
            }
        }
    }

    fn refresh_unsupported_classifications(&mut self) -> Result<(), Error> {
        self.with_tx("BEGIN IMMEDIATE", |db| {
            let mut stmt = db
                .prepare(
                    "SELECT nodes.id, nodes.library_type, payload.raw_hash, payload.payload_xml
                     FROM library_nodes nodes
                     JOIN library_item_payloads payload ON payload.node_id = nodes.id
                     WHERE payload.support_status = 'unsupported'",
                )
                .map_err(super::db_err)?;
            let rows: Vec<(String, String, String, String)> = stmt
                .query_map([], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                })
                .map_err(super::db_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(super::db_err)?;

            let mut updated = 0usize;
            let now = iso_now();
            for (id, kind_str, raw_hash, xml) in rows {
                let kind = parse_library_type(&kind_str)?;
                let Ok(doc) = roxmltree::Document::parse_with_options(
                    &xml,
                    roxmltree::ParsingOptions {
                        allow_dtd: false,
                        ..Default::default()
                    },
                ) else {
                    continue;
                };
                let Ok(classified) = classify_library_payload(
                    kind,
                    &xml,
                    "in-memory library",
                    &format!("/{}", doc.root_element().tag_name().name()),
                ) else {
                    continue;
                };
                if classified.support_status != SupportStatus::Supported
                    || classified.raw_hash != raw_hash
                {
                    continue;
                }
                db.execute(
                    "UPDATE library_item_payloads
                     SET object_type = ?1, support_status = 'supported',
                         support_reason_code = NULL, support_message = NULL,
                         canonical_content_hash = ?2, preview_json = ?3, dependency_json = ?4,
                         metadata_revision = metadata_revision + 1
                     WHERE node_id = ?5",
                    params![
                        classified.object_type,
                        classified.canonical_content_hash,
                        classified.preview_json,
                        classified.dependency_json,
                        id
                    ],
                )
                .map_err(super::db_err)?;
                db.execute(
                    "UPDATE library_nodes SET revision = revision + 1, updated_at = ?1 WHERE id = ?2",
                    params![now, id],
                )
                .map_err(super::db_err)?;
                updated += 1;
            }
            if updated > 0 {
                increment_content_revision(db)?;
            }
            Ok(())
        })
    }

    pub(super) fn get_content_revision(&self) -> Result<u64, Error> {
        read_content_revision(&self.db)
    }

    pub(super) fn get_snapshot(&self) -> Result<(u64, ItemCounts), Error> {
        self.with_tx("BEGIN", |db| {
            let mut counts = ItemCounts {
                instrument: 0,
                udo: 0,
                sound_object: 0,
                effect: 0,
            };
            let mut stmt = db
                .prepare(
                    "SELECT library_type, COUNT(*) FROM library_nodes
                     WHERE node_kind = 'item' GROUP BY library_type",
                )
                .map_err(super::db_err)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                })
                .map_err(super::db_err)?;
            for row in rows {
                let (kind, count) = row.map_err(super::db_err)?;
                let count = count.max(0) as u64;
                match parse_library_type(&kind)? {
                    LibraryType::Instrument => counts.instrument = count,
                    LibraryType::Udo => counts.udo = count,
                    LibraryType::SoundObject => counts.sound_object = count,
                    LibraryType::Effect => counts.effect = count,
                }
            }
            Ok((read_content_revision(db)?, counts))
        })
    }

    pub(super) fn get_root(&self, library_type: LibraryType) -> Result<Node, Error> {
        get_root(&self.db, library_type)
    }

    pub(super) fn get_node(&self, node_id: &str) -> Result<Node, Error> {
        get_node(&self.db, node_id)
    }

    pub(super) fn list_children(&self, parent_id: &str) -> Result<Vec<Node>, Error> {
        list_children(&self.db, parent_id)
    }

    pub(super) fn list_child_item_hashes(&self, parent_id: &str) -> Result<Vec<String>, Error> {
        let mut stmt = self
            .db
            .prepare(
                "SELECT payload.canonical_content_hash
                 FROM library_nodes AS node
                 JOIN library_item_payloads AS payload ON payload.node_id = node.id
                 WHERE node.parent_id = ?1 AND node.node_kind = 'item'",
            )
            .map_err(super::db_err)?;
        let rows = stmt
            .query_map(params![parent_id], |row| row.get::<_, String>(0))
            .map_err(super::db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(super::db_err)?;
        Ok(rows)
    }

    pub(super) fn list_children_page(
        &self,
        parent_id: &str,
        offset: u32,
        limit: u32,
    ) -> Result<BrowsePage, Error> {
        let bounded_limit = limit.clamp(1, 500) as i64;
        let bounded_offset = offset as i64;
        let mut stmt = self
            .db
            .prepare(
                "SELECT id, library_type, node_kind, parent_id, display_name, search_name,
                        sort_index, revision, created_at, updated_at, created_by_import_batch_id
                 FROM library_nodes
                 WHERE parent_id = ?1
                 ORDER BY CASE node_kind WHEN 'folder' THEN 0 ELSE 1 END, sort_index, id
                 LIMIT ?2 OFFSET ?3",
            )
            .map_err(super::db_err)?;
        let mut nodes = stmt
            .query_map(
                params![parent_id, bounded_limit + 1, bounded_offset],
                map_node,
            )
            .map_err(super::db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(super::db_err)?;
        let has_more = nodes.len() > bounded_limit as usize;
        nodes.truncate(bounded_limit as usize);
        Ok(BrowsePage { nodes, has_more })
    }

    pub(super) fn get_breadcrumb(&self, node_id: &str) -> Result<Vec<String>, Error> {
        let map = read_breadcrumbs(&self.db, &[node_id.to_owned()])?;
        Ok(map.get(node_id).cloned().unwrap_or_default())
    }

    pub(super) fn search_items(
        &self,
        query: &str,
        library_type: Option<LibraryType>,
        offset: u32,
        limit: u32,
    ) -> Result<SearchPage, Error> {
        let normalized = normalize_search_name(query.trim());
        if normalized.is_empty() {
            return Ok(SearchPage {
                items: Vec::new(),
                has_more: false,
                total: 0,
            });
        }
        let escaped = escape_like(&normalized);
        let pattern = format!("%{escaped}%");
        let bounded_limit = limit.clamp(1, 500) as i64;
        let bounded_offset = offset as i64;
        self.with_tx("BEGIN", |db| {
            let (rows, total) = match library_type {
                None => {
                    let mut stmt = db
                        .prepare(
                            "SELECT nodes.id, nodes.library_type, nodes.node_kind, nodes.parent_id,
                                    nodes.display_name, nodes.search_name, nodes.sort_index,
                                    nodes.revision, nodes.created_at, nodes.updated_at,
                                    nodes.created_by_import_batch_id,
                                    payload.object_type, payload.support_status
                             FROM library_nodes nodes
                             JOIN library_item_payloads payload ON payload.node_id = nodes.id
                             WHERE nodes.node_kind = 'item'
                               AND nodes.search_name LIKE ?1 ESCAPE '\\'
                             ORDER BY nodes.library_type, nodes.search_name, nodes.id
                             LIMIT ?2 OFFSET ?3",
                        )
                        .map_err(super::db_err)?;
                    let rows = stmt
                        .query_map(
                            params![pattern, bounded_limit + 1, bounded_offset],
                            map_search_row,
                        )
                        .map_err(super::db_err)?
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(super::db_err)?;
                    let total: i64 = db
                        .query_row(
                            "SELECT COUNT(*) FROM library_nodes
                             WHERE node_kind = 'item' AND search_name LIKE ?1 ESCAPE '\\'",
                            params![pattern],
                            |row| row.get(0),
                        )
                        .map_err(super::db_err)?;
                    (rows, total)
                }
                Some(kind) => {
                    let mut stmt = db
                        .prepare(
                            "SELECT nodes.id, nodes.library_type, nodes.node_kind, nodes.parent_id,
                                    nodes.display_name, nodes.search_name, nodes.sort_index,
                                    nodes.revision, nodes.created_at, nodes.updated_at,
                                    nodes.created_by_import_batch_id,
                                    payload.object_type, payload.support_status
                             FROM library_nodes nodes
                             JOIN library_item_payloads payload ON payload.node_id = nodes.id
                             WHERE nodes.node_kind = 'item'
                               AND nodes.search_name LIKE ?1 ESCAPE '\\'
                               AND nodes.library_type = ?2
                             ORDER BY nodes.library_type, nodes.search_name, nodes.id
                             LIMIT ?3 OFFSET ?4",
                        )
                        .map_err(super::db_err)?;
                    let rows = stmt
                        .query_map(
                            params![pattern, kind.as_str(), bounded_limit + 1, bounded_offset],
                            map_search_row,
                        )
                        .map_err(super::db_err)?
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(super::db_err)?;
                    let total: i64 = db
                        .query_row(
                            "SELECT COUNT(*) FROM library_nodes
                             WHERE node_kind = 'item' AND search_name LIKE ?1 ESCAPE '\\'
                               AND library_type = ?2",
                            params![pattern, kind.as_str()],
                            |row| row.get(0),
                        )
                        .map_err(super::db_err)?;
                    (rows, total)
                }
            };
            let has_more = rows.len() > bounded_limit as usize;
            let page: Vec<_> = rows.into_iter().take(bounded_limit as usize).collect();
            let ids: Vec<String> = page.iter().map(|(node, _, _)| node.id.clone()).collect();
            let breadcrumbs = read_breadcrumbs(db, &ids)?;
            let items = page
                .into_iter()
                .map(|(node, object_type, support_status)| {
                    let breadcrumb = breadcrumbs.get(&node.id).cloned().unwrap_or_default();
                    SearchItem {
                        node,
                        object_type,
                        support_status,
                        breadcrumb,
                    }
                })
                .collect();
            Ok(SearchPage {
                items,
                has_more,
                total: total.max(0) as u64,
            })
        })
    }

    pub(super) fn get_item_payload(&self, node_id: &str) -> Result<ItemPayload, Error> {
        get_item_payload(&self.db, node_id)
    }

    pub(super) fn create_folder(
        &self,
        library_type: LibraryType,
        parent_id: &str,
        display_name: &str,
        expected_content_revision: Option<u64>,
    ) -> Result<Node, Error> {
        self.with_tx("BEGIN IMMEDIATE", |db| {
            require_content_revision(db, expected_content_revision)?;
            let parent = get_node(db, parent_id)?;
            if parent.library_type != library_type || parent.node_kind == NodeKind::Item {
                return Err(Error::Rejected("Invalid library folder parent".into()));
            }
            let node = insert_node(
                db,
                library_type,
                NodeKind::Folder,
                parent_id,
                display_name,
                None,
                None,
            )?;
            increment_content_revision(db)?;
            Ok(node)
        })
    }

    pub(super) fn create_item(
        &self,
        library_type: LibraryType,
        parent_id: &str,
        display_name: &str,
        payload: &PayloadInput,
        expected_content_revision: Option<u64>,
    ) -> Result<Node, Error> {
        self.with_tx("BEGIN IMMEDIATE", |db| {
            require_content_revision(db, expected_content_revision)?;
            let parent = get_node(db, parent_id)?;
            if parent.library_type != library_type || parent.node_kind == NodeKind::Item {
                return Err(Error::Rejected("Invalid library item parent".into()));
            }
            let node = insert_node(
                db,
                library_type,
                NodeKind::Item,
                parent_id,
                display_name,
                None,
                None,
            )?;
            insert_payload(db, &node.id, payload)?;
            increment_content_revision(db)?;
            Ok(node)
        })
    }

    pub(super) fn capture_publish_source(
        &self,
        node_id: &str,
        expected_revision: u64,
    ) -> Result<(Node, ItemPayload), Error> {
        let node = get_node(&self.db, node_id)?;
        if node.node_kind != NodeKind::Item || node.revision != expected_revision {
            return Err(Error::Rejected(
                "The requested library item or revision is unavailable.".into(),
            ));
        }
        let payload = get_item_payload(&self.db, node_id)?;
        Ok((node, payload))
    }

    pub(super) fn import_resource(
        &self,
        library_type: LibraryType,
        display_name: &str,
        payload: &PayloadInput,
    ) -> Result<Node, Error> {
        let folder_name = match library_type {
            LibraryType::Instrument => "Imported Instruments",
            LibraryType::Effect => "Imported Effects",
            LibraryType::SoundObject => "Imported SoundObjects",
            LibraryType::Udo => {
                return Err(Error::Rejected(
                    "Unsupported library type for imported resource: udo".into(),
                ));
            }
        };
        self.with_tx("BEGIN IMMEDIATE", |db| {
            let root = get_root(db, library_type)?;
            let existing_folder_id: Option<String> = db
                .query_row(
                    "SELECT id FROM library_nodes
                     WHERE parent_id = ?1 AND node_kind = 'folder' AND display_name = ?2
                     ORDER BY sort_index ASC, id ASC
                     LIMIT 1",
                    params![root.id, folder_name],
                    |row| row.get(0),
                )
                .optional()
                .map_err(super::db_err)?;
            let folder_id = match existing_folder_id {
                Some(id) => id,
                None => {
                    insert_node(
                        db,
                        library_type,
                        NodeKind::Folder,
                        &root.id,
                        folder_name,
                        None,
                        None,
                    )?
                    .id
                }
            };
            let item = insert_node(
                db,
                library_type,
                NodeKind::Item,
                &folder_id,
                display_name,
                None,
                None,
            )?;
            insert_payload(db, &item.id, payload)?;
            increment_content_revision(db)?;
            Ok(item)
        })
    }

    pub(super) fn rename_node(
        &self,
        node_id: &str,
        expected_revision: u64,
        display_name: &str,
    ) -> Result<Node, Error> {
        self.with_tx("BEGIN IMMEDIATE", |db| {
            let node = get_node(db, node_id)?;
            if node.node_kind == NodeKind::Root {
                return Err(Error::Rejected("Library roots cannot be renamed".into()));
            }
            if node.revision != expected_revision {
                return Err(Error::Rejected("Stale revision".into()));
            }
            let name = validate_display_name(display_name)?;
            let now = iso_now();
            db.execute(
                "UPDATE library_nodes
                 SET display_name = ?1, search_name = ?2, revision = revision + 1, updated_at = ?3
                 WHERE id = ?4 AND revision = ?5",
                params![
                    name,
                    normalize_search_name(&name),
                    now,
                    node_id,
                    expected_revision as i64
                ],
            )
            .map_err(super::db_err)?;
            increment_content_revision(db)?;
            get_node(db, node_id)
        })
    }

    pub(super) fn update_item(
        &self,
        node_id: &str,
        expected_revision: u64,
        display_name: &str,
        payload: &PayloadInput,
    ) -> Result<Node, Error> {
        self.with_tx("BEGIN IMMEDIATE", |db| {
            let node = get_mutable_node(db, node_id, expected_revision)?;
            if node.node_kind != NodeKind::Item {
                return Err(Error::Rejected("Only items have editable payloads".into()));
            }
            let name = validate_display_name(display_name)?;
            db.execute(
                "DELETE FROM library_item_payloads WHERE node_id = ?1",
                params![node.id],
            )
            .map_err(super::db_err)?;
            insert_payload(db, &node.id, payload)?;
            let now = iso_now();
            db.execute(
                "UPDATE library_nodes
                 SET display_name = ?1, search_name = ?2, revision = revision + 1, updated_at = ?3
                 WHERE id = ?4 AND revision = ?5",
                params![
                    name,
                    normalize_search_name(&name),
                    now,
                    node.id,
                    expected_revision as i64
                ],
            )
            .map_err(super::db_err)?;
            increment_content_revision(db)?;
            get_node(db, &node.id)
        })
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
        self.with_tx("BEGIN IMMEDIATE", |db| {
            require_content_revision(db, expected_content_revision)?;
            let node = get_mutable_node(db, node_id, expected_revision)?;
            let parent = get_node(db, parent_id)?;
            if expected_parent_revision.is_some_and(|rev| parent.revision != rev) {
                return Err(Error::Rejected("Stale destination revision".into()));
            }
            if parent.node_kind == NodeKind::Item || parent.library_type != node.library_type {
                return Err(Error::Rejected("Invalid cross-type library move".into()));
            }
            if node.node_kind == NodeKind::Folder
                && (parent_id == node.id || is_descendant(db, parent_id, &node.id)?)
            {
                return Err(Error::Rejected(
                    "A folder cannot move into itself or its descendant".into(),
                ));
            }
            let old_parent_id = node.parent_id.clone();
            let now = iso_now();
            db.execute(
                "UPDATE library_nodes
                 SET parent_id = ?1, sort_index = ?2, revision = revision + 1, updated_at = ?3
                 WHERE id = ?4 AND revision = ?5",
                params![
                    parent_id,
                    target_index as i64,
                    now,
                    node.id,
                    expected_revision as i64
                ],
            )
            .map_err(super::db_err)?;
            if let Some(old_parent) = old_parent_id {
                normalize_sibling_order(db, &old_parent, None, None)?;
            }
            normalize_sibling_order(db, parent_id, Some(&node.id), Some(target_index as usize))?;
            increment_content_revision(db)?;
            get_node(db, &node.id)
        })
    }

    pub(super) fn reorder_node(
        &self,
        node_id: &str,
        expected_revision: u64,
        target_index: u32,
        expected_content_revision: Option<u64>,
    ) -> Result<Node, Error> {
        self.with_tx("BEGIN IMMEDIATE", |db| {
            require_content_revision(db, expected_content_revision)?;
            let node = get_mutable_node(db, node_id, expected_revision)?;
            let parent_id = node
                .parent_id
                .as_deref()
                .ok_or_else(|| Error::Rejected("Library roots cannot be reordered".into()))?;
            normalize_sibling_order(db, parent_id, Some(&node.id), Some(target_index as usize))?;
            let now = iso_now();
            db.execute(
                "UPDATE library_nodes SET revision = revision + 1, updated_at = ?1
                 WHERE id = ?2 AND revision = ?3",
                params![now, node.id, expected_revision as i64],
            )
            .map_err(super::db_err)?;
            increment_content_revision(db)?;
            get_node(db, &node.id)
        })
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
        self.with_tx("BEGIN IMMEDIATE", |db| {
            require_content_revision(db, expected_content_revision)?;
            let node = get_node(db, node_id)?;
            let Some(own_parent) = node.parent_id.as_deref() else {
                return Err(Error::Rejected("Library roots cannot be duplicated".into()));
            };
            if node.node_kind == NodeKind::Root {
                return Err(Error::Rejected("Library roots cannot be duplicated".into()));
            }
            if node.revision != expected_revision {
                return Err(Error::Rejected("Stale revision".into()));
            }
            let destination_id = parent_id.unwrap_or(own_parent);
            let destination = get_node(db, destination_id)?;
            if expected_parent_revision.is_some_and(|rev| destination.revision != rev) {
                return Err(Error::Rejected("Stale destination revision".into()));
            }
            if destination.node_kind == NodeKind::Item
                || destination.library_type != node.library_type
            {
                return Err(Error::Rejected("Invalid duplicate destination type".into()));
            }
            if node.node_kind == NodeKind::Folder
                && (destination_id == node.id || is_descendant(db, destination_id, &node.id)?)
            {
                return Err(Error::Rejected(
                    "A folder cannot duplicate into itself or its descendant".into(),
                ));
            }
            let duplicate = duplicate_subtree(db, &node, destination_id)?;
            if let Some(index) = target_index {
                normalize_sibling_order(
                    db,
                    destination_id,
                    Some(&duplicate.id),
                    Some(index as usize),
                )?;
            }
            increment_content_revision(db)?;
            get_node(db, &duplicate.id)
        })
    }

    pub(super) fn list_descendant_node_ids(&self, node_id: &str) -> Result<Vec<String>, Error> {
        list_descendant_node_ids(&self.db, node_id)
    }

    pub(super) fn delete_node(
        &self,
        node_id: &str,
        expected_revision: u64,
        expected_ids: &[String],
        expected_content_revision: u64,
    ) -> Result<Vec<String>, Error> {
        self.with_tx("BEGIN IMMEDIATE", |db| {
            require_content_revision(db, Some(expected_content_revision))?;
            let node = get_mutable_node(db, node_id, expected_revision)?;
            let parent_id = node.parent_id.clone();
            let ids = list_descendant_node_ids(db, &node.id)?;
            if ids != expected_ids {
                return Err(Error::Rejected("Stale folder contents".into()));
            }
            let mut stmt = db
                .prepare("DELETE FROM library_nodes WHERE id = ?1")
                .map_err(super::db_err)?;
            for id in &ids {
                stmt.execute(params![id]).map_err(super::db_err)?;
            }
            if let Some(parent) = parent_id {
                normalize_sibling_order(db, &parent, None, None)?;
            }
            increment_content_revision(db)?;
            Ok(ids)
        })
    }

    pub(super) fn start_import_batch(
        &self,
        id: &str,
        mode: &str,
        source_count: usize,
        started_at: &str,
        expected_content_revision: Option<u64>,
    ) -> Result<(), Error> {
        self.with_tx("BEGIN IMMEDIATE", |db| {
            require_content_revision(db, expected_content_revision)?;
            db.execute(
                "INSERT INTO import_batches (id, mode, status, started_at, source_count)
                 VALUES (?1, ?2, 'running', ?3, ?4)",
                params![id, mode, started_at, source_count as i64],
            )
            .map_err(super::db_err)?;
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn import_legacy_document(
        &self,
        batch_id: &str,
        source_id: &str,
        source_path: &str,
        source_kind: &str,
        plan: &LegacyDocumentPlan,
        merge: bool,
        folder_resolutions: &HashMap<String, String>,
        expected_content_revision: Option<u64>,
    ) -> Result<ImportSourceResult, Error> {
        self.with_tx("BEGIN IMMEDIATE", |db| {
            require_content_revision(db, expected_content_revision)?;
            let root = db
                .query_row(
                    "SELECT id, library_type, node_kind, parent_id, display_name, search_name,
                            sort_index, revision, created_at, updated_at, created_by_import_batch_id
                     FROM library_nodes WHERE library_type = ?1 AND node_kind = 'root'",
                    params![plan.library_type.as_str()],
                    map_node,
                )
                .map_err(super::db_err)?;
            let diagnostics_json =
                serde_json::to_string(&plan.diagnostics).unwrap_or_else(|_| "[]".into());
            db.execute(
                "INSERT INTO import_sources (
                   id, batch_id, library_type, source_kind, source_path,
                   source_raw_hash, status, counts_json, diagnostics_json
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'recognized', '{}', ?7)",
                params![
                    source_id,
                    batch_id,
                    plan.library_type.as_str(),
                    source_kind,
                    source_path,
                    plan.source_raw_hash,
                    diagnostics_json
                ],
            )
            .map_err(super::db_err)?;

            #[derive(Default)]
            struct CreatedNodes {
                ids: Vec<String>,
                mixed_folders: HashSet<String>,
            }
            let mut created = CreatedNodes::default();
            let mut exact_duplicate_count = 0u64;
            let mut alias_count = 0u64;

            fn append(
                db: &Connection,
                library_type: LibraryType,
                batch_id: &str,
                source_id: &str,
                merge: bool,
                folder_resolutions: &HashMap<String, String>,
                parent_id: &str,
                child: &LegacyTreeNode,
                indices: &[usize],
                created: &mut CreatedNodes,
                exact_duplicate_count: &mut u64,
                alias_count: &mut u64,
            ) -> Result<(), Error> {
                match child {
                    LegacyTreeNode::Folder {
                        name,
                        source_index,
                        children,
                    } => {
                        if merge {
                            let matches: Vec<Node> = list_children(db, parent_id)?
                                .into_iter()
                                // Two equal names in this source are distinct siblings.
                                // Only merge into folders that existed before this source.
                                .filter(|c| {
                                    c.node_kind == NodeKind::Folder && c.display_name == *name
                                        && !created.mixed_folders.contains(&c.id)
                                })
                                .collect();
                            if matches.len() == 1 {
                                for (idx, nested) in children.iter().enumerate() {
                                    let mut next = indices.to_vec();
                                    next.push(idx);
                                    append(
                                        db,
                                        library_type,
                                        batch_id,
                                        source_id,
                                        merge,
                                        folder_resolutions,
                                        &matches[0].id,
                                        nested,
                                        &next,
                                        created,
                                        exact_duplicate_count,
                                        alias_count,
                                    )?;
                                }
                                return Ok(());
                            }
                            if matches.len() > 1 {
                                let joined = indices
                                    .iter()
                                    .map(usize::to_string)
                                    .collect::<Vec<_>>()
                                    .join(".");
                                let key = format!("{parent_id}:{joined}");
                                let selected_id = folder_resolutions.get(&key);
                                let selected = matches
                                    .iter()
                                    .find(|c| selected_id.is_some_and(|s| s == &c.id))
                                    .ok_or_else(|| {
                                        Error::Rejected(format!(
                                            "Ambiguous destination folder: {name}"
                                        ))
                                    })?;
                                for (idx, nested) in children.iter().enumerate() {
                                    let mut next = indices.to_vec();
                                    next.push(idx);
                                    append(
                                        db,
                                        library_type,
                                        batch_id,
                                        source_id,
                                        merge,
                                        folder_resolutions,
                                        &selected.id,
                                        nested,
                                        &next,
                                        created,
                                        exact_duplicate_count,
                                        alias_count,
                                    )?;
                                }
                                return Ok(());
                            }
                        }
                        let folder = insert_node(
                            db,
                            library_type,
                            NodeKind::Folder,
                            parent_id,
                            name,
                            Some(*source_index),
                            Some(batch_id),
                        )?;
                        if merge && library_type == LibraryType::SoundObject {
                            created.mixed_folders.insert(folder.id.clone());
                        }
                        created.ids.push(folder.id.clone());
                        db.execute(
                            "INSERT INTO import_changes (source_id, node_id, action, recorded_revision, detail_json)
                             VALUES (?1, ?2, 'created', 1, '{}')",
                            params![source_id, folder.id],
                        )
                        .map_err(super::db_err)?;
                        for (idx, nested) in children.iter().enumerate() {
                            let mut next = indices.to_vec();
                            next.push(idx);
                            append(
                                db,
                                library_type,
                                batch_id,
                                source_id,
                                merge,
                                folder_resolutions,
                                &folder.id,
                                nested,
                                &next,
                                created,
                                exact_duplicate_count,
                                alias_count,
                            )?;
                        }
                    }
                    LegacyTreeNode::Item {
                        display_name: base_name,
                        source_index,
                        payload,
                    } => {
                        if merge {
                            let dup: Option<(String, i64)> = db
                                .query_row(
                                    "SELECT node.id, node.revision
                                     FROM library_item_payloads AS payload
                                     JOIN library_nodes AS node ON node.id = payload.node_id
                                     WHERE payload.canonical_content_hash = ?1 AND node.parent_id = ?2
                                       AND node.node_kind = 'item'
                                     ORDER BY node.sort_index, node.id
                                     LIMIT 1",
                                    params![payload.canonical_content_hash, parent_id],
                                    |row| Ok((row.get(0)?, row.get(1)?)),
                                )
                                .optional()
                                .map_err(super::db_err)?;
                            if let Some((dup_id, dup_rev)) = dup {
                                *exact_duplicate_count += 1;
                                let detail = serde_json::json!({ "sourceName": base_name }).to_string();
                                db.execute(
                                    "INSERT INTO import_changes (source_id, node_id, action, recorded_revision, detail_json)
                                     VALUES (?1, ?2, 'exactDuplicateSkipped', ?3, ?4)",
                                    params![source_id, dup_id, dup_rev, detail],
                                )
                                .map_err(super::db_err)?;
                                return Ok(());
                            }
                        }
                        let mut display_name = base_name.clone();
                        if merge {
                            let names: HashSet<String> = list_children(db, parent_id)?
                                .into_iter()
                                .map(|c| c.display_name)
                                .collect();
                            if names.contains(&display_name) {
                                let mut suffix = 2u32;
                                while names.contains(&format!("{base_name} (Imported {suffix})")) {
                                    suffix += 1;
                                }
                                display_name = format!("{base_name} (Imported {suffix})");
                                *alias_count += 1;
                            }
                        }
                        let item = insert_node(
                            db,
                            library_type,
                            NodeKind::Item,
                            parent_id,
                            &display_name,
                            Some(*source_index),
                            Some(batch_id),
                        )?;
                        let input = PayloadInput {
                            embedded_name: payload.embedded_name.clone(),
                            object_type: payload.object_type.clone(),
                            support_status: payload.support_status,
                            support_reason_code: payload.support_reason_code.clone(),
                            support_message: payload.support_message.clone(),
                            payload_xml: payload.raw_xml.clone(),
                            raw_hash: payload.raw_hash.clone(),
                            canonical_content_hash: payload.canonical_content_hash.clone(),
                            serializer_revision: Some("1".to_owned()),
                            preview_json: payload.preview_json.clone(),
                            dependency_json: payload.dependency_json.clone(),
                            metadata_revision: 1,
                        };
                        insert_payload(db, &item.id, &input)?;
                        created.ids.push(item.id.clone());
                        let (action, detail) = if display_name == *base_name {
                            ("created", "{}".to_owned())
                        } else {
                            (
                                "aliasedConflictCreated",
                                serde_json::json!({
                                    "embeddedName": base_name,
                                    "alias": display_name,
                                })
                                .to_string(),
                            )
                        };
                        db.execute(
                            "INSERT INTO import_changes (source_id, node_id, action, recorded_revision, detail_json)
                             VALUES (?1, ?2, ?3, 1, ?4)",
                            params![source_id, item.id, action, detail],
                        )
                        .map_err(super::db_err)?;
                    }
                }
                Ok(())
            }

            for (idx, child) in plan.children.iter().enumerate() {
                append(
                    db,
                    plan.library_type,
                    batch_id,
                    source_id,
                    merge,
                    folder_resolutions,
                    &root.id,
                    child,
                    &[idx],
                    &mut created,
                    &mut exact_duplicate_count,
                    &mut alias_count,
                )?;
            }

            let counts = serde_json::json!({
                "folders": plan.folder_count,
                "items": plan.item_count,
                "unsupported": plan.unsupported_count,
            })
            .to_string();
            db.execute(
                "UPDATE import_sources SET status = 'imported', counts_json = ?1 WHERE id = ?2",
                params![counts, source_id],
            )
            .map_err(super::db_err)?;
            increment_content_revision(db)?;
            Ok(ImportSourceResult {
                created_node_ids: created.ids,
                folder_count: plan.folder_count,
                item_count: plan.item_count,
                unsupported_count: plan.unsupported_count,
                exact_duplicate_count,
                alias_count,
            })
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn record_import_source_failure(
        &self,
        batch_id: &str,
        source_id: &str,
        source_path: &str,
        source_kind: &str,
        library_type: Option<LibraryType>,
        source_raw_hash: Option<&str>,
        status: &str,
        diagnostic: &str,
    ) -> Result<(), Error> {
        let diag_json =
            serde_json::json!([super::state::truncate_chars(diagnostic, 1000)]).to_string();
        self.db
            .execute(
                "INSERT INTO import_sources (
                   id, batch_id, library_type, source_kind, source_path,
                   source_raw_hash, status, counts_json, diagnostics_json
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, '{}', ?8)",
                params![
                    source_id,
                    batch_id,
                    library_type.map(LibraryType::as_str),
                    source_kind,
                    source_path,
                    source_raw_hash,
                    status,
                    diag_json
                ],
            )
            .map_err(super::db_err)?;
        Ok(())
    }

    pub(super) fn finish_import_batch(
        &self,
        batch_id: &str,
        status: &str,
        completed_at: &str,
        counts_json: &str,
        report_json: &str,
    ) -> Result<(), Error> {
        self.db
            .execute(
                "UPDATE import_batches
                 SET status = ?1, completed_at = ?2, counts_json = ?3, report_json = ?4
                 WHERE id = ?5",
                params![status, completed_at, counts_json, report_json, batch_id],
            )
            .map_err(super::db_err)?;
        Ok(())
    }
}

fn parse_library_type(value: &str) -> Result<LibraryType, Error> {
    match value {
        "instrument" => Ok(LibraryType::Instrument),
        "udo" => Ok(LibraryType::Udo),
        "soundObject" => Ok(LibraryType::SoundObject),
        "effect" => Ok(LibraryType::Effect),
        other => Err(Error::Rejected(format!(
            "Invalid library type in database: {other}"
        ))),
    }
}

fn parse_node_kind(value: &str) -> Result<NodeKind, Error> {
    match value {
        "root" => Ok(NodeKind::Root),
        "folder" => Ok(NodeKind::Folder),
        "item" => Ok(NodeKind::Item),
        other => Err(Error::Rejected(format!(
            "Invalid node kind in database: {other}"
        ))),
    }
}

fn parse_support_status(value: &str) -> SupportStatus {
    if value == "supported" {
        SupportStatus::Supported
    } else {
        SupportStatus::Unsupported
    }
}

fn map_node(row: &Row<'_>) -> rusqlite::Result<Node> {
    let kind_str: String = row.get(1)?;
    let node_kind_str: String = row.get(2)?;
    let library_type = parse_library_type(&kind_str).map_err(|_| rusqlite::Error::InvalidQuery)?;
    let node_kind = parse_node_kind(&node_kind_str).map_err(|_| rusqlite::Error::InvalidQuery)?;
    Ok(Node {
        id: row.get(0)?,
        library_type,
        node_kind,
        parent_id: row.get(3)?,
        display_name: row.get(4)?,
        search_name: row.get(5)?,
        sort_index: row.get::<_, i64>(6)?.max(0) as u64,
        revision: row.get::<_, i64>(7)?.max(0) as u64,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
        created_by_import_batch_id: row.get(10)?,
    })
}

#[cfg(test)]
mod retirement;

fn map_search_row(row: &Row<'_>) -> rusqlite::Result<(Node, String, SupportStatus)> {
    let node = map_node(row)?;
    #[cfg(test)]
    retirement::reading_row();
    let object_type: String = row.get(11)?;
    let status_str: String = row.get(12)?;
    Ok((node, object_type, parse_support_status(&status_str)))
}

fn read_content_revision(db: &Connection) -> Result<u64, Error> {
    let rev: i64 = db
        .query_row(
            "SELECT content_revision FROM library_store_state WHERE singleton_id = 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(super::db_err)?
        .unwrap_or(0);
    Ok(rev.max(0) as u64)
}

fn increment_content_revision(db: &Connection) -> Result<(), Error> {
    db.execute(
        "UPDATE library_store_state
         SET content_revision = content_revision + 1, updated_at = ?1
         WHERE singleton_id = 1",
        params![iso_now()],
    )
    .map_err(super::db_err)?;
    Ok(())
}

fn require_content_revision(db: &Connection, expected: Option<u64>) -> Result<(), Error> {
    if let Some(expected) = expected
        && expected != read_content_revision(db)?
    {
        return Err(Error::Rejected("Stale library content revision".into()));
    }
    Ok(())
}

fn get_root(db: &Connection, library_type: LibraryType) -> Result<Node, Error> {
    db.query_row(
        "SELECT id, library_type, node_kind, parent_id, display_name, search_name,
                sort_index, revision, created_at, updated_at, created_by_import_batch_id
         FROM library_nodes WHERE library_type = ?1 AND node_kind = 'root'",
        params![library_type.as_str()],
        map_node,
    )
    .optional()
    .map_err(super::db_err)?
    .ok_or_else(|| Error::Rejected(format!("Library root not found: {}", library_type.as_str())))
}

fn get_node(db: &Connection, node_id: &str) -> Result<Node, Error> {
    db.query_row(
        "SELECT id, library_type, node_kind, parent_id, display_name, search_name,
                sort_index, revision, created_at, updated_at, created_by_import_batch_id
         FROM library_nodes WHERE id = ?1",
        params![node_id],
        map_node,
    )
    .optional()
    .map_err(super::db_err)?
    .ok_or_else(|| Error::Rejected(format!("Library node not found: {node_id}")))
}

fn get_mutable_node(db: &Connection, node_id: &str, expected_revision: u64) -> Result<Node, Error> {
    let node = get_node(db, node_id)?;
    if node.node_kind == NodeKind::Root {
        return Err(Error::Rejected("Library roots cannot be changed".into()));
    }
    if node.revision != expected_revision {
        return Err(Error::Rejected("Stale revision".into()));
    }
    Ok(node)
}

fn list_children(db: &Connection, parent_id: &str) -> Result<Vec<Node>, Error> {
    let mut stmt = db
        .prepare(
            "SELECT id, library_type, node_kind, parent_id, display_name, search_name,
                    sort_index, revision, created_at, updated_at, created_by_import_batch_id
             FROM library_nodes
             WHERE parent_id = ?1
             ORDER BY CASE node_kind WHEN 'folder' THEN 0 ELSE 1 END, sort_index, id",
        )
        .map_err(super::db_err)?;
    stmt.query_map(params![parent_id], map_node)
        .map_err(super::db_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(super::db_err)
}

fn list_descendant_node_ids(db: &Connection, node_id: &str) -> Result<Vec<String>, Error> {
    get_node(db, node_id)?;
    let mut stmt = db
        .prepare(
            "WITH RECURSIVE descendants(id, depth) AS (
               SELECT id, 0 FROM library_nodes WHERE id = ?1
               UNION ALL
               SELECT child.id, descendants.depth + 1
               FROM library_nodes child JOIN descendants ON child.parent_id = descendants.id
             ) SELECT id FROM descendants ORDER BY depth DESC",
        )
        .map_err(super::db_err)?;
    stmt.query_map(params![node_id], |row| row.get::<_, String>(0))
        .map_err(super::db_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(super::db_err)
}

fn is_descendant(db: &Connection, candidate_id: &str, ancestor_id: &str) -> Result<bool, Error> {
    let found: Option<i64> = db
        .query_row(
            "WITH RECURSIVE descendants(id) AS (
               SELECT id FROM library_nodes WHERE parent_id = ?1
               UNION ALL
               SELECT child.id FROM library_nodes child JOIN descendants ON child.parent_id = descendants.id
             ) SELECT 1 FROM descendants WHERE id = ?2 LIMIT 1",
            params![ancestor_id, candidate_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(super::db_err)?;
    Ok(found.is_some())
}

fn read_breadcrumbs(
    db: &Connection,
    node_ids: &[String],
) -> Result<HashMap<String, Vec<String>>, Error> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    if node_ids.is_empty() {
        return Ok(map);
    }
    let ids_json = serde_json::to_string(node_ids).unwrap_or_else(|_| "[]".into());
    let mut stmt = db
        .prepare(
            "WITH RECURSIVE ancestors(origin_id, id, parent_id, display_name, depth) AS (
               SELECT id, id, parent_id, display_name, 0 FROM library_nodes
               WHERE id IN (SELECT value FROM json_each(?1))
               UNION ALL
               SELECT ancestors.origin_id, parent.id, parent.parent_id, parent.display_name, ancestors.depth + 1
               FROM library_nodes parent
               JOIN ancestors ON ancestors.parent_id = parent.id
             )
             SELECT origin_id, display_name FROM ancestors ORDER BY origin_id, depth DESC",
        )
        .map_err(super::db_err)?;
    let rows = stmt
        .query_map(params![ids_json], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(super::db_err)?;
    for row in rows {
        let (origin_id, name) = row.map_err(super::db_err)?;
        map.entry(origin_id).or_default().push(name);
    }
    Ok(map)
}

fn get_item_payload(db: &Connection, node_id: &str) -> Result<ItemPayload, Error> {
    db.query_row(
        "SELECT node_id, embedded_name, object_type, support_status,
                support_reason_code, support_message, payload_xml, raw_hash,
                canonical_content_hash, serializer_revision, preview_json,
                dependency_json, metadata_revision
         FROM library_item_payloads WHERE node_id = ?1",
        params![node_id],
        |row| {
            let status_str: String = row.get(3)?;
            let preview_str: String = row.get(10)?;
            let dep_str: String = row.get(11)?;
            let preview: Map<String, Value> =
                serde_json::from_str(&preview_str).unwrap_or_default();
            let dependencies: Map<String, Value> =
                serde_json::from_str(&dep_str).unwrap_or_default();
            Ok(ItemPayload {
                node_id: row.get(0)?,
                embedded_name: row.get(1)?,
                object_type: row.get(2)?,
                support_status: parse_support_status(&status_str),
                support_reason_code: row.get(4)?,
                support_message: row.get(5)?,
                payload_xml: row.get(6)?,
                raw_hash: row.get(7)?,
                canonical_content_hash: row.get(8)?,
                serializer_revision: row.get(9)?,
                preview,
                dependencies,
                metadata_revision: row.get::<_, i64>(12)?.max(0) as u64,
            })
        },
    )
    .optional()
    .map_err(super::db_err)?
    .ok_or_else(|| Error::Rejected(format!("Library item payload not found: {node_id}")))
}

fn next_sort_index(db: &Connection, parent_id: &str, node_kind: NodeKind) -> Result<i64, Error> {
    let kind_str = match node_kind {
        NodeKind::Folder => "folder",
        NodeKind::Item => "item",
        NodeKind::Root => "root",
    };
    db.query_row(
        "SELECT COALESCE(MAX(sort_index), -1) + 1
         FROM library_nodes WHERE parent_id = ?1 AND node_kind = ?2",
        params![parent_id, kind_str],
        |row| row.get(0),
    )
    .map_err(super::db_err)
}

fn insert_node(
    db: &Connection,
    library_type: LibraryType,
    node_kind: NodeKind,
    parent_id: &str,
    display_name: &str,
    sort_index: Option<i64>,
    import_batch_id: Option<&str>,
) -> Result<Node, Error> {
    let id = uuid_v4()?;
    let name = validate_display_name(display_name)?;
    let sort_index = match sort_index {
        Some(idx) => idx,
        None => next_sort_index(db, parent_id, node_kind)?,
    };
    let kind_str = match node_kind {
        NodeKind::Folder => "folder",
        NodeKind::Item => "item",
        NodeKind::Root => "root",
    };
    let now = iso_now();
    db.execute(
        "INSERT INTO library_nodes (
           id, library_type, node_kind, parent_id, display_name, search_name,
           sort_index, revision, created_at, updated_at, created_by_import_batch_id
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?8, ?9)",
        params![
            id,
            library_type.as_str(),
            kind_str,
            parent_id,
            name,
            normalize_search_name(&name),
            sort_index,
            now,
            import_batch_id
        ],
    )
    .map_err(super::db_err)?;
    get_node(db, &id)
}

fn insert_payload(db: &Connection, node_id: &str, payload: &PayloadInput) -> Result<(), Error> {
    let status = match payload.support_status {
        SupportStatus::Supported => "supported",
        SupportStatus::Unsupported => "unsupported",
    };
    db.execute(
        "INSERT INTO library_item_payloads (
           node_id, embedded_name, object_type, support_status,
           support_reason_code, support_message, payload_xml, raw_hash,
           canonical_content_hash, serializer_revision, preview_json,
           dependency_json, metadata_revision
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            node_id,
            payload.embedded_name,
            payload.object_type,
            status,
            payload.support_reason_code,
            payload.support_message,
            payload.payload_xml,
            payload.raw_hash,
            payload.canonical_content_hash,
            payload.serializer_revision,
            payload.preview_json,
            payload.dependency_json,
            payload.metadata_revision
        ],
    )
    .map_err(super::db_err)?;
    Ok(())
}

fn normalize_sibling_order(
    db: &Connection,
    parent_id: &str,
    moving_id: Option<&str>,
    target_index: Option<usize>,
) -> Result<(), Error> {
    let mut nodes = list_children(db, parent_id)?;
    if let Some(moving_id) = moving_id
        && let Some(from) = nodes.iter().position(|n| n.id == moving_id)
    {
        let moving = nodes.remove(from);
        let dest = target_index.unwrap_or(nodes.len()).min(nodes.len());
        nodes.insert(dest, moving);
    }
    let mut folder_idx = 0i64;
    let mut item_idx = 0i64;
    let mut stmt = db
        .prepare("UPDATE library_nodes SET sort_index = ?1 WHERE id = ?2")
        .map_err(super::db_err)?;
    for (mixed_idx, node) in nodes.iter().enumerate() {
        let idx = if node.library_type == LibraryType::SoundObject {
            mixed_idx as i64
        } else if node.node_kind == NodeKind::Folder {
            let v = folder_idx;
            folder_idx += 1;
            v
        } else {
            let v = item_idx;
            item_idx += 1;
            v
        };
        stmt.execute(params![idx, node.id]).map_err(super::db_err)?;
    }
    Ok(())
}

fn duplicate_subtree(db: &Connection, node: &Node, parent_id: &str) -> Result<Node, Error> {
    let duplicate = insert_node(
        db,
        node.library_type,
        node.node_kind,
        parent_id,
        &node.display_name,
        None,
        None,
    )?;
    if node.node_kind == NodeKind::Item {
        let existing = get_item_payload(db, &node.id)?;
        let input = PayloadInput {
            embedded_name: existing.embedded_name,
            object_type: existing.object_type,
            support_status: existing.support_status,
            support_reason_code: existing.support_reason_code,
            support_message: existing.support_message,
            payload_xml: existing.payload_xml,
            raw_hash: existing.raw_hash,
            canonical_content_hash: existing.canonical_content_hash,
            serializer_revision: existing.serializer_revision,
            preview_json: serde_json::to_string(&existing.preview).unwrap_or_else(|_| "{}".into()),
            dependency_json: serde_json::to_string(&existing.dependencies)
                .unwrap_or_else(|_| "{}".into()),
            metadata_revision: existing.metadata_revision.max(1) as i64,
        };
        insert_payload(db, &duplicate.id, &input)?;
    } else {
        for child in list_children(db, &node.id)? {
            duplicate_subtree(db, &child, &duplicate.id)?;
        }
    }
    Ok(duplicate)
}

fn escape_like(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}
