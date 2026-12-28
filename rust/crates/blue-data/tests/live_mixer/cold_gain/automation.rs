//! A pasted automated knob has no startup channel. Its proposed writer must
//! use the same Score clock as one compiled with the effect already present.
use super::*;
use blue_data::project::{EngineCurve, ScoreTimingEdit};

fn study() -> String {
    manual_gain_study()
        .replace(
            "<csoundBeats>1</csoundBeats>",
            "<csoundBeats>6</csoundBeats>",
        )
        .replace("i1 0 0.5", "i1 0 6")
        .replace(
            "<score>\n",
            r#"<score>
            <timeContext><tempoMap><enabled>true</enabled>
            <tempoPoint beat="0" tempo="60" curve="CONSTANT"/>
            <tempoPoint beat="2" tempo="120"/></tempoMap></timeContext>"#,
        )
        .replace(
            "</blueData>",
            "<renderStartTime>1</renderStartTime><renderEndTime>3</renderEndTime></blueData>",
        )
}

fn automated(doc: &ProjectDocument, xml: &str) -> EffectTransfer {
    let start = xml.find("<effect>").unwrap();
    let end = xml.find("</effect>").unwrap() + "</effect>".len();
    let effect = xml[start..end].replace(
        r#"bdresolution="-1"/>"#,
        r#"bdresolution="-1" automationEnabled="true">
           <line version="2" min="0" max="1">
           <linePoint x="0" y="0.75"/><linePoint x="4" y="0.25"/>
           </line></parameter>"#,
    );
    doc.detached_effect_transfer(&effect).unwrap()
}

#[test]
fn pasted_curve_matches_a_fresh_score_writer_through_the_cut_tempo_step_and_replay() {
    let (mut doc, _) = empty(&study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let effect = automated(&doc, &manual_gain_study());
    let insert = paste(&mut doc, effect.clone());
    let lane = cold.project_inserted_gain_automation(&plan, &doc).unwrap();
    let id = lane.binding.parameter_id();
    assert_eq!(
        lane.owner,
        doc.mixer_snapshot().channels.last().unwrap().post[0].id
    );
    assert_ne!(id, "master-post-gain");
    assert_eq!((lane.site, lane.before), (cold.post_site, 0));
    assert_eq!(lane.automation.curve, EngineCurve::Linear);
    assert_eq!(lane.automation.points, [(0., 0.625), (1., 0.5), (2., 0.25)]);

    let fresh = doc.to_realtime_engine_plan().unwrap();
    let writer = fresh
        .controls
        .iter()
        .find(|c| c.owner == lane.owner && c.parameter_id == id)
        .unwrap();
    assert!(writer.manual_locked);
    assert_eq!(writer.automation.as_ref(), Some(&lane.automation));
    assert!(plan.controls.iter().all(|c| c.parameter_id != id));
    assert!(doc.live_mixer_routing_update(&cold).is_err());
    assert!(
        doc.live_mixer_routing_with_automation(&cold, &plan)
            .is_err()
    );
    let controls = cold.installed_controls(&plan, &doc).unwrap();
    assert!(controls.manual_gain_preview(&lane.owner, id, 0.5).is_none());
    assert!(controls.manual_preview(&lane.owner, id, 0.5).is_err());

    let redo = doc.replay(&insert.inverse).unwrap();
    assert!(cold.project_inserted_gain_automation(&plan, &doc).is_none());
    let undo = doc.replay(&redo.inverse).unwrap();
    let restored = cold.project_inserted_gain_automation(&plan, &doc).unwrap();
    assert_eq!(restored.owner, lane.owner);
    assert_eq!(restored.binding, lane.binding);
    assert_eq!(restored.automation, lane.automation);

    doc.replay(&undo.inverse).unwrap();
    paste(&mut doc, effect);
    let replacement = cold.project_inserted_gain_automation(&plan, &doc).unwrap();
    assert_ne!(replacement.owner, lane.owner);
    assert_ne!(replacement.binding.parameter_id(), id);
    assert_eq!(replacement.automation, lane.automation);
}

#[test]
fn projection_refuses_a_foreign_pass_changed_tempo_bypass_or_second_processor() {
    let (mut doc, _) = empty(&study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let other = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let effect = automated(&doc, &manual_gain_study());
    paste(&mut doc, effect.clone());
    let lane = cold.project_inserted_gain_automation(&plan, &doc).unwrap();
    assert!(
        cold.project_inserted_gain_automation(&other, &doc)
            .is_none()
    );
    let mut changed = plan.clone();
    changed.render_start = 0.;
    assert!(
        cold.project_inserted_gain_automation(&changed, &doc)
            .is_none()
    );

    // Matching two edited public starts does not change the pass clock.
    let mut range = doc.transport().unwrap().patch;
    range.range.start = changed.render_start;
    let reset = doc
        .submit(ProjectOperation::Transport(range))
        .unwrap()
        .unwrap();
    assert_eq!(
        doc.transport().unwrap().patch.range.start,
        changed.render_start
    );
    assert!(
        cold.project_inserted_gain_automation(&changed, &doc)
            .is_none()
    );
    doc.replay(&reset.inverse).unwrap();

    let patch = doc.score_timing_patch(ScoreTimingEdit::SetTempoEnabled { enabled: false });
    let tempo = doc
        .submit(ProjectOperation::ScoreTiming(patch))
        .unwrap()
        .unwrap();
    assert!(cold.project_inserted_gain_automation(&plan, &doc).is_none());
    doc.replay(&tempo.inverse).unwrap();
    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: lane.owner,
            enabled: false,
        },
    );
    assert!(cold.project_inserted_gain_automation(&plan, &doc).is_none());
    doc.replay(&bypass.inverse).unwrap();
    assert!(cold.project_inserted_gain_automation(&plan, &doc).is_some());
    paste(&mut doc, effect);
    assert!(cold.project_inserted_gain_automation(&plan, &doc).is_none());
}

#[test]
fn manual_stepped_quantized_or_non_gain_effects_have_no_inserted_curve() {
    let (mut doc, plain) = empty(&manual_gain_study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let xml = automated(&doc, &manual_gain_study()).xml();
    let manual = paste(&mut doc, plain);
    assert!(
        doc.live_mixer_routing_update(&cold)
            .unwrap()
            .cold_manual_gain()
            .is_some()
    );
    assert!(cold.project_inserted_gain_automation(&plan, &doc).is_none());
    // The Master normally admits unrelated manual effects. Projecting a
    // single automated insert must not overlook an earlier manual owner.
    let curve = doc.detached_effect_transfer(&xml).unwrap();
    let second = paste(&mut doc, curve);
    assert!(cold.project_inserted_gain_automation(&plan, &doc).is_none());
    doc.replay(&second.inverse).unwrap();
    doc.replay(&manual.inverse).unwrap();
    for input in [
        xml.replace(r#"curve="LINEAR""#, r#"curve="STEP""#),
        xml.replace(r#"bdresolution="-1""#, r#"bdresolution="0.25""#),
        xml.replace("ain2 *", "ain1 *"),
    ] {
        assert_ne!(input, xml);
        let effect = doc.detached_effect_transfer(&input).unwrap();
        let insert = paste(&mut doc, effect);
        assert!(
            cold.project_inserted_gain_automation(&plan, &doc).is_none(),
            "{input}"
        );
        assert!(doc.live_mixer_routing_update(&cold).is_err());
        doc.replay(&insert.inverse).unwrap();
    }
}

#[test]
fn launcher_beats_cannot_claim_a_score_projection() {
    let xml = manual_gain_study();
    let mut doc = load(&crate::shared_mixer_routing::launcher(1), "shared-gain");
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let cold = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    let effect = automated(&doc, &xml);
    paste(&mut doc, effect);
    assert!(cold.project_inserted_gain_automation(&plan, &doc).is_none());
    assert!(
        doc.shared_live_mixer_routing_with_automation(&cold, &plan)
            .is_err()
    );
}

#[test]
fn a_pre_gain_follows_a_disabled_send_and_cannot_move_to_source_post() {
    let (mut doc, _) = empty(&study());
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let bus = doc.mixer_snapshot().channels[1].id.clone();
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.clone(),
            tap: MixerTap::Pre,
            destination: bus,
        },
    );
    let send = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: send.clone(),
            enabled: false,
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let effect = automated(&doc, &manual_gain_study());
    edit(
        &mut doc,
        MixerEdit::PasteEffect {
            channel: source,
            tap: MixerTap::Pre,
            after: Some(send),
            effect,
        },
    );
    let lane = cold.project_inserted_gain_automation(&plan, &doc).unwrap();
    assert_eq!((lane.site, lane.before), (0, 1));
    assert_eq!(doc.mixer_snapshot().channels[0].pre[1].id, lane.owner);
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: lane.owner,
            tap: MixerTap::Post,
            index: 0,
        },
    );
    assert!(cold.project_inserted_gain_automation(&plan, &doc).is_none());
}

#[test]
fn a_subchannel_rename_cannot_redirect_a_compiled_input() {
    use blue_data::project::{InstrumentEdit, ProjectEdit};
    let writer = "ga_bluesub_Bus_0 += aTone\n";
    let xml = study().replacen("blueMixerOut", &format!("{writer}blueMixerOut"), 1);
    let (mut doc, _) = empty(&xml);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let voice = doc.instrument_targets().remove(0);
    let patch = doc.patch(
        None,
        ProjectEdit {
            instrument: Some(InstrumentEdit {
                target: voice.id,
                text: voice.text.unwrap().replace(writer, ""),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
    let target = doc.mixer_snapshot().channels[1].id.clone();
    edit(
        &mut doc,
        MixerEdit::RenameSubchannel {
            target,
            name: "NewBus".into(),
        },
    );
    assert!(doc.live_mixer_routing_update(&cold).is_err());
    let effect = automated(&doc, &manual_gain_study());
    paste(&mut doc, effect);
    assert!(cold.project_inserted_gain_automation(&plan, &doc).is_none());
}
