//! Multi-process `.startup.sqlite` and `.lease.sqlite` coordination matching
//! `packages/blue-app/src/main/unified-library/startup.ts` and `rust/libraries/helper.ts`.
use super::{
    exchange,
    recovery::{
        assert_failed_library, create_verified_repository_backup, is_sqlite_code,
        preserve_database_files, restore_database_files, same_file_identity,
    },
    repository::Repository,
    schema::read_library_database_version,
    state::MigrationStateStore,
};
use crate::libraries::{Error, Profile};
use rusqlite::{Connection, OpenFlags};
use std::{
    collections::HashSet,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

const SQLITE_BUSY: i32 = 5;
const STARTUP_LOCK_TIMEOUT: Duration = Duration::from_secs(5);
const STARTUP_LOCK_RETRY: Duration = Duration::from_millis(25);

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let base = path.as_os_str();
    let mut out = OsString::with_capacity(base.len() + suffix.len());
    out.push(base);
    out.push(suffix);
    PathBuf::from(out)
}

fn comparable(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) || cfg!(target_os = "macos") {
        text.to_lowercase()
    } else {
        text.into_owned()
    }
}

pub(super) fn validate_profile_paths(profile: &Profile) -> Result<(), Error> {
    for (label, path) in [
        ("library database", &profile.database),
        ("legacy library directory", &profile.legacy),
        ("library migration state", &profile.state),
    ] {
        if !path.is_absolute() {
            return Err(Error::Configuration(format!(
                "{label} requires an absolute path"
            )));
        }
        if path.to_str().is_none() {
            return Err(Error::Configuration(format!(
                "{label} cannot be represented as UTF-8"
            )));
        }
    }
    let databases = [
        profile.database.clone(),
        append_suffix(&profile.database, ".lease.sqlite"),
        append_suffix(&profile.database, ".startup.sqlite"),
    ];
    let mut paths = vec![
        profile.legacy.clone(),
        profile.state.clone(),
        append_suffix(&profile.state, ".tmp"),
    ];
    for db in databases {
        paths.push(db.clone());
        paths.push(append_suffix(&db, "-journal"));
        paths.push(append_suffix(&db, "-wal"));
        paths.push(append_suffix(&db, "-shm"));
    }
    let unique: HashSet<String> = paths.iter().map(|p| comparable(p)).collect();
    if unique.len() != paths.len() {
        return Err(Error::Configuration(
            "Library profile paths must not overlap their companion files.".into(),
        ));
    }
    Ok(())
}

fn open_coord(path: &Path) -> Result<Connection, Error> {
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(super::db_err)?;
    let _ = db.busy_timeout(Duration::ZERO);
    Ok(db)
}

fn lock_for_replacement(db: &Connection, sql: &str) -> Result<(), Error> {
    match db.execute_batch(sql) {
        Ok(()) => Ok(()),
        Err(err) if is_sqlite_code(&err, SQLITE_BUSY) => Err(Error::Rejected(
            "Unified Library recovery is locked by another open or starting library".into(),
        )),
        Err(err) => Err(super::db_err(err)),
    }
}

fn retain_read_lock(lease: &Connection) -> Result<(), Error> {
    lease.execute_batch("BEGIN").map_err(super::db_err)?;
    // Reading the schema acquires the shared file lock even when the database has no tables.
    // Preparing a statement or creating lazy Rows alone does not step SQLite.
    lease
        .query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))
        .map_err(super::db_err)?;
    Ok(())
}

fn lock_startup(coordinator: &Connection, cancelled: &AtomicBool) -> Result<(), Error> {
    let deadline = Instant::now() + STARTUP_LOCK_TIMEOUT;
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        match coordinator.execute_batch("BEGIN IMMEDIATE") {
            Ok(()) => return Ok(()),
            Err(err) if is_sqlite_code(&err, SQLITE_BUSY) => {
                let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                    return Err(Error::Rejected(
                        "Unified Library startup is locked by another process".into(),
                    ));
                };
                if remaining.is_zero() {
                    return Err(Error::Rejected(
                        "Unified Library startup is locked by another process".into(),
                    ));
                }
                thread::sleep(remaining.min(STARTUP_LOCK_RETRY));
            }
            Err(err) => return Err(super::db_err(err)),
        }
    }
}

pub(super) struct StartupOpen {
    pub repository: Repository,
    pub migration_warning: Option<String>,
}

pub(super) fn open_repository(
    profile: &Profile,
    cancelled: &AtomicBool,
    replacement: Option<Option<&Path>>,
) -> Result<StartupOpen, Error> {
    validate_profile_paths(profile)?;
    if cancelled.load(Ordering::Acquire) {
        return Err(Error::Cancelled);
    }
    if let Some(parent) = profile.database.parent() {
        fs::create_dir_all(parent).map_err(Error::Io)?;
    }

    let state_store = MigrationStateStore::new(&profile.state);
    let startup_path = append_suffix(&profile.database, ".startup.sqlite");
    let lease_path = append_suffix(&profile.database, ".lease.sqlite");

    let coordinator = open_coord(&startup_path)?;
    if replacement.is_some() {
        lock_for_replacement(&coordinator, "BEGIN IMMEDIATE")?;
    } else {
        lock_startup(&coordinator, cancelled)?;
    }

    let lease = open_coord(&lease_path)?;
    let journal_mode: String = lease
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .map_err(super::db_err)?;
    if !journal_mode.eq_ignore_ascii_case("delete") {
        return Err(Error::Rejected(
            "Unified Library lease requires SQLite rollback journal mode".into(),
        ));
    }
    if replacement.is_some() {
        lock_for_replacement(&lease, "BEGIN EXCLUSIVE")?;
    } else {
        retain_read_lock(&lease)?;
    }

    let mut preserved = None;
    let mut migration_warning = None;
    let outcome = (|| -> Result<Repository, Error> {
        if let Some(staged_opt) = replacement {
            assert_failed_library(&profile.database)?;
            preserved = Some(preserve_database_files(&profile.database)?);
            if let Some(staged_path) = staged_opt {
                fs::rename(staged_path, &profile.database).map_err(Error::Io)?;
            }
        }

        let mut repository = Repository::open(&profile.database)?;
        if replacement.is_some() {
            let current_state = state_store.load();
            if current_state.legacy_migration_state == "never" {
                state_store.finish_attempt("skipped", "noSources", None, None, None)?;
            }
        } else if let Err(err) =
            exchange::run_automatic_migration(&mut repository, &profile.legacy, &state_store)
        {
            // Individual source transactions may already have committed. Keep them
            // available, and report the failure even if the state file cannot be saved.
            let message = format!("Automatic library migration failed: {err}");
            migration_warning = Some(
                match state_store.finish_attempt(
                    "failed",
                    "pipelineFailure",
                    None,
                    Some(&message),
                    None,
                ) {
                    Ok(_) => message,
                    Err(save) => format!("{message}. Could not save migration state: {save}"),
                },
            );
        }

        if replacement.is_some() {
            // The startup gate excludes new readers and other replacements during downgrade.
            lease.execute_batch("ROLLBACK").map_err(super::db_err)?;
            retain_read_lock(&lease)?;
        }
        repository.hold_lifetime_lease(lease);
        Ok(repository)
    })();

    let repository = match outcome {
        Ok(repo) => repo,
        Err(err) => {
            if let Some(files) = preserved {
                restore_database_files(&profile.database, files);
            }
            return Err(err);
        }
    };
    let migration_warning = migration_warning.or_else(|| {
        let state = state_store.load();
        state.last_error.or_else(|| {
            // Preserve the original attempt record for recovery, as Electron does.
            (state.attempt_status == "interrupted").then(|| {
                "Automatic library migration was interrupted. Review the library before importing any missing sources manually.".into()
            })
        })
    });
    drop(coordinator);

    Ok(StartupOpen {
        repository,
        migration_warning,
    })
}

pub(super) fn recover_library(
    profile: &Profile,
    cancelled: &AtomicBool,
    backup_path: Option<&Path>,
) -> Result<StartupOpen, Error> {
    validate_profile_paths(profile)?;
    if cancelled.load(Ordering::Acquire) {
        return Err(Error::Cancelled);
    }
    let Some(backup_path) = backup_path else {
        return open_repository(profile, cancelled, Some(None));
    };

    if !backup_path.is_absolute() {
        return Err(Error::Configuration(
            "Library file requires an absolute path".into(),
        ));
    }
    let backup_meta = fs::symlink_metadata(backup_path)
        .map_err(|_| Error::Rejected("Select a regular SQLite library backup file.".into()))?;
    if !backup_meta.file_type().is_file() {
        return Err(Error::Rejected(
            "Select a regular SQLite library backup file.".into(),
        ));
    }
    if same_file_identity(&profile.database, backup_path) {
        return Err(Error::Rejected(
            "Select a backup separate from the current library database.".into(),
        ));
    }

    let temp_dir = append_suffix(
        &profile.database,
        &format!(".restore-{}", super::payload::uuid_v4()?),
    );
    fs::create_dir(&temp_dir).map_err(Error::Io)?;
    let result = (|| {
        let staged_path = temp_dir.join("library.sqlite");
        create_verified_repository_backup(backup_path, &staged_path)?;
        {
            let staged = Connection::open_with_flags(
                &staged_path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )
            .map_err(super::db_err)?;
            staged
                .execute_batch("PRAGMA trusted_schema = OFF;")
                .map_err(super::db_err)?;
            read_library_database_version(&staged)?;
        }
        open_repository(profile, cancelled, Some(Some(&staged_path)))
    })();
    let _ = fs::remove_dir_all(&temp_dir);
    result
}
