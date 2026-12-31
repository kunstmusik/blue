//! Track previews inspect authorized WAV headers. Missing files mean an
//! unknown layout until an actual playback request requires the asset.
use super::{HostReply, Options, resolve};
use std::collections::HashMap;

mod prepared;
mod preview;
mod search;
pub(crate) use search::Search;
mod waveform;
pub use prepared::{
    PreparedClipMedia, PreparedMixerSample, PreparedTrackMedia, TrackMediaPreparationError,
    prepare_launcher, prepare_mixer_sample, prepare_track_media, prepare_track_media_for_plan,
    prepare_track_media_with_engine, prepare_track_media_with_runtime,
};
pub use preview::{AUDIO_PREVIEW_WAV, AudioPreview, prepare_audio_preview};
pub use waveform::{
    AudioWaveform, TrackAudioFile, inspect_project_audio, read_track_waveform,
    read_track_waveform_detail, select_track_audio, select_track_audio_open,
};

/// The caller supplies whole samples aligned to the start of the WAV payload.
fn finite_samples(samples: &[u8], format: &crate::WavHeader) -> bool {
    match (format.format, format.bits) {
        (3, 32) => samples
            .as_chunks::<4>()
            .0
            .iter()
            .all(|word| f32::from_le_bytes(*word).is_finite()),
        (3, 64) => samples
            .as_chunks::<8>()
            .0
            .iter()
            .all(|word| f64::from_le_bytes(*word).is_finite()),
        _ => true,
    }
}

/// No runtime or project code runs here. Pass the canonical directory
/// selected on launch, including for subsequent probes.
pub fn observe_audio(paths: &[String], options: &Options) -> HashMap<String, u32> {
    let mut channels = HashMap::new();
    let Some(search) = Search::new(options) else {
        return channels;
    };
    for path in paths {
        if options.check().is_err() {
            break;
        }
        if let Ok(HostReply::Audio {
            channels: count, ..
        }) = resolve(&search, path, options)
        {
            channels.insert(path.clone(), count);
        }
    }
    channels
}

/// Report unresolved references under the current grant. No decoding or
/// project execution occurs. A cancelled scan never returns a partial result.
pub fn unresolved_audio_paths(paths: &[String], options: &Options) -> Result<Vec<String>, String> {
    unresolved_with(paths, options, |file| std::fs::File::open(file).map(drop))
}

fn unresolved_with(
    paths: &[String],
    options: &Options,
    readable: impl Fn(&std::path::Path) -> std::io::Result<()>,
) -> Result<Vec<String>, String> {
    let search = Search::new(options).ok_or("Audio access disabled")?;
    let mut unresolved = Vec::new();
    for path in paths {
        options.check()?;
        // Metadata access alone does not mean that playback can open the
        // file. Probe only an authorized regular file, without decoding it.
        let file = search.resolve(path.as_ref());
        options.check()?;
        if file.and_then(|file| readable(&file)).is_err() {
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
        let search = Search::new(options).ok_or("Audio access disabled")?;
        let reply = resolve(&search, path, options).map_err(|error| error.to_string());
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };
    use std::{io, path::Path};

    pub(super) struct Directory(pub(super) std::path::PathBuf);

    impl Directory {
        pub(super) fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "blue-waveform-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            Self(root.canonicalize().unwrap())
        }
    }

    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn discovery_checks_read_access_only_inside_the_grant_and_stops_on_revocation() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .canonicalize()
            .unwrap();
        let options = Options {
            audio_root: Some(root.clone()),
            ..Options::default()
        };
        // Regular files stand in for recordings. Discovery never decodes them.
        let inputs = [
            "Cargo.toml".into(),
            "src/lib.rs".into(),
            "../blue-data/Cargo.toml".into(),
        ];
        assert_eq!(
            unresolved_audio_paths(&inputs, &options).unwrap(),
            [inputs[2].clone()]
        );
        let denied = unresolved_with(&inputs, &options, |file| {
            assert!(file.starts_with(&root));
            if file == root.join("Cargo.toml") {
                Err(io::ErrorKind::PermissionDenied.into())
            } else {
                Ok(())
            }
        })
        .unwrap();
        assert_eq!(denied, [inputs[0].clone(), inputs[2].clone()]);
        let cancelled = unresolved_with(&inputs, &options, |file| {
            assert_eq!(file, root.join("Cargo.toml"));
            options.audio_revoked.store(true, Ordering::Release);
            Ok(())
        });
        assert!(cancelled.unwrap_err().contains("withdrawn"));
    }
}
