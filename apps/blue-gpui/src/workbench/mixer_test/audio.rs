use super::{ProjectEditor, STUDY, assert_history, click, key, project_key, setup_with_xml};
use crate::{engine::Player, history::ProjectHistory};
use blue_data::project::{ChangeKind, MixerEdit, ProjectDocument, ProjectOperation};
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
    let render = |csd: &str, duration| {
        assert!(csd.lines().any(|line| line == "t 0 120.0"));
        Wave::render(csd, duration)
    };
    let baseline = render(&disk_csd(cx), 0.5);
    assert!((1470..=1480).contains(&baseline.peak()), "{baseline:?}");

    // Solo excludes the dry path while leaving the incoming send audible.
    click(&mut view, "mixer-solo-1");
    assert_history(cx, &project, true, Some("Solo Channel"));
    let wet_csd = disk_csd(cx);
    let wet = render(&wet_csd, 0.5);
    assert!((488..=497).contains(&wet.peak()), "{wet:?}");

    click(&mut view, "mixer-mute-1");
    let muted_solo_csd = disk_csd(cx);
    assert_eq!(render(&muted_solo_csd, 0.5).peak(), 0, "muted solo");
    project_key(&mut view, "alt-z");
    assert_eq!(disk_csd(cx), wet_csd);
    project_key(&mut view, "alt-shift-z");
    assert_eq!(disk_csd(cx), muted_solo_csd);
    project_key(&mut view, "alt-z");

    // Master mute must silence the same wet path with the return unmuted.
    click(&mut view, "mixer-mute-2");
    assert_eq!(render(&disk_csd(cx), 0.5).peak(), 0, "Master mute");
    project_key(&mut view, "alt-z");
    assert_eq!(disk_csd(cx), wet_csd);

    click(&mut view, "mixer-extra-render-time");
    view.simulate_input("0.75");
    view.run_until_parked();
    key(&mut view, "enter");
    assert_history(cx, &project, true, Some("Set Extra Render Time"));
    let tail_csd = disk_csd(cx);
    let tail = render(&tail_csd, 0.875);
    assert_eq!(tail.peak(), wet.peak());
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
    assert_eq!(render(&reopened_csd, 0.875), tail);

    // Bypass restores the instrument's unscaled direct output even when
    // Master is muted and a tail duration is still stored in the project.
    click(&mut view, "mixer-mute-2");
    click(&mut view, "mixer-enabled");
    assert_history(cx, &project, true, Some("Disable Mixer"));
    let bypass = render(&disk_csd(cx), 0.5);
    assert!((5238..=5248).contains(&bypass.peak()), "{bypass:?}");
}

#[test]
#[ignore = "requires the current Blue Engine with Csound 7, temporary WAV files only"]
fn offline_mixer_level_attenuates_the_source_and_survives_reload() {
    // One dry source with no sends, routed through the fixture's constant
    // Master inserts. The fader is the only change between the first two renders.
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(STUDY, "mixer level study", "mixer-level").ok);
    let source = doc
        .mixer_snapshot()
        .channels
        .into_iter()
        .find(|channel| channel.name == "1")
        .unwrap();
    assert_eq!(source.level, 0.0);
    assert!(!source.muted);
    let mut history = ProjectHistory::new(doc);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixer-level.blue");
    let render_saved = |history: &ProjectHistory| {
        let doc = history.document();
        let csd = doc.to_disk_csd().unwrap();
        // The study's render span is one beat at 60 BPM, even though
        // its tone lasts only half a beat.
        let before = Wave::render(&csd, 1.0);
        let xml = doc.project().unwrap().save_xml();
        std::fs::write(&path, &xml).unwrap();
        let reopened = ProjectEditor::open(path.clone(), true);
        let doc = reopened.history().unwrap().document();
        assert_eq!(doc.project().unwrap().save_xml(), xml);
        let reopened_csd = doc.to_disk_csd().unwrap();
        assert_eq!(reopened_csd, csd);
        assert_eq!(Wave::render(&reopened_csd, 1.0), before);
        before
    };
    assert!(!history.dirty());
    let unity = render_saved(&history);
    let unity_csd = history.document().to_disk_csd().unwrap();
    assert!(
        unity.peaks.iter().all(|peak| (982..=984).contains(peak)),
        "{unity:?}"
    );

    let edit = MixerEdit::SetChannelLevel {
        target: source.id.clone(),
        level: -12.0,
    };
    let label = edit.label();
    let patch = history.document().mixer_patch(edit);
    assert!(matches!(
        history
            .perform(ProjectOperation::Mixer(patch), label, &[], None)
            .unwrap(),
        Some(ChangeKind::Mixer)
    ));
    assert!(history.dirty());
    assert_eq!(history.undo_label(), Some("Set Channel Level"));
    let attenuated = render_saved(&history);
    let attenuated_csd = history.document().to_disk_csd().unwrap();
    let expected = 10_f64.powf(-12.0 / 20.0);
    for (channel, (unity_peak, attenuated_peak)) in
        unity.peaks.into_iter().zip(attenuated.peaks).enumerate()
    {
        let unity_peak = f64::from(unity_peak);
        let ratio = f64::from(attenuated_peak) / unity_peak;
        eprintln!(
            "Source output {channel}, unity {unity_peak}, -12 dB {attenuated_peak}, ratio {ratio}"
        );
        // Allow one 16-bit PCM count of error in each peak. Propagating both
        // errors through the ratio gives about 0.00128 at this fixture's amplitude.
        let tolerance = (1.0 + expected) / unity_peak;
        assert!(
            (ratio - expected).abs() <= tolerance,
            "channel {channel}: {ratio} vs {expected}"
        );
    }

    history.mark_saved(history.state());
    assert!(!history.dirty());
    history.travel(false).unwrap().unwrap();
    assert!(history.dirty());
    assert_eq!(history.document().to_disk_csd().unwrap(), unity_csd);
    history.travel(true).unwrap().unwrap();
    assert!(!history.dirty());
    assert_eq!(history.document().to_disk_csd().unwrap(), attenuated_csd);

    let mute = MixerEdit::SetChannelGates {
        target: source.id,
        muted: Some(true),
        solo: None,
    };
    let label = mute.label();
    let patch = history.document().mixer_patch(mute);
    history
        .perform(ProjectOperation::Mixer(patch), label, &[], None)
        .unwrap()
        .unwrap();
    assert_eq!(render_saved(&history).peaks, [0, 0]);
}

#[derive(Debug, PartialEq, Eq)]
struct Wave {
    frames: usize,
    peaks: [u16; 2],
}

impl Wave {
    fn peak(&self) -> u16 {
        self.peaks[0].max(self.peaks[1])
    }

    fn render(csd: &str, duration: f64) -> Self {
        let frames = render_pcm::<2>(csd, duration);
        let mut peaks = [0; 2];
        for frame in &frames {
            for (peak, sample) in peaks.iter_mut().zip(frame) {
                *peak = (*peak).max(sample.unsigned_abs());
            }
        }
        Self {
            frames: frames.len(),
            peaks,
        }
    }

    fn assert_duration(frames: usize, seconds: f64) {
        let expected = seconds * f64::from(SAMPLE_RATE);
        assert!(
            (frames as f64 - expected).abs() <= 1.0,
            "expected {expected} frames for {seconds} s, got {frames}"
        );
    }
}

/// Read only the format explicitly requested from the engine. Measure duration
/// to one frame for the disk fixtures that use one frame per control period.
pub(super) fn render_pcm<const N: usize>(csd: &str, duration: f64) -> Vec<[i16; N]> {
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
                assert_eq!(u16::from_le_bytes(body[..2].try_into().unwrap()), 1, "PCM");
                assert_eq!(
                    u16::from_le_bytes(body[2..4].try_into().unwrap()) as usize,
                    N
                );
                assert_eq!(&body[4..8], &SAMPLE_RATE.to_le_bytes());
                assert_eq!(
                    u16::from_le_bytes(body[12..14].try_into().unwrap()) as usize,
                    N * 2
                );
                assert_eq!(&body[14..16], &[16, 0]);
                format_checked = true;
            }
            b"data" => {
                assert!(format_checked, "WAV format chunk must precede data");
                assert_eq!(body.len() % (N * 2), 0, "incomplete PCM frame");
                let frames = body.len() / (N * 2);
                Wave::assert_duration(frames, duration);
                return body
                    .chunks_exact(2 * N)
                    .map(|frame| {
                        std::array::from_fn(|i| {
                            i16::from_le_bytes([frame[2 * i], frame[2 * i + 1]])
                        })
                    })
                    .collect();
            }
            _ => {}
        }
        chunks = &rest[size % 2..];
    }
    panic!("WAV file has no sample data");
}
