//! Four independent tones expose truncation, lane swaps and a restarted Score.
use super::*;
use crate::{engine::MeterObservation, workbench::docking_test::server_playback::finish_observing};

const GAIN: &str = include_str!("../../../../../../rust/fixtures/automation-gain.blue");
const RATE: usize = 48_000;

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio only"]
fn four_channel_score_routing_history_keeps_one_pass(cx: &mut TestAppContext) {
    let xml = GAIN.replace("<mixer>", "<mixer><enableMeters>true</enableMeters>")
        .replace("<sampleRate>44100</sampleRate>", "<sampleRate>48000</sampleRate>")
        .replace("<channels>2</channels>", "<channels>4</channels>")
        .replace(
            "blueMixerOut aTone, aTone * 0.5",
            "aSecond poscil 0.12, 560\naThird poscil 0.08, 680\naFourth poscil 0.04, 800\nblueMixerOut aTone, aSecond, aThird, aFourth",
        )
        .replace(
            "<channel>\n      <name>Master</name>",
            "<channelList list=\"subChannels\"><channel><name>Room</name>\
             <outChannel>Master</outChannel><level>-12</level></channel></channelList>\n\
             <channel><name>Master</name>",
        )
        .replace("<diskSampleRate>44100</diskSampleRate>", "<diskSampleRate>48000</diskSampleRate>")
        .replace("<diskChannels>2</diskChannels>", "<diskChannels>4</diskChannels>")
        .replace("<diskKsmps>1</diskKsmps>", "<diskKsmps>64</diskKsmps>");
    let post = "mixer-chain-2-post";
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &xml, post);
    let initial = mixer(cx, &project);
    assert_eq!(initial.channels[2].name, "Master");
    assert_eq!(initial.channels[0].output, "Master");
    let base = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let capture = dir.path().join("quad.pcm");
    let pass = Performance::start(&shell, &mut view, &capture);
    click(&mut view, "mixer-output-0");
    click(&mut view, "mixer-output-choice-0");
    let routed = mixer(cx, &project);
    assert_eq!(routed.channels[0].output, "Room");
    let wet = occupied::settled_frame(&pass, &mut view, base + 1, 1);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), initial);
    let dry = occupied::settled_frame(&pass, &mut view, base + 2, 2);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), routed);
    let redo = occupied::settled_frame(&pass, &mut view, base + 3, 3);

    // A stereo processor is a durable edit but cannot replace this fixed graph.
    insertion::command(&mut view, post, "mixer-add-effect");
    insertion::replace(&mut view, "effect-definition-name", "Stereo gain");
    click(&mut view, "effect-definition-tab-code");
    insertion::replace(
        &mut view,
        "effect-definition-code",
        "aout1 = ain1 * 0.25\naout2 = ain2 * 0.5",
    );
    click(&mut view, "effect-definition-ok");
    assert_history(cx, &project, true, Some("Add Project Effect"));
    let rejected = mixer(cx, &project);
    let [stereo] = rejected.channels[2].post.as_slice() else {
        panic!("expected the stereo edit to remain in the document");
    };
    let snapshot = |id: &str| {
        cx.read(|cx| {
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .effect_snapshot(id)
                .unwrap()
        })
    };
    let incompatible = snapshot(&stereo.id);
    assert_eq!((incompatible.inputs, incompatible.outputs), (2, 2));
    let refusal = format!("Live mixer revision {} was not applied.", base + 4);
    let deadline = Instant::now() + Duration::from_secs(5);
    let held = loop {
        drive(&mut view);
        if let Some(time) = cx.read(|cx| {
            let player = pass.player.read(cx);
            assert!(
                player.runs_score(&pass.token) && Instant::now() < deadline,
                "waiting for processor deferral: {}",
                player.messages()
            );
            player
                .mixer_warning()
                .is_some_and(|line| {
                    line.contains(&refusal)
                        && line.contains("4 inputs and 4 outputs")
                        && line.contains("The previous mix continues.")
                })
                .then(|| player.elapsed().unwrap())
        }) {
            break (time * RATE as f64) as usize;
        }
    };
    // Let the refused projection settle before changing the document again.
    while cx.read(|cx| {
        let player = pass.player.read(cx);
        assert!(player.runs_score(&pass.token) && Instant::now() < deadline);
        player.elapsed().unwrap() < held as f64 / RATE as f64 + 0.20
    }) {
        drive(&mut view);
    }
    assert!(view.debug_bounds("mixer-status").is_some());
    assert!(view.debug_bounds(post).is_some());
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), routed);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), initial);
    let recovered = occupied::settled_frame(&pass, &mut view, base + 6, 4);

    // Replace the rejected insertion through the same editor on this pass.
    insertion::command(&mut view, post, "mixer-add-effect");
    insertion::replace(&mut view, "effect-definition-name", "Quad gain");
    insertion::replace(&mut view, "effect-definition-inputs", "4");
    insertion::replace(&mut view, "effect-definition-outputs", "4");
    click(&mut view, "effect-definition-tab-code");
    let code = "aout1 = ain1 * 0.25\naout2 = ain2 * 0.5\naout3 = ain3 * 0.75\naout4 = ain4 * -0.25";
    insertion::replace(&mut view, "effect-definition-code", code);
    click(&mut view, "effect-definition-ok");
    let add = "Add Project Effect";
    assert_history(cx, &project, true, Some(add));
    let processed = mixer(cx, &project);
    let [entry] = processed.channels[2].post.as_slice() else {
        panic!("expected one Master Post effect");
    };
    assert_eq!(entry.name, "Quad gain");
    assert!(entry.enabled);
    let effect = snapshot(&entry.id);
    assert_eq!((effect.inputs, effect.outputs), (4, 4));
    assert!(effect.modern);
    assert_eq!(effect.code, code);
    let inserted = occupied::settled_frame(&pass, &mut view, base + 7, 5);
    project_key(&mut view, "z");
    assert_history(cx, &project, false, None);
    assert_eq!(mixer(cx, &project), initial);
    let removed = occupied::settled_frame(&pass, &mut view, base + 8, 6);
    project_key(&mut view, "shift-z");
    assert_history(cx, &project, true, Some(add));
    assert_eq!(mixer(cx, &project), processed);
    let restored = occupied::settled_frame(&pass, &mut view, base + 9, 7);

    assert!(cx.read(|cx| pass.player.read(cx).mixer_warning().is_none()));
    assert!(view.debug_bounds("mixer-status").is_none());
    assert!(view.debug_bounds(post).is_some());
    let mut measured = false;
    let (status, log, _) = finish_observing(&pass.player, &mut view, 6.1, |meters| {
        if let MeterObservation::Data(frame) = meters {
            assert_eq!(frame.layout.nchnls(), 4);
            assert_eq!(frame.layout.strips().len(), initial.channels.len());
            for (strip, expected) in frame.layout.strips().iter().zip(&initial.channels) {
                assert_eq!(strip.strip_id, expected.id);
            }
            assert_eq!(frame.lanes.len(), initial.channels.len() * 4);
            let master = &frame.lanes[frame.lanes.len() - 4..];
            measured |= master
                .iter()
                .all(|lane| lane.rms > 0. && lane.rms.is_finite());
        }
    });
    assert_eq!(status, "Finished", "{log}");
    assert!(measured, "no complete four-lane Master observation: {log}");
    let direct = 10_f64.powf(-6.0 / 20.);
    let room = direct * 10_f64.powf(-12.0 / 20.);
    let quad = [0.25, 0.5, 0.75, -0.25].map(|scale| direct * scale);
    check_capture(
        &capture,
        &[
            (RATE / 5, [direct; 4]),
            (wet + RATE / 20, [room; 4]),
            (dry + RATE / 20, [direct; 4]),
            (redo + RATE / 20, [room; 4]),
            (held + RATE / 10, [room; 4]),
            (recovered + RATE / 20, [direct; 4]),
            (inserted + RATE / 20, quad),
            (removed + RATE / 20, [direct; 4]),
            (restored + RATE / 20, quad),
        ],
    );
    let (disk, reopened) = occupied::save_reopen_disk(cx, &project, &mut view, dir.path(), add);
    assert_eq!(reopened.channels[2].post[0].name, entry.name);
    let (rate, pcm) =
        crate::test_support::interleaved_pcm16_channels(&Player::render_test_wave(&disk), 4);
    assert_eq!(rate, RATE as u32);
    assert_eq!(pcm.len(), 6 * RATE * 4);
    for (frame, values) in pcm.as_chunks::<4>().0.iter().enumerate() {
        for (lane, value) in values.iter().enumerate() {
            let actual = f64::from(*value) / 32768.;
            let error = (actual - expected_sample(frame, lane, quad[lane])).abs();
            assert!(
                error <= 1. / 32768. + 1e-10,
                "Disk frame {frame}, lane {lane}: error {error}"
            );
        }
    }
}

fn expected_sample(frame: usize, lane: usize, gain: f64) -> f64 {
    let hz = [440., 560., 680., 800.][lane];
    let phase = std::f64::consts::TAU * hz * frame as f64 / RATE as f64;
    gain * [0.16, 0.12, 0.08, 0.04][lane] * phase.sin()
}

fn check_capture(path: &Path, windows: &[(usize, [f64; 4])]) {
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        RATE as u32
    );
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 4);
    let (frames, remainder) = bytes[16..].as_chunks::<32>();
    assert!(remainder.is_empty());
    for &(start, gain) in windows {
        for (index, row) in frames[start..start + RATE / 20].iter().enumerate() {
            let frame = start + index;
            for (lane, level) in gain.into_iter().enumerate() {
                let offset = lane * 8;
                let heard = f64::from_le_bytes(row[offset..offset + 8].try_into().unwrap());
                let expected = expected_sample(frame, lane, level);
                assert!(
                    (heard - expected).abs() < 1e-5,
                    "frame {frame} lane {lane}: heard {heard}, expected {expected}"
                );
            }
        }
    }
}
