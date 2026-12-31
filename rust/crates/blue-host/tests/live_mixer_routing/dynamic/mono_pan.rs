//! Ordinary Track playback. Distinguish the processor fade from the two
//! changes of pan law and the resulting per-lane Master corrections.
use super::*;
use blue_host::Options;
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_8};

const SCORE: &str = include_str!("../../../../../fixtures/scheduled-track-media.blue");
const SR: usize = 48_000;
const FADE: usize = SR / 100;
const BLOCK: usize = 64;

fn mono_track() -> ProjectDocument {
    let xml = SCORE
        .replace(
            "<mixer>",
            r#"<mixer panningEnabled="true" panLawDb="-3" panOffCenterBoost="false">"#,
        )
        .replace("<enabled>false</enabled>", "<enabled>true</enabled>")
        .replace("<level>0</level>", "<level>0</level><pan>0.25</pan>")
        .replace(
            "<numChannels>2</numChannels>",
            "<numChannels>1</numChannels>",
        )
        .replace("<fileStart>0.125</fileStart>", "<fileStart>0</fileStart>")
        .replace("<startTime>1</startTime>", "<startTime>0</startTime>")
        .replace("<duration>0.75</duration>", "<duration>5</duration>")
        .replace(
            "<renderStartTime>1.25</renderStartTime>",
            "<renderStartTime>0</renderStartTime>",
        )
        .replace(
            "<renderEndTime>1.625</renderEndTime>",
            "<renderEndTime>5</renderEndTime>",
        );
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(&xml, "pan.blue", "mono-pan");
    assert!(loaded.ok, "{loaded:?}");
    doc
}

// A nonzero, changing test signal exposes a silent block or restarted reader.
fn input(frame: usize) -> i16 {
    8192 + ((frame * 73 + frame / 113) % 4711) as i16
}

fn recording() -> Vec<u8> {
    let frames = 5 * SR;
    let size = (2 * frames) as u32;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    bytes.extend((SR as u32).to_le_bytes());
    bytes.extend((SR as u32 * 2).to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data");
    bytes.extend(size.to_le_bytes());
    for frame in 0..frames {
        bytes.extend(input(frame).to_le_bytes());
    }
    bytes
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn mono_track_switches_pan_on_insert_and_after_the_final_retirement_block() {
    check_tap(MixerTap::Pre);
    check_tap(MixerTap::Post);
}

fn check_tap(tap: MixerTap) {
    let (dir, config) = two_tap_config();
    let capture = config.capture_path.clone().unwrap();
    let root = dir.0.join("authorized audio");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("source.wav"), recording()).unwrap();
    let options = Options {
        audio_root: Some(root.canonicalize().unwrap()),
        ..Options::default()
    };
    let mut doc = mono_track();
    let [track, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let plan = blue_host::compile_playback_observed(&doc, &options, CsdOptions::default())
        .0
        .unwrap();
    let startup = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id.unwrap();
    master_windows(&mut run, 0);

    let mut publish = |doc: &ProjectDocument, revision| {
        let before = run.state().unwrap().sample_frames;
        let receipt = run
            .publish_current_routing_and_effect(
                doc.live_mixer_routing_update(&startup).unwrap(),
                Arc::new(AtomicU32::new(doc.revision())),
            )
            .unwrap()
            .unwrap();
        assert_eq!(receipt.revision, doc.revision());
        assert_eq!(receipt.audible_revision, revision);
        assert!(!receipt.retained_rack);
        assert!(receipt.sample_frame >= before);
        assert_eq!(receipt.sample_frame % QUANTUM, 0);
        master_windows(&mut run, receipt.sample_frame);
        receipt.sample_frame as usize
    };
    let inserted = edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: track.id,
            tap,
            edits: vec![EffectEdit::Definition {
                name: "Half".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.5".into(),
                comments: String::new(),
            }],
        },
    );
    let start = publish(&doc, 1);
    doc.replay(&inserted.inverse).unwrap();
    let end = publish(&doc, 2);
    assert_eq!(run.state().unwrap().pass_id, Some(pass));
    run.stop().unwrap();

    let pcm = fs::read(capture).unwrap();
    assert_eq!(&pcm[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(pcm[8..12].try_into().unwrap()),
        SR as u32
    );
    assert_eq!(u32::from_le_bytes(pcm[12..16].try_into().unwrap()), 2);
    assert!(start > FADE && end > start + FADE);
    check_pan(&pcm, start, end);
}

fn check_pan(pcm: &[u8], start: usize, end: usize) {
    // The retired processor is still stereo for the whole block containing
    // sample 479, even though the last 32 frames of that block are fully dry.
    let mono_again = end + FADE.div_ceil(BLOCK) * BLOCK;
    let blend = |elapsed: usize| (elapsed as f64 / (FADE - 1) as f64).min(1.);
    let mono = [FRAC_PI_8.cos(), FRAC_PI_8.sin()];
    let stereo = [FRAC_1_SQRT_2, 0.5 * FRAC_1_SQRT_2];
    for lane in 0..2 {
        let mut previous = 0.;
        let mut correction = 0.;
        for frame in start - FADE..mono_again + 2 * FADE {
            let source = f64::from(input(frame)) / 32768.;
            let mut expected = if (start..mono_again).contains(&frame) {
                let wet = if frame < end {
                    blend(frame - start)
                } else {
                    1. - blend(frame - end)
                };
                source * stereo[lane] * (1. - 0.5 * wet)
            } else {
                source * mono[lane]
            };
            // Master offsets the first frame of each layout change to match
            // the previous output, then decays that difference over 10 ms.
            if frame >= start {
                let boundary = if frame < mono_again {
                    start
                } else {
                    mono_again
                };
                if frame == boundary {
                    correction = previous - expected;
                }
                expected += correction * (1. - blend(frame - boundary));
            }
            previous = expected;
            let actual = sample(pcm, frame, lane);
            assert!(
                (expected - actual).abs() < 1e-6,
                "lane {lane} frame {frame} at {start}/{end}/{mono_again}: {actual} vs {expected}"
            );
        }
    }
}
