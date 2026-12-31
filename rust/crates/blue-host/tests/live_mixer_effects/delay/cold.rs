//! Start with Gain alone. The two delays share a definition, never a clock.
use super::{
    BLOCK, DELAY, Echo, FRAMES, LAST, SR, STUDY, Stereo, TOLERANCE, capture_config, check_pcm,
    edit, load, peak_error, source, stereo,
};
use blue_data::project::{EffectEdit, MixerEdit, MixerTap};
use blue_host::engine::EngineSession;
use std::{
    fs, thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    None,
    ResetOnDuplicate,
    ResetOnEnable,
    ResumeOnUndo,
    Abrupt,
    ProcessSiblingTwice,
    MissingSibling,
}

// First delay pauses only after completing the last partially wet block.
// The second continues through every change to its input, including fades.
fn reference([add, copy, off, on, remove, undo]: [usize; 6], fault: Fault) -> Vec<Stereo> {
    let mut first = Echo::new();
    let mut second = Echo::new();
    let mut extra = Echo::new();
    let mut clock = 0;
    let drain = (LAST + 1).next_multiple_of(BLOCK);
    let ramp = |age: usize| {
        if fault == Fault::Abrupt {
            1.
        } else {
            age.min(LAST) as f64 / LAST as f64
        }
    };
    let mut pcm = Vec::with_capacity(FRAMES);
    for frame in 0..FRAMES {
        let [l, r] = source(frame);
        let mut signal = [l * 0.5, r * 0.25];
        if (frame == copy && fault == Fault::ResetOnDuplicate)
            || (frame == on && fault == Fault::ResetOnEnable)
            || (frame == undo && fault != Fault::ResumeOnUndo)
        {
            first = Echo::new();
            clock = 0;
        }
        if (add..off + drain).contains(&frame)
            || (on..remove + drain).contains(&frame)
            || frame >= undo
        {
            let mix = if frame >= undo {
                ramp(frame - undo)
            } else if frame >= remove {
                1. - ramp(frame - remove)
            } else if frame >= on {
                ramp(frame - on)
            } else if frame >= off {
                1. - ramp(frame - off)
            } else {
                ramp(frame - add)
            };
            let wet = first.process(clock, signal);
            clock += 1;
            for lane in 0..2 {
                signal[lane] += mix * (wet[lane] - signal[lane]);
            }
        }
        if frame >= copy && fault != Fault::MissingSibling {
            // The new processor outputs dry input until its first echo,
            // 40 ms after insertion and well beyond the 10 ms wet ramp.
            signal = second.process(frame - copy, signal);
            if fault == Fault::ProcessSiblingTwice {
                signal = extra.process(frame - copy, signal);
            }
        }
        pcm.push(signal);
    }
    pcm
}

// Locate each transition against the performance with only the preceding
// edits. A fresh line is first audible one tap later. A fade starts at its
// previous mix, so the first changed sample is one frame after adoption.
fn observed_frames(pcm: &[Stereo]) -> [usize; 6] {
    let mut times = [FRAMES; 6];
    for (i, lag) in [DELAY, DELAY, 1, 1, 1, DELAY].into_iter().enumerate() {
        let prior = reference(times, Fault::None);
        let changed = pcm
            .iter()
            .zip(prior)
            .position(|(a, b)| (0..2).any(|lane| (a[lane] - b[lane]).abs() > TOLERANCE))
            .unwrap_or_else(|| panic!("missing transition {i}"));
        times[i] = changed.checked_sub(lag).expect("early signal change");
    }
    times
}

#[test]
fn cold_delay_reference_distinguishes_each_transition() {
    let times = [1, 2, 3, 4, 5, 6].map(|n| n * SR / 2);
    let good = reference(times, Fault::None);
    assert_eq!(observed_frames(&good), times);
    assert!(good.iter().flatten().all(|sample| sample.abs() < 1.));
    assert!(
        good[4 * SR..]
            .iter()
            .flatten()
            .any(|sample| sample.abs() > 0.01)
    );
    for fault in [
        Fault::ResetOnDuplicate,
        Fault::ResetOnEnable,
        Fault::ResumeOnUndo,
        Fault::Abrupt,
        Fault::ProcessSiblingTwice,
        Fault::MissingSibling,
    ] {
        assert!(
            peak_error(&good, &reference(times, fault)).1 > 0.001,
            "{fault:?}"
        );
    }
    for (i, lag) in [DELAY, DELAY, 1, 1, 1, DELAY].into_iter().enumerate() {
        let mut late = times;
        late[i] += BLOCK;
        let bad = reference(late, Fault::None);
        let first = good
            .iter()
            .zip(bad)
            .position(|(a, b)| (0..2).any(|lane| (a[lane] - b[lane]).abs() > TOLERANCE));
        assert_eq!(first, Some(times[i] + lag), "transition {i}");
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio and temporary raw file only"]
fn cold_delay_insert_duplicate_bypass_remove_and_fresh_undo() {
    let (dir, capture, config) = capture_config("cold-delay");
    let engine = config.executable.clone();
    let mut doc = load(STUDY);
    let master = doc.mixer_snapshot().channels.pop().unwrap();
    for index in [2, 0] {
        edit(
            &mut doc,
            MixerEdit::RemoveEntry {
                target: master.post[index].id.clone(),
            },
        );
    }
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    assert_eq!(startup.initial().processors.len(), 1);
    assert_eq!(startup.initial().processors[0].key, master.post[1].id);
    let mut run = EngineSession::start_live_mixer(config, &plan, &startup, 1).unwrap();
    let launch = run.launch_name().to_owned();
    let pass = run.state().unwrap().pass_id.unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut receipts = Vec::new();
    let mut publish = |doc: &blue_data::project::ProjectDocument| {
        let candidate = doc.live_mixer_candidate(&startup).unwrap();
        let target = receipts.last().copied().unwrap_or(0) + SR / 3;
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
        eprintln!("Cold delay {applied:?}");
        assert_eq!(applied.revision, doc.revision());
        assert_eq!(applied.audible_revision, receipts.len() as u64 + 1);
        assert_eq!(applied.order, 0);
        assert_eq!(applied.sample_frame % BLOCK as u64, 0);
        assert!((before..(4 * SR - DELAY) as u64).contains(&applied.sample_frame));
        assert_eq!(run.launch_name(), launch);
        assert_eq!(run.state().unwrap().pass_id, Some(pass));
        receipts.push(applied.sample_frame as usize);
    };
    let code = STUDY
        .split_once("<code>")
        .unwrap()
        .1
        .split_once("</code>")
        .unwrap()
        .0;
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: master.id,
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Delay".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: code.into(),
                comments: String::new(),
            }],
        },
    );
    let first = doc.mixer_snapshot().channels.last().unwrap().post[1]
        .id
        .clone();
    publish(&doc);
    edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: first.clone(),
        },
    );
    let second = doc.mixer_snapshot().channels.last().unwrap().post[2]
        .id
        .clone();
    assert_ne!(first, second);
    publish(&doc);
    for enabled in [false, true] {
        edit(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target: first.clone(),
                enabled,
            },
        );
        publish(&doc);
    }
    let removed = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: first.clone(),
        },
    );
    publish(&doc);
    doc.replay(&removed.inverse).unwrap();
    let restored = doc.mixer_snapshot().channels.pop().unwrap();
    assert_eq!(restored.post[1].id, first);
    assert_eq!(restored.post[2].id, second);
    publish(&doc);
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
    let times = observed_frames(&pcm);
    assert_eq!(times.as_slice(), receipts.as_slice());
    let expected = reference(times, Fault::None);
    check_pcm("cold delays", &pcm, &expected);
    super::check_saved_gain_first(&doc, &engine, &dir.0);
}
