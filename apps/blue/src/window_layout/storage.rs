//! Durable storage for `window-layout.json` (`version: 1`) using atomic
//! replacement, bounded regular-file reads, coalesced background writes,
//! quit flush, and monotonic revision tracking.
use super::{FILENAME, Snapshot, parse_snapshot};
use crate::{
    atomic_file,
    preference_warnings::{Preference, Reporter},
};
use gpui_kit::{App, Global};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, LockResult, Mutex, MutexGuard},
    thread::{self, JoinHandle},
};

const MAX_FILE_BYTES: usize = 256 * 1024;

#[derive(Default)]
struct State {
    snapshot: Snapshot,
    revision: u64,
    window_revisions: [u64; 2],
    writer: Option<Writer>,
}

impl Global for State {}

pub(crate) fn install(cx: &mut App, directory: Option<PathBuf>) {
    if cx.has_global::<State>() {
        if let Some(worker) = stop(cx) {
            join(worker);
        }
    } else {
        cx.on_app_quit(|cx| {
            let worker = stop(cx);
            let executor = cx.background_executor().clone();
            async move {
                if let Some(worker) = worker {
                    executor.spawn(async move { join(worker) }).await;
                }
            }
        })
        .detach();
    }

    let state = if let Some(directory) = directory {
        let path = directory.join(FILENAME);
        let snapshot = match read(&path) {
            Ok(bytes) => parse_snapshot(&bytes).unwrap_or_else(|| {
                eprintln!(
                    "Ignoring unreadable or incompatible window layout from {}",
                    path.display()
                );
                Snapshot::default()
            }),
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    eprintln!("Cannot read window layout from {}: {error}", path.display());
                }
                Snapshot::default()
            }
        };
        let writer = Writer::start(directory, Reporter::get(cx))
            .inspect_err(|error| eprintln!("Cannot start window layout writer: {error}"))
            .ok();
        State {
            snapshot,
            revision: 0,
            window_revisions: [0; 2],
            writer,
        }
    } else {
        State::default()
    };
    cx.set_global(state);
}

pub(crate) fn enabled(cx: &App) -> bool {
    cx.has_global::<State>()
}

pub(crate) fn revision(cx: &App) -> u64 {
    cx.try_global::<State>().map_or(0, |s| s.revision)
}

pub(super) fn window_revision(key: super::WindowKey, cx: &App) -> u64 {
    cx.try_global::<State>()
        .map_or(0, |s| s.window_revisions[key as usize])
}

pub(crate) fn snapshot(cx: &App) -> Option<Snapshot> {
    Some(cx.try_global::<State>()?.snapshot.clone())
}

/// Mutate the snapshot if `expected_revision` matches (or is `None`),
/// increment the revision counter, and queue an atomic background write.
pub(crate) fn update(
    expected_revision: Option<u64>,
    cx: &mut App,
    mutate: impl FnOnce(&mut Snapshot),
) -> Option<u64> {
    if !enabled(cx) {
        return None;
    }
    let reporter = Reporter::get(cx);
    let state = cx.global_mut::<State>();
    if let Some(expected) = expected_revision
        && state.revision != expected
    {
        return None;
    }
    let mut next = state.snapshot.clone();
    mutate(&mut next);
    if next == state.snapshot {
        return Some(state.revision);
    }
    let Ok(bytes) = serde_json::to_vec(&next) else {
        reporter.published(Preference::Windows, false);
        return None;
    };
    if bytes.len() > MAX_FILE_BYTES {
        reporter.published(Preference::Windows, false);
        return None;
    }
    if state
        .writer
        .as_ref()
        .is_none_or(|writer| !writer.queue.save(bytes.into()))
    {
        reporter.published(Preference::Windows, false);
    }
    state.revision += 1;
    if next.windows.main != state.snapshot.windows.main {
        state.window_revisions[super::WindowKey::Main as usize] = state.revision;
    }
    if next.windows.settings != state.snapshot.windows.settings {
        state.window_revisions[super::WindowKey::Settings as usize] = state.revision;
    }
    state.snapshot = next;
    Some(state.revision)
}

pub(crate) fn reset(cx: &mut App) {
    if !enabled(cx) {
        return;
    }
    let reporter = Reporter::get(cx);
    let state = cx.global_mut::<State>();
    // Reset in a Source or Preview window leaves the legacy project file intact.
    let next = Snapshot {
        legacy_score_consumed: true,
        ..Snapshot::default()
    };
    if !serde_json::to_vec(&next).is_ok_and(|bytes| {
        state
            .writer
            .as_ref()
            .is_some_and(|writer| writer.queue.save(bytes.into()))
    }) {
        reporter.published(Preference::Windows, false);
    }
    state.snapshot = next;
    state.revision += 1;
    state.window_revisions.fill(state.revision);
}

#[cfg(test)]
pub(crate) fn flush(cx: &App) {
    if let Some(writer) = cx.try_global::<State>().and_then(|s| s.writer.as_ref()) {
        writer.queue.flush();
    }
}

fn read(path: &Path) -> io::Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular layout file",
        ));
    }
    if metadata.len() > MAX_FILE_BYTES as u64 {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(too_large());
    }
    Ok(bytes)
}

fn too_large() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "window layout exceeds the byte limit",
    )
}

fn replace(directory: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    let path = directory.join(FILENAME);
    atomic_file::stage(&path, |file| file.write_all(bytes))?.persist(path)?;
    Ok(())
}

fn stop(cx: &mut App) -> Option<JoinHandle<()>> {
    cx.global_mut::<State>().writer.take()?.stop()
}

fn join(worker: JoinHandle<()>) {
    if worker.join().is_err() {
        eprintln!("Window layout writer stopped unexpectedly");
    }
}

#[derive(Default)]
struct Queue {
    state: Mutex<Pending>,
    ready: Condvar,
}

#[derive(Default)]
struct Pending {
    bytes: Option<Arc<[u8]>>,
    closed: bool,
    #[cfg(test)]
    writing: bool,
}

impl Queue {
    fn wait_while(
        &self,
        predicate: impl FnMut(&mut Pending) -> bool,
    ) -> LockResult<MutexGuard<'_, Pending>> {
        self.ready.wait_while(self.state.lock()?, predicate)
    }

    fn save(&self, bytes: Arc<[u8]>) -> bool {
        let accepted = if let Ok(mut pending) = self.state.lock()
            && !pending.closed
        {
            pending.bytes = Some(bytes);
            true
        } else {
            false
        };
        self.ready.notify_all();
        accepted
    }

    fn close(&self) {
        if let Ok(mut pending) = self.state.lock() {
            pending.closed = true;
        }
        self.ready.notify_all();
    }

    #[cfg(test)]
    fn flush(&self) {
        drop(self.wait_while(|pending| pending.writing || pending.bytes.is_some()));
    }
}

struct Writer {
    queue: Arc<Queue>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    fn start(directory: PathBuf, reporter: Reporter) -> io::Result<Self> {
        let queue = Arc::new(Queue::default());
        let pending = queue.clone();
        let thread = thread::Builder::new()
            .name("window-layout".into())
            .spawn(move || {
                run(&pending, |bytes| {
                    reporter.published(Preference::Windows, replace(&directory, bytes).is_ok());
                });
            })?;
        Ok(Self {
            queue,
            thread: Some(thread),
        })
    }

    fn stop(&mut self) -> Option<JoinHandle<()>> {
        let thread = self.thread.take()?;
        self.queue.close();
        Some(thread)
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        drop(self.stop());
    }
}

fn run(queue: &Queue, mut write: impl FnMut(&[u8])) {
    loop {
        let Ok(mut pending) =
            queue.wait_while(|pending| !pending.closed && pending.bytes.is_none())
        else {
            eprintln!("Window layout writer stopped: layout queue poisoned");
            return;
        };
        let Some(bytes) = pending.bytes.take() else {
            return;
        };
        #[cfg(test)]
        {
            pending.writing = true;
        }
        drop(pending);
        write(&bytes);
        #[cfg(test)]
        {
            if let Ok(mut pending) = queue.state.lock() {
                pending.writing = false;
            }
            queue.ready.notify_all();
        }
    }
}
