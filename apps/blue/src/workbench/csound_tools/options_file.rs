//! The editor retains an exact baseline and compares it just before publication.

use crate::atomic_file;
use std::{
    env,
    ffi::OsString,
    fs::{self, File, Metadata, Permissions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

// Serialize publication across Blue windows. External applications are
// detected up to the final comparison, as with ProjectFile.
static PUBLICATION: Mutex<()> = Mutex::new(());

pub(super) fn configured_path() -> io::Result<PathBuf> {
    resolve_path(env::var_os("CSOUNDRC"), env::home_dir)
}

fn resolve_path(
    override_path: Option<OsString>,
    home: impl FnOnce() -> Option<PathBuf>,
) -> io::Result<PathBuf> {
    if let Some(path) = override_path.filter(|path| !path.is_empty()) {
        return std::path::absolute(PathBuf::from(path));
    }
    home()
        .map(|home| home.join(".csound7rc"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Home directory unavailable."))
}

pub(super) struct OptionsFile {
    requested: PathBuf,
    destination: PathBuf,
    baseline: Option<Contents>,
}

struct Contents {
    text: String,
    metadata: Metadata,
}

impl OptionsFile {
    pub(super) fn open(requested: PathBuf) -> io::Result<Self> {
        let destination = destination(&requested)?;
        let baseline = read_contents(&destination)?;
        Ok(Self {
            requested,
            destination,
            baseline,
        })
    }

    pub(super) fn text(&self) -> &str {
        self.baseline.as_ref().map_or("", |file| &file.text)
    }

    pub(super) fn save(&self, draft: &str) -> io::Result<()> {
        let _publication = PUBLICATION
            .lock()
            .map_err(|_| io::Error::other("Options file publication is unavailable."))?;
        let permissions = self.check_current()?;
        if self.baseline.is_some() && draft == self.text() {
            return Ok(());
        }

        let staged = atomic_file::stage(&self.destination, |file| {
            file.write_all(draft.as_bytes())?;
            if let Some(permissions) = permissions {
                file.set_permissions(permissions)?;
            }
            Ok(())
        })?;
        self.check_current()?;
        if self.baseline.is_some() {
            staged
                .persist(&self.destination)
                .map_err(|error| error.error)?;
        } else {
            staged
                .persist_noclobber(&self.destination)
                .map_err(|error| error.error)?;
        }
        Ok(())
    }

    fn check_current(&self) -> io::Result<Option<Permissions>> {
        if destination(&self.requested)? != self.destination {
            return Err(conflict());
        }
        match (&self.baseline, read_contents(&self.destination)?) {
            (None, None) => Ok(None),
            (Some(before), Some(current))
                if before.text == current.text
                    && same_file(&before.metadata, &current.metadata)
                    && before.metadata.permissions() == current.metadata.permissions() =>
            {
                let permissions = current.metadata.permissions();
                if permissions.readonly() {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "The options file is read-only.",
                    ));
                }
                Ok(Some(permissions))
            }
            _ => Err(conflict()),
        }
    }
}

fn destination(requested: &Path) -> io::Result<PathBuf> {
    let filename = requested.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "Expected an options filename.")
    })?;
    let directory = requested.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected an options directory.",
        )
    })?;
    Ok(directory.canonicalize()?.join(filename))
}

fn read_contents(path: &Path) -> io::Result<Option<Contents>> {
    let entry = match fs::symlink_metadata(path) {
        Ok(entry) => entry,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !entry.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "The options path must be a regular file.",
        ));
    }
    let mut file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || !same_file(&entry, &metadata) {
        return Err(conflict());
    }
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(Some(Contents { text, metadata }))
}

fn conflict() -> io::Error {
    io::Error::new(
        io::ErrorKind::ResourceBusy,
        "The options file changed on disk. Copy your draft and reopen the editor.",
    )
}

#[cfg(unix)]
fn same_file(left: &Metadata, right: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    left.dev() == right.dev() && left.ino() == right.ino()
}

#[cfg(not(unix))]
fn same_file(_: &Metadata, _: &Metadata) -> bool {
    // std exposes no stable Windows file-identity API. Exact contents and
    // permissions still participate in the optimistic comparison.
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_selection_prefers_override_and_uses_home_for_empty_override() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("custom.rc");
        assert_eq!(
            resolve_path(Some(path.clone().into_os_string()), || None).unwrap(),
            path
        );
        assert_eq!(
            resolve_path(Some(OsString::new()), || Some(dir.path().to_owned())).unwrap(),
            dir.path().join(".csound7rc")
        );
        assert!(resolve_path(None, || None).is_err());
    }

    #[test]
    fn replacement_preserves_file_bytes_and_rejects_stale_edits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".csound7rc");
        let original = "\u{feff}-m0\t-d\r\n; 日本語\r\n";
        fs::write(&path, original).unwrap();
        let left = OptionsFile::open(path.clone()).unwrap();
        let right = OptionsFile::open(path.clone()).unwrap();
        assert_eq!(left.text(), original);
        left.save(original).unwrap();
        let edited = right.text().replace("-m0", "-m1");
        right.save(&edited).unwrap();
        assert_eq!(
            left.save("-m2").unwrap_err().kind(),
            io::ErrorKind::ResourceBusy
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), edited);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn new_save_never_overwrites_a_newly_created_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".csound7rc");
        let earlier = OptionsFile::open(path.clone()).unwrap();
        let later = OptionsFile::open(path.clone()).unwrap();
        later.save("-m0 -d\n").unwrap();
        assert!(earlier.save("-m1").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "-m0 -d\n");
    }

    #[test]
    fn a_failed_load_cannot_be_mistaken_for_an_empty_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".csound7rc");
        fs::write(&path, [0xff, 0xfe]).unwrap();
        assert!(OptionsFile::open(path.clone()).is_err());
        assert_eq!(fs::read(&path).unwrap(), [0xff, 0xfe]);
        assert!(OptionsFile::open(dir.path().to_owned()).is_err());
        assert!(OptionsFile::open(dir.path().join("missing").join(".csound7rc")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn preserves_permissions_and_refuses_a_replaced_symlink() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".csound7rc");
        fs::write(&path, "-m0").unwrap();
        fs::set_permissions(&path, Permissions::from_mode(0o640)).unwrap();
        let file = OptionsFile::open(path.clone()).unwrap();
        file.save("-m1").unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );

        let file = OptionsFile::open(path.clone()).unwrap();
        let target = dir.path().join("other.rc");
        fs::rename(&path, &target).unwrap();
        symlink(&target, &path).unwrap();
        assert!(file.save("-m2").is_err());
        assert!(OptionsFile::open(path.clone()).is_err());
        assert_eq!(fs::read_link(&path).unwrap(), target);
        assert_eq!(fs::read_to_string(path).unwrap(), "-m1");
    }
}
