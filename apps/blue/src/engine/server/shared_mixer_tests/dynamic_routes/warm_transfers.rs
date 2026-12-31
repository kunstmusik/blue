//! The right output has no direct input. Only the retained delay's
//! cross-feedback can keep it sounding during a transfer.
use super::*;

const INPUT: f64 = 0.125;
const STEP: f64 = 0.75;

fn held() -> ProjectDocument {
    let xml = include_str!("../../../../../../../rust/fixtures/live-delay.blue");
    let (first, tail) = xml.split_once("</effect>").unwrap();
    let (_, rest) = tail.split_once("</effectsChain>").unwrap();
    let mut xml = format!("{first}</effect></effectsChain>{rest}");
    // A 750 Hz pilot has one period per block and fifteen per delay.
    // Only the left input is excited, then both inputs fall silent.
    let body = xml.find("<instrumentText>").unwrap() + "<instrumentText>".len();
    xml.replace_range(
        body..xml.find("</instrumentText>").unwrap(),
        "aPilot poscil p4 * 0.125, 750\naLeft = p4 + aPilot\nblueMixerOut aLeft, aPilot * 0",
    );
    let notes = xml.find("<score>i1").unwrap() + "<score>".len();
    xml.replace_range(
        notes..xml.find("</score>").unwrap(),
        "i1 0 6.75 0.125\ni1 6.75 1.25 0",
    );
    load(
        &xml.replace("<csoundBeats>6", "<csoundBeats>8"),
        "warm-desktop",
    )
}

fn transfer(target: &str, channel: &str, tap: MixerTap, index: usize) -> MixerEdit {
    MixerEdit::MoveEntryTo {
        target: target.into(),
        channel: channel.into(),
        tap,
        index,
    }
}

fn update(history: &mut ProjectHistory, delay: &str, stage: usize) {
    let channels = history.document().mixer_snapshot().channels;
    let source = &channels[0].id;
    let sub = &channels[1].id;
    let edit = match stage {
        0 => MixerEdit::AddSubchannel {},
        1 => MixerEdit::SetChannelLevel {
            target: sub.clone(),
            level: -6.,
        },
        2 => MixerEdit::AddSend {
            channel: source.clone(),
            tap: MixerTap::Post,
            destination: sub.clone(),
        },
        3 => transfer(delay, source, MixerTap::Post, 1),
        4 => MixerEdit::MoveEntry {
            target: delay.into(),
            tap: MixerTap::Post,
            index: 0,
        },
        5 => transfer(delay, sub, MixerTap::Pre, 0),
        6 | 7 => {
            history.travel(stage == 7).unwrap().unwrap();
            return;
        }
        _ => unreachable!(),
    };
    let label = edit.label();
    let op = ProjectOperation::Mixer(history.document().mixer_patch(edit));
    history.perform(op, label, &[], None).unwrap().unwrap();
}

fn check_owner(history: &ProjectHistory, delay: &str, stage: usize) {
    let channels = history.document().mixer_snapshot().channels;
    let entry = match stage {
        0..=2 => &channels[2].post[0],
        3 => &channels[0].post[1],
        4 | 6 => &channels[0].post[0],
        5 | 7 => &channels[1].pre[0],
        _ => unreachable!(),
    };
    assert_eq!(entry.id, delay);
    assert_eq!(
        channels
            .iter()
            .flat_map(|c| c.pre.iter().chain(&c.post))
            .filter(|item| item.id == delay)
            .count(),
        1
    );
}

#[test]
fn admitted_transfer_rejects_an_absent_subchannel_without_losing_redo() {
    let mut history = ProjectHistory::new(held());
    let doc = history.document();
    let (_, request) = built(doc, false);
    assert_dynamic(&request);
    let Some(MixerStartup::Routing(startup, ..)) = &request.mixer else {
        unreachable!()
    };
    assert_eq!(
        startup.dynamic_owners().unwrap().cold_placements(),
        &[(startup.initial().processors[0].key.clone(), 3, 0)]
    );
    let delay = &startup.initial().processors[0].key;
    for i in 0..=6 {
        update(&mut history, delay, i);
        check_owner(&history, delay, i);
    }
    let revision = history.document().revision();
    let redo = history.redo_label().unwrap();
    let invalid = transfer(delay, "absent", MixerTap::Pre, 0);
    let op = ProjectOperation::Mixer(history.document().mixer_patch(invalid));
    assert!(history.perform(op, "Move effect", &[], None).is_err());
    assert_eq!(history.document().revision(), revision);
    assert_eq!(history.redo_label(), Some(redo));
    check_owner(&history, delay, 6);
    update(&mut history, delay, 7);
    check_owner(&history, delay, 7);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced file capture only"]
fn ringing_delay_moves_across_send_to_subchannel_and_back_without_reset() {
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("transfer.pcm"));
    let mut history = ProjectHistory::new(held());
    let doc = history.document();
    let delay = doc.mixer_snapshot().channels[1].post[0].id.clone();
    let request = play_as_workbench(
        &mut player,
        doc,
        PlaybackSnapshot::for_test(doc.clone(), false),
    );
    assert_dynamic(&request);
    let mut stage = 0;
    let mut run = None;
    let stereo = perform_stereo(&mut player, request, |player, elapsed| {
        if stage == 8 || elapsed < STEP * (stage + 1) as f64 {
            return;
        }
        let server = player.server.as_ref().unwrap();
        let token = server.token();
        let (first, epoch) = run.get_or_insert_with(|| (token.clone(), server.latest.epoch));
        assert!(Arc::ptr_eq(first, &token));
        assert_eq!(*epoch, server.latest.epoch);
        update(&mut history, &delay, stage);
        check_owner(&history, &delay, stage);
        let live = history.live_change(stage == 6).unwrap();
        assert_eq!(
            player.reconcile(Some((history.document(), live))),
            None,
            "stage {stage}: {}",
            player.messages()
        );
        stage += 1;
    });
    assert_eq!(stage, 8);
    let messages = player.messages().to_lowercase();
    assert!(
        !messages.contains("using ordinary mixer playback") && !messages.contains("next play"),
        "{messages}"
    );

    // Steady left echo is 1 + 1/4 + ... = 4/3 of its input. Every
    // second feedback traversal feeds the right side at half that gain.
    let sub = gain(-6.);
    let sum = 1. + sub;
    let paths = [
        (1., 1.),
        (1., 1.),
        (1., 1.),
        (sum, sum),
        (sum, 1.),  // Source Post, after the Send
        (sum, sum), // Same site, before the Send
        (sum, sub),
        (sum, sum),
        (sum, sub), // Subchannel Pre, Undo, Redo
    ];
    for (i, (dry, wet)) in paths.into_iter().enumerate() {
        for (lane, scale) in [dry + 4. * wet / 3., 2. * wet / 3.].into_iter().enumerate() {
            let samples = window(&stereo[lane], STEP * i as f64 + 0.5, 0.125);
            close(
                samples.iter().sum::<f64>() / samples.len() as f64,
                INPUT * scale,
            );
            close(tone(samples, 750.), INPUT * scale * 0.125);
        }
    }
    // A reset loses at least 80 ms on the right, longer than the 10 ms
    // output smoothing. Check every sample across every handoff, and
    // separately confirm ringing followed by decay after the source ends.
    let right = &stereo[1];
    assert!(window(right, 0.5, 6.25).iter().all(|v| *v > 0.02));
    assert!(window(right, 6.76, 0.05).iter().all(|v| *v > 0.01));
    assert!(window(right, 7.75, 0.125).iter().all(|v| v.abs() < 1e-6));
}

#[test]
fn moving_before_admission_waits_for_the_negotiated_owner() {
    for (fallback, abandon) in [(false, false), (true, false), (false, true)] {
        let mut history = ProjectHistory::new(held());
        let doc = history.document();
        let (mut player, request) = built(doc, false);
        assert_dynamic(&request);
        let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let edit = transfer(&master.post[0].id, &source.id, MixerTap::Post, 0);
        let op = ProjectOperation::Mixer(doc.mixer_patch(edit));
        history
            .perform(op, "Move effect", &[], None)
            .unwrap()
            .unwrap();
        let kind = history.live_change(false).unwrap();
        assert_eq!(kind, LiveEdit::MixerStructure);
        assert_eq!(player.reconcile(Some((history.document(), kind))), None);
        let queue = request.queue;
        assert!(queue.take_notice().is_none());
        if abandon {
            queue.abandon_mixer();
            assert!(queue.take_notice().unwrap().contains("next Play"));
            assert!(!queue.has_pending());
            continue;
        }
        let startup = request.mixer.unwrap();
        let MixerStartup::Routing(_, Some(fixed), _) = &startup else {
            unreachable!()
        };
        if fallback {
            queue.activate_mixer(&MixerStartup::Effects(fixed.clone()));
            assert!(queue.take_notice().unwrap().contains("next Play"));
        } else {
            queue.activate_mixer(&startup);
            assert!(queue.take_notice().is_none());
        }
        let receipts =
            queue.acknowledge_transfer(&request.plan, &player.log, fallback.then_some(fixed));
        let revision = history.document().revision();
        if fallback {
            assert!(receipts.is_empty());
            assert!(player.log.lock().unwrap().shown().is_none());
            assert!(queue.take_notice().unwrap().contains("was not applied"));
        } else {
            assert_eq!(receipts, [revision]);
            assert!(queue.take_notice().is_none());
            let log = player.log.lock().unwrap();
            let status = log.shown().unwrap();
            assert!(
                status.contains(&format!(
                    "Live mixer revision {revision} · audible revision 1"
                )),
                "{status}"
            );
            assert!(!status.contains("next Play"));
        }
    }
}
