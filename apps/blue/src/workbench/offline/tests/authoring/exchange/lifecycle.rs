//! Opt-in Phase 215b measurement. The native server streams paced null
//! blocks during playback and closes the file on stop. We read it after
//! observing the generation fence. Only the sample clock locates onset.
use super::{
    STUDY, TestAppContext, capture, check, click, drive, fs, gpui, open, read, receiver_edits,
    recording, test_support,
};
use std::time::{Duration, Instant};

// Phase 211b's first PianoRoll note starts at beat 0.5 (120 BPM). Apply
// the PCM16 threshold to unquantized, normalized stereo master samples.
fn first_note(bytes: &[u8], observed_seconds: f64) -> (usize, usize) {
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(&bytes[8..12], &48_000_u32.to_le_bytes());
    assert_eq!(&bytes[12..16], &2_u32.to_le_bytes());
    let (frames, tail) = bytes[16..].as_chunks::<16>();
    assert!(tail.is_empty());
    // This non-looping Score starts at zero. Player::elapsed reports the
    // engine's completed sample frames divided by sample rate. Capture starts
    // on the same first block. Allow up to one block at the boundary.
    let observed_frames = (observed_seconds * 48_000.).round();
    assert!(
        (frames.len() + 64) as f64 >= observed_frames,
        "capture shorter than observed progress: {} frames vs {observed_frames}",
        frames.len()
    );
    let mut onset = None;
    let mut crossings = 0;
    let mut previous = 0.;
    let mut peak = 0_f64;
    for (index, frame) in frames.iter().enumerate() {
        let [left, right] = frame.as_chunks::<8>().0 else {
            unreachable!()
        };
        let sample = f64::from_le_bytes(*left);
        assert!(
            sample.is_finite() && f64::from_le_bytes(*right).is_finite(),
            "nonfinite stereo sample at frame {index}"
        );
        if index < 24_000 - 64 {
            assert_eq!(left, right, "unequal first note at frame {index}");
        }
        if sample.abs() > 50. / 32768. {
            onset.get_or_insert(index);
        }
        if (12_480..16_320).contains(&index) {
            crossings += usize::from(previous < 0. && sample >= 0.);
            peak = peak.max(sample.abs());
        }
        previous = sample;
    }
    let onset = onset.expect("silent master");
    assert!(onset.abs_diff(12_000) <= 65, "first onset at {onset}");
    assert!(frames.len() >= 16_320, "incomplete first note observation");
    assert!((34..=36).contains(&crossings), "{crossings} crossings");
    assert!((peak - 0.06).abs() < 0.005, "first note peak {peak}");
    (onset, frames.len())
}

// A single 440 Hz tone with a silent lead-in and tail. No engine or clock.
fn synthetic_capture() -> Vec<u8> {
    let mut bytes = b"BLUEMAST".to_vec();
    bytes.extend(48_000_u32.to_le_bytes());
    bytes.extend(2_u32.to_le_bytes());
    for frame in 0..28_800 {
        let sample = if (12_000..24_000).contains(&frame) {
            let phase = f64::from(frame - 12_000) * std::f64::consts::TAU * 440. / 48_000.;
            0.06 * phase.sin()
        } else {
            0.
        };
        bytes.extend(sample.to_le_bytes());
        bytes.extend(sample.to_le_bytes());
    }
    bytes
}

#[test]
fn exchange_capture_checks_onset_and_allows_one_block_of_progress() {
    let bytes = synthetic_capture();
    assert_eq!(first_note(&bytes, 0.6), (12_001, 28_800));
    assert_eq!(
        first_note(&bytes[..bytes.len() - 64 * 16], 0.6),
        (12_001, 28_736)
    );
}

#[test]
#[should_panic(expected = "capture shorter than observed progress")]
fn exchange_capture_rejects_truncation_after_the_note() {
    let bytes = synthetic_capture();
    first_note(&bytes[..bytes.len() - 65 * 16], 0.6);
}

#[test]
#[should_panic(expected = "nonfinite stereo sample")]
fn exchange_capture_rejects_corruption_in_the_right_tail() {
    let mut bytes = synthetic_capture();
    let last = bytes.len() - 8;
    bytes[last..].copy_from_slice(&f64::NAN.to_le_bytes());
    first_note(&bytes, 0.6);
}

#[gpui::test]
#[ignore = "opt-in desktop timing with BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null only"]
fn desktop_exchange_stop_and_replay(cx: &mut TestAppContext) {
    test_support::init(cx);
    let temp = tempfile::tempdir().unwrap();
    cx.update(|cx| crate::recents::install_at(temp.path().join("recent.json"), cx));
    recording(&temp.path().join("source.wav"));
    let path = temp.path().join("study.blue");
    fs::write(&path, STUDY).unwrap();
    let (mut view, shell, project) = open(cx, &path);
    receiver_edits(&mut view, &shell);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = fs::read_to_string(&path).unwrap();
    read(&mut view, &project, |doc| {
        check(doc, true);
        assert_eq!(doc.project().unwrap().save_xml(), saved);
    });

    let origin = Instant::now();
    for pair in 0..23 {
        let phase = if pair < 3 { "warmup" } else { "measured" };
        for pass in ["play", "replay"] {
            eprintln!("exchange-start,{phase},{pair},{pass}");
            let pcm = temp.path().join(format!("{pair}-{pass}.pcm"));
            let player = capture(&shell, &mut view, &pcm);
            let play = Instant::now();
            click(&mut view, "blue-play");
            let observed = loop {
                let elapsed = cx.read(|cx| {
                    let p = player.read(cx);
                    assert!(p.active(), "{}: {}", p.status(), p.messages());
                    p.elapsed()
                });
                if let Some(seconds) = elapsed.filter(|s| *s >= 0.60) {
                    break seconds;
                }
                assert!(play.elapsed() < Duration::from_secs(15), "no progress");
                drive(&mut view);
            };
            let generation = cx.read(|cx| player.read(cx).generation.clone());
            assert!(matches!(
                generation.try_lock(),
                Err(std::sync::TryLockError::WouldBlock)
            ));
            // Include the simulated click and GPUI frame drain. Acquiring the
            // generation mutex observes availability for the next Play. It
            // cannot prove worker thread exit or successful server shutdown.
            let stop = Instant::now();
            click(&mut view, "blue-stop");
            while generation.try_lock().is_err() {
                assert!(!generation.is_poisoned());
                assert!(
                    stop.elapsed() < Duration::from_secs(15),
                    "generation fence remained busy"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            let fence = Instant::now();
            cx.read(|cx| {
                let p = player.read(cx);
                assert_eq!(p.status(), "Stopped");
                assert!(!p.active());
            });
            let (onset, frames) = first_note(&fs::read(&pcm).unwrap(), observed);
            let [play_us, stop_us, fence_us] =
                [play, stop, fence].map(|t| t.duration_since(origin).as_micros());
            let stop_to_fence_us = fence_us - stop_us;
            eprintln!(
                "exchange-ok,{phase},{pair},{pass},{play_us},{stop_us},{fence_us},{stop_to_fence_us},{observed},{onset},{frames}"
            );
        }
    }
    assert_eq!(fs::read_to_string(path).unwrap(), saved);
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
}
