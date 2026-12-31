//! A pasted automated knob has no startup channel. Its proposed writer must
//! use the same Score clock as one compiled with the effect already present.
mod mode;
mod quantized;
mod shared;
mod sites;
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
    automated_line(
        doc,
        xml,
        "-1",
        r#"<linePoint x="0" y="0.75"/><linePoint x="4" y="0.25"/>"#,
    )
}

fn automated_line(
    doc: &ProjectDocument,
    xml: &str,
    resolution: &str,
    points: &str,
) -> EffectTransfer {
    let start = xml.find("<effect>").unwrap();
    let end = xml.find("</effect>").unwrap() + "</effect>".len();
    let effect = xml[start..end].replace(
        r#"bdresolution="-1"/>"#,
        &format!(
            r#"bdresolution="{resolution}" automationEnabled="true">
           <line version="2" min="0" max="1">{points}</line></parameter>"#
        ),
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
    assert!(!lane.uses_project_beats());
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
    let projected = cold.state_with_inserted_gain(&plan, &doc).unwrap();
    assert!(
        projected
            .manual_gain_preview(&lane.owner, id, 0.5)
            .is_none()
    );
    assert!(projected.manual_preview(&lane.owner, id, 0.5).is_err());
    let controls = cold.installed_controls(&plan, &doc).unwrap();
    assert!(controls.manual_gain_preview(&lane.owner, id, 0.5).is_none());
    assert!(controls.manual_preview(&lane.owner, id, 0.5).is_err());

    let redo = doc.replay(&insert.inverse).unwrap();
    assert!(cold.state_with_inserted_gain(&plan, &doc).is_err());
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
fn pasted_step_holds_at_the_cut_and_matches_the_reopened_score_without_a_tempo_knot() {
    let (mut doc, _) = empty(&study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let xml = automated(&doc, &manual_gain_study()).xml();
    let stepped = xml.replace(r#"curve="LINEAR""#, r#"curve="STEP""#);
    let effect = doc.detached_effect_transfer(&stepped).unwrap();
    let insert = paste(&mut doc, effect);
    let lane = cold.project_inserted_gain_automation(&plan, &doc).unwrap();
    assert_eq!(lane.automation.curve, EngineCurve::Step);
    assert_eq!(lane.automation.points, [(0., 0.75), (2., 0.25)]);

    let saved = doc.project().unwrap().save_xml();
    let reopened = load(&saved, "cold-gain");
    let fresh = reopened.to_realtime_engine_plan().unwrap();
    let writer = fresh
        .controls
        .iter()
        .find(|c| c.parameter_id == lane.binding.parameter_id())
        .unwrap();
    assert_eq!(writer.automation.as_ref(), Some(&lane.automation));

    let redo = doc.replay(&insert.inverse).unwrap();
    assert!(cold.project_inserted_gain_automation(&plan, &doc).is_none());
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(
        cold.project_inserted_gain_automation(&plan, &doc),
        Some(lane)
    );
}

#[test]
fn manual_exponential_tempo_split_quantized_or_non_gain_effects_have_no_inserted_curve() {
    let (mut doc, plain) = empty(&study());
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
        xml.replace(r#"curve="LINEAR""#, r#"curve="EXPONENTIAL""#),
        // A quantized slope cannot gain an extra quantization at beat two.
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
fn a_gain_after_a_disabled_send_cannot_retarget_its_receipt_to_source_post() {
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
    let mut proposal = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    let receipt = proposal
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    assert_eq!(receipt.cold_placements(), [(lane.owner.clone(), 0, 1)]);
    assert_eq!(receipt.inserted_gain_automation(), Some(&lane));
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: lane.owner.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    // Post is a legal initial site. Neither a graph proposal nor a control
    // edit may redirect the confirmed Pre writer to it.
    let mut post = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    let fresh = post
        .clone()
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    assert_eq!(fresh.cold_placements(), [(lane.owner.clone(), 1, 0)]);
    assert!(post.resolve_dynamic(&receipt, 16, 16).is_err());
    let curve = doc.live_mixer_inserted_gain_curve(&cold, &plan).unwrap();
    assert!(receipt.with_inserted_gain_curve(curve, 16, 16).is_err());
    assert_eq!(receipt.inserted_gain_automation(), Some(&lane));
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

#[test]
fn explicit_insert_owns_the_curve_through_resolution_undo_and_redo_without_manual_rights() {
    let (mut doc, _) = empty(&study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let initial = cold.dynamic_owners().unwrap();
    let other = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let effect = automated(&doc, &manual_gain_study());
    assert!(
        doc.live_mixer_routing_with_inserted_gain(&cold, &plan)
            .is_err()
    );
    let insert = paste(&mut doc, effect.clone());
    let xml = doc.project().unwrap().save_xml();
    let lane = cold.project_inserted_gain_automation(&plan, &doc).unwrap();
    let mut candidate = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    assert_eq!(candidate.graph(), &cold.graph);
    assert_eq!(candidate.inserted_gain_automation(), Some(&lane));
    assert!(candidate.cold_manual_gain().is_none());
    assert!(candidate.cold_manual_gains().is_empty());
    assert!(candidate.cold_manual_processors().is_empty());
    let processor = gain(candidate.effect().clone());
    assert!(processor.enabled);
    assert_eq!(processor.key, lane.owner);
    assert_eq!(processor.binding.as_ref(), Some(&lane.binding));
    assert_eq!(
        candidate.cold_placements(),
        [(lane.owner.clone(), cold.post_site, 0)]
    );
    assert!(
        candidate
            .resolve_dynamic(&other.dynamic_owners().unwrap(), 16, 16)
            .is_err()
    );
    assert!(candidate.resolve_dynamic(&initial, 1, 16).is_err());
    let mut stale = candidate.clone();
    let active = candidate.resolve_dynamic(&initial, 16, 16).unwrap();
    assert_eq!(candidate.inserted_gain_automation(), Some(&lane));
    assert_eq!(active.inserted_gain_automation(), Some(&lane));
    assert_eq!(active.cold_placements(), candidate.cold_placements());
    assert!(active.matches_cold_inserts(&candidate));
    assert!(active.cold_manual_gain().is_none());
    assert!(active.cold_manual_gains().is_empty());
    assert!(active.cold_manual_processors().is_empty());
    assert!(initial.inserted_gain_automation().is_none());
    assert_eq!(doc.project().unwrap().save_xml(), xml);

    let redo = doc.replay(&insert.inverse).unwrap();
    let mut undo = doc.live_mixer_routing_update(&cold).unwrap();
    assert!(undo.inserted_gain_automation().is_none());
    let vacant = undo.resolve_dynamic(&active, 16, 16).unwrap();
    assert!(vacant.inserted_gain_automation().is_none());
    assert!(vacant.cold_placements().is_empty());
    assert!(stale.resolve_dynamic(&vacant, 16, 16).is_err());
    let restored = doc.replay(&redo.inverse).unwrap();
    let mut replay = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    let again = replay.resolve_dynamic(&vacant, 16, 16).unwrap();
    assert_eq!(again.inserted_gain_automation(), Some(&lane));

    // An identical curve pasted with new identities cannot replace an
    // installed writer without a receipt for the intervening removal.
    doc.replay(&restored.inverse).unwrap();
    paste(&mut doc, effect);
    let mut replacement = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    assert!(!again.matches_cold_inserts(&replacement));
    assert!(replacement.resolve_dynamic(&again, 16, 16).is_err());
    assert_eq!(again.inserted_gain_automation(), Some(&lane));
}

#[test]
fn safety_mute_preserves_the_writer_and_a_partial_proposal_cannot_reopen_it() {
    let (mut doc, _) = empty(&study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let effect = automated(&doc, &manual_gain_study());
    paste(&mut doc, effect);
    let mut candidate = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    let active = candidate
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let lane = active.inserted_gain_automation().unwrap();
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let mute = edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: source,
            muted: Some(true),
            solo: None,
        },
    );
    assert!(
        doc.live_mixer_routing_with_inserted_gain(&cold, &plan)
            .is_err()
    );
    let mut close = doc.live_mixer_routing_gates(&cold).unwrap();
    assert!(close.inserted_gain_automation().is_none());
    let muted = close.resolve_dynamic(&active, 16, 16).unwrap();
    assert_eq!(close.graph().strips[0].gate, 0.);
    assert!(close.inserted_gain_automation().is_none());
    assert_eq!(muted.inserted_gain_automation(), Some(lane));
    assert_eq!(muted.cold_placements(), active.cold_placements());
    doc.replay(&mute.inverse).unwrap();
    let mut open = doc.live_mixer_routing_gates(&cold).unwrap();
    assert!(open.resolve_dynamic(&muted, 16, 16).is_err());
    let mut exact = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    let reopened = exact.resolve_dynamic(&muted, 16, 16).unwrap();
    assert_eq!(reopened.inserted_gain_automation(), Some(lane));
    assert_eq!(exact.graph().strips[0].gate, 1.);
}

#[test]
fn exact_gate_witness_reopens_a_muted_startup_after_a_fader_change_without_installing() {
    let (mut doc, _) = empty(&study());
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let muted = |value| MixerEdit::SetChannelGates {
        target: source.clone(),
        muted: Some(value),
        solo: None,
    };
    edit(&mut doc, muted(true));
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let empty = cold.dynamic_owners().unwrap();
    let gain = automated(&doc, &manual_gain_study());
    paste(&mut doc, gain);
    let mut install = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    let active = install.resolve_dynamic(&empty, 16, 16).unwrap();
    assert_eq!(install.graph().strips[0].gate, 0.);
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source.clone(),
            level: -3.,
        },
    );
    edit(&mut doc, muted(false));
    assert!(
        doc.live_mixer_routing_with_inserted_gain(&cold, &plan)
            .is_err()
    );
    let mut gates = doc
        .live_mixer_gates_with_inserted_gain(&cold, &plan)
        .unwrap();
    assert!(gates.proves_inserted_gain_gate());
    assert!(gates.witnesses_queued_gain(&install));
    assert!(!gates.witnesses_queued_gain(&gates));
    assert!(!install.witnesses_queued_gain(&install));
    assert!(gates.inserted_gain_automation().is_none());
    assert!(gates.clone().resolve_dynamic(&empty, 16, 16).is_err());
    let next = gates.resolve_dynamic(&active, 16, 16).unwrap();
    assert_eq!(gates.graph().strips[0].gate, 1.);
    assert_eq!(
        gates.graph().strips[0].level_db,
        install.graph().strips[0].level_db
    );
    assert_eq!(
        next.inserted_gain_automation(),
        active.inserted_gain_automation()
    );
}

#[test]
fn only_a_curve_receipt_can_update_the_same_knob_without_manual_handover() {
    let (mut doc, _) = empty(&study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let other = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let effect = automated(&doc, &manual_gain_study());
    paste(&mut doc, effect);
    let mut candidate = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    let active = candidate
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    let lane = active.inserted_gain_automation().unwrap();
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let change = |doc: &mut ProjectDocument, edit| {
        let patch = doc.automation_patch(layer.clone(), edit);
        doc.submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap()
    };
    let owner = lane.owner.clone();
    let id = lane.binding.parameter_id().to_owned();
    change(
        &mut doc,
        AutomationEdit::Assign {
            owner: owner.clone(),
            id: id.clone(),
            enable: true,
        },
    );
    let same = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    let reaffirmed = active
        .with_inserted_gain_curve(same.clone(), 16, 16)
        .unwrap();
    assert_eq!(reaffirmed.inserted_gain_automation(), Some(lane));
    assert!(reaffirmed.with_inserted_gain_curve(same, 16, 16).is_err());
    let point = change(
        &mut doc,
        AutomationEdit::InsertPoint {
            owner: owner.clone(),
            id: id.clone(),
            index: 1,
            time: 2.,
            value: 0.125,
        },
    );
    let edited = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    assert_eq!(edited.effect(), candidate.effect());
    assert_ne!(edited.inserted_gain_automation(), Some(lane));
    assert!(!active.matches_cold_inserts(&edited));
    assert!(edited.clone().resolve_dynamic(&active, 16, 16).is_err());
    let foreign = doc
        .live_mixer_routing_with_inserted_gain(&other, &plan)
        .unwrap();
    assert!(active.with_inserted_gain_curve(foreign, 16, 16).is_err());
    assert!(
        active
            .with_inserted_gain_curve(edited.clone(), 1, 16)
            .is_err()
    );
    let changed = active
        .with_inserted_gain_curve(edited.clone(), 16, 16)
        .unwrap();
    assert_eq!(active.inserted_gain_automation(), Some(lane));
    assert_eq!(
        changed.inserted_gain_automation(),
        edited.inserted_gain_automation()
    );
    assert_eq!(changed.cold_placements(), active.cold_placements());
    assert!(changed.cold_manual_gains().is_empty());
    let fresh = doc.to_realtime_engine_plan().unwrap();
    let writer = fresh
        .controls
        .iter()
        .find(|c| c.parameter_id == id)
        .unwrap();
    assert_eq!(
        writer.automation.as_ref(),
        Some(&changed.inserted_gain_automation().unwrap().automation)
    );

    let redo = doc.replay(&point.inverse).unwrap();
    let undo = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    let restored = changed.with_inserted_gain_curve(undo, 16, 16).unwrap();
    assert_eq!(restored.inserted_gain_automation(), Some(lane));
    assert!(restored.with_inserted_gain_curve(edited, 16, 16).is_err());
    doc.replay(&redo.inverse).unwrap();

    change(&mut doc, AutomationEdit::Remove { owner, id });
    let mut manual = doc.live_mixer_routing_update(&cold).unwrap();
    assert_eq!(manual.effect(), candidate.effect());
    assert!(manual.inserted_gain_automation().is_none());
    assert!(manual.resolve_dynamic(&active, 16, 16).is_err());
    assert!(changed.with_inserted_gain_curve(manual, 16, 16).is_err());
    assert_eq!(active.inserted_gain_automation(), Some(lane));
}

#[test]
fn replacement_keeps_compiled_faders_and_cannot_install_reopen_or_redirect() {
    let (mut doc, _) = empty(&study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let empty = cold.dynamic_owners().unwrap();
    let effect = automated(&doc, &manual_gain_study());
    paste(&mut doc, effect);
    let project = |doc: &ProjectDocument| doc.live_mixer_inserted_gain_curve(&cold, &plan).unwrap();
    let curve = project(&doc);
    assert!(curve.inserted_gain_curve_only());
    assert!(!curve.gates_only() && !curve.proves_inserted_gain_gate());
    assert!(curve.clone().resolve_dynamic(&empty, 16, 16).is_err());
    assert!(
        empty
            .with_inserted_gain_curve(curve.clone(), 16, 16)
            .is_err()
    );
    let mut install = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    let active = install.resolve_dynamic(&empty, 16, 16).unwrap();
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let mute = |muted| MixerEdit::SetChannelGates {
        target: source.clone(),
        muted: Some(muted),
        solo: None,
    };
    edit(&mut doc, mute(true));
    let mut gate = doc
        .live_mixer_gates_with_inserted_gain(&cold, &plan)
        .unwrap();
    assert!(!gate.witnesses_queued_gain(&curve));
    let muted = gate.resolve_dynamic(&active, 16, 16).unwrap();
    let lane = active.inserted_gain_automation().unwrap();
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let mut change = |edit| {
        let patch = doc.automation_patch(layer.clone(), edit);
        doc.submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap()
    };
    let id = lane.binding.parameter_id().to_owned();
    change(AutomationEdit::Assign {
        owner: lane.owner.clone(),
        id: id.clone(),
        enable: true,
    });
    change(AutomationEdit::InsertPoint {
        owner: lane.owner.clone(),
        id,
        index: 1,
        time: 2.,
        value: 0.125,
    });
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source.clone(),
            level: -6.,
        },
    );
    assert!(
        doc.live_mixer_routing_with_inserted_gain(&cold, &plan)
            .is_err()
    );
    let edited = project(&doc);
    assert_ne!(edited.inserted_gain_automation(), Some(lane));
    assert!(edited.clone().resolve_dynamic(&muted, 16, 16).is_err());
    assert!(
        active
            .with_inserted_gain_curve(edited.clone(), 16, 16)
            .is_err()
    );
    let updated = muted
        .with_inserted_gain_curve(edited.clone(), 16, 16)
        .unwrap();
    assert!(updated.same_switches(&muted));
    assert_eq!(updated.cold_placements(), muted.cold_placements());
    assert_eq!(updated.controls(), muted.controls());
    assert_eq!(
        updated.inserted_gain_automation(),
        edited.inserted_gain_automation()
    );
    assert!(updated.cold_manual_gains().is_empty());
    edit(&mut doc, mute(false));
    assert!(
        updated
            .with_inserted_gain_curve(project(&doc), 16, 16)
            .is_err()
    );
    let mut reopen = doc
        .live_mixer_gates_with_inserted_gain(&cold, &plan)
        .unwrap();
    assert!(reopen.clone().resolve_dynamic(&muted, 16, 16).is_err());
    let opened = reopen.resolve_dynamic(&updated, 16, 16).unwrap();
    assert_eq!(reopen.graph(), install.graph());
    assert_eq!(
        opened.inserted_gain_automation(),
        updated.inserted_gain_automation()
    );
    let bus = doc.mixer_snapshot().channels[1].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetOutput {
            target: source,
            destination: bus,
        },
    );
    assert!(doc.live_mixer_inserted_gain_curve(&cold, &plan).is_err());
}

#[test]
fn masked_mute_still_needs_a_separate_switch_receipt_before_replacement() {
    let (mut doc, _) = empty(&study());
    let source = doc.mixer_snapshot().channels[0].id.clone();
    let bus = doc.mixer_snapshot().channels[1].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: source.clone(),
            muted: None,
            solo: Some(true),
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let gain = automated(&doc, &manual_gain_study());
    paste(&mut doc, gain);
    let mut install = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    let active = install
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: bus,
            muted: Some(true),
            solo: None,
        },
    );
    let mut gates = doc
        .live_mixer_gates_with_inserted_gain(&cold, &plan)
        .unwrap();
    let masked = gates.resolve_dynamic(&active, 16, 16).unwrap();
    assert_eq!(install.graph(), gates.graph());
    assert!(!active.same_switches(&masked));
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source,
            level: -3.,
        },
    );
    let curve = doc.live_mixer_inserted_gain_curve(&cold, &plan).unwrap();
    assert!(
        active
            .with_inserted_gain_curve(curve.clone(), 16, 16)
            .is_err()
    );
    let updated = masked.with_inserted_gain_curve(curve, 16, 16).unwrap();
    assert!(updated.same_switches(&masked));
}
