//! Track previews inspect authorized WAV headers. Missing files mean an
//! unknown layout until an actual playback request requires the asset.
use super::{HostReply, Options, resolve, resolve_audio_path};
use std::collections::HashMap;

mod prepared;
mod preview;
mod waveform;
pub use prepared::{
    PreparedClipMedia, PreparedTrackMedia, TrackMediaPreparationError, prepare_launcher,
    prepare_track_media, prepare_track_media_for_plan, prepare_track_media_with_engine,
    prepare_track_media_with_runtime,
};
pub use preview::{AUDIO_PREVIEW_WAV, AudioPreview, prepare_audio_preview};
pub use waveform::{
    AudioWaveform, TrackAudioFile, read_track_waveform, read_track_waveform_detail,
    select_track_audio, select_track_audio_open,
};

/// No runtime or project code runs here. Pass the canonical directory
/// selected on launch, including for subsequent probes.
pub fn observe_audio(paths: &[String], options: &Options) -> HashMap<String, u32> {
    let mut channels = HashMap::new();
    let Some(root) = options.audio_root.as_deref() else {
        return channels;
    };
    for path in paths {
        if options.check().is_err() {
            break;
        }
        if let Ok(HostReply::Audio {
            channels: count, ..
        }) = resolve(root, path)
        {
            channels.insert(path.clone(), count);
        }
    }
    channels
}

/// Report unresolved references under the current grant. No decoding or
/// project execution occurs. A cancelled scan never returns a partial result.
pub fn unresolved_audio_paths(paths: &[String], options: &Options) -> Result<Vec<String>, String> {
    let root = options
        .audio_root
        .as_deref()
        .filter(|root| root.is_absolute())
        .ok_or("Audio access disabled")?;
    let mut unresolved = Vec::new();
    for path in paths {
        options.check()?;
        if resolve_audio_path(root, path).is_err() {
            unresolved.push(path.clone());
        }
    }
    options.check()?;
    Ok(unresolved)
}

pub(super) struct Media {
    paths: Vec<String>,
    pub channels: HashMap<String, u32>,
}

impl Media {
    pub fn inspect(paths: Vec<String>, options: &Options) -> Self {
        let channels = observe_audio(&paths, options);
        Self { paths, channels }
    }

    // On-load code can create or replace a WAV. A preliminary layout seed
    // cannot supply a playback path or override a fresh reader observation.
    pub fn audio(&mut self, path: &str, options: &Options) -> Result<HostReply, String> {
        let root = options
            .audio_root
            .as_deref()
            .ok_or("Audio access disabled")?;
        let reply = resolve(root, path).map_err(|error| error.to_string());
        if self.channels.contains_key(path) || self.paths.iter().any(|p| p == path) {
            if let Ok(HostReply::Audio { channels, .. }) = &reply {
                self.channels.insert(path.into(), *channels);
            } else {
                self.channels.remove(path);
            }
        }
        reply
    }

    pub fn validate(&mut self, options: &Options) -> Result<(), String> {
        let current = observe_audio(&self.paths, options);
        options.check()?;
        if current != self.channels {
            self.channels = current;
            return Err("Track audio layout changed during generation. Play again.".into());
        }
        Ok(())
    }
}
