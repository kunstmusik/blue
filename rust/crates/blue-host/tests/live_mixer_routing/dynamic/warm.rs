//! Stereo feedback witness for one retained delay. Compare independent
//! sample histories outside the ten millisecond topology correction.
use super::*;
use std::{
    thread,
    time::{Duration, Instant},
};

const SR: usize = 48_000;
const BLOCK: usize = 64;
const TAP: usize = SR / 25;
const SMOOTH: usize = SR / 100;
const END_INPUT: usize = 4 * SR;
const FRAMES: usize = 6 * SR;
const AMOUNT: f64 = 0.5;
type Pair = [f64; 2];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Site {
    Master,
    MasterPre,
    Pre,
    Post,
    BeforeSend,
    AfterSend,
    Return,
    Sum,
}

// Independent gains for the complete dry path, the signal entering the
// delay, and the returning echo. Once installed, the Send never changes
// amount. Only its position relative to the processor changes.
fn gains(site: Site) -> [f64; 3] {
    let source = level(-6.);
    let room = level(-9.);
    let sum = 1. + room * AMOUNT;
    let both = source * sum;
    // A non-unity Master fader distinguishes a preserved delay moving
    // from one side of the fader to the other, even during the tail.
    let master = level(-3.);
    let [dry, input, wet] = match site {
        Site::Master => [source, source * master, 1.],
        Site::MasterPre | Site::Post => [source, source, 1.],
        Site::Pre => [source, 1., source],
        Site::BeforeSend => [both, source, sum],
        Site::AfterSend => [both, source, 1.],
        Site::Return => [both, source * AMOUNT, room],
        Site::Sum => [both, both * master, 1.],
    };
    let after_master = matches!(site, Site::Master | Site::Sum);
    [
        dry * master,
        input,
        if after_master { wet } else { wet * master },
    ]
}

fn input(n: usize) -> Pair {
    if n >= END_INPUT {
        return [0.; 2];
    }
    // The fixture attacks every block, with a separate 1024-frame ramp.
    let attack = if n.is_multiple_of(BLOCK) {
        0.15625
    } else {
        0.03125
    };
    let ramp = (n % 1024) as f64 / (1024. * 256.);
    [attack + ramp, attack * 0.5 - ramp]
}

// The echo on each side is its input 40 ms ago, plus half of the
// *opposite* echo one additional control block earlier. Keep a timeline
// of those samples, independent of the native operator's delay buffers.
fn reference(moves: &[(usize, Site)], reset: bool) -> Vec<Pair> {
    render(moves, reset, |_| Some(1.))
}

// None stops the private clock. A zero gain still runs the processor
// through the rest of the final control block of a bypass fade.
fn render(moves: &[(usize, Site)], reset: bool, mix: impl Fn(usize) -> Option<f64>) -> Vec<Pair> {
    let mut echoes = vec![[0.; 2]; FRAMES];
    let mut output = Vec::with_capacity(FRAMES);
    let mut next = moves.iter().peekable();
    let mut start = 0;
    let mut path = gains(Site::Master);
    let mut ingress = Vec::with_capacity(FRAMES);
    for n in 0..FRAMES {
        if let Some(&(_, site)) = next.next_if(|change| change.0 == n) {
            path = gains(site);
            if reset {
                start = ingress.len();
            }
        }
        let dry = input(n);
        let Some(wet) = mix(n) else {
            output.push(dry.map(|v| v * path[0]));
            continue;
        };
        let clock = ingress.len();
        ingress.push(dry.map(|v| v * path[1]));
        let mut out = [0.; 2];
        for lane in 0..2 {
            let echo = if clock < start + TAP {
                0.
            } else {
                let cross = if clock < start + TAP + BLOCK {
                    0.
                } else {
                    echoes[clock - TAP - BLOCK][1 - lane]
                };
                ingress[clock - TAP][lane] + 0.5 * cross
            };
            echoes[clock][lane] = echo;
            out[lane] = dry[lane] * path[0] + echo * path[2] * wet;
        }
        output.push(out);
    }
    output
}

#[test]
fn feedback_reference_detects_reset_and_wrong_send_order() {
    let changes = [
        (SR, Site::BeforeSend),
        (2 * SR, Site::AfterSend),
        (3 * SR, Site::Return),
    ];
    let expected = reference(&changes, false);
    let reset = reference(&changes, true);
    let unchanged = reference(&changes[..1], false);
    for lane in 0..2 {
        let frame = 2 * SR + BLOCK * 10;
        assert!((expected[frame][lane] - unchanged[frame][lane]).abs() > 0.001);
        assert!((expected[frame][lane] - reset[frame][lane]).abs() > 0.001);
        assert!(expected[END_INPUT + TAP + BLOCK][lane].abs() > 0.001);
        assert!(expected[FRAMES - 1][lane].abs() < 1e-8);
    }
}

fn study() -> ProjectDocument {
    let xml = include_str!("../../../../../fixtures/live-delay.blue");
    let (start, remaining) = xml.split_once("</effect>").unwrap();
    let (_, end) = remaining.split_once("</effectsChain>").unwrap();
    let xml = format!("{start}</effect></effectsChain>{end}");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "delay.blue", "moving-delay").ok);
    let target = doc.mixer_snapshot().channels[0].id.clone();
    edit(&mut doc, MixerEdit::SetChannelLevel { target, level: -6. });
    doc
}

fn verify_capture(bytes: &[u8], moves: &[(usize, Site)], expected: &[Pair]) {
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        SR as u32
    );
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let pcm = &bytes[16..];
    assert!(pcm.len() >= FRAMES * 16 && pcm.len().is_multiple_of(16));
    let mut start = 0;
    for (end, site) in moves.iter().copied().chain([(FRAMES, Site::Master)]) {
        // New Send gates settle in five ms. At ten ms the output
        // correction is over but only the previous site can supply echoes.
        assert!(end >= start + TAP);
        let mut peak = [0_f64; 2];
        for (n, sample) in expected.iter().enumerate().take(end).skip(start) {
            for lane in 0..2 {
                let i = 16 * n + 8 * lane;
                let v = f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap());
                let error = (v - sample[lane]).abs();
                assert!(
                    error < 1e-7,
                    "frame {n} before {site:?}, lane {lane}: {v} vs {}",
                    sample[lane]
                );
                if n < start + TAP - SMOOTH {
                    peak[lane] = peak[lane].max(v.abs());
                }
            }
        }
        if start > END_INPUT {
            assert!(
                peak.iter().all(|v| *v > 1e-5),
                "lost feedback after Undo: {peak:?}"
            );
        }
        start = end + SMOOTH;
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn retained_delay_follows_sends_return_and_history_including_the_tail() {
    let mut doc = study();
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: master.id.clone(),
            level: -3.,
        },
    );
    let key = &master.post[0].id;
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    assert_eq!(
        startup.dynamic_owners().unwrap().warm_placement(),
        Some((3, 0))
    );
    let (_dir, config) = two_tap_config();
    let path = config.capture_path.clone().unwrap();
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let launch = run.launch_name().to_owned();
    let state = run.state().unwrap();
    assert_eq!(state.sample_rate, SR as f64);
    assert_eq!(state.ksmps, BLOCK as u32);
    let pass = state.pass_id.unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut moves = Vec::new();
    let mut publish = |doc: &ProjectDocument, site: Site, during_tail: bool| {
        let candidate = doc.live_mixer_routing_update(&startup).unwrap();
        let target = if during_tail {
            END_INPUT
        } else {
            moves.last().map_or(0, |&(frame, _)| frame) + SR / 3
        };
        let before = loop {
            let state = run.state().unwrap();
            assert!(state.running && Instant::now() < deadline, "{state:?}");
            if state.sample_frames >= target as u64 {
                break state.sample_frames;
            }
            thread::sleep(Duration::from_millis(5));
        };
        let next = run
            .publish_current_routing_and_effect(candidate, Arc::new(AtomicU32::new(doc.revision())))
            .unwrap()
            .unwrap();
        assert_eq!(next.revision, doc.revision());
        assert_eq!(next.audible_revision, moves.len() as u64 + 1);
        assert_eq!(next.order, 0);
        let frame = next.sample_frame as usize;
        assert_eq!(frame % BLOCK, 0);
        assert!(next.sample_frame >= before);
        if during_tail {
            assert!((END_INPUT..END_INPUT + SR / 4).contains(&frame));
        } else {
            assert!(frame < END_INPUT - SR / 5);
        }
        assert_eq!(run.launch_name(), launch);
        assert_eq!(run.state().unwrap().pass_id, Some(pass));
        eprintln!("{site:?}: {next:?}");
        moves.push((frame, site));
    };
    let relocate = |channel: &str, tap| MixerEdit::MoveEntryTo {
        target: key.clone(),
        channel: channel.to_owned(),
        tap,
        index: 0,
    };
    edit(&mut doc, relocate(&master.id, MixerTap::Pre));
    publish(&doc, Site::MasterPre, false);
    edit(&mut doc, relocate(&source.id, MixerTap::Pre));
    publish(&doc, Site::Pre, false);
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: key.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    publish(&doc, Site::Post, false);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: room.clone(),
            level: -9.,
        },
    );
    add_send(&mut doc, &source.id, MixerTap::Post, &room, AMOUNT);
    assert_eq!(&doc.mixer_snapshot().channels[0].post[0].id, key);
    publish(&doc, Site::BeforeSend, false);
    // Both route images have the same Send, endpoints and gains.
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: key.clone(),
            tap: MixerTap::Post,
            index: 2,
        },
    );
    publish(&doc, Site::AfterSend, false);
    let moved = edit(&mut doc, relocate(&room, MixerTap::Pre));
    publish(&doc, Site::Return, false);
    let undo = doc.replay(&moved.inverse).unwrap();
    publish(&doc, Site::AfterSend, false);
    doc.replay(&undo.inverse).unwrap();
    publish(&doc, Site::Return, false);
    let master_move = edit(&mut doc, relocate(&master.id, MixerTap::Post));
    publish(&doc, Site::Sum, false);
    doc.replay(&master_move.inverse).unwrap();
    publish(&doc, Site::Return, true);
    while run.state().unwrap().running {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
    run.stop().unwrap();
    verify_capture(&fs::read(path).unwrap(), &moves, &reference(&moves, false));
}

mod bypass;
mod cold;
mod ordered;
