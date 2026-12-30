//! Opt-in Phase 215b measurement. The native server streams paced null
//! blocks during playback. Time the first buffered observation, then
//! verify the complete capture independently after the generation fence.
use super::{
    TestAppContext, Workers, cancel_before_publication, capture, click, directory_entries, drive,
    fs, gpui, render, saved_study, verify_audio, wait_for_render_worker, wait_until,
};
use std::{
    io::{self, Write},
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};

// The writer may have flushed only part of a stereo frame. Never extrapolate
// through a partial frame or assume the on-disk header appeared atomically.
fn live_onset(bytes: &[u8]) -> Option<usize> {
    let frames = bytes.get(16..)?.as_chunks::<16>().0;
    frames.iter().position(|frame| {
        let sample = f64::from_le_bytes(frame[..8].try_into().unwrap());
        sample.is_finite() && sample.abs() > 50. / 32768.
    })
}

#[test]
fn onset_needs_a_complete_frame_above_threshold() {
    let bytes = synthetic_capture();
    let end = 16 + 12_002 * 16;
    assert_eq!(live_onset(&bytes[..15]), None);
    assert_eq!(live_onset(&bytes[..end - 1]), None);
    assert_eq!(live_onset(&bytes[..end]), Some(12_001));
}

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
    let (mut view, shell, project, saved) = saved_study(super::STUDY, cx, temp.path());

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
            let mut signal = None;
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
                if signal.is_none() {
                    match fs::read(&pcm) {
                        Ok(bytes) => {
                            signal = live_onset(&bytes).map(|frame| (Instant::now(), frame));
                        }
                        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                        Err(error) => panic!("live capture: {error}"),
                    }
                }
                if let Some(seconds) = elapsed.filter(|s| *s >= 0.60) {
                    break seconds;
                }
                assert!(play.elapsed() < Duration::from_secs(15), "no progress");
                drive(&mut view);
            };
            let admitted = cx
                .read(|cx| player.read(cx).session_admitted())
                .expect("no compiled session");
            let (signal, frame) = signal.expect("no live non-silent master samples");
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
            assert_eq!(frame, onset);
            fs::remove_file(&pcm).unwrap();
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
            let [admitted_us, signal_us] =
                [admitted, signal].map(|t| t.duration_since(origin).as_micros());
            eprintln!(
                "exchange-signal,{phase},{pair},{pass},{play_us},{admitted_us},{signal_us},{onset},{stop_us},{fence_us},{observed},{frames}"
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
    disk_trials(cx, false)
}

#[gpui::test]
#[ignore = "opt-in desktop timing with BLUE_ENGINE_PATH and Csound 7; disposable WAV only"]
fn desktop_exchange_cancel_at_progress(cx: &mut TestAppContext) {
    disk_trials(cx, true)
}

fn disk_trials(cx: &mut TestAppContext, progress: bool) {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("study.blue");
    // At 64 frames per control period the short study can finish before
    // the progress reader yields to GPUI. Run the same four authored seconds
    // with sample-rate control updates for the progress trial only.
    let study = if progress {
        let original = "<diskKsmps>64</diskKsmps>";
        assert_eq!(super::STUDY.matches(original).count(), 1);
        super::STUDY.replace(original, "<diskKsmps>1</diskKsmps>")
    } else {
        super::STUDY.to_owned()
    };
    let (mut view, _, project, saved) = saved_study(&study, cx, temp.path());
    if progress {
        assert!(saved.contains("<diskKsmps>1</diskKsmps>"));
    }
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
        let cancellation = if progress {
            cancel_at_progress(cx, &mut view, &output, origin, phase, pair)
        } else {
            cancel_before_publication(cx, &mut view, &output)
        };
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
        let [command, trigger, cancel, seen, cleanup] = cancellation.map(micros);
        let [retry, published, released] = [retry, published, released].map(micros);
        let cancel_us = cleanup - cancel;
        let render_us = published - retry;
        let speed = frames as f64 / 48_000. * 1_000_000. / render_us as f64;
        let kind = if progress { "progress" } else { "disk" };
        eprintln!(
            "exchange-{kind},{phase},{pair},{command},{trigger},{cancel},{seen},{cleanup},{cancel_us},{retry},{published},{released},{render_us},{frames},{speed}"
        );
    }
}

// Hold only before startup to attach to this job. Never pause synthesis,
// progress delivery or publication. A late cancellation fails the trial.
fn cancel_at_progress(
    cx: &mut TestAppContext,
    view: &mut super::VisualTestContext,
    output: &Path,
    origin: Instant,
    phase: &str,
    pair: usize,
) -> [Instant; 5] {
    let directory = output.parent().unwrap();
    assert!(directory_entries(directory).is_empty());
    let release = cx.update(crate::workbench::offline::hold_next_job);
    let command = Instant::now();
    render(cx, view, output);
    let (send, reports) = mpsc::channel();
    let job = cx.read(|cx| {
        let [worker] = &cx.global::<Workers>().active[..] else {
            panic!("expected one active render");
        };
        worker.job.clone()
    });
    job.log.lock().unwrap().progress_reports = Some(send);
    release.send(()).unwrap();
    // The authored duration is four seconds. Read the raw progress pipe,
    // since the worker's coalesced 15 ms poll may miss the entire render.
    let deadline = command + Duration::from_secs(15);
    let (trigger, reported) = loop {
        let (at, micros) = reports
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("no 5% report");
        if micros >= 200_000 {
            break (at, micros);
        }
    };
    // Pre-existing destinations are refused. Insert a competing file once
    // the job is running, as in the late cancellation trial.
    fs::File::create_new(output)
        .unwrap()
        .write_all(b"sentinel")
        .unwrap();
    let click_entry = Instant::now();
    click(view, "offline-dismiss");
    let click_return = Instant::now();
    let requested = *job
        .cancel_requested
        .get()
        .expect("Cancel was not dispatched");
    assert!((click_entry..=click_return).contains(&requested));
    assert!(job.cancellation().cancelled());
    wait_for_render_worker(cx, view);
    let cleanup = Instant::now();
    let (mut before_click, mut through_request) = (reported, reported);
    for (at, micros) in reports.try_iter() {
        if at <= click_entry {
            before_click = before_click.max(micros);
        }
        if at <= requested {
            through_request = through_request.max(micros);
        }
    }
    eprintln!(
        "exchange-threshold,{phase},{pair},{},{reported},{before_click},{through_request},{},{},{}",
        trigger.duration_since(origin).as_micros(),
        click_entry.duration_since(origin).as_micros(),
        requested.duration_since(origin).as_micros(),
        cleanup.duration_since(origin).as_micros()
    );
    assert!(
        through_request < 4_000_000,
        "already observed the end of the study"
    );
    click(view, "offline-dismiss");
    assert_eq!(
        cx.update(|cx| cx.global_mut::<Workers>().failed.take())
            .as_deref(),
        Some("Cancelled")
    );
    assert_eq!(fs::read(output).unwrap(), b"sentinel");
    fs::remove_file(output).unwrap();
    assert!(directory_entries(directory).is_empty());
    [command, trigger, requested, click_return, cleanup]
}
