//! Exercise the native picker boundary with GPUI's simulated OS.
use super::{Playback, ProjectEditor, Workbench};
use crate::test_support::{init, open};
use crate::{Input, recents, welcome::Welcome};
use gpui_kit::{
    self as gpui, AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext,
    component::Root,
};
use std::{fs, path::Path};

use crate::test_support::UNTITLED as START;

mod load_failures;
mod opening;

fn answer(view: &mut VisualTestContext, button: &str) {
    view.simulate_prompt_answer(button);
    view.run_until_parked();
}

fn install_recents(cx: &mut TestAppContext, path: &Path) {
    cx.update(|cx| recents::install_at(path.to_owned(), cx));
}

fn launch(cx: &mut TestAppContext) -> (Entity<ProjectEditor>, VisualTestContext) {
    init(cx);
    let (shell, view) = open(cx, crate::parse_input(std::iter::empty()).unwrap());
    (project(cx, &shell), view)
}

fn open_welcome(cx: &mut TestAppContext) -> VisualTestContext {
    let handle = cx.open_window(gpui::size(gpui::px(1200.), gpui::px(800.)), |window, cx| {
        let welcome = cx.new(|cx| Welcome::new(window, cx));
        Root::new(crate::document_content(welcome, cx), window, cx)
    });
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    view
}

fn workbench(view: &mut VisualTestContext) -> Entity<Workbench> {
    view.update(|window, cx| {
        let root = window.root::<Root>().flatten().unwrap();
        crate::window_content(root.read(cx), cx)
            .downcast::<Workbench>()
            .ok()
            .unwrap()
    })
}

fn project(cx: &TestAppContext, shell: &Entity<Workbench>) -> Entity<ProjectEditor> {
    cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!("expected project")
        };
        p.clone()
    })
}

fn edit(view: &mut VisualTestContext, p: &Entity<ProjectEditor>, text: &'static str) {
    view.update(|window, cx| {
        let score = p.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |s, cx| {
            s.set_value(text, window, cx);
            s.focus(window, cx);
        });
    });
    view.run_until_parked();
}

fn key(view: &mut VisualTestContext, suffix: &str) {
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    view.simulate_keystrokes(&format!("{modifier}-{suffix}"));
    view.run_until_parked();
}

#[gpui::test]
fn project_title_tracks_marker_through_cancelled_close_history_and_save(cx: &mut TestAppContext) {
    let (_dir, _, mut view) = crate::test_support::open_score(cx, crate::test_support::SINE, true);
    let clean = "Blue - score.blue";
    let modified = "Blue - score.blue - [modified]";
    assert_eq!(view.window_title().unwrap(), clean);
    view.dispatch_action(crate::AddMarker);
    view.run_until_parked();
    assert_eq!(view.window_title().unwrap(), modified);
    key(&mut view, "w");
    answer(&mut view, "Cancel");
    assert_eq!(view.window_title().unwrap(), modified);
    key(&mut view, "z");
    assert_eq!(view.window_title().unwrap(), clean);
    key(&mut view, "shift-z");
    assert_eq!(view.window_title().unwrap(), modified);
    key(&mut view, "s");
    assert_eq!(view.window_title().unwrap(), clean);
}

#[gpui::test]
fn read_only_project_title_identifies_the_preview(cx: &mut TestAppContext) {
    let (_dir, _, mut view) = crate::test_support::open_score(cx, crate::test_support::SINE, false);
    assert_eq!(
        view.window_title().unwrap(),
        "Blue - score.blue  ·  Read only"
    );
}

#[gpui::test]
fn revert_confirms_and_preserves_edits_on_stale_or_failed_reload(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("revert.blue");
    fs::write(&file, START).unwrap();
    let (shell, mut view) = open(cx, Input::from(ProjectEditor::open(file.clone(), true)));
    let p = project(cx, &shell);
    edit(&mut view, &p, "i1 0 1 610");
    view.dispatch_action(crate::RevertProject);
    view.run_until_parked();
    crate::prompt::answer_revert(&mut view, false);
    assert!(cx.read(|cx| p.read(cx).pending(cx)));
    view.dispatch_action(crate::RevertProject);
    view.run_until_parked();
    edit(&mut view, &p, "i1 0 1 630");
    crate::prompt::answer_revert(&mut view, true);
    assert!(cx.pending_prompt().unwrap().1.contains("changed"));
    cx.simulate_prompt_answer("OK");
    fs::write(&file, "<broken>").unwrap();
    view.dispatch_action(crate::RevertProject);
    view.run_until_parked();
    crate::prompt::answer_revert(&mut view, true);
    assert!(cx.pending_prompt().unwrap().1.contains("Could not revert"));
    cx.simulate_prompt_answer("OK");
    assert!(cx.read(|cx| p.read(cx).pending(cx)));
    // A floating frame can dispatch Revert while the main window owns a
    // dialog. Never let a late answer carry that dialog into a new document.
    use gpui_kit::component::WindowExt as _;
    view.dispatch_action(crate::RevertProject);
    view.run_until_parked();
    view.update(|window, cx| {
        window.open_dialog(cx, |dialog, _, _| dialog.title("Project settings"));
    });
    crate::prompt::answer_revert(&mut view, true);
    assert_eq!(workbench(&mut view), shell);
    view.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        shell.update(cx, |shell, cx| shell.revert_project(window, cx));
        window.close_dialog(cx);
    });
    assert!(cx.pending_prompt().is_none());
    let disk = START.replace("293.66", "480.25");
    fs::write(&file, &disk).unwrap();
    view.dispatch_action(crate::RevertProject);
    view.run_until_parked();
    crate::prompt::answer_revert(&mut view, true);
    let loaded = project(cx, &workbench(&mut view));
    assert_ne!(loaded, p);
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    cx.read(|cx| {
        let session = loaded.read(cx);
        assert!(session.csd().unwrap().contains("480.25"));
        assert!(!session.pending(cx));
        assert!(!session.history().unwrap().dirty());
        assert!(session.history().unwrap().undo_label().is_none());
    });
    assert_eq!(fs::read_to_string(&file).unwrap(), disk);
}

fn assert_blank_project(project: &ProjectEditor) {
    assert!(
        project.diagnostics().is_empty(),
        "{:?}",
        project.diagnostics()
    );
    let history = project.history().unwrap();
    assert!(!history.dirty());
    assert!(history.undo_label().is_none());
    let document = history.document();
    assert!(document.instrument_targets().is_empty());
    assert!(document.score_targets().is_empty());
    let score = document.keyed_score_timeline();
    let [group] = score.as_slice() else {
        panic!("Expected a single Track layer group");
    };
    assert_eq!(group.name, "Track Layer Group");
    assert_eq!(group.kind, "tracks");
    let [track] = group.layers.as_slice() else {
        panic!("Expected a single Track");
    };
    assert!(track.name.is_empty());
    assert!(track.objects.is_empty());
    assert!(track.clips.is_empty());
    let mixer = document.mixer_snapshot();
    assert!(mixer.enabled);
    assert!(mixer.meters_enabled);
    assert_eq!(mixer.meter_profile, "peak-rms-mixing-plus-6");
    let csd = project.csd().unwrap();
    let score_text = csd
        .split_once("<CsScore>")
        .unwrap()
        .1
        .split_once("</CsScore>")
        .unwrap()
        .0;
    // Electron enables the mixer by default. Only its zero-duration
    // infrastructure event belongs in an otherwise empty project.
    let events: Vec<_> = score_text
        .lines()
        .filter(|line| line.trim_start().starts_with('i'))
        .collect();
    assert_eq!(events, [r#"i"BlueMixer"	0.0	0"#]);
}

#[gpui::test]
fn welcome_new_project_saves_and_reopens_blank(cx: &mut TestAppContext) {
    init(cx);
    let dir = crate::test_support::project_dir();
    install_recents(cx, &dir.path().join("recents"));
    let mut view = open_welcome(cx);
    let new_button = view.debug_bounds("welcome-new").unwrap();
    view.simulate_click(new_button.center(), Modifiers::default());
    view.run_until_parked();
    let shell = workbench(&mut view);
    let new_project = project(cx, &shell);
    cx.read(|cx| assert_blank_project(new_project.read(cx)));
    assert_eq!(
        view.window_title().unwrap(),
        "Blue - New Project - [UNSAVED PROJECT]"
    );
    assert!(view.document_path().is_none());

    key(&mut view, "s");
    assert!(cx.did_prompt_for_new_path());
    let file = dir.path().join("Blank study.blue");
    cx.simulate_new_path_selection(|_| Some(file.clone()));
    view.run_until_parked();
    assert_eq!(view.document_path().as_ref(), Some(&file));
    assert_eq!(view.window_title().unwrap(), "Blue - Blank study.blue");
    let saved = fs::read_to_string(&file).unwrap();
    assert!(saved.contains("<arrangement/>"));
    assert!(!saved.contains("Sine Melody"));

    key(&mut view, "w");
    assert!(cx.read(|cx| cx.windows().is_empty()));
    let mut welcome = open_welcome(cx);
    let recent = welcome.debug_bounds("welcome-recent-0").unwrap();
    welcome.simulate_click(recent.center(), Modifiers::default());
    welcome.run_until_parked();
    let shell = workbench(&mut welcome);
    let reopened = project(cx, &shell);
    assert_ne!(reopened, new_project);
    assert_eq!(welcome.document_path().as_ref(), Some(&file));
    cx.read(|cx| {
        let editor = reopened.read(cx);
        assert_blank_project(editor);
        assert_eq!(
            editor
                .history()
                .unwrap()
                .document()
                .project()
                .unwrap()
                .save_xml(),
            saved,
        );
    });
}

// This joins the Welcome, authoring and file workflows through their usual
// editors, context menu and keystrokes in the simulated desktop.
fn welcome_authored_project(
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<Workbench>, VisualTestContext) {
    use gpui_kit::{MouseButton, point, px};
    init(cx);
    let dir = crate::test_support::project_dir();
    install_recents(cx, &dir.path().join("recents"));
    let mut view = open_welcome(cx);
    let bounds = view.debug_bounds("welcome-new").unwrap();
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
    let shell = workbench(&mut view);
    let p = project(cx, &shell);
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    for id in ["orchestra-add", "orchestra-add-generic", "instrument-0"] {
        let bounds = view.debug_bounds(id).unwrap();
        let at = if id == "instrument-0" {
            point(bounds.left() + px(4.), bounds.center().y)
        } else {
            bounds.center()
        };
        view.simulate_click(at, Modifiers::default());
        view.run_until_parked();
    }
    let body = view.debug_bounds("instrument-body").unwrap();
    view.simulate_click(body.center(), Modifiers::default());
    key(&mut view, "a");
    view.simulate_input("aTone poscil 0.08, 523\nblueMixerOut aTone, aTone");
    view.run_until_parked();
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    let lane = view.debug_bounds("timeline-lane-0-0").unwrap();
    let at = point(lane.left() + px(4.), lane.center().y);
    let mods = Modifiers::default();
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, MouseButton::Right, mods);
    view.simulate_mouse_up(at, MouseButton::Right, mods);
    view.run_until_parked();
    view.simulate_keystrokes("down enter enter");
    view.run_until_parked();
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    let score = view.debug_bounds("project-score").unwrap();
    view.simulate_click(score.center(), Modifiers::default());
    key(&mut view, "a");
    view.simulate_input("i1 1 1");
    view.run_until_parked();
    key(&mut view, "s");
    let file = dir.path().join("Authored.blue");
    cx.simulate_new_path_selection(|_| Some(file.clone()));
    view.run_until_parked();
    let csd = cx.read(|cx| p.read(cx).csd().unwrap());
    assert!(csd.contains("poscil 0.08, 523"));
    assert!(
        csd.lines()
            .any(|line| line.split_whitespace().next() == Some("i1"))
    );
    key(&mut view, "a");
    view.simulate_input("i1 1 2");
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    assert!(cx.read(|cx| p.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(cx.read(|cx| !p.read(cx).history().unwrap().dirty()));
    assert_eq!(cx.read(|cx| p.read(cx).csd().unwrap()), csd);
    key(&mut view, "w");
    assert!(cx.read(|cx| cx.windows().is_empty()));
    let mut welcome = open_welcome(cx);
    let recent = welcome.debug_bounds("welcome-recent-0").unwrap();
    welcome.simulate_click(recent.center(), Modifiers::default());
    welcome.run_until_parked();
    let reopened = project(cx, &workbench(&mut welcome));
    assert_ne!(reopened, p);
    assert_eq!(welcome.document_path().as_ref(), Some(&file));
    assert_eq!(cx.read(|cx| reopened.read(cx).csd().unwrap()), csd);
    let shell = workbench(&mut welcome);
    (dir, shell, welcome)
}

#[gpui::test]
fn welcome_authored_project_saves_and_reopens(cx: &mut TestAppContext) {
    let _ = welcome_authored_project(cx);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; null audio and disposable WAV only"]
fn welcome_authored_project_plays_replays_and_renders(cx: &mut TestAppContext) {
    use super::docking_test::{
        click_transport,
        server_playback::{capture, drive},
    };
    use std::time::{Duration, Instant};

    let (dir, shell, mut view) = welcome_authored_project(cx);
    let player = capture(&shell, &mut view, &dir.path().join("play.pcm"));
    click_transport(&mut view, "blue-play");
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let started = view.update(|_, cx| {
            let player = player.read(cx);
            assert!(
                player.active(),
                "{}: {}",
                player.status(),
                player.messages()
            );
            player.elapsed().is_some()
        });
        if started {
            break;
        }
        assert!(Instant::now() < deadline, "playback did not start");
        drive(&mut view);
    }
    click_transport(&mut view, "blue-stop");
    let teardown = view.update(|_, cx| {
        assert!(!player.read(cx).active());
        assert_eq!(player.read(cx).status(), "Stopped");
        player.read(cx).generation.clone()
    });
    drop(teardown.lock().unwrap());
    let replay = dir.path().join("replay.pcm");
    capture(&shell, &mut view, &replay);
    click_transport(&mut view, "blue-play");
    let deadline = Instant::now() + Duration::from_secs(15);
    while view.update(|_, cx| player.read(cx).active()) {
        assert!(Instant::now() < deadline, "replay timed out");
        drive(&mut view);
    }
    view.update(|_, cx| {
        assert_eq!(
            player.read(cx).status(),
            "Finished",
            "{}",
            player.read(cx).messages()
        )
    });
    let pcm = fs::read(replay).unwrap();
    assert_eq!(&pcm[..8], b"BLUEMAST");
    assert!(
        pcm[16..]
            .as_chunks::<8>()
            .0
            .iter()
            .any(|v| f64::from_le_bytes(*v).abs() > 0.01)
    );

    let output = dir.path().join("Authored.wav");
    view.dispatch_action(crate::RenderToDisk);
    view.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(output.clone()));
    view.run_until_parked();
    let deadline = Instant::now() + Duration::from_secs(15);
    while !output.is_file() {
        assert!(Instant::now() < deadline, "render timed out");
        drive(&mut view);
    }
    let (rate, samples) = crate::test_support::stereo_pcm16(&fs::read(&output).unwrap());
    assert_eq!(rate, 44_100);
    // The four-beat GenericScore scales the authored one-beat rest and
    // one-beat note to two seconds each at the default 60 BPM.
    // Allow the short render tail after the four-second score.
    assert!(
        (4 * rate as usize..=rate as usize * 405 / 100).contains(&samples.len()),
        "{} frames",
        samples.len()
    );
    assert!(
        samples[..rate as usize]
            .iter()
            .all(|sample| sample.unsigned_abs() <= 1)
    );
    let tone = &samples[rate as usize * 9 / 4..rate as usize * 5 / 2];
    assert!(tone.iter().any(|sample| sample.unsigned_abs() > 1000));
    let crossings = tone
        .windows(2)
        .filter(|pair| pair[0] <= 0 && pair[1] > 0)
        .count();
    assert!(
        crossings.abs_diff(131) <= 1,
        "wrong pitch: {crossings} crossings"
    );
}

#[gpui::test]
fn playable_sample_saves_from_the_focused_editor(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (project, mut view) = launch(cx);
    install_recents(cx, &dir.path().join("recents"));
    assert!(cx.read(|cx| recents::paths(cx).is_empty()));
    assert_eq!(
        view.window_title().unwrap(),
        "Blue - New Project - [UNSAVED PROJECT]"
    );
    assert_eq!(view.document_path(), None);
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(!p.java_enabled());
        assert!(p.diagnostics().is_empty(), "{:?}", p.diagnostics());
        assert!(p.csd().unwrap().contains("293.66"));
        assert_eq!(p.history().unwrap().document().score_targets().len(), 1);
    });
    edit(&mut view, &project, "i1 0 2 523.25");
    key(&mut view, "s");
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(dir.path().join("First study")));
    view.run_until_parked();
    let file = dir.path().join("First study.blue");
    assert_eq!(view.document_path().as_ref(), Some(&file));
    cx.read(|cx| assert_eq!(recents::paths(cx), std::slice::from_ref(&file)));
    assert_eq!(view.window_title().unwrap(), "Blue - First study.blue");
    let saved = fs::read_to_string(&file).unwrap();
    let check = |dirty: bool| {
        cx.read(|cx| {
            let p = project.read(cx);
            assert!(!p.pending(cx));
            let h = p.history().unwrap();
            assert_eq!(h.dirty(), dirty);
            assert_eq!(h.document().project().unwrap().save_xml() == saved, !dirty);
        })
    };
    check(false);
    view.dispatch_action(crate::UndoProject);
    check(true);
    view.dispatch_action(crate::RedoProject);
    check(false);
    assert!(
        ProjectEditor::load(file.clone())
            .csd()
            .unwrap()
            .contains("523.25")
    );
    let newer = dir.path().join("newer.blue");
    fs::write(&newer, START).unwrap();
    open(cx, Input::from(ProjectEditor::open(newer.clone(), true)));
    cx.read(|cx| assert_eq!(recents::paths(cx), [newer.clone(), file.clone()]));

    key(&mut view, "s");
    assert!(!cx.did_prompt_for_new_path());
    cx.read(|cx| assert_eq!(recents::paths(cx), [newer.clone(), file.clone()]));

    edit(&mut view, &project, "i1 0 3 330");
    key(&mut view, "s");
    assert!(!cx.did_prompt_for_new_path());
    assert!(fs::read_to_string(&file).unwrap().contains("i1 0 3 330"));
    cx.read(|cx| assert_eq!(recents::paths(cx), [file, newer]));
}

#[gpui::test]
fn competing_windows_preserve_conflicting_edits_for_save_as(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("shared.blue");
    let copy = dir.path().join("recovered.blue");
    fs::write(&file, START).unwrap();
    let (first_shell, mut first_view) =
        open(cx, Input::from(ProjectEditor::open(file.clone(), true)));
    // Simulate a competing writer from outside interactive Open.
    let (second_shell, mut second_view) =
        open(cx, Input::from(ProjectEditor::open(file.clone(), true)));
    let first = project(cx, &first_shell);
    let second = project(cx, &second_shell);

    edit(&mut first_view, &first, "i1 0 1 440");
    edit(&mut second_view, &second, "i1 0 1 660");
    first_view.dispatch_action(crate::SaveProject);
    first_view.run_until_parked();
    let saved = fs::read_to_string(&file).unwrap();
    assert!(saved.contains("i1 0 1 440"));
    second_view.dispatch_action(crate::SaveProject);
    second_view.run_until_parked();
    assert_eq!(fs::read_to_string(&file).unwrap(), saved);
    cx.read(|cx| {
        assert!(!first.read(cx).history().unwrap().dirty());
        let second = second.read(cx);
        assert!(second.history().unwrap().dirty());
        assert!(
            second
                .history()
                .unwrap()
                .document()
                .project()
                .unwrap()
                .save_xml()
                .contains("i1 0 1 660")
        );
    });

    let message = cx.pending_prompt().unwrap().1;
    assert!(message.contains("Project changed on disk"));
    assert!(message.contains("shared.blue"));
    assert!(message.contains("Save As"));
    cx.simulate_prompt_answer("OK");
    second_view.run_until_parked();
    second_view.dispatch_action(crate::SaveAsProject);
    second_view.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(copy.clone()));
    second_view.run_until_parked();
    assert_eq!(fs::read_to_string(&file).unwrap(), saved);
    assert!(fs::read_to_string(&copy).unwrap().contains("i1 0 1 660"));
    cx.read(|cx| {
        assert!(!second.read(cx).history().unwrap().dirty());
        assert_eq!(second.read(cx).path(), Some(copy.as_path()));
        assert_eq!(first.read(cx).path(), Some(file.as_path()));
    });
}

#[gpui::test]
fn missing_project_path_keeps_edits_for_save_as(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("missing.blue");
    let copy = dir.path().join("recovered.blue");
    fs::write(&file, START).unwrap();
    let (shell, mut view) = open(cx, Input::from(ProjectEditor::open(file.clone(), true)));
    let editor = project(cx, &shell);
    edit(&mut view, &editor, "i1 0 1 660");
    fs::remove_file(&file).unwrap();

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let message = cx.pending_prompt().unwrap().1;
    assert!(message.contains("missing.blue"));
    assert!(message.contains("Save As"));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    cx.read(|cx| {
        let editor = editor.read(cx);
        assert_eq!(editor.path(), Some(file.as_path()));
        let history = editor.history().unwrap();
        assert!(history.dirty());
        assert!(history.undo_label().is_some());
    });

    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    view.dispatch_action(crate::SaveAsProject);
    view.run_until_parked();
    cx.simulate_new_path_selection(|_| Some(copy.clone()));
    view.run_until_parked();
    assert!(!file.exists());
    assert!(fs::read_to_string(&copy).unwrap().contains("i1 0 1 660"));
    cx.read(|cx| {
        let editor = editor.read(cx);
        assert_eq!(editor.path(), Some(copy.as_path()));
        assert!(!editor.history().unwrap().dirty());
    });
}

#[gpui::test]
fn cancelled_duplicate_and_stale_pickers_preserve_the_draft(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (p, mut view) = launch(cx);
    edit(&mut view, &p, "i1 0 1 440");
    key(&mut view, "s");
    key(&mut view, "shift-s");
    key(&mut view, "w");
    assert!(!cx.has_pending_prompt());
    cx.simulate_new_path_selection(|_| None);
    view.run_until_parked();
    assert!(!cx.did_prompt_for_new_path());
    cx.read(|cx| assert!(p.read(cx).pending(cx)));
    key(&mut view, "shift-s");
    edit(&mut view, &p, "i1 0 1 330");
    cx.simulate_new_path_selection(|_| Some(dir.path().join("stale.blue")));
    view.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("changed"));
    cx.simulate_prompt_answer("OK");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    cx.read(|cx| {
        let p = p.read(cx);
        assert!(p.path().is_none());
        assert!(p.pending(cx));
        assert_eq!(
            p.draft.as_ref().unwrap().score.read(cx).value().as_ref(),
            "i1 0 1 330"
        );
        assert!(p.history().unwrap().undo_label().is_none());
    });
}

#[gpui::test]
fn save_as_retargets_only_on_success_and_revokes_previous_runtime(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    install_recents(cx, &dir.path().join("recents"));
    let file = dir.path().join("original.blue");
    fs::write(&file, START).unwrap();
    let input = Input::from(ProjectEditor::with_runtime(
        file.clone(),
        true,
        Some(dir.path().join("unused.jar")),
        None,
    ));
    let (shell, mut view) = open(cx, input);
    let p = project(cx, &shell);
    let newer = dir.path().join("newer.blue");
    fs::write(&newer, START).unwrap();
    open(cx, Input::from(ProjectEditor::open(newer.clone(), true)));
    cx.read(|cx| assert_eq!(recents::paths(cx), [newer.clone(), file.clone()]));
    edit(&mut view, &p, "i1 0 2 600");
    key(&mut view, "shift-s");
    cx.simulate_new_path_selection(|dir| {
        assert_eq!(
            dir,
            blue_host::conventional_path(&file.parent().unwrap().canonicalize().unwrap())
        );
        Some(file.clone())
    });
    view.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("already exists"));
    cx.simulate_prompt_answer("OK");
    assert_eq!(view.document_path(), Some(file.clone()));
    let token = view.update(|_, cx| {
        assert_eq!(recents::paths(cx), [newer.clone(), file.clone()]);
        assert!(p.read(cx).java_enabled());
        assert!(p.read(cx).history().unwrap().dirty());
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |s, _| s.watch_edits())
    });
    key(&mut view, "shift-s");
    let copy = dest.path().join("copy.BLUE");
    cx.simulate_new_path_selection(|_| Some(copy.clone()));
    view.run_until_parked();
    assert!(token.load(std::sync::atomic::Ordering::Acquire));
    assert_eq!(view.document_path(), Some(copy.clone()));
    assert_eq!(fs::read_to_string(&file).unwrap(), START);
    assert!(fs::read_to_string(&copy).unwrap().contains("i1 0 2 600"));
    cx.read(|cx| {
        assert_eq!(recents::paths(cx), [copy, newer, file]);
        let p = p.read(cx);
        assert!(!p.java_enabled());
        assert_eq!(p.directory(), Some(dest.path()));
        assert!(p.csd().unwrap().contains("600"));
        assert!(!p.history().unwrap().dirty());
    });
}

#[gpui::test]
fn new_and_open_keep_independent_projects_and_quit_guards_drafts(cx: &mut TestAppContext) {
    let dir = crate::test_support::project_dir();
    let file = dir.path().join("opened.blue");
    fs::write(&file, START).unwrap();
    let (p, mut view) = launch(cx);
    edit(&mut view, &p, "i1 0 2 440");
    key(&mut view, "o");
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    key(&mut view, "o");
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && options.multiple);
        Some(vec![file.clone()])
    });
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    answer(&mut view, "Open in New Window");
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    if cfg!(target_os = "macos") {
        assert!(view.debug_bounds("blue-file").is_none());
        let menus = cx.read(|cx| cx.get_menus().unwrap());
        let file = menus.iter().find(|menu| menu.name == "File").unwrap();
        let gpui::OwnedMenuItem::Action { name, action, .. } = &file.items[0] else {
            panic!("Expected New Project in the native File menu");
        };
        assert_eq!(name, "New Project");
        view.update(|window, cx| window.dispatch_action(action.boxed_clone(), cx));
    } else {
        let button = view.debug_bounds("blue-file").unwrap();
        view.simulate_click(button.center(), Modifiers::default());
        view.run_until_parked();
        view.simulate_keystrokes("down enter");
    }
    view.run_until_parked();
    let handles = cx.read(|cx| cx.windows());
    assert_eq!(handles.len(), 3);
    let mut opened = None;
    for handle in handles {
        let mut window = VisualTestContext::from_window(handle, cx);
        let shell = cx.read(|cx| {
            crate::window_content(handle.downcast::<Root>().unwrap().read(cx).unwrap(), cx)
                .downcast::<Workbench>()
                .ok()
                .unwrap()
        });
        let current = project(cx, &shell);
        cx.read(|cx| {
            let project = current.read(cx);
            assert!(!project.java_enabled());
            assert!(project.history().is_some());
            assert_eq!(project.pending(cx), current == p);
            if current != p && project.path().is_none() {
                assert_blank_project(project);
            }
        });
        if window.document_path().as_ref() == Some(&file) {
            opened = Some(window);
        }
    }
    view.update(|window, cx| window.blur(cx));
    view.run_until_parked();
    let original = view.update(|window, _| window.window_handle());
    let mut opened = opened.unwrap();
    key(&mut opened, "q");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    cx.read(|cx| {
        assert!(p.read(cx).pending(cx));
        // Unvisited windows survive cancellation, whatever the native order.
        assert!(cx.windows().contains(&original));
    });
}

#[gpui::test]
fn read_only_preview_and_invalid_file_choices_cannot_save(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("read.blue");
    fs::write(&file, START).unwrap();
    let (_, mut view) = open(cx, crate::open_input(Some(file.clone())).unwrap());
    key(&mut view, "s");
    key(&mut view, "shift-s");
    assert!(!cx.did_prompt_for_new_path());
    key(&mut view, "o");
    cx.simulate_path_prompt_response(|_| Some(vec![dir.path().join("other.csd")]));
    view.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains(".blue"));
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    assert_eq!(fs::read_to_string(file).unwrap(), START);
}

#[gpui::test]
fn save_stops_the_old_revision_before_replacing_the_file(cx: &mut TestAppContext) {
    use crate::project::Command;
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("old.blue");
    fs::write(&file, START).unwrap();
    let (shell, mut view) = open(cx, Input::from(ProjectEditor::open(file.clone(), true)));
    let p = project(cx, &shell);
    edit(&mut view, &p, "i1 0 1 660");
    let mut calls = 0;
    view.update(|window, cx| {
        p.update(cx, |p, cx| {
            assert!(p.command(
                Command::Save,
                |_| {
                    calls += 1;
                    assert_eq!(fs::read_to_string(&file).unwrap(), START);
                },
                window,
                cx
            ));
            assert!(!p.command(
                Command::SaveAs(&file),
                |_| panic!("unchanged failed save"),
                window,
                cx
            ));
        })
    });
    assert_eq!(calls, 1);
    assert!(fs::read_to_string(&file).unwrap().contains("i1 0 1 660"));
}

#[gpui::test]
fn invalid_draft_does_not_create_the_requested_file(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (p, mut view) = launch(cx);
    edit(&mut view, &p, "invalid\0character");
    key(&mut view, "s");
    cx.simulate_new_path_selection(|_| Some(dir.path().join("invalid.blue")));
    view.run_until_parked();
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    assert!(cx.pending_prompt().unwrap().1.contains("XML"));
    assert_eq!(view.document_path(), None);
    cx.read(|cx| {
        let p = p.read(cx);
        assert!(p.pending(cx));
        assert!(!p.history().unwrap().dirty());
    });
}

#[gpui::test]
fn save_and_close_work_after_focus_is_lost(cx: &mut TestAppContext) {
    let (_, mut view) = launch(cx);
    let hidden = view.update(|window, cx| {
        let hidden = cx.focus_handle();
        window.focus(&hidden, cx);
        hidden
    });
    view.run_until_parked();
    key(&mut view, "o");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    drop(hidden);
    view.update(|window, cx| window.blur(cx));
    view.run_until_parked();
    key(&mut view, "s");
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    view.run_until_parked();
    key(&mut view, "w");
    assert!(cx.read(|cx| cx.windows().is_empty()));
}

#[gpui::test]
fn quit_cannot_drop_another_windows_memory_only_source(cx: &mut TestAppContext) {
    init(cx);
    let (shell, mut view) = open(cx, crate::csd_demo());
    let (_, mut other) = open(cx, crate::open_input(None).unwrap());
    let editor = view.update(|window, cx| {
        let Playback::Editor(source, _) = &shell.read(cx).playback else {
            panic!()
        };
        let editor = source.read(cx).editor.clone();
        editor.update(cx, |s, cx| s.set_value("edited", window, cx));
        editor
    });
    key(&mut other, "q");
    assert!(cx.has_pending_prompt());
    view.update(|window, cx| {
        editor.update(cx, |s, cx| s.set_value("newer", window, cx));
    });
    cx.simulate_prompt_answer("Discard");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    key(&mut view, "w");
    cx.simulate_prompt_answer("Discard");
    view.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
}

#[gpui::test]
fn startup_modes_track_only_editable_projects_and_recent_open_disables_java(
    cx: &mut TestAppContext,
) {
    init(cx);
    let dir = crate::test_support::project_dir();
    let storage = dir.path().join("recents");
    install_recents(cx, &storage);
    let file = dir.path().join("trusted.blue");
    let bad = dir.path().join("unsupported.blue");
    let source = dir.path().join("standalone.csd");
    let jar = dir.path().join("unused.jar");
    fs::write(&file, START).unwrap();
    fs::write(&bad, "<not-blue/>").unwrap();
    fs::write(&source, crate::csound::STARTER).unwrap();

    let start = |flags: &[&str], path: &Path| {
        crate::startup_input(
            flags
                .iter()
                .map(std::ffi::OsString::from)
                .chain([path.as_os_str().to_owned()]),
        )
        .unwrap()
        .unwrap()
    };
    let (readonly, mut view) = open(cx, start(&[], &file));
    let p = project(cx, &readonly);
    cx.read(|cx| {
        let p = p.read(cx);
        assert!(p.history().is_none());
        assert!(!p.java_enabled());
        assert!(p.csd().is_some());
    });
    assert_eq!(view.document_path().as_deref(), Some(file.as_path()));
    let (source_shell, _) = open(cx, start(&[], &source));
    let (invalid_shell, _) = open(cx, start(&["--edit-project"], &bad));
    cx.read(|cx| {
        assert!(matches!(
            source_shell.read(cx).playback,
            Playback::Editor(..)
        ));
        let Playback::Project(invalid) = &invalid_shell.read(cx).playback else {
            panic!()
        };
        assert!(invalid.read(cx).history().is_none());
        assert!(recents::paths(cx).is_empty());
    });
    assert!(!storage.exists());

    let cli = |edit: bool| {
        let edit_flag = edit.then(|| std::ffi::OsString::from("--edit-project"));
        crate::startup_input(edit_flag.into_iter().chain([
            "--java-jar".into(),
            jar.as_os_str().to_owned(),
            file.as_os_str().to_owned(),
        ]))
        .unwrap()
        .unwrap()
    };
    let (trusted_readonly, _) = open(cx, cli(false));
    let readonly = project(cx, &trusted_readonly);
    cx.read(|cx| {
        assert!(readonly.read(cx).java_enabled());
        assert!(readonly.read(cx).history().is_none());
        assert!(recents::paths(cx).is_empty());
    });

    let (trusted, mut trusted_view) = open(cx, cli(true));
    let trusted_project = project(cx, &trusted);
    cx.read(|cx| {
        assert!(trusted_project.read(cx).java_enabled());
        assert!(trusted_project.read(cx).history().is_some());
        assert_eq!(recents::paths(cx), std::slice::from_ref(&file));
    });

    let mut welcome = open_welcome(cx);
    let bounds = welcome.debug_bounds("welcome-recent-0").unwrap();
    welcome.simulate_click(bounds.center(), Modifiers::default());
    welcome.run_until_parked();
    answer(&mut welcome, "Switch to Project");
    assert_eq!(workbench(&mut trusted_view), trusted);
    assert_eq!(
        cx.read(|cx| cx.active_window()),
        Some(cx.read(|cx| trusted.read(cx).main_window))
    );
    assert!(welcome.debug_bounds("welcome-open").is_some());
    welcome.update(|window, _| window.activate_window());
    let other = dir.path().join("untrusted.blue");
    fs::write(&other, START).unwrap();
    cx.update(|cx| recents::record(&other, cx));
    welcome.run_until_parked();
    let bounds = welcome.debug_bounds("welcome-recent-0").unwrap();
    welcome.simulate_click(bounds.center(), Modifiers::default());
    welcome.run_until_parked();
    let reopened = workbench(&mut welcome);
    let reopened_project = project(cx, &reopened);
    assert_ne!(reopened_project, trusted_project);
    cx.read(|cx| {
        assert!(trusted_project.read(cx).java_enabled());
        assert!(!reopened_project.read(cx).java_enabled());
        assert!(reopened_project.read(cx).history().is_some());
        assert!(!reopened.read(cx).player.read(cx).active());
        assert_eq!(recents::paths(cx), [other, file]);
    });
}

#[gpui::test]
fn quit_from_welcome_stops_at_cancelled_project(cx: &mut TestAppContext) {
    let (p, mut editor) = launch(cx);
    edit(&mut editor, &p, "i1 0 2 523.25");
    let mut welcome = open_welcome(cx);
    key(&mut welcome, "q");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    editor.run_until_parked();
    cx.read(|cx| {
        assert_eq!(cx.windows().len(), 2);
        assert!(p.read(cx).pending(cx));
    });
    assert_eq!(
        editor.window_title().unwrap(),
        "Blue - New Project - [UNSAVED PROJECT]"
    );
}

#[gpui::test]
fn continued_typing_keeps_other_panels_quiet_but_invalidates_prompt_replies(
    cx: &mut TestAppContext,
) {
    use std::{cell::Cell, rc::Rc};
    let (p, mut view) = launch(cx);
    let notifications = Rc::new(Cell::new(0));
    let count = notifications.clone();
    let _subscription = cx.update(|cx| cx.observe(&p, move |_, _| count.set(count.get() + 1)));
    // set_value is programmatic. Deliver the same Change event as user input.
    let change = |view: &mut VisualTestContext, text: &'static str| {
        view.update(|window, cx| {
            let score = p.read(cx).draft.as_ref().unwrap().score.clone();
            score.update(cx, |buffer, cx| {
                buffer.set_value(text, window, cx);
                cx.emit(gpui::component::input::InputEvent::Change);
            });
        });
        view.run_until_parked();
    };
    change(&mut view, "i1 0 1 440");
    assert!(cx.read(|cx| p.read(cx).pending(cx)));
    assert_eq!(notifications.get(), 1);
    let prompt = cx.update(|cx| p.update(cx, |editor, cx| editor.begin_prompt(cx).unwrap()));
    view.run_until_parked();
    let before = notifications.get();
    change(&mut view, "i1 0 1 550");
    change(&mut view, "i1 0 1 440");
    assert_eq!(notifications.get(), before);
    assert!(!cx.update(|cx| p.update(cx, |editor, cx| editor.finish_prompt(prompt, cx))));
}

#[gpui::test]
fn actual_window_removal_stops_a_retained_player(cx: &mut TestAppContext) {
    init(cx);
    let (workbench, mut view) = open(cx, Input::from(ProjectEditor::untitled()));
    let (other, mut other_view) = open(cx, Input::from(ProjectEditor::untitled()));
    let prepare = |shell: &Entity<Workbench>, cx: &mut gpui::App| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.prepare())
    };
    let first = cx.update(|cx| prepare(&workbench, cx));
    let second = cx.update(|cx| prepare(&other, cx));
    view.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert!(first.load(std::sync::atomic::Ordering::Acquire));
    assert!(!second.load(std::sync::atomic::Ordering::Acquire));
    cx.update(|cx| {
        workbench.update(cx, |w, cx| {
            assert!(w.retired);
            w.retire_project(cx.entity_id(), cx);
        })
    });
    other_view.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert!(second.load(std::sync::atomic::Ordering::Acquire));
}

#[gpui::test]
fn imported_csd_is_untitled_dirty_and_saved_without_touching_its_source(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.csd");
    let csd = "<CsoundSynthesizer>\n<CsInstruments>\nsr = 48000\nksmps = 64\nnchnls = 2\ninstr 1\naOsc oscili 0.1, 440\nout aOsc, aOsc\nendin\n</CsInstruments>\n<CsScore>\ni1 0 1\n</CsScore>\n</CsoundSynthesizer>";
    fs::write(&source, csd).unwrap();
    let destination = dir.path().join("converted.blue");
    init(cx);
    let mut view = open_welcome(cx);
    view.update(|window, cx| window.dispatch_action(Box::new(crate::ImportCsd), cx));
    view.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![source.clone()]));
    view.run_until_parked();
    cx.simulate_prompt_answer("Single SoundObject");
    view.run_until_parked();
    let p = project(cx, &workbench(&mut view));
    cx.read(|cx| {
        let editor = p.read(cx);
        assert_eq!(editor.path(), None);
        assert_eq!(
            editor.directory(),
            Some(dir.path().canonicalize().unwrap().as_path())
        );
        let history = editor.history().unwrap();
        assert!(history.dirty());
        assert!(history.undo_label().is_none());
        assert_eq!(history.document().score_targets().len(), 1);
        assert!(editor.csd().unwrap().contains("sr=48000"));
    });
    key(&mut view, "w");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    key(&mut view, "s");
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(destination.clone()));
    view.run_until_parked();
    assert!(!cx.read(|cx| p.read(cx).history().unwrap().dirty()));
    let reopened = ProjectEditor::open(destination, true);
    assert_eq!(
        reopened.history().unwrap().document().score_targets().len(),
        1
    );
    assert_eq!(fs::read_to_string(source).unwrap(), csd);
}

#[gpui::test]
fn cancelling_paired_import_keeps_the_original_window_and_draft(cx: &mut TestAppContext) {
    let (project, mut view) = launch(cx);
    let dir = tempfile::tempdir().unwrap();
    let orc = dir.path().join("source.orc");
    fs::write(&orc, "instr 1\nendin\n").unwrap();
    edit(&mut view, &project, "i1 0 1");
    view.update(|window, cx| window.dispatch_action(Box::new(crate::ImportOrcSco), cx));
    view.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![orc.clone()]));
    view.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn open_example_copies_to_user_library_edits_saves_reopens_and_reverts(cx: &mut TestAppContext) {
    let dir = crate::test_support::project_dir();
    let recents_path = dir.path().join("recents");
    let library = dir.path().join("user/examples");
    let record = dir.path().join("user/examples-record.json");
    let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");

    init(cx);
    install_recents(cx, &recents_path);
    cx.update(|cx| {
        super::files::set_example_library_override(
            super::files::ExampleLibraryOverride {
                bundled: Some(bundled.clone()),
                library: library.clone(),
                record: record.clone(),
            },
            cx,
        );
    });

    let (_, mut view) = open(cx, crate::parse_input(std::iter::empty()).unwrap());
    view.dispatch_action(crate::OpenExample);
    view.run_until_parked();

    // First use copies without prompting and opens the file selector in the user library.
    assert!(!cx.has_pending_prompt());
    assert!(cx.did_prompt_for_paths());
    assert!(library.join("THIRD_PARTY_NOTICES.md").is_file());
    assert!(
        library
            .join("pieces/brianWong/syzygr/syzygyr.blue")
            .is_file()
    );
    assert!(record.is_file());

    let canonical_library = blue_host::conventional_path(&library.canonicalize().unwrap());
    cx.update(|cx| {
        let recorded = crate::file_dialog::recorded_dialogs(cx);
        let dialog = recorded.last().expect("expected EXAMPLE_OPEN dialog");
        assert_eq!(dialog.category, crate::file_dialog::Category::Example);
        assert_eq!(dialog.kind, crate::file_dialog::Kind::OpenFile);
        assert_eq!(dialog.title, "Open Example Project");
        assert_eq!(dialog.starting_folder.as_ref(), Some(&canonical_library));
    });

    // Pick an example with an audio file beside it (pieces/brianWong/syzygr/syzygyr.blue).
    let chosen_blue = library.join("pieces/brianWong/syzygr/syzygyr.blue");
    let audio_beside = chosen_blue.parent().unwrap().join("bd.wav");
    assert!(audio_beside.is_file());
    cx.simulate_path_prompt_response(|_| Some(vec![chosen_blue.clone()]));
    view.run_until_parked();
    answer(&mut view, "Open in New Window");

    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    let handles = cx.read(|cx| cx.windows());
    let mut example_view = VisualTestContext::from_window(handles[1], cx);
    let example_shell = workbench(&mut example_view);
    let example_project = project(cx, &example_shell);
    assert_eq!(example_view.document_path().as_ref(), Some(&chosen_blue));
    cx.read(|cx| {
        let editor = example_project.read(cx);
        assert_eq!(editor.directory(), chosen_blue.parent());
        assert_eq!(recents::paths(cx), std::slice::from_ref(&chosen_blue));
        assert!(editor.directory().unwrap().join("bd.wav").is_file());
        assert!(editor.csd().unwrap().contains("bd.wav"));
    });

    // Verify the opened example copied its companion audio file intact.
    let orig_syzygyr = fs::read(bundled.join("pieces/brianWong/syzygr/syzygyr.blue")).unwrap();
    assert_eq!(fs::read(&chosen_blue).unwrap(), orig_syzygyr);
    assert_eq!(
        fs::read(&audio_beside).unwrap(),
        fs::read(bundled.join("pieces/brianWong/syzygr/bd.wav")).unwrap()
    );

    // Edit -> Save -> reopen -> Revert directly on syzygyr.blue opened via OpenExample.
    example_view.update(|window, cx| {
        example_project.update(cx, |p, cx| {
            let doc = p.document().expect("expected loaded syzygyr document");
            let new_title = format!("{} Edited", doc.project().unwrap().view().title);
            let patch = doc.patch(
                None,
                blue_data::project::ProjectEdit {
                    title: Some(new_title),
                    score_text: None,
                    instrument: None,
                },
            );
            assert!(p.command(
                crate::project::Command::from(blue_data::project::ProjectOperation::Text(patch)),
                |_| {},
                window,
                cx
            ));
        });
    });
    example_view.run_until_parked();
    key(&mut example_view, "s");
    assert!(!cx.did_prompt_for_new_path());
    assert!(fs::read_to_string(&chosen_blue).unwrap().contains("Edited"));
    assert_eq!(
        fs::read(bundled.join("pieces/brianWong/syzygr/syzygyr.blue")).unwrap(),
        orig_syzygyr
    );

    // Reopen cleanly from the user copy.
    let reopened = ProjectEditor::open(chosen_blue.clone(), true);
    assert!(
        reopened
            .document()
            .unwrap()
            .project()
            .unwrap()
            .view()
            .title
            .contains("Edited")
    );
    assert_eq!(reopened.directory(), chosen_blue.parent());
    assert!(reopened.csd().unwrap().contains("bd.wav"));

    // Dirty again and Revert reloads from the user copy.
    example_view.update(|window, cx| {
        example_project.update(cx, |p, cx| {
            let doc = p.document().unwrap();
            let patch = doc.patch(
                None,
                blue_data::project::ProjectEdit {
                    title: Some("Unsaved Change".into()),
                    score_text: None,
                    instrument: None,
                },
            );
            assert!(p.command(
                crate::project::Command::from(blue_data::project::ProjectOperation::Text(patch)),
                |_| {},
                window,
                cx
            ));
        });
    });
    example_view.run_until_parked();
    example_view.dispatch_action(crate::RevertProject);
    example_view.run_until_parked();
    crate::prompt::answer_revert(&mut example_view, true);
    let reverted = project(cx, &workbench(&mut example_view));
    cx.read(|cx| {
        let editor = reverted.read(cx);
        let title = editor
            .document()
            .unwrap()
            .project()
            .unwrap()
            .view()
            .title
            .to_owned();
        assert!(title.contains("Edited"), "{title}");
        assert!(!title.contains("Unsaved"));
        assert_eq!(editor.directory(), chosen_blue.parent());
    });
    assert_eq!(
        fs::read(bundled.join("pieces/brianWong/syzygr/syzygyr.blue")).unwrap(),
        orig_syzygyr
    );

    // Selecting a .blue file outside the library opens it as a normal project.
    let outside = dir.path().join("outside.blue");
    fs::write(&outside, START).unwrap();
    example_view.dispatch_action(crate::OpenExample);
    example_view.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![outside.clone()]));
    example_view.run_until_parked();
    answer(&mut example_view, "Open in New Window");
    cx.read(|cx| assert_eq!(recents::paths(cx).first(), Some(&outside)));

    // Cancelling the file selector changes nothing.
    let count_before = cx.read(|cx| cx.windows().len());
    example_view.dispatch_action(crate::OpenExample);
    example_view.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    example_view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), count_before);
}

#[gpui::test]
fn open_example_location_error_resets_picking_and_alerts(cx: &mut TestAppContext) {
    init(cx);
    cx.update(|cx| {
        super::files::set_example_library_error("Missing configuration directory.", cx);
    });

    let (shell, mut view) = open(cx, crate::parse_input(std::iter::empty()).unwrap());
    view.dispatch_action(crate::OpenExample);
    view.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).picking));
    let (_, message) = cx
        .pending_prompt()
        .expect("expected alert for location error");
    assert!(
        message.contains("Missing configuration directory."),
        "{message}"
    );
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();

    let mut welcome_view = open_welcome(cx);
    let welcome = welcome_view.update(|window, cx| {
        let root = window.root::<Root>().flatten().unwrap();
        crate::window_content(root.read(cx), cx)
            .downcast::<Welcome>()
            .ok()
            .unwrap()
    });
    welcome_view.dispatch_action(crate::OpenExample);
    welcome_view.run_until_parked();
    assert!(!cx.read(|cx| welcome.read(cx).picking));
    let (_, message) = cx
        .pending_prompt()
        .expect("expected alert for Welcome location error");
    assert!(
        message.contains("Missing configuration directory."),
        "{message}"
    );
}

#[gpui::test]
fn import_csd_save_as_different_folder_prompts_cancel_and_save(cx: &mut TestAppContext) {
    let source_dir = tempfile::tempdir().unwrap();
    let other_dir = tempfile::tempdir().unwrap();
    let source = source_dir.path().join("source.csd");
    let csd = "<CsoundSynthesizer>\n<CsInstruments>\nsr = 48000\nksmps = 64\nnchnls = 2\ninstr 1\naOsc oscili 0.1, 440\nout aOsc, aOsc\nendin\n</CsInstruments>\n<CsScore>\ni1 0 1\n</CsScore>\n</CsoundSynthesizer>";
    fs::write(&source, csd).unwrap();
    let moved = other_dir.path().join("moved.blue");
    let source_canon = source_dir.path().canonicalize().unwrap();

    init(cx);
    let mut view = open_welcome(cx);
    view.update(|window, cx| window.dispatch_action(Box::new(crate::ImportCsd), cx));
    view.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![source.clone()]));
    view.run_until_parked();
    cx.simulate_prompt_answer("Single SoundObject");
    view.run_until_parked();

    let p = project(cx, &workbench(&mut view));
    cx.read(|cx| {
        assert_eq!(p.read(cx).directory(), Some(source_canon.as_path()));
    });

    // Save As to a different folder -> Cancel leaves the project untitled at the source folder.
    view.dispatch_action(crate::SaveAsProject);
    view.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(moved.clone()));
    view.run_until_parked();
    assert_eq!(
        cx.pending_prompt().expect("expected folder warning").0,
        "Save in a different folder?"
    );
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert!(!moved.exists());
    cx.read(|cx| {
        let editor = p.read(cx);
        assert_eq!(editor.path(), None);
        assert_eq!(editor.directory(), Some(source_canon.as_path()));
        assert!(editor.history().unwrap().dirty());
    });

    // Save As to a different folder -> Save writes the file and retargets directory.
    view.dispatch_action(crate::SaveAsProject);
    view.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(moved.clone()));
    view.run_until_parked();
    assert_eq!(
        cx.pending_prompt().expect("expected folder warning").0,
        "Save in a different folder?"
    );
    cx.simulate_prompt_answer("Save");
    view.run_until_parked();
    assert!(moved.is_file());
    cx.read(|cx| {
        let editor = p.read(cx);
        assert_eq!(editor.path(), Some(moved.as_path()));
        assert_eq!(editor.directory(), Some(other_dir.path()));
        assert!(!editor.history().unwrap().dirty());
    });
    assert_eq!(fs::read_to_string(&source).unwrap(), csd);
}

#[gpui::test]
fn open_example_update_prompt_update_keep_current_and_cancel(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let library = dir.path().join("user/examples");
    let record = dir.path().join("user/examples-record.json");
    let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");

    init(cx);
    cx.update(|cx| {
        super::files::set_example_library_override(
            super::files::ExampleLibraryOverride {
                bundled: Some(bundled.clone()),
                library: library.clone(),
                record: record.clone(),
            },
            cx,
        );
    });

    // Seed library via first OpenExample (cancel file selector).
    let (shell, mut view) = open(cx, crate::parse_input(std::iter::empty()).unwrap());
    view.dispatch_action(crate::OpenExample);
    view.run_until_parked();
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();

    // Simulate an older version on disk where mixer.blue was untouched (old hash).
    let mixer_path = library.join("features/mixer.blue");
    fs::write(&mixer_path, "old-mixer").unwrap();
    let mut rec: serde_json::Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    rec["bundle_hash"] = serde_json::json!("older-bundle-hash");
    rec["files"]["features/mixer.blue"] = serde_json::json!(blue_host::sha256_hex(b"old-mixer"));
    fs::write(&record, serde_json::to_vec_pretty(&rec).unwrap()).unwrap();

    // Cancel leaves record and disk untouched and opens no selector.
    view.dispatch_action(crate::OpenExample);
    view.run_until_parked();
    assert!(cx.pending_prompt().unwrap().0.contains("Example Updates"));
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert!(!cx.did_prompt_for_paths());
    assert_eq!(fs::read_to_string(&mixer_path).unwrap(), "old-mixer");
    assert!(!cx.read(|cx| shell.read(cx).picking));

    // Keep Current remembers the decline and opens the file selector.
    view.dispatch_action(crate::OpenExample);
    view.run_until_parked();
    cx.simulate_prompt_answer("Keep Current");
    view.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert_eq!(fs::read_to_string(&mixer_path).unwrap(), "old-mixer");

    // Next use skips the prompt because the bundle was declined.
    view.dispatch_action(crate::OpenExample);
    view.run_until_parked();
    assert!(!cx.has_pending_prompt());
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();

    // Clear the decline so the prompt appears again, then choose Update Examples.
    let mut rec: serde_json::Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    rec.as_object_mut().unwrap().remove("declined_bundle_hash");
    fs::write(&record, serde_json::to_vec_pretty(&rec).unwrap()).unwrap();

    view.dispatch_action(crate::OpenExample);
    view.run_until_parked();
    cx.simulate_prompt_answer("Update Examples");
    view.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert_eq!(
        fs::read(&mixer_path).unwrap(),
        fs::read(bundled.join("features/mixer.blue")).unwrap()
    );
}

fn detach_score_editor(
    cx: &mut TestAppContext,
    shell: &Entity<Workbench>,
    main: &mut VisualTestContext,
) -> VisualTestContext {
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    let id: gpui::component::dock::PanelId = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(super::registry::PanelKey::ScoreEditor, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|w, cx| shell.update(cx, |s, cx| s.float_panels(id, false, w, cx)));
    main.run_until_parked();
    let handle = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    VisualTestContext::from_window(handle, cx)
}

#[gpui::test]
fn save_recovery_after_quit_with_a_detached_draft_and_a_competing_window(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("shared.blue");
    let copy = dir.path().join("recovered.blue");
    fs::write(&file, START).unwrap();
    let (shell, mut main) = open(cx, Input::from(ProjectEditor::open(file.clone(), true)));
    let (other, mut second) = open(cx, Input::from(ProjectEditor::open(file.clone(), true)));
    let local = project(cx, &shell);
    let peer = project(cx, &other);
    let mut child = detach_score_editor(cx, &shell, &mut main);
    edit(&mut child, &local, "i1 0 1 660");
    edit(&mut second, &peer, "i1 0 1 440");

    cx.update(Workbench::quit);
    cx.run_until_parked();
    // Another close and repeated Quit cannot open a competing decision.
    main.dispatch_action(crate::CloseWindow);
    second.dispatch_action(crate::CloseWindow);
    cx.update(Workbench::quit);
    cx.run_until_parked();
    assert_eq!(
        cx.pending_prompt().unwrap().0,
        "Save changes before proceeding?"
    );
    assert_ne!(
        cx.read(|cx| local.read(cx).prompt_active()),
        cx.read(|cx| peer.read(cx).prompt_active())
    );
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt());
    assert_eq!(fs::read_to_string(&file).unwrap(), START);
    cx.read(|cx| {
        assert_eq!(cx.windows().len(), 3);
        for editor in [&local, &peer] {
            assert!(editor.read(cx).pending(cx));
            assert!(!editor.read(cx).history().unwrap().dirty());
        }
    });
    second.dispatch_action(crate::SaveProject);
    second.run_until_parked();
    let saved = fs::read_to_string(&file).unwrap();
    assert!(saved.contains("i1 0 1 440"));
    child.dispatch_action(crate::SaveProject);
    child.run_until_parked();
    assert!(
        cx.pending_prompt()
            .unwrap()
            .1
            .contains("Project changed on disk")
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), saved);
    let committed = cx.read(|cx| {
        let p = local.read(cx);
        assert!(!p.pending(cx));
        assert!(p.history().unwrap().dirty());
        assert!(!peer.read(cx).history().unwrap().dirty());
        p.history().unwrap().state()
    });
    cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
    main.dispatch_action(crate::SaveAsProject);
    main.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(copy.clone()));
    main.run_until_parked();
    assert_eq!(fs::read_to_string(&file).unwrap(), saved);
    assert!(fs::read_to_string(&copy).unwrap().contains("i1 0 1 660"));
    cx.read(|cx| {
        assert_eq!(cx.windows().len(), 3);
        assert_eq!(peer.read(cx).path(), Some(file.as_path()));
        let p = local.read(cx);
        assert_eq!(p.path(), Some(copy.as_path()));
        assert_eq!(p.history().unwrap().state(), committed);
        assert!(!p.history().unwrap().dirty());
    });
}

#[gpui::test]
fn save_recovery_ignores_a_late_picker_reply_after_owner_removal(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("owner.blue");
    let second = dir.path().join("survivor.blue");
    let late = dir.path().join("late.blue");
    fs::write(&first, START).unwrap();
    fs::write(&second, START).unwrap();
    let (shell, mut main) = open(cx, Input::from(ProjectEditor::open(first.clone(), true)));
    let (other, mut view) = open(cx, Input::from(ProjectEditor::open(second.clone(), true)));
    let owner = project(cx, &shell);
    let survivor = project(cx, &other);
    edit(&mut view, &survivor, "i1 0 1 440");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let disk = fs::read_to_string(&second).unwrap();
    assert!(disk.contains("i1 0 1 440"));
    let saved = cx.read(|cx| survivor.read(cx).history().unwrap().state());
    edit(&mut view, &survivor, "i1 0 1 330");
    edit(&mut main, &owner, "i1 0 1 660");
    main.dispatch_action(crate::SaveAsProject);
    main.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    // Force removal while retaining both entities. The window token must
    // prevent publication even if the weak entity can still upgrade.
    main.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    cx.simulate_new_path_selection(|_| Some(late.clone()));
    cx.run_until_parked();
    assert!(!late.exists());
    assert_eq!(fs::read_to_string(&first).unwrap(), START);
    assert_eq!(fs::read_to_string(&second).unwrap(), disk);
    cx.read(|cx| {
        assert!(!shell.read(cx).picking);
        assert!(!owner.read(cx).prompt_active());
        assert_eq!(owner.read(cx).path(), Some(first.as_path()));
        let p = survivor.read(cx);
        assert_eq!(p.path(), Some(second.as_path()));
        assert_eq!(p.history().unwrap().state(), saved);
        assert!(!p.history().unwrap().dirty());
        assert!(p.pending(cx));
        assert_eq!(
            p.draft.as_ref().unwrap().score.read(cx).value().as_ref(),
            "i1 0 1 330"
        );
    });
}

fn wait_for_recovery(cx: &mut TestAppContext, view: &mut VisualTestContext) {
    view.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(4));
    view.run_until_parked();
}

#[gpui::test]
fn recovery_retains_unsaved_score_on_failed_save_and_close_veto(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Recovery");
    cx.update(|cx| crate::recovery::install_test(root.clone(), cx));
    let path = dir.path().join("song.blue");
    let backup = dir.path().join("song.blue~");
    fs::write(&path, START).unwrap();
    let (shell, mut view) = open(cx, Input::from(ProjectEditor::open(path.clone(), true)));
    let editor = project(cx, &shell);
    edit(&mut view, &editor, "i1 0 1 734");
    view.dispatch_action(crate::ApplyProject);
    wait_for_recovery(cx, &mut view);
    let xml = cx.read(|cx| editor.read(cx).recovery.verified_sibling_xml(&backup));
    assert!(xml.contains("i1 0 1 734"));
    assert_eq!(fs::read_to_string(&path).unwrap(), START);
    let count = || {
        fs::read_dir(&root)
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|e| e == "snapshot")
            })
            .count()
    };
    assert_eq!(count(), 1);
    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert_eq!(count(), 1);
    fs::write(&path, "other writer").unwrap();
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    if cx.has_pending_prompt() {
        cx.simulate_prompt_answer("OK");
        view.run_until_parked();
    }
    assert_eq!(count(), 1);
    assert!(backup.is_file());
    assert_eq!(fs::read_to_string(&path).unwrap(), "other writer");
    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    cx.simulate_prompt_answer("Don't Save");
    view.run_until_parked();
    assert_eq!(count(), 0);
    assert!(!backup.exists());
    assert_eq!(fs::read_to_string(&path).unwrap(), "other writer");
}

#[gpui::test]
fn recovery_offers_newer_java_backup_when_the_original_is_broken(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| crate::recovery::install_test(dir.path().join("Recovery"), cx));
    let path = dir.path().join("song.blue");
    let backup = dir.path().join("song.blue~");
    fs::write(&path, "broken").unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000))
        .unwrap();
    fs::write(&backup, START).unwrap();
    let mut view = open_welcome(cx);
    view.dispatch_action(crate::OpenProject);
    view.run_until_parked();
    view.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    view.run_until_parked();
    assert!(view.pending_prompt().unwrap().1.contains(".blue~"));
    view.simulate_prompt_answer("Recover");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    assert_eq!(fs::read_to_string(&path).unwrap(), "broken");
    assert_eq!(fs::read_to_string(&backup).unwrap(), START);
}

#[gpui::test]
fn recovery_undo_to_clean_and_save_do_not_leave_a_restart_offer(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Recovery");
    cx.update(|cx| crate::recovery::install_test(root.clone(), cx));
    let path = dir.path().join("saved.blue");
    let backup = dir.path().join("saved.blue~");
    fs::write(&path, START).unwrap();
    let (shell, mut view) = open(cx, Input::from(ProjectEditor::open(path.clone(), true)));
    let p = project(cx, &shell);
    edit(&mut view, &p, "i1 0 1 550");
    view.dispatch_action(crate::ApplyProject);
    wait_for_recovery(cx, &mut view);
    assert!(backup.exists());
    view.dispatch_action(crate::UndoProject);
    wait_for_recovery(cx, &mut view);
    assert!(!backup.exists());
    assert_eq!(fs::read_to_string(&path).unwrap(), START);
    view.dispatch_action(crate::RedoProject);
    wait_for_recovery(cx, &mut view);
    assert!(backup.exists());
    view.dispatch_action(crate::SaveProject);
    wait_for_recovery(cx, &mut view);
    assert!(!cx.has_pending_prompt(), "{:?}", cx.pending_prompt());
    assert!(!cx.read(|cx| p.read(cx).history().unwrap().dirty()));
    assert!(fs::read_to_string(&path).unwrap().contains("i1 0 1 550"));
    assert!(!backup.exists());
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

#[gpui::test]
fn replacing_a_document_retires_the_old_owner_before_window_close(cx: &mut TestAppContext) {
    init(cx);
    let (old, mut view) = open(cx, Input::from(ProjectEditor::untitled()));
    let pending = cx.update(|cx| old.read(cx).player.clone().update(cx, |p, _| p.prepare()));
    view.update(|window, cx| crate::replace_project(ProjectEditor::untitled(), window, cx));
    view.run_until_parked();
    assert!(pending.load(std::sync::atomic::Ordering::Acquire));
    assert!(cx.read(|cx| old.read(cx).retired));
    view.update(|window, cx| {
        assert_ne!(crate::window_content_id(window, cx), Some(old.entity_id()))
    });
}

#[gpui::test]
fn close_project_saves_last_owner_and_reuses_welcome(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("saved.blue");
    let (p, mut view) = launch(cx);
    let old = workbench(&mut view);
    edit(&mut view, &p, "i1 0 1 660");
    for selection in [None, Some(path.clone())] {
        view.dispatch_action(crate::CloseProject);
        view.run_until_parked();
        cx.simulate_prompt_answer("Save");
        view.run_until_parked();
        assert!(cx.did_prompt_for_new_path());
        let cancelled = selection.is_none();
        cx.simulate_new_path_selection(|_| selection);
        view.run_until_parked();
        assert_eq!(cx.read(|cx| cx.windows().len()), 1);
        if cancelled {
            assert!(cx.read(|cx| p.read(cx).pending(cx)));
            assert_eq!(old, workbench(&mut view));
        }
    }
    assert!(fs::read_to_string(path).unwrap().contains("i1 0 1 660"));
    assert_eq!(view.document_path(), None);
    assert!(view.debug_bounds("welcome").is_some());
    assert!(cx.read(|cx| old.read(cx).retired));
    view.dispatch_action(crate::NewProject);
    view.run_until_parked();
    assert_ne!(workbench(&mut view), old);
    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
}

#[gpui::test]
fn quit_saves_one_owner_at_a_time_and_stops_on_conflict(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shared.blue");
    fs::write(&path, START).unwrap();
    let mut owners = Vec::new();
    for text in ["i1 0 1 660", "i1 0 1 770", "i1 0 1 880"] {
        let (shell, mut view) = open(cx, Input::from(ProjectEditor::open(path.clone(), true)));
        let editor = project(cx, &shell);
        edit(&mut view, &editor, text);
        owners.push((editor, text));
    }
    cx.update(Workbench::quit);
    cx.run_until_parked();
    let mut disk = String::new();
    for remaining in [3, 2] {
        assert_eq!(cx.read(|cx| cx.windows().len()), remaining);
        let prompted = cx.read(|cx| {
            owners
                .iter()
                .filter(|(e, _)| e.read(cx).prompt_active())
                .collect::<Vec<_>>()
        });
        assert_eq!(prompted.len(), 1);
        cx.simulate_prompt_answer("Save");
        cx.run_until_parked();
        if remaining == 3 {
            disk = fs::read_to_string(&path).unwrap();
            assert!(disk.contains(prompted[0].1));
        } else {
            assert!(cx.pending_prompt().unwrap().1.contains("changed on disk"));
            assert!(cx.read(|cx| prompted[0].0.read(cx).history().unwrap().dirty()));
        }
    }
    cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), disk);
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    assert!(!cx.has_pending_prompt());
    cx.update(Workbench::quit);
    cx.run_until_parked();
    for remaining in [1, 0] {
        cx.simulate_prompt_answer("Don't Save");
        cx.run_until_parked();
        assert_eq!(cx.read(|cx| cx.windows().len()), remaining);
    }
}

#[gpui::test]
fn quit_recovered_save_as_rejects_late_draft_and_invalid_input(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("copy.blue");
    let session = crate::project::ProjectSession::recovered(START.to_owned()).unwrap();
    let (shell, mut view) = open(cx, Input::from(ProjectEditor::new(session)));
    let editor = project(cx, &shell);
    for expected in ["changed", "XML", ""] {
        cx.update(Workbench::quit);
        cx.run_until_parked();
        cx.simulate_prompt_answer("Save");
        cx.run_until_parked();
        assert!(cx.did_prompt_for_new_path());
        if expected == "changed" {
            edit(&mut view, &editor, "invalid\0character");
        }
        cx.simulate_new_path_selection(|_| Some(path.clone()));
        cx.run_until_parked();
        if !expected.is_empty() {
            assert!(!path.exists());
            assert!(cx.pending_prompt().unwrap().1.contains(expected));
            cx.simulate_prompt_answer("OK");
            cx.run_until_parked();
            assert!(cx.read(|cx| editor.read(cx).pending(cx)));
            if expected == "XML" {
                edit(&mut view, &editor, "i1 0 1 770");
            }
        }
    }
    assert!(cx.read(|cx| cx.windows().is_empty()));
    assert!(fs::read_to_string(path).unwrap().contains("i1 0 1 770"));
}

#[gpui::test]
fn stale_clean_close_cannot_remove_an_edited_replacement(cx: &mut TestAppContext) {
    let (_, mut view) = launch(cx);
    let old = workbench(&mut view);
    view.update(|window, cx| crate::replace_project(ProjectEditor::untitled(), window, cx));
    view.run_until_parked();
    let current = workbench(&mut view);
    let editor = project(cx, &current);
    edit(&mut view, &editor, "i1 0 1 770");
    view.update(|window, cx| {
        crate::close_document_window(old.clone().into(), window, cx);
        old.update(cx, |shell, cx| shell.close(window, cx));
    });
    view.run_until_parked();
    assert_eq!(workbench(&mut view), current);
    assert!(cx.read(|cx| editor.read(cx).pending(cx)));
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn close_and_quit_leave_an_existing_in_window_prompt_alone(cx: &mut TestAppContext) {
    let (editor, mut view) = launch(cx);
    edit(&mut view, &editor, "i1 0 1 770");
    let shell = workbench(&mut view);
    let _answer = view.update(|window, cx| {
        cx.set_prompt_builder(gpui::fallback_prompt_renderer);
        let answer = window.prompt(
            gpui::PromptLevel::Warning,
            "Pending recovery",
            None,
            &["Keep"],
            cx,
        );
        shell.update(cx, |shell, cx| shell.close(window, cx));
        answer
    });
    cx.update(Workbench::quit);
    cx.run_until_parked();
    view.update(|window, cx| {
        assert!(window.has_active_prompt());
        assert!(!editor.read(cx).prompt_active());
        assert!(editor.read(cx).pending(cx));
    });
}

#[gpui::test]
fn multiple_projects_share_alias_ownership_and_continue_after_errors(cx: &mut TestAppContext) {
    init(cx);
    let dir = crate::test_support::project_dir();
    let first = dir.path().join("one.blue");
    let second = dir.path().join("two.blue");
    let alias = dir.path().join("alias.blue");
    let backup = dir.path().join("three.blue~");
    let bad = dir.path().join("broken.blue");
    for path in [&first, &second, &backup] {
        fs::write(path, START).unwrap();
    }
    fs::hard_link(&first, &alias).unwrap();
    fs::write(&bad, "<invalid>").unwrap();
    let mut view = open_welcome(cx);
    key(&mut view, "o");
    cx.simulate_path_prompt_response(|options| {
        assert!(options.multiple);
        Some(vec![
            first.clone(),
            bad,
            alias.clone(),
            backup.clone(),
            second.clone(),
            second.clone(),
        ])
    });
    view.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("broken.blue"));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("three.blue~"));
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert!(cx.pending_prompt().is_none());
    assert_eq!(view.document_path().as_deref(), Some(first.as_path()));
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    assert_eq!(fs::read_to_string(backup).unwrap(), START);
    let primary = view.update(|w, _| w.window_handle());
    let other = cx.read(|cx| cx.windows().into_iter().find(|h| *h != primary).unwrap());
    let mut other_view = VisualTestContext::from_window(other, cx);
    assert_eq!(
        other_view.document_path().as_deref(),
        Some(second.as_path())
    );
    other_view.update(|w, _| w.activate_window());
    key(&mut other_view, "o");
    cx.simulate_path_prompt_response(|_| Some(vec![alias.clone()]));
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.active_window()), Some(other));
    answer(&mut other_view, "Cancel");
    assert_eq!(cx.read(|cx| cx.active_window()), Some(other));
    key(&mut other_view, "o");
    cx.simulate_path_prompt_response(|_| Some(vec![alias]));
    other_view.run_until_parked();
    answer(&mut other_view, "Switch to Project");
    assert_eq!(cx.read(|cx| cx.active_window()), Some(primary));
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
}

#[gpui::test]
fn multiple_projects_recheck_ownership_after_a_recovery_question(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("one.blue");
    let backup = dir.path().join("two.blue~");
    fs::write(&file, START).unwrap();
    fs::write(&backup, START).unwrap();
    let mut welcome = open_welcome(cx);
    key(&mut welcome, "o");
    cx.simulate_path_prompt_response(|_| Some(vec![file.clone(), backup]));
    welcome.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("two.blue~"));
    let (owner, _) = open(cx, Input::from(ProjectEditor::open(file, true)));
    cx.simulate_prompt_answer("Cancel");
    welcome.run_until_parked();
    answer(&mut welcome, "Switch to Project");
    assert!(welcome.debug_bounds("welcome-open").is_some());
    cx.read(|cx| {
        assert_eq!(cx.windows().len(), 2);
        assert_eq!(cx.active_window(), Some(owner.read(cx).main_window));
    });
}

fn newer_backup(file: &Path) {
    fs::File::options()
        .write(true)
        .open(file)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000))
        .unwrap();
    fs::write(file.with_extension("blue~"), START).unwrap();
}

#[gpui::test]
fn multiple_projects_await_each_startup_and_reserve_native_warnings(cx: &mut TestAppContext) {
    let (_, mut source) = launch(cx);
    let root = tempfile::tempdir().unwrap();
    cx.update(|cx| crate::recovery::install_test(root.path().join("private"), cx));
    let one = root.path().join("one.blue");
    let two = root.path().join("two.blue");
    let bad = root.path().join("invalid.txt");
    fs::write(&one, crate::test_support::TRACK_MEDIA.replace("</track>",r#"<audioClip><name>Clip</name><audioFile>missing.wav</audioFile><duration>1</duration></audioClip></track>"#)).unwrap();
    fs::write(&two, START).unwrap();
    newer_backup(&one);
    newer_backup(&two);
    source.update(|w, cx| {
        super::files::open_projects(vec![one.clone(), two.clone(), bad], w, cx);
        super::files::open_projects(vec![one], w, cx);
    });
    source.run_until_parked();
    answer(&mut source, "Open in New Window");
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    assert!(cx.pending_prompt().unwrap().1.contains("one.blue~"));
    cx.simulate_prompt_answer("Cancel");
    source.run_until_parked();
    assert_eq!(
        cx.pending_prompt().unwrap().0,
        "Allow this project to use local audio?"
    );
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    cx.simulate_prompt_answer("Cancel");
    source.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("two.blue~"));
    cx.simulate_prompt_answer("Cancel");
    source.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("invalid.txt"));
    let shell = workbench(&mut source);
    assert!(cx.read(|cx| shell.read(cx).frame_prompt_active(cx)));
    source.dispatch_action(crate::OpenProject);
    cx.update(Workbench::quit);
    source.run_until_parked();
    assert!(!cx.did_prompt_for_paths());
    assert_eq!(cx.read(|cx| cx.windows().len()), 3);
    cx.simulate_prompt_answer("OK");
    source.run_until_parked();
    // The queued second request now finds the first owner.
    answer(&mut source, "Cancel");
    assert!(!cx.read(|cx| shell.read(cx).frame_prompt_active(cx)));
    assert_eq!(cx.read(|cx| cx.windows().len()), 3);
}

#[cfg(unix)]
#[gpui::test]
fn multiple_projects_bind_a_symlink_to_its_checked_target(cx: &mut TestAppContext) {
    let (_, mut source) = launch(cx);
    let root = tempfile::tempdir().unwrap();
    let one = root.path().join("one.blue");
    let two = root.path().join("two.blue");
    let link = root.path().join("link.blue");
    fs::write(&one, START).unwrap();
    fs::write(&two, START).unwrap();
    newer_backup(&one);
    std::os::unix::fs::symlink(&one, &link).unwrap();
    cx.update(|cx| crate::recovery::install_test(root.path().join("private"), cx));
    let initial = source.update(|w, cx| {
        super::files::open_projects(vec![link.clone()], w, cx);
        w.window_handle()
    });
    source.run_until_parked();
    answer(&mut source, "Open in New Window");
    assert!(cx.pending_prompt().unwrap().1.contains("one.blue~"));
    cx.simulate_prompt_answer("Cancel");
    source.run_until_parked();
    let opened = cx.read(|cx| cx.windows().into_iter().find(|h| *h != initial).unwrap());
    let mut view = VisualTestContext::from_window(opened, cx);
    assert_eq!(view.document_path(), Some(one.canonicalize().unwrap()));
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink(&two, &link).unwrap();
    source.update(|w, cx| super::files::open_projects(vec![link], w, cx));
    source.run_until_parked();
    answer(&mut source, "Open in New Window");
    assert_eq!(cx.read(|cx| cx.windows().len()), 3);
    let editor = project(cx, &workbench(&mut view));
    edit(&mut view, &editor, "i1 0 1 478");
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(fs::read_to_string(one).unwrap().contains("i1 0 1 478"));
    assert_eq!(fs::read_to_string(two).unwrap(), START);
}

#[gpui::test]
fn multiple_projects_release_a_closed_window_without_waiting_for_a_reply(cx: &mut TestAppContext) {
    let (_, mut source) = launch(cx);
    let root = crate::test_support::project_dir();
    let one = root.path().join("one.blue");
    let two = root.path().join("two.blue");
    fs::write(&one, START).unwrap();
    fs::write(&two, START).unwrap();
    newer_backup(&one);
    cx.update(|cx| crate::recovery::install_test(root.path().join("private"), cx));
    let initial = source.update(|w, cx| {
        super::files::open_projects(vec![one, two.clone()], w, cx);
        w.window_handle()
    });
    source.run_until_parked();
    answer(&mut source, "Open in New Window");
    assert!(cx.pending_prompt().unwrap().1.contains("one.blue~"));
    let opened = cx.read(|cx| cx.windows().into_iter().find(|h| *h != initial).unwrap());
    cx.update(|cx| opened.update(cx, |_, w, _| w.remove_window()).unwrap());
    source.run_until_parked();
    let second = cx.read(|cx| cx.windows().into_iter().find(|h| *h != initial).unwrap());
    assert_eq!(
        VisualTestContext::from_window(second, cx).document_path(),
        Some(two)
    );
    source.update(|w, cx| {
        super::files::open_projects(vec![root.path().join("one.blue")], w, cx);
        w.remove_window();
    });
    source.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
}

#[cfg(unix)]
#[gpui::test]
fn revert_rejects_a_replacement_link_to_a_backup_without_discarding_edits(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = crate::test_support::open_score(cx, START, true);
    let original = dir.path().join("score.blue");
    let backup = dir.path().join("other.blue~");
    fs::write(&backup, START).unwrap();
    let editor = project(cx, &shell);
    edit(&mut view, &editor, "i1 0 1 614");
    view.dispatch_action(crate::RevertProject);
    view.run_until_parked();
    fs::remove_file(&original).unwrap();
    std::os::unix::fs::symlink(&backup, &original).unwrap();
    crate::prompt::answer_revert(&mut view, true);
    assert!(cx.pending_prompt().unwrap().1.contains("symbolic link"));
    assert_eq!(workbench(&mut view), shell);
    assert!(cx.read(|cx| editor.read(cx).pending(cx)));
    assert_eq!(fs::read_to_string(backup).unwrap(), START);
}

#[gpui::test]
fn history_reset_on_first_save_must_repeat_the_same_destination(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (project, mut view) = launch(cx);
    let first = dir.path().join("first.blue");
    let second = dir.path().join("second.blue");
    view.update(|_, cx| project.update(cx, |p, _| p.set_test_history_limit(256)));
    edit(&mut view, &project, "i1 0 1 543");
    for path in [&first, &second] {
        key(&mut view, "s");
        assert!(cx.did_prompt_for_new_path());
        cx.simulate_new_path_selection(|_| Some(path.clone()));
        view.run_until_parked();
        assert!(
            cx.pending_prompt()
                .unwrap()
                .0
                .contains("reset undo history")
        );
        cx.simulate_prompt_answer("Allow Once");
        view.run_until_parked();
        assert!(!path.exists());
        cx.read(|cx| assert!(project.read(cx).pending(cx)));
    }
    key(&mut view, "s");
    cx.simulate_new_path_selection(|_| Some(second.clone()));
    view.run_until_parked();
    assert!(!cx.has_pending_prompt());
    assert!(!first.exists());
    assert!(fs::read_to_string(second).unwrap().contains("i1 0 1 543"));
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(!p.pending(cx));
        let history = p.history().unwrap();
        assert_eq!(history.position().len, 0);
        assert!(!history.dirty());
    });
}
