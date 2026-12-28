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
        );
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
    assert_eq!(mixer(cx, &project).channels[2].post.len(), 1);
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
                .messages()
                .contains("The previous mix continues.")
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
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), routed);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), initial);
    let recovered = occupied::settled_frame(&pass, &mut view, base + 6, 4);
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
    check_capture(&capture, wet, dry, redo, held, recovered);
}

fn check_capture(path: &Path, wet: usize, dry: usize, redo: usize, held: usize, recovered: usize) {
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        RATE as u32
    );
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 4);
    let (frames, remainder) = bytes[16..].as_chunks::<32>();
    assert!(remainder.is_empty());
    let direct = 10_f64.powf(-6.0 / 20.);
    let room = direct * 10_f64.powf(-12.0 / 20.);
    for (start, gain) in [
        (RATE / 5, direct),
        (wet + RATE / 20, room),
        (dry + RATE / 20, direct),
        (redo + RATE / 20, room),
        (held + RATE / 10, room),
        (recovered + RATE / 20, direct),
    ] {
        for (index, row) in frames[start..start + RATE / 20].iter().enumerate() {
            let frame = start + index;
            for (lane, hz) in [440., 560., 680., 800.].into_iter().enumerate() {
                let offset = lane * 8;
                let heard = f64::from_le_bytes(row[offset..offset + 8].try_into().unwrap());
                let phase = std::f64::consts::TAU * hz * frame as f64 / RATE as f64;
                let expected = gain * [0.16, 0.12, 0.08, 0.04][lane] * phase.sin();
                assert!(
                    (heard - expected).abs() < 1e-5,
                    "frame {frame} lane {lane}: heard {heard}, expected {expected}"
                );
            }
        }
    }
}
