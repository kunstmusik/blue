//! A shared writer follows the launcher's parked or running project beat.
use super::*;
use crate::shared_mixer_routing::{launcher, track_xml};

#[test]
fn shared_gain_gate_keeps_the_linked_track_with_an_inherited_strip_name() {
    let mut doc = load(&track_xml(true, true), "shared-gain-track");
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let cold = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    let effect = automated(&doc, &manual_gain_study());
    paste(&mut doc, effect);
    let queued = doc
        .shared_live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    let track = &doc.mixer_snapshot().channels[0];
    assert_eq!(track.association, "second");
    edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: track.id.clone(),
            muted: Some(true),
            solo: None,
        },
    );
    let witness = doc
        .live_mixer_gates_with_inserted_gain(&cold, &plan)
        .unwrap();
    assert_eq!(witness.inserted_gain_gate_clock(), Some(true));
    assert!(witness.witnesses_queued_gain(&queued));
}

#[test]
fn shared_gain_keeps_authored_beats_across_a_cut_and_history_without_granting_writes() {
    let xml = launcher(1).replace("t 0 240", "t 0 120").replace(
        "</blueData>",
        "<renderStartTime>1</renderStartTime><renderEndTime>3</renderEndTime></blueData>",
    );
    let mut doc = load(&xml, "shared-cut");
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    assert_eq!((score.tempo[0].bpm, score.start_beat), (120., 1.));
    let cold = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    let project = |doc: &ProjectDocument| cold.project_shared_inserted_gain_automation(&plan, doc);
    assert!(project(&doc).is_none());
    let effect = automated(&doc, &manual_gain_study());
    let insert = paste(&mut doc, effect.clone());
    let xml = doc.project().unwrap().save_xml();
    let lane = project(&doc).unwrap();
    assert!(lane.uses_project_beats());
    assert_eq!(lane.automation.curve, EngineCurve::Linear);
    assert_eq!(lane.automation.points, [(0., 0.75), (4., 0.25)]);
    assert_eq!((lane.site, lane.before), (cold.post_site, 0));
    assert_eq!(
        lane.owner,
        doc.mixer_snapshot().channels.last().unwrap().post[0].id
    );
    assert_eq!(lane.manual_value, None);
    assert!(
        cold.dynamic_owners()
            .unwrap()
            .inserted_gain_automation()
            .is_none()
    );
    assert!(cold.state_with_inserted_gain(&plan, &doc).is_err());
    assert!(doc.live_mixer_routing_update(&cold).is_err());
    assert!(
        doc.live_mixer_routing_with_inserted_gain(&cold, &plan)
            .is_err()
    );
    let witness = doc
        .live_mixer_gates_with_inserted_gain(&cold, &plan)
        .unwrap();
    assert_eq!(witness.inserted_gain_gate_clock(), Some(true));
    assert!(witness.inserted_gain_automation().is_none());
    assert!(
        !cold
            .dynamic_owners()
            .unwrap()
            .matches_cold_inserts(&witness)
    );
    assert!(doc.live_mixer_inserted_gain_curve(&cold, &plan).is_err());
    assert!(doc.live_mixer_inserted_gain_mode(&cold, &plan).is_err());
    assert!(doc.live_mixer_inserted_gain_amount(&cold, &plan).is_err());
    let state = cold.installed_controls(&plan, &doc).unwrap();
    let id = lane.binding.parameter_id();
    assert!(state.manual_gain_preview(&lane.owner, id, 0.5).is_none());
    assert!(state.manual_preview(&lane.owner, id, 0.5).is_err());
    assert!(!state.dynamic_preview(&lane.owner, id, 0.5));
    assert_eq!(doc.project().unwrap().save_xml(), xml);
    let redo = doc.replay(&insert.inverse).unwrap();
    assert!(project(&doc).is_none());
    let undo = doc.replay(&redo.inverse).unwrap();
    assert_eq!(project(&doc).as_ref(), Some(&lane));
    doc.replay(&undo.inverse).unwrap();
    paste(&mut doc, effect);
    let replacement = project(&doc).unwrap();
    assert_eq!(replacement.automation, lane.automation);
    assert_ne!(replacement.owner, lane.owner);
    assert_ne!(replacement.binding.parameter_id(), id);
}

#[test]
fn a_shared_gain_requires_the_exact_companion_catalog_and_pass() {
    let mut doc = load(&launcher(1), "shared-pass");
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let (_, other) = doc.prepare_clips(true, Default::default()).unwrap();
    let cold = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    let sibling = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    let fallback = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let effect = automated(&doc, &manual_gain_study());
    paste(&mut doc, effect);
    let project = |pass: &blue_data::project::EnginePlan| {
        cold.project_shared_inserted_gain_automation(pass, &doc)
    };
    let lane = project(&plan).unwrap();
    let second = sibling
        .project_shared_inserted_gain_automation(&plan, &doc)
        .unwrap();
    assert_eq!(lane.automation, second.automation);
    assert_ne!(lane, second);
    assert!(
        fallback
            .project_shared_inserted_gain_automation(&plan, &doc)
            .is_none()
    );
    assert!(project(&other).is_none());
    let mut changed = plan.clone();
    changed.controls[0].channel.push_str("changed");
    assert!(project(&changed).is_none());
    let mut changed = plan.clone();
    changed.playback.mixer_gate_bindings = other.playback.mixer_gate_bindings.clone();
    assert!(project(&changed).is_none());
    let mut changed = plan.clone();
    changed.render_start = 2.;
    assert!(project(&changed).is_none());
    let mut changed = cold.clone();
    changed.csd_text.push_str("\n; different");
    assert!(
        changed
            .project_shared_inserted_gain_automation(&plan, &doc)
            .is_none()
    );
    let (mut ordinary, _) = empty(&study());
    let elapsed = ordinary.to_realtime_engine_plan().unwrap();
    let startup = ordinary.prepare_cold_mixer_routing(&elapsed).unwrap();
    let effect = automated(&ordinary, &manual_gain_study());
    paste(&mut ordinary, effect);
    assert!(project(&elapsed).is_none());
    assert!(
        startup
            .project_shared_inserted_gain_automation(&elapsed, &ordinary)
            .is_none()
    );
    assert!(
        cold.project_shared_inserted_gain_automation(&plan, &ordinary)
            .is_none()
    );
    assert_eq!(project(&plan), Some(lane));
    let mut range = doc.transport().unwrap().patch;
    range.range.start = 1.;
    range.range.end = 3.;
    let changed = doc
        .submit(ProjectOperation::Transport(range))
        .unwrap()
        .unwrap();
    assert!(
        cold.project_shared_inserted_gain_automation(&plan, &doc)
            .is_none()
    );
    doc.replay(&changed.inverse).unwrap();
    assert!(
        cold.project_shared_inserted_gain_automation(&plan, &doc)
            .is_some()
    );
    assert!(!doc.load_xml("<broken", "test.blue", "broken").ok);
    assert!(
        cold.project_shared_inserted_gain_automation(&plan, &doc)
            .is_none()
    );
}

#[test]
fn shared_projection_refuses_changed_routing_bypass_another_site_and_multiple_processors() {
    let mut doc = load(&launcher(1), "shared-routing");
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let cold = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    let project = |doc: &ProjectDocument| cold.project_shared_inserted_gain_automation(&plan, doc);
    let effect = automated(&doc, &manual_gain_study());
    // Check the switch independently, before the paste. An unpublished
    // processor prevents an ordinary gate proposal from reopening a path.
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let solo_source = || MixerEdit::SetChannelGates {
        target: source.clone(),
        muted: None,
        solo: Some(true),
    };
    let solo = edit(&mut doc, solo_source());
    let owners = cold.dynamic_owners().unwrap();
    let mut gates = doc.live_mixer_routing_update(&cold).unwrap();
    let soloed = gates.resolve_dynamic(&owners, 16, 16).unwrap();
    assert_eq!(gates.graph(), &cold.graph);
    assert!(!owners.same_switches(&soloed));
    doc.replay(&solo.inverse).unwrap();

    paste(&mut doc, effect.clone());
    let lane = project(&doc).unwrap();
    let solo = edit(&mut doc, solo_source());
    assert!(project(&doc).is_none());
    doc.replay(&solo.inverse).unwrap();
    assert_eq!(project(&doc).as_ref(), Some(&lane));

    for change in [
        MixerEdit::SetEntryEnabled {
            target: lane.owner.clone(),
            enabled: false,
        },
        MixerEdit::MoveEntry {
            target: lane.owner.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
        MixerEdit::SetChannelLevel {
            target: source,
            level: -3.,
        },
        MixerEdit::AddSubchannel {},
    ] {
        let undo = edit(&mut doc, change);
        assert!(project(&doc).is_none());
        doc.replay(&undo.inverse).unwrap();
        assert_eq!(project(&doc).as_ref(), Some(&lane));
    }
    paste(&mut doc, effect);
    assert!(project(&doc).is_none());
}

#[test]
fn only_unquantized_linear_lines_from_beat_zero_in_strict_order_qualify() {
    let mut doc = load(&launcher(1), "shared-line");
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let cold = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    let xml = automated(&doc, &manual_gain_study()).xml();
    for input in [
        xml.replace(r#"curve="LINEAR""#, r#"curve="STEP""#),
        xml.replace(r#"bdresolution="-1""#, r#"bdresolution="0.25""#),
        xml.replace(
            r#"automationEnabled="true""#,
            r#"automationEnabled="false""#,
        ),
    ] {
        assert_ne!(input, xml);
        let effect = doc.detached_effect_transfer(&input).unwrap();
        let undo = paste(&mut doc, effect);
        assert!(
            cold.project_shared_inserted_gain_automation(&plan, &doc)
                .is_none()
        );
        doc.replay(&undo.inverse).unwrap();
    }
    for points in [
        r#"<linePoint x="1" y="0.5"/><linePoint x="4" y="0.25"/>"#,
        r#"<linePoint x="0" y="0.5"/><linePoint x="0" y="0.25"/>"#,
        r#"<linePoint x="0" y="0.5"/>"#,
    ] {
        let effect = automated_line(&doc, &manual_gain_study(), "-1", points);
        let undo = paste(&mut doc, effect);
        assert!(
            cold.project_shared_inserted_gain_automation(&plan, &doc)
                .is_none()
        );
        doc.replay(&undo.inverse).unwrap();
    }
}

#[test]
fn shared_gain_requires_the_saved_disabled_send_at_its_original_tap() {
    let mut saved = load(&launcher(1), "shared-send");
    edit(&mut saved, MixerEdit::AddSubchannel {});
    let [source, sub, _] = saved.mixer_snapshot().channels.try_into().unwrap();
    edit(
        &mut saved,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Post,
            destination: sub.id,
        },
    );
    let target = saved.mixer_snapshot().channels[0].post[0].id.clone();
    edit(
        &mut saved,
        MixerEdit::SetEntryEnabled {
            target,
            enabled: false,
        },
    );
    let mut doc = load(&saved.project().unwrap().save_xml(), "shared-send-reopened");
    let send = doc.mixer_snapshot().channels[0].post[0].id.clone();
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let cold = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    assert!(!cold.graph.sends[0].enabled);
    let project = |doc: &ProjectDocument| cold.project_shared_inserted_gain_automation(&plan, doc);
    let effect = automated(&doc, &manual_gain_study());
    paste(&mut doc, effect);
    let lane = project(&doc).unwrap();
    for change in [
        MixerEdit::MoveEntry {
            target: send.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
        MixerEdit::SetEntryEnabled {
            target: send,
            enabled: true,
        },
    ] {
        let undo = edit(&mut doc, change);
        assert!(project(&doc).is_none());
        doc.replay(&undo.inverse).unwrap();
        assert_eq!(project(&doc).as_ref(), Some(&lane));
    }
}
