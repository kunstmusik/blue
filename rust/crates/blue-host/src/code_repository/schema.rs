//! SQLite v1 contract from packages/blue-app/src/main/code-repository/schema.ts.
//! Both sources are Blue GPL-3.0-or-later. The shared on-disk tables and indexes
//! must stay compatible while both applications ship.
use super::{ROOT_ID, ROOT_NAME};
use rusqlite::{Connection, params};

pub(super) fn version(db: &Connection) -> rusqlite::Result<i64> {
    db.query_row("PRAGMA user_version", [], |row| row.get(0))
}

pub(super) fn initialize(db: &Connection, now: i64) -> rusqlite::Result<()> {
    db.execute_batch(include_str!("schema.sql"))?;
    db.execute(
        "INSERT INTO code_repository_nodes
         (id, parent_id, kind, display_name, code_text, sort_order, created_at, updated_at)
         VALUES (?, NULL, 'root', ?, NULL, 0, ?, ?)",
        params![ROOT_ID, ROOT_NAME, now, now],
    )?;
    db.execute(
        "INSERT INTO code_repository_state (singleton_id, content_revision, initialized, created_at, updated_at)
         VALUES (1, 0, 0, ?, ?)",
        params![now, now],
    )?;
    db.pragma_update(None, "user_version", 1)
}
