use crate::{
    OpenMissingAudioAssets, RedoProject, SaveProject, UndoProject,
    project::{Command, ProjectEditor},
    test_support::{self, TRACK_MEDIA},
    workbench::{Playback, Workbench},
};
use blue_data::project::{ProjectCodeField, ProjectOperation};
use gpui_kit::{self as gpui, Entity, Modifiers, TestAppContext, VisualTestContext};
use std::fs;

fn setup(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    let dir = tempfile::tempdir().unwrap();
    let source = TRACK_MEDIA.replace(
        "</track>",
        r#"<audioClip><name>Unrepaired</name>
        <audioFile>later.wav</audioFile><duration>1</duration></audioClip></track>"#,
    );
    let file = dir.path().join("repair.blue");
    fs::write(&file, source).unwrap();
    let input = crate::parse_input(
        [
            "--edit-project".into(),
            "--audio-root".into(),
            dir.path().as_os_str().to_owned(),
            file.into_os_string(),
        ]
        .into_iter(),
    )
    .unwrap();
    test_support::init(cx);
    let (shell, view) = test_support::open(cx, input);
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        project.clone()
    });
    (dir, shell, project, view)
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let bounds = view.debug_bounds(selector).expect(selector);
    view.simulate_click(bounds.center(), Modifiers::none());
    view.run_until_parked();
}

fn start(view: &mut VisualTestContext) {
    view.dispatch_action(OpenMissingAudioAssets);
    view.run_until_parked();
    assert!(view.debug_bounds("missing-audio-assets").is_some());
}

fn paths(editor: &ProjectEditor) -> Vec<String> {
    editor
        .history()
        .unwrap()
        .document()
        .repairable_audio_paths()
}

#[gpui::test]
fn missing_audio_repair_accepts_selected_rows_only_and_replays_one_history_step(
    cx: &mut TestAppContext,
) {
    let (dir, _, editor, mut view) = setup(cx);
    let authorized = dir.path().join("replacement.wav");
    let outside = tempfile::tempdir().unwrap();
    let foreign = outside.path().join("outside.wav");
    test_support::write_track_wave(&authorized, 100, 200);
    test_support::write_track_wave(&foreign, 100, 200);
    start(&mut view);
    assert!(view.debug_bounds("missing-audio-browse-1").is_some());
    click(&mut view, "missing-audio-browse-0");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![foreign]));
    view.run_until_parked();
    click(&mut view, "missing-audio-apply");
    cx.read(|cx| assert!(!editor.read(cx).history().unwrap().dirty()));
    assert!(view.debug_bounds("missing-audio-assets").is_none());
    start(&mut view);

    click(&mut view, "missing-audio-browse-1");
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    click(&mut view, "missing-audio-browse-0");
    cx.simulate_path_prompt_response(|_| Some(vec![authorized]));
    view.run_until_parked();
    click(&mut view, "missing-audio-apply");
    assert!(view.debug_bounds("missing-audio-assets").is_none());
    cx.read(|cx| {
        let editor = editor.read(cx);
        assert_eq!(paths(editor), ["replacement.wav", "later.wav"]);
        assert_eq!(
            editor.history().unwrap().undo_label(),
            Some("Relink Missing Audio")
        );
    });

    view.dispatch_action(SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("repair.blue"), true);
    assert_eq!(paths(&reopened), ["replacement.wav", "later.wav"]);
    view.dispatch_action(UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(paths(editor.read(cx)), ["source.wav", "later.wav"]));
    view.dispatch_action(RedoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(paths(editor.read(cx)), ["replacement.wav", "later.wav"]));
}

#[gpui::test]
fn missing_audio_rejects_a_different_recording_with_the_same_duration(cx: &mut TestAppContext) {
    let (dir, _, editor, mut view) = setup(cx);
    let audio = dir.path().join("new.wav");
    test_support::write_track_wave(&audio, 100, 200);
    start(&mut view);
    click(&mut view, "missing-audio-browse-0");
    cx.simulate_path_prompt_response(|_| Some(vec![audio.clone()]));
    view.run_until_parked();
    fs::rename(&audio, dir.path().join("former.wav")).unwrap();
    test_support::write_track_wave(&audio, 300, 400);
    click(&mut view, "missing-audio-apply");
    assert!(view.debug_bounds("missing-audio-assets").is_some());
    cx.read(|cx| {
        assert_eq!(paths(editor.read(cx)), ["source.wav", "later.wav"]);
        assert!(!editor.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn missing_audio_repair_reserves_freeze_numbers_even_after_undo(cx: &mut TestAppContext) {
    let (dir, _, editor, mut view) = setup(cx);
    let recording = dir.path().join("freeze12.wav");
    test_support::write_track_wave(&recording, 100, 200);
    start(&mut view);
    click(&mut view, "missing-audio-browse-0");
    cx.simulate_path_prompt_response(|_| Some(vec![recording.clone()]));
    view.run_until_parked();
    click(&mut view, "missing-audio-apply");
    let reserved = |cx: &gpui::App| editor.read(cx).history().unwrap().highest_freeze();
    assert_eq!(cx.read(reserved), Some(12));
    fs::remove_file(recording).unwrap();
    view.dispatch_action(UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(reserved), Some(12));
    cx.read(|cx| assert_eq!(paths(editor.read(cx)), ["source.wav", "later.wav"]));
}

#[gpui::test]
fn missing_audio_ignores_picker_after_revision_change_and_after_dialog_close(
    cx: &mut TestAppContext,
) {
    let (dir, _, editor, mut view) = setup(cx);
    let audio = dir.path().join("replacement.wav");
    test_support::write_track_wave(&audio, 100, 200);
    start(&mut view);
    click(&mut view, "missing-audio-browse-0");
    view.update(|window, cx| {
        editor.update(cx, |project, cx| {
            let document = project.history().unwrap().document();
            let patch = document
                .project_code_patch(ProjectCodeField::GlobalScore, "; newer project code".into());
            assert!(project.command(
                Command::from(ProjectOperation::ProjectCode(patch)),
                |_| {},
                window,
                cx
            ));
        });
    });
    cx.simulate_path_prompt_response(|_| Some(vec![audio.clone()]));
    view.run_until_parked();
    click(&mut view, "missing-audio-apply");
    cx.read(|cx| assert_eq!(paths(editor.read(cx)), ["source.wav", "later.wav"]));
    click(&mut view, "missing-audio-close");

    start(&mut view);
    click(&mut view, "missing-audio-browse-0");
    click(&mut view, "missing-audio-close");
    cx.simulate_path_prompt_response(|_| Some(vec![audio]));
    view.run_until_parked();
    assert!(view.debug_bounds("missing-audio-assets").is_none());
    cx.read(|cx| assert_eq!(paths(editor.read(cx)), ["source.wav", "later.wav"]));
}

#[gpui::test]
fn missing_audio_auto_discovers_on_open_and_relinks_with_undo(cx: &mut TestAppContext) {
    let (dir, _, editor, mut view) = setup(cx);
    // setup(cx) never dispatches OpenMissingAudioAssets; auto-discovery opens it.
    assert!(view.debug_bounds("missing-audio-assets").is_some());
    assert!(view.debug_bounds("missing-audio-browse-0").is_some());
    assert!(view.debug_bounds("missing-audio-browse-1").is_some());

    let replacement = dir.path().join("found.wav");
    test_support::write_track_wave(&replacement, 100, 200);
    click(&mut view, "missing-audio-browse-0");
    cx.simulate_path_prompt_response(|_| Some(vec![replacement]));
    view.run_until_parked();
    click(&mut view, "missing-audio-apply");
    assert!(view.debug_bounds("missing-audio-assets").is_none());
    cx.read(|cx| {
        assert_eq!(paths(editor.read(cx)), ["found.wav", "later.wav"]);
        assert_eq!(
            editor.read(cx).history().unwrap().undo_label(),
            Some("Relink Missing Audio")
        );
    });
    view.dispatch_action(UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(paths(editor.read(cx)), ["source.wav", "later.wav"]));
}

#[gpui::test]
fn missing_audio_auto_discovery_stays_silent_when_healthy_unauthorized_or_readonly(
    cx: &mut TestAppContext,
) {
    test_support::init(cx);

    // 1. All referenced audio files exist on disk.
    let healthy_dir = tempfile::tempdir().unwrap();
    let healthy_file = healthy_dir.path().join("healthy.blue");
    fs::write(&healthy_file, TRACK_MEDIA).unwrap();
    test_support::write_track_wave(&healthy_dir.path().join("source.wav"), 100, 200);
    let healthy_input = crate::parse_input(
        [
            "--edit-project".into(),
            "--audio-root".into(),
            healthy_dir.path().as_os_str().to_owned(),
            healthy_file.into_os_string(),
        ]
        .into_iter(),
    )
    .unwrap();
    let (_, mut view) = test_support::open(cx, healthy_input);
    assert!(view.debug_bounds("missing-audio-assets").is_none());

    // 2. Missing audio, editable, but no --audio-root grant.
    let unauth_dir = tempfile::tempdir().unwrap();
    let unauth_file = unauth_dir.path().join("unauth.blue");
    fs::write(&unauth_file, TRACK_MEDIA).unwrap();
    let unauth_input =
        crate::parse_input(["--edit-project".into(), unauth_file.into_os_string()].into_iter())
            .unwrap();
    let (_, mut view) = test_support::open(cx, unauth_input);
    assert!(view.debug_bounds("missing-audio-assets").is_none());

    // 3. Missing audio, --audio-root present, but read-only (no --edit-project).
    let ro_dir = tempfile::tempdir().unwrap();
    let ro_file = ro_dir.path().join("readonly.blue");
    fs::write(&ro_file, TRACK_MEDIA).unwrap();
    let ro_input = crate::parse_input(
        [
            "--audio-root".into(),
            ro_dir.path().as_os_str().to_owned(),
            ro_file.into_os_string(),
        ]
        .into_iter(),
    )
    .unwrap();
    let (_, mut view) = test_support::open(cx, ro_input);
    assert!(view.debug_bounds("missing-audio-assets").is_none());
}

#[gpui::test]
fn missing_audio_auto_discovery_cancels_on_revision_change_close_or_active_dialog(
    cx: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("repair.blue");
    fs::write(&file, TRACK_MEDIA).unwrap();
    test_support::init(cx);

    // Revision change before the deferred discovery completes cancels dialog open.
    let input = crate::parse_input(
        [
            "--edit-project".into(),
            "--audio-root".into(),
            dir.path().as_os_str().to_owned(),
            file.clone().into_os_string(),
        ]
        .into_iter(),
    )
    .unwrap();
    let (shell, mut view) = test_support::open(cx, input);
    let editor = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        project.clone()
    });
    // Close the initial auto-opened dialog, then re-trigger discovery and mutate immediately.
    click(&mut view, "missing-audio-close");
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.discover_missing_audio(window, cx);
        });
        editor.update(cx, |project, cx| {
            let document = project.history().unwrap().document();
            let patch = document
                .project_code_patch(ProjectCodeField::GlobalScore, "; revision bump".into());
            assert!(project.command(
                Command::from(ProjectOperation::ProjectCode(patch)),
                |_| {},
                window,
                cx
            ));
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds("missing-audio-assets").is_none());

    // Closing the window while discovery is in flight sets the cancellation token cleanly.
    let token = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.discover_missing_audio(window, cx);
            shell.missing_audio_discovery.clone().unwrap()
        })
    });
    view.update(|window, _| window.remove_window());
    cx.background_executor.run_until_parked();
    assert!(token.load(std::sync::atomic::Ordering::Acquire));

    // An active dialog blocks auto-discovery from opening a second dialog.
    let input = crate::parse_input(
        [
            "--edit-project".into(),
            "--audio-root".into(),
            dir.path().as_os_str().to_owned(),
            file.into_os_string(),
        ]
        .into_iter(),
    )
    .unwrap();
    let (shell, mut view) = test_support::open(cx, input);
    assert!(view.debug_bounds("missing-audio-assets").is_some());
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.missing_audio_discovery.is_none());
            shell.discover_missing_audio(window, cx);
            assert!(shell.missing_audio_discovery.is_none());
        });
    });

    // Manual show_missing_audio cancels any pending auto-discovery token.
    click(&mut view, "missing-audio-close");
    let token = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.discover_missing_audio(window, cx);
            let token = shell.missing_audio_discovery.clone().unwrap();
            shell.show_missing_audio(window, cx);
            assert!(shell.missing_audio_discovery.is_none());
            token
        })
    });
    assert!(token.load(std::sync::atomic::Ordering::Acquire));
    view.run_until_parked();
    assert!(view.debug_bounds("missing-audio-assets").is_some());
}
