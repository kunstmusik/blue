use super::super::worker::Source;
use blue_host::libraries::{
    Client, Error, ExportPreview, ExportScope, ImportPreview, ImportResult, RecoveryAction,
};
use gpui_kit::{BackgroundExecutor, Task};
#[cfg(test)]
use std::time::Duration;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

#[cfg(test)]
const TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub(super) enum Recovery {
    Retry,
    Fresh,
    Restore(PathBuf),
}

pub(super) enum Job {
    Directory(PathBuf),
    ImportReview(Vec<PathBuf>),
    ExportReview(ExportScope, PathBuf),
    Import(String, BTreeMap<String, String>),
    Export(String),
    Recover(Recovery),
}

pub(super) enum Outcome {
    ImportReview(ImportPreview),
    ExportReview(ExportPreview),
    Imported(ImportResult),
    Exported,
    Recovered,
}

/// The worker owns its separate connection across review and publication.
/// Retiring the modal cancels pending requests and releases the client off the UI thread.
pub(super) struct Worker {
    source: Source,
    executor: BackgroundExecutor,
    client: Arc<Mutex<Option<Client>>>,
    cancelled: Arc<AtomicBool>,
}

impl Worker {
    pub(super) fn new(source: Source, executor: BackgroundExecutor) -> Self {
        Self {
            source,
            executor,
            client: Arc::default(),
            cancelled: Arc::default(),
        }
    }

    pub(super) fn run(&self, job: Job) -> Task<Result<Outcome, Error>> {
        let executor = self.executor.clone();
        let slot = Arc::clone(&self.client);
        let cancelled = Arc::clone(&self.cancelled);
        let source = self.source.clone();
        executor.spawn(async move {
            let mut slot = slot.lock().map_err(|_| Error::Closed)?;
            run(&source, &mut slot, job, cancelled)
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        let client = Arc::clone(&self.client);
        self.executor
            .spawn(async move {
                if let Ok(mut slot) = client.lock() {
                    slot.take();
                }
            })
            .detach();
    }
}

fn run(
    source: &Source,
    slot: &mut Option<Client>,
    job: Job,
    cancelled: Arc<AtomicBool>,
) -> Result<Outcome, Error> {
    if cancelled.load(Ordering::Acquire) {
        return Err(Error::Cancelled);
    }
    if let Job::Recover(recovery) = job {
        let action = match &recovery {
            Recovery::Retry => RecoveryAction::Retry,
            Recovery::Fresh => RecoveryAction::Fresh,
            Recovery::Restore(path) => RecoveryAction::Restore(path),
        };
        let (client, _) = match source {
            #[cfg(not(test))]
            Source::User => Client::recover_native(
                &blue_host::libraries::Profile::electron()?,
                cancelled,
                action,
            )?,
            #[cfg(test)]
            Source::Native(profile) => Client::recover_native(profile, cancelled, action)?,
            #[cfg(test)]
            Source::Disposable { runtime, profile } => {
                Client::recover(runtime, profile, TIMEOUT, cancelled, action)?
            }
        };
        // A validated successful replacement is independent of the close
        // handshake. Drop still retires and reaps this temporary helper.
        drop(client);
        return Ok(Outcome::Recovered);
    }
    let job = match job {
        Job::Directory(path) => {
            let mut paths = Vec::new();
            for name in [
                "userInstrumentLibrary.xml",
                "udoLibrary.xml",
                "soundObjectLibrary.xml",
                "effectsLibrary.xml",
            ] {
                let file = path.join(name);
                if file.try_exists().map_err(Error::Io)? {
                    paths.push(file)
                }
            }
            if paths.is_empty() {
                return Err(Error::Rejected(
                    "No Java library files were found in this folder.".into(),
                ));
            }
            Job::ImportReview(paths)
        }
        job => job,
    };
    if slot.is_none() && matches!(&job, Job::ImportReview(_) | Job::ExportReview(..)) {
        *slot = Some(source.open(cancelled)?);
    }
    let client = slot.as_mut().ok_or(Error::Closed)?;
    match job {
        Job::ImportReview(paths) => client.preview_import(&paths).map(Outcome::ImportReview),
        Job::ExportReview(scope, path) => client
            .preview_export(scope, &path)
            .map(Outcome::ExportReview),
        Job::Import(token, choices) => client.apply_import(&token, &choices).map(Outcome::Imported),
        Job::Export(token) => client.apply_export(&token).map(|()| Outcome::Exported),
        Job::Directory(_) | Job::Recover(_) => unreachable!("recovery uses a separate helper"),
    }
}
