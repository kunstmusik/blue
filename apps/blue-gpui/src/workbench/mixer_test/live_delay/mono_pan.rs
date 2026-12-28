//! Use a faded clip to exercise the ordinary Score writer. Scheduled media
//! has separate transport and admission rules.
use super::*;
use crate::test_support::{TRACK_MEDIA, write_mono_track_wave};
use std::{
    f64::consts::{FRAC_1_SQRT_2, FRAC_PI_8},
    fs,
};

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio only"]
fn mono_track_insert_undo_redo_on_one_ordinary_pass(cx: &mut TestAppContext) {
    let xml = TRACK_MEDIA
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
        .replace(
            "<fileStart>0.125</fileStart>",
            "<fileStart>0</fileStart><fadeIn>0.01</fadeIn>",
        )
        .replace("<startTime>1</startTime>", "<startTime>0</startTime>")
        .replace("<duration>0.75</duration>", "<duration>5</duration>")
        .replace(
            "<renderStartTime>1.25</renderStartTime>",
            "<renderStartTime>0</renderStartTime>",
        )
        .replace(
            "<renderEndTime>1.625</renderEndTime>",
            "<renderEndTime>5</renderEndTime>",
        )
        .replace(
            r#"<effectsChain bin="post"/>"#,
            r#"<effectsChain bin="post"><effect><style>CLASSIC</style>
        <name>Half</name><enabled>true</enabled><numIns>2</numIns><numOuts>2</numOuts>
        <code>aout1 = ain1 * 0.5
aout2 = ain2 * 0.5</code></effect></effectsChain>"#,
        );
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &xml, "mixer-entry-0-post-0");
    let root = dir.path().canonicalize().unwrap();
    write_mono_track_wave(&root.join("source.wav"), 8192, 5);
    cx.update(|cx| project.update(cx, |editor, cx| editor.grant_audio_folder(root.clone(), cx)));
    view.run_until_parked();
    insertion::command(&mut view, "mixer-entry-0-post-0", "mixer-cut");
    let dry = mixer(cx, &project);
    assert!(dry.channels[0].post.is_empty());
    let base = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let capture = root.join("mono.pcm");
    let pass = Performance::start(&shell, &mut view, &capture);
    insertion::command(&mut view, "mixer-chain-0-post", "mixer-paste");
    let wet = mixer(cx, &project);
    assert_eq!(wet.channels[0].post.len(), 1);
    assert_history(cx, &project, true, Some("Paste Project Effect"));
    let first = occupied::settled_frame(&pass, &mut view, base + 1, 1);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), dry);
    let undo = occupied::settled_frame(&pass, &mut view, base + 2, 2);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), wet);
    let redo = occupied::settled_frame(&pass, &mut view, base + 3, 3);
    pass.finish(&mut view, 5.1);
    let bytes = fs::read(capture).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 48000);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let mono = [FRAC_PI_8.cos(), FRAC_PI_8.sin()];
    let stereo = [0.5 * FRAC_1_SQRT_2, 0.25 * FRAC_1_SQRT_2];
    for (start, expected) in [
        (first - 2400, mono),
        (first + 1200, stereo),
        (undo + 1200, mono),
        (redo + 1200, stereo),
    ] {
        for frame in start..start + 1024 {
            for (lane, gain) in expected.into_iter().enumerate() {
                let i = 16 + frame * 16 + lane * 8;
                let value = f64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
                assert!(
                    (value - 0.25 * gain).abs() < 1e-5,
                    "frame {frame}, lane {lane}: {value} for {gain}"
                );
            }
        }
    }
}
