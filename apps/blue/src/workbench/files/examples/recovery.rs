//! A missing desktop folder and an older, different record cannot be resolved
//! automatically. Inspect without writing, then stage only the selected source.
use super::*;

type Tree = BTreeMap<PathBuf, Option<String>>;

fn inventory(root: &Path, shared: bool) -> Result<Tree, String> {
    let mut files = Tree::new();
    if let Some(meta) = validate_not_symlink(root, "previous example library")? {
        if !meta.is_dir() {
            return Err(format!("Expected an example folder at {}", root.display()));
        }
        visit_flat_tree(root, shared, &mut |path, dir| {
            let relative = path.strip_prefix(root).map_err(|error| error.to_string())?;
            let hash = if dir {
                None
            } else {
                Some(
                    sha256_file_hex(path)
                        .map_err(|error| format!("Cannot check {}: {error}", path.display()))?,
                )
            };
            files.insert(relative.to_owned(), hash);
            Ok(())
        })?;
    }
    Ok(files)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Missing {
    locations: Locations,
    current: LibraryRecord,
    sources: Vec<(Legacy, Tree)>,
    bundle: Option<BundleManifest>,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::workbench::files) enum Choice {
    Restore,
    Fresh,
}

const CHANGED: &str = "The example library changed. Choose Open Example Project again.";

impl Missing {
    fn restorable(sources: &[(Legacy, Tree)]) -> Option<&(Legacy, Tree)> {
        sources.iter().find(|(_, files)| {
            files.iter().any(|(path, hash)| {
                hash.is_some()
                    && path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("blue"))
            })
        })
    }

    pub(super) fn inspect(
        locations: Locations,
        current: LibraryRecord,
        records: Vec<Legacy>,
        entries: &[String],
    ) -> Result<Self, String> {
        let mut sources = Vec::new();
        for legacy in records {
            let files = inventory(&legacy.source, legacy.shared)?;
            sources.push((legacy, files));
        }
        let bundle = locations
            .bundled
            .as_deref()
            .map(|root| read_bundle_manifest_with_entries(root, entries))
            .transpose();
        let restore = Self::restorable(&sources).is_some();
        // A damaged installation must not prevent recovering a valid previous copy.
        let bundle = if restore {
            bundle.unwrap_or(None)
        } else {
            bundle?
        };
        if !restore && bundle.is_none() {
            return Err(format!(
                "No previous projects or bundled examples are available. Restore the missing folder at {}.",
                locations.library.display()
            ));
        }
        Ok(Self {
            locations,
            current,
            sources,
            bundle,
        })
    }

    pub(in crate::workbench::files) fn destination(&self) -> &Path {
        &self.locations.library
    }

    pub(in crate::workbench::files) fn previous_folder(&self) -> Option<&Path> {
        Self::restorable(&self.sources).map(|(legacy, _)| legacy.source.as_path())
    }

    pub(in crate::workbench::files) fn can_install(&self) -> bool {
        self.bundle.is_some()
    }

    fn check_records(&self) -> Result<(), String> {
        let blue = self
            .destination()
            .parent()
            .and_then(Path::parent)
            .ok_or(CHANGED)?;
        validate_not_symlink(
            self.locations.record.parent().ok_or(CHANGED)?,
            "example library folder",
        )?;
        if legacy_records(blue)?
            .iter()
            .ne(self.sources.iter().map(|(legacy, _)| legacy))
            || read_record(&self.locations.record)?.as_ref() != Some(&self.current)
            || validate_not_symlink(self.destination(), "example library")?.is_some()
        {
            return Err(CHANGED.into());
        }
        Ok(())
    }

    pub(in crate::workbench::files) fn stage(self, choice: Choice) -> Result<Staged, String> {
        let guard = lock_library(&self.locations.record)?;
        self.check_records()?;
        let (folder, record) = match choice {
            Choice::Restore => {
                let (legacy, files) = Self::restorable(&self.sources).ok_or(CHANGED)?;
                let source = &legacy.source;
                validate_not_symlink(source, "previous example library")?.ok_or(CHANGED)?;
                let stage = tempfile::Builder::new()
                    .prefix(STAGING_PREFIX)
                    .tempdir_in(self.destination().parent().ok_or(CHANGED)?)
                    .map_err(|error| format!("Cannot stage previous example library: {error}"))?;
                copy_flat_tree(source, stage.path(), legacy.shared)?;
                if &inventory(stage.path(), false)? != files {
                    return Err(CHANGED.into());
                }
                (stage, legacy.record.clone())
            }
            Choice::Fresh => {
                let manifest = self.bundle.as_ref().ok_or(CHANGED)?;
                let folder = stage_fresh_library(manifest, self.destination())?;
                if !all_manifest_files_match(folder.path(), manifest)? {
                    return Err(CHANGED.into());
                }
                (folder, bundle_record(manifest))
            }
        };
        self.check_records()?;
        for (legacy, files) in &self.sources {
            if &inventory(&legacy.source, legacy.shared)? != files {
                return Err(CHANGED.into());
            }
        }
        let baseline = stage_record(&self.locations.record, &record)?;
        Ok(Staged {
            missing: self,
            folder,
            baseline,
            _guard: guard,
        })
    }
}

// Drop both private stages on cancellation. Never try to delete a published
// folder, even if the final record write fails.
pub(in crate::workbench::files) struct Staged {
    missing: Missing,
    folder: tempfile::TempDir,
    baseline: tempfile::NamedTempFile,
    _guard: File,
}

impl Staged {
    pub(in crate::workbench::files) fn publish(self) -> Result<PathBuf, String> {
        let missing = self.missing;
        missing.check_records()?;
        let destination = missing.locations.library;
        fs::rename(self.folder.path(), &destination).map_err(|error| {
            format!(
                "Cannot place example library at {}: {error}",
                destination.display()
            )
        })?;
        let _ = self.folder.keep();
        self.baseline.persist(&missing.locations.record).map_err(|error| {
            format!("The examples were copied to {}, but Blue could not save the library record: {}", destination.display(), error.error)
        })?;
        Ok(destination)
    }
}
