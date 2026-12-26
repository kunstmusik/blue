pub(super) mod server_playback;

use super::Workbench;
use crate::{csound, editor::Source, project::PlaybackCompletion};
use gpui_kit::{
    self as gpui, AppContext as _, Entity, Focusable, Modifiers, MouseButton, TestAppContext,
    VisualTestContext,
    component::{Root, dock::DockPlacement},
    point, px,
};
use std::time::{Duration, Instant};

fn open(cx: &mut TestAppContext) -> (Entity<Workbench>, &mut VisualTestContext) {
    open_input(cx, crate::csd_demo())
}

fn open_input(
    cx: &mut TestAppContext,
    input: crate::Input,
) -> (Entity<Workbench>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui::init(cx);
        csound::register();
        crate::bind_actions(cx);
    });
    let mut shell = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let workbench = cx.new(|cx| Workbench::new(input, window, cx));
        shell = Some(workbench.clone());
        Root::new(workbench, window, cx)
    });
    (shell.unwrap(), cx)
}

#[gpui::test]
fn demo_focuses_the_csd_used_for_playback(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    cx.run_until_parked();
    cx.update(|window, cx| assert!(window.is_action_available(&crate::ToggleCsd, cx)));
    cx.update(|window, cx| {
        let shell = shell.read(cx);
        let super::Playback::Editor(source, None) = &shell.playback else {
            panic!("expected a standalone CSD")
        };
        let editor = &source.read(cx).editor;
        assert!(editor.focus_handle(cx).is_focused(window));
        assert_eq!(editor.read(cx).value().as_ref(), csound::STARTER);
        assert!(!shell.player.read(cx).active());
    });
}

#[gpui::test]
fn moving_output_and_resetting_layout_keeps_the_edited_buffer(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let (area, panel, editor) = cx.update(|window, cx| {
        let shell = shell.read(cx);
        let area = shell.area.clone();
        let panel = shell.output;
        let source = shell.groups[0].1[0]
            .read(cx)
            .content
            .clone()
            .downcast::<Source>()
            .ok()
            .unwrap();
        let editor = source.read(cx).editor.clone();
        editor.update(cx, |state, cx| state.set_value("i 1 0 3 72", window, cx));
        (area, panel, editor)
    });
    cx.run_until_parked();
    // Drag the singleton using its grip, independent of dock toggles.
    let bounds = cx.update(|_, cx| area.read(cx).bounds());
    let from = cx
        .debug_bounds("blue-dock-grip-OutputTopComponent")
        .unwrap()
        .center();
    let to = bounds.center();
    let mods = Modifiers::default();
    cx.simulate_mouse_move(from, None, mods);
    cx.simulate_mouse_down(from, MouseButton::Left, mods);
    cx.simulate_mouse_move(point(from.x + px(10.), from.y), MouseButton::Left, mods);
    cx.simulate_mouse_move(to, MouseButton::Left, mods);
    cx.simulate_mouse_up(to, MouseButton::Left, mods);
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert!(
            area.read(cx)
                .layout(DockPlacement::Center)
                .unwrap()
                .contains_panel(panel),
            "bounds {bounds:?}"
        )
    });
    cx.update(|window, cx| shell.update(cx, |shell, cx| shell.layout(window, cx)));
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert!(
            area.read(cx)
                .layout(DockPlacement::Bottom)
                .unwrap()
                .contains_panel(panel)
        );
        assert!(
            !area
                .read(cx)
                .layout(DockPlacement::Center)
                .unwrap()
                .contains_panel(panel)
        );
        assert_eq!(editor.read(cx).value().as_ref(), "i 1 0 3 72");
    });
}

#[gpui::test]
#[ignore = "plays a quiet chord on the default audio device via BLUE_ENGINE_PATH"]
fn real_csd_playback(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let (editor, player) = cx.update(|_, cx| {
        let shell = shell.read(cx);
        let super::Playback::Editor(source, _) = &shell.playback else {
            panic!()
        };
        (source.read(cx).editor.clone(), shell.player.clone())
    });
    let set_text = |text: String, cx: &mut VisualTestContext| {
        cx.update(|window, cx| editor.update(cx, |state, cx| state.set_value(text, window, cx)));
    };
    let glass = csound::STARTER.replace("0.18,", "0.015,");
    set_text(
        glass.replace(
            "instr 1\n",
            "instr 1\n    prints \"GPUI_EDITED_BUFFER\\n\"\n",
        ),
        cx,
    );
    click_transport(cx, "blue-play");
    assert!(cx.update(|_, cx| player.read(cx).active()));
    let (status, log) = wait_for_exit(&player, cx);
    assert_eq!(status, "Finished", "{log}");
    assert!(log.contains("GPUI_EDITED_BUFFER"));
    set_text(glass.clone(), cx);
    click_transport(cx, "blue-play");
    assert!(cx.update(|_, cx| player.read(cx).active()));
    click_transport(cx, "blue-stop");
    assert_eq!(cx.update(|_, cx| player.read(cx).status()), "Stopped");
    set_text(glass.replace("iHz = cpsmidinn(p4)", "iHz = )"), cx);
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let pane = &shell.groups[0].1[0];
            shell.area.update(cx, |area, cx| {
                area.select_panel(pane.entity_id().into(), window, cx)
            });
            editor.update(cx, |state, cx| state.focus(window, cx));
        })
    });
    cx.run_until_parked();
    cx.simulate_keystrokes(crate::RUN_KEY);
    let (status, log) = wait_for_exit(&player, cx);
    assert_eq!(status, "Failed", "{log}");
    assert!(!log.contains("GPUI_EDITED_BUFFER"));
    assert!(log.to_lowercase().contains("error"));
}

pub(super) fn click_transport(cx: &mut VisualTestContext, id: &'static str) {
    cx.run_until_parked();
    let button = cx
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"));
    cx.simulate_click(button.center(), Modifiers::default());
    cx.run_until_parked();
}

fn wait_for_exit(
    player: &Entity<crate::engine::Player>,
    cx: &mut VisualTestContext,
) -> (String, String) {
    let deadline = Instant::now() + Duration::from_secs(12);
    while cx.update(|_, cx| player.read(cx).active()) {
        assert!(Instant::now() < deadline, "engine did not finish");
        std::thread::sleep(Duration::from_millis(25));
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }
    cx.update(|_, cx| {
        let player = player.read(cx);
        eprintln!("{}", player.messages());
        (player.status(), player.messages().to_string())
    })
}

use crate::test_support::SINE;

fn project_input(xml: &str) -> (tempfile::TempDir, crate::Input) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test project.BLUE");
    std::fs::write(&path, xml).unwrap();
    let input = crate::open_input(Some(path.clone())).unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), xml);
    (dir, input)
}

fn rejected(cx: &mut TestAppContext, xml: &str, reason: &str, failure: Option<&str>) {
    let (_dir, input) = project_input(xml);
    let crate::Input::Project(preview) = &input else {
        panic!()
    };
    assert!(preview.csd().is_none());
    assert!(
        preview.diagnostics().join("\n").contains(reason),
        "{:?}",
        preview.diagnostics()
    );
    let (shell, cx) = open_input(cx, input);
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert_eq!(
            window.is_action_available(&crate::ToggleCsd, cx),
            failure.is_some()
        );
    });
    click_transport(cx, "blue-play");
    cx.run_until_parked();
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        assert!(matches!(shell.playback, super::Playback::Project(_)));
        let player = shell.player.read(cx);
        assert!(!player.active());
        if let Some(message) = failure {
            assert!(player.failed);
            assert!(player.messages().contains(message), "{}", player.messages());
            assert!(shell.can_toggle_playback(cx));
        } else {
            assert_eq!(player.status(), "Ready");
            assert!(player.messages().is_empty());
        }
    });
}

#[gpui::test]
fn failed_load_disables_project_playback(cx: &mut TestAppContext) {
    rejected(cx, "<broken>", "syntax", None);
}

#[gpui::test]
fn failed_compile_reports_the_error_and_keeps_play_available(cx: &mut TestAppContext) {
    rejected(
        cx,
        &SINE.replace("i1 0 2 440 0.2", "i1 0 invalid"),
        "Cannot generate CSD",
        Some("supported p-fields"),
    );
}

#[gpui::test]
fn project_opens_with_warnings_without_starting_audio(cx: &mut TestAppContext) {
    let xml = SINE.replacen(
        "<score>",
        "<timeContext><ppq>960</ppq></timeContext><score>",
        1,
    );
    let (dir, input) = project_input(&xml);
    let crate::Input::Project(preview) = &input else {
        panic!()
    };
    assert_eq!(preview.directory(), Some(dir.path()));
    assert!(preview.diagnostics().join("\n").contains("P-PPQ"));
    assert!(preview.csd().unwrap().contains("i1\t0.0\t2\t440\t0.2"));
    let (shell, cx) = open_input(cx, input);
    cx.run_until_parked();
    assert!(cx.debug_bounds("project-diagnostics").is_some());
    assert!(cx.debug_bounds("syntax-status").is_none());
    cx.update(|window, cx| assert!(window.is_action_available(&crate::ToggleCsd, cx)));
    cx.update(|_, cx| assert_eq!(shell.read(cx).player.read(cx).status(), "Ready"));
}

#[gpui::test]
#[ignore = "plays the sine project on the default audio device via BLUE_ENGINE_PATH"]
fn real_project_playback(cx: &mut TestAppContext) {
    let (dir, input) = project_input(SINE);
    let (shell, cx) = open_input(cx, input);
    let player = cx.update(|_, cx| shell.read(cx).player.clone());
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(player.read(cx).status(), "Ready"));
    cx.simulate_keystrokes(crate::RUN_KEY);
    cx.run_until_parked();
    let (status, log) = wait_for_exit(&player, cx);
    assert_eq!(status, "Finished", "{log}");
    click_transport(cx, "blue-play");
    assert!(cx.update(|_, cx| player.read(cx).active()));
    click_transport(cx, "blue-stop");
    assert_eq!(cx.update(|_, cx| player.read(cx).status()), "Stopped");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("test project.BLUE")).unwrap(),
        SINE
    );
}

#[gpui::test]
fn standalone_source_opens_without_unrelated_playback(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("voice.orc");
    let text = "instr 1\nendin\n";
    std::fs::write(&path, text).unwrap();
    let (shell, cx) = open_input(cx, crate::open_input(Some(path)).unwrap());
    cx.run_until_parked();
    cx.update(|window, cx| assert!(!window.is_action_available(&crate::ToggleCsd, cx)));
    cx.update(|window, cx| {
        let shell = shell.read(cx);
        let panes = &shell.groups[0].1;
        assert_eq!(panes.len(), 1);
        let source = panes[0]
            .read(cx)
            .content
            .clone()
            .downcast::<Source>()
            .ok()
            .unwrap();
        let editor = &source.read(cx).editor;
        assert_eq!(editor.read(cx).value().as_ref(), text);
        assert!(editor.focus_handle(cx).is_focused(window));
        assert!(shell.groups[1].1.is_empty());
        assert_eq!(shell.groups[2].1.len(), 1);
        assert_eq!(shell.groups[2].1[0].read(cx).title, "Output");
        assert!(matches!(shell.playback, super::Playback::SourceOnly(_)));
        assert!(!shell.area.read(cx).has_dock(DockPlacement::Right));
    });
    cx.simulate_keystrokes(crate::RUN_KEY);
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(shell.read(cx).player.read(cx).status(), "Ready"));

    assert!(cx.debug_bounds("syntax-status").is_some());
    cx.simulate_keystrokes("x");
    cx.run_until_parked();
    assert!(cx.debug_bounds("syntax-status").is_some());
    assert!(cx.debug_bounds("project-diagnostics").is_none());
    // A pending run must still be stoppable even when the source cannot start one.
    let token = cx.update(|_, cx| {
        shell.read(cx).player.clone().update(cx, |player, cx| {
            cx.notify();
            player.prepare()
        })
    });
    cx.run_until_parked();
    cx.update(|window, cx| assert!(window.is_action_available(&crate::ToggleCsd, cx)));
    cx.dispatch_action(crate::ToggleCsd);
    cx.run_until_parked();
    assert!(token.load(std::sync::atomic::Ordering::Acquire));
    cx.update(|window, cx| assert!(!window.is_action_available(&crate::ToggleCsd, cx)));
}

#[gpui::test]
fn raw_csd_still_uses_the_editable_buffer(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("raw.csd");
    std::fs::write(&path, "raw input").unwrap();
    let input = crate::open_input(Some(path.clone())).unwrap();
    let (shell, cx) = open_input(cx, input);
    cx.update(|window, cx| {
        let super::Playback::Editor(source, cwd) = &shell.read(cx).playback else {
            panic!()
        };
        assert_eq!(cwd.as_deref(), path.canonicalize().unwrap().parent());
        let editor = source.read(cx).editor.clone();
        assert_eq!(editor.read(cx).value().as_ref(), "raw input");
        editor.update(cx, |state, cx| state.set_value("edited", window, cx));
        assert_eq!(editor.read(cx).value().as_ref(), "edited");
    });
    assert_eq!(std::fs::read_to_string(path).unwrap(), "raw input");
}

#[test]
fn unreadable_project_never_reuses_the_previous_snapshot() {
    let (dir, input) = project_input(SINE);
    let crate::Input::Project(first) = input else {
        panic!()
    };
    assert!(first.csd().is_some());
    dir.close().unwrap();
    let crate::Input::Project(second) =
        crate::open_input(first.path().map(std::path::Path::to_path_buf)).unwrap()
    else {
        panic!()
    };
    assert!(second.csd().is_none());
    assert!(
        second
            .diagnostics()
            .join("\n")
            .contains("Cannot read project")
    );
}

#[gpui::test]
fn project_reset_preserves_readonly_generated_csd_and_only_project_panels(cx: &mut TestAppContext) {
    let (_dir, input) = project_input(SINE);
    let (shell, cx) = open_input(cx, input);
    cx.run_until_parked();
    let (editor, csd) = cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let super::Playback::Project(preview) = &shell.playback else {
                panic!()
            };
            let csd = preview.read(cx).csd().unwrap();
            let source = shell.groups[0].1[0]
                .read(cx)
                .content
                .clone()
                .downcast::<Source>()
                .ok()
                .unwrap();
            let editor = source.read(cx).editor.clone();
            assert!(editor.focus_handle(cx).is_focused(window));
            assert_eq!(editor.read(cx).cursor(), 0);
            assert_eq!(shell.player.read(cx).status(), "Ready");
            shell.layout(window, cx);
            (editor, csd)
        })
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        let shell = shell.read(cx);
        assert!(!shell.area.read(cx).has_dock(DockPlacement::Right));
        assert_eq!(shell.groups[1].1.len(), 1);
        assert_eq!(shell.groups[1].1[0].read(cx).key, super::PanelKey::Markers);
        for ((place, panes), titles) in [
            (
                &shell.groups[0],
                &["Generated CSD", "Project Properties"][..],
            ),
            (&shell.groups[2], &["Output"][..]),
        ] {
            assert_eq!(panes.len(), titles.len());
            for (pane, title) in panes.iter().zip(titles) {
                assert_eq!(pane.read(cx).title, *title);
                assert!(
                    shell
                        .area
                        .read(cx)
                        .layout(*place)
                        .unwrap()
                        .contains_panel(pane.entity_id().into())
                );
            }
        }
        editor.update(cx, |state, cx| state.focus(window, cx));
    });
    cx.simulate_keystrokes("x backspace y");
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(editor.focus_handle(cx).is_focused(window));
        assert_eq!(editor.read(cx).value(), csd);
    });
}

#[gpui::test]
fn generated_pane_refreshes_after_center_tab_order_changes(cx: &mut TestAppContext) {
    use crate::project::{Command, ProjectEditor};

    let (shell, cx) = open_input(cx, crate::Input::from(ProjectEditor::untitled()));
    cx.run_until_parked();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let super::Playback::Project(project) = &shell.playback else {
                panic!()
            };
            let score = project.read(cx).draft.as_ref().unwrap().score.clone();
            let generated = shell.project_panels.as_ref().unwrap().generated.clone();
            let center = &mut shell.groups[0].1;
            let index = center.iter().position(|tab| *tab == generated).unwrap();
            assert_ne!(index, 0);
            center.rotate_left(index);
            assert_eq!(center[0], generated);
            let untouched = center
                .iter()
                .find(|tab| tab.read(cx).key == super::PanelKey::Orchestra)
                .unwrap()
                .clone();
            let orchestra = untouched.read(cx).content.entity_id();
            shell.layout(window, cx);
            shell.activate_panel(super::PanelKey::Generated, window, cx);

            score.update(cx, |s, cx| s.set_value("i1 0 2 330 0.2", window, cx));
            shell.project_command(Command::Apply, window, cx);

            let source = generated
                .read(cx)
                .content
                .clone()
                .downcast::<Source>()
                .ok()
                .unwrap();
            assert!(source.read(cx).editor.read(cx).value().contains("330"));
            assert_eq!(untouched.read(cx).content.entity_id(), orchestra);
            assert!(
                shell
                    .area
                    .read(cx)
                    .layout(DockPlacement::Center)
                    .unwrap()
                    .contains_panel(generated.entity_id().into())
            );
        });
    });
}

#[gpui::test]
fn project_edits_invalidate_playback_and_reject_stale_drafts(cx: &mut TestAppContext) {
    use crate::project::Command;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("edit.blue");
    std::fs::write(&path, SINE).unwrap();
    let input =
        crate::parse_input(["--edit-project".into(), path.clone().into_os_string()].into_iter())
            .unwrap();
    let (shell, cx) = open_input(cx, input);
    cx.run_until_parked();
    let preview = cx.update(|_, cx| {
        let super::Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    let old = cx.update(|window, cx| {
        let score = preview.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |state, cx| state.set_value("i1 0 invalid", window, cx));
        shell.update(cx, |shell, cx| {
            shell.project_command(Command::Apply, window, cx)
        });
        assert!(preview.read(cx).csd().is_none());
        assert!(preview.read(cx).history().unwrap().dirty());
        score
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        old.update(cx, |state, cx| {
            state.set_value("i1 0 2 330 0.1", window, cx)
        });
        assert!(!preview.read(cx).pending(cx));
        shell.update(cx, |shell, cx| {
            shell.toggle_csd(window, cx);
            assert_eq!(shell.player.read(cx).status(), "Generating CSD…");
            shell.project_command(Command::Undo, window, cx);
            assert!(
                preview
                    .read(cx)
                    .csd()
                    .unwrap()
                    .contains("i1\t0.0\t2\t440\t0.2")
            );
            assert!(!preview.read(cx).history().unwrap().dirty());
            shell.project_command(Command::Redo, window, cx);
            assert!(preview.read(cx).csd().is_none());
            assert_eq!(shell.player.read(cx).status(), "Generating CSD…");
            shell.toggle_csd(window, cx);
            assert_eq!(shell.player.read(cx).status(), "Stopped");
        });
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(shell.read(cx).player.read(cx).status(), "Stopped"));
    assert_eq!(std::fs::read_to_string(path).unwrap(), SINE);
}

#[gpui::test]
#[ignore = "requires the managed engine and paced null PCM"]
fn authorized_javascript_score_and_instrument_play_through_project_audio(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scripted.blue");
    std::fs::write(
        &path,
        include_str!("../../../../rust/fixtures/scripted.blue"),
    )
    .unwrap();
    let input = crate::parse_input(
        [
            "--javascript".into(),
            "--edit-project".into(),
            path.into_os_string(),
        ]
        .into_iter(),
    )
    .unwrap();
    let (shell, view) = open_input(cx, input);
    let pcm = dir.path().join("scripted.pcm");
    let player = server_playback::capture(&shell, view, &pcm);
    click_transport(view, "blue-play");
    let (status, log, _) = server_playback::finish(&player, view, 4.5);
    assert_eq!(status, "Finished", "{log}");
    let data = std::fs::read(pcm).unwrap();
    assert_eq!(&data[..8], b"BLUEMAST");
    let rate = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
    // The initializer runs before score generation. Both scripts must see
    // counter=2 for this pitch and gain.
    let samples = data[16..].as_chunks::<16>().0;
    let mut tone = (0_f64, 0_f64);
    for (i, frame) in samples[rate / 4..rate / 2].iter().enumerate() {
        let value = f64::from_le_bytes(frame[..8].try_into().unwrap());
        let phase = std::f64::consts::TAU * 440. * i as f64 / rate as f64;
        tone.0 += value * phase.cos();
        tone.1 += value * phase.sin();
    }
    let magnitude = tone.0.hypot(tone.1) * 8. / rate as f64;
    assert!((magnitude - 0.2).abs() < 0.01, "{magnitude}: {log}");
}

#[test]
fn javascript_grant_is_scoped_and_compiles_the_score_and_instrument_together() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trusted.blue");
    let xml = include_str!("../../../../rust/fixtures/scripted.blue");
    std::fs::write(&path, xml).unwrap();
    let open = |grant: bool| {
        let mut args = vec!["--edit-project".into()];
        if grant {
            args.push("--javascript".into());
        }
        args.push(path.clone().into_os_string());
        let crate::Input::Project(editor) = crate::parse_input(args.into_iter()).unwrap() else {
            panic!()
        };
        editor
    };
    let denied = open(false);
    let (options, doc) = denied.disk_snapshot().unwrap();
    assert!(!options.javascript);
    assert!(
        blue_host::compile(&doc, false, &options)
            .unwrap_err()
            .contains("disabled")
    );
    let granted = open(true);
    assert!(granted.javascript_enabled());
    assert!(granted.csd().is_none());
    let (options, doc) = granted.disk_snapshot().unwrap();
    assert!(options.javascript && options.java.is_none() && options.audio_root.is_none());
    for disk in [false, true] {
        let text = blue_host::compile(&doc, disk, &options).unwrap();
        assert!(text.contains("iamp = p5 * 1"), "{text}");
        assert!(text.contains("i1\t0.0\t2\t440"), "{text}");
    }
    let bad = xml.replace(
        "instrument = 'ifreq",
        "throw new Error('broken'); instrument = 'ifreq",
    );
    std::fs::write(&path, bad).unwrap();
    let (options, doc) = open(true).disk_snapshot().unwrap();
    assert!(
        blue_host::compile(&doc, true, &options)
            .unwrap_err()
            .contains("broken")
    );
    assert!(!granted.reload_from_disk().unwrap().javascript_enabled());
    std::fs::write(&path, xml).unwrap();
    let (options, doc) = open(true).disk_snapshot().unwrap();
    assert!(blue_host::compile(&doc, true, &options).is_ok());
}

#[test]
fn edit_requires_exactly_one_blue_path() {
    for args in [
        vec!["--audio-root"],
        vec!["--audio-root", "--edit-project", "test.blue"],
        vec!["--audio-root", ".", "--audio-root", ".", "test.blue"],
        vec!["--audio-root", ".", "test.csd"],
        vec!["--audio-root", "Cargo.toml", "test.blue"],
        vec!["--javascript"],
        vec!["--javascript", "--javascript", "test.blue"],
        vec!["--javascript", "test.csd"],
        vec!["--java-jar"],
        vec!["--java-jar", "blue-java.jar", "test.csd"],
        vec!["--java-jar", "--edit-project", "test.blue"],
        vec!["--java-jar", "a", "--java-jar", "b", "test.blue"],
        vec!["--edit-project"],
        vec!["--edit-project", "test.csd"],
        vec!["--edit-project", "test.blue", "test.blue"],
    ] {
        assert!(crate::parse_input(args.into_iter().map(Into::into)).is_err());
    }
}

#[gpui::test]
fn project_reconciles_playback_only_on_committed_changes(cx: &mut TestAppContext) {
    use crate::project::Command;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("changes.blue");
    std::fs::write(&path, SINE).unwrap();
    let input =
        crate::parse_input(["--edit-project".into(), path.clone().into_os_string()].into_iter())
            .unwrap();
    let (shell, cx) = open_input(cx, input);
    cx.run_until_parked();
    cx.update(|window, cx| {
        let super::Playback::Project(preview) = &shell.read(cx).playback else {
            panic!()
        };
        let preview = preview.clone();
        let mut stops = 0;
        let mut command = |cmd, window: &mut gpui::Window, cx: &mut gpui::App| {
            preview.update(cx, |p, cx| p.command(cmd, |_| stops += 1, window, cx))
        };
        assert!(!command(Command::Apply, window, cx));
        let score = preview.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |state, cx| {
            state.set_value("i1 0 2 660 0.25", window, cx)
        });
        assert!(!command(Command::Undo, window, cx));
        assert!(preview.read(cx).pending(cx));
        assert!(command(Command::Apply, window, cx));
        let generated = preview.read(cx).csd().unwrap();
        assert!(generated.contains("660"));
        assert!(command(Command::Undo, window, cx));
        assert_ne!(preview.read(cx).csd(), Some(generated.clone()));
        assert!(command(Command::Redo, window, cx));
        assert_eq!(preview.read(cx).csd(), Some(generated.clone()));
        assert!(!command(Command::Save, window, cx));
        assert_eq!(stops, 3);
        assert!(!preview.read(cx).history().unwrap().dirty());
        assert!(
            std::fs::read_to_string(path)
                .unwrap()
                .contains("i1 0 2 660 0.25")
        );
    });
}

#[gpui::test]
fn close_protects_drafts_and_unsaved_history(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("close.blue");
    std::fs::write(&path, SINE).unwrap();
    let input =
        crate::parse_input(["--edit-project".into(), path.clone().into_os_string()].into_iter())
            .unwrap();
    let (shell, cx) = open_input(cx, input);
    cx.run_until_parked();
    let preview = cx.update(|window, cx| {
        let super::Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        let p = p.clone();
        assert!(p.update(cx, |p, cx| p.should_close(window, cx, |_| true)));
        let score = p.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |state, cx| {
            state.set_value("i1 0 2 660 0.25", window, cx)
        });
        p
    });
    cx.run_until_parked();
    cx.simulate_keystrokes(crate::QUIT_KEY);
    cx.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.update(|window, cx| {
        assert!(!preview.update(cx, |p, cx| p.should_close(window, cx, |_| true)))
    });
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt());
    cx.update(|window, cx| {
        assert!(preview.read(cx).pending(cx));
        shell.update(cx, |shell, cx| {
            shell.project_command(crate::project::Command::Apply, window, cx)
        });
    });
    cx.run_until_parked();
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-w"
    } else {
        "ctrl-w"
    });
    cx.run_until_parked();
    assert!(cx.has_pending_prompt());
    // Discard only confirms the revision the user saw.
    cx.update(|window, cx| {
        let score = preview.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |state, cx| {
            state.set_value("i1 0 2 330 0.25", window, cx)
        });
    });
    cx.run_until_parked();
    cx.simulate_prompt_answer("Discard");
    cx.run_until_parked();
    cx.update(|_, cx| assert!(preview.read(cx).pending(cx)));
    assert_eq!(std::fs::read_to_string(path).unwrap(), SINE);
}

use crate::test_support::TARGETS;

pub(super) fn open_nested_timeline(view: &mut VisualTestContext) {
    let position = view.debug_bounds("timeline-block-0-0-1").unwrap().center();
    let modifiers = Modifiers::default();
    view.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position,
        modifiers,
        click_count: 2,
        first_mouse: false,
    });
    view.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Left,
        position,
        modifiers,
        click_count: 2,
    });
    view.run_until_parked();
}

fn click_timeline(view: &mut VisualTestContext, id: &'static str) {
    let bounds = view.debug_bounds(id).unwrap();
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

pub(super) fn click_first_phrase(view: &mut VisualTestContext) {
    click_timeline(view, "timeline-block-0-0-0");
}

#[gpui::test]
fn nested_score_selection_tracks_layout_and_protects_edits(cx: &mut TestAppContext) {
    use crate::project::{Command, ProjectEditor};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("multi.blue");
    std::fs::write(&path, TARGETS).unwrap();
    let input =
        crate::parse_input(["--edit-project".into(), path.clone().into_os_string()].into_iter())
            .unwrap();
    let (shell, cx) = open_input(cx, input);
    cx.run_until_parked();
    let preview = cx.update(|_, cx| {
        let super::Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    let score = |cx: &gpui::App| preview.read(cx).draft.as_ref().unwrap().score.clone();
    for rem in [14., 18.] {
        cx.update(|window, cx| {
            gpui::component::Theme::global_mut(cx).font_size = px(rem);
            window.refresh();
        });
        cx.run_until_parked();
        open_nested_timeline(cx);
        click_first_phrase(cx);
        cx.update(|_, cx| assert_eq!(score(cx).read(cx).value().as_ref(), "i1 0 2 550 0.2"));
        click_timeline(cx, "timeline-back");
        click_first_phrase(cx);
        cx.update(|_, cx| assert_eq!(score(cx).read(cx).value().as_ref(), "i1 0 2 440 0.2"));
    }
    open_nested_timeline(cx);
    click_first_phrase(cx);
    let edit = |cx: &mut VisualTestContext, value: &'static str| {
        cx.update(|window, cx| {
            score(cx).update(cx, |e, cx| {
                e.set_value(value, window, cx);
                e.focus(window, cx);
            })
        });
        cx.run_until_parked();
    };
    let answer = |cx: &mut VisualTestContext, choice: &str| {
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer(choice);
        cx.run_until_parked();
    };
    edit(cx, "draft");
    click_timeline(cx, "timeline-back");
    click_first_phrase(cx);
    answer(cx, "Cancel");
    cx.update(|window, cx| {
        assert!(score(cx).focus_handle(cx).is_focused(window));
        assert_eq!(score(cx).read(cx).value().as_ref(), "draft");
        assert!(preview.read(cx).history().unwrap().undo_label().is_none());
    });
    click_first_phrase(cx);
    edit(cx, "later");
    answer(cx, "Discard");
    cx.update(|_, cx| assert_eq!(score(cx).read(cx).value().as_ref(), "later"));
    click_first_phrase(cx);
    answer(cx, "Discard");
    open_nested_timeline(cx);
    click_first_phrase(cx);
    cx.update(|_, cx| assert_eq!(score(cx).read(cx).value().as_ref(), "i1 0 2 550 0.2"));
    edit(cx, "i1 0 2 660 0.2");
    click_timeline(cx, "timeline-back");
    click_first_phrase(cx);
    answer(cx, "Apply");
    cx.update(|window, cx| {
        assert_eq!(score(cx).read(cx).value().as_ref(), "i1 0 2 440 0.2");
        let generated = preview.read(cx).csd().unwrap();
        assert!(generated.contains("660"));
        let dirty = |cx: &gpui::App| preview.read(cx).history().unwrap().dirty();
        assert!(dirty(cx));
        shell.update(cx, |s, cx| {
            s.project_command(Command::Undo, window, cx);
            assert!(!dirty(cx));
            assert!(preview.read(cx).csd().unwrap().contains("550"));
            s.project_command(Command::Redo, window, cx);
            assert_eq!(preview.read(cx).csd(), Some(generated.clone()));
            std::fs::write(&path, "other").unwrap();
            s.project_command(Command::Save, window, cx);
            assert!(dirty(cx));
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "other");
            std::fs::write(&path, TARGETS).unwrap();
            s.project_command(Command::Save, window, cx);
            assert!(!dirty(cx));
        });
    });
    let reopened = ProjectEditor::open(path, true);
    let targets = reopened.history().unwrap().document().score_targets();
    assert_eq!(targets[0].text, "i1 0 2 440 0.2");
    assert_eq!(targets[1].text, "i1 0 2 660 0.2");
}

#[gpui::test]
fn title_history_and_save_work_without_instruments_or_a_renderable_score(cx: &mut TestAppContext) {
    use crate::project::{Command, ProjectEditor};
    let before = SINE.split_once("<arrangement>").unwrap().0;
    let after = SINE.split_once("</soundLayer>").unwrap().1;
    let xml = format!(
        r#"{before}<arrangement/><score><soundObject type="blue.soundObject.PolyObject">
        <soundLayer><soundObject type="blue.soundObject.LineObject">
        <line name="gain" min="0" max="1"><linePoint x="0" y="0.5"/></line>
        </soundObject><parameterId>level</parameterId></soundLayer>{after}"#
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lines.blue");
    std::fs::write(&path, &xml).unwrap();
    let ready = ProjectEditor::open(path.clone(), true);
    assert!(
        ready
            .csd()
            .as_deref()
            .is_some_and(|csd| csd.contains("gkgain"))
    );
    // A render error must not disable history or saving the rest of the project.
    let xml = xml.replace("name=\"gain\"", "name=\"bad name\"");
    std::fs::write(&path, &xml).unwrap();
    let (shell, cx) = open_input(
        cx,
        crate::Input::from(ProjectEditor::open(path.clone(), true)),
    );
    cx.run_until_parked();
    let preview = cx.update(|_, cx| {
        let super::Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    let state = |cx: &gpui::App| {
        let p = preview.read(cx);
        assert!(p.csd().is_none());
        assert!(
            p.diagnostics().join(" ").contains("control variable"),
            "{:?}",
            p.diagnostics()
        );
        let h = p.history().unwrap();
        assert!(h.document().score_targets().is_empty());
        let data = h.document().project().unwrap();
        assert!(data.view().arrangement_id.is_none() && data.view().instrument_text.is_none());
        (data.save_xml(), h.dirty(), h.undo_label())
    };
    cx.dispatch_action(crate::ShowProjectProperties);
    cx.run_until_parked();
    let title = cx.debug_bounds("project-properties-title").unwrap();
    cx.simulate_click(title.center(), Modifiers::default());
    cx.run_until_parked();
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    cx.simulate_input("New title");
    cx.run_until_parked();
    cx.update(|window, cx| {
        let original = state(cx);
        shell.update(cx, |s, cx| {
            s.project_command(Command::Apply, window, cx);
            let edited = state(cx);
            assert!(edited.1);
            assert_eq!(edited.2, Some("Rename project"));
            assert_eq!(
                edited.0,
                original
                    .0
                    .replace("Blue Projects Skill Example", "New title")
            );
            s.project_command(Command::Undo, window, cx);
            assert_eq!(state(cx), original);
            s.project_command(Command::Redo, window, cx);
            assert_eq!(state(cx), edited);
            assert_eq!(std::fs::read_to_string(&path).unwrap(), xml);
            s.project_command(Command::Save, window, cx);
            assert!(!state(cx).1);
            assert!(!s.player.read(cx).active());
            let reopened = ProjectEditor::open(path.clone(), true);
            let saved = reopened.history().unwrap();
            assert_eq!(saved.document().project().unwrap().save_xml(), edited.0);
        });
    });
}

#[gpui::test]
fn java_play_requires_opt_in_and_discards_stopped_or_edited_snapshots(cx: &mut TestAppContext) {
    use crate::project::Command;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trusted.blue");
    let xml = SINE.replace("</soundLayer>",r#"<soundObject type="blue.soundObject.PythonObject"><pythonCode>score = 'i1 0 2 440 0.2'</pythonCode></soundObject></soundLayer>"#);
    let xml = xml.replace(
        "</blueData>",
        "<mixer><enabled>true</enabled><enableMeters>true</enableMeters></mixer></blueData>",
    );
    std::fs::write(&path, &xml).unwrap();
    let input = crate::parse_input(
        [
            "--java-jar".into(),
            dir.path().join("missing.jar").into_os_string(),
            "--edit-project".into(),
            path.clone().into_os_string(),
        ]
        .into_iter(),
    )
    .unwrap();
    let (shell, cx) = open_input(cx, input);
    cx.run_until_parked();
    cx.update(|window, cx| assert!(window.is_action_available(&crate::ToggleCsd, cx)));
    let preview = cx.update(|_, cx| {
        let super::Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        assert!(p.read(cx).java_enabled());
        assert!(p.read(cx).diagnostics().is_empty());
        assert!(p.read(cx).csd().is_none());
        assert_eq!(shell.read(cx).player.read(cx).status(), "Ready");
        p.clone()
    });
    cx.update(|window, cx| {
        let score = preview.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |s, cx| s.set_value("i1 0 2 880 0.2", window, cx));
        let (_, doc) = preview.read(cx).host_snapshot().unwrap();
        assert_eq!(doc.realtime_meter_dimensions(), Some((1, 2)));
        assert_eq!(doc.project().unwrap().view().score_text, "i1 0 2 440 0.2");
        shell.update(cx, |s, cx| {
            s.toggle_csd(window, cx);
            assert!(s.player.read(cx).active());
            s.toggle_csd(window, cx);
            assert!(!s.player.read(cx).active());
            // An edit keeps the preparation. Only Stop ends it.
            for cmd in [Command::Apply, Command::Undo, Command::Redo] {
                s.toggle_csd(window, cx);
                assert!(s.player.read(cx).active());
                s.project_command(cmd, window, cx);
                assert!(s.player.read(cx).active());
                s.toggle_csd(window, cx);
                assert!(!s.player.read(cx).active());
            }
        });
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(shell.read(cx).player.read(cx).status(), "Stopped");
        assert!(preview.read(cx).diagnostics().is_empty());
        let (_, doc) = preview.read(cx).host_snapshot().unwrap();
        assert_eq!(doc.project().unwrap().view().score_text, "i1 0 2 880 0.2");
    });
    click_transport(cx, "blue-play");
    cx.run_until_parked();
    assert!(cx.debug_bounds("output-status").is_some());
    cx.update(|_, cx| {
        let player = shell.read(cx).player.read(cx);
        assert!(player.failed && !player.active());
        assert!(player.messages().contains("Cannot open Java helper"));
        assert!(preview.read(cx).csd().is_none());
        assert!(
            preview
                .read(cx)
                .diagnostics()
                .join(" ")
                .contains("missing.jar")
        );
    });
    assert_eq!(std::fs::read_to_string(path).unwrap(), xml);
}

#[gpui::test]
fn a_script_without_java_opt_in_never_starts_playback(cx: &mut TestAppContext) {
    let xml = SINE.replace("GenericScore", "PythonObject").replace(
        "<score>i1 0 2 440 0.2</score>",
        "<pythonCode>score = 'i1 0 2 440 0.2'</pythonCode>",
    );
    let (dir, input) = project_input(&xml);
    // Reach the permission prompt even on systems without Java or the helper.
    let jar = dir.path().join("blue-java.jar");
    cx.update(|cx| cx.set_global(crate::script_permission::TestRuntime(Ok(jar))));
    let (shell, cx) = open_input(cx, input);
    cx.run_until_parked();
    click_transport(cx, "blue-play");
    cx.run_until_parked();
    assert!(cx.debug_bounds("scripts-once").is_some());
    cx.update(|_, cx| assert!(!shell.read(cx).player.read(cx).active()));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(!gpui_kit::component::WindowExt::has_active_dialog(
            window, cx
        ));
        let player = shell.read(cx).player.read(cx);
        assert!(!player.active() && !player.failed);
        assert!(
            player.messages().contains("Scripts were not allowed"),
            "{}",
            player.messages()
        );
    });
}

#[gpui::test]
fn editable_project_prepares_the_committed_curve_and_range_with_meters_off(
    cx: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("automation.blue");
    let xml = include_str!("../../../../rust/fixtures/automation-gain.blue")
        .replace("automationEnabled=\"false\"", "automationEnabled=\"true\"")
        .replace(
            "<score>\n    <soundObject",
            "<score><timeContext><tempoMap><enabled>true</enabled>\
             <tempoPoint beat=\"0\" tempo=\"120\"/>\
             </tempoMap></timeContext>\n    <soundObject",
        )
        .replace(
            "</blueData>",
            "<renderStartTime>3</renderStartTime><renderEndTime>5</renderEndTime>\
             <loopRendering>true</loopRendering></blueData>",
        );
    std::fs::write(&path, &xml).unwrap();
    let editor = crate::project::ProjectEditor::open(path.clone(), true);
    let (shell, cx) = open_input(cx, editor.into());
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(window.is_action_available(&crate::ToggleCsd, cx));
        shell.update(cx, |shell, cx| {
            let super::Playback::Project(project) = &shell.playback else {
                panic!("expected editable project");
            };
            let editor = project.read(cx);
            assert!(editor.history().is_some());
            let before = editor.csd().unwrap();
            assert_eq!(editor.transport().unwrap().patch.range.end, 5.);
            let captured = editor.playback_scope().unwrap();
            let token = shell.player.update(cx, |p, _| p.prepare());
            let snapshot = project.read(cx).playback_snapshot().unwrap();
            assert!(!snapshot.has_host());
            let completion = snapshot.compile(token.clone(), Default::default());
            let plan = completion.result.as_ref().unwrap().clone();
            assert!(completion.host_channels.is_none());
            let mut starts = 0;
            shell.finish_project_playback(
                &token,
                completion,
                window,
                cx,
                |_, started, scope, meters, _| {
                    starts += 1;
                    assert!(std::sync::Arc::ptr_eq(&started, &plan));
                    assert!(scope.matches_plan(&started));
                    assert_eq!(scope, &captured);
                    assert_eq!(scope.directory(), path.parent());
                    assert!(scope.looping());
                    assert!(meters.is_none());
                    assert!(started.playback.meter_binding_map.is_none());
                    assert_eq!(started.render_start, 3.);
                    assert_eq!(started.playhead(0.25), 3.5);
                    let gain = started
                        .controls
                        .iter()
                        .find(|control| control.parameter_id == "study-gain")
                        .unwrap();
                    assert!(gain.manual_locked);
                    assert_eq!(gain.value, -12.);
                    assert_eq!(gain.automation.as_ref().unwrap().points[1], (0.5, -18.));
                },
            );
            assert_eq!(starts, 1);
            assert_eq!(project.read(cx).csd(), Some(before));
            assert!(!project.read(cx).history().unwrap().dirty());
        });
    });
    assert_eq!(std::fs::read_to_string(path).unwrap(), xml);
}

#[gpui::test]
#[ignore = "requires BLUE_JAVA_JAR and companion pythonLib"]
fn authorized_java_compiles_an_editable_playback_snapshot(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("authorized.blue");
    let xml = SINE
        .replace(
            "GenericScore\"",
            "PythonObject\" onLoadProcessable=\"true\"",
        )
        .replace(
            "<score>i1 0 2 440 0.2</score>",
            "<pythonCode>counter = globals().get('counter', 0) + 1\n\
             score = 'i1 0 2 %d 0.2' % (counter * 275)</pythonCode>",
        );
    std::fs::write(&path, &xml).unwrap();
    let jar = std::env::var_os("BLUE_JAVA_JAR").expect("Set BLUE_JAVA_JAR to the helper JAR");
    let editor =
        crate::project::ProjectEditor::with_runtime(path.clone(), true, Some(jar.into()), None);
    let (shell, cx) = open_input(cx, editor.into());
    cx.run_until_parked();
    let snapshot = cx.update(|_, cx| {
        let super::Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project");
        };
        let editor = project.read(cx);
        assert!(editor.history().is_some());
        let (host, _) = editor.host_snapshot().unwrap();
        assert!(!host.javascript);
        assert!(host.audio_root.is_none());
        editor.playback_snapshot().unwrap()
    });
    let completion = snapshot.compile(Default::default(), Default::default());
    let plan = completion.result.unwrap();
    assert!(completion.scope.matches_plan(&plan));
    assert_eq!(completion.scope.directory(), path.parent());
    assert!(plan.playback.csd_text.contains("i1\t0.0\t2\t550\t0.2"));
    assert_eq!(std::fs::read_to_string(path).unwrap(), xml);
}

#[gpui::test]
fn readonly_java_retry_publishes_only_the_current_success(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("readonly.blue");
    std::fs::write(&path, SINE).unwrap();
    let input = crate::parse_input(
        [
            "--java-jar".into(),
            dir.path().join("absent.jar").into_os_string(),
            path.clone().into_os_string(),
        ]
        .into_iter(),
    )
    .unwrap();
    let (shell, cx) = open_input(cx, input);
    cx.run_until_parked();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let super::Playback::Project(preview) = &shell.playback else {
                panic!()
            };
            assert!(preview.read(cx).history().is_none());
            let snapshot = preview.read(cx).playback_snapshot().unwrap();
            let playback = snapshot.compile(Default::default(), Default::default());
            let plan = playback.result.unwrap();
            let completion = |result| PlaybackCompletion {
                scope: playback.scope.clone(),
                result,
                meter_layout: None,
                host_channels: Some(Default::default()),
                live: None,
                shared_score: None,
                mixer: None,
            };
            let prepare = |cx: &mut gpui::App| shell.player.update(cx, |p, _| p.prepare());
            let failed = prepare(cx);
            shell.finish_project_playback(
                &failed,
                completion(Err("Failed to start".into())),
                window,
                cx,
                |_, _, _, _, _| panic!("started on error"),
            );
            assert!(shell.player.read(cx).failed);
            let stale = prepare(cx);
            shell.player.update(cx, |p, _| p.stop());
            let retry = prepare(cx);
            shell.finish_project_playback(
                &stale,
                completion(Ok(plan.clone())),
                window,
                cx,
                |_, _, _, _, _| panic!("started stale audio"),
            );
            assert!(preview.read(cx).csd().is_none());
            let mut starts = 0;
            shell.finish_project_playback(
                &retry,
                completion(Ok(plan.clone())),
                window,
                cx,
                |_, started, scope, meters, _| {
                    assert!(std::sync::Arc::ptr_eq(&started, &plan));
                    assert_eq!(scope.directory(), path.parent());
                    assert!(meters.is_none());
                    starts += 1;
                },
            );
            assert_eq!(starts, 1);
            assert_eq!(
                preview.read(cx).csd().as_deref(),
                Some(plan.playback.csd_text.as_str())
            );
            assert!(preview.read(cx).diagnostics().is_empty());
        })
    });
}

#[gpui::test]
fn revised_project_rejects_even_the_current_playback_token(cx: &mut TestAppContext) {
    use crate::project::Command;
    let (shell, cx) = open_input(cx, crate::project::ProjectEditor::untitled().into());
    cx.run_until_parked();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let super::Playback::Project(project) = &shell.playback else {
                panic!("expected a project");
            };
            let token = shell.player.update(cx, |p, _| p.prepare());
            let snapshot = project.read(cx).playback_snapshot().unwrap();
            let completion = snapshot.compile(token.clone(), Default::default());
            assert!(completion.result.is_ok());
            let mut patch = project.read(cx).transport().unwrap().patch.clone();
            patch.range.looping = !patch.range.looping;
            project.update(cx, |p, cx| {
                // Leave the token current to exercise the completion's separate
                // scope guard.
                assert!(p.command(
                    Command::from(blue_data::project::ProjectOperation::Transport(patch)),
                    |_| {},
                    window,
                    cx,
                ));
            });
            assert!(shell.player.read(cx).active());
            let preview = project.read(cx).csd();
            shell.finish_project_playback(&token, completion, window, cx, |_, _, _, _, _| {
                panic!("started a superseded compile")
            });
            assert!(!shell.player.read(cx).active());
            assert_eq!(project.read(cx).csd(), preview);
        });
    });
}

#[gpui::test]
fn playback_menu_observes_state_and_respects_the_active_root(cx: &mut TestAppContext) {
    use super::transport::Cue;
    use crate::menus::PlaybackChecks;
    let profile = tempfile::tempdir().unwrap();
    cx.update(|cx| crate::settings::install_at(profile.path().join("settings.json"), cx));

    let (shell, cx) = open_input(cx, crate::project::ProjectEditor::untitled().into());
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let checks = |cx: &gpui::App| cx.global::<PlaybackChecks>().to_owned();
    cx.update(|window, cx| {
        assert!(window.is_window_active());
        assert!(checks(cx).follow);
        shell.update(cx, |shell, cx| {
            shell.toggle_follow(window, cx);
            shell.cue(Cue::Loop, window, cx);
        });
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(
            checks(cx),
            PlaybackChecks {
                follow: false,
                follow_on_start: true,
                looping: true
            }
        );
    });

    cx.deactivate_window();
    cx.update(|window, cx| shell.update(cx, |shell, cx| shell.toggle_follow(window, cx)));
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(!checks(cx).follow);
        window.activate_window();
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(checks(cx).follow);
        window.replace_root(cx, |window, cx| {
            let welcome = cx.new(|cx| crate::welcome::Welcome::new(window, cx));
            Root::new(welcome, window, cx)
        });
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert_eq!(checks(cx), PlaybackChecks::default());
        // Keep the detached workbench alive and deliver one of its notifications.
        let timeline = shell.read(cx).timeline.clone().unwrap();
        timeline.update(cx, |_, cx| cx.notify());
        assert!(window.is_window_active());
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(checks(cx), PlaybackChecks::default()));
}

#[gpui::test]
fn detached_workbench_cannot_start_audio_or_veto_close(cx: &mut TestAppContext) {
    let (shell, cx) = open_input(cx, crate::project::ProjectEditor::untitled().into());
    cx.run_until_parked();
    let (token, completion) = cx.update(|window, cx| {
        let shell = shell.read(cx);
        let super::Playback::Project(project) = &shell.playback else {
            panic!("expected project");
        };
        let project = project.clone();
        let player = shell.player.clone();
        let score = project.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |draft, cx| {
            draft.set_value("i1 0 1 550 0.2", window, cx)
        });
        assert!(project.read(cx).pending(cx));
        assert!(!project.update(cx, |p, cx| p.should_close(window, cx, |_| true)));
        let token = player.update(cx, |player, _| player.prepare());
        let snapshot = project.read(cx).playback_snapshot().unwrap();
        let completion = snapshot.compile(token.clone(), Default::default());
        assert!(completion.result.is_ok());
        (token, completion)
    });
    cx.update(|window, cx| {
        window.replace_root(cx, |window, cx| {
            let welcome = cx.new(|cx| crate::welcome::Welcome::new(window, cx));
            Root::new(welcome, window, cx)
        });
    });
    cx.run_until_parked();
    cx.simulate_prompt_answer("Discard");
    cx.run_until_parked();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.finish_project_playback(&token, completion, window, cx, |_, _, _, _, _| {
                panic!("detached shell started audio");
            });
            assert!(!shell.player.read(cx).active());
        });
    });
    assert!(token.load(std::sync::atomic::Ordering::Acquire));
    assert!(cx.simulate_close());
}

#[gpui::test]
fn discard_of_detached_source_preserves_the_replacement_window(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    cx.run_until_parked();
    cx.update(|window, cx| {
        let super::Playback::Editor(source, _) = &shell.read(cx).playback else {
            panic!("expected editable CSD");
        };
        let source = source.clone();
        let editor = source.read(cx).editor.clone();
        editor.update(cx, |state, cx| state.set_value("edited", window, cx));
        assert!(!source.update(cx, |s, cx| s.should_close(window, cx)));
        window.replace_root(cx, |window, cx| {
            let welcome = cx.new(|cx| crate::welcome::Welcome::new(window, cx));
            Root::new(welcome, window, cx)
        });
    });
    cx.run_until_parked();
    cx.simulate_prompt_answer("Discard");
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert_ne!(
            crate::window_content_id(window, cx),
            Some(shell.entity_id())
        );
    });
    assert!(cx.simulate_close());
}

#[gpui::test]
fn detached_project_panel_matrix_returns_to_the_same_group_after_restart(cx: &mut TestAppContext) {
    use super::{Playback, origin::Origin, preferences::storage, registry::PanelKey};
    use crate::{Input, project::ProjectEditor, test_support};

    test_support::init(cx);
    let mut count = 0;
    for key in PanelKey::ALL {
        if matches!(
            key,
            PanelKey::Source | PanelKey::Generated | PanelKey::LibraryItem
        ) {
            continue;
        }
        count += 1;
        cx.update(|cx| storage::install(cx, None));
        let (shell, mut main) = test_support::open(cx, Input::from(ProjectEditor::untitled()));
        main.update(|w, cx| w.dispatch_action(key.action(), cx));
        main.run_until_parked();
        let state = |s: &Workbench, cx: &gpui::App| {
            let Playback::Project(p) = &s.playback else {
                unreachable!()
            };
            let p = p.read(cx);
            assert!(!p.pending(cx), "{key:?}");
            assert!(!p.history().unwrap().dirty(), "{key:?}");
            assert_eq!(
                s.panes().filter(|pane| pane.read(cx).key == key).count(),
                1,
                "{key:?}"
            );
            let id = s.pane_for(key, cx).unwrap().entity_id().into();
            let area = s.area.read(cx);
            let origin =
                Origin::capture(area, id).unwrap_or_else(|| panic!("missing docked {key:?}"));
            assert_eq!(origin.active, id, "{key:?}");
            let keys = origin
                .peers
                .iter()
                .map(|peer| s.pane_by_id(*peer).unwrap().read(cx).key)
                .collect::<Vec<_>>();
            (
                origin.slot.placement,
                origin.slot.index,
                keys,
                area.dock_size(origin.slot.placement),
            )
        };
        let expected = cx.read(|cx| state(shell.read(cx), cx));
        main.update(|w, cx| {
            shell.update(cx, |s, cx| {
                let id = s.pane_for(key, cx).unwrap().entity_id().into();
                s.float_panels(id, false, w, cx);
            })
        });
        main.run_until_parked();
        main.update(|w, cx| w.dispatch_action(key.action(), cx));
        main.run_until_parked();
        cx.read(|cx| {
            let s = shell.read(cx);
            let id = s.pane_for(key, cx).unwrap().entity_id().into();
            assert_eq!(cx.windows().len(), 2, "{key:?}");
            assert!(Origin::capture(s.area.read(cx), id).is_none(), "{key:?}");
            let (_, area) = s.frames.host(id).unwrap();
            assert_eq!(
                Origin::capture(area.read(cx), id).unwrap().active,
                id,
                "{key:?}"
            );
        });
        main.update(|w, _| w.remove_window());
        cx.run_until_parked();
        assert!(cx.read(|cx| cx.windows().is_empty()), "{key:?}");

        let (restored, mut main) = test_support::open(cx, Input::from(ProjectEditor::untitled()));
        main.update(|w, cx| {
            restored.update(cx, |s, cx| {
                let id = s.pane_for(key, cx).unwrap().entity_id().into();
                assert!(s.frames.host(id).is_some(), "missing restored {key:?}");
                s.dock_floating(id, false, w, cx);
            })
        });
        main.run_until_parked();
        cx.read(|cx| {
            assert_eq!(cx.windows().len(), 1, "{key:?}");
            assert_eq!(state(restored.read(cx), cx), expected, "{key:?}");
        });
        main.update(|w, _| w.remove_window());
        cx.run_until_parked();
    }
    assert_eq!(count, 26);
}
