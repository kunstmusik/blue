//! Independent Clip voices enter opposite lanes. Only the main signal
//! crosses the compiled panner. Both taps feed the new Subchannel.
use super::*;
use blue_data::project::MixerPanControl;

type Matrix = [[f64; 2]; 2];

#[gpui::test]
#[ignore = "requires Blue Engine shared routing and paced null PCM"]
fn shared_stereo_width_and_subchannel_balance_keep_both_taps(cx: &mut TestAppContext) {
    // At -6 dB the linear law maps width 0.5 to positions 0.25 and 0.75.
    exercise(
        cx,
        -6,
        false,
        "<stereoPanMode>stereoPan</stereoPanMode><panWidth>0.5</panWidth>",
        [[0.75, 0.25], [0.25, 0.75]],
    );
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing and paced null PCM"]
fn shared_dual_pan_and_boost_keep_both_taps(cx: &mut TestAppContext) {
    let boost = 10_f64.powf(3. / 20.);
    exercise(
        cx,
        -3,
        true,
        "<stereoPanMode>dualPan</stereoPanMode><dualPanLeft>1</dualPanLeft><dualPanRight>0</dualPanRight>",
        [[0., boost], [boost, 0.]],
    );
}

fn exercise(cx: &mut TestAppContext, law: i32, boost: bool, settings: &str, matrix: Matrix) {
    let xml = dry_score_and_clips()
        .replace("60 220 0.12", "60 448 0.12")
        .replace("60 880 0.12", "60 712 0.08")
        .replace(
            "blueMixerOut aTone, aTone",
            "iLeft = (p4 == 448 ? 1 : 0)\nblueMixerOut aTone * iLeft, aTone * (1 - iLeft)",
        )
        .replace(
            r#"panningEnabled="false""#,
            &format!(r#"panningEnabled="true" panLawDb="{law}" panOffCenterBoost="{boost}""#),
        )
        .replacen(
            "<level>0</level>",
            &format!("<level>-6</level>{settings}"),
            1,
        );
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("panning.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let witness = Witness::new(cx, &pcm, &player, true);
    let gain = 10_f64.powf(-6. / 20.);
    let measure = |cx: &mut VisualTestContext, label: &str, taps: f64, balance: [f64; 2]| {
        let start = fs::metadata(&pcm).unwrap().len();
        let deadline = Instant::now() + Duration::from_secs(5);
        while fs::metadata(&pcm).unwrap().len() < start + (16 * RATE / 2) as u64 {
            drive(cx);
            assert!(Instant::now() < deadline, "{label}: stalled capture");
        }
        cx.update(|_, cx| {
            let owner = player.read(cx);
            let status = owner.clips_status().unwrap();
            assert_eq!(status.run, witness.run);
            assert_eq!(HeldClip::observe(status), witness.held);
            assert!(
                !owner.failed
                    && !owner.messages().contains("next Play")
                    && !owner.messages().contains("turn Project Audio off"),
                "{label}: {}",
                owner.messages()
            );
        });
        check_stereo(
            &pcm,
            witness.held.activation.0,
            label,
            matrix,
            gain,
            taps,
            balance,
        );
    };
    let center = [1., 1.];
    measure(cx, "compiled", 0., center);
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSubchannel {})).into()
    });
    measure(cx, "empty Subchannel", 0., center);
    for tap in [MixerTap::Post, MixerTap::Pre] {
        apply(&shell, cx, |doc| {
            let strips = doc.mixer_snapshot().channels;
            ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSend {
                channel: strips[0].id.clone(),
                tap,
                destination: strips[1].id.clone(),
            }))
            .into()
        });
        if tap == MixerTap::Post {
            measure(cx, "Post only", gain, center);
        }
    }
    let both = 1. + gain;
    measure(cx, "Pre and Post", both, center);
    let (preview, right, room) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        let doc = project.read(cx).document().unwrap();
        let room = doc.mixer_snapshot().channels[1].id.clone();
        let parameter = doc
            .mixer_control_parameter_id(&room, Some(MixerPanControl::Position))
            .unwrap();
        let target = |v| vec![(room.clone(), parameter.to_owned(), v)];
        let preview = player
            .read(cx)
            .preview(doc.document_id(), doc.revision(), target(0.5))
            .unwrap();
        (preview, target(1.), room)
    });
    assert!(preview.update(right));
    measure(cx, "preview right", both, [0., 1.]);
    drop(preview);
    measure(cx, "cancel", both, center);
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetPanValue {
            target: room,
            control: MixerPanControl::Position,
            value: 0.25,
        }))
        .into()
    });
    measure(cx, "quarter", both, [1., 0.5]);
    apply(&shell, cx, |_| Command::Undo);
    measure(cx, "Undo", both, center);
    apply(&shell, cx, |_| Command::Redo);
    measure(cx, "Redo", both, [1., 0.5]);
    stop(&shell, &player, cx);
}

fn check_stereo(
    path: &Path,
    launch: u64,
    label: &str,
    matrix: Matrix,
    gain: f64,
    taps: f64,
    balance: [f64; 2],
) {
    let data = fs::read(path).unwrap();
    assert_eq!(&data[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(data[8..12].try_into().unwrap()),
        RATE as u32
    );
    assert_eq!(u32::from_le_bytes(data[12..16].try_into().unwrap()), 2);
    let frames = data[16..].as_chunks::<16>().0;
    // Same 125 ms window and tones as ordinary_pan. Anchor both inputs
    // to the scene activation, independent of any measured output.
    for (n, frame) in frames.iter().enumerate().skip(frames.len() - RATE / 8) {
        let angle = std::f64::consts::TAU * (n as u64 - launch) as f64 / RATE as f64;
        let input = [0.12 * (448. * angle).sin(), 0.08 * (712. * angle).sin()];
        for (lane, sample) in frame.as_chunks::<8>().0.iter().enumerate() {
            let [l, r] = matrix[lane];
            let main = gain * (l * input[0] + r * input[1]);
            let expected = gain * (main + taps * balance[lane] * input[lane]);
            let actual = f64::from_le_bytes(*sample);
            assert!(
                (actual - expected).abs() < 0.0001,
                "{label}, frame {n}, lane {lane}: {actual} vs {expected}"
            );
        }
    }
}
