//! Reach builder authoring through the Orchestra menu and project history.
use super::{click, edit, rows::menu, setup, show};
use crate::project::{InstrumentTab, ProjectEditor};
use blue_data::project::{ArrangementEdit, ProjectOperation};
use gpui_kit::{self as gpui, TestAppContext, VisualTestContext};
use std::{fs, io::Write, sync::atomic::Ordering};

const BSB: &str = "blue.orchestra.BlueSynthBuilder";
const GENERIC: &str = "blue.orchestra.GenericInstrument";
const CONVERT_LABEL: &str = "Convert Instrument to Blue Synth Builder";

fn assert_design_mode(view: &mut VisualTestContext) {
    assert!(view.debug_bounds("bsb-design-canvas").is_some());
    assert!(view.debug_bounds("bsb-property-sheet").is_some());
}

#[gpui::test]
fn add_builder_from_toolbar_and_row_submenu(cx: &mut TestAppContext) {
    let probe = crate::style::probe::Probe::start();
    let (_dir, _shell, project, mut view) = setup(cx);
    for heading in ["Use", "Instr ID", "Instr Name"] {
        probe.assert_label(
            heading,
            crate::style::TextRole::Headline,
            gpui::rgb(crate::style::palette::MUTED).into(),
        );
    }
    probe.assert_label(
        "Add",
        crate::style::TextRole::Body,
        gpui::rgb(crate::style::palette::BRIGHT).into(),
    );
    for (text, color) in [
        ("Instrument", crate::style::palette::BRIGHT),
        ("UDO", crate::style::palette::MUTED),
    ] {
        probe.assert_label(text, crate::style::TextRole::Body, gpui::rgb(color).into());
    }
    drop(probe);
    let original = cx.read(|cx| project.read(cx).instruments().to_vec());

    click(&mut view, "orchestra-add");
    click(&mut view, "orchestra-add-bsb");

    menu(&mut view, "instrument-0");
    view.simulate_keystrokes("down down enter");
    view.run_until_parked();
    click(&mut view, "orchestra-add-bsb");

    let added = cx.read(|cx| {
        let project = project.read(cx);
        let rows = project.instruments();
        assert_eq!(&rows[..3], original);
        assert_eq!(project.selected_instrument(), Some(original[0].id.as_str()));
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[3].arrangement_id, "4");
        assert_eq!(rows[4].arrangement_id, "5");
        let history = project.history().unwrap();
        assert_eq!(
            history.undo_label(),
            Some(ArrangementEdit::AddBsb {}.label())
        );
        for row in &rows[3..] {
            assert_eq!(row.kind, BSB);
            assert!(row.enabled);
            assert!(history.document().bsb_interface(&row.id).is_ok());
        }
        assert_ne!(rows[3].id, rows[4].id);
        assert!(history.dirty());
        rows[3..].to_vec()
    });

    click(&mut view, "instrument-4");
    assert_design_mode(&mut view);
    click(&mut view, "bsb-edit-mode");
    assert!(view.debug_bounds("bsb-performance").is_some());
    click(&mut view, "instrument-3");
    assert_design_mode(&mut view);
    click(&mut view, "instrument-4");
    assert!(view.debug_bounds("bsb-performance").is_some());

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(project.read(cx).instruments().len(), 4));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(&project.read(cx).instruments()[3..], added));
    click(&mut view, "instrument-4");
    assert!(view.debug_bounds("bsb-performance").is_some());
}

#[gpui::test]
fn opening_an_authored_builder_keeps_an_existing_builders_mode(cx: &mut TestAppContext) {
    let xml = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../rust/fixtures/bsb-controls.blue"
    ));
    let (_dir, shell, mut view) = crate::test_support::open_score(cx, xml, true);
    show(&mut view, &shell);
    assert!(view.debug_bounds("bsb-performance").is_some());
    click(&mut view, "orchestra-add");
    click(&mut view, "orchestra-add-bsb");
    assert!(view.debug_bounds("bsb-performance").is_some());
    click(&mut view, "instrument-1");
    assert_design_mode(&mut view);
    click(&mut view, "instrument-0");
    assert!(view.debug_bounds("bsb-performance").is_some());
}

#[gpui::test]
fn convert_builder_saves_reopens_and_replays(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    let (original, old_body) = cx.read(|cx| {
        let editor = project.read(cx);
        let original = editor.instruments().to_vec();
        let old_body = editor
            .instrument_editor(InstrumentTab::Body)
            .unwrap()
            .clone();
        (original, old_body)
    });

    menu(&mut view, "instrument-2");
    click(&mut view, "orchestra-convert-bsb");
    if view.debug_bounds("orchestra-convert-bsb").is_some() {
        view.simulate_keystrokes("escape");
        view.run_until_parked();
    }
    cx.read(|cx| {
        let project = project.read(cx);
        assert_eq!(project.instruments(), original);
        assert!(!project.history().unwrap().dirty());
    });

    let token = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    assert!(!token.load(Ordering::Acquire));
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-convert-bsb");
    assert!(token.load(Ordering::Acquire));
    assert_design_mode(&mut view);
    let (converted, csd, disk_csd) = cx.read(|cx| {
        let project = project.read(cx);
        let row = &project.instruments()[0];
        assert_eq!(row.id, original[0].id);
        assert_eq!(row.arrangement_id, original[0].arrangement_id);
        assert_eq!(row.name, original[0].name);
        assert_eq!(row.text, original[0].text);
        assert_eq!(row.kind, BSB);
        assert_eq!(&project.instruments()[1..], &original[1..]);
        assert_eq!(project.selected_instrument(), Some(row.id.as_str()));
        assert_ne!(
            project.instrument_editor(InstrumentTab::Body),
            Some(&old_body)
        );
        let history = project.history().unwrap();
        assert_eq!(history.undo_label(), Some(CONVERT_LABEL));
        assert!(history.dirty());
        let csd = project.csd().unwrap();
        assert!(csd.contains("poscil aEnv, p4"));
        (row.clone(), csd, history.document().to_disk_csd().unwrap())
    });

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let file = dir.path().join("voices.blue");
    let reopened = ProjectEditor::open(file.clone(), true);
    assert_eq!(reopened.instruments()[0].kind, BSB);
    assert_eq!(reopened.csd().unwrap(), csd);
    let reopened_document = reopened.history().unwrap().document();
    let reopened_disk_csd = reopened_document.to_disk_csd().unwrap();
    assert_eq!(reopened_disk_csd, disk_csd);
    assert_eq!(
        reopened_document.project().unwrap().save_xml(),
        fs::read_to_string(file).unwrap()
    );

    // An opted-in offline check can render the CSD from the same reopened
    // document. The ordinary test creates only the temporary project above.
    if let Some(path) = std::env::var_os("BLUE_CONVERTED_BSB_CSD") {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap()
            .write_all(reopened_disk_csd.as_bytes())
            .unwrap();
    }

    click(&mut view, "bsb-edit-mode");
    assert!(view.debug_bounds("bsb-performance").is_some());
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(view.debug_bounds("instrument-body").is_some());
    cx.read(|cx| {
        let project = project.read(cx);
        assert_eq!(project.instruments(), original);
        assert_eq!(project.selected_instrument(), Some(original[0].id.as_str()));
        assert!(project.history().unwrap().dirty());
    });

    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(view.debug_bounds("bsb-performance").is_some());
    cx.read(|cx| {
        let project = project.read(cx);
        assert_eq!(project.instruments()[0], converted);
        assert_eq!(project.selected_instrument(), Some(converted.id.as_str()));
        assert_eq!(project.csd().unwrap(), csd);
        assert!(!project.history().unwrap().dirty());
    });

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-convert-bsb");
    assert_design_mode(&mut view);
}

#[gpui::test]
fn pending_code_and_redo_survive_rejected_conversion(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    click(&mut view, "instrument-use-0");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    const AUTHORED: &str = "out 0, 0";
    edit(&mut view, &project, AUTHORED);
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-convert-bsb");
    assert!(
        cx.pending_prompt()
            .unwrap()
            .1
            .contains("Finish editing the project text")
    );
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        assert!(project.pending(cx));
        assert_eq!(project.instruments()[0].kind, GENERIC);
        let history = project.history().unwrap();
        assert_eq!(history.redo_label(), Some("Disable Instrument"));
        assert!(!history.dirty());
        assert_eq!(
            project
                .instrument_editor(InstrumentTab::Body)
                .unwrap()
                .read(cx)
                .value()
                .as_ref(),
            AUTHORED
        );
    });

    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-convert-bsb");
    cx.read(|cx| {
        let project = project.read(cx);
        assert_eq!(project.instruments()[0].kind, BSB);
        assert_eq!(project.instruments()[0].text.as_deref(), Some(AUTHORED));
        assert!(!project.pending(cx));
    });
}

#[gpui::test]
fn stale_conversion_menu_cannot_convert_the_reordered_assignment(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    menu(&mut view, "instrument-0");
    assert!(view.debug_bounds("orchestra-convert-bsb").is_some());
    view.update(|window, cx| {
        let editor = project.read(cx);
        let document = editor.history().unwrap().document();
        let op =
            ProjectOperation::Arrangement(document.arrangement_patch(ArrangementEdit::Renumber {
                target: editor.instruments()[0].id.clone(),
                id: "8".into(),
            }));
        shell.update(cx, |shell, cx| shell.project_command(op.into(), window, cx));
    });
    view.run_until_parked();
    if view.debug_bounds("orchestra-convert-bsb").is_some() {
        click(&mut view, "orchestra-convert-bsb");
    }
    cx.read(|cx| {
        let project = project.read(cx);
        assert_eq!(project.instruments()[0].kind, GENERIC);
        assert_eq!(project.instruments()[2].kind, GENERIC);
        assert_eq!(project.instruments()[2].arrangement_id, "8");
        assert_eq!(
            project.history().unwrap().undo_label(),
            Some("Renumber Instrument")
        );
    });
}

#[gpui::test]
fn row_add_submenu_appends_each_instrument_kind_without_changing_selection(
    cx: &mut TestAppContext,
) {
    let (dir, _, project, mut view) = setup(cx);
    click(&mut view, "instrument-1");
    let original = cx.read(|cx| project.read(cx).instruments().to_vec());
    let kinds = [
        ("orchestra-add-generic", GENERIC),
        ("orchestra-add-python", "blue.orchestra.PythonInstrument"),
        (
            "orchestra-add-javascript",
            "blue.orchestra.JavaScriptInstrument",
        ),
        ("orchestra-add-blue-x7", "blue.orchestra.BlueX7"),
        ("orchestra-add-bsb", BSB),
    ];
    for (index, (selector, kind)) in kinds.into_iter().enumerate() {
        menu(&mut view, "instrument-0");
        view.simulate_keystrokes("down down enter");
        view.run_until_parked();
        click(&mut view, selector);
        cx.read(|cx| {
            let project = project.read(cx);
            let rows = project.instruments();
            assert_eq!(&rows[..original.len()], original);
            assert_eq!(project.selected_instrument(), Some(original[1].id.as_str()));
            assert_eq!(rows.len(), original.len() + index + 1);
            let added = rows.last().unwrap();
            assert_eq!(added.kind, kind);
            assert_eq!(added.arrangement_id, rows.len().to_string());
            assert!(added.enabled);
        });
    }
    let current = cx.read(|cx| project.read(cx).instruments().to_vec());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            project.read(cx).instruments(),
            &current[..current.len() - 1]
        )
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(project.read(cx).instruments(), current));

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("voices.blue"), true);
    assert_eq!(
        reopened
            .instruments()
            .iter()
            .map(|row| (row.arrangement_id.as_str(), row.kind))
            .collect::<Vec<_>>(),
        current
            .iter()
            .map(|row| (row.arrangement_id.as_str(), row.kind))
            .collect::<Vec<_>>()
    );
}
