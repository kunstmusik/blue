use super::{Export, Orchestra, Scope, read_xml};
use crate::test_support;
use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext};
use std::fs;

#[test]
fn instrument_file_budget_utf8_extension_and_collision() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("voice.BINSTR");
    let stage = Export::stage(path.clone(), "exported").unwrap();
    fs::write(&path, "external").unwrap();
    assert!(stage.publish().is_err());
    let replacement = Export::stage(path.clone(), "new").unwrap();
    fs::write(&path, "changed").unwrap();
    assert!(replacement.verify().is_err());
    assert!(Export::stage("relative.binstr".into(), "reject").is_err());
    assert!(
        Export::stage(dir.path().join("implicit.binstr"), "first")
            .unwrap()
            .publish()
            .is_ok()
    );
    assert!(Export::stage(dir.path().join("implicit"), "second").is_err());
    assert_eq!(read_xml(&path).unwrap(), "changed");
    fs::write(&path, [0xff]).unwrap();
    assert!(read_xml(&path).is_err());
    assert!(read_xml(dir.path()).is_err());
    assert!(read_xml(&dir.path().join("not.binstr.xml")).is_err());
    fs::File::create(&path)
        .unwrap()
        .set_len(super::MAX_BYTES + 1)
        .unwrap();
    assert!(read_xml(&path).is_err());
}

#[cfg(unix)]
#[test]
fn instrument_file_preserves_permissions_and_rejects_permission_changes() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("safe.binstr");
    fs::write(&path, "before").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let file = Export::stage(path.clone(), "new")
        .unwrap()
        .verify()
        .unwrap();
    file.publish().unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o640
    );
    let file = Export::stage(path.clone(), "another")
        .unwrap()
        .verify()
        .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o440)).unwrap();
    assert!(file.publish().is_err());
    assert!(Export::stage(path.clone(), "rejected").is_err());
    assert_eq!(read_xml(&path).unwrap(), "new");
}

fn workspace(cx: &mut TestAppContext) -> (tempfile::TempDir, Entity<Orchestra>, VisualTestContext) {
    let (dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    let orchestra = cx.read(|cx| shell.read(cx).orchestra.as_ref().unwrap().clone());
    (dir, orchestra, view)
}

fn pick(panel: &Entity<Orchestra>, view: &mut VisualTestContext, import: bool) {
    view.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            let scope = Scope::new(panel, window, cx).unwrap();
            let target = panel.project.read(cx).instruments()[0].id.clone();
            panel.pick_instrument_file(&scope, &target, import, window, cx);
        })
    });
    view.run_until_parked();
}

#[gpui::test]
fn instrument_file_cancel_export_import_and_undo(cx: &mut TestAppContext) {
    let (dir, panel, mut view) = workspace(cx);
    let project = cx.read(|cx| panel.read(cx).project.clone());
    let original = cx.read(|cx| project.read(cx).instruments().to_vec());
    pick(&panel, &mut view, true);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    let path = dir.path().join("new.voice");
    pick(&panel, &mut view, false);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    view.run_until_parked();
    let output = dir.path().join("new.voice.binstr");
    let xml = read_xml(&output).unwrap();
    assert!(xml.contains("GenericInstrument"));
    assert!(!xml.contains("instrumentAssignment"));
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
    pick(&panel, &mut view, true);
    cx.simulate_path_prompt_response(|_| Some(vec![output.clone()]));
    view.run_until_parked();
    cx.read(|cx| {
        let editor = project.read(cx);
        let rows = editor.instruments();
        assert_eq!(rows.len(), original.len() + 1);
        assert_eq!(rows[0], original[0]);
        assert_ne!(rows[1].id, rows[0].id);
        assert_eq!(rows[1].text, rows[0].text);
        assert!(editor.history().unwrap().dirty());
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(project.read(cx).instruments(), original));
    assert_eq!(read_xml(&output).unwrap(), xml);
}

#[gpui::test]
fn instrument_file_overwrite_is_explicit_and_lost_pane_cannot_publish(cx: &mut TestAppContext) {
    let (dir, panel, mut view) = workspace(cx);
    let path = dir.path().join("existing.binstr");
    fs::write(&path, "existing").unwrap();
    for answer in ["Cancel", "Replace"] {
        pick(&panel, &mut view, false);
        cx.simulate_new_path_selection(|_| Some(path.clone()));
        view.run_until_parked();
        cx.simulate_prompt_answer(answer);
        view.run_until_parked();
        assert_eq!(read_xml(&path).unwrap() == "existing", answer == "Cancel");
    }
    let stale = dir.path().join("stale.binstr");
    pick(&panel, &mut view, false);
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    cx.simulate_new_path_selection(|_| Some(stale.clone()));
    view.run_until_parked();
    assert!(!stale.exists());
    cx.read(|cx| assert!(!panel.read(cx).project.read(cx).prompt_active()));
}
