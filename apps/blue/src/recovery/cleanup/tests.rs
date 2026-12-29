use super::*;
use crate::{
    Input,
    project::ProjectEditor,
    test_support::{UNTITLED, init, open},
};
use gpui_kit::{self as gpui, TestAppContext};
const CSD: &str = "<CsoundSynthesizer>\n</CsoundSynthesizer>\n";
const NAME: &str = "tempCsd1720000000111222.csd";
fn old(path: &Path) {
    fs::write(path, CSD).unwrap();
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000))
        .unwrap();
}

#[test]
fn legacy_candidates_are_bounded_regular_closed_files_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for other in [
        "tempCsd1.csd",
        "temp-my-work.csd",
        "blue-1234.csd",
        "work.blue",
        "work.blue~",
        "tempCsdmywork.csd",
        "tempCsd12345678901234.csd~",
        "tempCsd12345678901234.blue",
    ] {
        old(&root.join(other));
    }
    let nested = root.join("nested");
    fs::create_dir(&nested).unwrap();
    old(&nested.join(NAME));
    fs::write(root.join("tempCsd1720000000111223.csd"), CSD).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(nested.join(NAME), root.join("tempCsd1720000000111224.csd"))
        .unwrap();
    let active = root.join("tempCsd1720000000111225.csd");
    old(&active);
    let held = File::options()
        .read(true)
        .write(true)
        .open(&active)
        .unwrap();
    held.try_lock_shared().unwrap();
    let correct = root.join(NAME);
    old(&correct);
    let batch = legacy(root).unwrap();
    assert_eq!(batch.len(), 1);
    assert_eq!(batch[0].path(), correct);
    fs::rename(&correct, root.join("moved")).unwrap();
    old(&correct);
    let result = remove(batch, Candidate::remove);
    assert_eq!((result.deleted, result.skipped), (0, 1));
    assert!(correct.exists() && active.exists());
}

#[test]
fn legacy_removal_reports_partial_failure_and_rechecks_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for name in [
        NAME,
        "tempCsd1720000000111223.csd",
        "tempCsd1720000000111224.csd",
    ] {
        old(&root.join(name));
    }
    let items = legacy(root).unwrap();
    let changed = root.join(NAME);
    let time = changed.metadata().unwrap().modified().unwrap();
    fs::write(&changed, CSD.replace("Csound", "Dsound")).unwrap();
    File::options()
        .write(true)
        .open(&changed)
        .unwrap()
        .set_modified(time)
        .unwrap();
    let result = remove(items, |file| {
        if file.path().ends_with("tempCsd1720000000111223.csd") {
            Err(io::ErrorKind::PermissionDenied.into())
        } else {
            file.remove()
        }
    });
    assert_eq!(
        (result.deleted, result.skipped, result.failed.len()),
        (1, 1, 1)
    );
    assert!(changed.exists());
}

#[gpui::test]
fn legacy_review_is_once_per_folder_and_keeps_files_by_default(cx: &mut TestAppContext) {
    init(cx);
    let dir = crate::test_support::project_dir();
    let path = dir.path().join("project.blue");
    fs::write(&path, UNTITLED).unwrap();
    let temp = dir.path().join(NAME);
    old(&temp);
    cx.update(|cx| crate::recovery::install_test(dir.path().join("recovery"), cx));
    let (_shell, view) = open(cx, Input::from(ProjectEditor::open(path.clone(), true)));
    view.run_until_parked();
    let (_, detail) = view
        .pending_prompt()
        .expect("specific list for confirmation");
    assert!(detail.contains(NAME) && detail.contains(&dir.path().display().to_string()));
    view.simulate_prompt_answer("Keep Files");
    view.run_until_parked();
    let (_, second) = open(cx, Input::from(ProjectEditor::open(path, true)));
    second.run_until_parked();
    assert!(!second.has_pending_prompt());
    assert!(temp.exists());
}

#[gpui::test]
fn legacy_reply_cannot_delete_after_document_replacement(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("project.blue");
    fs::write(&path, UNTITLED).unwrap();
    let temp = dir.path().join(NAME);
    old(&temp);
    cx.update(|cx| crate::recovery::install_test(dir.path().join("recovery"), cx));
    let (_, mut view) = open(cx, Input::from(ProjectEditor::open(path, true)));
    view.run_until_parked();
    assert!(view.has_pending_prompt());
    view.update(|window, cx| crate::replace_project(ProjectEditor::untitled(), window, cx));
    view.simulate_prompt_answer("Delete Listed Files");
    view.run_until_parked();
    assert!(temp.exists());
}

#[test]
fn defaults_and_system_temporary_roots_are_safe() {
    assert!(temporary_root(
        &std::env::temp_dir().canonicalize().unwrap()
    ));
    #[cfg(unix)]
    assert!(temporary_root(&fs::canonicalize("/tmp").unwrap()));
    let answers = CHOICES.map(gpui::PromptButton::from);
    assert_eq!(answers[0].label(), "Keep Files");
    assert_eq!(
        answers.iter().rfind(|b| !b.is_cancel()).unwrap().label(),
        "Show in Folder"
    );
    assert!(answers[3].is_cancel());
}
#[test]
fn review_releases_lock_and_honors_a_new_shared_reader() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(NAME);
    old(&file);
    let list = legacy(dir.path()).unwrap();
    assert_eq!(list.len(), 1);
    let reader = File::open(&file).unwrap();
    reader.try_lock_shared().unwrap();
    assert_eq!(remove(list, Candidate::remove).skipped, 1);
    assert!(file.exists());
}
#[gpui::test]
fn a_deferred_review_belongs_only_to_the_initiating_document(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("project.blue");
    fs::write(&path, UNTITLED).unwrap();
    old(&dir.path().join(NAME));
    let (shell, mut view) = open(cx, Input::from(ProjectEditor::untitled()));
    view.update(|window, cx| {
        crate::recovery::install_test(dir.path().join("recovery"), cx);
        crate::recovery::discover(Some(&path), shell.entity_id(), window, cx);
        crate::replace_project(ProjectEditor::untitled(), window, cx)
    });
    view.run_until_parked();
    assert!(!view.has_pending_prompt());
}
