//! Stage the exact selection for independent Audio File Player playback.
use crate::{AudioWaveform, Options, WavHeader, read_track_waveform, wav_header};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub const AUDIO_PREVIEW_WAV: &str = "source.wav";

pub struct AudioPreview {
    pub bytes: u64,
    pub sample_rate: u32,
    pub waveform: AudioWaveform,
}

/// Validate one explicitly selected file and stage its samples under a known
/// filename. The caller owns an exclusive, private temporary directory and
/// retains it until the playback process has exited.
pub fn prepare_audio_preview(
    path: &Path,
    private_directory: &Path,
    cancelled: Arc<AtomicBool>,
) -> io::Result<AudioPreview> {
    let check = || {
        if cancelled.load(Ordering::Acquire) {
            Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Audio preview cancelled",
            ))
        } else {
            Ok(())
        }
    };
    check()?;
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "Choose a regular mono or stereo WAV file.",
        )
    };
    if !path.is_absolute() || !fs::metadata(path)?.is_file() {
        return Err(invalid());
    }
    let mut source = File::open(path)?;
    let observed = source.metadata()?;
    if !observed.is_file() {
        return Err(invalid());
    }
    let format = wav_header(&mut source, observed.len())?;
    if !matches!(format.channels, 1 | 2) {
        return Err(invalid());
    }

    let directory = private_directory.canonicalize()?;
    let mut target = File::create_new(directory.join(AUDIO_PREVIEW_WAV))?;
    let source_bytes = format.frames * format.align as u64;
    write_wave_header(&mut target, &format, source_bytes)?;
    source.seek(SeekFrom::Start(format.data_offset))?;
    let mut remaining = source_bytes;
    let mut buffer = vec![0; 128 * 1024];
    while remaining > 0 {
        check()?;
        let count = remaining.min(buffer.len() as u64) as usize;
        let samples = &mut buffer[..count];
        source.read_exact(samples)?;
        // Validate every float sample, including those outside the bounded
        // waveform scan. Both the buffer and payload end on sample boundaries.
        let finite = match (format.format, format.bits) {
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
        };
        if !finite {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Audio file contains non-finite WAV samples.",
            ));
        }
        target.write_all(samples)?;
        remaining -= count as u64;
    }
    if !source_bytes.is_multiple_of(2) {
        target.write_all(&[0])?;
    }
    target.flush()?;
    drop(target);
    let after = source.metadata()?;
    if after.len() != observed.len() || after.modified()? != observed.modified()? {
        return Err(io::Error::other(
            "Audio file changed during preview. Open it again.",
        ));
    }
    drop(source);
    check()?;

    // Inspect the staged samples, so the waveform and transport always refer
    // to the same source. This grant is private to the standalone preview.
    let waveform = read_track_waveform(
        AUDIO_PREVIEW_WAV,
        &Options {
            audio_root: Some(directory),
            cancelled: cancelled.clone(),
            timeout: Duration::from_secs(2),
            ..Options::default()
        },
    )?;
    check()?;
    Ok(AudioPreview {
        bytes: observed.len(),
        sample_rate: format.rate,
        waveform,
    })
}

fn write_wave_header(target: &mut File, format: &WavHeader, bytes: u64) -> io::Result<()> {
    // Drop input metadata and arbitrary chunks before handing audio to Csound.
    // The shared parser guarantees that this smaller canonical file fits RIFF
    // and that the byte-rate and the narrow format fields are representable.
    let mut header = Vec::with_capacity(44);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&((36 + bytes + bytes % 2) as u32).to_le_bytes());
    header.extend_from_slice(b"WAVEfmt ");
    header.extend_from_slice(&16_u32.to_le_bytes());
    header.extend_from_slice(&(format.format as u16).to_le_bytes());
    header.extend_from_slice(&(format.channels as u16).to_le_bytes());
    header.extend_from_slice(&format.rate.to_le_bytes());
    header.extend_from_slice(&(format.rate * format.align as u32).to_le_bytes());
    header.extend_from_slice(&(format.align as u16).to_le_bytes());
    header.extend_from_slice(&(format.bits as u16).to_le_bytes());
    header.extend_from_slice(b"data");
    header.extend_from_slice(&(bytes as u32).to_le_bytes());
    target.write_all(&header)
}
