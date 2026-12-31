//! Migration state persistence matching `packages/blue-app/src/main/unified-library/migration-state-store.ts`.
use super::payload::iso_now;
use crate::libraries::Error;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MigrationStateDocument {
    pub version: u32,
    pub legacy_migration_state: String,
    pub attempt_status: String,
    pub last_attempt_at: Option<String>,
    pub last_import_batch_id: Option<String>,
    pub last_result_kind: String,
    pub last_error: Option<String>,
    pub known_backups: Vec<serde_json::Value>,
}

impl Default for MigrationStateDocument {
    fn default() -> Self {
        Self {
            version: 1,
            legacy_migration_state: "never".into(),
            attempt_status: "idle".into(),
            last_attempt_at: None,
            last_import_batch_id: None,
            last_result_kind: "none".into(),
            last_error: None,
            known_backups: Vec::new(),
        }
    }
}

impl MigrationStateDocument {
    fn is_valid(&self) -> bool {
        self.version == 1
            && matches!(
                self.legacy_migration_state.as_str(),
                "never" | "completed" | "skipped" | "failed"
            )
            && matches!(
                self.attempt_status.as_str(),
                "idle" | "inProgress" | "interrupted"
            )
            && matches!(
                self.last_result_kind.as_str(),
                "none" | "complete" | "partial" | "noSources" | "pipelineFailure"
            )
    }

    pub(super) fn should_run_automatic_migration(&self, item_count: u64) -> bool {
        item_count == 0 && self.legacy_migration_state == "never" && self.attempt_status == "idle"
    }
}

pub(super) struct MigrationStateStore {
    file_path: PathBuf,
}

impl MigrationStateStore {
    pub(super) fn new(file_path: &Path) -> Self {
        Self {
            file_path: file_path.to_owned(),
        }
    }

    pub(super) fn load(&self) -> MigrationStateDocument {
        if !self.file_path.exists() {
            return MigrationStateDocument::default();
        }
        let result = fs::read_to_string(&self.file_path)
            .map_err(|err| err.to_string())
            .and_then(|text| {
                let parsed: MigrationStateDocument =
                    serde_json::from_str(&text).map_err(|err| err.to_string())?;
                if !parsed.is_valid() {
                    return Err("Unsupported migration state document".into());
                }
                Ok(parsed)
            });
        match result {
            Ok(mut doc) => {
                if doc.attempt_status == "inProgress" {
                    doc.attempt_status = "interrupted".into();
                }
                doc
            }
            Err(message) => {
                let err_text = format!("Migration state is unreadable: {message}");
                MigrationStateDocument {
                    legacy_migration_state: "failed".into(),
                    last_result_kind: "pipelineFailure".into(),
                    last_error: Some(truncate_chars(&err_text, 1000)),
                    ..MigrationStateDocument::default()
                }
            }
        }
    }

    pub(super) fn write(&self, doc: &MigrationStateDocument) -> Result<(), Error> {
        if let Some(parent) = self.file_path.parent() {
            fs::create_dir_all(parent).map_err(Error::Io)?;
        }
        let mut temp_os = self.file_path.as_os_str().to_owned();
        temp_os.push(".tmp");
        let temp_path = PathBuf::from(temp_os);

        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp_path).map_err(Error::Io)?;
        let mut body = serde_json::to_string_pretty(doc)
            .map_err(|err| Error::Rejected(format!("Could not encode migration state: {err}")))?;
        body.push('\n');
        file.write_all(body.as_bytes()).map_err(Error::Io)?;
        file.sync_all().map_err(Error::Io)?;
        drop(file);
        fs::rename(&temp_path, &self.file_path).map_err(Error::Io)?;
        if let Some(parent) = self.file_path.parent()
            && let Ok(dir) = fs::File::open(parent)
        {
            let _ = dir.sync_all();
        }
        Ok(())
    }

    pub(super) fn begin_attempt(&self, at: &str) -> Result<MigrationStateDocument, Error> {
        let mut next = self.load();
        next.attempt_status = "inProgress".into();
        next.last_attempt_at = Some(at.to_owned());
        next.last_error = None;
        self.write(&next)?;
        Ok(next)
    }

    pub(super) fn finish_attempt(
        &self,
        state: &str,
        result_kind: &str,
        batch_id: Option<&str>,
        error: Option<&str>,
        at: Option<&str>,
    ) -> Result<MigrationStateDocument, Error> {
        let mut next = self.load();
        next.legacy_migration_state = state.to_owned();
        next.attempt_status = "idle".into();
        next.last_attempt_at = Some(at.map_or_else(iso_now, str::to_owned));
        next.last_import_batch_id = batch_id.map(str::to_owned);
        next.last_result_kind = result_kind.to_owned();
        next.last_error = error.map(|msg| truncate_chars(msg, 1000));
        self.write(&next)?;
        Ok(next)
    }
}

pub(super) fn truncate_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}
