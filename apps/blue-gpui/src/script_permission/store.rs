//! The projects that may always run scripts. Kept beside the application
//! settings, never in a project file.
use crate::atomic_file;
use blue_data::project::ScriptKind;
use gpui_kit::{App, BorrowAppContext as _, Global};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const FILE: &str = "script-permissions.json";
const MAX_BYTES: usize = 256 * 1024;
const MAX_ENTRIES: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum PermissionKind {
    #[serde(rename = "javascript")]
    JavaScript,
    #[serde(rename = "java")]
    Java,
    #[serde(rename = "external")]
    External,
    #[serde(rename = "clojure-libraries")]
    ClojureLibraries,
}

impl From<ScriptKind> for PermissionKind {
    fn from(kind: ScriptKind) -> Self {
        match kind {
            ScriptKind::JavaScript => Self::JavaScript,
            ScriptKind::Java => Self::Java,
            ScriptKind::External => Self::External,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    /// The canonical path of the project file.
    pub path: PathBuf,
    pub kind: PermissionKind,
    pub fingerprint: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    version: u32,
    projects: Vec<Entry>,
}

/// Counts changes, so that open windows can end a removed permission.
#[derive(Default)]
pub(crate) struct Revision(u64);
impl Global for Revision {}

fn file(cx: &App) -> Option<PathBuf> {
    Some(crate::settings::folder(cx)?.join(FILE))
}

pub(crate) fn available(cx: &App) -> bool {
    file(cx).is_some()
}

/// A missing, damaged, oversized or newer file allows nothing.
pub(crate) fn entries(cx: &App) -> Vec<Entry> {
    file(cx).map_or_else(Vec::new, |path| read(&path).unwrap_or_default())
}

/// The entries of a file that may be replaced. A damaged one has none. A file
/// that cannot be read, or that another version wrote, is left alone.
fn read(path: &Path) -> io::Result<Vec<Entry>> {
    let mut bytes = Vec::new();
    match fs::File::open(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        file => file?.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?,
    };
    let version = serde_json::from_slice::<serde_json::Value>(&bytes)
        .ok()
        .and_then(|value| value.get("version").cloned());
    if bytes.len() > MAX_BYTES || version.is_some_and(|version| version != 1) {
        return Err(io::Error::other(
            "The script permissions file is from another version of Blue.",
        ));
    }
    Ok(match serde_json::from_slice::<Stored>(&bytes) {
        Ok(stored) if stored.projects.len() <= MAX_ENTRIES => stored.projects,
        _ => Vec::new(),
    })
}

/// Change the entries and publish them atomically. The oldest entries make room.
pub(crate) fn update(cx: &mut App, change: impl FnOnce(&mut Vec<Entry>)) -> io::Result<()> {
    let path = file(cx).ok_or_else(|| io::Error::other("No settings folder available."))?;
    // Held across the read and the rename, so no other window's entry is lost.
    let _guard = crate::recents::lock(&path)?;
    let mut projects = read(&path)?;
    let before = projects.clone();
    change(&mut projects);
    if projects == before {
        return Ok(());
    }
    projects.drain(..projects.len().saturating_sub(MAX_ENTRIES));
    let mut stored = Stored {
        version: 1,
        projects,
    };
    let bytes = loop {
        let bytes = serde_json::to_vec_pretty(&stored)?;
        if bytes.len() <= MAX_BYTES || stored.projects.is_empty() {
            break bytes;
        }
        stored.projects.remove(0);
    };
    atomic_file::stage(&path, |file| file.write_all(&bytes))?
        .persist(&path)
        .map_err(|error| error.error)?;
    changed(cx);
    Ok(())
}

pub(crate) fn remove(cx: &mut App, path: &Path, kind: PermissionKind) -> io::Result<()> {
    update(cx, |entries| {
        entries.retain(|entry| entry.path != path || entry.kind != kind)
    })?;
    // Also when another process removed it first: open windows still show it.
    changed(cx);
    Ok(())
}

fn changed(cx: &mut App) {
    cx.default_global::<Revision>();
    cx.update_global::<Revision, _>(|revision, _| revision.0 += 1);
}
