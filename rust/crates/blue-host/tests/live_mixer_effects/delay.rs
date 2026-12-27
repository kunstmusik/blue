//! A sample-domain reference for the fixed Master Post order in live-delay.blue.
//! No Csound, generated code, session slot numbers or receipt times in the model.
mod cold;
mod wide;
use super::{capture_config, edit};
use blue_data::project::{MixerEdit, MixerTap, ProjectDocument};
use blue_host::engine::EngineSession;
use std::{
    fs,
    process::Command,
    thread,
    time::{Duration, Instant},
};

const STUDY: &str = include_str!("../../../../fixtures/live-delay.blue");
const SR: usize = 48_000;
const BLOCK: usize = 64;
const DELAY: usize = SR / 25;
const LAST: usize = SR / 100 - 1;
const FRAMES: usize = 6 * SR;
const TOLERANCE: f64 = 1e-8;
type Stereo = [f64; 2];

fn source(frame: usize) -> Stereo {
    if frame >= 4 * SR {
        return [0.; 2];
    }
    // Two independent held notes. The first attacks on every possible
    // adoption boundary. The second tracks phase across those boundaries.
    let pulse = if frame.is_multiple_of(BLOCK) {
        0.15625
    } else {
        0.03125
    };
    let witness = (frame % 1024) as f64 / (1024. * 256.);
    [pulse + witness, pulse * 0.5 - witness]
}

struct Echo {
    line: Vec<Stereo>,
    previous: [Stereo; BLOCK],
}

impl Echo {
    fn new() -> Self {
        Self {
            line: vec![[0.; 2]; DELAY],
            previous: [[0.; 2]; BLOCK],
        }
    }

    fn process(&mut self, frame: usize, input: Stereo) -> Stereo {
        let [left, right] = self.line[frame % DELAY];
        // Both cross-feeds read the other tap's previous control block.
        let [old_l, old_r] = self.previous[frame % BLOCK];
        self.line[frame % DELAY] = [input[0] + old_r * 0.5, input[1] + old_l * 0.5];
        self.previous[frame % BLOCK] = [left, right];
        [input[0] + left, input[1] + right]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    None,
    Reset,
    Exchange,
    Duplicate,
    Unchanged,
    GainLast,
    NoRamp,
    DoubleRamp,
}

fn reference(frames: usize, mut gain_first: bool, moves: &[usize], fault: Fault) -> Vec<Stereo> {
    let mut first = Echo::new();
    let mut second = Echo::new();
    let mut last = [0.; 2];
    let mut offset = [0.; 2];
    let mut age = LAST;
    let gain = |[l, r]: Stereo| [l * 0.5, r * 0.25];
    let mut output = Vec::with_capacity(frames);
    for frame in 0..frames {
        let moving = moves.contains(&frame) && fault != Fault::Unchanged;
        if moving {
            gain_first = !gain_first;
            match fault {
                Fault::Reset => first = Echo::new(),
                Fault::Exchange => std::mem::swap(&mut first, &mut second),
                _ => {}
            }
        }
        let dry = source(frame);
        let wet = if fault == Fault::GainLast {
            first.process(frame, dry)
        } else if gain_first {
            first.process(frame, gain(dry))
        } else {
            gain(first.process(frame, dry))
        };
        let mut raw = second.process(frame, wet);
        if fault == Fault::GainLast {
            raw = gain(raw);
        }
        if gain_first && fault == Fault::Duplicate {
            raw = raw.map(|v| v * 2.);
        }
        if moving {
            age = 0;
            let copies = match fault {
                Fault::NoRamp => 0.,
                Fault::DoubleRamp => 2.,
                _ => 1.,
            };
            for lane in 0..2 {
                offset[lane] = (last[lane] - raw[lane]) * copies;
            }
        }
        if age < LAST {
            for lane in 0..2 {
                raw[lane] += offset[lane] * (LAST - age) as f64 / LAST as f64;
            }
            age += 1;
        }
        output.push(raw);
        last = raw;
    }
    output
}

fn peak_error(actual: &[Stereo], expected: &[Stereo]) -> (usize, f64) {
    assert_eq!(actual.len(), expected.len());
    let mut peak = (0, 0.);
    for (index, (a, e)) in actual
        .iter()
        .flatten()
        .zip(expected.iter().flatten())
        .enumerate()
    {
        let error = (a - e).abs();
        assert!(error.is_finite(), "non-finite sample at {}", index / 2);
        if error > peak.1 {
            peak = (index / 2, error);
        }
    }
    peak
}

fn check_pcm(label: &str, actual: &[Stereo], expected: &[Stereo]) {
    assert!(
        actual.len() >= FRAMES,
        "{label} ended after {} frames",
        actual.len()
    );
    assert!(
        actual[FRAMES..]
            .iter()
            .flatten()
            .all(|v| v.abs() < TOLERANCE)
    );
    let (frame, error) = peak_error(&actual[..FRAMES], expected);
    eprintln!("{label} peak error {error} at {frame}");
    assert!(
        error < TOLERANCE,
        "{label} at {frame}: {:?} vs {:?}",
        actual[frame],
        expected[frame]
    );
}

// The last sample repeats only at a correction. Locate those boundaries
// without consulting the publication receipts, even for the Undo and Redo.
fn corrections(pcm: &[Stereo]) -> Vec<usize> {
    (BLOCK..4 * SR)
        .step_by(BLOCK)
        .filter(|&frame| {
            (0..2).all(|lane| (pcm[frame][lane] - pcm[frame - 1][lane]).abs() < TOLERANCE)
        })
        .collect()
}

#[test]
fn delay_reference_detects_wrong_histories_timing_and_order() {
    let moves = [SR / 2, SR, SR * 3 / 2];
    let good = reference(FRAMES, false, &moves, Fault::None);
    assert_eq!(corrections(&good), moves);
    assert!(good.iter().flatten().all(|v| v.abs() < 1.));
    assert!(good[4 * SR..].iter().flatten().any(|v| v.abs() > 0.01));
    assert!(
        good[FRAMES - BLOCK..]
            .iter()
            .flatten()
            .all(|v| v.abs() < TOLERANCE)
    );
    let n = SR;
    for fault in [
        Fault::Reset,
        Fault::Exchange,
        Fault::Duplicate,
        Fault::Unchanged,
        Fault::NoRamp,
        Fault::DoubleRamp,
    ] {
        let bad = reference(n, false, &moves, fault);
        assert!(peak_error(&bad, &good[..n]).1 > 0.001, "{fault:?}");
    }
    let late = reference(n, false, &[moves[0] + BLOCK], Fault::None);
    assert!(peak_error(&late, &good[..n]).1 > 0.001);
    let saved = reference(n, true, &[], Fault::None);
    let reversed = reference(n, false, &[], Fault::GainLast);
    assert!(peak_error(&reversed, &saved).1 > 0.001);
}

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let result = doc.load_xml(xml, "live-delay.blue", "delay-study");
    assert!(result.ok, "{result:?}");
    doc
}

fn stereo(bytes: &[u8]) -> Vec<Stereo> {
    assert!(bytes.len().is_multiple_of(16));
    bytes
        .chunks_exact(16)
        .map(|pair| [0, 8].map(|i| f64::from_le_bytes(pair[i..i + 8].try_into().unwrap())))
        .collect()
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn ringing_delays_survive_move_undo_redo_and_start_fresh_on_disk() {
    let (dir, capture, config) = capture_config("delay");
    let engine = config.executable.clone();
    let mut doc = load(STUDY);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    let first = startup.initial().processors[0].key.clone();
    let mut run = EngineSession::start_live_mixer(config, &plan, &startup, 1).unwrap();
    let launch = run.launch_name().to_owned();
    let initial = run.state().unwrap();
    assert_eq!(initial.sample_rate, SR as f64);
    assert_eq!(initial.ksmps, BLOCK as u32);
    let pass = initial.pass_id.unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut receipts = Vec::new();
    let mut publish = |run: &mut EngineSession, doc: &ProjectDocument| {
        let candidate = doc.live_mixer_candidate(&startup).unwrap();
        let target = receipts.last().copied().unwrap_or(0) + SR / 2;
        let before = loop {
            let state = run.state().unwrap();
            assert!(state.running && Instant::now() < deadline, "{state:?}");
            if state.sample_frames >= target as u64 {
                break state.sample_frames;
            }
            thread::sleep(Duration::from_millis(5));
        };
        let applied = run
            .publish_mixer(doc.revision(), candidate)
            .unwrap()
            .unwrap();
        eprintln!("Delay order {applied:?}");
        assert_eq!(applied.revision, doc.revision());
        assert_eq!(applied.audible_revision, receipts.len() as u64 + 1);
        assert_eq!(applied.order, 0);
        assert!(applied.sample_frame >= before && applied.sample_frame < (4 * SR) as u64);
        assert_eq!(run.launch_name(), launch);
        assert_eq!(run.state().unwrap().pass_id, Some(pass));
        receipts.push(applied.sample_frame as usize);
    };
    let moved = edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: first,
            tap: MixerTap::Post,
            // The slot after Gain, before removing the first Delay.
            index: 2,
        },
    );
    publish(&mut run, &doc);
    let undo = doc.replay(&moved.inverse).unwrap();
    publish(&mut run, &doc);
    doc.replay(&undo.inverse).unwrap();
    publish(&mut run, &doc);
    while run.state().unwrap().running {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
    run.stop().unwrap();

    let bytes = fs::read(capture).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        SR as u32
    );
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let pcm = stereo(&bytes[16..]);
    assert!(pcm.len() >= FRAMES);
    let observed = corrections(&pcm);
    assert_eq!(observed, receipts);
    check_pcm(
        "retained delays",
        &pcm,
        &reference(FRAMES, false, &observed, Fault::None),
    );

    check_saved_gain_first(&doc, &engine, &dir.0);
}

// Both the reorder and the cold insertion study end with Gain, Delay,
// Delay. Disk playback starts both delay lines empty at frame zero.
fn check_saved_gain_first(
    doc: &ProjectDocument,
    engine: &std::path::Path,
    folder: &std::path::Path,
) {
    let xml = doc.project().unwrap().save_xml();
    let saved = load(&xml);
    let path = folder.join("saved.csd");
    let output = folder.join("saved.raw");
    fs::write(&path, saved.to_disk_csd().unwrap()).unwrap();
    let result = Command::new(engine)
        .current_dir(folder)
        .args(["--run-csound", "--", "--format=raw:double", "-o"])
        .arg(&output)
        .arg(path)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let disk = stereo(&fs::read(output).unwrap());
    check_pcm(
        "fresh saved order",
        &disk,
        &reference(FRAMES, true, &[], Fault::None),
    );
}

fn bypass_reference([delay_off, gain_off, gain_on, delay_on]: [usize; 4]) -> Vec<Stereo> {
    let mut first = Echo::new();
    let mut second = Echo::new();
    let mut active_frame = 0;
    // Wet ramps end at sample 479. The last partially wet block still runs
    // to completion, then the bypassed delay's local clock must stop.
    let pause = delay_off + (LAST + 1).next_multiple_of(BLOCK)..delay_on;
    let wet = |now: usize, off: usize, on: usize| {
        let ramp = |age: usize| age.min(LAST) as f64 / LAST as f64;
        if now < on {
            1. - ramp(now.saturating_sub(off))
        } else {
            ramp(now - on)
        }
    };
    let mut pcm = Vec::with_capacity(FRAMES);
    for frame in 0..FRAMES {
        let mut signal = source(frame);
        if !pause.contains(&frame) {
            let delayed = first.process(active_frame, signal);
            active_frame += 1;
            let mix = wet(frame, delay_off, delay_on);
            for lane in 0..2 {
                signal[lane] += mix * (delayed[lane] - signal[lane]);
            }
        }
        let mix = wet(frame, gain_off, gain_on);
        signal[0] *= 1. - 0.5 * mix;
        signal[1] *= 1. - 0.75 * mix;
        pcm.push(second.process(frame, signal));
    }
    pcm
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn live_delay_and_gain_bypass_and_restore_with_paused_history() {
    let (_dir, capture, config) = capture_config("delay-bypass");
    let mut doc = load(STUDY);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    let rack = &startup.initial().processors;
    let mut run = EngineSession::start_live_mixer(config, &plan, &startup, 1).unwrap();
    let launch = run.launch_name().to_owned();
    let pass = run.state().unwrap().pass_id.unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    // Bypass Gain only while the first Delay is dry so the signal stays
    // below full scale. The second Delay keeps sounding throughout.
    let mut frames = [0; 4];
    for (i, (owner, enabled)) in [(0, false), (1, false), (1, true), (0, true)]
        .into_iter()
        .enumerate()
    {
        let target = (i + 1) * SR / 2;
        while run.state().unwrap().sample_frames < target as u64 {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        edit(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target: rack[owner].key.clone(),
                enabled,
            },
        );
        let candidate = doc.live_mixer_candidate(&startup).unwrap();
        let applied = run
            .publish_mixer(doc.revision(), candidate)
            .unwrap()
            .unwrap();
        eprintln!("Post owner {owner}, enabled {enabled}: {applied:?}");
        assert_eq!(applied.revision, doc.revision());
        assert_eq!(applied.audible_revision, i as u64 + 1);
        assert_eq!(applied.order, 0);
        assert_eq!(applied.sample_frame % BLOCK as u64, 0);
        frames[i] = applied.sample_frame as usize;
        assert!((target..target + SR / 2 - DELAY).contains(&frames[i]));
        assert_eq!(run.launch_name(), launch);
        assert_eq!(run.state().unwrap().pass_id, Some(pass));
    }
    while run.state().unwrap().running {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
    run.stop().unwrap();
    let bytes = fs::read(capture).unwrap();
    let pcm = stereo(&bytes[16..]);
    let expected = bypass_reference(frames);
    assert!(expected.iter().flatten().all(|v| v.abs() < 1.));
    check_pcm("delay and gain bypass", &pcm, &expected);
}
