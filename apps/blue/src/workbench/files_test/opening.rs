//! Decisions made after the project picker returns.
use super::*;

fn pick(view: &mut VisualTestContext, paths: &[&Path]) {
    key(view, "o");
    view.simulate_path_prompt_response(|_| Some(paths.iter().map(|p| p.to_path_buf()).collect()));
    view.run_until_parked();
}

fn prompt_has(cx: &TestAppContext, text: &str) {
    let (title, detail) = cx.pending_prompt().expect("expected a project decision");
    assert!(
        format!("{title} {detail}").to_lowercase().contains(text),
        "{title}: {detail}"
    );
}

#[gpui::test]
fn same_owner_alias_preserves_the_draft_and_preparing_player(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("here.blue");
    let alias = dir.path().join("alias.blue");
    fs::write(&file, START).unwrap();
    fs::hard_link(&file, &alias).unwrap();
    let (shell, mut view) = open(cx, Input::from(ProjectEditor::open(file.clone(), true)));
    let editor = project(cx, &shell);
    edit(&mut view, &editor, "i1 0 1 452");
    let cancelled = cx.update(|cx| shell.read(cx).player.clone().update(cx, |p, _| p.prepare()));
    pick(&mut view, &[&alias, &file]);
    prompt_has(cx, "already open");
    answer(&mut view, "OK");
    assert!(!cx.has_pending_prompt());
    assert_eq!(workbench(&mut view), shell);
    assert_eq!(view.document_path(), Some(file));
    assert!(!cancelled.load(std::sync::atomic::Ordering::Acquire));
    cx.read(|cx| {
        assert_eq!(cx.windows().len(), 1);
        assert!(editor.read(cx).pending(cx));
    });
}

#[gpui::test]
fn switch_cannot_retarget_a_replaced_read_only_owner(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("preview.blue");
    fs::write(&file, START).unwrap();
    let (preview, mut target) = open(cx, crate::open_input(Some(file.clone())).unwrap());
    let (source, mut view) = open(cx, Input::from(ProjectEditor::untitled()));
    view.update(|window, _| window.activate_window());
    pick(&mut view, &[&file]);
    prompt_has(cx, "read-only");
    let read_only = project(cx, &preview);
    assert!(cx.read(|cx| read_only.read(cx).history().is_none()));
    target.update(|window, cx| crate::replace_project(ProjectEditor::untitled(), window, cx));
    view.update(|window, _| window.activate_window());
    answer(&mut view, "Switch to Project");
    assert_ne!(workbench(&mut target), preview);
    cx.read(|cx| {
        assert_eq!(cx.active_window(), Some(source.read(cx).main_window));
        assert_eq!(cx.windows().len(), 2);
    });
}

#[gpui::test]
fn batch_switch_is_optional_and_replacement_stays_with_the_origin(cx: &mut TestAppContext) {
    init(cx);
    let dir = crate::test_support::project_dir();
    let first = dir.path().join("origin.blue");
    let peer = dir.path().join("peer.blue");
    let nested = dir.path().join("nested");
    fs::create_dir(&nested).unwrap();
    let next = nested.join("peer.blue");
    let last = dir.path().join("last.blue");
    for path in [&first, &peer, &next, &last] {
        fs::write(path, START).unwrap();
    }
    let (other, mut other_view) = open(cx, Input::from(ProjectEditor::open(peer.clone(), true)));
    let (source, mut view) = open(cx, Input::from(ProjectEditor::open(first.clone(), true)));
    pick(&mut view, &[&peer, &next, &last]);
    answer(&mut view, "Cancel");
    prompt_has(cx, "origin.blue");
    answer(&mut view, "Cancel");
    assert!(!cx.has_pending_prompt());
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    assert_eq!(workbench(&mut view), source);

    pick(&mut view, &[&peer, &next, &next, &last]);
    answer(&mut view, "Switch to Project");
    prompt_has(cx, "origin.blue");
    answer(&mut view, "Replace Current Project");
    assert!(!cx.has_pending_prompt());
    assert_eq!(workbench(&mut other_view), other);
    assert_eq!(other_view.document_path(), Some(peer));
    assert_eq!(view.document_path(), Some(next));
    let extra = cx.read(|cx| {
        assert!(source.read(cx).retired);
        assert_eq!(cx.windows().len(), 3);
        cx.windows()
            .into_iter()
            .find(|w| *w != source.read(cx).main_window && *w != other.read(cx).main_window)
            .unwrap()
    });
    assert_eq!(
        VisualTestContext::from_window(extra, cx).document_path(),
        Some(last)
    );
}

#[gpui::test]
fn replacement_waits_for_successful_save_as_and_stops_the_batch_on_failure(
    cx: &mut TestAppContext,
) {
    let (editor, mut view) = launch(cx);
    let shell = workbench(&mut view);
    let dir = crate::test_support::project_dir();
    let next = dir.path().join("next.blue");
    let saved = dir.path().join("saved.blue");
    let extra = dir.path().join("extra.blue");
    fs::write(&next, START).unwrap();
    fs::write(&extra, START).unwrap();
    edit(&mut view, &editor, "i1 0 1 457");
    for choice in [None, Some(next.clone()), Some(saved.clone())] {
        pick(&mut view, &[&next, &extra]);
        answer(&mut view, "Replace Current Project");
        answer(&mut view, "Save");
        assert!(cx.did_prompt_for_new_path());
        let conflict = choice.as_ref() == Some(&next);
        let success = choice.as_ref() == Some(&saved);
        cx.simulate_new_path_selection(|_| choice);
        view.run_until_parked();
        if conflict {
            answer(&mut view, "OK");
            assert_eq!(fs::read_to_string(&next).unwrap(), START);
        }
        assert_eq!(saved.exists(), success);
        if !success {
            assert_eq!(workbench(&mut view), shell);
            assert!(!cx.has_pending_prompt());
            cx.read(|cx| {
                assert_eq!(cx.windows().len(), 1);
                let p = editor.read(cx);
                assert!(p.path().is_none());
                assert!(p.pending(cx) || p.history().unwrap().dirty());
            });
        }
    }
    assert!(fs::read_to_string(saved).unwrap().contains("i1 0 1 457"));
    assert_eq!(view.document_path(), Some(next));
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    assert!(cx.read(|cx| shell.read(cx).retired));
}

#[gpui::test]
fn replacement_rechecks_the_file_and_other_owners_after_discard(cx: &mut TestAppContext) {
    let (editor, mut view) = launch(cx);
    let shell = workbench(&mut view);
    let dir = tempfile::tempdir().unwrap();
    let next = dir.path().join("next.blue");
    fs::write(&next, START).unwrap();
    edit(&mut view, &editor, "i1 0 1 475");
    pick(&mut view, &[&next]);
    answer(&mut view, "Replace Current Project");
    fs::write(&next, START.replace("293.66", "333.5")).unwrap();
    answer(&mut view, "Don't Save");
    assert_eq!(workbench(&mut view), shell);
    assert!(cx.read(|cx| editor.read(cx).pending(cx)));
    answer(&mut view, "OK");

    pick(&mut view, &[&next]);
    answer(&mut view, "Replace Current Project");
    let (peer, mut other) = open(cx, Input::from(ProjectEditor::open(next.clone(), true)));
    answer(&mut view, "Don't Save");
    assert_eq!(workbench(&mut other), peer);
    assert_eq!(other.document_path(), Some(next));
    assert_eq!(workbench(&mut view), shell);
    assert!(cx.read(|cx| editor.read(cx).pending(cx)));
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
}

#[gpui::test]
fn standalone_csd_opens_a_project_separately(cx: &mut TestAppContext) {
    init(cx);
    let dir = crate::test_support::project_dir();
    let project = dir.path().join("song.blue");
    let csd = dir.path().join("standalone.csd");
    fs::write(&project, START).unwrap();
    fs::write(&csd, crate::csound::STARTER).unwrap();
    let (source, mut view) = open(cx, crate::open_input(Some(csd)).unwrap());
    pick(&mut view, &[&project]);
    assert!(!cx.has_pending_prompt());
    assert_eq!(workbench(&mut view), source);
    let opened = cx.read(|cx| {
        assert_eq!(cx.windows().len(), 2);
        cx.windows()
            .into_iter()
            .find(|w| *w != source.read(cx).main_window)
            .unwrap()
    });
    assert_eq!(
        VisualTestContext::from_window(opened, cx).document_path(),
        Some(project)
    );
}

#[gpui::test]
fn detached_open_cancels_then_saves_the_owner_before_retiring_its_frame(cx: &mut TestAppContext) {
    init(cx);
    let dir = crate::test_support::project_dir();
    let file = dir.path().join("owner.blue");
    let next = dir.path().join("next.blue");
    fs::write(&file, START).unwrap();
    fs::write(&next, START).unwrap();
    let (shell, mut main) = open(cx, Input::from(ProjectEditor::open(file.clone(), true)));
    let editor = project(cx, &shell);
    let mut child = detach_score_editor(cx, &shell, &mut main);
    child.dispatch_action(crate::OpenRecentProject { path: file.clone() });
    child.run_until_parked();
    prompt_has(cx, "already open here");
    answer(&mut main, "OK");
    child.dispatch_action(crate::OpenRecentProject { path: next.clone() });
    child.run_until_parked();
    prompt_has(cx, "where");
    child.dispatch_action(crate::SaveAsProject);
    child.run_until_parked();
    assert!(!cx.did_prompt_for_new_path());
    assert!(!cx.read(|cx| shell.read(cx).picking));
    child.dispatch_action(crate::OpenExample);
    child.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).picking));
    prompt_has(cx, "where");
    answer(&mut main, "Cancel");
    assert_eq!(workbench(&mut main), shell);
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    edit(&mut child, &editor, "i1 0 1 588");

    pick(&mut child, &[&next]);
    answer(&mut main, "Replace Current Project");
    answer(&mut main, "Cancel");
    assert_eq!(workbench(&mut main), shell);
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    assert!(cx.read(|cx| editor.read(cx).pending(cx)));
    assert_eq!(fs::read_to_string(&file).unwrap(), START);

    pick(&mut child, &[&next]);
    answer(&mut main, "Replace Current Project");
    answer(&mut main, "Save");
    assert!(fs::read_to_string(file).unwrap().contains("i1 0 1 588"));
    assert_eq!(main.document_path(), Some(next));
    assert!(cx.read(|cx| shell.read(cx).retired));
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
}

#[gpui::test]
fn replacement_preserves_newer_drafts_and_conflicting_disk_writes(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("current.blue");
    let next = dir.path().join("next.blue");
    fs::write(&file, START).unwrap();
    fs::write(&next, START).unwrap();
    let (shell, mut view) = open(cx, Input::from(ProjectEditor::open(file.clone(), true)));
    let editor = project(cx, &shell);
    edit(&mut view, &editor, "i1 0 1 478");
    pick(&mut view, &[&next]);
    answer(&mut view, "Replace Current Project");
    edit(&mut view, &editor, "i1 0 1 485");
    answer(&mut view, "Don't Save");
    assert_eq!(workbench(&mut view), shell);
    assert!(cx.read(|cx| editor.read(cx).pending(cx)));

    pick(&mut view, &[&next]);
    answer(&mut view, "Replace Current Project");
    fs::write(&file, "another writer").unwrap();
    answer(&mut view, "Save");
    prompt_has(cx, "changed on disk");
    answer(&mut view, "OK");
    assert_eq!(fs::read_to_string(file).unwrap(), "another writer");
    assert_eq!(workbench(&mut view), shell);
    assert!(cx.read(|cx| editor.read(cx).history().unwrap().dirty()));
    assert!(!cx.has_pending_prompt());
}

#[cfg(unix)]
#[gpui::test]
fn saving_after_a_parent_link_redirect_never_touches_the_new_target(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let a = root.join("a");
    let b = root.join("b");
    let link = root.join("current");
    let one = a.join("song.blue");
    let two = b.join("song.blue");
    let alias = link.join("song.blue");
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    for file in [&one, &two] {
        fs::write(file, START).unwrap();
    }
    std::os::unix::fs::symlink(&a, &link).unwrap();
    let mut view = open_welcome(cx);
    pick(&mut view, &[&alias]);
    let editor = project(cx, &workbench(&mut view));
    assert_eq!(view.document_path(), Some(one.clone()));
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink(&b, &link).unwrap();
    pick(&mut view, &[&one]);
    prompt_has(cx, "already open here");
    answer(&mut view, "OK");
    pick(&mut view, &[&alias]);
    prompt_has(cx, "where");
    answer(&mut view, "Cancel");
    edit(&mut view, &editor, "i1 0 1 912");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(fs::read_to_string(one).unwrap().contains("i1 0 1 912"));
    assert_eq!(fs::read_to_string(two).unwrap(), START);
}

#[cfg(unix)]
#[gpui::test]
fn refused_backup_alias_does_not_suppress_the_valid_copy(cx: &mut TestAppContext) {
    let (_, mut view) = launch(cx);
    let dir = tempfile::tempdir().unwrap();
    let backup = dir.path().join("good.blue~");
    let link = dir.path().join("bad.blue~");
    fs::write(&backup, START).unwrap();
    std::os::unix::fs::symlink(&backup, &link).unwrap();
    pick(&mut view, &[&link, &backup]);
    prompt_has(cx, "bad.blue~");
    answer(&mut view, "OK");
    prompt_has(cx, "good.blue~");
    answer(&mut view, "Cancel");
    assert!(!cx.has_pending_prompt());
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
}

#[gpui::test]
fn explicit_sibling_recovery_is_offered_once_in_either_order(cx: &mut TestAppContext) {
    init(cx);
    let root = crate::test_support::project_dir();
    cx.update(|cx| crate::recovery::install_test(root.path().join("private"), cx));
    for backup_first in [true, false] {
        let name = if backup_first {
            "first.blue"
        } else {
            "last.blue"
        };
        let file = root.path().join(name);
        fs::write(&file, START).unwrap();
        newer_backup(&file);
        let backup = file.with_extension("blue~");
        let mut view = open_welcome(cx);
        if backup_first {
            pick(&mut view, &[&backup, &file])
        } else {
            pick(&mut view, &[&file, &backup])
        }
        prompt_has(cx, "blue~");
        answer(&mut view, "Cancel");
        assert!(!cx.has_pending_prompt());
        assert_eq!(view.document_path(), Some(file));
    }
}

#[cfg(unix)]
#[gpui::test]
fn retargeting_a_cancelled_alias_does_not_skip_the_next_selection(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("a.blue");
    let other = dir.path().join("b.blue");
    let alias = dir.path().join("link.blue");
    fs::write(&first, START).unwrap();
    fs::write(&other, START).unwrap();
    std::os::unix::fs::symlink(&first, &alias).unwrap();
    let (_owner, _window) = open(cx, Input::from(ProjectEditor::open(first, true)));
    let mut source = open_welcome(cx);
    pick(&mut source, &[&alias, &other]);
    prompt_has(cx, "already open");
    fs::remove_file(&alias).unwrap();
    std::os::unix::fs::symlink(&other, &alias).unwrap();
    answer(&mut source, "Cancel");
    assert_eq!(source.document_path(), Some(other));
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
}
