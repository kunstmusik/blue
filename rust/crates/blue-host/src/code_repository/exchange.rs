//! File exchange and first-run migration for the shared Code Repository.
//! SQLite owns committed revisions and successful import provenance.
use super::{Error, Node, Profile, Snapshot, xml};
use rusqlite::{Connection, params};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fmt::Write as _,
    fs::{self, File},
    io::{self, Read},
    path::Path,
};

const STATE_FILE: &str = "blue-code-repository-state.json";
const MAX_STATE_BYTES: usize = 64 * 1024;

#[derive(Debug)]
pub struct Import {
    pub snapshot: Snapshot,
    pub imported_nodes: usize,
    pub source_hash: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SourceKind {
    Automatic,
    Explicit,
}

pub(super) struct Prepared {
    source: String,
    source_kind: SourceKind,
    source_hash: String,
    root: Node,
    imported_nodes: usize,
}

impl Prepared {
    fn read(path: &Path, kind: SourceKind) -> Result<Self, Error> {
        if !path.is_absolute() {
            return Err(Error::Configuration(
                "Choose an absolute Code Repository XML path.".into(),
            ));
        }
        let source = path.to_str().ok_or_else(|| {
            Error::Configuration(
                "The Code Repository source path must be representable as UTF-8.".into(),
            )
        })?;
        let bytes = read_file(path, xml::MAX_BYTES)?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| Error::Xml("the source is not valid UTF-8.".into()))?;
        let (root, imported_nodes) = xml::decode(text)?;
        let mut source_hash = String::with_capacity(64);
        for byte in Sha256::digest(&bytes) {
            write!(source_hash, "{byte:02x}").unwrap();
        }
        Ok(Self {
            source: source.into(),
            source_kind: kind,
            source_hash,
            root,
            imported_nodes,
        })
    }

    pub(super) fn record(
        &self,
        db: &Connection,
        current: &Snapshot,
        now: i64,
    ) -> Result<(), Error> {
        if self.source_kind == SourceKind::Automatic {
            if current.initialized {
                return Err(Error::Conflict);
            }
            let imported: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM code_repository_imports
                 WHERE source_hash = ? AND status = 'succeeded')",
                [&self.source_hash],
                |row| row.get(0),
            )?;
            if imported {
                return Err(Error::MigrationReview(
                    "A prior import already recorded this source. Review the repository before importing again.",
                ));
            }
        }
        let kind = match self.source_kind {
            SourceKind::Automatic => "automatic",
            SourceKind::Explicit => "explicit",
        };
        db.execute(
            "INSERT INTO code_repository_imports
             (id, source_path, source_hash, source_kind, status, node_count, diagnostics, imported_at)
             VALUES (lower(hex(randomblob(16))), ?, ?, ?, 'succeeded', ?, NULL, ?)",
            params![self.source, self.source_hash, kind, self.imported_nodes as i64, now],
        )?;
        Ok(())
    }
}

impl Snapshot {
    /// Export the committed snapshot in Java Blue's XML format. Runtime IDs,
    /// revisions and import provenance belong to SQLite and never enter XML.
    pub fn export_xml(&self) -> Result<String, Error> {
        xml::encode(&self.root)
    }
}

impl Profile {
    /// Automatic first-run migration. Never replace an initialized repository
    /// or interpret an unreadable Electron sidecar as a fresh start.
    pub fn migrate_legacy(&self) -> Result<Snapshot, Error> {
        self.migrate(false)
    }

    /// Retry the known legacy source in an uninitialized profile. The checked
    /// SQLite session still owns publication, regardless of a stale sidecar.
    pub fn retry_legacy_migration(&self) -> Result<Snapshot, Error> {
        self.migrate(true)
    }

    fn migrate(&self, user_retry: bool) -> Result<Snapshot, Error> {
        let expected = self.load_for_import()?;
        if expected.initialized || !self.legacy_source.try_exists()? {
            return Ok(expected);
        }
        if !user_retry {
            check_sidecar(&self.database.with_file_name(STATE_FILE))?;
            // Record the one automatic attempt without rewriting Electron's
            // sidecar. SQLite remains authoritative once a tree is present.
            let marker = self
                .database
                .with_file_name("blue-code-repository-gpui.attempted");
            if let Some(parent) = marker.parent() {
                fs::create_dir_all(parent)?;
            }
            match File::create_new(&marker) {
                Ok(file) => file.sync_all()?,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    let latest = self.load_for_import()?;
                    if latest.initialized {
                        return Ok(latest);
                    }
                    return Err(Error::MigrationReview(
                        "An automatic migration was already attempted. Retry explicitly to continue.",
                    ));
                }
                Err(e) => return Err(e.into()),
            }
        }
        let prepared = Prepared::read(&self.legacy_source, SourceKind::Automatic)?;
        match self.publish(&expected, &prepared.root, Some(&prepared)) {
            Err(Error::Conflict) => {
                let latest = self.load_for_import()?;
                if latest.initialized {
                    Ok(latest)
                } else {
                    Err(Error::Conflict)
                }
            }
            result => result,
        }
    }

    /// Replace a healthy repository from a user-selected file. The snapshot
    /// must come from the destination, before the file picker/import started.
    pub fn import_xml(&self, expected: &Snapshot, path: &Path) -> Result<Import, Error> {
        let prepared = Prepared::read(path, SourceKind::Explicit)?;
        let snapshot = self.publish(expected, &prepared.root, Some(&prepared))?;
        Ok(Import {
            snapshot,
            imported_nodes: prepared.imported_nodes,
            source_hash: prepared.source_hash,
        })
    }
}

fn read_file(path: &Path, limit: usize) -> Result<Vec<u8>, Error> {
    let meta = fs::metadata(path)?;
    if !meta.is_file() {
        return Err(io::Error::other("Expected a regular Code Repository file.").into());
    }
    let file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > limit as u64 {
        return Err(io::Error::other("Invalid Code Repository file type or size.").into());
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::other("Code Repository file exceeded its size limit.").into());
    }
    Ok(bytes)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MigrationState {
    version: u32,
    migration_state: MigrationResult,
    attempt_status: Attempt,
    last_attempt_at: serde_json::Value,
    source_path: serde_json::Value,
    source_hash: serde_json::Value,
    source_kind: serde_json::Value,
    last_error: serde_json::Value,
    #[serde(rename = "seededDefault")]
    _seeded_default: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum MigrationResult {
    NotStarted,
    Failed,
    Succeeded,
    Skipped,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Attempt {
    Idle,
    InProgress,
    Interrupted,
}

fn check_sidecar(path: &Path) -> Result<(), Error> {
    let unreadable = || {
        Error::MigrationReview(
            "The Code Repository migration state is unreadable. Retry explicitly to continue.",
        )
    };
    let bytes = match read_file(path, MAX_STATE_BYTES) {
        Err(Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(unreadable()),
        Ok(bytes) => bytes,
    };
    let state: MigrationState = serde_json::from_slice(&bytes).map_err(|_| unreadable())?;
    if [
        state.last_attempt_at,
        state.source_path,
        state.source_hash,
        state.last_error,
    ]
    .iter()
    .any(|v| !v.is_null() && !v.is_string())
        || (!state.source_kind.is_null()
            && !matches!(
                state.source_kind.as_str(),
                Some("automatic" | "explicit" | "defaultSeed")
            ))
    {
        return Err(unreadable());
    }
    match (state.version, state.migration_state, state.attempt_status) {
        (1, MigrationResult::NotStarted, Attempt::Idle) => Ok(()),
        (1, _, Attempt::InProgress | Attempt::Interrupted) => Err(Error::MigrationReview(
            "A Code Repository migration may have been interrupted. Retry explicitly to continue.",
        )),
        (1, _, Attempt::Idle) => Err(Error::MigrationReview(
            "The Code Repository has a prior migration record. Retry explicitly to continue.",
        )),
        _ => Err(unreadable()),
    }
}
