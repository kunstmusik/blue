//! Recovery copies hold only committed data. A replacement, clean undo or
//! accepted discard invalidates the pending task before releasing its records.
mod cleanup;
mod offer;
mod question;
pub(crate) use question::{
    claim as claim_question, claim_project as claim_project_question, question_pending,
};
mod sidecar;
mod store;
#[cfg(test)]
mod tests;
use crate::project::ProjectEditor;
use gpui_kit::{App, Context, Global, Task};
pub(crate) use offer::{check_backup, discover, discover_then};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use store::Lease;

#[cfg(test)]
pub(crate) use offer::open_backup;
pub(crate) use sidecar::is_backup;

struct Location {
    root: PathBuf,
    scanned: bool,
    checked_folders: std::collections::HashSet<PathBuf>,
    cleanup: Option<Task<()>>,
}
impl Global for Location {}

#[cfg(test)]
pub(crate) fn install_test(root: PathBuf, cx: &mut App) {
    cx.set_global(Location {
        root,
        scanned: false,
        checked_folders: Default::default(),
        cleanup: None,
    });
}

pub(crate) fn install(cx: &mut App) {
    if let Some(directory) = crate::zoom::preferences::config_dir() {
        let root = directory.join("Recovery");
        install_diagnostics(root.clone());
        cx.on_app_quit(|cx| {
            let cleanup = cx.global_mut::<Location>().cleanup.take();
            async move {
                if let Some(cleanup) = cleanup {
                    cleanup.await;
                }
            }
        })
        .detach();
        cx.set_global(Location {
            root,
            scanned: false,
            checked_folders: Default::default(),
            cleanup: None,
        });
    } else {
        eprintln!("Cannot locate Blue recovery directory");
    }
}

// Do not persist payloads, project names, file locations or backtraces. A
// single fixed-size marker replaces the previous one, independent of recovery.
fn panic_marker(root: &Path) -> io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(root)?;
    if !root.symlink_metadata()?.is_dir() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let path = root.join("last-panic.txt");
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let file = crate::atomic_file::stage(&path, |f| {
        writeln!(
            f,
            "Blue {} {} panic at Unix time {seconds}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS
        )
    })?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

fn install_diagnostics(root: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = panic_marker(&root);
        previous(info);
    }));
}

#[derive(Default)]
pub(crate) struct Recovery {
    current: Arc<Mutex<Current>>,
    first: Option<Instant>,
    running: bool,
    pending: Option<Task<()>>,
    original: Option<PathBuf>,
    // Only a selected or checked sibling supplies a Save As suggestion.
    pub(crate) save_hint: Option<PathBuf>,
}

#[derive(Default)]
struct Current {
    ticket: Arc<()>,
    private: Option<Lease>,
    sibling: sidecar::Sidecar,
}

impl Current {
    fn retire_private(&mut self) {
        if let Some(mut old) = self.private.take()
            && old.retire().is_err()
        {
            eprintln!("Could not retire the private recovery copy");
        }
    }

    fn retire(&mut self) {
        self.ticket = Arc::new(());
        self.retire_private();
        if self.sibling.retire().is_err() {
            eprintln!("Project recovery sibling could not be removed safely");
        }
    }
}

struct Snapshot {
    ticket: Arc<()>,
    root: PathBuf,
    original: Option<PathBuf>,
    saved: Option<PathBuf>,
    expected: Option<Arc<str>>,
}

impl Snapshot {
    fn write(self, current: &Mutex<Current>, xml: &str) -> io::Result<()> {
        // An independent lease lets staging and fsync run without blocking Save.
        let private = Lease::create(&self.root).and_then(|lease| {
            let prepared = lease.prepare(self.original.as_deref(), xml)?;
            Ok((lease, prepared))
        });
        let published = private.and_then(|(mut lease, prepared)| {
            // Fresh random name, held lease, not discoverable by other owners.
            let mut state = current
                .lock()
                .map_err(|_| io::Error::other("Recovery is unavailable"))?;
            if !Arc::ptr_eq(&self.ticket, &state.ticket) {
                return Ok(());
            }
            lease.publish(prepared)?;
            let old = state.private.replace(lease);
            drop(state);
            if let Some(mut old) = old {
                old.retire()?;
            }
            Ok(())
        });
        if let Some((path, base)) = self.saved.as_deref().zip(self.expected.as_deref())
            && let Ok(prepared) = sidecar::Sidecar::prepare(path, xml, base)
            && let Ok(mut state) = current.lock()
            && Arc::ptr_eq(&self.ticket, &state.ticket)
        {
            let _ = state.sibling.publish(prepared);
        }
        published
    }
}

impl Recovery {
    #[cfg(test)]
    pub(crate) fn verified_sibling_xml(&self, path: &Path) -> String {
        // Windows excludes other readers while the writer owns the backup.
        // Verify the bytes and file identity through that writer's handle.
        let current = self.current.lock().unwrap();
        current.sibling.verified_xml(path).unwrap().to_owned()
    }

    pub(crate) fn retire(&mut self, cx: &mut App) {
        self.pending = None;
        self.first = None;
        self.running = false;
        // Serialize the ownership handoff with the last publish only. Full
        // byte comparison before unlink belongs on the cleanup worker.
        if !cx.has_global::<Location>() {
            return;
        }
        let Ok(mut current) = self.current.lock() else {
            return;
        };
        let mut retired = std::mem::take(&mut *current);
        drop(current);
        if retired.private.is_none() && !retired.sibling.is_owned() {
            return;
        }
        let previous = cx.global_mut::<Location>().cleanup.take();
        let worker = cx.background_executor().spawn(async move {
            if let Some(previous) = previous {
                previous.await;
            }
            retired.retire();
        });
        cx.global_mut::<Location>().cleanup = Some(worker);
    }
}

impl ProjectEditor {
    pub(crate) fn update_recovery(&mut self, cx: &mut Context<Self>) {
        let Some(location) = cx.try_global::<Location>() else {
            return;
        };
        if !self.history().is_some_and(|h| h.dirty()) {
            self.recovery.retire(cx);
            return;
        }
        // A captured generation owns its write until clean/replaced. Dirty
        // changes queue a fresh follow-up instead of starving a slow writer.
        let first = *self.recovery.first.get_or_insert_with(Instant::now);
        if self.recovery.running {
            return;
        }
        let ticket = Arc::new(());
        let current = self.recovery.current.clone();
        if let Ok(mut state) = current.lock() {
            state.ticket = ticket.clone();
        } else {
            return;
        }
        let saved = self.path().map(Path::to_owned);
        let snapshot = Snapshot {
            ticket: ticket.clone(),
            root: location.root.clone(),
            original: saved.clone().or_else(|| self.recovery.original.clone()),
            saved,
            expected: self.recovery_base(),
        };
        let delay = Duration::from_secs(15)
            .saturating_sub(first.elapsed())
            .min(Duration::from_secs(3));
        self.recovery.pending = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(delay).await;
            let Ok(Some(project)) = weak.update(cx, |editor, _| {
                editor.recovery.first = None;
                editor.recovery.running = true;
                editor.history()?.document().project().cloned()
            }) else {
                return;
            };
            let ok = cx
                .background_executor()
                .spawn(async move {
                    project
                        .checked_save_xml()
                        .map(|xml| snapshot.write(&current, &xml).is_ok())
                })
                .await;
            let _ = weak.update(cx, |editor, cx| {
                if !editor
                    .recovery
                    .current
                    .lock()
                    .is_ok_and(|s| Arc::ptr_eq(&s.ticket, &ticket))
                {
                    return;
                }
                editor.recovery.running = false;
                if let Some(task) = editor.recovery.pending.take() {
                    task.detach();
                }
                if ok.is_err() {
                    editor.protect_invalid_xml();
                }
                if !matches!(ok, Ok(true)) {
                    editor.message =
                        "Could not update the recovery copy. Save your work manually.".into();
                    cx.notify();
                }
                if editor.recovery.first.is_some() {
                    editor.update_recovery(cx);
                }
            });
        }));
    }
}
