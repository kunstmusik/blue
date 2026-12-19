use super::{ProjectEditor, STUDY, assert_history, click, key, project_key, setup_with_xml};
use crate::engine::Player;
use gpui_kit::{self as gpui, TestAppContext};

const SAMPLE_RATE: u32 = 44_100;

#[gpui::test]
#[ignore = "requires the current Blue Engine with Csound 7, temporary WAV files only"]
fn offline_mixer_gates_and_tempo_tail_survive_project_history(cx: &mut TestAppContext) {
    // A one-beat tone at 120 BPM. The source's pre-fader send contributes
    // half as much as its dry output. Both routes pass through the fixture's
    // existing 0.25 × 0.75 Master inserts.
    let xml = STUDY
        .replacen(
            "<score>",
            concat!(
                "<score><timeContext><tempoMap><enabled>true</enabled>",
                "<tempoPoint beat=\"0\" tempo=\"120\"/>",
                "</tempoMap></timeContext>"
            ),
            1,
        )
        .replace("i1 0 0.5", "i1 0 1")
        .replacen(
            r#"<effectsChain bin="pre"/>"#,
            concat!(
                r#"<effectsChain bin="pre"><send><sendChannel>Bus</sendChannel>"#,
                "<level>0.5</level><enabled>true</enabled></send></effectsChain>"
            ),
            1,
        );
    let (dir, _shell, project, mut view) = setup_with_xml(cx, &xml);
    let disk_csd = |cx: &TestAppContext| {
        cx.read(|cx| {
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .to_disk_csd()
                .unwrap()
        })
    };
    let baseline = Wave::render(&disk_csd(cx), 0.5);
    assert!((1470..=1480).contains(&baseline.peak), "{baseline:?}");

    // Solo excludes the dry path while leaving the incoming send audible.
    click(&mut view, "mixer-solo-1");
    assert_history(cx, &project, true, Some("Solo Channel"));
    let wet_csd = disk_csd(cx);
    let wet = Wave::render(&wet_csd, 0.5);
    assert!((488..=497).contains(&wet.peak), "{wet:?}");

    click(&mut view, "mixer-mute-1");
    let muted_solo_csd = disk_csd(cx);
    assert_eq!(Wave::render(&muted_solo_csd, 0.5).peak, 0, "muted solo");
    project_key(&mut view, "alt-z");
    assert_eq!(disk_csd(cx), wet_csd);
    project_key(&mut view, "alt-shift-z");
    assert_eq!(disk_csd(cx), muted_solo_csd);
    project_key(&mut view, "alt-z");

    // Master mute must silence the same wet path with the return unmuted.
    click(&mut view, "mixer-mute-2");
    assert_eq!(Wave::render(&disk_csd(cx), 0.5).peak, 0, "Master mute");
    project_key(&mut view, "alt-z");
    assert_eq!(disk_csd(cx), wet_csd);

    click(&mut view, "mixer-extra-render-time");
    view.simulate_input("0.75");
    view.run_until_parked();
    key(&mut view, "enter");
    assert_history(cx, &project, true, Some("Set Extra Render Time"));
    let tail_csd = disk_csd(cx);
    let tail = Wave::render(&tail_csd, 0.875);
    assert_eq!(tail.peak, wet.peak);
    Wave::assert_duration(tail.frames - wet.frames, 0.375);

    project_key(&mut view, "s");
    assert_history(cx, &project, false, Some("Set Extra Render Time"));
    let path = dir.path().join("score.blue");
    let saved_xml = std::fs::read_to_string(&path).unwrap();
    let reopened = ProjectEditor::open(path, true);
    let doc = reopened.history().unwrap().document();
    assert_eq!(doc.project().unwrap().save_xml(), saved_xml);
    let reopened_csd = doc.to_disk_csd().unwrap();
    assert_eq!(reopened_csd, tail_csd);
    assert_eq!(Wave::render(&reopened_csd, 0.875), tail);

    // Bypass restores the instrument's unscaled direct output even when
    // Master is muted and a tail duration is still stored in the project.
    click(&mut view, "mixer-mute-2");
    click(&mut view, "mixer-enabled");
    assert_history(cx, &project, true, Some("Disable Mixer"));
    let bypass = Wave::render(&disk_csd(cx), 0.5);
    assert!((5238..=5248).contains(&bypass.peak), "{bypass:?}");
}

#[derive(Debug, PartialEq, Eq)]
struct Wave {
    frames: usize,
    peak: u16,
}

impl Wave {
    fn render(csd: &str, duration: f64) -> Self {
        assert!(csd.lines().any(|line| line == "t 0 120.0"));
        // One frame per control period avoids rounding to a full audio block.
        assert!(csd.lines().any(|line| line == "ksmps=1"));
        let bytes = Player::render_test_wave(csd);
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        let mut chunks = &bytes[12..];
        let mut format_checked = false;
        while !chunks.is_empty() {
            let (header, rest) = chunks.split_at(8);
            let size = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
            let (body, rest) = rest.split_at(size);
            match &header[..4] {
                b"fmt " => {
                    assert_eq!(&body[..4], &[1, 0, 2, 0], "stereo PCM");
                    assert_eq!(&body[4..8], &SAMPLE_RATE.to_le_bytes());
                    assert_eq!(&body[12..16], &[4, 0, 16, 0], "16-bit PCM");
                    format_checked = true;
                }
                b"data" => {
                    assert!(format_checked, "WAV format chunk must precede data");
                    assert_eq!(body.len() % 4, 0, "incomplete stereo frame");
                    let wave = Self {
                        frames: body.len() / 4,
                        peak: body
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|v| i16::from_le_bytes(*v).unsigned_abs())
                            .max()
                            .unwrap(),
                    };
                    Self::assert_duration(wave.frames, duration);
                    return wave;
                }
                _ => {}
            }
            chunks = &rest[size % 2..];
        }
        panic!("WAV file has no sample data");
    }

    fn assert_duration(frames: usize, seconds: f64) {
        let expected = seconds * f64::from(SAMPLE_RATE);
        assert!(
            (frames as f64 - expected).abs() <= 1.0,
            "expected {expected} frames for {seconds} s, got {frames}"
        );
    }
}
