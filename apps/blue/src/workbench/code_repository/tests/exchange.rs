use super::super::{Content, Profile, ROOT_ID, Recovery, files::Export};
use super::{click, open, stored_snippet};
use crate::test_support;
use gpui_kit::{self as gpui, TestAppContext, component::WindowExt};
use std::fs;

const SOURCE: &str = "<customAccelerators><customAccelerator><name>Imported</name><signature> α\t\n</signature></customAccelerator></customAccelerators>";

#[gpui::test]
fn retry_reopens_legacy_migration_without_touching_source(cx: &mut TestAppContext) {
    let (dir, _, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let source = dir.path().join("codeRepository.xml");
    let profile = Profile::at(dir.path(), &source).unwrap();
    fs::write(&source, "<malformed/>").unwrap();

    let editor = view.update(|window, cx| open(Some(profile.clone()), window, cx).unwrap());
    view.run_until_parked();
    cx.read(|cx| {
        let editor = editor.read(cx);
        assert!(editor.root.is_none());
        assert!(editor.error.is_some());
        assert!(editor.can_import(cx));
    });

    fs::write(&source, SOURCE).unwrap();
    click(&mut view, "code-repository-retry");
    let migrated = profile.load().unwrap();
    assert_eq!(migrated.revision, 1);
    cx.read(|cx| assert_eq!(editor.read(cx).root.as_ref(), Some(&migrated.root)));
    assert_eq!(fs::read_to_string(source).unwrap(), SOURCE);
}

#[gpui::test]
fn import_confirm_and_conflict_reload_keep_the_editor_draft(cx: &mut TestAppContext) {
    let (dir, _, mut view) = test_support::open_score(cx, test_support::SINE, true);
    view.simulate_accessibility_activation();
    let profile = Profile::at(dir.path(), &dir.path().join("codeRepository.xml")).unwrap();
    let saved = stored_snippet(&profile);
    let input = dir.path().join("import.xml");
    fs::write(&input, SOURCE).unwrap();

    let editor = view.update(|window, cx| open(Some(profile.clone()), window, cx).unwrap());
    view.run_until_parked();
    click(&mut view, "code-repository-row-frequency");
    view.update(|window, app| {
        editor.update(app, |editor, cx| {
            editor.code.as_ref().unwrap().update(cx, |code, cx| {
                code.set_value("unsaved draft", window, cx);
            });
        });
    });
    view.run_until_parked();

    click(&mut view, "code-repository-import");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert_eq!(profile.load().unwrap(), saved);
    assert!(cx.read(|cx| editor.read(cx).changed(cx)));

    click(&mut view, "code-repository-import");
    cx.simulate_path_prompt_response(|_| Some(vec![input.clone()]));
    view.run_until_parked();
    crate::prompt::check_prompt_focus(&mut view, "Import Code Repository XML?", "Cancel");
    test_support::press_key(&mut view, "enter");
    view.run_until_parked();
    assert_eq!(profile.load().unwrap(), saved);

    click(&mut view, "code-repository-import");
    cx.simulate_path_prompt_response(|_| Some(vec![input.clone()]));
    view.run_until_parked();
    let mut external = saved.root.clone();
    external.find_mut("frequency").unwrap().content = Content::Snippet("concurrent saved".into());
    let newer = profile.save(&saved, &external).unwrap();
    test_support::press_key(&mut view, "tab");
    test_support::press_key(&mut view, "enter");
    view.run_until_parked();
    assert_eq!(profile.load().unwrap(), newer);
    cx.read(|cx| {
        let session = editor.read(cx);
        assert!(matches!(session.recovery, Some(Recovery::NeedsReload)));
        assert_eq!(
            session.code.as_ref().unwrap().read(cx).value().as_ref(),
            "unsaved draft"
        );
    });

    click(&mut view, "code-repository-reload");
    cx.read(|cx| {
        let session = editor.read(cx);
        assert!(matches!(&session.recovery, Some(Recovery::Saved(saved)) if saved == &newer));
        assert_eq!(
            session.code.as_ref().unwrap().read(cx).value().as_ref(),
            "unsaved draft"
        );
    });
    click(&mut view, "code-repository-use-saved");
    crate::prompt::check_prompt_focus(&mut view, "Replace the Unsaved Draft?", "Keep Draft");
    test_support::press_key(&mut view, "space");
    view.run_until_parked();
    assert!(cx.read(|cx| editor.read(cx).changed(cx)));

    click(&mut view, "code-repository-use-saved");
    external.find_mut("frequency").unwrap().content = Content::Snippet("latest".into());
    let newer = profile.save(&newer, &external).unwrap();
    test_support::press_key(&mut view, "tab");
    test_support::press_key(&mut view, "enter");
    view.run_until_parked();
    cx.read(|cx| {
        let session = editor.read(cx);
        assert!(session.changed(cx));
        assert!(matches!(&session.recovery, Some(Recovery::Saved(saved)) if saved == &newer));
        assert_eq!(
            session.code.as_ref().unwrap().read(cx).value().as_ref(),
            "unsaved draft"
        );
    });
    click(&mut view, "code-repository-use-saved");
    test_support::press_key(&mut view, "tab");
    test_support::press_key(&mut view, "enter");
    view.run_until_parked();
    cx.read(|cx| {
        let session = editor.read(cx);
        assert_eq!(session.root.as_ref(), Some(&newer.root));
        assert!(!session.changed(cx));
    });

    click(&mut view, "code-repository-import");
    cx.simulate_path_prompt_response(|_| Some(vec![input]));
    view.run_until_parked();
    test_support::press_key(&mut view, "tab");
    test_support::press_key(&mut view, "enter");
    view.run_until_parked();
    let imported = profile.load().unwrap();
    assert_eq!(imported.revision, newer.revision + 1);
    assert_eq!(
        imported.root.children()[0].content,
        Content::Snippet(" α\t\n".into())
    );
    cx.read(|cx| assert_eq!(editor.read(cx).root.as_ref(), Some(&imported.root)));
}

#[gpui::test]
fn export_reads_saved_code_and_abandons_picker_when_modal_closes(cx: &mut TestAppContext) {
    let (dir, _, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let profile = Profile::at(dir.path(), &dir.path().join("codeRepository.xml")).unwrap();
    let saved = stored_snippet(&profile);

    let editor = view.update(|window, cx| open(Some(profile.clone()), window, cx).unwrap());
    view.run_until_parked();
    click(&mut view, "code-repository-row-frequency");
    view.update(|window, app| {
        editor.update(app, |editor, cx| {
            editor.code.as_ref().unwrap().update(cx, |code, cx| {
                code.set_value("draft only", window, cx);
            });
        });
    });
    view.run_until_parked();
    click(&mut view, "code-repository-export");
    assert!(cx.did_prompt_for_new_path());
    let destination = dir.path().join("saved");
    cx.simulate_new_path_selection(|_| Some(destination.clone()));
    view.run_until_parked();
    assert_eq!(
        fs::read_to_string(destination.with_extension("xml")).unwrap(),
        saved.export_xml().unwrap()
    );
    assert_eq!(profile.load().unwrap(), saved);
    assert!(cx.read(|cx| editor.read(cx).changed(cx)));

    click(&mut view, "code-repository-export");
    view.update(|window, cx| editor.update(cx, |editor, cx| editor.close(window, cx)));
    let stale = dir.path().join("stale.xml");
    cx.simulate_new_path_selection(|_| Some(stale.clone()));
    view.run_until_parked();
    assert!(!stale.exists());
    view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
}

#[test]
fn export_guards_legacy_filename_and_later_destination_conflicts() {
    let dir = tempfile::tempdir().unwrap();
    let legacy = dir.path().join("codeRepository.xml");
    let profile = Profile::at(dir.path(), &legacy).unwrap();
    let saved = stored_snippet(&profile);
    assert!(Export::stage(&profile, legacy.clone(), &saved).is_err());
    assert!(Export::stage(&profile, dir.path().join("CODEREPOSITORY.XML"), &saved).is_err());
    assert!(!legacy.exists());

    let destination = dir.path().join("chosen.xml");
    let staged = Export::stage(&profile, destination.clone(), &saved).unwrap();
    fs::write(&destination, b"existing").unwrap();
    assert!(staged.publish(&profile, &saved).is_err());
    assert_eq!(fs::read_to_string(&destination).unwrap(), "existing");
    fs::remove_file(&destination).unwrap();

    let staged = Export::stage(&profile, destination.clone(), &saved).unwrap();
    let mut other = saved.root.clone();
    other.find_mut("frequency").unwrap().name = "Concurrent rename".into();
    let latest = profile.save(&saved, &other).unwrap();
    assert!(staged.publish(&profile, &saved).is_err());
    assert!(!destination.exists());
    assert_eq!(latest.root.id, ROOT_ID);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("alias.xml", &legacy).unwrap();
        std::os::unix::fs::symlink("chosen.xml", dir.path().join("alias.xml")).unwrap();
        assert!(Export::stage(&profile, destination.clone(), &latest).is_err());
        assert!(!destination.exists());
    }
}
