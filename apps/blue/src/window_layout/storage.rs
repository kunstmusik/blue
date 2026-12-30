//! Durable storage for `window-layout.json` (`version: 1`) using atomic
//! replacement, bounded regular-file reads, coalesced background writes,
//! quit flush, and monotonic revision tracking.
use super::{FILENAME, Snapshot, parse_snapshot};
use crate::{
    layout_storage::{self, MAX_FILE_BYTES, Restore, Writer},
    preference_warnings::{Preference, Reporter},
};
use gpui_kit::{App, Global};
use std::{io, path::PathBuf, thread::JoinHandle};

#[derive(Default)]
struct State {
    snapshot: Snapshot,
    restore: Restore,
    revision: u64,
    window_revisions: [u64; 2],
    writer: Option<Writer<1>>,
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
        let mut restore = Restore::Ready;
        let snapshot = match layout_storage::read(&path, "window layout exceeds the byte limit") {
            Ok(bytes) => parse_snapshot(&bytes).unwrap_or_else(|| {
                restore.reject();
                eprintln!(
                    "Ignoring unreadable or incompatible window layout from {}",
                    path.display()
                );
                Snapshot::default()
            }),
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    restore.reject();
                    eprintln!("Cannot read window layout from {}: {error}", path.display());
                }
                Snapshot::default()
            }
        };
        let writer = Writer::start(
            "window-layout",
            directory,
            Reporter::get(cx),
            [(FILENAME, Preference::Windows)],
        )
        .inspect_err(|error| eprintln!("Cannot start window layout writer: {error}"))
        .ok();
        State {
            snapshot,
            restore,
            revision: 0,
            window_revisions: [0; 2],
            writer,
        }
    } else {
        State::default()
    };
    cx.set_global(state);
}

pub(crate) fn take_restore_warning(cx: &mut App) -> bool {
    enabled(cx) && cx.global_mut::<State>().restore.take_warning()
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
    if state.restore == Restore::Ready
        && state
            .writer
            .as_ref()
            .is_none_or(|writer| !writer.save(0, bytes.into()))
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
    state.restore = Restore::Ready;
    // Reset in a Source or Preview window leaves the legacy project file intact.
    let next = Snapshot {
        legacy_score_consumed: true,
        ..Snapshot::default()
    };
    if !serde_json::to_vec(&next).is_ok_and(|bytes| {
        state
            .writer
            .as_ref()
            .is_some_and(|writer| writer.save(0, bytes.into()))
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
        writer.flush();
    }
}

fn stop(cx: &mut App) -> Option<JoinHandle<()>> {
    cx.global_mut::<State>().writer.take()?.stop()
}

fn join(worker: JoinHandle<()>) {
    if worker.join().is_err() {
        eprintln!("Window layout writer stopped unexpectedly");
    }
}
