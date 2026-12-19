use super::{MAX_PRESET_BYTES, StagedExport, read_preset, suggested_name};
use gpui_kit::{TestAppContext, VisualTestContext, component::WindowExt};
use std::fs;

#[test]
fn reads_native_preset_paths_as_utf8_and_checks_the_extension() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("Réglages.PRESET");
    let xml = r#"<preset name="Doux" uniqueId="p"/>"#;
    fs::write(&path, xml).unwrap();
    assert_eq!(read_preset(&path).unwrap(), xml);

    let wrong_extension = temp.path().join("Réglages.xml");
    fs::write(&wrong_extension, xml).unwrap();
    assert!(
        read_preset(&wrong_extension)
            .unwrap_err()
            .contains(".preset")
    );

    fs::write(&path, [0xff]).unwrap();
    assert!(read_preset(&path).is_err());

    let directory = temp.path().join("folder.preset");
    fs::create_dir(&directory).unwrap();
    assert!(read_preset(&directory).unwrap_err().contains("regular"));
}

#[test]
fn rejects_oversized_preset_before_reading_it() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("too-large.preset");
    fs::File::create(&path)
        .unwrap()
        .set_len(MAX_PRESET_BYTES + 1)
        .unwrap();
    assert!(read_preset(&path).unwrap_err().contains("192 MiB"));
}

#[test]
fn cancelling_staged_export_keeps_original_and_removes_temporary_file() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("Dynamics.PRESET");
    fs::write(&path, "original").unwrap();
    let staged = StagedExport::prepare(path.clone(), "replacement").unwrap();
    let staged_path = staged.file.path().to_path_buf();

    assert_eq!(fs::read_to_string(&path).unwrap(), "original");
    drop(staged);
    assert!(!staged_path.exists());

    StagedExport::prepare(path.clone(), "replacement")
        .unwrap()
        .publish()
        .unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "replacement");
}

#[test]
fn explicit_new_destination_cannot_replace_a_competing_file() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("Dynamics.preset");
    let staged = StagedExport::prepare(path.clone(), "exported").unwrap();
    let staged_path = staged.file.path().to_path_buf();

    fs::write(&path, "created after staging").unwrap();
    assert!(staged.publish().unwrap_err().contains("already exists"));
    assert_eq!(fs::read_to_string(path).unwrap(), "created after staging");
    assert!(!staged_path.exists());
}

#[test]
fn confirmed_replacement_keeps_a_destination_changed_after_staging() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("Dynamics.preset");
    fs::write(&path, "original").unwrap();
    let staged = StagedExport::prepare(path.clone(), "exported").unwrap();
    let staged_path = staged.file.path().to_path_buf();

    fs::write(&path, "external").unwrap();
    assert!(
        staged
            .publish()
            .unwrap_err()
            .contains("changed while exporting")
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "external");
    assert!(!staged_path.exists());
}

#[test]
fn appending_export_extension_cannot_replace_a_competing_file() {
    let temp = tempfile::tempdir().unwrap();
    let choice = temp.path().join("Dynamics.backup");
    let destination = temp.path().join("Dynamics.backup.preset");
    StagedExport::prepare(choice.clone(), "first export")
        .unwrap()
        .publish()
        .unwrap();
    assert_eq!(fs::read_to_string(&destination).unwrap(), "first export");

    let staged = StagedExport::prepare(choice, "replacement").unwrap();
    let staged_path = staged.file.path().to_path_buf();
    assert!(staged.publish().unwrap_err().contains("already exists"));
    assert_eq!(fs::read_to_string(destination).unwrap(), "first export");
    assert!(!staged_path.exists());
}

#[test]
fn suggested_names_remove_path_separators_and_control_characters() {
    assert_eq!(
        suggested_name("  Amp/ENV\\Level\n*  "),
        "Amp_ENV_Level__.preset"
    );
    assert_eq!(suggested_name(" "), "presets.preset");
}

use gpui_kit as gpui;

#[gpui::test]
fn import_picker_cannot_publish_after_cancellation_or_manager_dismissal(cx: &mut TestAppContext) {
    const BUILDER: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../rust/crates/blue-data/tests/bsb-controls.blue"
    ));
    let (dir, shell, mut view) = crate::test_support::open_score(cx, BUILDER, true);
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    let surface = cx.read(|cx| {
        shell
            .read(cx)
            .orchestra
            .as_ref()
            .unwrap()
            .read(cx)
            .surface
            .clone()
    });
    let path = dir.path().join("import.preset");
    fs::write(&path, r#"<preset name="Imported" uniqueId="original"/>"#).unwrap();

    let open = |view: &mut VisualTestContext| {
        view.update(|window, cx| {
            surface.update(cx, |surface, cx| {
                super::super::manager::open(surface, window, cx);
            });
            assert!(window.has_active_dialog(cx));
        });
        view.run_until_parked();
    };
    let import = |view: &mut VisualTestContext| {
        view.update(|window, cx| {
            surface.update(cx, |surface, cx| {
                surface.import_presets(vec![], window, cx);
                surface.export_preset(vec![], window, cx);
            });
        });
        view.run_until_parked();
    };
    let revision = |cx: &TestAppContext| {
        cx.read(|cx| {
            surface
                .read(cx)
                .project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .revision()
        })
    };
    let before = revision(cx);

    open(&mut view);
    import(&mut view);
    assert!(cx.did_prompt_for_paths());
    assert!(!cx.did_prompt_for_new_path());
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert_eq!(revision(cx), before);

    import(&mut view);
    assert!(cx.did_prompt_for_paths());
    view.update(|window, cx| window.close_dialog(cx));
    view.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    view.run_until_parked();
    assert_eq!(revision(cx), before);

    open(&mut view);
    import(&mut view);
    cx.simulate_path_prompt_response(|_| Some(vec![path]));
    view.run_until_parked();
    assert_ne!(revision(cx), before);
    cx.read(|cx| {
        let interface = surface.read(cx).interface.as_ref().unwrap();
        let entry = interface
            .presets
            .iter()
            .find(|p| p.name == "Imported")
            .unwrap();
        assert_ne!(entry.id, "original");
    });
}
