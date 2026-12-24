use blue_data::project::{
    AutomationEdit as Edit, AutomationRangeLine, AutomationRangeRow, AutomationRangeTransform,
    EngineControl, EnginePlan, LiveControlError, LiveEdit, MixerChannelKind, MixerEdit,
    ProjectChange, ProjectDocument, ProjectOperation,
};

const GAIN: &str = include_str!("../../../fixtures/automation-gain.blue");
const ID: &str = "study-gain";

fn fixture(points: &str, extra: &str) -> String {
    let from = GAIN.find("<linePoint").unwrap();
    let to = GAIN[from..].find("</line>").unwrap() + from;
    format!("{}{points}{}", &GAIN[..from], &GAIN[to..])
        .replace(r#"bdresolution="-1""#, r#"bdresolution="0.2500""#)
        .replace(r#"automationEnabled="false""#, r#"automationEnabled="true""#)
        .replace(
            r#"<soundLayer name="Layer 1">"#,
            r#"<soundLayer name="Layer 1" automationSelectedIndex="0"><parameterId>study-gain</parameterId>"#,
        )
        .replace("</blueData>", &format!("{extra}</blueData>"))
}

fn load(xml: &str, id: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "automation.blue", id);
    assert!(report.ok, "{report:?}");
    document
}

fn control<'a>(plan: &'a EnginePlan, id: &str) -> &'a EngineControl {
    plan.controls
        .iter()
        .find(|control| control.parameter_id == id)
        .unwrap()
}

fn edit(document: &mut ProjectDocument, row: usize, edit: Edit) -> ProjectChange {
    let layer = document.automation_snapshot().layers[row].id.clone();
    // A curve's colour and the selected curve make no sound.
    let expected = match edit {
        Edit::Color { .. } | Edit::Select { .. } => LiveEdit::Stored,
        _ => LiveEdit::Automation,
    };
    let patch = document.automation_patch(layer, edit);
    let change = document
        .submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    assert_eq!(change.inverse.live_edit(), Some(expected));
    change
}

#[test]
fn frozen_cut_projects_exact_automation_and_restage_uses_only_confirmed_history() {
    let xml = fixture(
        r#"<linePoint x="0" y="-6"/><linePoint x="2" y="-6"/><linePoint x="4" y="-18"/><linePoint x="6" y="-18"/>"#,
        "<renderStartTime>1</renderStartTime><renderEndTime>3.5</renderEndTime>",
    ).replace(
        "<arrangement>",
        "<globalOrcSco><globalSco>t 0 120</globalSco></globalOrcSco><arrangement>",
    );
    let mut document = load(&xml, "cut");
    let plan = document.to_realtime_engine_plan().unwrap();
    let owner = control(&plan, ID).owner.clone();
    let before = plan.live_state(&document).unwrap();
    let changed = edit(
        &mut document,
        0,
        Edit::MovePoint {
            owner: owner.clone(),
            id: ID.into(),
            index: 0,
            time: 0.0,
            value: -12.0,
        },
    );
    let after = plan.live_state(&document).unwrap();
    let accepted = before.automation_updates_to(&after).unwrap();
    assert_eq!(accepted.len(), 1);
    let value = &accepted[0];
    assert_eq!(value.owner, owner);
    assert_eq!(value.parameter_id, ID);
    assert_eq!(value.channel, control(&plan, ID).channel);
    assert_eq!(value.resolution, "0.2500");
    assert_eq!(value.value, -9.0);
    assert!(value.owned);
    assert_eq!(
        value.automation.as_ref().unwrap().points,
        [(0.0, -9.0), (0.5, -6.0), (1.5, -18.0)]
    );
    let fresh = document.to_realtime_engine_plan().unwrap();
    let next = plan.restage_with_automation(&[], None, &accepted).unwrap();
    assert_eq!(next.revision, plan.revision);
    assert_eq!(next.playhead(0.5), plan.playhead(0.5));
    assert_eq!(next.playback.csd_text, fresh.playback.csd_text);
    assert_eq!(control(&next, ID), control(&fresh, ID));
    assert_eq!(
        next.playback
            .parameters
            .iter()
            .find(|p| p.unique_id == ID)
            .unwrap()
            .points,
        document
            .automation_snapshot()
            .parameters
            .into_iter()
            .find(|p| p.id == ID)
            .unwrap()
            .points
    );
    assert_eq!(
        fresh
            .restage_with_automation(&[], None, &accepted)
            .unwrap_err(),
        LiveControlError::BindingChanged
    );

    let undo = document.replay(&changed.inverse).unwrap();
    assert_eq!(undo.inverse.live_edit(), Some(LiveEdit::Automation));
    let undone = plan.live_state(&document).unwrap();
    let proposal = after.automation_updates_to(&undone).unwrap();
    assert_eq!(proposal[0].automation, control(&plan, ID).automation);
    assert_eq!(
        plan.restage_with_automation(&[], None, &accepted)
            .unwrap()
            .playback
            .csd_text,
        fresh.playback.csd_text
    );
    let redo = document.replay(&undo.inverse).unwrap();
    assert_eq!(redo.inverse.live_edit(), Some(LiveEdit::Automation));
    assert_eq!(
        undone
            .automation_updates_to(&plan.live_state(&document).unwrap())
            .unwrap()[0]
            .automation,
        accepted[0].automation,
    );
}

#[test]
fn dormant_color_move_and_out_of_pass_points_do_not_publish() {
    let xml = fixture(
        r#"<linePoint x="0" y="-6"/><linePoint x="2" y="-6"/><linePoint x="4" y="-18"/><linePoint x="6" y="-18"/>"#,
        "<renderStartTime>1</renderStartTime><renderEndTime>3.5</renderEndTime>",
    );
    let mut document = load(&xml, "nonaudible");
    let plan = document.to_realtime_engine_plan().unwrap();
    let owner = control(&plan, ID).owner.clone();
    let from = document.automation_snapshot().layers[0].id.clone();
    let mut before = plan.live_state(&document).unwrap();
    for (row, op) in [
        (
            0,
            Edit::Color {
                owner: owner.clone(),
                id: ID.into(),
                color: 0x112233,
            },
        ),
        (
            1,
            Edit::Move {
                owner: owner.clone(),
                id: ID.into(),
                from,
            },
        ),
        (
            1,
            Edit::MovePoint {
                owner: owner.clone(),
                id: ID.into(),
                index: 3,
                time: 6.0,
                value: -21.0,
            },
        ),
    ] {
        edit(&mut document, row, op);
        let after = plan.live_state(&document).unwrap();
        assert!(before.automation_updates_to(&after).unwrap().is_empty());
        before = after;
    }

    let mut dormant = load(GAIN, "dormant");
    let plan = dormant.to_realtime_engine_plan().unwrap();
    let owner = control(&plan, ID).owner.clone();
    let initial = plan.live_state(&dormant).unwrap();
    let level = dormant.mixer_patch(MixerEdit::SetChannelLevel {
        target: owner.clone(),
        level: -14.0,
    });
    dormant
        .submit(ProjectOperation::Mixer(level))
        .unwrap()
        .unwrap();
    let before = plan.live_state(&dormant).unwrap();
    assert_eq!(initial.update_to(&before).unwrap().values[0].value, -14.);
    edit(
        &mut dormant,
        0,
        Edit::Assign {
            owner: owner.clone(),
            id: ID.into(),
            enable: false,
        },
    );
    let assigned = plan.live_state(&dormant).unwrap();
    assert!(before.automation_updates_to(&assigned).unwrap().is_empty());
    let change = edit(
        &mut dormant,
        0,
        Edit::Assign {
            owner: owner.clone(),
            id: ID.into(),
            enable: true,
        },
    );
    let enabled = plan.live_state(&dormant).unwrap();
    let taken = assigned.automation_updates_to(&enabled).unwrap();
    assert!(taken[0].owned && taken[0].automation.is_some());
    assert_eq!(
        enabled.manual_preview(&owner, ID, -21.0).unwrap_err(),
        LiveControlError::Automated
    );
    dormant.replay(&change.inverse).unwrap();
    let reverted = plan.live_state(&dormant).unwrap();
    let released = enabled.automation_updates_to(&reverted).unwrap();
    assert!(!released[0].owned && released[0].automation.is_none());
    assert_eq!(released[0].manual_value().value, -14.);
    assert!(reverted.manual_preview(&owner, ID, -21.).is_ok());
}

#[test]
fn threshold_and_fixed_seed_changes_are_applied_while_both_manual_locks_stay() {
    let xml = fixture(
        r#"<linePoint x="0" y="-6"/><linePoint x="2" y="-18"/>"#,
        "<renderStartTime>3</renderStartTime>",
    );
    let mut document = load(&xml, "seeds");
    let plan = document.to_realtime_engine_plan().unwrap();
    let gain = control(&plan, ID);
    assert!(gain.automation.is_none());
    let before = plan.live_state(&document).unwrap();
    edit(
        &mut document,
        0,
        Edit::MovePoint {
            owner: gain.owner.clone(),
            id: ID.into(),
            index: 0,
            time: 0.0,
            value: -9.0,
        },
    );
    let same_seed = plan.live_state(&document).unwrap();
    assert!(before.automation_updates_to(&same_seed).unwrap().is_empty());
    edit(
        &mut document,
        0,
        Edit::MovePoint {
            owner: gain.owner.clone(),
            id: ID.into(),
            index: 1,
            time: 2.0,
            value: -20.0,
        },
    );
    let changed_seed = plan.live_state(&document).unwrap();
    let reseeded = same_seed.automation_updates_to(&changed_seed).unwrap();
    assert!(reseeded[0].owned && reseeded[0].automation.is_none());
    assert_ne!(reseeded[0].value, gain.value);
    assert_eq!(
        changed_seed
            .manual_preview(&gain.owner, ID, -22.0)
            .unwrap_err(),
        LiveControlError::Automated
    );
    edit(
        &mut document,
        0,
        Edit::MovePoint {
            owner: gain.owner.clone(),
            id: ID.into(),
            index: 1,
            time: 4.0,
            value: -20.0,
        },
    );
    let installed = plan.live_state(&document).unwrap();
    let created = changed_seed.automation_updates_to(&installed).unwrap();
    assert!(created[0].owned && created[0].automation.is_some());
    let plan = document.to_realtime_engine_plan().unwrap();
    let installed = plan.live_state(&document).unwrap();
    let removed = edit(
        &mut document,
        0,
        Edit::Remove {
            owner: gain.owner.clone(),
            id: ID.into(),
        },
    );
    let authored_manual = plan.live_state(&document).unwrap();
    let released = installed.automation_updates_to(&authored_manual).unwrap();
    assert!(!released[0].owned && released[0].automation.is_none());
    assert!(
        authored_manual
            .manual_preview(&gain.owner, ID, -22.0)
            .is_ok()
    );
    // A repeat starts with the released control and takes its later value.
    let turned = authored_manual
        .manual_preview(&gain.owner, ID, -22.0)
        .unwrap();
    let next = plan
        .restage_with_automation(std::slice::from_ref(&turned), None, &released)
        .unwrap();
    let freed = control(&next, ID);
    assert!(!freed.manual_locked && freed.automation.is_none());
    assert_eq!(freed.value, -22.0);
    assert_eq!(
        plan.restage_with_automation(std::slice::from_ref(&turned), None, &[])
            .unwrap_err(),
        LiveControlError::Automated
    );
    let undone = document.replay(&removed.inverse).unwrap();
    assert_eq!(undone.inverse.live_edit(), Some(LiveEdit::Automation));
    assert_eq!(
        authored_manual
            .automation_updates_to(&plan.live_state(&document).unwrap())
            .unwrap()
            .len(),
        1
    );
    let baseline = document.replay(&undone.inverse).unwrap();
    assert_eq!(baseline.inverse.live_edit(), Some(LiveEdit::Automation));

    // Defer one owner without poisoning an independent manual control.
    let before = plan.live_state(&document).unwrap();
    let source = document
        .mixer_channel_id_at(MixerChannelKind::Source, Some(0))
        .unwrap();
    let patch = document.mixer_patch(MixerEdit::SetChannelLevel {
        target: source.clone(),
        level: -8.0,
    });
    let change = document
        .submit(ProjectOperation::Mixer(patch))
        .unwrap()
        .unwrap();
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Manual));
    let new = before
        .update_to(&plan.live_state(&document).unwrap())
        .unwrap();
    assert_eq!(
        (new.values[0].owner.as_str(), new.values[0].value),
        (source.as_str(), -8.0)
    );
}

#[test]
fn multi_line_projects_one_group_including_a_mixed_definition_change() {
    let xml = fixture(
        r#"<linePoint x="0" y="-6"/><linePoint x="3" y="-18"/>"#,
        "<renderStartTime>2</renderStartTime>",
    )
    .replacen(
        r#"<name>1</name><outChannel>Master</outChannel><level>0</level>"#,
        r#"<name>1</name><outChannel>Master</outChannel><level>0</level>
        <parameter name="Volume" label="dB" uniqueId="source-gain" min="-96" max="12" value="0" bdresolution="-1" automationEnabled="true">
          <line version="2" min="-96" max="12" bdresolution="-1"><points>0,0 5,-10</points></line>
        </parameter>"#,
        1,
    )
    .replacen("<parameterId>study-gain</parameterId>", "<parameterId>source-gain</parameterId><parameterId>study-gain</parameterId>", 1);
    let mut document = load(&xml, "multi");
    let plan = document.to_realtime_engine_plan().unwrap();
    let snapshot = document.automation_snapshot();
    let rows = vec![AutomationRangeRow {
        layer: snapshot.layers[0].id.clone(),
        lines: ["source-gain", ID]
            .map(|id| AutomationRangeLine {
                owner: control(&plan, id).owner.clone(),
                id: id.into(),
            })
            .into(),
    }];
    let before = plan.live_state(&document).unwrap();
    let patch = document.automation_range_patch(
        2.5,
        5.5,
        rows.clone(),
        vec![],
        AutomationRangeTransform::Move { delta: 0.5 },
    );
    let change = document
        .submit(ProjectOperation::AutomationRange(patch))
        .unwrap()
        .unwrap();
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Automation));
    let updates = before
        .automation_updates_to(&plan.live_state(&document).unwrap())
        .unwrap();
    assert_eq!(
        updates
            .iter()
            .map(|value| value.parameter_id.as_str())
            .collect::<Vec<_>>(),
        ["source-gain", ID]
    );
    let undo = document.replay(&change.inverse).unwrap();
    assert_eq!(undo.inverse.live_edit(), Some(LiveEdit::Automation));
    let before = plan.live_state(&document).unwrap();
    let patch = document.automation_range_patch(
        2.5,
        5.5,
        rows,
        vec![],
        AutomationRangeTransform::Move { delta: -2.0 },
    );
    document
        .submit(ProjectOperation::AutomationRange(patch))
        .unwrap()
        .unwrap();
    let after = plan.live_state(&document).unwrap();
    assert_eq!(
        before.changed_automation_ids(&after).unwrap(),
        [ID.to_string(), "source-gain".to_string()].into()
    );
    let mixed = before.automation_updates_to(&after).unwrap();
    assert_eq!(mixed.len(), 2);
    assert!(mixed.iter().any(|value| value.automation.is_none()));
    assert!(
        plan.restage_with_automation(&[], None, &updates)
            .unwrap()
            .controls
            .iter()
            .any(
                |p| p.parameter_id == ID && p.automation.as_ref() == updates[1].automation.as_ref()
            )
    );
}

#[test]
fn installed_gain_automation_defers_for_bypassed_effects_and_follows_init_rate_ones() {
    const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");
    const EFFECT_GAIN: &str = "master-pre-gain";
    let automated = STUDY
        .replace(
            r#"<parameter name="gain" uniqueId="master-pre-gain" min="0" max="1" value="0.25" bdresolution="-1"/>"#,
            r#"<parameter name="gain" uniqueId="master-pre-gain" min="0" max="1" value="0.25" bdresolution="-1" automationEnabled="true">
              <line version="2" min="0" max="1" bdresolution="-1"><points>0,0.25 0.5,0.75</points></line>
            </parameter>"#,
        )
        .replace(
            r#"<soundLayer name="Layer 1">"#,
            r#"<soundLayer name="Layer 1" automationSelectedIndex="0"><parameterId>master-pre-gain</parameterId>"#,
        );
    for (name, xml) in [
        (
            "bypassed",
            automated.replacen(
                "<enabled>true</enabled>\n          <numIns>",
                "<enabled>false</enabled>\n          <numIns>",
                1,
            ),
        ),
        (
            "init-rate",
            automated.replacen(
                "aout1 = ain1 * &lt;gain&gt;\naout2 = ain2 * &lt;gain&gt;",
                "iGain = i(&lt;gain&gt;)\naout1 = ain1 * iGain\naout2 = ain2 * iGain",
                1,
            ),
        ),
    ] {
        let mut document = load(&xml, name);
        let plan = document.to_realtime_engine_plan().unwrap();
        let gain = control(&plan, EFFECT_GAIN);
        let installed = gain.automation.as_ref().unwrap();
        assert_eq!(installed.points, [(0.0, 0.25), (0.5, 0.75)], "{name}");
        let before = plan.live_state(&document).unwrap();
        edit(
            &mut document,
            0,
            Edit::MovePoint {
                owner: gain.owner.clone(),
                id: EFFECT_GAIN.into(),
                index: 1,
                time: 0.5,
                value: 0.5,
            },
        );
        let after = plan.live_state(&document).unwrap();
        let updates = before.automation_updates_to(&after);
        if name == "bypassed" {
            assert_eq!(
                updates.unwrap_err(),
                LiveControlError::UnqualifiedAutomation
            );
        } else {
            assert_eq!(updates.unwrap().len(), 1, "{name}");
        }
        let fresh = document.to_realtime_engine_plan().unwrap();
        assert_eq!(
            control(&fresh, EFFECT_GAIN)
                .automation
                .as_ref()
                .unwrap()
                .points,
            [(0.0, 0.25), (0.5, 0.5)],
            "{name}"
        );
    }
}

#[test]
fn changed_render_start_rejects_projection_on_the_frozen_automation_clock() {
    let xml = fixture(r#"<linePoint x="0" y="-6"/><linePoint x="2" y="-18"/>"#, "");
    let mut document = load(&xml, "reposition");
    let plan = document.to_realtime_engine_plan().unwrap();
    assert_eq!(plan.render_start, 0.0);
    assert!(control(&plan, ID).automation.is_some());
    assert!(plan.live_state(&document).is_ok());

    let mut patch = document.transport().unwrap().patch;
    patch.range.start = 1.0;
    let change = document
        .submit(ProjectOperation::Transport(patch))
        .unwrap()
        .unwrap();
    assert_eq!(
        plan.live_state(&document).unwrap_err(),
        LiveControlError::ClockChanged
    );

    let fresh = document.to_realtime_engine_plan().unwrap();
    assert_eq!(fresh.render_start, 1.0);
    assert_ne!(
        control(&fresh, ID).automation,
        control(&plan, ID).automation
    );
    document.replay(&change.inverse).unwrap();
    assert!(plan.live_state(&document).is_ok());
}
