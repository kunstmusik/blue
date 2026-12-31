use super::*;
use blue_host::{Options, prepare_mixer_sample};

const XML: &str = include_str!("../../../../../fixtures/live-mixer-sample.blue");
const CLOCK: u32 = 48_000;

fn recording(high: i16) -> Vec<u8> {
    // One block of mono PCM16. Change halfway through every loop to catch a
    // reader holding the first value instead of playing the staged bytes.
    let mut bytes = b"RIFF\xa4\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    bytes.extend(CLOCK.to_le_bytes());
    bytes.extend((CLOCK * 2).to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data\x80\0\0\0");
    for frame in 0..64 {
        let value = if frame < 32 { high } else { high / 2 };
        bytes.extend(value.to_le_bytes());
    }
    bytes
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn private_sample_refusal_then_correction_keeps_the_same_held_score() {
    let mut doc = ProjectDocument::default();
    let xml = XML.replace("i1 0 0.5", "i1 0 5");
    assert!(doc.load_xml(&xml, "sample.blue", "reader").ok);
    let target = doc.mixer_snapshot().channels.pop().unwrap().pre[0]
        .id
        .clone();
    let removed = edit(&mut doc, MixerEdit::RemoveEntry { target });
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let (dir, config) = two_tap_config();
    let capture = config.capture_path.clone().unwrap();
    let root = dir.0.join("authorized takes");
    fs::create_dir(&root).unwrap();
    let options = Options {
        audio_root: Some(root.canonicalize().unwrap()),
        ..Options::default()
    };
    let path = root.join("present.wav");
    let prepare = |name| Arc::new(prepare_mixer_sample(name, &options, CLOCK).unwrap());
    fs::write(&path, recording(-8192)).unwrap();
    let stale = prepare("present.wav");
    fs::write(&path, recording(8192)).unwrap();
    fs::write(root.join("other.wav"), recording(8192)).unwrap();

    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id.unwrap();
    let first = master_windows(&mut run, 0);
    let first_attempt = doc.replay(&removed.inverse).unwrap();
    assert!(matches!(
        run.publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        ),
        Err(DeliveryError::InvalidInput(_))
    ));
    let mut restore = doc.replay(&first_attempt.inverse).unwrap().inverse;
    for rejected in [prepare("other.wav"), stale] {
        let inserted = doc.replay(&restore).unwrap();
        assert!(matches!(
            run.publish_current_routing_with_sample(
                doc.live_mixer_routing_update(&startup).unwrap(),
                rejected,
                Arc::new(AtomicU32::new(doc.revision())),
            ),
            Err(DeliveryError::InvalidInput(_))
        ));
        let refused = run.state().unwrap().sample_frames;
        master_windows(&mut run, refused);
        restore = doc.replay(&inserted.inverse).unwrap().inverse;
    }
    let corrected = doc.replay(&restore).unwrap();
    let before = run.state().unwrap().sample_frames;
    let installed = run
        .publish_current_routing_with_sample(
            doc.live_mixer_routing_update(&startup).unwrap(),
            prepare("present.wav"),
            Arc::new(AtomicU32::new(doc.revision())),
        )
        .unwrap()
        .unwrap();
    assert_eq!(installed.revision, doc.revision());
    assert_eq!(installed.audible_revision, 1);
    assert!(!installed.retained_rack);
    fs::remove_file(&path).unwrap();
    master_windows(&mut run, installed.sample_frame);

    doc.replay(&corrected.inverse).unwrap();
    let retired = run
        .publish_current_routing_and_effect(
            doc.live_mixer_routing_update(&startup).unwrap(),
            Arc::new(AtomicU32::new(doc.revision())),
        )
        .unwrap()
        .unwrap();
    assert_eq!(retired.revision, doc.revision());
    assert_eq!(retired.audible_revision, 2);
    assert!(!retired.retained_rack);
    master_windows(&mut run, retired.sample_frame);
    assert_eq!(run.state().unwrap().pass_id, Some(pass));
    run.stop().unwrap();

    let pcm = fs::read(capture).unwrap();
    let start = installed.sample_frame as usize;
    let end = retired.sample_frame as usize;
    assert_eq!(start % 64, 0);
    assert_eq!(end % 64, 0);
    assert!(start >= before as usize && end > start + 1024);
    // At 48 kHz the untouched 440 Hz voice repeats every 1,200 frames.
    // Check both lanes through the two 10 ms fades and every settled loop.
    assert!((first..first + 1200).any(|n| sample(&pcm, n, 1).abs() > 0.15));
    for n in first..end + 1024 {
        let dry = sample(&pcm, first + (n - first) % 1200, 1);
        let weight = if n < start {
            0.
        } else if n < end {
            ((n - start) as f64 / 479.).min(1.)
        } else {
            1. - ((n - end) as f64 / 479.).min(1.)
        };
        let mono = if n % 64 < 32 { 0.25 } else { 0.125 };
        let left = dry + weight * (0.8 * dry + 0.1 * mono - dry);
        for (lane, expected) in [left, dry].into_iter().enumerate() {
            let actual = sample(&pcm, n, lane);
            assert!(
                (actual - expected).abs() < 1e-5,
                "frame {n} lane {lane} at {start}/{end}: {actual} vs {expected}"
            );
        }
    }
}
