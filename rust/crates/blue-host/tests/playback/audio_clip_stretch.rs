use blue_data::project::{AudioClipEdit, AudioClipSpeedMode, ProjectDocument, ProjectOperation};
use blue_host::{Options, compile};
use std::{
    env,
    f64::consts::TAU,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const XML: &str = r#"<blueData version="2.10.1">
  <projectProperties>
    <sampleRate>44100</sampleRate><ksmps>32</ksmps><channels>2</channels>
    <useZeroDbFS>true</useZeroDbFS><zeroDbFS>1</zeroDbFS>
    <diskSampleRate>44100</diskSampleRate><diskKsmps>32</diskKsmps><diskChannels>2</diskChannels>
    <diskUseZeroDbFS>true</diskUseZeroDbFS><diskZeroDbFS>1</diskZeroDbFS>
  </projectProperties>
  <score>
    <timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="120"/></tempoMap></timeContext>
    <trackLayerGroup name="Audio" uniqueId="audio"><tracks><track name="Track" uniqueId="track">
      <audioClip><name>Take</name><audioFile>test.wav</audioFile><numChannels>2</numChannels><audioDuration>1</audioDuration>
        <fileStart>0.25</fileStart><startTime>2</startTime>
        <subjectiveDuration type="SECONDS"><totalSeconds>0.5</totalSeconds></subjectiveDuration>
        <audioTiming version="1" mode="original" endSeconds="0.75"/>
        <fadeIn>0.05</fadeIn><fadeOut>0.05</fadeOut><looping>false</looping>
      </audioClip>
    </track></tracks></trackLayerGroup>
  </score>
</blueData>"#;

fn calibrated(xml: &str, mode: AudioClipSpeedMode) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "stretch.blue", "render");
    assert!(report.ok, "{report:?}");
    let key = doc.keyed_score_timeline()[0].layers[0].clips[0]
        .key
        .to_opaque_id();
    for edit in [
        AudioClipEdit::FitToBeats { beats: 4. },
        AudioClipEdit::SetSpeedMode { mode },
    ] {
        doc.submit(ProjectOperation::AudioClip(
            doc.audio_clip_patch(key.clone(), edit),
        ))
        .unwrap();
    }
    doc
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "blue-stretch-{}-{nonce}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn source_wav(path: &Path) {
    write_source(path, 32_000, |seconds| {
        if !(0.25..0.75).contains(&seconds) {
            [1010., 1250.]
        } else if seconds < 0.5 {
            [440., 550.]
        } else {
            [660., 770.]
        }
    });
}

fn write_source(path: &Path, rate: u32, frequencies: impl Fn(f64) -> [f64; 2]) {
    write_frames(path, rate, |frame| {
        let seconds = f64::from(frame) / f64::from(rate);
        frequencies(seconds)
            .map(|frequency| ((seconds * frequency * TAU).sin() * 12_000.0).round() as i16)
    });
}

fn write_frames(path: &Path, rate: u32, sample: impl Fn(u32) -> [i16; 2]) {
    let data_bytes = rate * 4;
    let mut wave = Vec::new();
    wave.extend(b"RIFF");
    wave.extend((data_bytes + 36).to_le_bytes());
    wave.extend(b"WAVEfmt ");
    wave.extend(16_u32.to_le_bytes());
    wave.extend(1_u16.to_le_bytes()); // PCM
    wave.extend(2_u16.to_le_bytes()); // stereo
    wave.extend(rate.to_le_bytes());
    wave.extend((rate * 4).to_le_bytes());
    wave.extend(4_u16.to_le_bytes());
    wave.extend(16_u16.to_le_bytes());
    wave.extend(b"data");
    wave.extend(data_bytes.to_le_bytes());
    for frame in 0..rate {
        for channel in sample(frame) {
            wave.extend(channel.to_le_bytes());
        }
    }
    fs::write(path, wave).unwrap();
}

fn read_stereo(path: &Path) -> Vec<[i16; 2]> {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[8..12], b"WAVE");
    let mut pos = 12;
    while pos + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        if &bytes[pos..pos + 4] == b"data" {
            return bytes[pos + 8..pos + 8 + size]
                .chunks_exact(4)
                .map(|frame| {
                    [
                        i16::from_le_bytes([frame[0], frame[1]]),
                        i16::from_le_bytes([frame[2], frame[3]]),
                    ]
                })
                .collect();
        }
        pos += 8 + size + size % 2;
    }
    panic!("missing PCM data");
}

fn frequency(samples: &[[i16; 2]], rate: f64, from: f64, to: f64, channel: usize) -> f64 {
    let window = &samples[(rate * from) as usize..(rate * to) as usize];
    assert!(window.iter().any(|sample| sample[channel].abs() > 2000));
    window
        .windows(2)
        .filter(|pair| pair[0][channel] < 0 && pair[1][channel] >= 0)
        .count() as f64
        / (to - from)
}

fn render(dir: &Path, doc: &ProjectDocument, disk: bool, options: &Options) -> Vec<[i16; 2]> {
    let engine = env::var_os("BLUE_ENGINE_PATH").expect("Supply BLUE_ENGINE_PATH");
    let input = dir.join("render.csd");
    let output = dir.join("render.wav");
    fs::write(&input, compile(doc, disk, options).unwrap()).unwrap();
    let result = Command::new(engine)
        .current_dir(dir)
        .args(["--run-csound", "--", "-W", "-s", "-o"])
        .arg(&output)
        .arg(&input)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    read_stereo(&output)
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH and Csound"]
fn sync_preserves_native_stereo_attack_without_wrap_or_retrigger() {
    let dir = Scratch::new();
    let options = Options {
        audio_root: Some(dir.0.clone()),
        ..Default::default()
    };
    let xml = XML.replace("44100", "48000").replace("0.05", "0");
    let path = dir.0.join("test.wav");
    for rate in [32_000, 48_000, 96_000] {
        // A hard left attack and a negative right impulse two ms later.
        write_frames(&path, rate, |n| {
            if n == rate / 4 {
                [16384, 0]
            } else if n == rate / 4 + rate / 500 {
                [0, -8192]
            } else {
                [0, 0]
            }
        });
        let samples = render(
            &dir.0,
            &calibrated(&xml, AudioClipSpeedMode::Sync),
            true,
            &options,
        );
        assert_eq!(samples[48_000], [16384, 0], "{rate}");
        assert_eq!(samples[48_096], [0, -8192], "{rate}");
        assert!(samples[96_000..].iter().all(|s| *s == [0, 0]));
    }

    // Enter two ms into the pass, at the right impulse. No new left attack.
    let partial = xml.replace(
        "<score>",
        "<renderStartTime>2.004</renderStartTime><renderEndTime>6</renderEndTime><score>",
    );
    let samples = render(
        &dir.0,
        &calibrated(&partial, AudioClipSpeedMode::Sync),
        false,
        &options,
    );
    assert_eq!(samples[0], [0, -8192]);
    // On a 10 ms excerpt the dry attack must end well before 3 ms.
    // A right impulse at 2 ms is already in the crossfade.
    let short = xml.replace("0.75", "0.26").replace(">0.5<", ">0.01<");
    let samples = render(
        &dir.0,
        &calibrated(&short, AudioClipSpeedMode::Sync),
        true,
        &options,
    );
    assert_eq!(samples[48_000], [16384, 0]);
    assert!(
        (-7000..-100).contains(&samples[48_096][1]),
        "{}",
        samples[48_096][1]
    );
    let faded = XML.replace("44100", "48000");
    let samples = render(
        &dir.0,
        &calibrated(&faded, AudioClipSpeedMode::Sync),
        true,
        &options,
    );
    assert_eq!(samples[48_000], [0, 0]);
    assert!((i32::from(samples[48_096][1]) + 328).abs() <= 1);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH and Csound"]
fn sync_does_not_wrap_the_tail_and_repitch_keeps_the_last_frame() {
    let dir = Scratch::new();
    let options = Options {
        audio_root: Some(dir.0.clone()),
        ..Default::default()
    };
    let xml = XML.replace("44100", "48000").replace("0.05", "0");
    write_frames(&dir.0.join("test.wav"), 48_000, |n| {
        if n == 35_999 { [16384, -8192] } else { [0, 0] }
    });
    let sync = render(
        &dir.0,
        &calibrated(&xml, AudioClipSpeedMode::Sync),
        true,
        &options,
    );
    assert!(sync[..96_000].iter().all(|s| *s == [0, 0]));
    assert!(sync[140_000..].iter().any(|s| s[0] > 4096 && s[1] < -2048));
    let repitch = render(
        &dir.0,
        &calibrated(&xml, AudioClipSpeedMode::Repitch),
        true,
        &options,
    );
    // The fractional last cursor can land one signed 16-bit step below full gain.
    for (actual, expected) in repitch[143_999].into_iter().zip([16384, -8192]) {
        assert!(actual.abs_diff(expected) <= 1);
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH and Csound"]
fn score_stretch_renders_the_source_pass_and_pitch_at_full_and_partial_entry() {
    let dir = Scratch::new();
    source_wav(&dir.0.join("test.wav"));
    let options = Options {
        audio_root: Some(dir.0.clone()),
        ..Default::default()
    };
    for (mode, ratio) in [
        (AudioClipSpeedMode::Sync, 1.),
        (AudioClipSpeedMode::Repitch, 0.25),
    ] {
        let doc = calibrated(XML, mode);
        let samples = render(&dir.0, &doc, true, &options);
        assert!((samples.len() as i64 - 3 * 44_100).abs() <= 64);
        assert!(samples[..44_000].iter().all(|frame| *frame == [0, 0]));
        for (channel, first, second) in [(0, 440., 660.), (1, 550., 770.)] {
            let measured_first = frequency(&samples, 44_100., 1.25, 1.75, channel);
            let measured_second = frequency(&samples, 44_100., 2.25, 2.75, channel);
            assert!(
                (measured_first - first * ratio).abs() <= 6.,
                "{mode:?} first {channel}: {measured_first}"
            );
            assert!(
                (measured_second - second * ratio).abs() <= 6.,
                "{mode:?} second {channel}: {measured_second}"
            );
        }

        let partial = XML.replace(
            "<score>",
            "<renderStartTime>4</renderStartTime><renderEndTime>6</renderEndTime><score>",
        );
        let doc = calibrated(&partial, mode);
        let partial = render(&dir.0, &doc, false, &options);
        let measured = frequency(&partial, 44_100., 0.2, 0.8, 0);
        assert!(
            (measured - 660. * ratio).abs() <= 6.,
            "{mode:?} partial: {measured}"
        );
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH and Csound"]
fn sync_uses_silence_at_both_trimmed_analysis_edges() {
    let dir = Scratch::new();
    write_source(&dir.0.join("test.wav"), 32_000, |seconds| {
        if !(0.25..0.75).contains(&seconds) {
            [1010., 1250.]
        } else if seconds < 0.25 + 0.08 {
            [440., 550.]
        } else {
            [0., 0.]
        }
    });
    let options = Options {
        audio_root: Some(dir.0.clone()),
        ..Default::default()
    };
    let doc = calibrated(XML, AudioClipSpeedMode::Sync);
    let samples = render(&dir.0, &doc, true, &options);
    let attack = frequency(&samples, 44_100., 1.12, 1.24, 0);
    assert!((attack - 440.).abs() <= 10., "attack: {attack}");
    assert!(
        samples[2 * 44_100..].iter().all(|frame| *frame == [0, 0]),
        "The quiet end of the selected source contains unrelated audio"
    );

    // Change the audio outside the selected source span on both sides.
    // The entire rendered excerpt, including its leading edge, must agree.
    write_source(&dir.0.join("test.wav"), 32_000, |seconds| {
        if (0.25..0.25 + 0.08).contains(&seconds) {
            [440., 550.]
        } else {
            [0., 0.]
        }
    });
    assert_eq!(render(&dir.0, &doc, true, &options), samples);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH and Csound"]
fn sync_preserves_mixed_rate_pitch_with_multiple_hops_per_project_block() {
    let dir = Scratch::new();
    write_source(&dir.0.join("test.wav"), 44_100, |_| [440., 550.]);
    let options = Options {
        audio_root: Some(dir.0.clone()),
        ..Default::default()
    };
    for (block, mixer) in [
        ("512", ""),
        ("1000", ""),
        ("1024", "<mixer><enabled>true</enabled></mixer>"),
    ] {
        let xml = XML
            .replace("<score>", &format!("{mixer}<score>"))
            .replace("44100", "32000")
            .replace(
                "<diskKsmps>32</diskKsmps>",
                &format!("<diskKsmps>{block}</diskKsmps>"),
            );
        let doc = calibrated(&xml, AudioClipSpeedMode::Sync);
        let samples = render(&dir.0, &doc, true, &options);
        for (channel, expected) in [(0, 440.), (1, 550.)] {
            let actual = frequency(&samples, 32_000., 1.4, 2.4, channel);
            assert!((actual - expected).abs() <= 5., "ksmps {block}: {actual}");
        }
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH and Csound"]
fn sync_does_not_replace_or_free_an_authored_timed_table() {
    let dir = Scratch::new();
    source_wav(&dir.0.join("test.wav"));
    let options = Options {
        audio_root: Some(dir.0.clone()),
        ..Default::default()
    };
    let xml = XML.replace(
        "<score>",
        r#"<tables>f101 3 1024 10 1
f/*comment*/1 3 1024 10 1</tables>
        <globalOrcSco><globalSco>i1 0 0.2 1
i1 6.2 0.6 0</globalSco></globalOrcSco>
        <arrangement>
          <instrumentAssignment arrangementId="1" isEnabled="true">
            <instrument type="blue.orchestra.GenericInstrument" enabled="true">
              <instrumentText>if p4 == 1 then
iLocal ftgen 2, 0, 1024, 10, 1
else
aLeft poscil 0.3, 440, 101
aRight poscil 0.15, 550, 1
aLocal poscil 0.15, 550, 2
outs aLeft, aRight + aLocal
endif</instrumentText>
            </instrument>
          </instrumentAssignment>
        </arrangement><score>"#,
    );
    let doc = calibrated(&xml, AudioClipSpeedMode::Sync);
    let samples = render(&dir.0, &doc, true, &options);
    for (channel, expected) in [(0, 440.), (1, 550.)] {
        let actual = frequency(&samples, 44_100., 3.12, 3.37, channel);
        assert!((actual - expected).abs() <= 5., "table tone: {actual}");
    }
}

#[test]
fn sync_table_budget_includes_rate_adjusted_silence() {
    let dir = Scratch::new();
    source_wav(&dir.0.join("test.wav"));
    let options = Options {
        audio_root: Some(dir.0.clone()),
        ..Default::default()
    };
    let xml = XML.replace("<diskSampleRate>44100", "<diskSampleRate>1");
    let doc = calibrated(&xml, AudioClipSpeedMode::Sync);
    assert!(
        compile(&doc, true, &options)
            .unwrap_err()
            .contains("table budget")
    );
    let doc = calibrated(&xml, AudioClipSpeedMode::Repitch);
    assert!(compile(&doc, true, &options).is_ok());
}

#[test]
fn stretch_rejects_score_table_numbers_it_cannot_reserve() {
    let dir = Scratch::new();
    source_wav(&dir.0.join("test.wav"));
    let options = Options {
        audio_root: Some(dir.0.clone()),
        ..Default::default()
    };
    for tables in [
        "<tables>f[1 + 1] 3 1024 10 1</tables>",
        "<globalOrcSco><globalSco>f1e0 3 1024 10 1</globalSco></globalOrcSco>",
    ] {
        let xml = XML.replace("<score>", &format!("{tables}<score>"));
        let doc = calibrated(&xml, AudioClipSpeedMode::Sync);
        assert!(
            compile(&doc, true, &options)
                .unwrap_err()
                .contains("explicit integer Score table numbers")
        );
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH and Csound"]
fn dynamic_table_occupancy_rejects_stretch_before_replacement() {
    let dir = Scratch::new();
    source_wav(&dir.0.join("test.wav"));
    let options = Options {
        audio_root: Some(dir.0.clone()),
        ..Default::default()
    };
    let xml = XML.replace("<score>", "<globalOrcSco><globalOrc>giFirst = 1\ngiWave ftgen giFirst, 0, 1024, 10, 1</globalOrc></globalOrcSco><score>");
    let doc = calibrated(&xml, AudioClipSpeedMode::Sync);
    let csd = compile(&doc, true, &options).unwrap();
    fs::write(dir.0.join("occupied.csd"), csd).unwrap();
    let output = Command::new(env::var_os("BLUE_ENGINE_PATH").unwrap())
        .current_dir(&dir.0)
        .args(["--run-csound", "--", "-n", "occupied.csd"])
        .output()
        .unwrap();
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(log.contains("AudioClip table 1 already in use."), "{log}");
    assert!(!output.status.success(), "{log}");
}

#[test]
fn reserved_global_tables_include_typed_calls_and_inline_comments() {
    let dir = Scratch::new();
    source_wav(&dir.0.join("test.wav"));
    let options = Options {
        audio_root: Some(dir.0.clone()),
        ..Default::default()
    };
    let xml = XML.replace("<score>", "<globalOrcSco><globalOrc>giFirst = ftgen:i(1, 0, 1024, 10, 1)\ngiWave ftgen /*sine*/ 2, 0, 1024, 10, 1</globalOrc></globalOrcSco><score>");
    let doc = calibrated(&xml, AudioClipSpeedMode::Sync);
    let csd = compile(&doc, true, &options).unwrap();
    assert!(csd.contains("iClipTable1 ftgen 3,"), "{csd}");
}

#[test]
fn unsupported_stretch_clock_and_missing_grant_are_recoverable() {
    let dir = Scratch::new();
    source_wav(&dir.0.join("test.wav"));
    let options = Options {
        audio_root: Some(dir.0.clone()),
        ..Default::default()
    };
    let doc = calibrated(XML, AudioClipSpeedMode::Sync);
    assert!(
        compile(&doc, false, &Options::default())
            .unwrap_err()
            .contains("Audio access disabled")
    );
    let competing = XML.replace("<score>", "<tables>t 0 30</tables><score>");
    let doc = calibrated(&competing, AudioClipSpeedMode::Sync);
    assert!(
        compile(&doc, false, &options)
            .unwrap_err()
            .contains("project tempo map")
    );
    let changing = XML.replace(
        "</tempoMap>",
        "<tempoPoint beat=\"3\" tempo=\"99\"/></tempoMap>",
    );
    let doc = calibrated(&changing, AudioClipSpeedMode::Sync);
    assert!(
        compile(&doc, false, &options)
            .unwrap_err()
            .contains("constant project tempo")
    );
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH and Csound"]
fn cross_track_clip_renders_excerpt_fades_and_destination_gain() {
    let dir = Scratch::new();
    source_wav(&dir.0.join("test.wav"));
    let options = Options {
        audio_root: Some(dir.0.clone()),
        ..Default::default()
    };
    let xml = XML
        .replace(
            "<score>",
            r#"<mixer panningEnabled="false">
               <enabled>true</enabled>
               <channelListGroups><channelList association="audio" listName="Audio">
                 <channel association="track"><name>Track</name><outChannel>Master</outChannel><level>0</level>
                   <effectsChain bin="pre"/><effectsChain bin="post"/>
                 </channel>
                 <channel association="quiet"><name>Quiet</name><outChannel>Master</outChannel><level>-6</level>
                   <effectsChain bin="pre"/><effectsChain bin="post"/>
                 </channel>
               </channelList></channelListGroups>
               <channel><name>Master</name><outChannel>Master</outChannel><level>0</level>
                 <effectsChain bin="pre"/><effectsChain bin="post"/>
               </channel>
             </mixer>
             <renderStartTime>0</renderStartTime><renderEndTime>6</renderEndTime>
             <score trackLayerMuteSoloMode="audio">"#,
        )
        .replace("</tracks>", r#"<track name="Quiet" uniqueId="quiet"/></tracks>"#);
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "routes.blue", "cross-track-render");
    assert!(report.ok, "{report:?}");

    let before = render(&dir.0, &doc, true, &options);
    let group = doc.keyed_score_timeline().remove(0);
    let target = group.layers[0].clips[0].key.to_opaque_id();
    let layer = group.layers[1].key.to_opaque_id();
    let movement = AudioClipEdit::MoveToTrack {
        layer,
        start_beat: 4.,
    };
    assert!(
        doc.submit(ProjectOperation::AudioClip(
            doc.audio_clip_patch(target, movement)
        ))
        .unwrap()
        .is_some()
    );
    let moved = render(&dir.0, &doc, true, &options);

    const RATE: f64 = 44_100.;
    let window = |from: f64, to: f64| (RATE * from) as usize..(RATE * to) as usize;
    let rms = |samples: &[[i16; 2]], from, to, channel: usize| {
        let frames = &samples[window(from, to)];
        (frames
            .iter()
            .map(|frame| f64::from(frame[channel]).powi(2))
            .sum::<f64>()
            / frames.len() as f64)
            .sqrt()
    };

    for (samples, start) in [(&before, 1.), (&moved, 2.)] {
        for (channel, first, second) in [(0, 440., 660.), (1, 550., 770.)] {
            let middle = rms(samples, start + 0.10, start + 0.20, channel);
            let fade_in = rms(samples, start + 0.006, start + 0.016, channel) / middle;
            let fade_out = rms(samples, start + 0.484, start + 0.494, channel) / middle;
            assert!((0.08..0.40).contains(&fade_in), "fade in: {fade_in}");
            assert!((0.08..0.40).contains(&fade_out), "fade out: {fade_out}");
            let beginning = frequency(samples, RATE, start + 0.10, start + 0.20, channel);
            let ending = frequency(samples, RATE, start + 0.30, start + 0.40, channel);
            assert!((beginning - first).abs() <= 11., "{start}: {beginning}");
            assert!((ending - second).abs() <= 11., "{start}: {ending}");
        }
    }

    for channel in [0, 1] {
        let routed_gain = rms(&moved, 2.10, 2.20, channel) / rms(&before, 1.10, 1.20, channel);
        assert!(
            (routed_gain - 10_f64.powf(-6. / 20.)).abs() < 0.02,
            "channel {channel}: {routed_gain}"
        );
    }
    // The replacement row starts later, and both passes stop reading even
    // though the fixture's recording continues beyond the excerpt's end.
    for (samples, from, to) in [
        (&before, 1.55, 1.75),
        (&moved, 1.00, 1.90),
        (&moved, 2.55, 2.75),
    ] {
        assert!(
            samples[window(from, to)]
                .iter()
                .all(|frame| *frame == [0, 0])
        );
    }
}
