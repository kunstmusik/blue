//! Opt-in Phase 215b measurement. The native server streams paced null
//! blocks during playback and closes the file on stop. We read it after
//! observing the generation fence. Only the sample clock locates onset.
use super::{
    TestAppContext, Workers, cancel_before_publication, capture, click, directory_entries, drive,
    fs, gpui, render, saved_study, verify_audio, wait_for_render_worker, wait_until,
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
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("study.blue");
    let (mut view, shell, project, saved) = saved_study(cx, temp.path());

    let origin = Instant::now();
    for pair in 0..23 {
        let phase = if pair < 3 { "warmup" } else { "measured" };
        for pass in ["play", "replay"] {
            eprintln!("exchange-start,{phase},{pair},{pass}");
            let mut attempt = Attempt {
                phase,
                pair,
                pass,
                stage: "capture",
            };
            let pcm = temp.path().join(format!("{pair}-{pass}.pcm"));
            let player = capture(&shell, &mut view, &pcm);
            attempt.stage = "startup";
            let mut prepared = None;
            let mut progress = None;
            let play = Instant::now();
            click(&mut view, "blue-play");
            let observed = loop {
                let elapsed = cx.read(|cx| {
                    let p = player.read(cx);
                    assert!(p.active(), "{}: {}", p.status(), p.messages());
                    // These are UI observations, not engine compilation or audible onset.
                    if !p.preparing() {
                        prepared.get_or_insert_with(Instant::now);
                    }
                    if let Some(seconds) = p.elapsed().filter(|s| *s > 0.) {
                        progress.get_or_insert_with(|| (Instant::now(), seconds));
                    }
                    p.elapsed()
                });
                if let Some(seconds) = elapsed.filter(|s| *s >= 0.60) {
                    break seconds;
                }
                assert!(play.elapsed() < Duration::from_secs(15), "no progress");
                drive(&mut view);
            };
            attempt.stage = "stop";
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
            attempt.stage = "pcm";
            let (onset, frames) = first_note(&fs::read(&pcm).unwrap(), observed);
            attempt.stage = "cleanup";
            assert_eq!(fs::read_to_string(&path).unwrap(), saved);
            cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
            let (first_progress, seconds) = progress.unwrap();
            let [play_us, prepared_us, progress_us, stop_us, fence_us] =
                [play, prepared.unwrap(), first_progress, stop, fence]
                    .map(|t| t.duration_since(origin).as_micros());
            eprintln!(
                "exchange-startup,{phase},{pair},{pass},{play_us},{prepared_us},{progress_us},{seconds}"
            );
            let stop_to_fence_us = fence_us - stop_us;
            eprintln!(
                "exchange-ok,{phase},{pair},{pass},{play_us},{stop_us},{fence_us},{stop_to_fence_us},{observed},{onset},{frames}"
            );
        }
    }
}

// Emit the last attempted stage on assertion failure, then let the original
// panic fail the run. Never continue timing on an unverified Workbench.
struct Attempt {
    phase: &'static str,
    pair: usize,
    pass: &'static str,
    stage: &'static str,
}

impl Drop for Attempt {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!(
                "exchange-failed,{},{},{},{}",
                self.phase, self.pair, self.pass, self.stage
            );
        }
    }
}

#[gpui::test]
#[ignore = "opt-in desktop timing with BLUE_ENGINE_PATH and Csound 7; disposable WAV only"]
fn desktop_exchange_cancel_and_render(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("study.blue");
    let (mut view, _, project, saved) = saved_study(cx, temp.path());
    let position = cx.read(|cx| project.read(cx).history().unwrap().position());
    // Keep asynchronous recents writes outside the staging directory.
    let outputs = temp.path().join("renders");
    fs::create_dir(&outputs).unwrap();
    let origin = Instant::now();
    for pair in 0..23 {
        let phase = if pair < 3 { "warmup" } else { "measured" };
        let output = outputs.join(format!("retry-{pair}.wav"));
        let mut attempt = Attempt {
            phase,
            pair,
            pass: "disk",
            stage: "cancel",
        };
        eprintln!("exchange-start,{phase},{pair},disk");
        // Every Cancel is issued with a completed, unpublished staged WAV.
        // This measures late cancellation, not interruption of a running engine.
        let cancellation = cancel_before_publication(cx, &mut view, &output);
        attempt.stage = "retry";
        let retry = Instant::now();
        render(cx, &mut view, &output);
        wait_until(&mut view, "retry did not publish", || output.is_file());
        let published = Instant::now();
        wait_for_render_worker(cx, &mut view);
        let released = Instant::now();
        assert!(cx.read(|cx| cx.global::<Workers>().failed.is_none()));

        attempt.stage = "pcm";
        let frames = verify_audio(&fs::read(&output).unwrap());
        click(&mut view, "offline-dismiss");
        attempt.stage = "cleanup";
        fs::remove_file(&output).unwrap();
        assert!(directory_entries(&outputs).is_empty());
        assert_eq!(fs::read_to_string(&path).unwrap(), saved);
        cx.read(|cx| {
            let history = project.read(cx).history().unwrap();
            assert!(!history.dirty());
            assert!(history.position() == position);
        });

        let micros = |t: Instant| t.duration_since(origin).as_micros();
        let [command, staged, cancel, seen, cleanup] = cancellation.map(micros);
        let [retry, published, released] = [retry, published, released].map(micros);
        let cancel_us = cleanup - cancel;
        let render_us = published - retry;
        let speed = frames as f64 / 48_000. * 1_000_000. / render_us as f64;
        eprintln!(
            "exchange-disk,{phase},{pair},{command},{staged},{cancel},{seen},{cleanup},{cancel_us},{retry},{published},{released},{render_us},{frames},{speed}"
        );
    }
}
