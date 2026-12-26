//! App-owned history of successful editable project opens and saves.
mod storage;
mod worker;

/// The between-process lock that guards a shared settings file.
pub(crate) use storage::lock;

use crate::preference_warnings::{Preference, Reporter};
use gpui_kit::{App, Context, Global, SharedString, Task};
use std::{
    collections::{HashMap, VecDeque},
    ffi::OsStr,
    path::{Path, PathBuf},
};
use worker::{Batch, Writer};

pub(crate) const LIMIT: usize = 10;

#[derive(Default)]
enum Persistence {
    #[default]
    Memory,
    Unavailable,
    Disk(Writer),
}

#[derive(Default)]
pub(crate) struct RecentProjects {
    paths: Vec<PathBuf>,
    confirmed: Vec<PathBuf>,
    pending: VecDeque<Pending>,
    persistence: Persistence,
    monitor: Option<Task<()>>,
    reporter: Reporter,
}

impl Global for RecentProjects {}

type OnForgetError = Box<dyn FnOnce(&mut App)>;

struct Pending {
    operation: Operation,
    on_error: Option<OnForgetError>,
}

impl RecentProjects {
    fn at(path: PathBuf, reporter: Reporter) -> Self {
        let paths = storage::load_or_empty(&path).unwrap_or_else(|error| {
            eprintln!(
                "Cannot read recent projects from {}: {error}",
                path.display()
            );
            Vec::new()
        });
        let persistence = match Writer::start(path) {
            Ok(writer) => Persistence::Disk(writer),
            Err(error) => {
                eprintln!("Cannot start recent projects writer: {error}");
                Persistence::Unavailable
            }
        };
        Self {
            confirmed: paths.clone(),
            paths,
            persistence,
            reporter,
            ..Self::default()
        }
    }

    fn complete(&mut self, result: Option<Batch>) -> Vec<OnForgetError> {
        let mut errors = Vec::new();
        let (count, outcome) = match result {
            Some(batch) => (batch.count, Some(batch.result)),
            None => (self.pending.len(), None),
        };
        match outcome {
            Some(Ok(paths)) => {
                self.reporter.published(Preference::RecentProjects, true);
                self.confirmed = paths;
                self.pending.drain(..count);
            }
            failed => {
                if let Some(Err(storage::MergeError {
                    before: Some(paths),
                    ..
                })) = failed
                {
                    // Keep edits from another instance even if this batch could
                    // read the current file but could not publish a replacement.
                    self.confirmed = paths;
                }
                for pending in self.pending.drain(..count) {
                    if matches!(pending.operation, Operation::Record(_)) {
                        // Forget and Clear already have their own rollback prompts.
                        self.reporter.published(Preference::RecentProjects, false);
                        pending.operation.apply(&mut self.confirmed);
                    } else if let Some(report) = pending.on_error {
                        errors.push(report);
                    }
                }
            }
        }
        // A completed batch may include other processes' edits. Replay work
        // accepted since that batch so an old snapshot cannot overwrite it.
        self.paths.clone_from(&self.confirmed);
        for pending in &self.pending {
            pending.operation.apply(&mut self.paths);
        }
        errors
    }
}

#[derive(Clone)]
enum Operation {
    Record(PathBuf),
    Forget(PathBuf),
    Clear,
}

impl Operation {
    fn path(&self) -> Option<&Path> {
        match self {
            Self::Record(path) | Self::Forget(path) => Some(path),
            Self::Clear => None,
        }
    }

    fn apply(&self, paths: &mut Vec<PathBuf>) -> bool {
        match self {
            Self::Record(path) => {
                match position(paths, path) {
                    Some(0) => return false,
                    Some(index) => {
                        paths.remove(index);
                    }
                    None => {}
                }
                paths.insert(0, path.clone());
                paths.truncate(LIMIT);
            }
            Self::Forget(path) => {
                let Some(index) = position(paths, path) else {
                    return false;
                };
                paths.remove(index);
            }
            Self::Clear => {
                if paths.is_empty() {
                    return false;
                }
                paths.clear();
            }
        }
        true
    }
}

pub(crate) fn install(cx: &mut App) {
    if let Some(directory) = crate::zoom::preferences::config_dir() {
        install_at(directory.join("recent-projects"), cx);
    } else {
        eprintln!("Cannot locate user configuration directory for recent projects");
        cx.set_global(RecentProjects {
            persistence: Persistence::Unavailable,
            reporter: Reporter::get(cx),
            ..RecentProjects::default()
        });
    }
    drain_on_quit(cx);
    crate::menus::sync_recents(cx);
}

fn drain_on_quit(cx: &mut App) {
    cx.on_app_quit(|cx| {
        let worker = take_writer(cx).map(Writer::close);
        let executor = cx.background_executor().clone();
        async move {
            if let Some(worker) = worker {
                // Allow GPUI's normal shutdown grace period to bound the wait.
                executor.spawn(async move { worker::join(worker) }).await;
            }
        }
    })
    .detach();
}

fn take_writer(cx: &mut App) -> Option<Writer> {
    if !cx.has_global::<RecentProjects>() {
        return None;
    }
    let recents = cx.global_mut::<RecentProjects>();
    drop(recents.monitor.take());
    // No new operations can enter the queue after the writer is taken.
    match std::mem::replace(&mut recents.persistence, Persistence::Unavailable) {
        Persistence::Disk(writer) => Some(writer),
        Persistence::Memory | Persistence::Unavailable => None,
    }
}

fn finish_writes(cx: &mut App) {
    // A reload must see the preceding worker's writes before opening the file.
    if let Some(writer) = take_writer(cx) {
        worker::join(writer.close());
    }
}

pub(crate) fn install_at(path: PathBuf, cx: &mut App) {
    finish_writes(cx);
    cx.set_global(RecentProjects::at(path, Reporter::get(cx)));
    crate::menus::sync_recents(cx);
}

/// A welcome window can stay open while another window opens or saves a project.
pub(crate) fn observe<T: 'static>(cx: &mut Context<T>) {
    cx.observe_global::<RecentProjects>(|_, cx| cx.notify())
        .detach();
}

pub(crate) fn paths(cx: &App) -> &[PathBuf] {
    cx.try_global::<RecentProjects>()
        .map_or(&[], |recents| recents.paths.as_slice())
}

pub(crate) fn record(path: &Path, cx: &mut App) {
    update(Operation::Record(path.to_owned()), None, cx);
}

pub(crate) fn forget(path: &Path, cx: &mut App, on_error: impl FnOnce(&mut App) + 'static) {
    update(
        Operation::Forget(path.to_owned()),
        Some(Box::new(on_error)),
        cx,
    );
}

pub(crate) fn clear(cx: &mut App, on_error: impl FnOnce(&mut App) + 'static) {
    update(Operation::Clear, Some(Box::new(on_error)), cx);
}

// Keep one-line labels distinct even for names containing newlines or
// non-Unicode bytes. File operations always retain the original native path.
pub(crate) fn path_label(name: &OsStr) -> SharedString {
    match name.to_str() {
        Some(s) if !s.chars().any(char::is_control) => s.to_owned().into(),
        _ => format!("{name:?}").into(),
    }
}

pub(crate) fn menu_labels(paths: &[PathBuf]) -> Vec<SharedString> {
    let bases: Vec<SharedString> = paths
        .iter()
        .map(|path| {
            path.file_name()
                .map(path_label)
                .unwrap_or_else(|| path_label(path.as_os_str()))
        })
        .collect();
    let mut base_counts = HashMap::<&str, usize>::new();
    for base in &bases {
        *base_counts.entry(base.as_ref()).or_default() += 1;
    }
    let tentative: Vec<SharedString> = paths
        .iter()
        .zip(&bases)
        .map(|(path, base)| {
            if base_counts.get(base.as_ref()).copied().unwrap_or(0) > 1 {
                let parent = path
                    .parent()
                    .map(|p| path_label(p.as_os_str()))
                    .unwrap_or_default();
                SharedString::from(format!("{base} — {parent}"))
            } else {
                base.clone()
            }
        })
        .collect();
    let mut tentative_counts = HashMap::<&str, usize>::new();
    for label in &tentative {
        *tentative_counts.entry(label.as_ref()).or_default() += 1;
    }
    paths
        .iter()
        .zip(bases.iter().zip(&tentative))
        .map(|(path, (base, label))| {
            if tentative_counts.get(label.as_ref()).copied().unwrap_or(0) > 1 {
                SharedString::from(format!("{base} — {}", path_label(path.as_os_str())))
            } else {
                label.clone()
            }
        })
        .collect()
}

fn update(operation: Operation, on_error: Option<OnForgetError>, cx: &mut App) {
    if let Some(path) = operation.path()
        && !is_project_path(path)
    {
        return;
    }
    if !cx.has_global::<RecentProjects>() {
        return;
    }
    let recents = cx.global_mut::<RecentProjects>();
    if matches!(recents.persistence, Persistence::Memory) {
        operation.apply(&mut recents.paths);
        return;
    }
    if let Some(path) = operation.path()
        && storage::validate(path).is_err()
    {
        if let Some(report) = on_error {
            cx.defer(report);
        } else {
            recents
                .reporter
                .published(Preference::RecentProjects, false);
        }
        return;
    }
    let results = {
        if let Persistence::Disk(writer) = &recents.persistence
            && writer.send(operation.clone())
        {
            writer.results.clone()
        } else {
            // Disconnection means the queued completions may never arrive. Keep
            // the latest in-memory records after consuming failed older work.
            let errors = recents.complete(None);
            recents.persistence = Persistence::Unavailable;
            drop(recents.monitor.take());
            if on_error.is_none() {
                recents
                    .reporter
                    .published(Preference::RecentProjects, false);
                operation.apply(&mut recents.confirmed);
                operation.apply(&mut recents.paths);
            }
            // A call from a window event must finish before the error can use
            // that same window to present a prompt.
            for report in errors.into_iter().chain(on_error) {
                cx.defer(report);
            }
            return;
        }
    };
    operation.apply(&mut recents.paths);
    recents.pending.push_back(Pending {
        operation,
        on_error,
    });
    if recents.monitor.is_none() {
        let task = cx.spawn(async move |cx| {
            loop {
                let results = results.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move { results.lock().ok()?.recv().ok() })
                    .await;
                let more = cx.update(|cx| {
                    let recents = cx.global_mut::<RecentProjects>();
                    let errors = recents.complete(result);
                    let more = !recents.pending.is_empty();
                    if !more && let Some(task) = recents.monitor.take() {
                        // Relinquish the monitor slot and let this task return.
                        task.detach();
                    }
                    for report in errors {
                        report(cx);
                    }
                    more
                });
                if !more {
                    break;
                }
            }
        });
        cx.global_mut::<RecentProjects>().monitor = Some(task);
    }
}

fn position(paths: &[PathBuf], path: &Path) -> Option<usize> {
    paths
        .iter()
        .position(|candidate| candidate.as_os_str() == path.as_os_str())
}

fn is_project_path(path: &Path) -> bool {
    path.is_absolute()
        && !path.as_os_str().as_encoded_bytes().contains(&0)
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("blue"))
}

#[cfg(test)]
pub(crate) fn flush(cx: &mut gpui_kit::TestAppContext) {
    cx.read(|cx| {
        if let Persistence::Disk(writer) = &cx.global::<RecentProjects>().persistence {
            writer.flush();
        }
    });
    cx.run_until_parked();
}

#[cfg(test)]
mod tests;
