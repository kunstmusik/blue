//! The picker authorizes a new XML file. A staged sibling is published only
//! after the editor has accepted the result and the saved revision agrees.
use super::{Error, Profile, Snapshot};
use crate::{atomic_file, audio_file_version::FileVersion};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub(super) struct Export {
    path: PathBuf,
    file: NamedTempFile,
    version: FileVersion,
}

impl Export {
    pub(super) fn stage(
        profile: &Profile,
        mut path: PathBuf,
        saved: &Snapshot,
    ) -> Result<Self, String> {
        if !path.is_absolute() || path.file_name().is_none() {
            return Err("Choose an absolute XML export path.".into());
        }
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
        {
            path.as_mut_os_string().push(".xml");
        }
        let file_name = path.file_name().unwrap();
        path = canonical_parent(&path)
            .map_err(|error| error.to_string())?
            .join(file_name);
        protect(profile, &path).map_err(|error| error.to_string())?;
        let source = saved.export_xml().map_err(|error| error.to_string())?;
        let file = atomic_file::stage(&path, |file| file.write_all(source.as_bytes()))
            .map_err(|error| error.to_string())?;
        let version = FileVersion::new(file.reopen().map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
        Ok(Self {
            path,
            file,
            version,
        })
    }

    pub(super) fn publish(self, profile: &Profile, expected: &Snapshot) -> Result<PathBuf, Error> {
        let saved = profile.load_for_import()?;
        if &saved != expected {
            return Err(Error::Conflict);
        }
        protect(profile, &self.path)?;
        if !self.version.unchanged(self.file.path()) {
            return Err(io::Error::other(
                "The export location changed. Choose the destination again.",
            )
            .into());
        }
        self.file.persist_noclobber(&self.path).map_err(|error| {
            if error.error.kind() == io::ErrorKind::AlreadyExists {
                io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "The destination already exists. Choose a new XML filename.",
                )
            } else {
                error.error
            }
        })?;
        Ok(self.path)
    }
}

fn canonical_parent(path: &Path) -> io::Result<PathBuf> {
    path.parent()
        .ok_or_else(|| io::Error::other("Choose an XML file location."))?
        .canonicalize()
}

fn protect(profile: &Profile, path: &Path) -> io::Result<()> {
    let legacy = profile.legacy_source_path();
    let parent = match canonical_parent(legacy) {
        Ok(parent) => Some(parent),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let same_name = path
        .file_name()
        .zip(legacy.file_name())
        .is_some_and(|(chosen, reserved)| chosen.eq_ignore_ascii_case(reserved));
    if same_name && parent.as_deref() == path.parent() {
        return Err(io::Error::other(
            "Choose a different filename for export. The legacy XML source is managed by Blue.",
        ));
    }
    // Check the final missing target as well as the legacy name. Existing
    // entries are protected by no-clobber, including hard links.
    let mut candidate = legacy.to_owned();
    for depth in 0..=32 {
        match fs::symlink_metadata(&candidate) {
            Ok(meta) if meta.is_symlink() => {
                if depth == 32 {
                    return Err(io::Error::other(
                        "Too many links at the legacy XML location.",
                    ));
                }
                candidate = candidate
                    .parent()
                    .ok_or_else(|| io::Error::other("Invalid legacy XML location."))?
                    .join(fs::read_link(&candidate)?);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if depth > 0
                    && path
                        .file_name()
                        .zip(candidate.file_name())
                        .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
                    && path.parent() == Some(canonical_parent(&candidate)?.as_path())
                {
                    return Err(io::Error::other(
                        "Choose a filename outside the managed legacy XML link.",
                    ));
                }
                break;
            }
            Err(e) => return Err(e),
            _ => break,
        }
    }
    match path.symlink_metadata() {
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "The destination already exists. Choose a new XML filename.",
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}
