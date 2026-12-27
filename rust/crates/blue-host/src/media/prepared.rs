//! Prepare grant-bound Track recordings from immutable bytes. Each playback
//! pass captures its own source set and verifies it again before publication.
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod render;
#[cfg(test)]
mod tests;

use super::Search;
use crate::{Options, engine::EngineError, wav};
use blue_data::project::{
    CompileError, HostReply, HostRequest, PreparedTrackEvent, PreparedTrackScore,
    PreparedTrackStretch, ProjectDocument,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    fs::{self, File, Metadata},
    io::{self, Cursor, Read},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_RETAINED_BYTES: u64 = 128 * 1024 * 1024;
const MAX_STAGED_BYTES: u64 = 128 * 1024 * 1024;
const WAVE_HEADER_BYTES: u64 = 56;
// The native reader separately checks the total decoded f64 sample budget.
const MAX_READER_SAMPLES: u64 = 256 * 1024 * 1024 / 8;
const CHUNK_BYTES: usize = 64 * 1024;

#[derive(Clone)]
pub struct PreparedTrackMedia {
    pub(crate) score: PreparedTrackScore,
    media: Arc<Media>,
}

impl PreparedTrackMedia {
    /// A capability refusal can precede staging. Recheck the authorized bytes
    /// before allowing a fallback that reopens the original recordings.
    pub fn verify_fallback(&self, cancelled: &AtomicBool) -> Result<(), EngineError> {
        let deadline = Instant::now() + Duration::from_secs(5);
        self.verify_sources(|| check(cancelled, deadline, "verify Track fallback"))
    }

    pub fn matches_plan(&self, plan: &blue_data::project::EnginePlan) -> bool {
        plan.matches_track_source(&self.score)
    }

    /// Whether `plan`'s controls and gates are exactly this reader graph's.
    pub fn matches_catalog(&self, plan: &blue_data::project::EnginePlan) -> bool {
        let score = &self.score;
        plan.matches_shared_startup(&score.document, score.revision, &score.startup)
    }

    /// Project identity and selected entry captured by this candidate.
    pub fn scope(&self) -> (&str, u32, f64) {
        (
            &self.score.document,
            self.score.revision,
            self.score.start_beat,
        )
    }

    pub(crate) fn recording(&self, media_id: u64) -> Option<&Recording> {
        self.media.recordings.get(&media_id).map(Arc::as_ref)
    }

    pub(crate) fn grant_current(&self) -> bool {
        !self.media.revoked.load(Ordering::Acquire)
    }

    pub(crate) fn verify_sources(
        &self,
        mut check: impl FnMut() -> Result<(), EngineError>,
    ) -> Result<(), EngineError> {
        let mut verify = || {
            check_grant(&self.media.revoked)?;
            check()
        };
        verify()?;
        verify_sources(&self.media.search, &self.media.sources, &mut verify)
    }
}

fn check_grant(revoked: &AtomicBool) -> Result<(), EngineError> {
    if revoked.load(Ordering::Acquire) {
        return Err(EngineError::InvalidInput(
            "Audio folder access has been withdrawn.".into(),
        ));
    }
    Ok(())
}

struct Media {
    revoked: Arc<AtomicBool>,
    search: Search,
    sources: BTreeMap<PathBuf, Source>,
    recordings: BTreeMap<u64, Arc<Recording>>,
}

fn verify_sources(
    search: &Search,
    sources: &BTreeMap<PathBuf, Source>,
    check: &mut impl FnMut() -> Result<(), EngineError>,
) -> Result<(), EngineError> {
    let mut verified = Vec::with_capacity(sources.len());
    for (path, source) in sources {
        let (file, identity) = source.verify(search, path, check)?;
        verified.push((path, source, file, identity));
    }
    // Reading later files can take much longer than resolving all paths.
    // Keep each verified handle alive through the final metadata sweep.
    // This narrows the race, but a filesystem offers no atomic multi-file
    // snapshot. Only the private captured bytes can reach the engine.
    for (path, source, file, identity) in &verified {
        source.verify_paths(search, path, check)?;
        verify_open_source(path, identity, file)?;
    }
    check()
}

struct Source {
    identity: SourceIdentity,
    authored: BTreeSet<String>,
    reply: HostReply,
    recording: Arc<Recording>,
}

pub(crate) struct Recording {
    bytes: Vec<u8>,
}

impl Recording {
    pub(crate) fn chunks(&self) -> impl Iterator<Item = &[u8]> {
        self.bytes.chunks(CHUNK_BYTES)
    }
}

#[derive(Debug)]
pub enum TrackMediaPreparationError {
    /// This project is outside the scope of the prepared reader path.
    Ineligible(CompileError),
    /// An eligible recording or its authorization could not be verified.
    Media(EngineError),
}

impl fmt::Display for TrackMediaPreparationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ineligible(error) => error.fmt(f),
            Self::Media(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for TrackMediaPreparationError {}

/// Prepare original-speed Track recordings without an engine process.
pub fn prepare_track_media(
    document: &ProjectDocument,
    options: &Options,
) -> Result<PreparedTrackMedia, TrackMediaPreparationError> {
    prepare(document, options, None, None, false)
}

/// Prepare Track recordings and render any qualified stretch excerpts using
/// the supplied Blue Engine executable. The worker receives stock CSD only.
pub fn prepare_track_media_with_engine(
    document: &ProjectDocument,
    options: &Options,
    executable: &Path,
) -> Result<PreparedTrackMedia, TrackMediaPreparationError> {
    prepare(document, options, Some((executable, None)), None, false)
}

/// Verify each captured source against the ordinary playback plan before
/// deciding whether an unsupported reader can use that plan.
pub fn prepare_track_media_for_plan(
    document: &ProjectDocument,
    options: &Options,
    executable: Option<&Path>,
    plan: &blue_data::project::EnginePlan,
) -> Result<PreparedTrackMedia, TrackMediaPreparationError> {
    prepare(
        document,
        options,
        executable.map(|p| (p, None)),
        Some(plan),
        false,
    )
}

/// Use the same engine and Csound library captured by the managed playback owner.
/// `metering` is the ordinary plan's decision, so a shared candidate and the
/// plan it may replace carry the same taps.
pub fn prepare_track_media_with_runtime(
    document: &ProjectDocument,
    options: &Options,
    runtime: Option<(&Path, Option<&Path>)>,
    plan: &blue_data::project::EnginePlan,
    metering: bool,
) -> Result<PreparedTrackMedia, TrackMediaPreparationError> {
    prepare(document, options, runtime, Some(plan), metering)
}

fn prepare(
    document: &ProjectDocument,
    options: &Options,
    executable: Option<(&Path, Option<&Path>)>,
    plan: Option<&blue_data::project::EnginePlan>,
    metering: bool,
) -> Result<PreparedTrackMedia, TrackMediaPreparationError> {
    capture(
        &options.clone().with_project_media(document),
        executable,
        plan,
        |host| document.prepare_track_score_with(host, metering),
    )
}

/// Only a grant-bound, captured recording can enter the audio launcher.
/// The public score returned to the UI is a projection, never launch authority.
#[derive(Clone)]
pub struct PreparedClipMedia {
    pub(crate) launcher: blue_data::project::PreparedClipScore,
    pub(crate) recording: PreparedTrackMedia,
}

pub fn prepare_launcher(
    document: &ProjectDocument,
    metering: bool,
    options: &Options,
) -> Result<
    (
        blue_data::project::PreparedClipScore,
        blue_data::project::EnginePlan,
        Option<PreparedClipMedia>,
    ),
    String,
> {
    if !document.has_audio_bins() {
        return crate::prepare_clips(document, metering, options)
            .map(|(score, plan)| (score, plan, None));
    }
    let mut launcher = None;
    let recording = capture(
        &options.clone().with_project_media(document),
        None,
        None,
        |host| {
            let (score, track) = document.prepare_audio_bin(metering, host)?;
            launcher = Some(score);
            Ok(track)
        },
    )
    .map_err(|e| e.to_string())?;
    let launcher = launcher.ok_or("Missing captured audio bin.")?;
    let plan = document
        .bind_launcher_plan(&launcher.startup)
        .map_err(|error| error.to_string())?;
    options.check()?;
    Ok((
        launcher.clone(),
        plan,
        Some(PreparedClipMedia {
            launcher,
            recording,
        }),
    ))
}

fn capture(
    options: &Options,
    executable: Option<(&Path, Option<&Path>)>,
    plan: Option<&blue_data::project::EnginePlan>,
    compile: impl FnOnce(
        &mut blue_data::project::CompileHost<'_>,
    ) -> Result<PreparedTrackScore, CompileError>,
) -> Result<PreparedTrackMedia, TrackMediaPreparationError> {
    use TrackMediaPreparationError::{Ineligible, Media as MediaError};
    let deadline = Instant::now().checked_add(options.timeout).ok_or_else(|| {
        MediaError(EngineError::InvalidInput(
            "invalid audio preparation timeout".into(),
        ))
    })?;
    let mut check = || {
        check_grant(&options.audio_revoked)?;
        check(&options.cancelled, deadline, "prepare Track recording")
    };
    check().map_err(MediaError)?;
    let search = Search::new(options);
    let search = search.as_ref();
    let mut sources = BTreeMap::new();
    let mut budget = Budget::default();
    let mut failure = None;
    let score = compile(&mut |request| {
        let result = match request {
            HostRequest::Audio { path } => search
                .ok_or_else(|| {
                    EngineError::InvalidInput("Authorize the Track audio folder first".into())
                })
                .and_then(|search| {
                    let result = observe_source(search, path.clone(), &mut sources, &mut budget, &mut check);
                    if let Some(plan) = plan {
                        let observation;
                        let reply = match &result {
                            Ok(reply) => reply,
                            Err(EngineError::UnsupportedCapability(_)) => {
                                // A quota can reject a file before capture.
                                let file = search.resolve(Path::new(&path)).map_err(media_read)?;
                                check()?;
                                observation = crate::audio_reply(file).map_err(media_read)?;
                                &observation
                            }
                            Err(_) => return result,
                        };
                        if !plan.matches_track_observation(&path, reply) {
                            return Err(EngineError::InvalidInput(
                                "Track recording changed between compilation and preparation. Play again.".into()
                            ));
                        }
                    }
                    result
                }),
            _ => Err(EngineError::Protocol("unexpected Track host request")),
        };
        result.map_err(|error| {
            let description = error.to_string();
            failure = Some(error);
            description
        })
    });
    let result = match failure {
        Some(error) => Err(MediaError(error)),
        None => score.map_err(Ineligible).and_then(|score| {
            prepare_recordings(&score.events, &sources, executable, &mut budget, &mut check)
                .map(|recordings| (score, recordings))
                .map_err(MediaError)
        }),
    };
    let (score, recordings) = verify_preparation(result, search, &sources, &mut check)?;
    let search = search.ok_or(MediaError(EngineError::Protocol(
        "unverified Track audio folder",
    )))?;
    Ok(PreparedTrackMedia {
        score,
        media: Arc::new(Media {
            revoked: options.audio_revoked.clone(),
            search: search.to_owned(),
            sources,
            recordings,
        }),
    })
}

fn verify_preparation<T>(
    result: Result<T, TrackMediaPreparationError>,
    search: Option<&Search>,
    sources: &BTreeMap<PathBuf, Source>,
    check: &mut impl FnMut() -> Result<(), EngineError>,
) -> Result<T, TrackMediaPreparationError> {
    use TrackMediaPreparationError::{Ineligible, Media};
    if matches!(
        &result,
        Ok(_) | Err(Ineligible(_) | Media(EngineError::UnsupportedCapability(_)))
    ) {
        // An ineligible or unsupported candidate may reopen the originals
        // on ordinary playback. A changed capture must reach the caller as
        // a failure even if preparation stopped before all sources resolved.
        if let Some(search) = search {
            verify_sources(search, sources, check).map_err(Media)?;
        } else {
            check().map_err(Media)?;
        }
    }
    result
}

fn prepare_recordings(
    events: &[PreparedTrackEvent],
    sources: &BTreeMap<PathBuf, Source>,
    executable: Option<(&Path, Option<&Path>)>,
    budget: &mut Budget,
    check: &mut impl FnMut() -> Result<(), EngineError>,
) -> Result<BTreeMap<u64, Arc<Recording>>, EngineError> {
    // Reserve the complete reader set before starting any renderer. Each
    // reader material is staged to its own native path, including authored
    // aliases that shared an original capture by canonical path.
    let mut readers = BTreeMap::new();
    for event in events {
        check()?;
        let std::collections::btree_map::Entry::Vacant(entry) = readers.entry(event.media_id)
        else {
            continue;
        };
        let source = sources
            .get(Path::new(&event.path))
            .filter(|source| source.authored.contains(&event.authored_path))
            .ok_or(EngineError::Protocol("unverified Track recording"))?;
        let bytes = if let Some(stretch) = &event.stretch {
            let bytes = derived_wave_bytes(stretch)?;
            budget.retain(bytes)?;
            budget.admit_reader(stretch.output_frames, stretch.channels)?;
            bytes
        } else {
            budget.admit_reader(event.frames, event.channels)?;
            source.recording.bytes.len() as u64
        };
        budget.stage(bytes)?;
        entry.insert((event, &source.recording));
    }

    readers
        .into_iter()
        .map(|(id, (event, source))| {
            check()?;
            let recording = if let Some(stretch) = &event.stretch {
                let executable = executable.ok_or(EngineError::UnsupportedCapability(
                    "Scheduled Track stretching requires the Blue Engine renderer",
                ))?;
                Arc::new(render_stretch(executable, stretch, source, check)?)
            } else {
                source.clone()
            };
            Ok((id, recording))
        })
        .collect()
}

fn derived_wave_bytes(stretch: &PreparedTrackStretch) -> Result<u64, EngineError> {
    stretch
        .output_frames
        .checked_mul(u64::from(stretch.channels) * 8)
        .and_then(|bytes| bytes.checked_add(WAVE_HEADER_BYTES))
        .ok_or(EngineError::UnsupportedCapability(
            "The prepared Track audio exceeds the WAV size budget",
        ))
}

fn observe_source(
    search: &Search,
    authored: String,
    sources: &mut BTreeMap<PathBuf, Source>,
    budget: &mut Budget,
    check: &mut impl FnMut() -> Result<(), EngineError>,
) -> Result<HostReply, EngineError> {
    check()?;
    let path = search
        .resolve(Path::new(&authored))
        .map_err(|error| EngineError::Io("Locate Track recording", error))?;
    use std::collections::btree_map::Entry;
    let source = match sources.entry(path) {
        Entry::Occupied(entry) => entry.into_mut(),
        Entry::Vacant(entry) => {
            let (reply, recording, identity) = capture_source(entry.key(), budget, check)?;
            entry.insert(Source {
                identity,
                authored: BTreeSet::new(),
                reply,
                recording: Arc::new(recording),
            })
        }
    };
    source.authored.insert(authored);
    Ok(source.reply.clone())
}

fn capture_source(
    path: &Path,
    budget: &mut Budget,
    check: &mut impl FnMut() -> Result<(), EngineError>,
) -> Result<(HostReply, Recording, SourceIdentity), EngineError> {
    let text = path
        .to_str()
        .ok_or_else(|| EngineError::InvalidInput("Non-Unicode Track recording path".into()))?;
    let (mut file, before) = open_source(path, check)?;
    budget.retain(before.metadata.len())?;
    let mut bytes = vec![0; before.metadata.len() as usize];
    for chunk in bytes.chunks_mut(CHUNK_BYTES) {
        check()?;
        file.read_exact(chunk).map_err(media_read)?;
    }
    ensure_eof(&mut file)?;
    verify_open_source(path, &before, &file)?;
    let (channels, sample_rate, frames) =
        wav(&mut Cursor::new(&bytes), before.metadata.len()).map_err(media_read)?;
    Ok((
        HostReply::Audio {
            path: text.into(),
            channels,
            sample_rate,
            frames,
        },
        Recording { bytes },
        before,
    ))
}

impl Source {
    fn verify(
        &self,
        search: &Search,
        path: &Path,
        check: &mut impl FnMut() -> Result<(), EngineError>,
    ) -> Result<(File, SourceIdentity), EngineError> {
        self.verify_paths(search, path, check)?;
        let (mut file, before) = open_source(path, check)?;
        if !self.identity.matches(&before)
            || before.metadata.len() != self.recording.bytes.len() as u64
        {
            return Err(changed());
        }
        let mut buffer = vec![0; CHUNK_BYTES];
        for expected in self.recording.chunks() {
            check()?;
            let actual = &mut buffer[..expected.len()];
            file.read_exact(actual).map_err(media_read)?;
            if actual != expected {
                return Err(changed());
            }
        }
        ensure_eof(&mut file)?;
        verify_open_source(path, &before, &file)?;
        self.verify_paths(search, path, check)?;
        Ok((file, before))
    }

    fn verify_paths(
        &self,
        search: &Search,
        path: &Path,
        check: &mut impl FnMut() -> Result<(), EngineError>,
    ) -> Result<(), EngineError> {
        for authored in &self.authored {
            check()?;
            let resolved = search
                .resolve(Path::new(authored))
                .map_err(|error| EngineError::Io("Recheck Track recording", error))?;
            if resolved != path {
                return Err(changed());
            }
        }
        Ok(())
    }
}

struct SourceIdentity {
    metadata: Metadata,
    #[cfg(windows)]
    id: crate::engine::WindowsFileIdentity,
    // Keep the volume/file ID allocated until this capture retires, even
    // when the source path is replaced between launches.
    #[cfg(windows)]
    _retained: File,
}

impl SourceIdentity {
    fn read(path: &Path, file: &File) -> Result<Self, EngineError> {
        let metadata = file.metadata().map_err(media_read)?;
        #[cfg(windows)]
        let id = crate::engine::WindowsFileIdentity::read(file).map_err(media_read)?;
        #[cfg(not(windows))]
        let _ = path;
        Ok(Self {
            metadata,
            #[cfg(windows)]
            _retained: id.retain(path).map_err(media_read)?,
            #[cfg(windows)]
            id,
        })
    }

    // A write to the same file may restore the original bytes. Compare
    // those in full separately from identity and per-open metadata.
    fn matches(&self, other: &Self) -> bool {
        #[cfg(windows)]
        if self.id != other.id {
            return false;
        }
        same_recording(&self.metadata, &other.metadata)
    }
}

fn open_source(
    path: &Path,
    check: &mut impl FnMut() -> Result<(), EngineError>,
) -> Result<(File, SourceIdentity), EngineError> {
    if !fs::symlink_metadata(path).map_err(media_read)?.is_file() {
        return Err(changed());
    }
    check()?;
    let file = File::open(path).map_err(media_read)?;
    let identity = SourceIdentity::read(path, &file)?;
    verify_open_source(path, &identity, &file)?;
    Ok((file, identity))
}

fn verify_open_source(
    path: &Path,
    before: &SourceIdentity,
    file: &File,
) -> Result<(), EngineError> {
    let target = fs::symlink_metadata(path).map_err(media_read)?;
    let current = file.metadata().map_err(media_read)?;
    if path.canonicalize().map_err(media_read)? != path
        || !same_source(&before.metadata, &current)?
        || !same_source(&current, &target)?
    {
        return Err(changed());
    }
    // Reopen without following reparse points. Matching metadata alone
    // does not prove the pathname still names the captured handle.
    #[cfg(windows)]
    {
        if crate::engine::WindowsFileIdentity::read(file).map_err(media_read)? != before.id {
            return Err(changed());
        }
        before.id.retain(path).map_err(media_read)?;
    }
    Ok(())
}

fn same_recording(before: &Metadata, after: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (before.dev(), before.ino()) == (after.dev(), after.ino())
    }
    #[cfg(not(unix))]
    {
        let _ = (before, after);
        true
    }
}

fn same_source(before: &Metadata, after: &Metadata) -> Result<bool, EngineError> {
    Ok(same_recording(before, after)
        && before.is_file()
        && after.is_file()
        && before.len() == after.len()
        && before.modified().map_err(media_read)? == after.modified().map_err(media_read)?)
}

#[derive(Default)]
struct Budget {
    retained: u64,
    staged: u64,
    reader_samples: u64,
}

impl Budget {
    fn retain(&mut self, bytes: u64) -> Result<(), EngineError> {
        if bytes > MAX_FILE_BYTES {
            return Err(EngineError::UnsupportedCapability(
                "Prepared Track recordings are limited to 64 MiB each",
            ));
        }
        self.retained = self
            .retained
            .checked_add(bytes)
            .filter(|total| *total <= MAX_RETAINED_BYTES)
            .ok_or(EngineError::UnsupportedCapability(
                "Prepared Track recordings are limited to 128 MiB in total",
            ))?;
        Ok(())
    }

    fn stage(&mut self, bytes: u64) -> Result<(), EngineError> {
        self.staged = self
            .staged
            .checked_add(bytes)
            .filter(|total| *total <= MAX_STAGED_BYTES)
            .ok_or(EngineError::UnsupportedCapability(
                "The Track reader files require more than 128 MiB of staging",
            ))?;
        Ok(())
    }

    fn admit_reader(&mut self, frames: u64, channels: u32) -> Result<(), EngineError> {
        self.reader_samples = frames
            .checked_mul(u64::from(channels))
            .and_then(|samples| self.reader_samples.checked_add(samples))
            .filter(|total| *total <= MAX_READER_SAMPLES)
            .ok_or(EngineError::UnsupportedCapability(
                "The Track reader set exceeds the native decoded audio budget",
            ))?;
        Ok(())
    }
}

fn render_stretch(
    executable: (&Path, Option<&Path>),
    stretch: &PreparedTrackStretch,
    recording: &Recording,
    check: &mut impl FnMut() -> Result<(), EngineError>,
) -> Result<Recording, EngineError> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        render::render(executable, stretch, recording, check)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (executable, stretch, recording, check);
        Err(EngineError::UnsupportedPlatform)
    }
}

fn check(
    cancelled: &AtomicBool,
    deadline: Instant,
    operation: &'static str,
) -> Result<(), EngineError> {
    if cancelled.load(Ordering::Acquire) {
        Err(EngineError::Cancelled)
    } else if Instant::now() >= deadline {
        Err(EngineError::Timeout(operation))
    } else {
        Ok(())
    }
}

fn media_read(error: io::Error) -> EngineError {
    if error.kind() == io::ErrorKind::UnexpectedEof {
        return changed();
    }
    EngineError::Io("Read Track recording", error)
}

fn ensure_eof(file: &mut File) -> Result<(), EngineError> {
    if file.read(&mut [0]).map_err(media_read)? == 0 {
        Ok(())
    } else {
        Err(changed())
    }
}

fn changed() -> EngineError {
    EngineError::InvalidInput("The Track recording changed during preparation. Play again.".into())
}
