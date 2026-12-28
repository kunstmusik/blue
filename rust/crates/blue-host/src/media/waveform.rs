//! Bounded, read-only inspection for Track media selection and visual previews.
use crate::{Options, WavHeader, wav_header};
use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    ops::Range,
    path::{Path, PathBuf},
    time::Instant,
};

const SAMPLED_BINS: u64 = 256;
const DENSE_BINS: u64 = 32_768;
const MAX_SCAN_BYTES: usize = 8 * 1024 * 1024;
const READ_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct TrackAudioFile {
    /// An authored path that resolves to the same file from the project and grant.
    pub path: String,
    pub channels: u32,
    pub duration_seconds: f64,
}

/// Per-channel min/max amplitudes in equally spaced source bins.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioWaveform {
    pub duration_seconds: f64,
    pub sample_rate: u32,
    pub channels: Vec<Vec<(f32, f32)>>,
    /// Large sources contribute a bounded sample of each source bin.
    pub sampled: bool,
}

impl AudioWaveform {
    /// Merge every bin intersecting the source portions drawn in one column.
    pub fn peaks(&self, channel: usize, ranges: &[Option<Range<f64>>; 2]) -> Option<(f32, f32)> {
        let bins = self.channels.get(channel)?;
        let bin_at =
            |seconds: f64| (seconds / self.duration_seconds).clamp(0., 1.) * bins.len() as f64;
        let mut peaks = None;
        for range in ranges.iter().flatten() {
            let start = bin_at(range.start).floor() as usize;
            let end = bin_at(range.end).ceil() as usize;
            for &(low, high) in bins.get(start..end).unwrap_or_default() {
                peaks = match peaks {
                    Some((min, max)) => Some((f32::min(min, low), f32::max(max, high))),
                    None => Some((low, high)),
                };
            }
        }
        peaks
    }
}

fn open_audio(path: impl AsRef<Path>, options: &Options) -> io::Result<(PathBuf, File, WavHeader)> {
    options.check().map_err(io::Error::other)?;
    let search = super::Search::new(options)
        .ok_or_else(|| io::Error::new(io::ErrorKind::PermissionDenied, "Audio access disabled"))?;
    let path = search.resolve(path.as_ref())?;
    options.check().map_err(io::Error::other)?;
    let mut file = File::open(&path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Choose a regular WAV file.",
        ));
    }
    let header = wav_header(&mut file, metadata.len())?;
    Ok((path, file, header))
}

/// Probe an authored AudioFile reference without making it a picker path.
pub fn inspect_project_audio(reference: &str, options: &Options) -> io::Result<TrackAudioFile> {
    let (path, _, header) = open_audio(reference, options)?;
    track_audio_file(&path, &header, options)
}

pub fn select_track_audio(
    path: &Path,
    project_file: Option<&Path>,
    options: &Options,
) -> io::Result<TrackAudioFile> {
    select_track_audio_open(path, project_file, options).map(|(media, _)| media)
}

/// Retain the actual authorized file inspected by the picker for an identity
/// comparison when the user later confirms a batch of replacements.
pub fn select_track_audio_open(
    path: &Path,
    project_file: Option<&Path>,
    options: &Options,
) -> io::Result<(TrackAudioFile, File)> {
    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Choose an absolute audio path.",
        ));
    }
    #[cfg(windows)]
    let path = {
        options.check().map_err(io::Error::other)?;
        selected_windows_path(path, options)?
    };
    let (path, file, header) = open_audio(path, options)?;
    let project_dir = project_file.and_then(Path::parent).and_then(|dir| {
        let dir = if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        };
        dir.canonicalize().ok()
    });
    let reference = match (options.audio_root.as_deref(), project_dir.as_deref()) {
        (Some(root), Some(directory)) if root == directory => {
            let relative = path.strip_prefix(root).unwrap_or(&path);
            if super::Search::new(options)
                .and_then(|search| search.resolve(relative).ok())
                .as_ref()
                == Some(&path)
            {
                relative
            } else {
                &path
            }
        }
        _ => &path,
    };
    Ok((track_audio_file(reference, &header, options)?, file))
}

// A native picker can return a short ancestor (e.g. RUNNER~1) or a case
// variant. Only check a local directory prefix at grant depth. Never probe
// aliases supplied by project text or SFDIR.
#[cfg(windows)]
fn selected_windows_path(path: &Path, options: &Options) -> io::Result<PathBuf> {
    use std::path::{Component, Prefix};

    let Some(root) = &options.audio_root else {
        return Ok(path.to_owned());
    };
    let selected = crate::conventional_path(path);
    let granted = crate::conventional_path(root);
    if let Some(Component::Prefix(prefix)) = selected.components().next()
        && matches!(prefix.kind(), Prefix::Disk(_))
        && granted.components().next() == Some(Component::Prefix(prefix))
        && !selected.starts_with(&granted)
    {
        let mut parts = selected.components();
        let parent: PathBuf = parts.by_ref().take(granted.components().count()).collect();
        if parts.next().is_some()
            && parent
                .canonicalize()
                .is_ok_and(|resolved| resolved == *root)
        {
            // Resolve the actual selection, not a suffix joined to the grant.
            // The ordinary search still rechecks both root and final target.
            return path.canonicalize();
        }
    }
    Ok(path.to_owned())
}

fn track_audio_file(
    reference: &Path,
    header: &WavHeader,
    options: &Options,
) -> io::Result<TrackAudioFile> {
    if !matches!(header.channels, 1 | 2) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Choose a mono or stereo WAV.",
        ));
    }
    let reference = reference
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Invalid audio reference."))?;
    options.check().map_err(io::Error::other)?;
    Ok(TrackAudioFile {
        path: authored_audio_path(reference),
        channels: header.channels,
        duration_seconds: duration(header),
    })
}

#[cfg(windows)]
use crate::paths::windows_audio_reference as authored_audio_path;

#[cfg(not(windows))]
fn authored_audio_path(reference: &str) -> String {
    reference.to_owned()
}

pub fn read_track_waveform(path: &str, options: &Options) -> io::Result<AudioWaveform> {
    read_waveform(path, options, false)
}

/// Detailed source bins for the selected editor only. The arrangement keeps
/// the smaller overview representation so opening a project stays bounded.
pub fn read_track_waveform_detail(path: &str, options: &Options) -> io::Result<AudioWaveform> {
    read_waveform(path, options, true)
}

fn read_waveform(path: &str, options: &Options, detailed: bool) -> io::Result<AudioWaveform> {
    let deadline = Instant::now()
        .checked_add(options.timeout)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid waveform timeout"))?;
    let (_, mut file, header) = open_audio(path, options)?;
    if !matches!(header.channels, 1 | 2) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Choose a mono or stereo WAV.",
        ));
    }

    let exact = header.frames <= (MAX_SCAN_BYTES / header.align) as u64;
    let bins = header.frames.min(if detailed && exact {
        DENSE_BINS
    } else {
        SAMPLED_BINS
    });
    let frames_per_bin = (MAX_SCAN_BYTES / bins as usize / header.align) as u64;
    let mut channels = vec![Vec::with_capacity(bins as usize); header.channels as usize];
    let mut buffer = vec![0; READ_BYTES / header.align * header.align];
    // Dense short sources need enough points for a zoomed-in excerpt.
    // Read their bins sequentially through one buffer. Long sources keep
    // the previous independent bounds on seeks, allocations and scan bytes.
    let mut source = BufReader::with_capacity(if exact { READ_BYTES } else { 0 }, &mut file);
    let mut next_frame = None;
    for bin in 0..bins {
        let start = bin * header.frames / bins;
        let end = (bin + 1) * header.frames / bins;
        let frames = if exact {
            end - start
        } else {
            (end - start).min(frames_per_bin)
        };
        let first = start + (end - start - frames) / 2;
        if next_frame != Some(first) {
            check_waveform_scan(options, deadline)?;
            source.seek(SeekFrom::Start(
                header.data_offset + first * header.align as u64,
            ))?;
        }
        next_frame = Some(first + frames);
        let mut peaks = [(f32::INFINITY, f32::NEG_INFINITY); 2];
        let mut remaining = frames as usize * header.align;
        while remaining != 0 {
            check_waveform_scan(options, deadline)?;
            let count = remaining.min(buffer.len());
            source.read_exact(&mut buffer[..count])?;
            let word = header.bits as usize / 8;
            for frame in buffer[..count].chunks_exact(header.align) {
                for (bytes, (low, high)) in frame.chunks_exact(word).zip(&mut peaks) {
                    if let Some(value) = sample(bytes, header.format) {
                        *low = low.min(value);
                        *high = high.max(value);
                    }
                }
            }
            remaining -= count;
        }
        for (channel, (low, high)) in channels.iter_mut().zip(peaks) {
            channel.push(if low.is_finite() {
                (low, high)
            } else {
                (0., 0.)
            });
        }
    }
    options.check().map_err(io::Error::other)?;
    Ok(AudioWaveform {
        duration_seconds: duration(&header),
        sample_rate: header.rate,
        channels,
        sampled: !exact,
    })
}

fn check_waveform_scan(options: &Options, deadline: Instant) -> io::Result<()> {
    options.check().map_err(io::Error::other)?;
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Waveform read timed out",
        ));
    }
    Ok(())
}

fn duration(header: &WavHeader) -> f64 {
    header.frames as f64 / f64::from(header.rate)
}

fn sample(bytes: &[u8], format: u32) -> Option<f32> {
    let value = match (format, bytes) {
        (1, [a]) => (f32::from(*a) - 128.) / 128.,
        (1, [a, b]) => f32::from(i16::from_le_bytes([*a, *b])) / 32_768.,
        (1, [a, b, c]) => i32::from_le_bytes([0, *a, *b, *c]) as f32 / 2_147_483_648.,
        (1, bytes) => i32::from_le_bytes(bytes.try_into().ok()?) as f32 / 2_147_483_648.,
        (3, [a, b, c, d]) => f32::from_le_bytes([*a, *b, *c, *d]),
        (3, bytes) => f64::from_le_bytes(bytes.try_into().ok()?).clamp(-1., 1.) as f32,
        _ => return None,
    };
    value.is_finite().then(|| value.clamp(-1., 1.))
}

#[cfg(test)]
mod tests {
    use super::super::tests::Directory;
    use super::*;
    use std::{fs, sync::atomic::Ordering};

    fn stereo_wav() -> Vec<u8> {
        let mut wav = b"RIFF\x2c\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
        wav.extend_from_slice(&4_u32.to_le_bytes());
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(b"\x04\0\x10\0data\x08\0\0\0");
        for sample in [i16::MIN, 16384, 0, -8192] {
            wav.extend_from_slice(&sample.to_le_bytes());
        }
        wav
    }

    #[test]
    fn standalone_preview_stages_only_validated_audio_and_survives_source_replacement() {
        let root = Directory::new();
        let staging = Directory::new();
        let filename = if cfg!(windows) {
            "my sample.wav"
        } else {
            "my \"sample\".wav"
        };
        let path = root.0.join(filename);
        let mut original = stereo_wav();
        original[4..8].copy_from_slice(&56_u32.to_le_bytes());
        original.splice(12..12, b"JUNK\x04\0\0\0test".iter().copied());
        fs::write(&path, &original).unwrap();

        let preview = crate::prepare_audio_preview(&path, &staging.0, Default::default()).unwrap();
        assert_eq!(preview.bytes, original.len() as u64);
        assert_eq!(preview.sample_rate, 4);
        assert_eq!(preview.waveform.duration_seconds, 0.5);
        assert_eq!(
            preview.waveform.channels[1],
            vec![(0.5, 0.5), (-0.25, -0.25)]
        );
        fs::write(&path, b"replaced").unwrap();
        assert_eq!(
            fs::read(staging.0.join(crate::AUDIO_PREVIEW_WAV)).unwrap(),
            stereo_wav()
        );
    }

    #[test]
    fn standalone_preview_rejects_compressed_input_and_cancellation() {
        let root = Directory::new();
        let staging = Directory::new();
        let path = root.0.join("compressed.wav");
        let mut wav = stereo_wav();
        wav[20..22].copy_from_slice(&6_u16.to_le_bytes());
        fs::write(&path, wav).unwrap();
        assert_eq!(
            crate::prepare_audio_preview(&path, &staging.0, Default::default())
                .err()
                .unwrap()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            crate::prepare_audio_preview(
                &path,
                &staging.0,
                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true))
            )
            .err()
            .unwrap()
            .kind(),
            io::ErrorKind::Interrupted
        );
        assert!(!staging.0.join(crate::AUDIO_PREVIEW_WAV).exists());
    }

    #[test]
    fn standalone_preview_rejects_nonfinite_samples_outside_the_waveform_scan() {
        let root = Directory::new();
        let path = root.0.join("float.wav");

        for (bits, nonfinite) in [
            (32_u16, f32::NAN.to_le_bytes().to_vec()),
            (32, f32::NEG_INFINITY.to_le_bytes().to_vec()),
            (64, f64::NAN.to_le_bytes().to_vec()),
            (64, f64::INFINITY.to_le_bytes().to_vec()),
        ] {
            let staging = Directory::new();
            let mut wav = stereo_wav();
            let payload = (MAX_SCAN_BYTES + READ_BYTES) as u32;
            let frame_bytes = bits / 4;
            wav.truncate(44);
            wav[4..8].copy_from_slice(&(payload + 36).to_le_bytes());
            wav[20..22].copy_from_slice(&3_u16.to_le_bytes());
            wav[28..32].copy_from_slice(&(4 * u32::from(frame_bytes)).to_le_bytes());
            wav[32..34].copy_from_slice(&frame_bytes.to_le_bytes());
            wav[34..36].copy_from_slice(&bits.to_le_bytes());
            wav[40..44].copy_from_slice(&payload.to_le_bytes());
            // Place the invalid value in the right channel of the first frame.
            // The larger payload forces the waveform scan to skip that frame.
            wav.resize(44 + nonfinite.len(), 0);
            wav.extend_from_slice(&nonfinite);
            fs::write(&path, wav).unwrap();
            File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_len(44 + u64::from(payload))
                .unwrap();

            let error = crate::prepare_audio_preview(&path, &staging.0, Default::default())
                .err()
                .expect("non-finite samples must prevent preview");
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            assert!(error.to_string().contains("non-finite WAV samples"));
        }
    }

    #[test]
    fn picker_temp_spelling_and_conventional_project_share_one_canonical_grant() {
        let root = Directory::new();
        let project_dir = crate::conventional_path(&root.0);
        let project = project_dir.join("study.blue");
        let options = Options {
            audio_root: Some(root.0.clone()),
            project_dir: Some(project_dir.clone()),
            ..Options::default()
        };
        // Preserve the operating system's picker spelling (including 8.3
        // ancestors on Windows runners) instead of deriving it from the grant.
        #[cfg(windows)]
        let temp = std::env::temp_dir();
        #[cfg(not(windows))]
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let picked = temp.join(root.0.file_name().unwrap()).join("take 1.wav");
        let canonical = root.0.join("take 1.wav");
        fs::write(&canonical, stereo_wav()).unwrap();
        for path in [picked, project_dir.join("take 1.wav"), canonical] {
            let selected = select_track_audio(&path, Some(&project), &options).unwrap();
            assert_eq!(selected.path, "take 1.wav");
            assert!(read_track_waveform(&selected.path, &options).is_ok());
        }
        #[cfg(windows)]
        {
            let alias =
                project_dir.with_file_name(project_dir.file_name().unwrap().to_ascii_uppercase());
            // Windows also supports case-sensitive directories. Only a proven
            // alias of this grant can exercise the picker-only normalization.
            if alias
                .canonicalize()
                .is_ok_and(|resolved| resolved == root.0)
            {
                let path = alias.join("take 1.wav");
                let pick = select_track_audio(&path, Some(&project), &options).unwrap();
                assert_eq!(pick.path, "take 1.wav");
                assert_eq!(
                    inspect_project_audio(path.to_str().unwrap(), &options)
                        .unwrap_err()
                        .kind(),
                    io::ErrorKind::PermissionDenied
                );
            }
        }
        let outside = Directory::new();
        let foreign = temp.join(outside.0.file_name().unwrap()).join("take 1.wav");
        fs::write(&foreign, stereo_wav()).unwrap();
        assert_eq!(
            select_track_audio(&foreign, Some(&project), &options)
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn reads_signed_stereo_peaks_and_binds_the_selected_reference_to_its_grant() {
        let root = Directory::new();
        let path = root.0.join("sample.wav");
        fs::write(&path, stereo_wav()).unwrap();
        let options = Options {
            audio_root: Some(root.0.clone()),
            ..Default::default()
        };
        assert_eq!(
            select_track_audio(&path, Some(&root.0.join("track.blue")), &options).unwrap(),
            TrackAudioFile {
                path: "sample.wav".into(),
                channels: 2,
                duration_seconds: 0.5
            }
        );
        assert_eq!(
            read_track_waveform("sample.wav", &options).unwrap(),
            AudioWaveform {
                duration_seconds: 0.5,
                sample_rate: 4,
                channels: vec![vec![(-1., -1.), (0., 0.)], vec![(0.5, 0.5), (-0.25, -0.25)]],
                sampled: false,
            }
        );
        assert_eq!(
            read_track_waveform("missing.wav", &options)
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
        assert_eq!(
            select_track_audio(&path, None, &Options::default())
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );

        let outside = Directory::new();
        let different_base = outside.0.join("track.blue");
        let absolute = authored_audio_path(path.to_str().unwrap());
        let selection = select_track_audio(&path, Some(&different_base), &options).unwrap();
        assert_eq!(selection.path, absolute);
        assert!(read_track_waveform(&selection.path, &options).is_ok());
        assert_eq!(
            select_track_audio(&path, None, &options).unwrap().path,
            absolute
        );
        let external = outside.0.join("outside.wav");
        fs::write(&external, stereo_wav()).unwrap();
        assert_eq!(
            select_track_audio(&external, None, &options)
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&external, root.0.join("escape.wav")).unwrap();
            assert_eq!(
                read_track_waveform("escape.wav", &options)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::PermissionDenied
            );
        }
        options.cancelled.store(true, Ordering::Release);
        assert!(read_track_waveform("sample.wav", &options).is_err());
    }

    #[test]
    fn merges_intersecting_bins_across_wrap_with_no_midpoint_bias() {
        let data = AudioWaveform {
            duration_seconds: 4.,
            sample_rate: 4,
            channels: vec![vec![(-1., 0.), (0., 0.25), (0., 1.), (-0.5, 0.)]],
            sampled: false,
        };
        assert_eq!(data.peaks(0, &[Some(0. ..4.), None]), Some((-1., 1.)));
        assert_eq!(
            data.peaks(0, &[Some(3.5..4.), Some(0. ..0.25)]),
            Some((-1., 0.))
        );
        assert_eq!(data.peaks(0, &[Some(1. ..2.), None]), Some((0., 0.25)));
        assert_eq!(data.peaks(0, &[None, None]), None);
    }

    #[test]
    fn retains_dense_transients_in_a_short_waveform() {
        let root = Directory::new();
        let path = root.0.join("dense.wav");
        let frames = 65_536_usize;
        let mut wav = stereo_wav();
        wav.resize(44 + frames * 4, 0);
        wav[4..8].copy_from_slice(&((frames * 4 + 36) as u32).to_le_bytes());
        wav[40..44].copy_from_slice(&((frames * 4) as u32).to_le_bytes());
        let spike = 44 + 13_371 * 4;
        wav[spike..spike + 2].copy_from_slice(&i16::MIN.to_le_bytes());
        wav[spike + 2..spike + 4].copy_from_slice(&16_384_i16.to_le_bytes());
        fs::write(&path, wav).unwrap();
        let waveform = read_track_waveform_detail(
            "dense.wav",
            &Options {
                audio_root: Some(root.0.clone()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!waveform.sampled);
        assert_eq!(waveform.channels[0].len(), DENSE_BINS as usize);
        assert_eq!(waveform.channels[0][6684], (0., 0.));
        assert_eq!(waveform.channels[0][6685], (-1., 0.));
        assert_eq!(waveform.channels[1][6685], (0., 0.5));
        assert_eq!(waveform.channels[1][6686], (0., 0.));
        let overview = read_track_waveform(
            "dense.wav",
            &Options {
                audio_root: Some(root.0.clone()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(overview.channels[0].len(), SAMPLED_BINS as usize);
        assert!(overview.channels[0].contains(&(-1., 0.)));
    }

    #[test]
    fn marks_bounded_large_source_reads_as_sampled() {
        let root = Directory::new();
        let path = root.0.join("long.wav");
        let mut header = stereo_wav();
        header.truncate(44);
        let bytes = (MAX_SCAN_BYTES + READ_BYTES) as u32;
        header[4..8].copy_from_slice(&(bytes + 36).to_le_bytes());
        header[40..44].copy_from_slice(&bytes.to_le_bytes());
        fs::write(&path, &header).unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(u64::from(bytes) + header.len() as u64)
            .unwrap();
        let options = Options {
            audio_root: Some(root.0.clone()),
            ..Default::default()
        };
        let waveform = read_track_waveform("long.wav", &options).unwrap();
        assert!(waveform.sampled);
        assert_eq!(waveform.channels[0].len(), SAMPLED_BINS as usize);
        assert!(
            waveform
                .channels
                .iter()
                .flatten()
                .all(|&peak| peak == (0., 0.))
        );
    }

    #[test]
    fn rejects_truncated_sample_data_and_ignores_nonfinite_float_amplitudes() {
        let root = Directory::new();
        let path = root.0.join("truncated.wav");
        let mut wav = stereo_wav();
        wav.pop();
        fs::write(&path, wav).unwrap();
        let options = Options {
            audio_root: Some(root.0.clone()),
            ..Default::default()
        };
        assert_eq!(
            read_track_waveform("truncated.wav", &options)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(sample(&f32::NAN.to_le_bytes(), 3), None);
        assert_eq!(sample(&1.5_f32.to_le_bytes(), 3), Some(1.));
        assert_eq!(sample(&[0, 0, 128], 1), Some(-1.));
    }
}
