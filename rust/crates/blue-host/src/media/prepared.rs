//! Prepare one shared reader from an explicitly granted recording. Compare
//! bytes before publication and keep the native reader on a private copy.
use crate::{Options, engine::EngineError, resolve_audio_path, wav};
use blue_data::project::{
    CompileError, HostReply, HostRequest, PreparedTrackScore, ProjectDocument,
};
use std::{
    fmt,
    fs::File,
    io::{self, Cursor, Read},
    path::PathBuf,
    sync::Arc,
    time::Instant,
};

// Bound cost before opening the native decoder. Native separately limits
// decoded storage to 256 MiB for the entire session.
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const CHUNK_BYTES: usize = 64 * 1024;

#[derive(Clone)]
pub struct PreparedTrackMedia {
    pub(crate) score: PreparedTrackScore,
    pub(crate) source: Arc<Source>,
}

impl PreparedTrackMedia {
    /// A capability refusal can precede staging. Recheck the authorized bytes
    /// before allowing a fallback that reopens the original recording.
    pub fn verify_fallback(
        &self,
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> Result<(), EngineError> {
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        self.source.verify(|| {
            if cancelled.load(std::sync::atomic::Ordering::Acquire) {
                Err(EngineError::Cancelled)
            } else if Instant::now() >= deadline {
                Err(EngineError::Timeout("verify Track fallback"))
            } else {
                Ok(())
            }
        })
    }

    pub fn matches_plan(&self, plan: &blue_data::project::EnginePlan) -> bool {
        plan.matches_track_source(&self.score)
    }

    /// Project identity and selected entry captured by this candidate.
    pub fn scope(&self) -> (&str, u32, f64) {
        (
            &self.score.document,
            self.score.revision,
            self.score.start_beat,
        )
    }
}

pub(crate) struct Source {
    root: PathBuf,
    authored: String,
    path: PathBuf,
    bytes: Vec<u8>,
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

/// Qualify a committed project without invoking external project code.
/// The retained source bytes authorize exactly one recording content.
pub fn prepare_track_media(
    document: &ProjectDocument,
    options: &Options,
) -> Result<PreparedTrackMedia, TrackMediaPreparationError> {
    use TrackMediaPreparationError::{Ineligible, Media};
    let deadline = Instant::now().checked_add(options.timeout).ok_or_else(|| {
        Media(EngineError::InvalidInput(
            "invalid audio preparation timeout".into(),
        ))
    })?;
    let check = || {
        if options.check().is_err() {
            Err(EngineError::Cancelled)
        } else if Instant::now() >= deadline {
            Err(EngineError::Timeout("prepare Track recording"))
        } else {
            Ok(())
        }
    };
    check().map_err(Media)?;
    let mut source = None;
    let mut failure = None;
    let score = document.prepare_track_score(&mut |request| {
        let result = match request {
            HostRequest::Audio { path } if source.is_none() => Source::read(options, path, &check),
            _ => Err(EngineError::InvalidInput(
                "Prepared Track media requires exactly one recording".into(),
            )),
        };
        match result {
            Ok((recording, reply)) => {
                source = Some(recording);
                Ok(reply)
            }
            Err(error) => {
                let description = error.to_string();
                failure = Some(error);
                Err(description)
            }
        }
    });
    if let Some(error) = failure {
        return Err(Media(error));
    }
    let score = score.map_err(Ineligible)?;
    let source = source.ok_or(Media(EngineError::Protocol("unverified Track recording")))?;
    check().map_err(Media)?;
    Ok(PreparedTrackMedia {
        score,
        source: Arc::new(source),
    })
}

impl Source {
    fn read(
        options: &Options,
        authored: String,
        check: &impl Fn() -> Result<(), EngineError>,
    ) -> Result<(Self, HostReply), EngineError> {
        let root = options
            .audio_root
            .as_ref()
            .filter(|root| root.is_absolute())
            .ok_or_else(|| {
                EngineError::InvalidInput("Authorize the Track audio folder first".into())
            })?;
        let path = resolve_audio_path(root, &authored)
            .map_err(|error| EngineError::Io("Locate Track recording", error))?;
        let text = path
            .to_str()
            .ok_or_else(|| EngineError::InvalidInput("Non-Unicode Track recording path".into()))?
            .to_owned();
        let mut file =
            File::open(&path).map_err(|error| EngineError::Io("Open Track recording", error))?;
        let len = file
            .metadata()
            .map_err(|error| EngineError::Io("Inspect Track recording", error))?
            .len();
        if len > MAX_FILE_BYTES {
            return Err(EngineError::UnsupportedCapability(
                "Prepared Track recordings are limited to 64 MiB",
            ));
        }
        let mut bytes = vec![0; len as usize];
        for chunk in bytes.chunks_mut(CHUNK_BYTES) {
            check()?;
            file.read_exact(chunk).map_err(media_read)?;
        }
        ensure_eof(&mut file)?;
        let (channels, sample_rate, frames) =
            wav(&mut Cursor::new(&bytes), len).map_err(media_read)?;
        let source = Self {
            root: root.clone(),
            authored,
            path,
            bytes,
        };
        let reply = HostReply::Audio {
            path: text,
            channels,
            sample_rate,
            frames,
        };
        Ok((source, reply))
    }

    pub(crate) fn chunks(&self) -> impl Iterator<Item = &[u8]> {
        self.bytes.chunks(CHUNK_BYTES)
    }

    pub(crate) fn verify(
        &self,
        mut check: impl FnMut() -> Result<(), EngineError>,
    ) -> Result<(), EngineError> {
        check()?;
        let path = resolve_audio_path(&self.root, &self.authored)
            .map_err(|error| EngineError::Io("Recheck Track recording", error))?;
        if path != self.path {
            return Err(changed());
        }
        let mut file = File::open(path).map_err(media_read)?;
        let mut buffer = vec![0; CHUNK_BYTES];
        for expected in self.chunks() {
            check()?;
            let actual = &mut buffer[..expected.len()];
            file.read_exact(actual).map_err(media_read)?;
            if actual != expected {
                return Err(changed());
            }
        }
        ensure_eof(&mut file)?;
        check()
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
