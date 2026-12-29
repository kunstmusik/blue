//! An asymmetric insert and its independent copy on a held stereo Score.
use super::*;
use blue_data::project::EffectEdit;

fn change(history: &mut ProjectHistory, stage: usize, copy: &str) {
    if matches!(stage, 12 | 14 | 15) {
        history.travel(stage == 15).unwrap().unwrap();
        return;
    }
    let doc = history.document();
    let strips = doc.mixer_snapshot().channels;
    let source = &strips[0];
    let tap = MixerTap::Pre;
    let edit = match stage {
        0 | 1 => MixerEdit::AddSubchannel {},
        2 | 4 => MixerEdit::AddSend {
            channel: source.id.clone(),
            tap,
            destination: strips[stage / 2].id.clone(),
        },
        3 => MixerEdit::SetSendAmount {
            target: source.pre[0].id.clone(),
            amount: 0.25,
        },
        5 => MixerEdit::AddEffect {
            channel: source.id.clone(),
            tap,
            edits: vec![EffectEdit::Definition {
                name: "Stereo trim".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.25".into(),
                comments: String::new(),
            }],
        },
        6 => MixerEdit::MoveEntry {
            target: source.pre[2].id.clone(),
            tap,
            index: 0,
        },
        7 => MixerEdit::DuplicateEffect {
            target: source.pre[0].id.clone(),
        },
        // The insertion slot counts the copy before removal.
        8 => MixerEdit::MoveEntry {
            target: copy.into(),
            tap,
            index: 3,
        },
        9 | 10 => MixerEdit::MoveEntryTo {
            target: copy.into(),
            channel: strips[stage - 8].id.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
        11 => MixerEdit::SetEntryEnabled {
            target: copy.into(),
            enabled: false,
        },
        13 => MixerEdit::RemoveEntry {
            target: copy.into(),
        },
        _ => unreachable!(),
    };
    let label = edit.label();
    let action = ProjectOperation::Mixer(doc.mixer_patch(edit));
    history.perform(action, label, &[], None).unwrap().unwrap();
}

// Sends A and B carry 1/4 and unity respectively to distinct Subchannels.
// The first trim stays upstream of both Sends after stage 6.
fn scales(trim: f64) -> [f64; 17] {
    let single = 2.25 * trim;
    let twice = trim * trim;
    let b_trimmed = 1.25 * trim + twice;
    [
        1.,
        1.,
        1.,
        2.,
        1.25,
        2.25,
        trim + 1.25, // After both Sends
        single,      // Before both Sends
        2.25 * twice,
        0.25 * trim + 2. * twice, // Copy between Sends
        2. * trim + 0.25 * twice, // Copy on A
        b_trimmed,
        single, // Bypass only the copy
        b_trimmed,
        single, // Remove the copy
        b_trimmed,
        single,
    ]
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced file capture only"]
fn held_score_routes_independent_inserts_across_sends_and_subchannels_through_history() {
    const STEP: f64 = 0.625;
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("cold.pcm"));
    let mut history = ProjectHistory::new(study());
    let doc = history.document();
    let request = play_as_workbench(
        &mut player,
        doc,
        PlaybackSnapshot::for_test(doc.clone(), false),
    );
    assert_dynamic(&request);
    let Some(MixerStartup::Routing(layout, ..)) = &request.mixer else {
        unreachable!()
    };
    assert!(layout.dynamic_owners().unwrap().supports_cold_placements());
    let left = scales(0.5);
    let right = scales(0.25);
    let mut stage = 0;
    let mut run = None;
    let mut copy = String::new();
    let mut original = String::new();
    let stereo = perform_stereo(&mut player, request, |player, elapsed| {
        if stage + 1 == left.len() || elapsed < STEP * (stage + 1) as f64 {
            return;
        }
        let server = player.server.as_ref().unwrap();
        let token = server.token();
        let (first, epoch) = run.get_or_insert_with(|| (token.clone(), server.latest.epoch));
        assert!(Arc::ptr_eq(first, &token));
        assert_eq!(*epoch, server.latest.epoch);
        change(&mut history, stage, &copy);
        let strips = history.document().mixer_snapshot().channels;
        if stage == 5 {
            original = strips[0].pre[2].id.clone();
        }
        if stage >= 6 {
            assert_eq!(strips[0].pre[0].id, original);
        }
        match stage {
            7 => {
                copy = strips[0].pre[1].id.clone();
                assert_ne!(copy, original);
            }
            8 => assert_eq!(strips[0].pre[2].id, copy),
            9 => assert_eq!(strips[1].post[0].id, copy),
            10..=12 | 14 => assert_eq!(strips[2].post[0].id, copy),
            13 | 15 => assert!(strips[2].post.is_empty()),
            _ => {}
        }
        let edit = history.live_change(matches!(stage, 12 | 14)).unwrap();
        assert_eq!(
            player.reconcile(Some((history.document(), edit))),
            None,
            "stage {stage}: {}",
            player.messages()
        );
        stage += 1;
    });
    assert_eq!(stage + 1, left.len());
    let messages = player.messages().to_lowercase();
    for unexpected in [
        "using ordinary mixer playback",
        "next play",
        "was not applied",
    ] {
        assert!(!messages.contains(unexpected), "{messages}");
    }
    verify_stereo_windows(&stereo, [&left, &right], STEP, 0.375);
}
