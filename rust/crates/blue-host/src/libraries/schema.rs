//! Unified Library SQLite schema v1/v2 contract matching Electron's
//! `packages/blue-app/src/main/unified-library/schema.ts`.
use super::payload::{classify_library_payload, iso_now, normalize_search_name};
use crate::libraries::{Error, LibraryType, SupportStatus};
use rusqlite::{Connection, OptionalExtension, params};

pub(super) const CURRENT_SCHEMA_VERSION: i64 = 2;

pub(super) const ROOTS: [(LibraryType, &str, &str); 4] = [
    (
        LibraryType::Instrument,
        "10000000-0000-4000-8000-000000000001",
        "Instrument Library",
    ),
    (
        LibraryType::Udo,
        "10000000-0000-4000-8000-000000000002",
        "UDO Library",
    ),
    (
        LibraryType::SoundObject,
        "10000000-0000-4000-8000-000000000003",
        "SoundObject Library",
    ),
    (
        LibraryType::Effect,
        "10000000-0000-4000-8000-000000000004",
        "Effect Library",
    ),
];

const LEGACY_MACHINE_TYPES: [&str; 4] = [
    "Sound",
    "blue.soundObject.Sound",
    "ObjectBuilder",
    "blue.soundObject.ObjectBuilder",
];

#[derive(Debug)]
pub(super) enum SchemaError {
    MissingStoreState,
    Other(Error),
}

impl From<SchemaError> for Error {
    fn from(error: SchemaError) -> Self {
        match error {
            SchemaError::MissingStoreState => Self::Rejected(
                "Unrecognized or incomplete Unified Library schema: missing store state.".into(),
            ),
            SchemaError::Other(err) => err,
        }
    }
}

impl From<rusqlite::Error> for SchemaError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Other(Error::Rejected(format!("Library database error: {error}")))
    }
}

pub(super) fn read_library_database_version(db: &Connection) -> Result<i64, SchemaError> {
    let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version > CURRENT_SCHEMA_VERSION {
        return Err(SchemaError::Other(Error::Rejected(format!(
            "Unsupported newer Unified Library schema version: {version}"
        ))));
    }
    if version < 0 {
        return Err(SchemaError::Other(Error::Rejected(format!(
            "Invalid Unified Library user_version: {version}"
        ))));
    }
    if version == 0 {
        let non_empty: bool = db
            .query_row("SELECT 1 FROM sqlite_schema LIMIT 1", [], |_| Ok(()))
            .optional()?
            .is_some();
        if non_empty {
            return Err(SchemaError::Other(Error::Rejected(
                "Cannot initialize a non-empty unversioned Unified Library database.".into(),
            )));
        }
    } else {
        let tables: i64 = db.query_row(
            "SELECT COUNT(*) FROM sqlite_schema WHERE type = 'table'
             AND name IN ('library_nodes', 'library_store_state', 'library_item_payloads',
                          'import_batches', 'import_sources', 'import_changes')",
            [],
            |row| row.get(0),
        )?;
        if tables != 6 {
            return Err(SchemaError::Other(Error::Rejected(
                "Unrecognized or incomplete Unified Library schema.".into(),
            )));
        }
        let has_state: bool = db
            .query_row(
                "SELECT 1 FROM library_store_state WHERE singleton_id = 1",
                [],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if !has_state {
            let mut all_roots = true;
            for (library_type, root_id, _) in ROOTS {
                let exists: bool = db
                    .query_row(
                        "SELECT 1 FROM library_nodes
                         WHERE id = ?1 AND library_type = ?2 AND node_kind = 'root' AND parent_id IS NULL",
                        params![root_id, library_type.as_str()],
                        |_| Ok(()),
                    )
                    .optional()?
                    .is_some();
                if !exists {
                    all_roots = false;
                    break;
                }
            }
            if all_roots {
                return Err(SchemaError::MissingStoreState);
            }
            return Err(SchemaError::Other(Error::Rejected(
                "Unrecognized or incomplete Unified Library schema.".into(),
            )));
        }
    }
    Ok(version)
}

pub(super) fn initialize_schema(db: &Connection, file_backed: bool) -> Result<(), Error> {
    db.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;
         PRAGMA synchronous = FULL;
         PRAGMA trusted_schema = OFF;",
    )
    .map_err(super::db_err)?;
    // WAL persists on disk. Refuse foreign or newer stores before changing it.
    read_library_database_version(db)?;
    if file_backed {
        db.execute_batch("PRAGMA journal_mode = WAL;")
            .map_err(super::db_err)?;
    }
    let foreign_keys: i64 = db
        .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
        .map_err(super::db_err)?;
    if foreign_keys != 1 {
        return Err(Error::Rejected(
            "Unified Library foreign keys are disabled".into(),
        ));
    }
    if read_library_database_version(db)? == CURRENT_SCHEMA_VERSION {
        return Ok(());
    }

    db.execute_batch("BEGIN IMMEDIATE").map_err(super::db_err)?;
    let upgrade = (|| -> Result<(), Error> {
        let mut version = read_library_database_version(db)?;
        while version < CURRENT_SCHEMA_VERSION {
            match version {
                0 => create_version_one(db)?,
                1 => migrate_machine_library_metadata(db)?,
                _ => unreachable!("version bounded by CURRENT_SCHEMA_VERSION"),
            }
            version += 1;
            db.execute_batch(&format!("PRAGMA user_version = {version};"))
                .map_err(super::db_err)?;
        }
        Ok(())
    })();
    match upgrade {
        Ok(()) => db.execute_batch("COMMIT").map_err(super::db_err),
        Err(err) => {
            let _ = db.execute_batch("ROLLBACK");
            Err(err)
        }
    }
}

fn create_version_one(db: &Connection) -> Result<(), Error> {
    db.execute_batch(include_str!("schema.sql"))
        .map_err(super::db_err)?;
    let now = iso_now();
    let mut insert_root = db
        .prepare(
            "INSERT OR IGNORE INTO library_nodes (
               id, library_type, node_kind, parent_id, display_name, search_name,
               sort_index, revision, created_at, updated_at, created_by_import_batch_id
             ) VALUES (?1, ?2, 'root', NULL, ?3, ?4, 0, 1, ?5, ?5, NULL)",
        )
        .map_err(super::db_err)?;
    for (library_type, id, name) in ROOTS {
        insert_root
            .execute(params![
                id,
                library_type.as_str(),
                name,
                normalize_search_name(name),
                now
            ])
            .map_err(super::db_err)?;
    }
    db.execute(
        "INSERT OR IGNORE INTO library_store_state (
           singleton_id, content_revision, created_at, updated_at
         ) VALUES (1, 0, ?1, ?1)",
        params![now],
    )
    .map_err(super::db_err)?;
    Ok(())
}

fn contains_legacy_machine(node: roxmltree::Node<'_, '_>) -> bool {
    if node.is_element()
        && node.tag_name().name() == "soundObject"
        && node
            .attribute("type")
            .is_some_and(|t| LEGACY_MACHINE_TYPES.contains(&t))
    {
        return true;
    }
    node.children().any(contains_legacy_machine)
}

fn migrate_machine_library_metadata(db: &Connection) -> Result<(), Error> {
    let mut stmt = db
        .prepare(
            "SELECT payload.node_id, payload.payload_xml, payload.object_type, payload.canonical_content_hash
             FROM library_item_payloads AS payload
             JOIN library_nodes AS node ON node.id = payload.node_id
             WHERE node.library_type = 'soundObject' AND payload.support_status = 'supported'",
        )
        .map_err(super::db_err)?;
    let rows: Vec<(String, String, String, String)> = stmt
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .map_err(super::db_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(super::db_err)?;

    let mut update_item = db
        .prepare(
            "UPDATE library_item_payloads
             SET object_type = ?1, preview_json = ?2, canonical_content_hash = ?3,
                 metadata_revision = metadata_revision + 1
             WHERE node_id = ?4",
        )
        .map_err(super::db_err)?;

    let mut changed = false;
    for (node_id, payload_xml, object_type, canonical_hash) in rows {
        let Ok(doc) = roxmltree::Document::parse_with_options(
            &payload_xml,
            roxmltree::ParsingOptions {
                allow_dtd: false,
                ..Default::default()
            },
        ) else {
            continue;
        };
        if !contains_legacy_machine(doc.root_element()) {
            continue;
        }
        let Ok(classified) = classify_library_payload(
            LibraryType::SoundObject,
            &payload_xml,
            "in-memory library",
            &format!("/{}", doc.root_element().tag_name().name()),
        ) else {
            continue;
        };
        if classified.support_status != SupportStatus::Supported {
            continue;
        }
        if classified.object_type == object_type
            && classified.canonical_content_hash == canonical_hash
        {
            continue;
        }
        update_item
            .execute(params![
                classified.object_type,
                classified.preview_json,
                classified.canonical_content_hash,
                node_id
            ])
            .map_err(super::db_err)?;
        changed = true;
    }

    if changed {
        db.execute(
            "UPDATE library_store_state
             SET content_revision = content_revision + 1, updated_at = ?1
             WHERE singleton_id = 1",
            params![iso_now()],
        )
        .map_err(super::db_err)?;
    }
    Ok(())
}
