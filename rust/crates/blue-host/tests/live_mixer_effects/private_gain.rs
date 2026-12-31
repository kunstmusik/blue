use super::super::{capture_config, edit, master_windows, verify_held_gain};
use blue_data::project::{EffectEdit, MixerEdit, ProjectDocument, ProjectOpcodeEdit};
use blue_host::engine::EngineSession;
use std::sync::{Arc, atomic::AtomicU32};

const STUDY: &str = include_str!("../../../../fixtures/live-private-gain.blue");

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn held_voice_follows_private_gain_body_without_a_restart() {
    check_held_voice(false);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn routed_held_voice_follows_private_gain_body_without_a_restart() {
    check_held_voice(true);
}

fn check_held_voice(use_routes: bool) {
    let (_dir, capture, config) = capture_config("private-gain");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(STUDY, "study.blue", "private-gain").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let target = fixed.initial().processors[0].key.clone();
    let id = doc.effect_opcode_state(&target).unwrap().opcodes[0]
        .id
        .clone();
    let change = |expression: &str| MixerEdit::EditEffect {
        target: target.clone(),
        edits: vec![EffectEdit::Opcode {
            edit: ProjectOpcodeEdit::Edit {
                id: id.clone(),
                code: Some(format!("aValue xin\nxout aValue * {expression}")),
                name: None,
                inputs: None,
                out_types: None,
                comments: None,
            },
        }],
    };
    let routed = use_routes.then(|| doc.prepare_live_mixer_routing(&plan).unwrap());
    let mut run = if let Some(startup) = &routed {
        EngineSession::start_live_routing(config, &plan, startup, 1).unwrap()
    } else {
        EngineSession::start_live_mixer(config, &plan, &fixed, 1).unwrap()
    };
    let pass = run.state().unwrap().pass_id.unwrap();
    let launch = run.launch_name().to_owned();
    let mut windows = vec![(master_windows(&mut run, 0), [0.5, 0.25])];
    let adopt = |run: &mut EngineSession, doc: &ProjectDocument, value: f64| {
        let receipt = if let Some(startup) = &routed {
            let candidate = doc.live_mixer_routing_update(startup).unwrap();
            assert!(!candidate.retain_effect());
            run.publish_current_routing_and_effect(
                candidate,
                Arc::new(AtomicU32::new(doc.revision())),
            )
        } else {
            run.publish_mixer(doc.revision(), doc.live_mixer_candidate(&fixed).unwrap())
        }
        .unwrap()
        .unwrap();
        assert_eq!(receipt.revision, doc.revision());
        assert_eq!(run.state().unwrap().pass_id, Some(pass));
        assert_eq!(run.launch_name(), launch);
        (
            master_windows(run, receipt.sample_frame),
            [value, value * 0.5],
        )
    };
    let changed = edit(&mut doc, change("0.25"));
    windows.push(adopt(&mut run, &doc, 0.25));
    let redo = doc.replay(&changed.inverse).unwrap();
    windows.push(adopt(&mut run, &doc, 0.5));
    doc.replay(&redo.inverse).unwrap();
    windows.push(adopt(&mut run, &doc, 0.25));
    edit(&mut doc, change("0.25 + 0.1"));
    assert!(doc.live_mixer_candidate(&fixed).is_err());
    if let Some(startup) = &routed {
        let retained = doc.live_mixer_routing_update(startup).unwrap();
        assert!(retained.retain_effect());
        assert!(
            run.publish_current_routing_and_effect(
                retained,
                Arc::new(AtomicU32::new(doc.revision()))
            )
            .unwrap()
            .is_none()
        );
    }
    let frame = run.state().unwrap().sample_frames;
    windows.push((master_windows(&mut run, frame), [0.25, 0.125]));
    edit(&mut doc, change("0.75"));
    windows.push(adopt(&mut run, &doc, 0.75));
    run.stop().unwrap();
    verify_held_gain(&std::fs::read(capture).unwrap(), windows);
}
