//! Database preservation, rollback, backup verification, and failed-store guards
//! matching `packages/blue-app/src/main/sqlite-recovery-files.ts`,
//! `packages/blue-app/src/main/unified-library/recovery.ts`, and `rust/libraries/recovery.ts`.
use super::{
    payload::uuid_v4,
    schema::{SchemaError, read_library_database_version},
};
use crate::libraries::Error;
use rusqlite::{Connection, OpenFlags, backup::Backup};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SQLITE_CORRUPT: i32 = 11;
const SQLITE_NOT_ADB: i32 = 26;

pub(super) struct PreservedFile {
    original: PathBuf,
    preserved: PathBuf,
}

pub(super) fn companion_files(database_path: &Path) -> Vec<PathBuf> {
    let base = database_path.as_os_str();
    ["", "-wal", "-shm", "-journal"]
        .into_iter()
        .map(|suffix| {
            let mut path = OsString::with_capacity(base.len() + suffix.len());
            path.push(base);
            path.push(suffix);
            PathBuf::from(path)
        })
        .collect()
}

pub(super) fn preserve_database_files(database_path: &Path) -> Result<Vec<PreservedFile>, Error> {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let suffix = format!(".failed-{ms}-{}", uuid_v4()?);
    let base = database_path.as_os_str();
    let mut preserved: Vec<PreservedFile> = Vec::new();
    for ext in ["", "-wal", "-shm", "-journal"] {
        let mut original = OsString::with_capacity(base.len() + ext.len());
        original.push(base);
        original.push(ext);
        let original = PathBuf::from(original);
        if !original.exists() {
            continue;
        }
        let mut target = OsString::with_capacity(base.len() + suffix.len() + ext.len());
        target.push(base);
        target.push(&suffix);
        target.push(ext);
        let target = PathBuf::from(target);
        if let Err(err) = fs::rename(&original, &target) {
            for item in preserved.into_iter().rev() {
                if item.preserved.exists() && !item.original.exists() {
                    let _ = fs::rename(&item.preserved, &item.original);
                }
            }
            return Err(Error::Io(err));
        }
        preserved.push(PreservedFile {
            original,
            preserved: target,
        });
    }
    Ok(preserved)
}

pub(super) fn restore_database_files(database_path: &Path, preserved: Vec<PreservedFile>) {
    for path in companion_files(database_path) {
        if path.exists() {
            let _ = fs::remove_file(&path);
        }
    }
    for item in preserved {
        if item.preserved.exists() && !item.original.exists() {
            let _ = fs::rename(&item.preserved, &item.original);
        }
    }
}

pub(super) fn is_sqlite_code(error: &rusqlite::Error, code: i32) -> bool {
    error
        .sqlite_extended_error_code()
        .is_some_and(|extended| (extended & 0xff) == code)
}

pub(super) fn assert_failed_library(database_path: &Path) -> Result<(), Error> {
    let meta = fs::symlink_metadata(database_path).map_err(|_| {
        Error::Rejected(
            "There is no damaged library file to replace. Retry opening the library.".into(),
        )
    })?;
    if !meta.file_type().is_file() {
        return Err(Error::Rejected(
            "There is no damaged library file to replace. Retry opening the library.".into(),
        ));
    }
    let db = match Connection::open_with_flags(
        database_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) {
        Ok(db) => db,
        Err(err) if is_sqlite_code(&err, SQLITE_NOT_ADB) => return Ok(()),
        Err(err) => return Err(super::db_err(err)),
    };
    let _ = db.busy_timeout(Duration::ZERO);
    if let Err(err) = db.execute_batch("PRAGMA trusted_schema = OFF;") {
        if is_sqlite_code(&err, SQLITE_NOT_ADB) {
            return Ok(());
        }
        return Err(super::db_err(err));
    }
    match read_library_database_version(&db) {
        Ok(version) if version > 0 => match db
            .query_row("PRAGMA quick_check", [], |row| row.get::<_, String>(0))
        {
            Ok(status) if status == "ok" => Err(Error::Rejected(
                "The Unified Library can be opened. Retry opening it before recovery.".into(),
            )),
            Ok(_) => Ok(()),
            Err(err)
                if is_sqlite_code(&err, SQLITE_CORRUPT) || is_sqlite_code(&err, SQLITE_NOT_ADB) =>
            {
                Ok(())
            }
            Err(err) => Err(super::db_err(err)),
        },
        Ok(_) => Err(Error::Rejected(
            "The Unified Library can be opened. Retry opening it before recovery.".into(),
        )),
        Err(SchemaError::MissingStoreState) => Ok(()),
        Err(SchemaError::Other(err)) => {
            let msg = err.to_string().to_lowercase();
            if msg.contains("not a database") || msg.contains("file is not a database") {
                Ok(())
            } else {
                Err(err)
            }
        }
    }
}

pub(super) fn verify_repository_backup(backup_path: &Path) -> bool {
    if !backup_path.is_file() {
        return false;
    }
    let Ok(db) = Connection::open_with_flags(
        backup_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return false;
    };
    if db.execute_batch("PRAGMA trusted_schema = OFF;").is_err() {
        return false;
    }
    let ok = db
        .query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))
        .is_ok_and(|value| value == "ok");
    if !ok {
        return false;
    }
    db.query_row(
        "SELECT content_revision FROM library_store_state WHERE singleton_id = 1",
        [],
        |row| row.get::<_, i64>(0),
    )
    .is_ok_and(|rev| rev >= 0)
}

pub(super) fn create_verified_repository_backup(
    database_path: &Path,
    backup_path: &Path,
) -> Result<(), Error> {
    let source = Connection::open_with_flags(
        database_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(super::db_err)?;
    let mut dest = Connection::open_with_flags(
        backup_path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(super::db_err)?;
    {
        let backup = Backup::new(&source, &mut dest).map_err(super::db_err)?;
        backup
            .run_to_completion(100, Duration::from_millis(10), None)
            .map_err(super::db_err)?;
    }
    drop(dest);
    drop(source);
    if !verify_repository_backup(backup_path) {
        return Err(Error::Rejected(
            "Repository backup failed integrity verification".into(),
        ));
    }
    Ok(())
}

pub(super) fn same_file_identity(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(ma), Ok(mb)) = (fs::symlink_metadata(a), fs::symlink_metadata(b)) {
            return ma.dev() == mb.dev() && ma.ino() == mb.ino();
        }
        false
    }
    #[cfg(not(unix))]
    {
        match (fs::canonicalize(a), fs::canonicalize(b)) {
            (Ok(ca), Ok(cb)) => {
                ca.to_string_lossy().to_lowercase() == cb.to_string_lossy().to_lowercase()
            }
            _ => false,
        }
    }
}
