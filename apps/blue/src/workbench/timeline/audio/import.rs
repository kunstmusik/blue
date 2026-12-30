//! The picker or a drop authorizes one source. Only the saved project's granted
//! audio directory can receive a copy. Workbench adopts the prepared result.
use crate::{audio_file_version::FileVersion, project::ProjectEditor};
use blue_host::{Options, TrackAudioFile, select_track_audio};
use gpui_kit::AnyWindowHandle;
use same_file::Handle;
use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    path::{Component, Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};
use tempfile::NamedTempFile;

#[cfg(test)]
mod tests;

pub(in crate::workbench) struct PreparedCopy {
    audio_revoked: Arc<AtomicBool>,
    filename: String,
    staged: NamedTempFile,
    stage_version: StageVersion,
    destination: Destination,
    media: TrackAudioFile,
    // Declared last: folders made for this import go once its files have.
    directory: MediaDirectory,
}

/// What a project allowed for one import when it was asked for.
#[derive(Clone)]
pub(in crate::workbench) struct ImportGrant {
    root: PathBuf,
    audio_revoked: Arc<AtomicBool>,
    project_file: Option<PathBuf>,
    copy_folder: Option<String>,
    /// The last question before a picker opened. A later one retires it.
    pub(super) prompt: Option<u64>,
}

impl ImportGrant {
    pub(in crate::workbench) fn capture(project: &ProjectEditor) -> Option<Self> {
        let project_file = project.path().map(PathBuf::from);
        Some(Self {
            root: project.track_audio_root()?.to_path_buf(),
            audio_revoked: project.audio_grant()?.clone(),
            copy_folder: project
                .project_properties()
                .filter(|props| project_file.is_some() && props.copy_to_media)
                .map(|props| props.media_folder.clone()),
            project_file,
            prompt: project.prompt_epoch(),
        })
    }

    pub(in crate::workbench) fn current(&self, project: &ProjectEditor) -> bool {
        !self.audio_revoked.load(Ordering::Acquire)
            && project
                .audio_grant()
                .is_some_and(|grant| Arc::ptr_eq(grant, &self.audio_revoked))
            && project.track_audio_root() == Some(self.root.as_path())
            && project.path() == self.project_file.as_deref()
    }

    /// Read, check and if configured stage the recording. Runs on a worker.
    pub(in crate::workbench) fn load(
        &self,
        path: &Path,
        token: Arc<AtomicBool>,
    ) -> Result<SelectedMedia, String> {
        let options = Options {
            audio_root: Some(self.root.clone()),
            audio_revoked: self.audio_revoked.clone(),
            cancelled: token,
            ..Default::default()
        };
        let project_file = self.project_file.as_deref();
        if let Some((file, folder)) = project_file.zip(self.copy_folder.as_deref()) {
            PreparedCopy::stage(path, file, folder, &options)
                .map(|copy| SelectedMedia::Copy(Box::new(copy)))
        } else {
            select_track_audio(path, project_file, &options).map(SelectedMedia::Reference)
        }
        .map_err(|error| error.to_string())
    }
}

pub(in crate::workbench) enum SelectedMedia {
    Reference(TrackAudioFile),
    Copy(Box<PreparedCopy>),
}

impl SelectedMedia {
    /// Publish a staged copy and hand the media and its clip name to `commit`.
    /// A refused commit removes only a file this import created.
    pub(in crate::workbench) fn adopt(
        self,
        commit: impl FnOnce(TrackAudioFile, String) -> bool,
    ) -> io::Result<()> {
        match self {
            Self::Reference(media) => {
                let name = clip_name(&media.path);
                commit(media, name);
                Ok(())
            }
            Self::Copy(copy) => copy.adopt(|media, filename| commit(media, clip_name(filename))),
        }
    }
}

fn clip_name(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .and_then(std::ffi::OsStr::to_str)
        .filter(|name| !name.trim().is_empty())
        .unwrap_or("Audio Clip")
        .to_owned()
}

/// The one import a surface has in flight. A new one, a host change or the
/// surface going away cancels its copy.
#[derive(Default)]
pub(in crate::workbench) struct ImportToken(Option<(AnyWindowHandle, Arc<AtomicBool>)>);

impl ImportToken {
    pub(in crate::workbench) fn begin(&mut self, host: AnyWindowHandle) -> Arc<AtomicBool> {
        self.cancel();
        let token = Arc::new(AtomicBool::new(false));
        self.0 = Some((host, token.clone()));
        token
    }

    pub(in crate::workbench) fn host_changed(&mut self, host: Option<AnyWindowHandle>) {
        if self
            .0
            .as_ref()
            .is_some_and(|(active, _)| Some(*active) != host)
        {
            self.cancel();
        }
    }

    pub(in crate::workbench) fn cancel(&mut self) {
        if let Some((_, token)) = self.0.take() {
            token.store(true, Ordering::Release);
        }
    }
}

impl Drop for ImportToken {
    fn drop(&mut self) {
        self.cancel();
    }
}

struct StageVersion {
    path: PathBuf,
    file: FileVersion,
}

impl StageVersion {
    fn prepare(
        mut staged: NamedTempFile,
        write: impl FnOnce(&mut File, &Path) -> io::Result<()>,
    ) -> io::Result<(NamedTempFile, Self)> {
        let mut guard = Self {
            path: staged.path().to_path_buf(),
            file: FileVersion::new(staged.as_file().try_clone()?)?,
        };
        // Transfer cleanup before copying. The path may be replaced while the
        // writer is working, including on cancellation or a short write.
        staged.disable_cleanup(true);
        let output = staged.as_file_mut();
        let result = write(output, &guard.path)
            .and_then(|()| output.flush())
            .and_then(|()| output.sync_all());
        // Refresh from our open file even on a partial copy. Never adopt
        // metadata from a different file now occupying the temporary name.
        guard.file.metadata = output.metadata()?;
        result?;
        guard.verify()?;
        Ok((staged, guard))
    }

    fn verify(&self) -> io::Result<()> {
        if !self.file.unchanged(&self.path) {
            return Err(io::Error::other(
                "The staged recording changed. Import it again.",
            ));
        }
        Ok(())
    }
}

impl Drop for StageVersion {
    fn drop(&mut self) {
        if self.file.unchanged(&self.path) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

enum Destination {
    Reuse(FileVersion),
    Vacant(usize),
}

struct MediaDirectory {
    path: PathBuf,
    identity: Handle,
    project: PathBuf,
    created: CreatedDirectories,
}

/// Folders this import made. `remove_dir` takes only empty ones, so an adopted
/// recording and anything another writer added keep them.
#[derive(Default)]
struct CreatedDirectories(Vec<(PathBuf, Handle)>);

impl Drop for CreatedDirectories {
    fn drop(&mut self) {
        // Nothing to remove must not wait on another import's folder work.
        if self.0.is_empty() {
            return;
        }
        let _folders = media_folders();
        for (path, identity) in self.0.drain(..).rev() {
            // A folder someone else put under this name is not ours.
            if Handle::from_path(&path).is_ok_and(|found| found == identity) {
                drop(identity);
                let _ = fs::remove_dir(path);
            }
        }
    }
}

/// Imports share media folders. Held from finding a folder until a temporary
/// file occupies it, and while removing one, but never during a copy.
///
/// The mutex holds only unit. An interrupted import can leave filesystem
/// changes, but no grant or directory identity is cached in this lock.
/// Creation resolves the folder again under the grant, cleanup checks
/// each owned handle, and adoption rechecks the directory and destination.
fn media_folders() -> MutexGuard<'static, ()> {
    static FOLDERS: Mutex<()> = Mutex::new(());
    let folders = &FOLDERS;
    #[cfg(test)]
    let folders = tests::folder_lock(folders);
    folders.lock().unwrap_or_else(PoisonError::into_inner)
}

fn check_grant(revoked: &AtomicBool) -> io::Result<()> {
    if revoked.load(Ordering::Acquire) {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Audio folder access has been withdrawn.",
        ))
    } else {
        Ok(())
    }
}

fn check_import(options: &Options) -> io::Result<()> {
    check_grant(&options.audio_revoked)?;
    if options.cancelled.load(Ordering::Acquire) {
        Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Import cancelled.",
        ))
    } else {
        Ok(())
    }
}

fn outside_grant() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Choose a media folder inside the saved project's granted audio directory.",
    )
}

impl MediaDirectory {
    fn new(
        project_file: &Path,
        folder: &str,
        options: &Options,
        create_file: impl FnOnce(&Path) -> io::Result<NamedTempFile>,
    ) -> io::Result<(Self, NamedTempFile)> {
        check_import(options)?;
        let project = project_file
            .parent()
            .ok_or_else(outside_grant)?
            .canonicalize()?;
        if options.audio_root.as_deref() != Some(project.as_path()) {
            return Err(outside_grant());
        }
        let folder = Path::new(if folder.trim().is_empty() {
            "media"
        } else {
            folder.trim()
        });
        if folder.components().any(|part| part == Component::ParentDir) {
            return Err(outside_grant());
        }
        let requested = project.join(folder);
        // Declared before `folders`, so an early return unlocks before cleanup.
        let mut created = CreatedDirectories::default();
        let folders = media_folders();
        // Resolve the nearest existing ancestor before creating directories.
        // This covers absolute folder preferences and follows an existing
        // in-root alias without granting the alias as a new audio root.
        let mut ancestor = requested.as_path();
        let mut missing = Vec::new();
        let mut path = loop {
            check_import(options)?;
            match ancestor.symlink_metadata() {
                Ok(_) => {
                    let canonical = ancestor.canonicalize()?;
                    if !canonical.starts_with(&project) {
                        return Err(outside_grant());
                    }
                    if !canonical.is_dir() {
                        return Err(io::Error::new(
                            io::ErrorKind::NotADirectory,
                            "The media folder is not a directory.",
                        ));
                    }
                    break canonical;
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    missing.push(ancestor.file_name().ok_or_else(outside_grant)?);
                    ancestor = ancestor.parent().ok_or_else(outside_grant)?;
                }
                Err(error) => return Err(error),
            }
        };
        for name in missing.into_iter().rev() {
            check_import(options)?;
            if path.canonicalize()? != path {
                return Err(outside_grant());
            }
            path.push(name);
            match fs::create_dir(&path) {
                Ok(()) => created.0.push((path.clone(), Handle::from_path(&path)?)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            if path.canonicalize()? != path || !path.is_dir() {
                return Err(outside_grant());
            }
        }
        check_import(options)?;
        let identity = Handle::from_path(&path)?;
        // Keep cleanup in `created`, declared before the guard, until after
        // unlocking. Even unwinding during staging must release the lock
        // before CreatedDirectories::drop tries to acquire it again.
        let mut directory = Self {
            path,
            identity,
            project,
            created: CreatedDirectories::default(),
        };
        let staged = directory
            .verify()
            .and_then(|()| check_import(options))
            .and_then(|()| create_file(&directory.path));
        drop(folders);
        directory.created = created;
        Ok((directory, staged?))
    }

    fn verify(&self) -> io::Result<()> {
        if self.path.canonicalize()? != self.path || Handle::from_path(&self.path)? != self.identity
        {
            return Err(io::Error::other(
                "The media folder changed. Select the recording again.",
            ));
        }
        Ok(())
    }

    fn reference(&self, path: &Path) -> io::Result<String> {
        let relative = path
            .strip_prefix(&self.project)
            .map_err(|_| outside_grant())?;
        relative
            .iter()
            .map(|part| {
                part.to_str().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "Invalid audio file name.")
                })
            })
            .collect::<io::Result<Vec<_>>>()
            .map(|parts| parts.join("/"))
    }
}

impl PreparedCopy {
    pub(in crate::workbench) fn stage(
        path: &Path,
        project_file: &Path,
        folder: &str,
        options: &Options,
    ) -> io::Result<Self> {
        check_import(options)?;
        let filename = path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|_| path.is_absolute())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Choose an absolute file path with a valid name.",
                )
            })?
            .to_owned();
        // The picker is the separate, one-use authority for this source.
        // The ordinary playback and Score reference grants stay unchanged.
        let source_path = path.canonicalize()?;
        if !source_path.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Choose a regular WAV file.",
            ));
        }
        let source_options = Options {
            audio_root: source_path.parent().map(Path::to_path_buf),
            cancelled: options.cancelled.clone(),
            ..Default::default()
        };
        let source = FileVersion::new(File::open(&source_path)?)?;
        select_track_audio(&source_path, None, &source_options)?;
        let mut source_file = source.identity.as_file();
        let len = source.metadata.len();
        let (directory, temporary) = MediaDirectory::new(project_file, folder, options, |path| {
            NamedTempFile::new_in(path)
        })?;
        let target = directory.path.join(&filename);
        let (mut staged, stage_version) = StageVersion::prepare(temporary, |output, _| {
            let mut buffer = vec![0; 64 * 1024];
            loop {
                check_import(options)?;
                let read = source_file.read(&mut buffer)?;
                if read == 0 {
                    return Ok(());
                }
                output.write_all(&buffer[..read])?;
            }
        })?;
        if staged.as_file().metadata()?.len() != len || !source.unchanged(&source_path) {
            return Err(io::Error::other(
                "The recording changed while copying. Import it again.",
            ));
        }
        check_import(options)?;
        directory.verify()?;
        let media = select_track_audio(staged.path(), Some(project_file), options)?;
        check_import(options)?;
        let existing = match target.symlink_metadata() {
            Ok(entry) if entry.is_file() && entry.len() == len => {
                check_import(options)?;
                let file = FileVersion::new(File::open(&target)?)?;
                let same = identical(staged.as_file_mut(), file.identity.as_file(), len, options)?;
                if same && !file.unchanged(&target) {
                    return Err(io::Error::other(
                        "The existing media file changed. Import it again.",
                    ));
                }
                same.then_some(file)
            }
            Ok(_) => None,
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        let destination = match existing {
            Some(file) => Destination::Reuse(file),
            None => {
                let mut start = None;
                for index in 0..1000 {
                    check_import(options)?;
                    let candidate = directory.path.join(collision_name(&filename, index));
                    if !occupied(&candidate)? {
                        start = Some(index);
                        break;
                    }
                }
                Destination::Vacant(start.ok_or_else(|| names_exhausted(&filename))?)
            }
        };
        check_import(options)?;
        stage_version.verify()?;
        Ok(Self {
            audio_revoked: options.audio_revoked.clone(),
            directory,
            filename,
            staged,
            stage_version,
            destination,
            media,
        })
    }

    pub(in crate::workbench) fn adopt(
        self,
        commit: impl FnOnce(TrackAudioFile, &str) -> bool,
    ) -> io::Result<()> {
        check_grant(&self.audio_revoked)?;
        let Self {
            audio_revoked: _,
            mut directory,
            filename,
            mut staged,
            stage_version,
            destination,
            mut media,
        } = self;
        stage_version.verify()?;
        let start = match destination {
            Destination::Vacant(index) => index,
            Destination::Reuse(existing) => {
                let base = directory.path.join(&filename);
                directory.verify()?;
                if !existing.unchanged(&base) {
                    return Err(io::Error::other(
                        "The existing media file changed. Import it again.",
                    ));
                }
                media.path = directory.reference(&base)?;
                if commit(media, &filename) {
                    directory.created.0.clear();
                }
                return Ok(());
            }
        };

        for index in start..1000 {
            let name = collision_name(&filename, index);
            let target = directory.path.join(name);
            let reference = directory.reference(&target)?;
            directory.verify()?;
            if occupied(&target)? {
                continue;
            }
            stage_version.verify()?;
            match staged.persist_noclobber(&target) {
                Ok(file) => {
                    drop(file);
                    directory.verify()?;
                    if !stage_version.file.unchanged(&target) {
                        return Err(io::Error::other(
                            "The published media file changed. Import it again.",
                        ));
                    }
                    media.path = reference;
                    if commit(media, &filename) {
                        directory.created.0.clear();
                    } else {
                        directory.verify()?;
                        if !stage_version.file.unchanged(&target) {
                            return Err(io::Error::other(format!(
                                "The unadopted media path changed. Kept {}.",
                                target.display()
                            )));
                        }
                        fs::remove_file(&target)?;
                    }
                    return Ok(());
                }
                Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                    staged = error.file;
                }
                Err(error) => return Err(error.error),
            }
        }
        Err(names_exhausted(&filename))
    }
}

fn occupied(path: &Path) -> io::Result<bool> {
    match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn names_exhausted(filename: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("Could not allocate a media filename for {filename}."),
    )
}

fn collision_name(filename: &str, index: usize) -> String {
    if index == 0 {
        return filename.into();
    }
    let name = Path::new(filename);
    let stem = name
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or(filename);
    match name.extension().and_then(|extension| extension.to_str()) {
        Some(extension) => format!("{stem}-{index:03}.{extension}"),
        None => format!("{stem}-{index:03}"),
    }
}

fn identical(
    staged: &mut File,
    mut existing: &File,
    mut remaining: u64,
    options: &Options,
) -> io::Result<bool> {
    staged.rewind()?;
    let mut left = vec![0; 64 * 1024];
    let mut right = vec![0; left.len()];
    while remaining > 0 {
        check_import(options)?;
        let length = remaining.min(left.len() as u64) as usize;
        staged.read_exact(&mut left[..length])?;
        existing.read_exact(&mut right[..length])?;
        if left[..length] != right[..length] {
            return Ok(false);
        }
        remaining -= length as u64;
    }
    Ok(true)
}
