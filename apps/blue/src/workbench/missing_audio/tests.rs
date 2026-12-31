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
fn populated_audio_repair_distinguishes_row_actions_and_cancels_staged_files(
    cx: &mut TestAppContext,
) {
    use crate::style::{TextRole, palette, probe};
    use gpui::{Role, px, rgb, size};

    let (dir, _, editor, mut view) = setup(cx);
    let replacement = dir.path().join("found.wav");
    test_support::write_track_wave(&replacement, 100, 200);
    view.simulate_accessibility_activation();
    let browse = |cx: &mut TestAppContext, view: &mut VisualTestContext| {
        click(view, "missing-audio-browse-0");
        cx.simulate_path_prompt_response(|_| Some(vec![replacement.clone()]));
        view.run_until_parked();
    };
    browse(cx, &mut view);

    for (width, height, zoom) in [(1200., 768., 100), (900., 650., 120)] {
        view.simulate_resize(size(px(width), px(height)));
        if zoom == 120 {
            view.dispatch_action(crate::zoom::ZoomIn);
            view.dispatch_action(crate::zoom::ZoomIn);
        }
        view.run_until_parked();
        assert_eq!(view.read(crate::zoom::percent), zoom);
        let metrics = probe::Probe::start();
        probe::Probe::assert_named_dialog(&mut view, "Locate Missing Audio Files");
        for heading in ["Original File", "New File"] {
            metrics.assert_label(heading, TextRole::Headline, rgb(palette::MUTED).into());
        }
        for column in ["original", "replacement"] {
            metrics.assert_label(column, TextRole::Body, rgb(palette::FOREGROUND).into());
        }
        let list = view.debug_bounds("missing-audio-scroll").unwrap();
        let frame = view.debug_bounds("dialog-0").unwrap();
        // 12-unit top and bottom insets around the single Kit title line.
        let title_band =
            view.update(|window, _| crate::style::unit(44.).to_pixels(window.rem_size()));
        let body = view.debug_bounds("missing-audio-assets").unwrap();
        assert!(
            (body.top() - frame.top() - title_band).abs() <= px(2.),
            "{body:?} in {frame:?}"
        );
        assert!((list.left() - frame.left()).abs() <= px(2.));
        assert!((list.right() - frame.right()).abs() <= px(2.));
        for (id, caption, name) in [
            (
                ("missing-audio-browse", 0usize),
                "Browse",
                "Browse to replace source.wav",
            ),
            (
                ("missing-audio-browse", 1),
                "Browse",
                "Browse to replace later.wav",
            ),
            (
                ("missing-audio-clear", 0),
                "Clear",
                "Clear replacement for source.wav",
            ),
        ] {
            let action = view.update(|window, _| {
                gpui::base::test_support::find(window, &[], &id.into()).unwrap()
            });
            assert_eq!(action.role(), Some(Role::Button));
            assert_eq!(action.label(), Some(name));
            assert!(action.visible());
            metrics.assert_label(caption, TextRole::Body, rgb(palette::BRIGHT).into());
            let button = action.bounds();
            assert!(
                !button.is_empty()
                    && list.contains(&button.origin)
                    && list.contains(&button.bottom_right()),
                "{name} at {button:?} outside {list:?}",
            );
        }
        let cancel = metrics.assert_dialog_button(
            &mut view,
            "missing-audio-close",
            "Cancel",
            palette::BRIGHT,
        );
        let ok = metrics.assert_dialog_button(
            &mut view,
            "missing-audio-apply",
            "OK",
            palette::ON_PRIMARY,
        );
        assert!(list.bottom() <= cancel.bounds().top());
        assert!(cancel.bounds().right() <= ok.bounds().left());
    }

    click(&mut view, "missing-audio-clear-0");
    assert!(view.debug_bounds("missing-audio-clear-0").is_none());
    browse(cx, &mut view);
    assert!(view.debug_bounds("missing-audio-clear-0").is_some());
    let assert_keep = |metrics: &probe::Probe, view: &mut VisualTestContext| {
        let keep = metrics.assert_button_in_dialog(
            view,
            "dialog-1",
            "draft-keep-editing",
            "Keep Editing",
            rgb(palette::BRIGHT).into(),
        );
        assert_eq!(keep.focused(), Some(true));
        keep.bounds()
    };
    {
        let metrics = probe::Probe::start();
        test_support::press_key(&mut view, "escape");
        assert_eq!(view.read(crate::zoom::percent), 120);
        assert_keep(&metrics, &mut view);
    }
    // Resize and zoom while the nested decision owns focus. The safe
    // action must remain visible and Escape must dismiss only the question.
    view.simulate_resize(size(px(480.), px(720.)));
    for _ in 0..8 {
        view.dispatch_action(crate::zoom::ZoomIn);
    }
    view.run_until_parked();
    assert_eq!(view.read(crate::zoom::percent), 200);
    {
        use gpui::component::ActiveTheme;
        let metrics = probe::Probe::start();
        probe::Probe::assert_named_dialog(&mut view, "Discard Unsaved Changes?");
        view.update(|window, _| {
            metrics.assert_dialog(
                window,
                "Discard Unsaved Changes?",
                "Discard the selected audio replacements?",
            )
        });
        let danger = view.read(|cx| cx.theme().button_danger_foreground);
        let keep = assert_keep(&metrics, &mut view);
        let discard = metrics.assert_button_in_dialog(
            &mut view,
            "dialog-1",
            "draft-discard",
            "Discard Changes",
            danger,
        );
        assert_eq!(discard.focused(), Some(false));
        assert!(keep.bottom() <= discard.bounds().top());
    }
    test_support::press_key(&mut view, "tab");
    view.update(|window, _| {
        let discard = gpui::base::test_support::find(window, &[], &"draft-discard".into()).unwrap();
        assert_eq!(discard.focused(), Some(true));
    });
    test_support::press_key(&mut view, "escape");
    assert!(view.debug_bounds("draft-discard").is_none());
    assert!(view.debug_bounds("missing-audio-clear-0").is_some());
    view.dispatch_action(crate::zoom::ActualSize);
    view.simulate_resize(size(px(900.), px(650.)));
    view.run_until_parked();
    assert_eq!(view.read(crate::zoom::percent), 100);
    let metrics = probe::Probe::start();
    click(&mut view, "missing-audio-close");
    assert_keep(&metrics, &mut view);
    click(&mut view, "draft-keep-editing");
    assert!(view.debug_bounds("missing-audio-clear-0").is_some());
    click(&mut view, "missing-audio-close");
    click(&mut view, "draft-discard");
    assert!(view.debug_bounds("missing-audio-assets").is_none());
    cx.read(|cx| {
        let editor = editor.read(cx);
        assert_eq!(paths(editor), ["source.wav", "later.wav"]);
        assert!(!editor.history().unwrap().dirty());
        assert_eq!(editor.history().unwrap().undo_label(), None);
    });
}

#[gpui::test]
fn missing_audio_keep_editing_retires_the_outstanding_picker(cx: &mut TestAppContext) {
    let (dir, _, editor, mut view) = setup(cx);
    let replacement = dir.path().join("found.wav");
    test_support::write_track_wave(&replacement, 100, 200);
    click(&mut view, "missing-audio-browse-0");
    cx.simulate_path_prompt_response(|_| Some(vec![replacement.clone()]));
    view.run_until_parked();
    click(&mut view, "missing-audio-browse-1");
    assert!(cx.did_prompt_for_paths());
    click(&mut view, "missing-audio-close");
    click(&mut view, "draft-keep-editing");
    cx.simulate_path_prompt_response(|_| Some(vec![replacement]));
    view.run_until_parked();
    assert!(view.debug_bounds("missing-audio-clear-0").is_some());
    assert!(view.debug_bounds("missing-audio-clear-1").is_none());
    click(&mut view, "missing-audio-clear-0");
    click(&mut view, "missing-audio-close");
    assert!(view.debug_bounds("missing-audio-assets").is_none());
    cx.read(|cx| assert!(!editor.read(cx).history().unwrap().dirty()));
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
fn missing_audio_repair_stays_closed_when_healthy_unauthorized_or_readonly(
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

    assert!(!view.has_pending_prompt());
    // 2. Ask for the grant first, without opening the repair dialog.
    let unauth_dir = tempfile::tempdir().unwrap();
    let unauth_file = unauth_dir.path().join("unauth.blue");
    fs::write(&unauth_file, TRACK_MEDIA).unwrap();
    let unauth_input =
        crate::parse_input(["--edit-project".into(), unauth_file.into_os_string()].into_iter())
            .unwrap();
    let (_, mut view) = test_support::open(cx, unauth_input);
    assert!(view.debug_bounds("missing-audio-assets").is_none());

    assert!(view.has_pending_prompt());
    view.simulate_prompt_answer("Cancel");
    view.run_until_parked();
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
    assert!(!view.has_pending_prompt());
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
            shell.discover_missing_audio(None, window, cx);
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
            shell.discover_missing_audio(None, window, cx);
            shell.audio_lookups.discovery.active().unwrap().clone()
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
            assert!(shell.audio_lookups.discovery.active().is_none());
            shell.discover_missing_audio(None, window, cx);
            assert!(shell.audio_lookups.discovery.active().is_none());
        });
    });

    // Manual show_missing_audio cancels any pending auto-discovery token.
    click(&mut view, "missing-audio-close");
    let token = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.discover_missing_audio(None, window, cx);
            let token = shell.audio_lookups.discovery.active().unwrap().clone();
            shell.show_missing_audio(window, cx);
            assert!(shell.audio_lookups.discovery.active().is_some());
            token
        })
    });
    assert!(token.load(std::sync::atomic::Ordering::Acquire));
    view.run_until_parked();
    assert!(view.debug_bounds("missing-audio-assets").is_some());
}

fn choose_folder(view: &mut VisualTestContext, folder: Option<std::path::PathBuf>) {
    view.simulate_prompt_answer("Choose Folder…");
    view.run_until_parked();
    view.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        folder.map(|path| vec![path])
    });
    view.run_until_parked();
}

#[gpui::test]
fn file_open_offers_a_session_folder_then_repairs_a_moved_recording(cx: &mut TestAppContext) {
    test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("ordinary.blue");
    fs::write(&file, TRACK_MEDIA).unwrap();
    let (_, mut first) = test_support::open(cx, crate::Input::from(ProjectEditor::untitled()));
    first.dispatch_action(crate::OpenProject);
    first.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![file.clone()]));
    first.run_until_parked();
    cx.simulate_prompt_answer("Open in New Window");
    first.run_until_parked();
    let original = first.update(|window, _| window.window_handle());
    let handle = cx.read(|cx| cx.windows().into_iter().find(|w| *w != original).unwrap());
    let shell = cx.read(|cx| {
        let root = handle.downcast::<gpui::component::Root>().unwrap();
        crate::window_content(root.read(cx).unwrap(), cx)
            .downcast::<Workbench>()
            .ok()
            .unwrap()
    });
    let editor = cx.read(|cx| {
        let Playback::Project(editor) = &shell.read(cx).playback else {
            unreachable!()
        };
        editor.clone()
    });
    let mut view = VisualTestContext::from_window(handle, cx);
    assert!(cx.read(|cx| !editor.read(cx).host_enabled()));
    assert!(view.debug_bounds("missing-audio-assets").is_none());
    let moved = dir.path().join("moved.wav");
    test_support::write_track_wave(&moved, 100, 200);
    choose_folder(&mut view, Some(dir.path().to_owned()));
    cx.read(|cx| {
        let editor = editor.read(cx);
        assert!(!editor.history().unwrap().dirty());
        let (options, _) = editor.host_snapshot().unwrap();
        assert_eq!(options.audio_root, Some(dir.path().canonicalize().unwrap()));
        assert!(options.java.is_none() && !options.javascript && !options.external);
    });
    click(&mut view, "missing-audio-browse-0");
    cx.simulate_path_prompt_response(|_| Some(vec![moved]));
    view.run_until_parked();
    click(&mut view, "missing-audio-apply");
    cx.read(|cx| assert_eq!(paths(editor.read(cx)), ["moved.wav"]));
    view.dispatch_action(UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(paths(editor.read(cx)), ["source.wav"]);
        assert!(!editor.read(cx).history().unwrap().dirty());
    });
    view.dispatch_action(RedoProject);
    view.run_until_parked();
    view.dispatch_action(SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(file, true);
    assert_eq!(paths(&reopened), ["moved.wav"]);
    assert!(!reopened.host_enabled());

    let old = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.missing_audio_scope(window, cx).unwrap().0.options()
        })
    });
    let replacement = cx.read(|cx| editor.read(cx).reload_from_disk().unwrap());
    assert!(replacement.track_audio_root().is_none());
    view.dispatch_action(crate::SaveAsProject);
    view.run_until_parked();
    cx.simulate_new_path_selection(|_| Some(dir.path().join("retargeted.blue")));
    view.run_until_parked();
    assert!(cx.read(|cx| !editor.read(cx).host_enabled()));
    view.dispatch_action(OpenMissingAudioAssets);
    view.run_until_parked();
    choose_folder(&mut view, Some(dir.path().to_owned()));
    let new = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.missing_audio_scope(window, cx).unwrap().0.options()
        })
    });
    assert!(blue_host::unresolved_audio_paths(&[], &old).is_err());
    assert!(blue_host::unresolved_audio_paths(&[], &new).is_ok());
}

#[gpui::test]
fn recovery_and_cleanup_precede_optional_audio_and_retry(cx: &mut TestAppContext) {
    test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| crate::recovery::install_test(dir.path().join("recovery"), cx));
    let file = dir.path().join("ordered.blue");
    fs::write(&file, TRACK_MEDIA).unwrap();
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(old)
        .unwrap();
    fs::write(dir.path().join("ordered.blue~"), test_support::SINE).unwrap();
    let csd = dir.path().join("tempCsd1720000000111222.csd");
    fs::write(&csd, "<CsoundSynthesizer>\n</CsoundSynthesizer>\n").unwrap();
    fs::File::options()
        .write(true)
        .open(&csd)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let (shell, mut view) =
        test_support::open(cx, crate::Input::from(ProjectEditor::open(file, true)));
    let no_grant = |cx: &gpui::App| {
        let Playback::Project(editor) = &shell.read(cx).playback else {
            unreachable!()
        };
        assert!(!editor.read(cx).host_enabled());
        assert!(!editor.read(cx).history().unwrap().dirty());
    };
    assert!(view.pending_prompt().unwrap().0.contains("Recover"));
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.audio_open_pending);
            shell.show_missing_audio(window, cx);
            assert!(!shell.picking);
        });
    });
    assert!(view.pending_prompt().unwrap().0.contains("Recover"));
    view.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    view.simulate_prompt_answer("Keep Files");
    view.run_until_parked();
    view.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    cx.read(no_grant);
    view.dispatch_action(OpenMissingAudioAssets);
    view.run_until_parked();
    choose_folder(&mut view, None);
    cx.read(no_grant);
    view.dispatch_action(OpenMissingAudioAssets);
    view.run_until_parked();
    choose_folder(&mut view, Some(dir.path().join("vanished")));
    assert!(
        view.pending_prompt()
            .unwrap()
            .1
            .contains("Cannot open the audio folder")
    );
    view.simulate_prompt_answer("OK");
    view.run_until_parked();
    cx.read(no_grant);
    let other = tempfile::tempdir().unwrap();
    test_support::write_track_wave(&other.path().join("source.wav"), 100, 200);
    view.dispatch_action(OpenMissingAudioAssets);
    view.run_until_parked();
    choose_folder(&mut view, Some(other.path().to_owned()));
    assert!(view.debug_bounds("missing-audio-assets").is_none());
    assert!(
        view.pending_prompt()
            .unwrap()
            .1
            .contains("No unresolved audio files.")
    );
    view.simulate_prompt_answer("OK");
    cx.read(|cx| {
        let Playback::Project(editor) = &shell.read(cx).playback else {
            unreachable!()
        };
        assert_eq!(
            editor.read(cx).track_audio_root(),
            Some(other.path().canonicalize().unwrap().as_path())
        );
    });
}

#[gpui::test]
fn audio_folder_picker_ignores_replaced_project_and_skips_unsaved_recovery(
    cx: &mut TestAppContext,
) {
    test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("closed.blue");
    fs::write(&file, TRACK_MEDIA).unwrap();
    let (shell, mut view) =
        test_support::open(cx, crate::Input::from(ProjectEditor::open(file, true)));
    view.simulate_prompt_answer("Choose Folder…");
    view.run_until_parked();
    let recovered = crate::project::ProjectSession::recovered(TRACK_MEDIA.into()).unwrap();
    view.update(|window, cx| crate::replace_project(ProjectEditor::new(recovered), window, cx));
    cx.simulate_path_prompt_response(|_| Some(vec![dir.path().to_owned()]));
    view.run_until_parked();
    assert!(!view.has_pending_prompt());
    assert!(view.debug_bounds("missing-audio-assets").is_none());
    cx.update(|cx| {
        assert!(crate::file_dialog::last_folder(crate::file_dialog::Category::Audio, cx).is_none())
    });
    cx.read(|cx| {
        let Playback::Project(editor) = &shell.read(cx).playback else {
            unreachable!()
        };
        assert!(!editor.read(cx).host_enabled());
    });
}

#[gpui::test]
fn audio_folder_picker_does_not_grant_after_a_project_edit(cx: &mut TestAppContext) {
    test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("edited.blue");
    fs::write(&file, TRACK_MEDIA).unwrap();
    let (shell, mut view) =
        test_support::open(cx, crate::Input::from(ProjectEditor::open(file, true)));
    view.simulate_prompt_answer("Choose Folder…");
    view.run_until_parked();
    let editor = view.update(|window, cx| {
        let Playback::Project(editor) = &shell.read(cx).playback else {
            unreachable!()
        };
        let editor = editor.clone();
        editor.update(cx, |project, cx| {
            let patch = project.document().unwrap().project_code_patch(
                ProjectCodeField::GlobalScore,
                "; changed during picker".into(),
            );
            assert!(project.command(
                Command::from(ProjectOperation::ProjectCode(patch)),
                |_| {},
                window,
                cx
            ));
        });
        editor
    });
    cx.simulate_path_prompt_response(|_| Some(vec![dir.path().to_owned()]));
    view.run_until_parked();
    assert!(view.debug_bounds("missing-audio-assets").is_none());
    cx.read(|cx| {
        assert!(!editor.read(cx).host_enabled());
        assert!(editor.read(cx).history().unwrap().dirty());
        assert!(!shell.read(cx).picking);
    });
}

#[gpui::test]
fn manual_scan_yields_to_project_prompts_and_close(cx: &mut TestAppContext) {
    let (_dir, shell, editor, mut view) = setup(cx);
    click(&mut view, "missing-audio-close");
    let reverted = cx.read(|cx| editor.read(cx).reload_from_disk().unwrap());
    assert_eq!(
        reverted.track_audio_root(),
        cx.read(|cx| editor
            .read(cx)
            .track_audio_root()
            .map(std::path::Path::to_owned))
            .as_deref()
    );
    view.update(|window, cx| {
        let snapshot = editor.update(cx, |editor, cx| editor.begin_prompt(cx).unwrap());
        shell.update(cx, |shell, cx| {
            shell.show_missing_audio(window, cx);
            assert!(shell.audio_lookups.discovery.active().is_none());
        });
        editor.update(cx, |editor, cx| assert!(editor.finish_prompt(snapshot, cx)));
        shell.update(cx, |shell, cx| shell.show_missing_audio(window, cx));
        let snapshot = editor.update(cx, |editor, cx| editor.begin_prompt(cx).unwrap());
        editor.update(cx, |editor, cx| assert!(editor.finish_prompt(snapshot, cx)));
    });
    view.run_until_parked();
    assert!(view.debug_bounds("missing-audio-assets").is_none());
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.show_missing_audio(window, cx);
            assert!(shell.audio_lookups.discovery.active().is_some());
            assert!(shell.should_close(window, cx));
        });
        window.remove_window();
    });
    cx.background_executor.run_until_parked();
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn manual_check_without_references_reports_no_unresolved_files(cx: &mut TestAppContext) {
    test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("no-media.blue");
    fs::write(&path, test_support::SINE).unwrap();
    let (_, mut view) = test_support::open(cx, crate::Input::from(ProjectEditor::open(path, true)));
    assert!(!view.has_pending_prompt());
    view.dispatch_action(OpenMissingAudioAssets);
    view.run_until_parked();
    assert!(
        view.pending_prompt()
            .unwrap()
            .1
            .contains("No unresolved audio files.")
    );
    assert!(!cx.did_prompt_for_paths());
}

#[gpui::test]
fn media_folder_change_invalidates_waveform_and_replays_without_relink(cx: &mut TestAppContext) {
    use crate::project::WaveformPreview;
    use blue_data::project::ProjectPropertiesEdit;

    test_support::init(cx);
    let dir = crate::test_support::project_dir();
    let folder = dir.path().join("custom");
    fs::create_dir(&folder).unwrap();
    test_support::write_track_wave(&folder.join("source.wav"), 100, 200);
    let file = dir.path().join("study.blue");
    fs::write(
        &file,
        TRACK_MEDIA.replace(
            "<projectProperties>",
            "<projectProperties><mediaFolder>custom</mediaFolder>",
        ),
    )
    .unwrap();
    let project = ProjectEditor::with_runtime(
        file.clone(),
        true,
        None,
        Some(dir.path().canonicalize().unwrap()),
    );
    let (shell, mut view) = test_support::open(cx, crate::Input::from(project));
    let editor = cx.read(|cx| {
        let Playback::Project(editor) = &shell.read(cx).playback else {
            unreachable!()
        };
        editor.clone()
    });
    let ready = |cx: &gpui::App| {
        matches!(
            editor.read(cx).waveform("source.wav"),
            Some(WaveformPreview::Ready(_))
        )
    };
    assert!(view.debug_bounds("missing-audio-assets").is_none());
    assert!(cx.read(ready));
    view.update(|window, cx| {
        editor.update(cx, |project, cx| {
            let patch = project
                .history()
                .unwrap()
                .document()
                .project_properties_patch(ProjectPropertiesEdit {
                    media_folder: Some("other".into()),
                    ..Default::default()
                });
            assert!(project.command(
                Command::from(ProjectOperation::ProjectProperties(patch)),
                |_| {},
                window,
                cx,
            ));
        })
    });
    view.run_until_parked();
    assert!(cx.read(|cx| matches!(
        editor.read(cx).waveform("source.wav"),
        Some(WaveformPreview::Missing)
    )));
    view.dispatch_action(UndoProject);
    view.run_until_parked();
    assert!(cx.read(ready));
    cx.read(|cx| {
        assert_eq!(paths(editor.read(cx)), ["source.wav"]);
        assert!(!editor.read(cx).history().unwrap().dirty());
    });
    view.dispatch_action(RedoProject);
    view.run_until_parked();
    assert!(!cx.read(ready));
    view.dispatch_action(SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(file, true);
    assert_eq!(paths(&reopened), ["source.wav"]);
    assert_eq!(reopened.project_properties().unwrap().media_folder, "other");
}

#[gpui::test]
fn file_open_batch_waits_for_repair_before_opening_the_next_project(cx: &mut TestAppContext) {
    file_open_batch(cx, true);
}

#[gpui::test]
fn file_open_batch_waits_for_an_invalid_folder_warning(cx: &mut TestAppContext) {
    file_open_batch(cx, false);
}

fn file_open_batch(cx: &mut TestAppContext, valid_folder: bool) {
    test_support::init(cx);
    let dir = crate::test_support::project_dir();
    let media = dir.path().join("media.blue");
    let next = dir.path().join("next.blue");
    fs::write(&media, TRACK_MEDIA).unwrap();
    fs::write(&next, test_support::UNTITLED).unwrap();
    let (_, mut view) = test_support::open(cx, crate::Input::from(ProjectEditor::untitled()));
    view.dispatch_action(crate::OpenProject);
    view.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![media.clone(), next.clone()]));
    view.run_until_parked();
    view.simulate_prompt_answer("Replace Current Project");
    view.run_until_parked();
    let folder = if valid_folder {
        dir.path().to_owned()
    } else {
        dir.path().join("vanished")
    };
    choose_folder(&mut view, Some(folder));
    assert_eq!(view.document_path(), Some(media));
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    if valid_folder {
        click(&mut view, "missing-audio-close");
    } else {
        assert!(
            view.pending_prompt()
                .unwrap()
                .1
                .contains("Cannot open the audio folder")
        );
        view.simulate_prompt_answer("OK");
        view.run_until_parked();
    }
    let first = view.update(|w, _| w.window_handle());
    let second = cx.read(|cx| {
        assert_eq!(cx.windows().len(), 2);
        cx.windows().into_iter().find(|h| *h != first).unwrap()
    });
    assert_eq!(
        VisualTestContext::from_window(second, cx).document_path(),
        Some(next)
    );
}

#[gpui::test]
fn disabled_live_cell_can_relink_after_declining_folder_access(cx: &mut TestAppContext) {
    test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("live.blue");
    let source = test_support::SINE.replace("</blueData>", r#"<liveData><liveObjectBins columns="1" rows="1"><bin>
        <liveObject uniqueId="take"><enabled>false</enabled>
        <soundObject type="blue.soundObject.AudioFile"><soundFileName>gone.wav</soundFileName></soundObject>
        </liveObject></bin></liveObjectBins></liveData></blueData>"#);
    fs::write(&file, source).unwrap();
    let (shell, mut view) = test_support::open(cx, ProjectEditor::open(file.clone(), true).into());
    let editor = cx.read(|cx| {
        let Playback::Project(editor) = &shell.read(cx).playback else {
            unreachable!()
        };
        editor.clone()
    });
    assert!(view.pending_prompt().unwrap().0.contains("local audio"));
    view.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    cx.read(|cx| {
        let editor = editor.read(cx);
        assert!(!editor.host_enabled());
        assert!(!editor.history().unwrap().dirty());
        assert_eq!(paths(editor), ["gone.wav"]);
    });
    let take = dir.path().join("take.wav");
    test_support::write_track_wave(&take, 100, 200);
    view.dispatch_action(OpenMissingAudioAssets);
    view.run_until_parked();
    choose_folder(&mut view, Some(dir.path().to_owned()));
    click(&mut view, "missing-audio-browse-0");
    cx.simulate_path_prompt_response(|_| Some(vec![take]));
    view.run_until_parked();
    click(&mut view, "missing-audio-apply");
    cx.read(|cx| {
        let editor = editor.read(cx);
        assert_eq!(paths(editor), ["take.wav"]);
        assert_eq!(
            editor.history().unwrap().undo_label(),
            Some("Relink Missing Audio")
        );
        let (options, _) = editor.host_snapshot().unwrap();
        assert!(options.java.is_none() && !options.javascript && !options.external);
    });
    view.dispatch_action(UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| paths(editor.read(cx))), ["gone.wav"]);
    view.dispatch_action(RedoProject);
    view.run_until_parked();
    view.dispatch_action(SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(file, true);
    assert_eq!(paths(&reopened), ["take.wav"]);
    assert!(!reopened.host_enabled());
}
