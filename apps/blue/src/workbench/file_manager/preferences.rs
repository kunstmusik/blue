use blue_host::file_manager::{Entry, MAX_SAVED_FOLDERS, Root, RootKind, roots, same_identity};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{Mutex, atomic::AtomicBool},
};

static WRITES: Mutex<()> = Mutex::new(());
const MAX_PREFERENCES_BYTES: u64 = 1024 * 1024;
const MAX_LABELS: usize = MAX_SAVED_FOLDERS + 32;

#[derive(Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Preferences {
    favorites: Vec<PathBuf>,
    labels: Vec<(PathBuf, String)>,
}

#[derive(Clone)]
pub(super) enum Edit {
    Add(Entry),
    Remove(Root),
    Rename(Root, String),
}

impl Preferences {
    pub(super) fn label(&self, root: &Root) -> &str {
        self.labels
            .iter()
            .find(|(path, _)| same_identity(path, &root.entry.canonical))
            .map(|(_, label)| label.as_str())
            .unwrap_or(match root.kind {
                RootKind::Platform => "Root",
                RootKind::Home => "Home",
                RootKind::Favorite => "Unnamed Root",
            })
    }

    pub(super) fn custom_label(&self, root: &Root) -> &str {
        self.labels
            .iter()
            .find(|(path, _)| same_identity(path, &root.entry.canonical))
            .map_or("", |(_, label)| label.as_str())
    }

    pub(super) fn load(path: Option<&Path>) -> io::Result<Self> {
        let Some(path) = path else {
            return Ok(Self::default());
        };
        let file = match File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let mut bytes = Vec::new();
        file.take(MAX_PREFERENCES_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_PREFERENCES_BYTES {
            return Err(io::Error::other("File Manager preferences are too large."));
        }
        let preferences: Self = serde_json::from_slice(&bytes)?;
        if preferences.favorites.len() > MAX_SAVED_FOLDERS || preferences.labels.len() > MAX_LABELS
        {
            return Err(io::Error::other(
                "File Manager preferences contain too many folders.",
            ));
        }
        Ok(preferences)
    }

    fn apply(&mut self, edit: Edit, roots: &[Root]) -> io::Result<bool> {
        match edit {
            Edit::Add(entry) => {
                let id = entry.revalidate()?;
                if roots
                    .iter()
                    .any(|root| same_identity(&root.entry.canonical, &id))
                {
                    return Ok(false);
                }
                if self.favorites.len() == MAX_SAVED_FOLDERS {
                    return Err(io::Error::other("Remove a favorite before adding another."));
                }
                self.favorites.push(entry.path);
            }
            Edit::Remove(root) => {
                let previous = self.favorites.len();
                self.favorites.retain(|path| path != &root.entry.path);
                return Ok(self.favorites.len() != previous);
            }
            Edit::Rename(root, label) => {
                let id = root.entry.revalidate()?;
                let label = label.trim();
                if label.len() > 512 {
                    return Err(io::Error::other("The root label is too long."));
                }
                self.labels.retain(|(path, _)| !same_identity(path, &id));
                if !label.is_empty() {
                    if self.labels.len() == MAX_LABELS {
                        return Err(io::Error::other(
                            "Clear a root label before adding another.",
                        ));
                    }
                    self.labels.push((id, label.to_owned()));
                }
            }
        }
        Ok(true)
    }
}

pub(super) fn load_roots(
    path: Option<&Path>,
    home: Option<&Path>,
    edit: Option<Edit>,
    cancelled: &AtomicBool,
) -> io::Result<(Preferences, Vec<Root>)> {
    if let Some(edit) = edit {
        let path =
            path.ok_or_else(|| io::Error::other("User preferences directory is unavailable."))?;
        // Read latest state while holding the writer lock. Multiple workbench
        // windows sharing this app profile never replace each other's edits.
        let _guard = WRITES
            .lock()
            .map_err(|_| io::Error::other("File Manager preferences are unavailable."))?;
        let mut preferences = Preferences::load(Some(path))?;
        let current = roots(home, &preferences.favorites, cancelled)?;
        if preferences.apply(edit, &current)? {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            crate::atomic_file::stage(path, |file| {
                serde_json::to_writer_pretty(file, &preferences).map_err(io::Error::from)
            })?
            .persist(path)?;
            let updated = roots(home, &preferences.favorites, cancelled)?;
            return Ok((preferences, updated));
        }
        return Ok((preferences, current));
    }
    let preferences = Preferences::load(path)?;
    let current = roots(home, &preferences.favorites, cancelled)?;
    Ok((preferences, current))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_edits_merge_and_missing_favorites_are_retained() {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path().join("profile/browser.json");
        let home = dir.path().join("home");
        let favorite = home.join("my sounds");
        fs::create_dir_all(&favorite).unwrap();
        let cancelled = AtomicBool::default();
        let read = |edit| load_roots(Some(&profile), Some(&home), edit, &cancelled).unwrap();
        let (_, roots) = read(None);
        let root = roots
            .iter()
            .find(|root| root.kind == RootKind::Home)
            .unwrap()
            .clone();
        let listing = blue_host::file_manager::list(&root.entry, &cancelled).unwrap();
        read(Some(Edit::Add(listing.entries[0].clone())));
        read(Some(Edit::Add(listing.entries[0].clone())));
        read(Some(Edit::Rename(root.clone(), " Sounds ".into())));
        let (settings, roots) = read(None);
        assert_eq!(settings.label(&root), "Sounds");
        assert_eq!(settings.favorites, std::slice::from_ref(&favorite));
        let item = roots
            .iter()
            .find(|root| root.kind == RootKind::Favorite)
            .unwrap()
            .clone();
        fs::remove_dir(&favorite).unwrap();
        let (settings, roots) = read(None);
        assert_eq!(settings.favorites, std::slice::from_ref(&favorite));
        assert!(!roots.iter().any(|root| root.kind == RootKind::Favorite));
        read(Some(Edit::Remove(item)));
        read(Some(Edit::Rename(root.clone(), "".into())));
        let (settings, _) = read(None);
        assert!(settings.favorites.is_empty());
        assert_eq!(settings.label(&root), "Home");
    }

    #[test]
    fn malformed_preferences_are_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path().join("browser.json");
        fs::write(&profile, b"{invalid").unwrap();
        let cancelled = AtomicBool::default();
        let roots = roots(Some(dir.path()), &[], &cancelled).unwrap();
        assert!(
            load_roots(
                Some(&profile),
                Some(dir.path()),
                Some(Edit::Add(roots[0].entry.clone())),
                &cancelled
            )
            .is_err()
        );
        assert_eq!(fs::read(&profile).unwrap(), b"{invalid");
    }
}
