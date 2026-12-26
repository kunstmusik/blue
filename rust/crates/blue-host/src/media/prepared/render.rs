use super::{CHUNK_BYTES, EngineError, PreparedTrackStretch, Recording, WAVE_HEADER_BYTES};
use crate::{engine::owned_csound_command, wav_header};
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};

const SOURCE: &str = "./source.wav";
const CSD: &str = "./prepare.csd";
const OUTPUT: &str = "./preparing.wav";
const MAX_WORKER_HEADER_BYTES: u64 = 64 * 1024;
const POLL: Duration = Duration::from_millis(10);

pub(super) fn render(
    (executable, library): (&Path, Option<&Path>),
    stretch: &PreparedTrackStretch,
    recording: &Recording,
    check: &mut impl FnMut() -> Result<(), EngineError>,
) -> Result<Recording, EngineError> {
    check()?;
    if !executable.is_absolute() {
        return Err(EngineError::InvalidInput(
            "Choose an absolute Blue Engine executable for Track preparation".into(),
        ));
    }
    let wave = FloatWave::new(
        stretch.channels,
        stretch.output_sample_rate,
        stretch.output_frames,
        stretch.output_ksmps,
    )?;
    let worker_csd = stretch
        .compile(SOURCE)
        .map_err(|error| EngineError::InvalidInput(error.to_string()))?;
    let scratch = Scratch::new()?;
    scratch.write(SOURCE, recording.chunks(), check)?;
    scratch.write(CSD, worker_csd.as_bytes().chunks(CHUNK_BYTES), check)?;
    let output = scratch.path.join(OUTPUT);

    let mut command = stretch_command(executable, &scratch.path);
    if let Some(path) = library {
        command.env("LIBCSOUND_PATH", path);
    }
    check()?;
    // Own the worker after scratch so cancellation kills and reaps it before
    // the input and output names are removed.
    let mut worker = Worker(command.spawn().map_err(io_error)?);
    loop {
        check()?;
        if let Some(status) = worker.0.try_wait().map_err(io_error)? {
            if !status.success() {
                return Err(EngineError::Performance(format!(
                    "Cannot render the prepared Track excerpt ({status})."
                )));
            }
            break;
        }
        match output.symlink_metadata() {
            Ok(metadata) if !metadata.is_file() || metadata.len() > wave.worker_byte_limit() => {
                return Err(invalid_wave());
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(io_error(error)),
        }
        thread::sleep(POLL);
    }
    check()?;
    let metadata = output.symlink_metadata().map_err(io_error)?;
    if !metadata.is_file() || metadata.len() > wave.worker_byte_limit() {
        return Err(invalid_wave());
    }
    wave.read(File::open(output).map_err(io_error)?, metadata.len(), check)
}

fn stretch_command(executable: &Path, scratch: &Path) -> Command {
    let mut command = owned_csound_command(executable);
    command
        .current_dir(scratch)
        .env("CSOUND7RC", "")
        .env_remove("BLUE_ENGINE_REPORT_PROGRESS")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .args(["-d", "-m0", "--format=wav:double", "-o", OUTPUT, CSD]);
    command
}

#[test]
fn track_stretch_requires_ownership_before_worker_options() {
    let command = stretch_command(Path::new("engine"), Path::new("scratch"));
    let expected = [
        "--run-csound",
        "--csound-owner-pid",
        &std::process::id().to_string(),
        "--",
        "-d",
        "-m0",
        "--format=wav:double",
        "-o",
        OUTPUT,
        CSD,
    ];
    assert!(command.get_args().eq(expected));
}

struct Worker(Child);

impl Drop for Worker {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

struct Scratch {
    path: PathBuf,
    identity: (u64, u64),
}

impl Scratch {
    fn new() -> Result<Self, EngineError> {
        let mut nonce = [0; 16];
        File::open("/dev/urandom")
            .and_then(|mut file| file.read_exact(&mut nonce))
            .map_err(io_error)?;
        let path = std::env::temp_dir()
            .canonicalize()
            .map_err(io_error)?
            .join(format!("blue-track-{:032x}", u128::from_ne_bytes(nonce)));
        DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .map_err(io_error)?;
        let metadata = path.symlink_metadata().map_err(io_error)?;
        Ok(Self {
            path,
            identity: (metadata.dev(), metadata.ino()),
        })
    }

    fn write<'a>(
        &self,
        name: &str,
        chunks: impl IntoIterator<Item = &'a [u8]>,
        check: &mut impl FnMut() -> Result<(), EngineError>,
    ) -> Result<(), EngineError> {
        check()?;
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o400)
            .open(self.path.join(name))
            .map_err(io_error)?;
        for chunk in chunks {
            check()?;
            file.write_all(chunk).map_err(io_error)?;
        }
        Ok(())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if self.path.symlink_metadata().is_ok_and(|metadata| {
            metadata.is_dir() && (metadata.dev(), metadata.ino()) == self.identity
        }) {
            for name in [SOURCE, CSD, OUTPUT] {
                let _ = fs::remove_file(self.path.join(name));
            }
            let _ = fs::remove_dir(&self.path);
        }
    }
}

struct FloatWave {
    channels: u16,
    rate: u32,
    frames: u32,
    max_frames: u32,
}

impl FloatWave {
    fn new(channels: u32, rate: u32, frames: u64, block: u32) -> Result<Self, EngineError> {
        let align = channels.checked_mul(8).ok_or_else(invalid_wave)?;
        let frames = u32::try_from(frames).map_err(|_| invalid_wave())?;
        if block == 0 {
            return Err(invalid_wave());
        }
        let max_frames = frames
            .checked_next_multiple_of(block)
            .ok_or_else(invalid_wave)?;
        if !matches!(channels, 1 | 2)
            || rate == 0
            || frames == 0
            || rate.checked_mul(align).is_none()
            || max_frames.checked_mul(align).is_none_or(|bytes| {
                u64::from(bytes) + MAX_WORKER_HEADER_BYTES > u64::from(u32::MAX)
            })
        {
            return Err(invalid_wave());
        }
        Ok(Self {
            channels: channels as u16,
            rate,
            frames,
            max_frames,
        })
    }

    fn align(&self) -> u16 {
        self.channels * 8
    }

    fn sample_bytes(&self) -> u64 {
        u64::from(self.frames) * u64::from(self.align())
    }

    fn worker_byte_limit(&self) -> u64 {
        u64::from(self.max_frames) * u64::from(self.align()) + MAX_WORKER_HEADER_BYTES
    }

    fn read(
        &self,
        mut file: impl Read + Seek,
        len: u64,
        check: &mut impl FnMut() -> Result<(), EngineError>,
    ) -> Result<Recording, EngineError> {
        check()?;
        let mut riff = [0; 8];
        file.read_exact(&mut riff).map_err(|_| invalid_wave())?;
        let length = u64::from(u32::from_le_bytes(riff[4..8].try_into().unwrap())) + 8;
        if length != len || len > self.worker_byte_limit() {
            return Err(invalid_wave());
        }
        file.rewind().map_err(io_error)?;
        let header = wav_header(&mut file, len).map_err(|_| invalid_wave())?;
        if header.channels != u32::from(self.channels)
            || header.rate != self.rate
            || (header.frames != u64::from(self.frames)
                && header.frames != u64::from(self.max_frames))
            || header.format != 3
            || header.bits != 64
            || len - header.frames * u64::from(self.align()) > MAX_WORKER_HEADER_BYTES
        {
            return Err(invalid_wave());
        }
        file.seek(SeekFrom::Start(header.data_offset))
            .map_err(io_error)?;

        // The stock DSP uses the project control block. Keep the exact
        // excerpt and discard only the suffix of its last rendered block.
        let mut bytes = self.header();
        bytes.resize((WAVE_HEADER_BYTES + self.sample_bytes()) as usize, 0);
        for chunk in bytes[WAVE_HEADER_BYTES as usize..].chunks_mut(CHUNK_BYTES) {
            check()?;
            file.read_exact(chunk).map_err(|_| invalid_wave())?;
            if chunk
                .chunks_exact(8)
                .any(|sample| !f64::from_le_bytes(sample.try_into().unwrap()).is_finite())
            {
                return Err(invalid_wave());
            }
        }
        check()?;
        Ok(Recording { bytes })
    }

    fn header(&self) -> Vec<u8> {
        let data_bytes = self.sample_bytes() as u32;
        let align = self.align();
        let mut bytes = Vec::with_capacity((WAVE_HEADER_BYTES + self.sample_bytes()) as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(data_bytes + WAVE_HEADER_BYTES as u32 - 8).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&3_u16.to_le_bytes());
        bytes.extend_from_slice(&self.channels.to_le_bytes());
        bytes.extend_from_slice(&self.rate.to_le_bytes());
        bytes.extend_from_slice(&(self.rate * u32::from(align)).to_le_bytes());
        bytes.extend_from_slice(&align.to_le_bytes());
        bytes.extend_from_slice(&64_u16.to_le_bytes());
        bytes.extend_from_slice(b"fact");
        bytes.extend_from_slice(&4_u32.to_le_bytes());
        bytes.extend_from_slice(&self.frames.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_bytes.to_le_bytes());
        bytes
    }
}

fn invalid_wave() -> EngineError {
    EngineError::Performance("Csound did not produce the expected float64 Track WAV.".into())
}

fn io_error(error: io::Error) -> EngineError {
    EngineError::Io("Render prepared Track excerpt", error)
}

#[cfg(test)]
mod tests;
