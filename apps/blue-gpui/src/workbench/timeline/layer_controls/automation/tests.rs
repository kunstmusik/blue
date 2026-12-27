use super::{AutomationEdit, Catalog, Entry, Group, Line, Target, line_path};
use crate::project::{Command, ProjectEditor};
use crate::workbench::Workbench;
use crate::workbench::timeline::tests::{click, replace_field, setup};
use blue_data::project::{AutomationSnapshot, MixerEdit, ProjectOperation};
use gpui_kit::{self as gpui, App, Entity, TestAppContext, VisualTestContext};

const GAIN: &str = include_str!("../../../../../../../rust/fixtures/automation-gain.blue");
const ROW_ONE: &str = "timeline-automation-0-0";
const ROW_TWO: &str = "timeline-automation-0-1";
const MASTER_GAIN: &str = "timeline-automation-item-dB";

fn snapshot(project: &Entity<ProjectEditor>, cx: &App) -> AutomationSnapshot {
    project
        .read(cx)
        .history()
        .unwrap()
        .document()
        .automation_snapshot()
}

fn keys(view: &mut VisualTestContext, strokes: &[&str]) {
    for stroke in strokes {
        view.simulate_keystrokes(stroke);
        view.run_until_parked();
    }
}

fn open_master(view: &mut VisualTestContext, row: &'static str) {
    click(view, row);
    assert!(view.debug_bounds("timeline-automation-popup").is_some());
    keys(view, &["down", "down", "right"]);
    assert!(view.debug_bounds(MASTER_GAIN).is_some());
}

fn history(shell: &Entity<Workbench>, view: &mut VisualTestContext, command: Command<'_>) {
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(command, window, cx))
        });
    });
    view.run_until_parked();
}

#[gpui::test]
fn menu_assigns_colors_moves_and_removes_the_same_line(cx: &mut TestAppContext) {
    let xml = GAIN.replace(
        "<soundLayer name=\"Layer 1\">",
        "<soundLayer name=\"Layer 1\" customHeight=\"80\">",
    );
    let (directory, shell, project, mut view) = setup(cx, &xml);
    let original = cx.read(|cx| snapshot(&project, cx));
    let line = |cx: &App| {
        snapshot(&project, cx)
            .parameters
            .into_iter()
            .find(|p| p.id == "study-gain")
            .unwrap()
    };
    let score = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let score_rebuilds = cx.read(|cx| score.read(cx).score_rebuild_count());
    assert!(view.debug_bounds("timeline-automation-line-0-0").is_none());

    open_master(&mut view, ROW_ONE);
    click(&mut view, MASTER_GAIN);
    assert_eq!(
        cx.read(|cx| snapshot(&project, cx)).layers[0].ids,
        ["study-gain"]
    );
    assert!(cx.read(line).enabled);
    assert_eq!(
        cx.read(|cx| score.read(cx).score_rebuild_count()),
        score_rebuilds
    );
    assert!(view.debug_bounds("timeline-automation-line-0-0").is_some());

    click(&mut view, "timeline-automation-color-0-0");
    click(&mut view, "color-picker-preset-0");
    assert_eq!(cx.read(line).color, Some(0xef4444));

    open_master(&mut view, ROW_TWO);
    click(&mut view, MASTER_GAIN);
    let state = cx.read(|cx| snapshot(&project, cx));
    assert_eq!(state.layers[0].id, original.layers[0].id);
    assert_eq!(state.layers[1].id, original.layers[1].id);
    assert!(state.layers[0].ids.is_empty());
    assert_eq!(state.layers[1].ids, ["study-gain"]);
    assert!(view.debug_bounds("timeline-automation-line-0-1").is_none());
    assert_eq!(cx.read(line).color, Some(0x20dd00));
    assert_eq!(
        cx.read(line).points,
        original
            .parameters
            .into_iter()
            .find(|p| p.id == "study-gain")
            .unwrap()
            .points
    );
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Move Automation")
    );

    history(&shell, &mut view, Command::Undo);
    assert_eq!(cx.read(line).color, Some(0xef4444));
    history(&shell, &mut view, Command::Redo);
    assert_eq!(cx.read(line).color, Some(0x20dd00));

    open_master(&mut view, ROW_TWO);
    click(&mut view, MASTER_GAIN);
    assert!(!cx.read(line).enabled);
    assert!(
        cx.read(|cx| snapshot(&project, cx)).layers[1]
            .ids
            .is_empty()
    );
    history(&shell, &mut view, Command::Undo);
    history(&shell, &mut view, Command::Save);
    let reloaded = ProjectEditor::open(directory.path().join("score.blue"), true);
    let reloaded = reloaded.history().unwrap().document().automation_snapshot();
    assert_eq!(reloaded.layers[1].ids, ["study-gain"]);
    assert_eq!(reloaded.layers[1].selected, 0);
}

#[gpui::test]
fn catalog_change_dismisses_an_open_choice_and_missing_selection_can_recover(
    cx: &mut TestAppContext,
) {
    let xml = GAIN.replace(
        "<soundLayer name=\"Layer 1\">",
        "<soundLayer name=\"Layer 1\" customHeight=\"72\" automationSelectedIndex=\"0\"><parameterId>missing</parameterId><parameterId>study-gain</parameterId>",
    );
    let (_directory, shell, project, mut view) = setup(cx, &xml);
    assert!(view.debug_bounds("timeline-automation-line-0-0").is_some());
    assert!(view.debug_bounds("timeline-automation-color-0-0").is_none());
    click(&mut view, "timeline-automation-previous-0-0");
    assert_eq!(cx.read(|cx| snapshot(&project, cx)).layers[0].selected, 1);
    history(&shell, &mut view, Command::Undo);
    click(&mut view, "timeline-automation-next-0-0");
    assert_eq!(cx.read(|cx| snapshot(&project, cx)).layers[0].selected, 1);
    assert!(view.debug_bounds("timeline-automation-color-0-0").is_some());

    open_master(&mut view, ROW_ONE);
    keys(&mut view, &["escape"]);
    assert!(view.debug_bounds(MASTER_GAIN).is_none());
    open_master(&mut view, ROW_ONE);
    let score = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let epoch = cx.read(|cx| score.read(cx).automation.epoch);
    let parameter = cx
        .read(|cx| snapshot(&project, cx))
        .parameters
        .into_iter()
        .find(|p| p.id == "study-gain")
        .unwrap();
    let patch = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .mixer_patch(MixerEdit::SetEnabled { enabled: false })
    });
    history(&shell, &mut view, ProjectOperation::Mixer(patch).into());
    assert!(view.debug_bounds(MASTER_GAIN).is_none());
    assert!(view.debug_bounds("timeline-automation-color-0-0").is_none());

    // A choice queued by the old menu cannot settle a new popup or mutate the row.
    click(&mut view, ROW_ONE);
    view.update(|window, cx| {
        score.update(cx, |timeline, cx| {
            timeline.choose_automation(
                epoch,
                AutomationEdit::Remove {
                    owner: parameter.owner,
                    id: parameter.id,
                },
                false,
                window,
                cx,
            )
        });
    });
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| snapshot(&project, cx)).layers[0].ids,
        ["missing", "study-gain"]
    );
    assert!(view.debug_bounds("timeline-automation-popup").is_some());
    click(&mut view, "timeline-automation-item-Cleanup Missing (1)");
    assert_eq!(
        cx.read(|cx| snapshot(&project, cx)).layers[0].ids,
        ["study-gain"]
    );
    history(&shell, &mut view, Command::Undo);
    history(&shell, &mut view, Command::Undo);
    assert!(view.debug_bounds("timeline-automation-color-0-0").is_some());
    open_master(&mut view, ROW_ONE);
    assert!(view.debug_bounds(MASTER_GAIN).is_some());
}

fn group<'a>(folder: &'a Group, label: &str) -> &'a Group {
    folder
        .entries
        .iter()
        .find_map(|entry| match entry {
            Entry::Group(child) if child.label == label => Some(child),
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing group {label}"))
}

fn target<'a>(folder: &'a Group, label: &str) -> &'a Target {
    folder
        .entries
        .iter()
        .find_map(|entry| match entry {
            Entry::Target(child) if child.label == label => Some(child),
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing target {label}"))
}

#[test]
fn mixer_category_uses_subchannels_without_renaming_the_authored_strip() {
    use blue_data::project::ProjectDocument;
    let xml = GAIN.replacen(
        "</channelList>",
        r#"</channelList>
        <channelList list="subChannels">
          <channel><name>Sub-Channels</name><outChannel>Master</outChannel>
            <parameter name="Volume" label="dB" uniqueId="bus-gain" min="-96" max="12" value="0" bdresolution="-1"/>
          </channel>
        </channelList>"#,
        1,
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "labels.blue", "catalog").ok);
    let score = doc.keyed_score_timeline();
    let snapshot = doc.automation_snapshot();
    let bus = snapshot
        .parameters
        .iter()
        .find(|p| p.id == "bus-gain")
        .unwrap();
    assert_eq!(bus.path, ["Mixer", "Sub-Channels", "Sub-Channels"]);
    assert_eq!(line_path(bus), "Mixer / Subchannels / Sub-Channels / dB");
    let catalog = Catalog::new(snapshot, &score);
    let menu = catalog.menu(&catalog.rows[&score[0].layers[0].key.to_opaque_id()]);
    let category = group(group(&menu, "Mixer"), "Subchannels");
    target(group(category, "Sub-Channels"), "dB");
}

#[test]
fn catalog_preserves_track_link_and_qualifies_same_caption_chain_entries() {
    use blue_data::project::ProjectDocument;
    let linked = crate::workbench::mixer_test::linked_study_xml();
    let start = linked.find("<effect>").unwrap();
    let last = linked.find("</effect>").unwrap() + "</effect>".len();
    let duplicate = linked[start..last].replace("master-pre-gain", "another-gain");
    let xml = format!("{}{duplicate}{}", &linked[..last], &linked[last..]);
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "linked.blue", "catalog").ok);
    let score = doc.keyed_score_timeline();
    let catalog = Catalog::new(doc.automation_snapshot(), &score);
    let row =
        |group: usize, row: usize| &catalog.rows[&score[group].layers[row].key.to_opaque_id()];

    let sound = catalog.menu(row(0, 0));
    let master = group(group(&sound, "Mixer"), "Master");
    let pre = group(master, "Pre-Effects");
    for (index, id) in ["master-pre-gain", "another-gain"].into_iter().enumerate() {
        let effect = group(pre, &format!("Gain ({})", index + 1));
        let Entry::Target(first) = &effect.entries[0] else {
            panic!("Expected a control")
        };
        assert!(matches!(&first.edit, AutomationEdit::Assign { id: actual, .. } if actual == id));
    }

    let track = catalog.menu(row(1, 0));
    let track_channel = group(&track, "Track Channel");
    let send = group(group(track_channel, "Pre-Effects"), "Send: Bus");
    assert!(matches!(send.entries[0], Entry::Target(_)));
    assert!(matches!(
        target(track_channel, "dB").edit,
        AutomationEdit::Assign { .. }
    ));
    assert!(
        !track
            .entries
            .iter()
            .any(|entry| matches!(entry, Entry::Group(g) if g.label == "Mixer"))
    );

    let unlinked = catalog.menu(row(2, 1));
    assert!(
        matches!(unlinked.entries.as_slice(), [Entry::Detail(text)] if text == "No automation targets")
    );
}

#[gpui::test]
fn moving_score_to_a_float_revokes_the_docked_menu_and_keeps_the_same_project(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut main) = setup(cx, GAIN);
    let (panel, score) = cx.read(|cx| {
        let shell = shell.read(cx);
        let panel = shell
            .pane_for(crate::workbench::PanelKey::Score, cx)
            .unwrap();
        (panel.entity_id().into(), shell.timeline.clone().unwrap())
    });
    open_master(&mut main, ROW_ONE);
    let epoch = cx.read(|cx| score.read(cx).automation.epoch);
    main.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.float_panels(panel, false, window, cx))
    });
    main.run_until_parked();
    assert!(main.debug_bounds("timeline-automation-popup").is_none());
    let host = cx.read(|cx| shell.read(cx).timeline_host(cx).unwrap());
    let mut child = VisualTestContext::from_window(host, cx);
    child.update(|window, _| window.refresh());
    child.run_until_parked();
    open_master(&mut child, ROW_ONE);

    let gain = cx
        .read(|cx| snapshot(&project, cx))
        .parameters
        .into_iter()
        .find(|p| p.id == "study-gain")
        .unwrap();
    main.update(|window, cx| {
        score.update(cx, |timeline, cx| {
            timeline.choose_automation(
                epoch,
                AutomationEdit::Assign {
                    owner: gain.owner,
                    id: gain.id,
                    enable: true,
                },
                false,
                window,
                cx,
            )
        });
    });
    child.run_until_parked();
    assert!(
        cx.read(|cx| snapshot(&project, cx)).layers[0]
            .ids
            .is_empty()
    );
    assert!(child.debug_bounds(MASTER_GAIN).is_some());

    click(&mut child, MASTER_GAIN);
    assert_eq!(
        cx.read(|cx| snapshot(&project, cx)).layers[0].ids,
        ["study-gain"]
    );
    main.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.dock_floating(panel, false, window, cx)
        })
    });
    main.run_until_parked();
    open_master(&mut main, ROW_ONE);
    assert!(main.debug_bounds(MASTER_GAIN).is_some());
}

#[gpui::test]
fn arrangement_changes_refresh_automation_without_rebuilding_score(cx: &mut TestAppContext) {
    use blue_data::project::ArrangementEdit;
    let fixture = include_str!("../../../../../../../rust/fixtures/bsb-controls.blue");
    let (_dir, shell, project, mut view) = setup(cx, fixture);
    let score = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let state = cx.read(|cx| snapshot(&project, cx));
    let row_id = state.layers[0].id.clone();
    let assignment = state
        .parameters
        .iter()
        .find(|p| p.id == "gain-id")
        .unwrap()
        .owner
        .clone();
    let rebuilds = cx.read(|cx| score.read(cx).score_rebuild_count());
    let instrument_heading = |cx: &App| {
        let catalog = &score.read(cx).automation.catalog;
        let root = catalog.menu(&catalog.rows[&row_id]);
        root.entries.into_iter().find_map(|entry| match entry {
            Entry::Group(group) if group.label == "Instrument" => {
                group.entries.into_iter().find_map(|entry| match entry {
                    Entry::Group(instrument) => Some(instrument.label),
                    _ => None,
                })
            }
            _ => None,
        })
    };
    assert_eq!(cx.read(instrument_heading).as_deref(), Some("1) Signal"));

    for (edit, label) in [
        (
            ArrangementEdit::Rename {
                target: assignment.clone(),
                name: "Renamed".into(),
            },
            Some("1) Renamed"),
        ),
        (
            ArrangementEdit::Renumber {
                target: assignment.clone(),
                id: "8".into(),
            },
            Some("8) Renamed"),
        ),
        (
            ArrangementEdit::SetEnabled {
                target: assignment.clone(),
                enabled: false,
            },
            None,
        ),
        (
            ArrangementEdit::SetEnabled {
                target: assignment.clone(),
                enabled: true,
            },
            Some("8) Renamed"),
        ),
    ] {
        click(&mut view, ROW_ONE);
        assert!(view.debug_bounds("timeline-automation-popup").is_some());
        let patch = cx.read(|cx| {
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .arrangement_patch(edit)
        });
        history(
            &shell,
            &mut view,
            ProjectOperation::Arrangement(patch).into(),
        );
        assert!(view.debug_bounds("timeline-automation-popup").is_none());
        assert_eq!(cx.read(instrument_heading).as_deref(), label);
        assert_eq!(cx.read(|cx| score.read(cx).score_rebuild_count()), rebuilds);
    }
    history(&shell, &mut view, Command::Undo);
    assert_eq!(cx.read(instrument_heading), None);
    history(&shell, &mut view, Command::Redo);
    assert_eq!(cx.read(instrument_heading).as_deref(), Some("8) Renamed"));
}

#[gpui::test]
fn failed_draft_settlement_preserves_the_automation_redo_and_allows_explicit_cancel(
    cx: &mut TestAppContext,
) {
    use std::sync::atomic::Ordering;
    const DURATION: &str = "score-properties-duration";
    let (_dir, shell, project, mut view) = setup(cx, GAIN);
    open_master(&mut view, ROW_ONE);
    click(&mut view, MASTER_GAIN);
    history(&shell, &mut view, Command::Undo);

    click(&mut view, "timeline-block-0-0-0");
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    replace_field(&mut view, DURATION, "0");
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    let accepted = cx.read(|cx| snapshot(&project, cx));
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |player, _| player.watch_edits()));

    open_master(&mut view, ROW_ONE);
    click(&mut view, MASTER_GAIN);
    assert!(cx.has_pending_prompt());
    assert!(view.debug_bounds("timeline-automation-popup").is_none());
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    assert_eq!(
        cx.read(|cx| snapshot(&project, cx)).revision,
        accepted.revision
    );
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().redo_label()),
        Some("Assign Automation")
    );
    assert!(!token.load(Ordering::Acquire));

    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    click(&mut view, DURATION);
    keys(&mut view, &["escape"]);
    assert!(!cx.read(|cx| shell.read(cx).property_draft(cx)));
    history(&shell, &mut view, Command::Redo);
    assert_eq!(
        cx.read(|cx| snapshot(&project, cx)).layers[0].ids,
        ["study-gain"]
    );
    assert!(token.load(Ordering::Acquire));

    replace_field(&mut view, DURATION, "5");
    let current = cx.read(|cx| snapshot(&project, cx));
    let gain = current
        .parameters
        .iter()
        .find(|p| p.id == "study-gain")
        .unwrap();
    let op = cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        ProjectOperation::Automation(history.document().automation_patch(
            current.layers[0].id.clone(),
            AutomationEdit::Remove {
                owner: gain.owner.clone(),
                id: gain.id.clone(),
            },
        ))
    });
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(!shell.apply_project_command(op.into(), window, cx));
        });
    });
    view.run_until_parked();
    let (title, message) = cx.pending_prompt().expect("expected a retry prompt");
    assert!(format!("{title}{message}").contains("Reopen Automation and choose again"));
    assert!(!cx.read(|cx| shell.read(cx).property_draft(cx)));
    let after = cx.read(|cx| snapshot(&project, cx));
    assert_eq!(after.revision, current.revision + 1);
    assert_eq!(after.layers[0].ids, ["study-gain"]);
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    open_master(&mut view, ROW_ONE);
    click(&mut view, MASTER_GAIN);
    assert!(
        cx.read(|cx| snapshot(&project, cx)).layers[0]
            .ids
            .is_empty()
    );
}

#[gpui::test]
fn hex_color_waits_for_valid_enter_and_drops_old_picker_callbacks(cx: &mut TestAppContext) {
    const SWATCH: &str = "timeline-automation-color-0-0";
    const HEX: &str = "color-picker-hex";
    let xml = GAIN.replace(
        "<soundLayer name=\"Layer 1\">",
        "<soundLayer name=\"Layer 1\" customHeight=\"80\">",
    );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let score = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let gain = |cx: &App| {
        snapshot(&project, cx)
            .parameters
            .into_iter()
            .find(|p| p.id == "study-gain")
            .unwrap()
    };
    open_master(&mut view, ROW_ONE);
    click(&mut view, MASTER_GAIN);
    let before = cx.read(|cx| snapshot(&project, cx)).revision;

    click(&mut view, SWATCH);
    let old_epoch = cx.read(|cx| score.read(cx).automation.epoch);
    replace_field(&mut view, HEX, "#fail00");
    keys(&mut view, &["enter"]);
    assert!(view.debug_bounds(HEX).is_some());
    assert_eq!(cx.read(|cx| snapshot(&project, cx)).revision, before);
    assert_eq!(cx.read(gain).color, Some(0x20dd00));

    replace_field(&mut view, HEX, "#f01534");
    keys(&mut view, &["enter"]);
    assert!(view.debug_bounds(HEX).is_none());
    assert_eq!(cx.read(gain).color, Some(0xf01534));
    assert_eq!(cx.read(|cx| snapshot(&project, cx)).revision, before + 1);

    click(&mut view, SWATCH);
    let p = cx.read(gain);
    view.update(|window, cx| {
        score.update(cx, |timeline, cx| {
            timeline.choose_automation(
                old_epoch,
                AutomationEdit::Color {
                    owner: p.owner,
                    id: p.id,
                    color: 0x334477,
                },
                false,
                window,
                cx,
            )
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds(HEX).is_some());
    assert_eq!(cx.read(gain).color, Some(0xf01534));
    keys(&mut view, &["escape"]);
    assert!(view.debug_bounds(HEX).is_none());
    history(&shell, &mut view, Command::Undo);
    assert_eq!(cx.read(gain).color, Some(0x20dd00));
    history(&shell, &mut view, Command::Redo);
    assert_eq!(cx.read(gain).color, Some(0xf01534));
}

#[test]
fn shared_parameter_labels_use_distinct_names_in_menu_and_line_path() {
    use blue_data::project::ProjectDocument;
    let xml = include_str!("../../../../../../../rust/fixtures/mixer-insert-study.blue").replace(
        r#"<parameter name="gain" uniqueId="master-pre-gain" min="0" max="1" value="0.25" bdresolution="-1"/>"#,
        r#"<parameter name="trim" label="Amount" uniqueId="pre-trim" min="0" max="1" value="0.45" bdresolution="-1"/>
           <parameter name="gain" label="Amount" uniqueId="master-pre-gain" min="0" max="1" value="0.25" bdresolution="-1"/>"#,
    );
    let xml = xml.replace("<soundLayer name=\"Layer 1\">",
        "<soundLayer name=\"Layer 1\" automationSelectedIndex=\"1\"><parameterId>master-pre-gain</parameterId><parameterId>pre-trim</parameterId>");
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "labels.blue", "catalog");
    assert!(report.ok, "{report:?}");
    let groups = doc.keyed_score_timeline();
    let catalog = Catalog::new(doc.automation_snapshot(), &groups);
    let row = &catalog.rows[&groups[0].layers[0].key.to_opaque_id()];
    let menu = catalog.menu(row);
    let effect = group(
        group(group(group(&menu, "Mixer"), "Master"), "Pre-Effects"),
        "Gain",
    );
    for (index, (label, id)) in [
        ("Amount (gain)", "master-pre-gain"),
        ("Amount (trim)", "pre-trim"),
    ]
    .into_iter()
    .enumerate()
    {
        let Entry::Target(choice) = &effect.entries[index] else {
            panic!("Expected a parameter")
        };
        assert_eq!(&choice.label, label);
        assert!(matches!(&choice.edit, AutomationEdit::Remove { id: actual, .. } if actual == id));
        let Line::Resolved(parameter) = catalog.line(row, index) else {
            panic!("Expected a resolved line")
        };
        assert_eq!(
            line_path(parameter),
            format!("Mixer / Master / Pre-Effects / Gain (1) / {label}")
        );
    }
}

#[gpui::test]
fn removing_two_siblings_updates_a_nested_automation_owner_path(cx: &mut TestAppContext) {
    use super::Membership;
    use blue_data::project::SelectionEdit;
    let mixer = GAIN
        .split_once("<mixer>")
        .unwrap()
        .1
        .split_once("</mixer>")
        .unwrap()
        .0;
    let fixture = crate::test_support::TARGETS;
    let start = fixture
        .find(r#"<soundObject type="blue.soundObject.GenericScore">"#)
        .unwrap();
    let end = fixture[start..].find("</soundObject>").unwrap() + start + "</soundObject>".len();
    let xml = format!("{}{}{}", &fixture[..end], &fixture[start..end], &fixture[end..])
        .replacen("<score>", &format!("<mixer>{mixer}</mixer><score>"), 1)
        .replace("<soundLayer name=\"Inner\">",
            "<soundLayer name=\"Inner\" customHeight=\"80\" automationSelectedIndex=\"0\"><parameterId>study-gain</parameterId>");
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let score = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let (targets, nested, outer) = cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        let groups = history.document().keyed_score_timeline();
        let layer = &groups[0].layers[0];
        (
            layer.objects[..2]
                .iter()
                .map(|object| object.target.clone().unwrap())
                .collect(),
            layer.objects[2].key.clone(),
            layer.key.to_opaque_id(),
        )
    });
    let owner_path = |cx: &App| {
        let catalog = &score.read(cx).automation.catalog;
        let menu = catalog.menu(&catalog.rows[&outer]);
        let master = group(group(&menu, "Mixer"), "Master");
        let Membership::Elsewhere(path) = &target(master, "dB").kind else {
            panic!("Expected nested owner")
        };
        path.clone()
    };
    assert!(cx.read(owner_path).contains("Nested (3) / Inner"));
    view.update(|_, cx| {
        score.update(cx, |timeline, cx| {
            timeline.navigate(&crate::workbench::timeline::Navigate::Enter(nested), cx)
        })
    });
    view.run_until_parked();
    open_master(&mut view, ROW_ONE);
    let op = cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        ProjectOperation::Selection(
            history
                .document()
                .selection_patch(SelectionEdit::Remove { targets }),
        )
    });
    history(&shell, &mut view, op.into());
    assert!(view.debug_bounds("timeline-automation-popup").is_none());
    assert!(view.debug_bounds("timeline-back").is_some());
    assert!(cx.read(owner_path).contains("Nested (1) / Inner"));

    history(&shell, &mut view, Command::Undo);
    assert!(cx.read(owner_path).contains("Nested (3) / Inner"));
}

#[gpui::test]
fn chain_changes_rebuild_open_score_menus_through_history(cx: &mut TestAppContext) {
    use blue_data::project::MixerTap;
    fn in_chain(group: &Group, key: &str, chain: Option<&str>) -> Option<String> {
        group.entries.iter().find_map(|entry| match entry {
            Entry::Group(child) => in_chain(child, key, match child.label.as_str() {
                "Pre-Effects" | "Post-Effects" => Some(&child.label),
                _ => chain,
            }),
            Entry::Target(target) if matches!(&target.edit, AutomationEdit::Assign { owner, .. } if owner == key) => chain.map(str::to_owned),
            _ => None,
        })
    }
    let xml = crate::workbench::mixer_test::linked_study_xml();
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let score = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let state = cx.read(|cx| snapshot(&project, cx));
    for label in ["Gain", "Send: Bus"] {
        let owner = state
            .parameters
            .iter()
            .find(|p| p.owner_label == label && p.path.iter().any(|s| s == "Pre-Effects"))
            .unwrap()
            .owner
            .clone();
        let position = |cx: &App| {
            let catalog = &score.read(cx).automation.catalog;
            catalog
                .rows
                .values()
                .find_map(|row| in_chain(&catalog.menu(row), &owner, None))
        };
        assert_eq!(cx.read(position).as_deref(), Some("Pre-Effects"));
        for (edit, expected) in [
            (
                MixerEdit::MoveEntry {
                    target: owner.clone(),
                    tap: MixerTap::Post,
                    index: 0,
                },
                Some("Post-Effects"),
            ),
            (
                MixerEdit::RemoveEntry {
                    target: owner.clone(),
                },
                None,
            ),
        ] {
            let before = cx.read(position);
            click(&mut view, ROW_ONE);
            assert!(view.debug_bounds("timeline-automation-popup").is_some());
            let patch = cx.read(|cx| {
                project
                    .read(cx)
                    .history()
                    .unwrap()
                    .document()
                    .mixer_patch(edit)
            });
            history(&shell, &mut view, ProjectOperation::Mixer(patch).into());
            assert!(view.debug_bounds("timeline-automation-popup").is_none());
            assert_eq!(cx.read(position).as_deref(), expected);
            history(&shell, &mut view, Command::Undo);
            assert_eq!(cx.read(position), before);
            history(&shell, &mut view, Command::Redo);
            assert_eq!(cx.read(position).as_deref(), expected);
        }
    }
}
