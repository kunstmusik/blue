//! Private, process-lifetime WAVs for live Mixer readers.
use super::{EngineError, Instant, Private};
use crate::PreparedMixerSample;
use std::fs::OpenOptions;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

#[cfg(test)]
mod tests;

const MAX_FILES: usize = 32;
const MAX_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Budget {
    files: usize,
    bytes: u64,
}

impl Budget {
    fn reserve(&self, bytes: u64) -> Result<Self, EngineError> {
        if self.files >= MAX_FILES || bytes > MAX_BYTES - self.bytes {
            return Err(EngineError::UnsupportedCapability(
                "Live Mixer recording capacity reached. Stop and play again.",
            ));
        }
        Ok(Self {
            files: self.files + 1,
            bytes: self.bytes + bytes,
        })
    }
}

impl Private {
    pub(super) fn stage_mixer_sample(
        &mut self,
        sample: &PreparedMixerSample,
        deadline: Instant,
        current: impl Fn() -> Result<(), EngineError>,
    ) -> Result<String, EngineError> {
        current()?;
        let budget = self.mixer_samples.reserve(sample.staging_budget())?;
        let path = self.dir.join(format!("s{:x}.wav", budget.files));
        let value = path
            .to_str()
            .filter(|s| path.is_absolute() && !s.contains(['\r', '\n']))
            .ok_or_else(|| EngineError::InvalidInput("Unsupported private Mixer path.".into()))?
            .to_owned();
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        options.mode(0o400);
        let mut file = options
            .open(&path)
            .map_err(|e| EngineError::Io("Create private Mixer sample", e))?;
        // Charge even failed copies. Never reuse a name or assume removal
        // succeeded. An unidentifiable file must not be unlinked by name.
        self.mixer_samples = budget;
        self.remember_recording(path, &file)?;
        let result = sample.stage_wave(deadline, &mut file, current);
        drop(file);
        if let Err(error) = result {
            // No path has escaped yet. Pin the original through removal.
            if let Some((bound, _retained)) = self.track_copies.pop() {
                bound.remove_staged();
            }
            return Err(error);
        }
        // Csound expects forward slashes. Keep the OS spelling for I/O.
        #[cfg(windows)]
        let value = crate::paths::windows_audio_reference(&value);
        Ok(value)
    }
}
