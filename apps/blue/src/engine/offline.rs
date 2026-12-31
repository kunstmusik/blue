//! A one-shot Csound performance and staged, validated PCM audio.
use super::{Log, Performance, Process, executable};
use crate::{atomic_file::OwnedStage, audio_file_version::FileVersion};
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc,
    },
    time::Duration,
};
#[cfg(test)]
use std::{sync::OnceLock, time::Instant};
use tempfile::{Builder, TempDir, TempPath};

pub(crate) mod command;
mod header;
pub(crate) mod open;
use command::{Container, Format, RenderPlan, SampleFormat};

const PCM16_WAV: Format = Format {
    container: Container::Wav,
    sample: Some(SampleFormat::Short),
};

const WORKING: u8 = 0;
const CANCELLED: u8 = 1;
const PUBLISHING: u8 = 2;

/// Cancellation and publication have a single winner, including when
/// cancellation races a successful engine exit.
pub(crate) struct Cancellation {
    state: AtomicU8,
    compilation: Arc<AtomicBool>,
    wake: mpsc::SyncSender<()>,
    // Only the worker takes this guard. Freeze reuses the job for sequential stages.
    polling: Mutex<mpsc::Receiver<()>>,
    #[cfg(test)]
    first_child: OnceLock<Arc<ExitProbe>>,
}

impl Default for Cancellation {
    fn default() -> Self {
        let (wake, polling) = mpsc::sync_channel(1);
        Self {
            state: AtomicU8::new(WORKING),
            compilation: Arc::default(),
            wake,
            polling: Mutex::new(polling),
            #[cfg(test)]
            first_child: OnceLock::new(),
        }
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct ChildExit {
    pub(crate) reaped_at: Instant,
    pub(crate) kill_requested: bool,
    pub(crate) observed_at: Option<Instant>,
}

#[cfg(test)]
#[derive(Default)]
pub(super) struct ExitProbe {
    reaped: OnceLock<(Instant, bool)>,
    observed_at: OnceLock<Instant>,
}

#[cfg(test)]
impl ExitProbe {
    pub(super) fn reaped(&self, kill_requested: bool) {
        self.reaped.get_or_init(|| (Instant::now(), kill_requested));
    }

    fn observed_cancel(&self) {
        // The child may already have exited while its readers are still draining.
        self.observed_at.get_or_init(Instant::now);
    }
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
        // Only the winning request sends. Buffer it even between the check and wait.
        let _ = self.wake.try_send(());
        true
    }

    #[cfg(test)]
    fn start_probe(&self) -> Option<Arc<ExitProbe>> {
        let probe = Arc::new(ExitProbe::default());
        self.first_child.set(probe.clone()).ok()?;
        Some(probe)
    }

    /// First child only. A kill request does not prove the signal ended the process.
    #[cfg(test)]
    pub(crate) fn child_exit(&self) -> Option<ChildExit> {
        let probe = self.first_child.get()?;
        let &(reaped_at, kill_requested) = probe.reaped.get()?;
        Some(ChildExit {
            reaped_at,
            kill_requested,
            observed_at: probe.observed_at.get().copied(),
        })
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
    #[cfg(not(windows))]
    parent: fs::Metadata,
    #[cfg(windows)]
    parent: blue_host::engine::WindowsExportDirectory,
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
        #[cfg(windows)]
        let (parent, metadata) = blue_host::engine::WindowsExportDirectory::pin(&directory)?;
        #[cfg(not(windows))]
        let parent = fs::metadata(&directory)?;
        #[cfg(not(windows))]
        let metadata = &parent;
        if !metadata.is_dir() {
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
        #[cfg(windows)]
        let unchanged = self.parent.matches(&directory)?;
        #[cfg(not(windows))]
        let unchanged = same_parent(&self.parent, &fs::metadata(&directory)?);
        if self.path.parent() != Some(directory.as_path()) || !unchanged {
            return Err(io::Error::other(
                "The output directory changed. Choose it again.",
            ));
        }
        Ok(())
    }

    fn publish(self, staged: OwnedStage, cancellation: &Cancellation) -> io::Result<PathBuf> {
        self.verify_parent()?;
        cancellation.begin_publication()?;
        staged
            .persist_noclobber(&self.path)
            .map_err(publication_error)?;
        Ok(self.path)
    }

    pub(crate) fn export_csd(self, csd: &str, cancellation: &Cancellation) -> io::Result<PathBuf> {
        cancellation.check()?;
        self.verify_parent()?;
        let staged = OwnedStage::new_checked(
            &self.path,
            |file| file.write_all(csd.as_bytes()),
            #[cfg(windows)]
            self.parent.is_exfat(),
        )?;
        self.publish(staged, cancellation)
    }
}

fn publication_error(error: io::Error) -> io::Error {
    if error.kind() == io::ErrorKind::AlreadyExists {
        io::Error::new(
            io::ErrorKind::AlreadyExists,
            "The destination already exists. Choose a new file name.",
        )
    } else {
        error
    }
}

#[cfg(not(windows))]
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
    /// Known only for PCM16 WAV and AIFF.
    pub(crate) metadata: Option<blue_host::RenderWave>,
    stage: WaveStage,
    destination: Destination,
}

// A stage can wait for subsequent render jobs. Never recursively remove a
// directory or unlink a replacement that appeared during that wait.
struct WaveStage {
    /// `None` when project options choose the container.
    format: Option<Format>,
    root: PathBuf,
    identity: same_file::Handle,
    version: Option<FileVersion>,
    #[cfg(windows)]
    exfat: bool,
}

impl WaveStage {
    fn new(directory: TempDir, #[cfg(windows)] destination: &Destination) -> io::Result<Self> {
        let identity = same_file::Handle::from_path(directory.path())?;
        Ok(Self {
            root: directory.keep(),
            format: Some(PCM16_WAV),
            identity,
            version: None,
            #[cfg(windows)]
            exfat: destination.parent.is_exfat(),
        })
    }

    fn path(&self) -> PathBuf {
        let extension = self
            .format
            .map_or("audio", |format| format.container.extension());
        self.root.join(format!("render.{extension}"))
    }

    fn current(&self) -> bool {
        self.root
            .symlink_metadata()
            .is_ok_and(|entry| entry.is_dir())
            && same_file::Handle::from_path(&self.root).is_ok_and(|id| {
                #[cfg(windows)]
                if self.exfat
                    && !blue_host::engine::WindowsExportDirectory::same_exfat_entry(
                        self.identity.as_file(),
                        id.as_file(),
                    )
                    .unwrap_or(false)
                {
                    return false;
                }
                id == self.identity
            })
    }

    fn unchanged(&self, path: &Path) -> bool {
        self.version.as_ref().is_some_and(|version| {
            #[cfg(windows)]
            if self.exfat {
                return version.check_exfat_export(path, false).unwrap_or(false);
            }
            version.unchanged(path)
        })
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
        let (metadata, version) = sync_render(&self.path(), self.format)?;
        if !self
            .version
            .as_ref()
            .is_some_and(|original| original.matches(&version))
        {
            return Err(io::Error::other(
                "The audio file changed after the renderer exited.",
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
        #[cfg(windows)]
        if self.exfat {
            if self.unchanged(&path)
                && let Some(version) = self.version.take()
            {
                let _ = version.remove_exfat_export(&path);
                // Close the retained reader to complete a pending delete
                // before deleting the now-empty stage directory by handle.
            }
            let _ = blue_host::engine::WindowsExportDirectory::remove_exfat_entry(
                self.identity.as_file(),
                &self.root,
                None,
            );
            return;
        }
        if self.unchanged(&path) {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir(&self.root);
    }
}

impl StagedWave {
    /// Refuse audio that the Audio Player cannot read.
    pub(crate) fn check_playable(&self) -> io::Result<()> {
        blue_host::validate_playable_wave(&fs::File::open(self.stage.path())?).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("Render and Play needs a playable WAV file: {error}"),
            )
        })
    }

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
                "No audio files to publish",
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
                let path = wave.destination.path;
                file.persist_noclobber(&path)
                    .map_err(|e| publication_error(e.error))?;
                published.files.push(PublishedWave {
                    path,
                    #[cfg(windows)]
                    exfat: wave.stage.exfat,
                    version: wave.stage.version.take().expect("validated staged wave"),
                });
            }
            for wave in &published.files {
                if !wave.check_path()? {
                    return Err(io::Error::other(format!(
                        "The audio file changed during publication: {}",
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
                    format!("{error}. Audio rollback failed: {cleanup}"),
                ));
            }
            return Err(error);
        }
        Ok(published)
    }

    fn verify_staged(&self) -> io::Result<()> {
        if !self.stage.current() || !self.stage.unchanged(&self.stage.path()) {
            return Err(io::Error::other(
                "The staged audio file changed before publication.",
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
    #[cfg(windows)]
    exfat: bool,
}

impl PublishedWave {
    fn check_path(&self) -> io::Result<bool> {
        #[cfg(windows)]
        if self.exfat {
            return self.version.check_exfat_export(&self.path, true);
        }
        self.version.check_path(&self.path)
    }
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
            #[cfg(windows)]
            if wave.exfat {
                outcome = outcome.and(wave.version.remove_exfat_export(&wave.path));
                continue;
            }
            // Keep the version's handle open through the identity check and
            // removal so the original file's ID cannot be recycled.
            let removed = wave.check_path().and_then(|owned| {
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

/// Freeze always writes PCM16 WAV, whatever Disk Render is configured to do.
fn freeze_plan(message_level: u8) -> RenderPlan {
    RenderPlan {
        args: vec![
            "-d".into(),
            "-W".into(),
            "-s".into(),
            format!("-m{message_level}"),
        ],
        resolved: Some(PCM16_WAV),
    }
}

pub(crate) fn stage_wave(
    text: &str,
    cwd: &Path,
    destination: Destination,
    message_level: u8,
    cancellation: &Cancellation,
    log: Log,
    progress: impl FnMut(f64),
) -> io::Result<StagedWave> {
    stage_audio(
        text,
        cwd,
        destination,
        &freeze_plan(message_level),
        cancellation,
        log,
        progress,
    )
}

pub(crate) fn stage_audio(
    text: &str,
    cwd: &Path,
    destination: Destination,
    plan: &RenderPlan,
    cancellation: &Cancellation,
    log: Log,
    mut progress: impl FnMut(f64),
) -> io::Result<StagedWave> {
    cancellation.check()?;
    destination.verify_parent()?;
    let directory = Builder::new()
        .prefix(".blue-render-")
        .tempdir_in(destination.path.with_file_name(""))?;
    // Csound creates the output and is allowed to replace its inode. Validate
    // the file it actually closed rather than holding a pre-created handle.
    let mut stage = WaveStage::new(
        directory,
        #[cfg(windows)]
        &destination,
    )?;
    stage.format = plan.resolved;
    let path = stage.path();
    let (mut command, snapshot) = Performance::command(&executable()?, text, Some(cwd))?;
    command
        .env("CSOUND7RC", "")
        .args(&plan.args)
        .arg("-o")
        .arg(&path)
        .arg(&snapshot);
    let result = perform(&mut command, cancellation, log, &mut progress);
    // The child has exited. Capture even a partial output for guarded
    // cleanup when cancellation or audio validation fails.
    let capture = stage.capture();
    result?;
    cancellation.check()?;
    capture.map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => io::Error::other(
            "Csound finished without writing audio. Check the project's Disk Advanced Settings.",
        ),
        _ => error,
    })?;
    stage.finish(destination)
}

#[cfg(test)]
fn sync_wave(path: &Path) -> io::Result<(Option<blue_host::RenderWave>, FileVersion)> {
    sync_render(path, Some(PCM16_WAV))
}

fn sync_render(
    path: &Path,
    format: Option<Format>,
) -> io::Result<(Option<blue_host::RenderWave>, FileVersion)> {
    // The engine has exited and the path is inside a private staging folder.
    // Verify the entry itself before opening it to reject links and special files.
    let regular_file = |metadata: &fs::Metadata| {
        if metadata.is_file() {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Expected a regular staged audio file",
            ))
        }
    };
    regular_file(&path.symlink_metadata()?)?;
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    regular_file(&file.metadata()?)?;
    let metadata = match format {
        Some(PCM16_WAV) => blue_host::validate_render_wave(&file).map(Some),
        Some(Format {
            container: Container::Aiff,
            sample: Some(SampleFormat::Short),
        }) => validate_aiff(&file).map(Some),
        expected => header::validate(&file, path, expected).map(|()| None),
    }
    .map_err(|error| io::Error::new(error.kind(), format!("Incomplete audio: {error}")))?;
    file.sync_all()?;
    Ok((metadata, FileVersion::new(file)?))
}

// Strictly validate the uncompressed AIFF produced by the managed renderer.
pub(crate) fn validate_aiff(mut file: &fs::File) -> io::Result<blue_host::RenderWave> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid PCM AIFF");
    let len = file.metadata()?.len();
    file.seek(SeekFrom::Start(0))?;
    let mut h = [0u8; 12];
    file.read_exact(&mut h)?;
    let end = 8 + u64::from(u32::from_be_bytes(h[4..8].try_into().unwrap()));
    if &h[..4] != b"FORM" || &h[8..] != b"AIFF" || end != len {
        return Err(invalid());
    }
    let mut pos = 12u64;
    let mut comm = None;
    let mut sound = None;
    for _ in 0..4096 {
        if pos == end {
            break;
        }
        if pos + 8 > end {
            return Err(invalid());
        }
        file.seek(SeekFrom::Start(pos))?;
        let mut chunk = [0u8; 8];
        file.read_exact(&mut chunk)?;
        let size = u64::from(u32::from_be_bytes(chunk[4..].try_into().unwrap()));
        let start = pos + 8;
        pos = start + size + size % 2;
        if pos > end {
            return Err(invalid());
        }
        match &chunk[..4] {
            b"COMM" => {
                if size != 18 || comm.is_some() {
                    return Err(invalid());
                }
                let mut c = [0u8; 18];
                file.read_exact(&mut c)?;
                let channels = u32::from(u16::from_be_bytes(c[0..2].try_into().unwrap()));
                let frames = u64::from(u32::from_be_bytes(c[2..6].try_into().unwrap()));
                let bits = u16::from_be_bytes(c[6..8].try_into().unwrap());
                let exponent = u16::from_be_bytes(c[8..10].try_into().unwrap());
                let mantissa = u64::from_be_bytes(c[10..18].try_into().unwrap());
                if channels == 0
                    || channels > i16::MAX as u32
                    || frames == 0
                    || bits != 16
                    || !(16383..=16414).contains(&exponent)
                    || mantissa >> 63 != 1
                {
                    return Err(invalid());
                }
                let shift = u32::from(16446 - exponent);
                let rate = mantissa.checked_shr(shift).ok_or_else(invalid)?;
                if rate == 0 || rate > u64::from(u32::MAX) || (rate << shift) != mantissa {
                    return Err(invalid());
                }
                comm = Some(blue_host::RenderWave {
                    channels,
                    sample_rate: rate as u32,
                    frames,
                });
            }
            b"SSND" => {
                if size < 8 || sound.is_some() {
                    return Err(invalid());
                }
                let mut header = [0u8; 8];
                file.read_exact(&mut header)?;
                let offset = u64::from(u32::from_be_bytes(header[..4].try_into().unwrap()));
                let block_size = u32::from_be_bytes(header[4..].try_into().unwrap());
                if offset != 0 || block_size != 0 {
                    return Err(invalid());
                }
                sound = Some(size - 8 - offset);
            }
            _ => {}
        }
    }
    let info = comm.ok_or_else(invalid)?;
    if pos != end
        || sound
            != info
                .frames
                .checked_mul(u64::from(info.channels))
                .and_then(|v| v.checked_mul(2))
    {
        return Err(invalid());
    }
    Ok(info)
}

fn perform(
    command: &mut Command,
    cancellation: &Cancellation,
    log: Log,
    progress: &mut impl FnMut(f64),
) -> io::Result<()> {
    cancellation.check()?;
    let polling = cancellation
        .polling
        .try_lock()
        .map_err(|_| io::Error::other("Offline render worker unavailable"))?;
    let mut run = Process::spawn_with_progress(command, log, None, true)?;
    #[cfg(test)]
    {
        run.offline_exit = cancellation.start_probe();
    }
    loop {
        let check = cancellation.check();
        #[cfg(test)]
        if check.is_err()
            && let Some(probe) = &run.offline_exit
        {
            probe.observed_cancel();
        }
        check?;
        if let Some(seconds) = run.progress.seconds() {
            progress(seconds);
        }
        let status = run.child.try_wait()?;
        #[cfg(test)]
        if status.is_some()
            && let Some(probe) = &run.offline_exit
        {
            probe.reaped(false);
        }
        if let Some(exit) = status
            && !run.draining()
        {
            return if exit.success() {
                Ok(())
            } else {
                Err(io::Error::other(format!("Csound failed ({exit}).")))
            };
        }
        // Keep normal progress and exit polling at the same cadence.
        let _ = polling.recv_timeout(Duration::from_millis(15));
    }
}

#[cfg(test)]
pub(crate) use tests::staged_wave;

#[cfg(test)]
mod tests;
