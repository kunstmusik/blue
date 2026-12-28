//! Capture a single authorized sample without launching a reader or running project code.
#[cfg(test)]
mod tests;

use super::{
    Budget, CHUNK_BYTES, EngineError, HostReply, Options, Search, Source, capture_source, check,
    check_grant, media_read,
};
use crate::{media::finite_samples, wav_header};
use std::{
    io::{Cursor, Write},
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

/// A private immutable WAV snapshot bound to the original grant and search order.
pub struct PreparedMixerSample {
    search: Search,
    path: PathBuf,
    source: Source,
    // Keep this one inode allocated across unlink and recreation. Windows
    // retains its volume/file ID in SourceIdentity instead.
    #[cfg(unix)]
    _retained: std::fs::File,
    revoked: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
    timeout: Duration,
}

/// Capture one mono WAV at the requested playback rate under an explicit audio grant.
pub fn prepare_mixer_sample(
    authored: &str,
    options: &Options,
    sample_rate: u32,
) -> Result<PreparedMixerSample, EngineError> {
    let mut check = sample_check(&options.audio_revoked, &options.cancelled, options.timeout)?;
    check()?;
    let search = Search::new(options).ok_or_else(|| {
        EngineError::InvalidInput("Authorize the Mixer sample folder first.".into())
    })?;
    let path = search
        .resolve(Path::new(authored))
        .map_err(|error| EngineError::Io("Locate Mixer sample", error))?;
    let mut budget = Budget::default();
    let (mut source, file) = capture_source(&path, &mut budget, &mut check)?;
    #[cfg(not(unix))]
    drop(file);
    source.authored.insert(authored.to_owned());
    let HostReply::Audio {
        channels: 1,
        sample_rate: rate,
        frames,
        ..
    } = source.reply
    else {
        return Err(EngineError::InvalidInput(
            "Choose a mono WAV for the Mixer sample.".into(),
        ));
    };
    if rate != sample_rate {
        return Err(EngineError::InvalidInput(format!(
            "Choose a Mixer sample at {sample_rate} Hz."
        )));
    }
    budget.admit_reader(frames, 1)?;
    let bytes = &source.recording.bytes;
    budget.stage(bytes.len() as u64)?;
    // Header validation establishes nonzero complete frames. Inspect the
    // captured float payload only, excluding arbitrary RIFF metadata.
    let header = wav_header(&mut Cursor::new(bytes), bytes.len() as u64).map_err(media_read)?;
    if header.format == 3 {
        let start = header.data_offset as usize;
        let end = start + header.frames as usize * header.align;
        for chunk in bytes[start..end].chunks(CHUNK_BYTES) {
            check()?;
            if !finite_samples(chunk, &header) {
                return Err(EngineError::InvalidInput("Non-finite Mixer sample.".into()));
            }
        }
    }
    source.verify(&search, &path, &mut check)?;
    check()?;
    Ok(PreparedMixerSample {
        search,
        source,
        path,
        #[cfg(unix)]
        _retained: file,
        revoked: options.audio_revoked.clone(),
        cancelled: options.cancelled.clone(),
        timeout: options.timeout,
    })
}

impl PreparedMixerSample {
    pub(crate) fn verify_until(
        &self,
        deadline: Instant,
        current: impl Fn() -> Result<(), EngineError>,
    ) -> Result<(), EngineError> {
        let mut check = || {
            current()?;
            check_grant(&self.revoked)?;
            super::check(&self.cancelled, deadline, "publish Mixer sample")
        };
        check()?;
        self.source.verify(&self.search, &self.path, &mut check)?;
        check()
    }

    pub(crate) fn matches_request(&self, authored: &str, rate: u32) -> bool {
        self.source.authored.contains(authored)
            && matches!(self.source.reply, HostReply::Audio { sample_rate, .. } if sample_rate == rate)
    }

    /// The original file is an upper bound on the size of the sanitized copy.
    pub(crate) fn staging_budget(&self) -> u64 {
        self.source.recording.bytes.len() as u64
    }

    /// Revalidate around the copy using one deadline. Never reopen the
    /// authored path to supply bytes to the engine.
    pub(crate) fn stage_wave(
        &self,
        deadline: Instant,
        target: &mut std::fs::File,
        current: impl Fn() -> Result<(), EngineError>,
    ) -> Result<(), EngineError> {
        let mut check = sample_check(&self.revoked, &self.cancelled, self.timeout)?;
        let mut check_stage = || {
            current()?;
            check()?;
            super::check(&self.cancelled, deadline, "stage Mixer sample")
        };
        check_stage()?;
        self.source
            .verify(&self.search, &self.path, &mut check_stage)?;
        let bytes = &self.source.recording.bytes;
        let format = wav_header(&mut Cursor::new(bytes), bytes.len() as u64).map_err(media_read)?;
        let start = format.data_offset as usize;
        let size = format.frames as usize * format.align;
        let write = |e| EngineError::Io("Write private Mixer sample", e);
        check_stage()?;
        crate::media::preview::write_wave_header(target, &format, size as u64).map_err(write)?;
        for chunk in bytes[start..start + size].chunks(CHUNK_BYTES) {
            check_stage()?;
            target.write_all(chunk).map_err(write)?;
        }
        if !size.is_multiple_of(2) {
            target.write_all(&[0]).map_err(write)?;
        }
        target.flush().map_err(write)?;
        self.source
            .verify(&self.search, &self.path, &mut check_stage)?;
        check_stage()
    }

    /// Recheck on a worker immediately before publication. Only the private
    /// capture can supply audio, even if the source changes after this check.
    pub fn verify(&self) -> Result<(), EngineError> {
        let mut check = sample_check(&self.revoked, &self.cancelled, self.timeout)?;
        check()?;
        self.source.verify(&self.search, &self.path, &mut check)?;
        check()
    }
}

fn sample_check<'a>(
    revoked: &'a AtomicBool,
    cancelled: &'a AtomicBool,
    timeout: Duration,
) -> Result<impl FnMut() -> Result<(), EngineError> + 'a, EngineError> {
    let deadline = Instant::now()
        .checked_add(timeout)
        .ok_or_else(|| EngineError::InvalidInput("Invalid Mixer sample timeout.".into()))?;
    Ok(move || {
        check_grant(revoked)?;
        check(cancelled, deadline, "prepare Mixer sample")
    })
}
