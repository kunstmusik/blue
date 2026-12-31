//! Native opt-in project host. One compilation owns all requested runtimes.
//! Mirrors the budgets and global variables of @blue/data/javascript-runtime.ts (MIT).
// Unit tests use the same WAV bytes as the Clips launcher integration test.
#[cfg(test)]
#[path = "../tests/fixtures/audio_bin.rs"]
mod audio_bin;
mod blue_live;
#[cfg(feature = "code-repository")]
pub mod code_repository;
mod console_bindings;
pub mod engine;
mod external;
pub mod file_manager;
mod java;
#[cfg(feature = "javascript")]
mod javascript;
pub mod libraries;
#[cfg(feature = "unified-library")]
pub mod manual;
#[cfg(feature = "local-control")]
pub mod mcp;
mod media;
#[cfg(feature = "physical-midi")]
pub mod midi;
pub mod midi_import;
#[cfg(feature = "local-control")]
pub mod osc;
mod paths;
pub mod soundfont;
use blue_data::project::{
    ClipHost, CompileError, CompileHost, CsdOptions, EnginePlan, HostReply, HostRequest,
    PreparedClipScore, ProjectDocument, RenderCsdResult,
};
pub use blue_live::{BlueLiveWorker, prepare_blue_live_trigger};
pub use console_bindings::ConsoleBindings;
pub use external::{EXTERNAL_DISABLED, run_external_score_command, test_external_score_object};
pub use java::{
    CLOJURE_DEPENDENCIES_DISABLED, ConsoleEvaluation, ConsoleLanguage, JAVA_DISABLED, JavaConfig,
    JavaConsole, find_java, test_python_instrument, test_score_object,
};
#[cfg(feature = "javascript")]
pub use javascript::{JavaScriptConsole, test_javascript_instrument, test_javascript_score_object};
pub use media::{
    AUDIO_PREVIEW_WAV, AudioPreview, AudioWaveform, PreparedClipMedia, PreparedMixerSample,
    PreparedTrackMedia, TrackAudioFile, TrackMediaPreparationError, inspect_project_audio,
    observe_audio, prepare_audio_preview, prepare_launcher, prepare_mixer_sample,
    prepare_track_media, prepare_track_media_for_plan, prepare_track_media_with_engine,
    prepare_track_media_with_runtime, read_track_waveform, read_track_waveform_detail,
    select_track_audio, select_track_audio_open, unresolved_audio_paths,
};
pub use paths::conventional_path;
use std::{
    collections::{HashMap, hash_map::RandomState},
    fs::File,
    hash::{BuildHasher, Hasher},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const MAX_TIME: Duration = Duration::from_secs(15);

/// Lowercase hexadecimal SHA-256 digest of `bytes`.
#[cfg(any(feature = "code-repository", feature = "unified-library"))]
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Streaming lowercase hexadecimal SHA-256 digest of a file on disk.
#[cfg(any(feature = "code-repository", feature = "unified-library"))]
pub fn sha256_file_hex(path: &Path) -> io::Result<String> {
    sha256_reader_hex(File::open(path)?)
}

/// Hash an already-open stream, including a caller-supplied read limit.
#[cfg(any(feature = "code-repository", feature = "unified-library"))]
pub fn sha256_reader_hex(mut file: impl Read) -> io::Result<String> {
    use sha2::Digest;
    let mut hasher = sha2::Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let count = match file.read(&mut buf) {
            Ok(0) => break,
            Ok(count) => count,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        };
        hasher.update(&buf[..count]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// The SHA-256 of a project's canonical script bytes, as hexadecimal.
#[cfg(any(feature = "code-repository", feature = "unified-library"))]
pub fn script_fingerprint(source: &[u8]) -> String {
    sha256_hex(source)
}

#[derive(Debug, Clone)]
pub struct Options {
    pub java: Option<JavaConfig>,
    pub javascript: bool,
    pub external: bool,
    /// Optional timeout override for external score commands.
    /// `None` or `Some(Duration::ZERO)` uses the 30-second default.
    pub external_timeout: Option<Duration>,
    pub project_dir: Option<PathBuf>,
    /// Absolute grants must already be canonical when captured. Do not
    /// follow a replacement link by recanonicalizing them on each use.
    pub audio_root: Option<PathBuf>,
    /// Search hint for standalone audio probes. Compilers read the committed document.
    pub media_folder: String,
    /// Shared by all snapshots of one folder grant, independent of run cancellation.
    pub audio_revoked: Arc<AtomicBool>,
    pub timeout: Duration,
    pub cancelled: Arc<AtomicBool>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            java: None,
            javascript: false,
            external: false,
            external_timeout: None,
            project_dir: None,
            audio_root: None,
            media_folder: String::new(),
            audio_revoked: Arc::default(),
            timeout: MAX_TIME,
            cancelled: Arc::default(),
        }
    }
}

impl Options {
    pub fn with_project_media(mut self, doc: &ProjectDocument) -> Self {
        if self.audio_root.is_some() {
            self.media_folder = doc
                .project_properties()
                .map(|p| p.media_folder)
                .unwrap_or_default();
        }
        self
    }

    fn check(&self) -> Result<(), String> {
        if self.cancelled.load(Ordering::Acquire) {
            Err("Compilation cancelled".into())
        } else if self.audio_root.is_some() && self.audio_revoked.load(Ordering::Acquire) {
            Err("Audio folder access has been withdrawn.".into())
        } else {
            Ok(())
        }
    }
}

/// Only explicit options activate project code or local audio. Cancellation
/// invalidates the entire result, including work done before the last callback.
pub fn compile(doc: &ProjectDocument, disk: bool, options: &Options) -> Result<String, String> {
    options.check()?;
    // A one-shot caller (including the CLI) may supply a relative directory.
    let mut bound = options.clone();
    if let Some(root) = options.audio_root.as_ref().filter(|p| p.is_relative()) {
        bound.audio_root = Some(root.canonicalize().map_err(|e| e.to_string())?);
    }
    compile_observed(doc, disk, &bound).0
}

/// Use the canonical audio root captured at launch and return this render's
/// observed counts. Callers must discard
/// both results when the request has been superseded or cancelled.
pub fn compile_observed(
    doc: &ProjectDocument,
    disk: bool,
    options: &Options,
) -> (Result<String, String>, HashMap<String, u32>) {
    let (render, channels) =
        compile_observed_with_options(doc, disk, options, CsdOptions::default());
    (render.map(|render| render.csd_text), channels)
}

/// Return generated bindings and observed audio counts from the same host run.
/// Cancellation or supersession invalidates both.
pub fn compile_observed_with_options(
    doc: &ProjectDocument,
    disk: bool,
    options: &Options,
    csd_options: CsdOptions,
) -> (Result<RenderCsdResult, String>, HashMap<String, u32>) {
    compile_with_media(doc, options, |python, channels, callback| {
        doc.compile_with_host_audio_layout_and_options(
            disk,
            python,
            channels,
            csd_options,
            callback,
        )
    })
}

/// Prepare one Playback pass from a committed document using explicit grants.
/// Uses the canonical audio root captured at launch. Cancellation or
/// supersession invalidates both the plan and the observed audio counts.
pub fn compile_playback_observed(
    doc: &ProjectDocument,
    options: &Options,
    csd_options: CsdOptions,
) -> (Result<EnginePlan, String>, HashMap<String, u32>) {
    compile_with_media(doc, options, |python, channels, callback| {
        doc.compile_playback_with_host(python, channels, csd_options, callback)
    })
}

/// One disposable runtime for an explicit Score measurement. Only the selected
/// objects can request audio, and External commands are never a measurement host.
pub fn prepare_objective_durations(
    document: &ProjectDocument,
    targets: &[String],
    options: &Options,
) -> Result<Option<blue_data::project::ProjectOperation>, String> {
    let mut options = options.clone().with_project_media(document);
    options.external = false;
    let mut media = media::Media::inspect(Vec::new(), &options);
    generate(document, &options, &mut media, |_, _, callback| {
        document
            .prepare_objective_durations_with_host(targets, callback, options.cancelled.clone())
            .map_err(|error| CompileError {
                path: "Score",
                message: error.to_string(),
            })
    })
}

/// Prepare the launcher graph, running only the scripts the options allow.
pub fn prepare_clips(
    doc: &ProjectDocument,
    metering: bool,
    options: &Options,
) -> Result<(PreparedClipScore, EnginePlan), String> {
    let options = &options.clone().with_project_media(doc);
    let mut media = media::Media::inspect(Vec::new(), options);
    generate(doc, options, &mut media, |java, _, callback| {
        doc.prepare_clips(
            metering,
            ClipHost {
                javascript: options.javascript && cfg!(feature = "javascript"),
                java,
                external: options.external,
                // Random processors without a seed differ at each launch.
                seed: Some(RandomState::new().build_hasher().finish()),
                cancelled: Some(options.cancelled.clone()),
                callback: Some(callback),
            },
        )
    })
}

fn compile_with_media<T>(
    doc: &ProjectDocument,
    options: &Options,
    compile: impl for<'a> FnOnce(
        bool,
        &HashMap<String, u32>,
        &'a mut CompileHost<'a>,
    ) -> Result<T, CompileError>,
) -> (Result<T, String>, HashMap<String, u32>) {
    let paths = if options.audio_root.is_some() && options.check().is_ok() {
        doc.track_audio_paths()
    } else {
        Vec::new()
    };
    let options = &options.clone().with_project_media(doc);
    let mut media = media::Media::inspect(paths, options);
    let result = generate(doc, options, &mut media, compile);
    let validated = media.validate(options);
    (
        result.and_then(|csd| validated.map(|()| csd)),
        media.channels,
    )
}

fn generate<T>(
    doc: &ProjectDocument,
    options: &Options,
    media: &mut media::Media,
    compile: impl for<'a> FnOnce(
        bool,
        &HashMap<String, u32>,
        &'a mut CompileHost<'a>,
    ) -> Result<T, CompileError>,
) -> Result<T, String> {
    options.check()?;
    #[cfg(feature = "javascript")]
    let mut js = javascript::Session::default();
    let mut java = java::Session::default();
    let result = compile(
        options.java.is_some(),
        &media.channels.clone(),
        &mut |request| {
            options.check()?;
            match request {
                #[cfg(feature = "javascript")]
                request if matches!(&request, HostRequest::Script { language, .. } if language == "javascript") => {
                    js.resolve(request, options)
                }
                HostRequest::Script {
                    language,
                    code,
                    command,
                    ..
                } if language == "external" => {
                    external::resolve(command.as_deref().unwrap_or(""), &code, options)
                }
                HostRequest::Audio { path } => media.audio(&path, options),
                request => java.resolve(doc, request, options.java.as_ref(), &options.cancelled),
            }
        },
    );
    drop(java);
    options.check()?;
    result.map_err(|e| e.to_string())
}

fn resolve(search: &media::Search, path: &str, options: &Options) -> io::Result<HostReply> {
    let file = search.resolve(Path::new(path))?;
    options.check().map_err(io::Error::other)?;
    audio_reply(file)
}

fn audio_reply(file: PathBuf) -> io::Result<HostReply> {
    let mut reader = File::open(&file)?;
    let len = reader.metadata()?.len();
    let (channels, sample_rate, frames) = wav(&mut reader, len)?;
    let path = file
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Non-Unicode audio path"))?;
    Ok(HostReply::Audio {
        path: path.into(),
        channels,
        sample_rate,
        frames,
    })
}

fn wav(file: &mut (impl Read + Seek), len: u64) -> io::Result<(u32, u32, u64)> {
    read_wave(file, len, false)
}

#[derive(Clone, Copy, Debug)]
pub struct RenderWave {
    pub channels: u32,
    pub sample_rate: u32,
    pub frames: u64,
}

impl RenderWave {
    pub fn seconds(self) -> f64 {
        self.frames as f64 / f64::from(self.sample_rate)
    }
}

/// Verify the ordinary 16-bit PCM RIFF file produced by a one-shot render.
pub fn validate_render_wave(mut file: &File) -> io::Result<RenderWave> {
    let len = file.metadata()?.len();
    file.seek(SeekFrom::Start(0))?;
    let (channels, sample_rate, frames) = read_wave(&mut file, len, true)?;
    Ok(RenderWave {
        channels,
        sample_rate,
        frames,
    })
}

/// Verify that a WAV file uses a layout the audio preview can read.
pub fn validate_playable_wave(mut file: &File) -> io::Result<()> {
    let len = file.metadata()?.len();
    file.seek(SeekFrom::Start(0))?;
    wav_header(&mut file, len).map(|_| ())
}

fn read_wave(
    file: &mut (impl Read + Seek),
    len: u64,
    managed_render: bool,
) -> io::Result<(u32, u32, u64)> {
    let header = parse_header(file, len, managed_render)?;
    Ok((header.channels, header.rate, header.frames))
}

struct WavHeader {
    channels: u32,
    rate: u32,
    frames: u64,
    data_offset: u64,
    align: usize,
    format: u32,
    bits: u32,
}

// Only uncompressed PCM and IEEE float RIFF/WAVE. Read headers, never sample payloads.
fn wav_header(file: &mut (impl Read + Seek), len: u64) -> io::Result<WavHeader> {
    parse_header(file, len, false)
}

fn parse_header(
    file: &mut (impl Read + Seek),
    len: u64,
    managed_render: bool,
) -> io::Result<WavHeader> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid or unsupported WAV");
    let mut header = [0; 12];
    file.read_exact(&mut header)?;
    let end = 8 + u64::from(u32::from_le_bytes(header[4..8].try_into().unwrap()));
    if &header[..4] != b"RIFF"
        || &header[8..] != b"WAVE"
        || end > len
        || (managed_render && end != len)
    {
        return Err(invalid());
    }
    let mut pos = 12;
    let mut format = None;
    let mut data = None;
    for _ in 0..4096 {
        if pos == end {
            break;
        }
        if pos + 8 > end {
            return Err(invalid());
        }
        file.seek(SeekFrom::Start(pos))?;
        let mut chunk = [0; 8];
        file.read_exact(&mut chunk)?;
        let bytes = u64::from(u32::from_le_bytes(chunk[4..].try_into().unwrap()));
        let offset = pos + 8;
        pos = offset + bytes + (bytes % 2);
        if pos > end {
            return Err(invalid());
        }
        match &chunk[..4] {
            b"fmt " => {
                if bytes < 16 || format.is_some() {
                    return Err(invalid());
                }
                let mut fmt = [0; 16];
                file.read_exact(&mut fmt)?;
                let word = |i: usize| u32::from(u16::from_le_bytes([fmt[i], fmt[i + 1]]));
                let channels = word(2);
                let rate = u32::from_le_bytes(fmt[4..8].try_into().unwrap());
                let align = word(12);
                let bits = word(14);
                let supported = if managed_render || word(0) == 0xfffe {
                    bits == 16
                        && match word(0) {
                            1 => true,
                            0xfffe if bytes >= 40 => {
                                // WAVEFORMATEXTENSIBLE adds valid bits, a speaker
                                // mask and the little-endian PCM subformat GUID.
                                const PCM: [u8; 16] =
                                    [1, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113];
                                let mut extra = [0; 24];
                                file.read_exact(&mut extra)?;
                                let extra_size =
                                    u64::from(u16::from_le_bytes([extra[0], extra[1]]));
                                let valid_bits =
                                    u32::from(u16::from_le_bytes([extra[2], extra[3]]));
                                (22..=bytes - 18).contains(&extra_size)
                                    && (1..=bits).contains(&valid_bits)
                                    && extra[8..] == PCM
                            }
                            _ => false,
                        }
                } else {
                    matches!((word(0), bits), (1, 8 | 16 | 24 | 32) | (3, 32 | 64))
                };
                if !supported
                    || channels == 0
                    || rate == 0
                    || align != channels * (bits / 8)
                    || rate.checked_mul(align)
                        != Some(u32::from_le_bytes(fmt[8..12].try_into().unwrap()))
                {
                    return Err(invalid());
                }
                format = Some((
                    channels,
                    rate,
                    align,
                    if word(0) == 0xfffe { 1 } else { word(0) },
                    bits,
                ));
            }
            b"data" if data.is_some() => return Err(invalid()),
            b"data" => data = Some((offset, bytes)),
            _ => {}
        }
    }
    let (channels, rate, align, format, bits) = format.ok_or_else(invalid)?;
    let (data_offset, size) = data.ok_or_else(invalid)?;
    let frames = size / u64::from(align);
    if pos != end || size == 0 || size % u64::from(align) != 0 {
        return Err(invalid());
    }
    Ok(WavHeader {
        channels,
        rate,
        frames,
        data_offset,
        align: align as usize,
        format,
        bits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs};

    const SINE: &str = include_str!("../../../fixtures/sine.blue");
    fn load(xml: &str) -> ProjectDocument {
        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(xml, "native.blue", "native");
        assert!(report.ok, "{:?}", report.diagnostics);
        doc
    }

    #[cfg(feature = "javascript")]
    fn script(code: &str) -> ProjectDocument {
        let mut xml = SINE
            .replace(
                "GenericScore\"",
                "JavaScriptObject\" onLoadProcessable=\"true\"",
            )
            .replace(
                "<score>i1 0 2 440 0.2</score>",
                &format!("<javaScriptCode>{code}</javaScriptCode>"),
            )
            .replace("GenericInstrument", "JavaScriptInstrument");
        let start = xml.find("<instrumentText>").unwrap() + "<instrumentText>".len();
        let end = xml.find("</instrumentText>").unwrap();
        xml.replace_range(start..end, "instrument = 'out ' + counter;");
        load(&xml)
    }

    #[cfg(feature = "javascript")]
    fn enabled() -> Options {
        Options {
            javascript: true,
            ..Default::default()
        }
    }

    #[test]
    #[cfg(feature = "javascript")]
    fn objective_measurement_observes_existing_grants_and_cancellation() {
        let (top, _) = SINE.split_once("<score>").unwrap();
        let mut doc = load(&format!(
            r#"{top}<score><soundObject type="PolyObject"><soundLayer>
            <soundObject type="PolyObject"><subjectiveDuration>2</subjectiveDuration>
            <timeBehavior>2</timeBehavior>
            <soundLayer><soundObject type="JavaScriptObject" onLoadProcessable="false">
            <timeBehavior>2</timeBehavior><javaScriptCode>score = 'i1 0 3';</javaScriptCode>
            </soundObject></soundLayer></soundObject></soundLayer></soundObject></score></blueData>"#
        ));
        let key = doc.keyed_score_timeline()[0].layers[0].objects[0]
            .key
            .to_opaque_id();
        let targets = &[key];
        assert!(prepare_objective_durations(&doc, targets, &Options::default()).is_err());
        let authorized = enabled();
        let op = prepare_objective_durations(&doc, targets, &authorized)
            .unwrap()
            .unwrap();
        authorized.cancelled.store(true, Ordering::Release);
        assert!(prepare_objective_durations(&doc, targets, &authorized).is_err());
        assert!(doc.submit(op).unwrap().is_some());
        assert_eq!(
            doc.keyed_score_timeline()[0].layers[0].objects[0].duration_beats,
            3.
        );
    }

    #[test]
    #[cfg(feature = "javascript")]
    fn isolated_session_per_compile() {
        let doc = script(
            "var counter = (counter || 0) + 1; score = 'i1 0 ' + blueDuration + ' ' + counter;",
        );
        let before = doc.project().unwrap().save_xml();
        assert!(
            compile(&doc, false, &Options::default())
                .unwrap_err()
                .contains("disabled")
        );
        for disk in [true, false] {
            let result = compile(&doc, disk, &enabled()).unwrap();
            assert!(result.contains("i1\t0.0\t2\t2"));
            assert!(result.contains("out 2"));
        }
        assert_eq!(before, doc.project().unwrap().save_xml());
    }

    #[test]
    fn host_free_playback_without_meters_uses_playback_profile() {
        let doc = load(SINE);
        let (plan, channels) =
            compile_playback_observed(&doc, &Options::default(), CsdOptions::default());
        let plan = plan.unwrap();
        assert!(channels.is_empty());
        assert!(plan.playback.meter_binding_map.is_none());
        assert_eq!(
            serde_json::to_value(&plan).unwrap(),
            serde_json::to_value(doc.to_realtime_engine_plan().unwrap()).unwrap(),
        );
        assert_eq!(plan.playhead(0.75), 0.75);
    }

    #[test]
    #[cfg(feature = "javascript")]
    fn playback_uses_explicit_javascript_grant_and_a_fresh_session() {
        let doc = script(
            "var counter = (counter || 0) + 1; score = 'i1 0 ' + blueDuration + ' ' + counter;",
        );
        let csd_options = CsdOptions::default();
        let denied = compile_playback_observed(&doc, &Options::default(), csd_options).0;
        assert!(denied.unwrap_err().contains("JavaScript disabled"));
        for _ in 0..2 {
            let (plan, channels) = compile_playback_observed(&doc, &enabled(), csd_options);
            let csd = plan.unwrap().playback.csd_text;
            assert!(csd.contains("i1\t0.0\t2\t2"));
            assert!(csd.contains("out 2"));
            assert!(channels.is_empty());
        }
        let failing = script("throw new Error('unavailable')");
        assert!(
            compile_playback_observed(&failing, &enabled(), csd_options)
                .0
                .unwrap_err()
                .contains("unavailable")
        );
    }

    #[test]
    #[cfg(feature = "javascript")]
    fn errors_and_interruption_discard_output() {
        let options = enabled();
        let error = compile(&script("throw new Error('boom')"), false, &options).unwrap_err();
        assert!(error.contains("boom"), "{error}");
        let looping = script("while (true) {}");
        let short = Options {
            timeout: Duration::from_millis(10),
            ..enabled()
        };
        assert!(
            compile(&looping, false, &short)
                .unwrap_err()
                .contains("timed out")
        );
        options.cancelled.store(true, Ordering::Release);
        assert!(
            compile(&looping, false, &options)
                .unwrap_err()
                .contains("cancelled")
        );
        assert!(compile(&load(SINE), true, &options).is_err());
    }

    #[test]
    fn managed_extensible_stereo_pcm_is_readable_after_freeze() {
        let mut bytes = b"RIFF\x40\0\0\0WAVEfmt \x28\0\0\0\xfe\xff\x02\0".to_vec();
        bytes.extend_from_slice(&44100_u32.to_le_bytes());
        bytes.extend_from_slice(&176400_u32.to_le_bytes());
        bytes.extend_from_slice(b"\x04\0\x10\0\x16\0\x10\0\x03\0\0\0");
        bytes.extend_from_slice(&[1, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]);
        bytes.extend_from_slice(b"data\x04\0\0\0\0\0\0\0");
        for managed in [true, false] {
            let mut cursor = std::io::Cursor::new(&bytes);
            assert_eq!(
                read_wave(&mut cursor, bytes.len() as u64, managed).unwrap(),
                (2, 44100, 1)
            );
        }
    }

    #[test]
    fn reads_wav_only_inside_enabled_root() {
        let root = env::temp_dir().join(format!(
            "blue-host-wav-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let mut bytes = b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
        bytes.extend_from_slice(&44100_u32.to_le_bytes());
        bytes.extend_from_slice(&176400_u32.to_le_bytes());
        bytes.extend_from_slice(b"\x04\0\x10\0data\x04\0\0\0\0\0\0\0");
        let path = root.join("test.wav");
        fs::write(&path, &bytes).unwrap();
        let options = Options {
            audio_root: Some(root.clone()),
            ..Options::default()
        };
        assert!(matches!(
            resolve(&media::Search::new(&options).unwrap(), "test.wav", &options).unwrap(),
            HostReply::Audio {
                channels: 2,
                sample_rate: 44100,
                frames: 1,
                ..
            }
        ));
        let doc = load(&SINE.replace("GenericScore", "AudioFile").replace(
            "<score>i1 0 2 440 0.2</score>",
            "<soundFileName>test.wav</soundFileName>",
        ));
        assert!(compile(&doc, false, &Options::default()).is_err());
        assert!(compile(&doc, false, &options).unwrap().contains("test.wav"));
        let track = load(&SINE.replace(
            "  </score>",
            r#"<trackLayerGroup uniqueId="group"><tracks><track uniqueId="track">
               <audioClip><audioFile>test.wav</audioFile><numChannels>2</numChannels><duration>1</duration><looping>false</looping></audioClip>
               </track></tracks></trackLayerGroup></score>"#,
        ));
        let csd_options = CsdOptions::default();
        let java_only = Options {
            java: Some(JavaConfig::new(PathBuf::new(), root.clone())),
            ..Options::default()
        };
        let (plan, channels) = compile_playback_observed(&track, &java_only, csd_options);
        let error = plan.unwrap_err();
        assert!(error.contains("Audio access disabled"), "{error}");
        assert!(channels.is_empty());
        let (plan, channels) = compile_playback_observed(&track, &options, csd_options);
        let path_expected = path.to_str().unwrap().replace('\\', "/");
        assert!(plan.unwrap().playback.csd_text.contains(&path_expected));
        assert_eq!(channels, HashMap::from([("test.wav".into(), 2)]));
        let paths = ["test.wav".to_owned(), "missing.wav".to_owned()];
        assert!(observe_audio(&paths, &Options::default()).is_empty());
        let observed = observe_audio(&paths, &options);
        assert_eq!(observed.len(), 1);
        assert_eq!(observed["test.wav"], 2);
        let mut inspected = media::Media::inspect(paths.to_vec(), &options);
        fs::write(root.join("missing.wav"), &bytes).unwrap();
        assert!(matches!(
            inspected.audio("missing.wav", &options),
            Ok(HostReply::Audio { channels: 2, .. })
        ));
        assert_eq!(inspected.channels["missing.wav"], 2);
        fs::remove_file(root.join("missing.wav")).unwrap();
        assert!(inspected.validate(&options).is_err());
        assert_eq!(inspected.channels, observed);
        let cancelled = Options::default();
        cancelled.cancelled.store(true, Ordering::Release);
        let cancelled = Options {
            audio_root: Some(root.clone()),
            ..cancelled
        };
        assert!(observe_audio(&paths, &cancelled).is_empty());
        assert!(compile_observed(&doc, false, &cancelled).0.is_err());
        let (plan, channels) = compile_playback_observed(&track, &cancelled, csd_options);
        assert!(plan.unwrap_err().contains("cancelled"));
        assert!(channels.is_empty());
        let inner = root.join("inner");
        fs::create_dir(&inner).unwrap();
        let restricted = Options {
            audio_root: Some(inner),
            ..Options::default()
        };
        assert_eq!(
            resolve(
                &media::Search::new(&restricted).unwrap(),
                "../test.wav",
                &restricted
            )
            .unwrap_err()
            .kind(),
            io::ErrorKind::PermissionDenied
        );
        assert!(observe_audio(&["../test.wav".to_owned()], &restricted).is_empty());
        let outside = load(
            &SINE
                .replace(
                    "<score>i1 0 2 440 0.2</score>",
                    "<soundFileName>../test.wav</soundFileName>",
                )
                .replace("GenericScore", "AudioFile"),
        );
        assert!(
            compile_playback_observed(&outside, &restricted, csd_options)
                .0
                .unwrap_err()
                .contains("inside the audio root")
        );
        fs::write(path, &bytes[..44]).unwrap();
        assert!(observe_audio(&paths, &options).is_empty());
        assert!(compile(&doc, false, &options).is_err());
        let (plan, channels) = compile_playback_observed(&track, &options, csd_options);
        assert!(plan.is_err());
        assert!(channels.is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
