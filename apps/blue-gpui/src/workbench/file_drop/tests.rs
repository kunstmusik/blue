use super::{MAX_BYTES, read_text};
use crate::test_support::{self, SINE, drop_files, write_track_wave};
use crate::workbench::{PanelKey, Playback, Workbench};
use blue_data::project::{ArrangementEdit, ClipsEdit, ProjectOperation};
use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext};
use gpui_kit::{App, ExternalPaths, Window};
use std::fs::{self, File};

/// Release files, then run `meanwhile` before any worker has answered.
pub(in crate::workbench) fn drop_files_then(
    view: &mut VisualTestContext,
    target: &'static str,
    paths: &[std::path::PathBuf],
    meanwhile: impl FnOnce(&mut Window, &mut App),
) {
    let position = test_support::hover_files(view, target, paths);
    view.update(|window, cx| {
        window.dispatch_event(
            gpui_kit::InputEvent::to_platform_input(gpui_kit::FileDropEvent::Submit { position }),
            cx,
        );
        meanwhile(window, cx);
    });
    view.run_until_parked();
}

/// Release files, then change the project before any worker has answered.
pub(in crate::workbench) fn drop_files_then_edit(
    view: &mut VisualTestContext,
    shell: &Entity<Workbench>,
    target: &'static str,
    paths: &[std::path::PathBuf],
) {
    let shell = shell.clone();
    drop_files_then(view, target, paths, move |window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!("expected a project")
            };
            let document = project.read(cx).history().unwrap().document();
            let patch = document.arrangement_patch(ArrangementEdit::Add {});
            assert!(shell.apply_project_command(
                ProjectOperation::Arrangement(patch).into(),
                window,
                cx
            ));
        });
    });
}

/// Assert that a message is shown, and close it.
pub(in crate::workbench) fn said(
    view: &mut VisualTestContext,
    cx: &mut TestAppContext,
    message: &str,
) {
    let (_, detail) = cx.pending_prompt().expect("a message");
    assert!(detail.contains(message), "{detail}");
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
}

#[test]
fn reads_only_bounded_regular_files_with_a_listed_extension() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.BINSTR");
    fs::write(&path, "<x/>").unwrap();
    assert_eq!(read_text(&path, &["binstr"]).unwrap(), "<x/>");
    assert!(read_text(&path, &["udo"]).unwrap_err().contains(".udo"));
    let folder = dir.path().join("b.binstr");
    fs::create_dir(&folder).unwrap();
    assert!(read_text(&folder, &["binstr"]).is_err());
    File::create(&path).unwrap().set_len(MAX_BYTES + 1).unwrap();
    assert!(
        read_text(&path, &["binstr"])
            .unwrap_err()
            .contains("192 MiB")
    );
}

#[gpui::test]
fn project_file_opens_a_window_from_any_target_and_a_broken_one_does_not(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = test_support::open_score(cx, SINE, true);
    let other = dir.path().join("other.BLUE");
    fs::write(&other, SINE).unwrap();
    let broken = dir.path().join("broken.blue");
    fs::write(&broken, "<blueData>").unwrap();
    let count = |cx: &mut TestAppContext| cx.update(|cx| cx.windows().len());
    let before = count(cx);
    drop_files(&mut view, "timeline-lane-0-0", &[broken]);
    assert_eq!(count(cx), before);
    said(&mut view, cx, "Could not open");
    // The panel tab strip is no target of its own; the window root takes it.
    let position = gpui_kit::point(gpui_kit::px(4.), gpui_kit::px(4.));
    view.simulate_event(gpui_kit::FileDropEvent::Entered {
        position,
        paths: ExternalPaths([other].into_iter().collect()),
    });
    view.simulate_event(gpui_kit::FileDropEvent::Submit { position });
    view.run_until_parked();
    assert_eq!(count(cx), before + 1);
    cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        assert!(!project.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn recording_released_on_a_bin_becomes_its_clip_or_leaves_it_alone(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let sources = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let file = root.join("study.blue");
    fs::write(
        &file,
        SINE.replace(
            "<projectProperties>",
            "<projectProperties><mediaFolder>media</mediaFolder><copyToMediaFileOnImport>true</copyToMediaFileOnImport>",
        ),
    )
    .unwrap();
    let recording = sources.path().join("Percussion.wav");
    write_track_wave(&recording, 3000, -2000);
    test_support::init(cx);
    let (shell, mut view) = test_support::open(
        cx,
        crate::Input::from(crate::project::ProjectEditor::with_runtime(
            file,
            true,
            None,
            Some(root.clone()),
        )),
    );
    view.simulate_resize(gpui_kit::size(gpui_kit::px(1300.), gpui_kit::px(920.)));
    let project = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::Clips, window, cx);
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            project.clone()
        })
    });
    view.run_until_parked();
    for id in ["clips-add-track", "clips-create-scene"] {
        let at = view.debug_bounds(id).unwrap().center();
        view.simulate_click(at, Default::default());
        view.run_until_parked();
    }
    let snapshot = |cx: &TestAppContext| {
        cx.read(|cx| {
            let document = project.read(cx).history().unwrap().document();
            format!("{:?}", document.clips_snapshot().unwrap().scenes)
        })
    };
    let empty = snapshot(cx);
    let text = root.join("notes.txt");
    fs::write(&text, "text").unwrap();
    drop_files(&mut view, "clips-slot-0-0", std::slice::from_ref(&text));
    said(&mut view, cx, "Drop a WAV recording on a bin");
    drop_files_then_edit(
        &mut view,
        &shell,
        "clips-slot-0-0",
        std::slice::from_ref(&recording),
    );
    said(&mut view, cx, super::CHANGED);
    assert_eq!(snapshot(cx), empty);
    assert!(!root.join("media").exists());

    // The scene goes away while its recording is read.
    let scene = cx.read(|cx| {
        let document = project.read(cx).history().unwrap().document();
        document.clips_snapshot().unwrap().scenes[0].id.clone()
    });
    let owner = shell.clone();
    drop_files_then(
        &mut view,
        "clips-slot-0-0",
        std::slice::from_ref(&recording),
        move |window, cx| {
            owner.update(cx, |shell, cx| {
                let Playback::Project(project) = &shell.playback else {
                    panic!()
                };
                let document = project.read(cx).history().unwrap().document();
                let patch = document.clips_patch(ClipsEdit::RemoveScene { scene_id: scene });
                assert!(shell.apply_project_command(
                    ProjectOperation::Clips(patch).into(),
                    window,
                    cx
                ));
            });
        },
    );
    said(&mut view, cx, super::CHANGED);
    assert!(!root.join("media").exists());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(snapshot(cx), empty);

    drop_files(
        &mut view,
        "clips-slot-0-0",
        std::slice::from_ref(&recording),
    );
    let filled = snapshot(cx);
    assert!(
        filled.contains("Percussion") && filled.contains("AudioClip"),
        "{filled}"
    );
    assert!(root.join("media/Percussion.wav").is_file());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(snapshot(cx), empty);
    // A question answered during the copy changes nothing.
    let asked = project.clone();
    drop_files_then(
        &mut view,
        "clips-slot-0-0",
        std::slice::from_ref(&recording),
        move |_, cx| {
            asked.update(cx, |project, cx| {
                let prompt = project.begin_prompt(cx).unwrap();
                assert!(project.finish_prompt(prompt, cx));
            });
        },
    );
    assert!(cx.pending_prompt().is_none());
    let filled = snapshot(cx);
    assert!(filled.contains("Percussion"), "{filled}");
    // A recording on a filled bin replaces it, and one undo brings it back.
    let other = sources.path().join("Snare.wav");
    write_track_wave(&other, 100, -100);
    drop_files(&mut view, "clips-slot-0-0", std::slice::from_ref(&other));
    assert!(cx.pending_prompt().is_none());
    assert!(snapshot(cx).contains("Snare"));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(snapshot(cx), filled);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(snapshot(cx), empty);
    let kept = snapshot(cx);
    shell.update(cx, |shell, _| shell.picking = true);
    drop_files(
        &mut view,
        "clips-slot-0-0",
        std::slice::from_ref(&recording),
    );
    said(&mut view, cx, super::PENDING);
    shell.update(cx, |shell, _| shell.picking = false);
    let prompted = project.clone();
    drop_files_then(
        &mut view,
        "clips-slot-0-0",
        std::slice::from_ref(&recording),
        move |_, cx| {
            prompted.update(cx, |project, cx| {
                project.begin_prompt(cx).unwrap();
            });
        },
    );
    said(&mut view, cx, super::PENDING);
    assert_eq!(snapshot(cx), kept);
}

/// Linux draws prompts in the window, where a second one replaces the first.
#[gpui::test]
fn a_refused_drop_leaves_an_open_question_alone(cx: &mut TestAppContext) {
    test_support::init(cx);
    cx.update(|cx| cx.set_prompt_builder(gpui_kit::fallback_prompt_renderer));
    let (_shell, mut view) = test_support::open(
        cx,
        crate::Input::from(crate::project::ProjectEditor::untitled()),
    );
    let mut answer = view.update(|window, cx| {
        let answer = window.prompt(
            gpui_kit::PromptLevel::Info,
            "Revert?",
            None,
            &["Cancel"],
            cx,
        );
        super::refuse(super::PENDING, window, cx);
        answer
    });
    view.run_until_parked();
    assert_eq!(answer.try_recv(), Ok(None));
}

#[gpui::test]
fn unsaved_project_has_no_audio_folder_so_a_bin_refuses(cx: &mut TestAppContext) {
    let sources = tempfile::tempdir().unwrap();
    let recording = sources.path().join("Percussion.wav");
    write_track_wave(&recording, 3000, -2000);
    test_support::init(cx);
    let (shell, mut view) = test_support::open(
        cx,
        crate::Input::from(crate::project::ProjectEditor::untitled()),
    );
    view.simulate_resize(gpui_kit::size(gpui_kit::px(1300.), gpui_kit::px(920.)));
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::Clips, window, cx)
        })
    });
    view.run_until_parked();
    for id in ["clips-add-track", "clips-create-scene"] {
        let at = view.debug_bounds(id).unwrap().center();
        view.simulate_click(at, Default::default());
        view.run_until_parked();
    }
    let xml = |cx: &TestAppContext| {
        cx.read(|cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!()
            };
            let document = project.read(cx).history().unwrap().document();
            document.project().unwrap().save_xml()
        })
    };
    let before = xml(cx);
    drop_files(&mut view, "clips-slot-0-0", &[recording]);
    said(&mut view, cx, "access to its audio folder");
    assert_eq!(xml(cx), before);
}

#[cfg(unix)]
#[test]
fn a_pipe_is_refused_without_waiting_for_a_writer() {
    let dir = tempfile::tempdir().unwrap();
    let pipe = dir.path().join("a.binstr");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap();
    assert!(made.success());
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || send.send(read_text(&pipe, &["binstr"]).unwrap_err()));
    let error = receive
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the read waits on the pipe");
    assert!(error.contains("regular file"), "{error}");
}
