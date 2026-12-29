use super::{Command, Playback, ProjectOperation, Source, Unavailable, Workbench};
use crate::test_support::{SINE, composition, open_score};
use gpui_kit::{self as gpui, App, Entity, Focusable, TestAppContext};
use std::time::Instant;

// Isolate ProjectEditor (including synchronous generation) from presentation.
// The final interval also includes observers and the headless frame.
fn measure_generated(cx: &mut TestAppContext, name: &str, xml: String) {
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    let project = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    for visible in [false, true] {
        if visible {
            view.dispatch_action(crate::ShowGenerated);
            view.run_until_parked();
        }
        for step in 1..=23 {
            let mut patch = cx.read(|cx| project.read(cx).transport().unwrap().patch.clone());
            patch.range.start = f64::from(step) / 100.;
            patch.range.end = -1.;
            for (action, command) in [
                ("edit", Command::from(ProjectOperation::Transport(patch))),
                ("undo", Command::Undo),
                ("redo", Command::Redo),
            ] {
                let frame = Instant::now();
                let (edit, pane) = view.update(|window, cx| {
                    let start = Instant::now();
                    assert!(project.update(cx, |p, cx| p.command(command, |_| {}, window, cx)));
                    let edit = start.elapsed();
                    let start = Instant::now();
                    shell.update(cx, |w, cx| w.update_project_pane(window, cx));
                    (edit, start.elapsed())
                });
                view.run_until_parked();
                let total = frame.elapsed();
                if step > 3 {
                    let bytes = cx.read(|cx| project.read(cx).csd().map(|s| s.len()));
                    eprintln!(
                        "{name} visible={visible} step={step} {action} bytes={bytes:?} command_us={} pane_us={} total_us={}",
                        edit.as_micros(),
                        pane.as_micros(),
                        total.as_micros()
                    );
                }
            }
        }
    }
}

#[gpui::test]
#[ignore = "opt-in desktop Generated CSD measurement"]
fn desktop_generated_tape_piece(cx: &mut TestAppContext) {
    measure_generated(cx, "tapePiece", composition::tape_piece());
}

#[gpui::test]
#[ignore = "opt-in desktop Generated CSD measurement"]
fn desktop_generated_syzygyr(cx: &mut TestAppContext) {
    measure_generated(cx, "syzygyr", composition::syzygyr());
}

#[gpui::test]
#[ignore = "opt-in desktop Generated CSD measurement"]
fn desktop_generated_dense(cx: &mut TestAppContext) {
    measure_generated(cx, "dense", composition::dense());
}

fn preview(
    shell: &Entity<Workbench>,
    cx: &TestAppContext,
) -> (Entity<super::ProjectEditor>, Entity<super::Pane>) {
    cx.read(|cx| {
        let w = shell.read(cx);
        let Playback::Project(p) = &w.playback else {
            panic!()
        };
        (
            p.clone(),
            w.project_panels.as_ref().unwrap().generated.clone(),
        )
    })
}

fn writes(shell: &Entity<Workbench>, cx: &App) -> usize {
    shell
        .read(cx)
        .project_panels
        .as_ref()
        .unwrap()
        .generated_writes
        .get()
}

#[gpui::test]
fn hidden_edits_coalesce_and_visible_history_reuses_the_focused_editor(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    let (project, tab) = preview(&shell, cx);
    let initial = cx.read(|cx| project.read(cx).csd().unwrap());
    view.update(|window, cx| {
        let score = project.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |s, cx| s.set_value("i1 0 2 330 0.2", window, cx));
        for cmd in [Command::Apply, Command::Undo, Command::Redo] {
            shell.update(cx, |w, cx| {
                assert!(w.apply_project_command(cmd, window, cx))
            });
        }
    });
    view.run_until_parked();
    let latest = cx.read(|cx| {
        assert_eq!(writes(&shell, cx), 0);
        assert!(tab.read(cx).content.clone().downcast::<Source>().is_err());
        project.read(cx).csd().unwrap()
    });
    assert_ne!(initial, latest);
    view.dispatch_action(crate::ShowGenerated);
    view.run_until_parked();
    view.update(|_, cx| project.update(cx, |_, cx| cx.notify()));
    view.run_until_parked();
    let editor = view.update(|window, cx| {
        let panels = shell.read(cx).project_panels.as_ref().unwrap();
        assert_eq!(panels.generated_checks.get(), 1);
        let source = tab
            .read(cx)
            .content
            .clone()
            .downcast::<Source>()
            .ok()
            .unwrap();
        let editor = source.read(cx).editor.clone();
        assert_eq!(writes(&shell, cx), 1);
        assert_eq!(editor.read(cx).value(), latest);
        assert!(editor.focus_handle(cx).is_focused(window));
        shell.update(cx, |w, cx| {
            w.update_project_pane(window, cx);
            assert!(w.apply_project_command(Command::Undo, window, cx));
        });
        assert_eq!(editor.read(cx).value(), initial);
        assert_eq!(writes(&shell, cx), 2);
        assert!(editor.focus_handle(cx).is_focused(window));
        editor
    });
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    view.update(|window, cx| {
        shell.update(cx, |w, cx| {
            assert!(w.apply_project_command(Command::Redo, window, cx))
        });
        assert_eq!(writes(&shell, cx), 2);
        assert_eq!(editor.read(cx).value(), initial);
    });
    view.dispatch_action(crate::ShowGenerated);
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(writes(&shell, cx), 3);
        assert_eq!(editor.read(cx).value(), latest);
    });
}

#[gpui::test]
fn reveal_uses_current_failure_then_recovery_and_ignores_replaced_project(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    let (project, tab) = preview(&shell, cx);
    let valid = cx.read(|cx| project.read(cx).csd().unwrap());
    view.dispatch_action(crate::ShowGenerated);
    view.run_until_parked();
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    for result in [Some(Err("failed preparation")), Some(Ok(valid.as_ref()))] {
        view.update(|window, cx| {
            project.update(cx, |p, _| p.generated(result));
            shell.update(cx, |w, cx| w.update_project_pane(window, cx));
            assert_eq!(writes(&shell, cx), 1);
            let title = if result.unwrap().is_ok() {
                "Generated CSD"
            } else {
                "Project error"
            };
            assert_eq!(tab.read(cx).title, title);
        });
        view.dispatch_action(crate::ShowGenerated);
        view.run_until_parked();
        cx.read(|cx| {
            let content = tab.read(cx).content.clone();
            if project.read(cx).csd().is_none() {
                assert!(content.downcast::<Unavailable>().is_ok());
                assert!(
                    project
                        .read(cx)
                        .diagnostics()
                        .iter()
                        .any(|s| s.contains("failed preparation"))
                );
                assert_eq!(writes(&shell, cx), 1);
            } else {
                let source = content.downcast::<Source>().ok().unwrap();
                assert_eq!(source.read(cx).editor.read(cx).value(), valid);
                assert_eq!(writes(&shell, cx), 2);
            }
        });
        view.dispatch_action(crate::ShowScore);
        view.run_until_parked();
    }
    view.update(|window, cx| {
        project.update(cx, |p, _| p.generated(Some(Ok("retired"))));
        shell.update(cx, |w, cx| {
            w.update_project_pane(window, cx);
            w.activate_panel(super::PanelKey::Generated, window, cx);
        });
        crate::replace_project(crate::project::ProjectEditor::untitled(), window, cx);
    });
    view.run_until_parked();
    view.dispatch_action(crate::ShowGenerated);
    view.run_until_parked();
    view.update(|window, cx| {
        assert_ne!(
            crate::window_content_id(window, cx),
            Some(shell.entity_id())
        );
        assert_eq!(writes(&shell, cx), 2);
    });
}

#[gpui::test]
fn java_grant_and_revocation_refresh_a_floating_preview_without_edits(cx: &mut TestAppContext) {
    use blue_data::project::ScriptKind;
    let (dir, shell, mut view) = open_score(cx, SINE, true);
    let (project, tab) = preview(&shell, cx);
    let original = cx.read(|cx| project.read(cx).csd().unwrap());
    view.dispatch_action(crate::ShowGenerated);
    view.run_until_parked();
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    view.update(|window, cx| {
        shell.update(cx, |w, cx| {
            let score = w.pane_for(super::PanelKey::Score, cx).unwrap();
            w.float_panels(score.entity_id().into(), true, window, cx);
        });
    });
    view.run_until_parked();
    view.update(|_, cx| {
        assert!(tab.read(cx).floating);
        project.update(cx, |p, cx| {
            p.allow(ScriptKind::Java, crate::project::Grant::Once);
            p.use_helper(&dir.path().join("unused.jar"));
            cx.notify();
        });
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert!(project.read(cx).csd().is_none());
        assert!(tab.read(cx).content.clone().downcast::<Source>().is_ok());
    });
    view.dispatch_action(crate::ShowGenerated);
    view.run_until_parked();
    view.update(|_, cx| {
        assert!(
            tab.read(cx)
                .content
                .clone()
                .downcast::<Unavailable>()
                .is_ok()
        );
        assert_eq!(tab.read(cx).title, "Generated CSD");
        project.update(cx, |p, cx| {
            p.revoke(ScriptKind::Java);
            cx.notify();
        });
    });
    view.run_until_parked();
    cx.read(|cx| {
        let source = tab
            .read(cx)
            .content
            .clone()
            .downcast::<Source>()
            .ok()
            .unwrap();
        assert_eq!(source.read(cx).editor.read(cx).value(), original);
        assert_eq!(writes(&shell, cx), 2);
        assert!(!project.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn repairing_media_in_place_invalidates_the_visible_preview(cx: &mut TestAppContext) {
    use blue_data::project::AudioClipEdit;
    let xml = crate::test_support::TRACK_MEDIA
        .replace("<audioClip>", "<audioClip><audioDuration>1</audioDuration>");
    let (dir, shell, mut view) = open_score(cx, &xml, true);
    crate::test_support::write_track_wave(&dir.path().join("source.wav"), 0, 0);
    let (project, tab) = preview(&shell, cx);
    view.update(|_, cx| {
        project.update(cx, |p, cx| {
            p.generated(Some(Ok("previous generation")));
            cx.notify();
        });
    });
    view.dispatch_action(crate::ShowGenerated);
    view.run_until_parked();
    view.update(|window, cx| {
        assert_eq!(writes(&shell, cx), 1);
        let document = project.read(cx).history().unwrap().document();
        let clip = document.keyed_score_timeline()[0].layers[0].clips[0]
            .key
            .to_opaque_id();
        let edit = AudioClipEdit::Relink {
            path: "source.wav".into(),
            channels: 2,
            duration_seconds: 1.,
        };
        let op = ProjectOperation::AudioClip(document.audio_clip_patch(clip, edit));
        shell.update(cx, |w, cx| {
            assert!(w.apply_project_command(Command::from(op), window, cx))
        });
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert!(!project.read(cx).history().unwrap().dirty());
        assert!(project.read(cx).csd().is_none());
        assert!(
            tab.read(cx)
                .content
                .clone()
                .downcast::<Unavailable>()
                .is_ok()
        );
        assert_eq!(tab.read(cx).title, "Project error");
    });
}
