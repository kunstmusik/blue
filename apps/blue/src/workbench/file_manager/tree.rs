use blue_host::file_manager::{Entry, Kind, Listing, Root, same_identity};
use gpui_kit::{SharedString, UniformListScrollHandle};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

const MAX_ROWS: usize = 12_000;
pub(super) const MAX_FOLDERS: usize = 32;
pub(super) const MAX_FOCUS_DEPTH: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Key {
    pub(super) root: PathBuf,
    pub(super) path: PathBuf,
}

impl Key {
    pub(super) fn root(path: &Path) -> Self {
        Self {
            root: path.to_path_buf(),
            path: path.to_path_buf(),
        }
    }

    fn child(&self, child: &Entry) -> Self {
        Self {
            root: self.root.clone(),
            path: child.path.clone(),
        }
    }

    pub(super) fn parent(&self) -> Option<Self> {
        (self.path != self.root).then(|| Self {
            root: self.root.clone(),
            path: self.path.parent().unwrap_or(&self.root).to_path_buf(),
        })
    }

    pub(super) fn contains(&self, child: &Self) -> bool {
        self.root == child.root && child.path.starts_with(&self.path)
    }
}

#[derive(Clone)]
pub(super) struct Folder {
    pub(super) key: Key,
    pub(super) entry: Entry,
}

pub(super) struct Level {
    pub(super) folder: Option<Folder>,
    pub(super) expanded: HashSet<Key>,
    pub(super) selected: Option<Key>,
    pub(super) scroll: UniformListScrollHandle,
}

impl Level {
    pub(super) fn new(folder: Option<Folder>) -> Self {
        let expanded = folder.iter().map(|folder| folder.key.clone()).collect();
        Self {
            folder,
            expanded,
            selected: None,
            scroll: UniformListScrollHandle::new(),
        }
    }
}

#[derive(Clone)]
pub(super) struct Row {
    pub(super) folder: Folder,
    pub(super) depth: usize,
    pub(super) root: Option<Root>,
    pub(super) cycle: bool,
}

#[derive(Default)]
pub(super) struct Projection {
    pub(super) rows: Vec<Row>,
    pub(super) truncated: bool,
}

pub(super) type Listings = HashMap<Key, Result<Listing, SharedString>>;

pub(super) fn project(roots: &[Root], listings: &Listings, levels: &[Level]) -> Projection {
    let mut projection = Projection::default();
    let level = levels.last().expect("roots level");
    if let Some(folder) = &level.folder {
        let mut ancestors = Vec::new();
        let mut current = folder.key.parent();
        while let Some(key) = current {
            ancestors.extend(entry(&key, roots, listings).map(|entry| entry.canonical.clone()));
            current = key.parent();
        }
        let root = roots
            .iter()
            .find(|root| root.entry.path == folder.key.path)
            .cloned();
        project_folder(
            Row {
                folder: folder.clone(),
                depth: 0,
                root,
                cycle: false,
            },
            &mut ancestors,
            level,
            listings,
            &mut projection,
        );
    } else {
        for root in roots {
            let folder = Folder {
                key: Key::root(&root.entry.path),
                entry: root.entry.clone(),
            };
            project_folder(
                Row {
                    folder,
                    depth: 0,
                    root: Some(root.clone()),
                    cycle: false,
                },
                &mut Vec::new(),
                level,
                listings,
                &mut projection,
            );
        }
    }
    projection
}

fn project_folder(
    mut row: Row,
    ancestors: &mut Vec<PathBuf>,
    level: &Level,
    listings: &Listings,
    projection: &mut Projection,
) {
    if projection.rows.len() == MAX_ROWS {
        projection.truncated = true;
        return;
    }
    let folder = row.folder.clone();
    let depth = row.depth;
    row.cycle = folder.entry.kind == Kind::Directory
        && ancestors
            .iter()
            .any(|path| same_identity(path, &folder.entry.canonical));
    let expand = !row.cycle && level.expanded.contains(&folder.key);
    projection.rows.push(row);
    if expand && let Some(Ok(listing)) = listings.get(&folder.key) {
        ancestors.push(folder.entry.canonical);
        for child in &listing.entries {
            if projection.truncated {
                break;
            }
            let folder = Folder {
                key: folder.key.child(child),
                entry: child.clone(),
            };
            project_folder(
                Row {
                    folder,
                    depth: depth + 1,
                    root: None,
                    cycle: false,
                },
                ancestors,
                level,
                listings,
                projection,
            );
        }
        ancestors.pop();
    }
}

fn entry<'a>(key: &Key, roots: &'a [Root], listings: &'a Listings) -> Option<&'a Entry> {
    if let Some(parent) = key.parent() {
        listings
            .get(&parent)?
            .as_ref()
            .ok()?
            .entries
            .iter()
            .find(|entry| entry.path == key.path)
    } else {
        roots
            .iter()
            .find(|root| root.entry.path == key.path)
            .map(|root| &root.entry)
    }
}
