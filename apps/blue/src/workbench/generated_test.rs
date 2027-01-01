use super::{Command, Playback, ProjectOperation};
use crate::test_support::{SINE, composition, open_score};
use gpui_kit::{self as gpui, TestAppContext};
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
            let edit = view.update(|window, cx| {
                let start = Instant::now();
                assert!(project.update(cx, |p, cx| p.command(command, |_| {}, window, cx)));
                start.elapsed()
            });
            view.run_until_parked();
            let total = frame.elapsed();
            if step > 3 {
                let bytes = cx.read(|cx| project.read(cx).csd().map(|s| s.len()));
                eprintln!(
                    "{name} step={step} {action} bytes={bytes:?} command_us={} total_us={}",
                    edit.as_micros(),
                    total.as_micros()
                );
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

#[gpui::test]
fn project_generation_follows_history_without_a_source_editor(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    let project = cx.read(|cx| shell.read(cx).script_project().unwrap());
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
    cx.read(|cx| {
        assert_ne!(initial, project.read(cx).csd().unwrap());
        assert!(shell.read(cx).panes().all(|pane| {
            pane.read(cx)
                .content
                .clone()
                .downcast::<super::Source>()
                .is_err()
        }));
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(initial, project.read(cx).csd().unwrap()));
}

#[gpui::test]
fn java_grant_and_revocation_refresh_the_project_without_edits(cx: &mut TestAppContext) {
    use blue_data::project::ScriptKind;
    let (dir, shell, mut view) = open_score(cx, SINE, true);
    let project = cx.read(|cx| shell.read(cx).script_project().unwrap());
    let original = cx.read(|cx| project.read(cx).csd().unwrap());
    view.update(|_, cx| {
        project.update(cx, |p, cx| {
            p.allow(ScriptKind::Java, crate::project::Grant::Once);
            p.use_helper(&dir.path().join("unused.jar"));
            cx.notify();
        });
    });
    view.run_until_parked();
    view.update(|_, cx| {
        assert!(project.read(cx).csd().is_none());
        project.update(cx, |p, cx| {
            p.revoke(ScriptKind::Java);
            cx.notify();
        });
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(project.read(cx).csd().unwrap(), original);
        assert!(!project.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn repairing_media_in_place_invalidates_the_cached_result(cx: &mut TestAppContext) {
    use blue_data::project::AudioClipEdit;
    let xml = crate::test_support::TRACK_MEDIA
        .replace("<audioClip>", "<audioClip><audioDuration>1</audioDuration>");
    let (dir, shell, mut view) = open_score(cx, &xml, true);
    crate::test_support::write_track_wave(&dir.path().join("source.wav"), 0, 0);
    let project = cx.read(|cx| shell.read(cx).script_project().unwrap());
    view.update(|_, cx| {
        project.update(cx, |p, cx| {
            p.generated(Some(Ok("previous generation")));
            cx.notify();
        });
    });
    view.run_until_parked();
    view.update(|window, cx| {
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
        assert_eq!(
            project.read(cx).diagnostics(),
            project.read(cx).load_warnings()
        );
    });
}
