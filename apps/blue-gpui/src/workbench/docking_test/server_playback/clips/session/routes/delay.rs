//! A saved Pre delay on a Subchannel belongs to the stock launcher Mixer.
use super::*;
use crate::test_support::saved_shared_send;
use blue_data::project::EffectEdit;

const DELAY: &str = "aout1 delay ain1 * 0.125, 0.013\naout2 delay ain2 * -0.25, 0.019";

fn saved_delay() -> String {
    // A single attack rises well above the settled right channel even during
    // bypass. Keep the two simultaneous markers within the capture range.
    let voices = routed_voices().replace("aAttack linseg 0.03", "aAttack linseg 0.5");
    let xml = saved_shared_send(&voices, MixerTap::Post);
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "delay.blue", "delay").ok);
    let patch = doc.mixer_patch(MixerEdit::AddEffect {
        channel: doc.mixer_snapshot().channels[1].id.clone(),
        tap: MixerTap::Pre,
        edits: vec![EffectEdit::Definition {
            name: "Stereo delay".into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: DELAY.into(),
            comments: String::new(),
        }],
    });
    doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn measure(
    witness: &mut Witness<'_>,
    cx: &mut VisualTestContext,
    label: &str,
    amount: f64,
    bypass: bool,
    deferred: bool,
) {
    let start = fs::metadata(witness.path).map_or(0, |m| m.len());
    let deadline = Instant::now() + Duration::from_secs(6);
    while fs::metadata(witness.path).map_or(0, |m| m.len()) < start + (4 * WINDOW * 16) as u64 {
        drive(cx);
        assert!(Instant::now() < deadline, "{label}: capture stalled");
    }
    cx.update(|_, cx| {
        let player = witness.player.read(cx);
        let status = player.clips_status().unwrap();
        assert_eq!(status.run, witness.run, "{label}");
        assert_eq!(HeldClip::observe(status), witness.held, "{label}");
        let log = player.messages();
        assert!(player.active() && !player.failed, "{label}: {log}");
        assert_eq!(
            log.contains("turn Project Audio off") || log.contains("next Play"),
            deferred,
            "{label}: {log}"
        );
    });
    if let Some((token, beat)) = witness.score {
        let next = witness.playing_score(cx);
        assert_eq!(token, next.0);
        assert!(next.1 > beat, "{label}: Score stopped advancing");
        witness.score = Some(next);
    }
    let bytes = fs::read(witness.path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        RATE as u32
    );
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let frames = bytes[16..].as_chunks::<16>().0;
    let launch = witness.held.activation.0 as usize;
    // No clipping or second attack, including the ramps excluded below.
    let right = |f: &[u8; 16]| f64::from_le_bytes(f[8..].try_into().unwrap());
    assert!(frames[launch..launch + 64].iter().any(|f| right(f) > 0.4));
    assert!(
        frames[launch + RATE / 20..]
            .iter()
            .all(|f| right(f).abs() < 0.15),
        "{label}: another attack"
    );
    // Both Clips start together. The Score joins without taking either Track.
    // Compare each sample to a dry oscillator sum and a separately delayed
    // copy. Subchannel and Master each have their own -6 dB fader.
    let gain = 10_f64.powf(-6. / 20.);
    let source = |frame: usize| {
        let t = std::f64::consts::TAU * (frame - launch) as f64 / RATE as f64;
        0.12 * ((TONES[0] * t).sin() + (TONES[1] * t).sin())
    };
    // The tones share a 1600-frame period. A settled comparison alone
    // cannot rule out a delay one full period too long. Check both first
    // arrivals, including the right channel's original attack envelope.
    for (i, frame) in frames[launch..launch + 1024].iter().enumerate() {
        let dry = |offset: usize, scale: f64| {
            let attack = if scale == 0.5 {
                (1. - offset as f64 / (0.02 * RATE as f64)).max(0.)
            } else {
                0.
            };
            source(launch + offset) * scale + attack
        };
        let left = f64::from_le_bytes(frame[..8].try_into().unwrap());
        for (sample, scale, lag, wet) in [(left, 1., 624, 0.125), (right(frame), 0.5, 912, -0.25)] {
            let delayed = i.checked_sub(lag).map_or(0., |n| dry(n, scale));
            let expected = gain * (dry(i, scale) + 0.375 * gain * wet * delayed);
            assert!(
                (sample - expected).abs() < 0.0002,
                "initial delay {lag}, frame {i}: {sample} vs {expected}"
            );
        }
    }
    let first = frames.len() - WINDOW;
    for (idx, f) in frames[first..].iter().enumerate() {
        let frame = first + idx;
        let left = f64::from_le_bytes(f[..8].try_into().unwrap());
        for (sample, scale, lag, wet) in [(left, 1., 624, 0.125), (right(f), 0.5, 912, -0.25)] {
            let dry = source(frame);
            let effect = if bypass {
                dry
            } else {
                wet * source(frame - lag)
            };
            let expected = scale * gain * (dry + amount * gain * effect);
            assert!(
                (sample - expected).abs() < 0.0001,
                "{label}, frame {frame}, delay {lag}: {sample} vs {expected}"
            );
        }
    }
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn saved_post_send_into_subchannel_delay_keeps_the_compiled_mix(cx: &mut TestAppContext) {
    let (dir, _, input) = editable(&saved_delay());
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("stock-delay.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let (project, lease) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected project")
        };
        (
            project.clone(),
            player
                .read(cx)
                .clips_status()
                .unwrap()
                .input
                .lease()
                .unwrap(),
        )
    });
    let (send, effect, master, revision) = cx.update(|_, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        assert_eq!(room.pre[0].name, "Stereo delay");
        let entry = &source.post[0];
        let send = entry.send.as_ref().unwrap();
        assert_eq!(send.destination.as_ref(), Some(&room.id));
        assert_eq!(send.amount, 0.375);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_err());
        assert!(
            doc.prepare_shared_cold_mixer_routing(&score, &plan)
                .is_err()
        );
        (
            (entry.id.clone(), send.parameter_id.clone()),
            room.pre[0].id.clone(),
            master.id,
            doc.revision(),
        )
    });
    measure(&mut witness, cx, "saved", 0.375, false, false);
    let values = |amount| vec![(send.0.clone(), send.1.clone(), amount)];
    let preview = cx.update(|_, cx| {
        let doc = project.read(cx).history().unwrap().document();
        player
            .read(cx)
            .preview(doc.document_id(), revision, values(0.375))
            .unwrap()
    });
    assert!(preview.update(values(0.875)));
    measure(&mut witness, cx, "preview", 0.875, false, false);
    drop(preview);
    measure(&mut witness, cx, "cancel", 0.375, false, false);
    apply(&shell, cx, |doc| {
        assert_eq!(doc.revision(), revision);
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetSendAmount {
            target: send.0.clone(),
            amount: 0.625,
        }))
        .into()
    });
    measure(&mut witness, cx, "commit", 0.625, false, false);
    apply(&shell, cx, |_| Command::Undo);
    measure(&mut witness, cx, "undo", 0.375, false, false);
    join(&shell, &player, cx);
    witness.begin_score(cx);
    measure(&mut witness, cx, "join", 0.375, false, false);
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetEntryEnabled {
            target: effect,
            enabled: false,
        }))
        .into()
    });
    measure(&mut witness, cx, "bypass", 0.375, true, false);
    apply(&shell, cx, |_| Command::Undo);
    measure(&mut witness, cx, "restore", 0.375, false, false);
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetSendDestination {
            target: send.0,
            destination: master.clone(),
        }))
        .into()
    });
    measure(&mut witness, cx, "retarget deferred", 0.375, false, true);
    cx.update(|_, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let source = &doc.mixer_snapshot().channels[0];
        assert_eq!(
            source.post[0].send.as_ref().unwrap().destination.as_ref(),
            Some(&master)
        );
    });
    click_transport(cx, "blue-audio");
    witness.await_retirement(cx, &lease);
}
