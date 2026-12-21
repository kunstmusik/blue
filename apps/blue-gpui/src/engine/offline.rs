//! A one-shot Csound performance and a staged, validated PCM WAV.
use super::{Log, Performance, Process, executable};
use crate::audio_file_version::FileVersion;
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    thread,
    time::Duration,
};
use tempfile::{Builder, TempDir, TempPath};

const WORKING: u8 = 0;
const CANCELLED: u8 = 1;
const PUBLISHING: u8 = 2;

/// Cancellation and publication have a single winner, including when
/// cancellation races a successful engine exit.
#[derive(Default)]
pub(crate) struct Cancellation {
    state: AtomicU8,
    compilation: Arc<AtomicBool>,
}

impl Cancellation {
    pub(crate) fn request(&self) -> bool {
        if self
            .state
            .compare_exchange(WORKING, CANCELLED, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }
        self.compilation.store(true, Ordering::Release);
        true
    }

    pub(crate) fn compilation(&self) -> Arc<AtomicBool> {
        self.compilation.clone()
    }

    pub(crate) fn cancelled(&self) -> bool {
        self.state.load(Ordering::Acquire) == CANCELLED
    }

    pub(crate) fn check(&self) -> io::Result<()> {
        if self.cancelled() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
        }
        Ok(())
    }

    fn begin_publication(&self) -> io::Result<()> {
        self.state
            .compare_exchange(WORKING, PUBLISHING, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| ())
            .map_err(|_| io::Error::new(io::ErrorKind::Interrupted, "Publication unavailable"))
    }
}

/// Bind a destination to its parent before doing expensive work. An output
/// name is claimed only by the final atomic no-clobber publication.
pub(crate) struct Destination {
    requested: PathBuf,
    path: PathBuf,
    parent: fs::Metadata,
}

impl Destination {
    pub(crate) fn new(requested: &Path) -> io::Result<Self> {
        let filename = requested
            .file_name()
            .filter(|_| requested.is_absolute())
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "Choose an absolute file path")
            })?;
        let directory = requested.with_file_name("").canonicalize()?;
        let parent = fs::metadata(&directory)?;
        if !parent.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                "Choose an existing output directory",
            ));
        }
        let path = directory.join(filename);
        match path.symlink_metadata() {
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "The destination already exists. Choose a new file name.",
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        Ok(Self {
            requested: requested.into(),
            path,
            parent,
        })
    }

    pub(crate) fn directory(&self) -> &Path {
        self.path
            .parent()
            .expect("absolute destination with a filename")
    }

    fn verify_parent(&self) -> io::Result<()> {
        let directory = self.requested.with_file_name("").canonicalize()?;
        if self.path.parent() != Some(directory.as_path())
            || !same_parent(&self.parent, &fs::metadata(directory)?)
        {
            return Err(io::Error::other(
                "The output directory changed. Choose it again.",
            ));
        }
        Ok(())
    }

    fn publish(self, staged: TempPath, cancellation: &Cancellation) -> io::Result<PathBuf> {
        self.verify_parent()?;
        cancellation.begin_publication()?;
        self.persist(staged)
    }

    fn persist(self, staged: TempPath) -> io::Result<PathBuf> {
        staged.persist_noclobber(&self.path).map_err(|error| {
            if error.error.kind() == io::ErrorKind::AlreadyExists {
                io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "The destination already exists. Choose a new file name.",
                )
            } else {
                error.error
            }
        })?;
        Ok(self.path)
    }

    pub(crate) fn export_csd(self, csd: &str, cancellation: &Cancellation) -> io::Result<PathBuf> {
        cancellation.check()?;
        let staged = crate::atomic_file::stage(&self.path, |file| file.write_all(csd.as_bytes()))?;
        self.publish(staged.into_temp_path(), cancellation)
    }
}

fn same_parent(expected: &fs::Metadata, actual: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        actual.is_dir() && (expected.dev(), expected.ino()) == (actual.dev(), actual.ino())
    }
    #[cfg(not(unix))]
    {
        expected.is_dir() && actual.is_dir()
    }
}

pub(crate) struct StagedWave {
    pub(crate) metadata: blue_host::RenderWave,
    stage: WaveStage,
    destination: Destination,
}

// A stage can wait for subsequent render jobs. Never recursively remove a
// directory or unlink a replacement that appeared during that wait.
struct WaveStage {
    root: PathBuf,
    identity: same_file::Handle,
    version: Option<FileVersion>,
}

impl WaveStage {
    fn new(directory: TempDir) -> io::Result<Self> {
        let identity = same_file::Handle::from_path(directory.path())?;
        Ok(Self {
            root: directory.keep(),
            identity,
            version: None,
        })
    }

    fn path(&self) -> PathBuf {
        self.root.join("render.wav")
    }

    fn current(&self) -> bool {
        self.root
            .symlink_metadata()
            .is_ok_and(|entry| entry.is_dir())
            && same_file::Handle::from_path(&self.root).is_ok_and(|id| id == self.identity)
    }

    fn capture(&mut self) -> io::Result<()> {
        let path = self.path();
        if !self.current() || !path.symlink_metadata()?.is_file() {
            return Err(io::Error::other(
                "Expected a regular file in the render directory.",
            ));
        }
        self.version = Some(FileVersion::new(fs::File::open(path)?)?);
        Ok(())
    }

    fn finish(self, destination: Destination) -> io::Result<StagedWave> {
        if !self.current() {
            return Err(io::Error::other("The render directory changed."));
        }
        let (metadata, version) = sync_wave(&self.path())?;
        if !self
            .version
            .as_ref()
            .is_some_and(|original| original.matches(&version))
        {
            return Err(io::Error::other(
                "The WAV changed after the renderer exited.",
            ));
        }
        Ok(StagedWave {
            metadata,
            stage: self,
            destination,
        })
    }
}

impl Drop for WaveStage {
    fn drop(&mut self) {
        if !self.current() {
            return;
        }
        let path = self.path();
        if self
            .version
            .as_ref()
            .is_some_and(|version| version.unchanged(&path))
        {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir(&self.root);
    }
}

impl StagedWave {
    /// A caller such as Freeze can validate its document revision before
    /// publishing the staged artifact.
    pub(crate) fn publish(self, cancellation: &Cancellation) -> io::Result<PathBuf> {
        Self::publish_batch(vec![self], cancellation).map(PublishedWaves::accept)
    }

    /// Claim publication for the entire batch. The returned guard owns the
    /// new files until the caller accepts its corresponding project change.
    pub(crate) fn publish_batch(
        waves: Vec<Self>,
        cancellation: &Cancellation,
    ) -> io::Result<PublishedWaves> {
        if waves.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "No WAVs to publish",
            ));
        }
        cancellation.check()?;
        // Check every parent and source before the first visible change.
        // Individual checks run again at the point of each publication.
        for wave in &waves {
            wave.destination.verify_parent()?;
            wave.verify_staged()?;
        }
        cancellation.begin_publication()?;
        let mut published = PublishedWaves {
            files: Vec::with_capacity(waves.len()),
        };
        let result = (|| -> io::Result<()> {
            for mut wave in waves {
                wave.destination.verify_parent()?;
                wave.verify_staged()?;
                let mut file = TempPath::try_from_path(wave.stage.path())?;
                file.disable_cleanup(true);
                let path = wave.destination.persist(file)?;
                published.files.push(PublishedWave {
                    path,
                    version: wave.stage.version.take().expect("validated staged wave"),
                });
            }
            for wave in &published.files {
                if !wave.version.check_path(&wave.path)? {
                    return Err(io::Error::other(format!(
                        "The WAV changed during publication: {}",
                        wave.path.display()
                    )));
                }
            }
            Ok(())
        })();
        if let Err(error) = result {
            if let Err(cleanup) = published.rollback() {
                return Err(io::Error::new(
                    error.kind(),
                    format!("{error}. WAV rollback failed: {cleanup}"),
                ));
            }
            return Err(error);
        }
        Ok(published)
    }

    fn verify_staged(&self) -> io::Result<()> {
        if !self.stage.current()
            || !self
                .stage
                .version
                .as_ref()
                .is_some_and(|version| version.unchanged(&self.stage.path()))
        {
            return Err(io::Error::other(
                "The staged WAV changed before publication.",
            ));
        }
        Ok(())
    }
}

#[derive(Debug)]
pub(crate) struct PublishedWaves {
    files: Vec<PublishedWave>,
}

#[derive(Debug)]
struct PublishedWave {
    path: PathBuf,
    version: FileVersion,
}

impl PublishedWaves {
    pub(crate) fn accept(mut self) -> PathBuf {
        let last = self.files.pop().expect("published a nonempty WAV batch");
        self.files.clear();
        last.path
    }

    pub(crate) fn rollback(mut self) -> io::Result<()> {
        self.remove_owned()
    }

    fn remove_owned(&mut self) -> io::Result<()> {
        let mut outcome = Ok(());
        for wave in self.files.drain(..).rev() {
            // Keep the version's handle open through the identity check and
            // removal so the original file's ID cannot be recycled.
            let removed = wave.version.check_path(&wave.path).and_then(|owned| {
                if owned {
                    match fs::remove_file(&wave.path) {
                        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                        result => result,
                    }
                } else {
                    Ok(())
                }
            });
            outcome = outcome.and(removed);
        }
        outcome
    }
}

impl Drop for PublishedWaves {
    fn drop(&mut self) {
        let _ = self.remove_owned();
    }
}

pub(crate) fn stage_wave(
    text: &str,
    cwd: &Path,
    destination: Destination,
    message_level: u8,
    cancellation: &Cancellation,
    log: Log,
    mut progress: impl FnMut(f64),
) -> io::Result<StagedWave> {
    cancellation.check()?;
    let directory = Builder::new()
        .prefix(".blue-render-")
        .tempdir_in(destination.path.with_file_name(""))?;
    // Csound creates the output and is allowed to replace its inode. Validate
    // the file it actually closed rather than holding a pre-created handle.
    let mut stage = WaveStage::new(directory)?;
    let path = stage.path();
    let (mut command, snapshot) = Performance::command(&executable()?, text, Some(cwd))?;
    command
        .env("CSOUND7RC", "")
        .args(["-W", "-s"])
        .arg(format!("-m{message_level}"))
        .arg("-o")
        .arg(&path)
        .arg(&snapshot);
    let result = perform(&mut command, cancellation, log, &mut progress);
    // The child has exited. Capture even a partial output for guarded
    // cleanup when cancellation or WAV validation fails.
    let capture = stage.capture();
    result?;
    cancellation.check()?;
    capture?;
    stage.finish(destination)
}

fn sync_wave(path: &Path) -> io::Result<(blue_host::RenderWave, FileVersion)> {
    // The engine has exited and the path is inside a private staging folder.
    // Verify the entry itself before opening it to reject links and special files.
    let regular_file = |metadata: &fs::Metadata| {
        if metadata.is_file() {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Expected a regular staged WAV file",
            ))
        }
    };
    regular_file(&path.symlink_metadata()?)?;
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    regular_file(&file.metadata()?)?;
    let metadata = blue_host::validate_render_wave(&file)
        .map_err(|error| io::Error::new(error.kind(), format!("Incomplete PCM WAV: {error}")))?;
    file.sync_all()?;
    Ok((metadata, FileVersion::new(file)?))
}

fn perform(
    command: &mut Command,
    cancellation: &Cancellation,
    log: Log,
    progress: &mut impl FnMut(f64),
) -> io::Result<()> {
    cancellation.check()?;
    let mut run = Process::spawn(command, log, None)?;
    loop {
        cancellation.check()?;
        if let Some(seconds) = run.progress.seconds() {
            progress(seconds);
        }
        if let Some(exit) = run.child.try_wait()?
            && !run.draining()
        {
            return if exit.success() {
                Ok(())
            } else {
                Err(io::Error::other(format!("Csound failed ({exit}).")))
            };
        }
        thread::sleep(Duration::from_millis(15));
    }
}

#[cfg(test)]
mod tests;
