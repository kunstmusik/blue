//! Read-only native filesystem browsing. Call on a worker.
use std::{
    collections::HashSet,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

const MAX_DIRECTORY_ENTRIES: usize = 8_192;
pub const MAX_SAVED_FOLDERS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Directory,
    File,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub canonical: PathBuf,
    pub kind: Kind,
}

impl Entry {
    fn inspect(path: PathBuf) -> io::Result<Self> {
        let canonical = absolute(&path)?;
        let metadata = fs::metadata(&canonical)?;
        let kind = if metadata.is_dir() {
            Kind::Directory
        } else if metadata.is_file() {
            Kind::File
        } else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Special filesystem entry",
            ));
        };
        Ok(Self {
            path,
            canonical,
            kind,
        })
    }

    /// Recheck the listed path before handing it to a tool. Changed symlink
    /// targets, vanished files and special filesystem entries are rejected.
    pub fn revalidate(&self) -> io::Result<PathBuf> {
        let current = Self::inspect(self.path.clone())?;
        if current.kind != self.kind || !same_identity(&current.canonical, &self.canonical) {
            return Err(io::Error::other(
                "Entry changed. Refresh its folder and try again.",
            ));
        }
        Ok(current.canonical)
    }
}

fn absolute(path: &Path) -> io::Result<PathBuf> {
    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected an absolute path",
        ));
    }
    path.canonicalize()
}

fn identity(path: &Path) -> PathBuf {
    if cfg!(windows) {
        path.to_str().map_or_else(
            || path.to_path_buf(),
            |path| PathBuf::from(path.to_lowercase()),
        )
    } else {
        path.to_path_buf()
    }
}

pub fn same_identity(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        identity(a) == identity(b)
    } else {
        a == b
    }
}

fn check(cancelled: &AtomicBool) -> io::Result<()> {
    if cancelled.load(Ordering::Relaxed) {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Directory read cancelled",
        ));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootKind {
    Platform,
    Home,
    Favorite,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub entry: Entry,
    pub kind: RootKind,
}

pub fn roots(
    home: Option<&Path>,
    favorites: &[PathBuf],
    cancelled: &AtomicBool,
) -> io::Result<Vec<Root>> {
    #[cfg(windows)]
    let platform = (b'A'..=b'Z').map(|drive| PathBuf::from(format!("{}:\\", char::from(drive))));
    #[cfg(not(windows))]
    let platform = [PathBuf::from("/")].into_iter();

    let home_identity = home
        .and_then(|path| absolute(path).ok())
        .map(|path| identity(&path));
    let candidates = platform
        .map(|path| (path, RootKind::Platform))
        .chain(home.map(|path| (path.to_path_buf(), RootKind::Home)))
        .chain(
            favorites
                .iter()
                .take(MAX_SAVED_FOLDERS)
                .cloned()
                .map(|path| (path, RootKind::Favorite)),
        );
    let mut roots = Vec::new();
    let mut seen = HashSet::new();
    for (path, kind) in candidates {
        check(cancelled)?;
        if let Ok(entry) = Entry::inspect(path)
            && entry.kind == Kind::Directory
        {
            let id = identity(&entry.canonical);
            let kind = if home_identity.as_ref() == Some(&id) {
                RootKind::Home
            } else {
                kind
            };
            if seen.insert(id) {
                roots.push(Root { entry, kind });
            }
        }
    }
    check(cancelled)?;
    Ok(roots)
}

#[derive(Debug)]
pub struct Listing {
    pub entries: Vec<Entry>,
    pub omitted: usize,
}

/// Lazily reads only the direct children of one listed directory. Rejects an
/// oversized directory as a whole so refresh cannot reorder a partial subset.
pub fn list(directory: &Entry, cancelled: &AtomicBool) -> io::Result<Listing> {
    list_bounded(directory, cancelled, MAX_DIRECTORY_ENTRIES)
}

fn list_bounded(directory: &Entry, cancelled: &AtomicBool, limit: usize) -> io::Result<Listing> {
    check(cancelled)?;
    if directory.kind != Kind::Directory {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            "Not a directory",
        ));
    }
    let canonical = directory.revalidate()?;
    let mut entries = Vec::new();
    let mut omitted = 0;
    for (index, item) in fs::read_dir(canonical)?.enumerate() {
        check(cancelled)?;
        if index == limit {
            return Err(io::Error::other(format!(
                "This folder has more than {limit} entries."
            )));
        }
        let item = match item {
            Ok(item) => item,
            Err(_) => {
                omitted += 1;
                continue;
            }
        };
        let name = item.file_name();
        if name.as_encoded_bytes().starts_with(b".") {
            continue;
        }
        match Entry::inspect(directory.path.join(&name)) {
            Ok(entry) => entries.push((name.to_string_lossy().to_lowercase(), name, entry)),
            Err(_) => omitted += 1,
        }
    }
    directory.revalidate()?;
    check(cancelled)?;
    entries.sort_unstable_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    Ok(Listing {
        entries: entries.into_iter().map(|(_, _, entry)| entry).collect(),
        omitted,
    })
}

impl Entry {
    pub fn name(&self) -> &OsStr {
        self.path.file_name().unwrap_or(self.path.as_os_str())
    }
}

#[cfg(test)]
mod tests;
