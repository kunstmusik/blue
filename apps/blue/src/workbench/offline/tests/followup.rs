use super::super::{Completed, Export, Job, Run, Workbench, WorkerResult, Workers};
use crate::{
    test_support::{SINE, open_score, write_track_wave},
    workbench::{PanelKey, audio_player::AudioFilePlayer, docking_test::click_transport},
};
use gpui_kit::{
    self as gpui, App, AppContext as _, Entity, TestAppContext, VisualTestContext,
    component::{WindowExt, dock::PanelId},
};
use std::{
    path::Path,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

fn start(
    shell: &Entity<Workbench>,
    view: &mut VisualTestContext,
    export: Export,
    path: &Path,
) -> mpsc::Sender<WorkerResult> {
    let probe = crate::style::probe::Probe::start();
    let (complete, result) = mpsc::channel();
    let worker = thread::spawn(move || result.recv_timeout(Duration::from_secs(5)).unwrap());
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.show_export(
                Run {
                    title: export.title(),
                    path: path.to_owned(),
                    job: Arc::new(Job::default()),
                    worker,
                },
                window,
                cx,
            );
        });
    });
    view.run_until_parked();
    view.update(|window, _| probe.assert_dialog(window, export.title(), "export-progress"));
    complete
}

fn wait_for_completion(cx: &TestAppContext, view: &mut VisualTestContext) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !cx.read(|cx| cx.global::<Workers>().active.is_empty()) {
        assert!(Instant::now() < deadline, "render worker did not complete");
        thread::yield_now();
        view.executor().advance_clock(Duration::from_millis(75));
        view.run_until_parked();
    }
    view.run_until_parked();
}

#[gpui::test]
fn render_and_csd_export_keep_cancel_visible_and_restore_focus_after_close(
    cx: &mut TestAppContext,
) {
    use crate::style::{palette, probe::Probe};

    let (dir, shell, mut view) = open_score(cx, SINE, true);
    view.simulate_resize(gpui::size(gpui::px(900.), gpui::px(420.)));
    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    let origin = view.update(|window, cx| window.focused(cx).unwrap());
    for (export, name, title) in [
        (Export::Wave, "test.wav", "Render to Disk"),
        (Export::Csd, "test.csd", "Generate CSD to File"),
    ] {
        let path = dir.path().join(name);
        let complete = start(&shell, &mut view, export, &path);
        let job = cx.read(|cx| shell.read(cx).offline.as_ref().unwrap().clone());
        let check_action = |view: &mut VisualTestContext, label| {
            let probe = Probe::start();
            view.update(|window, cx| {
                assert!(!origin.is_focused(window));
                window.refresh();
                window.draw(cx).clear(cx);
                probe.assert_dialog(window, title, "export-progress");
            });
            let button =
                probe.assert_dialog_button(view, "offline-dismiss", label, palette::BRIGHT);
            assert_ne!(button.disabled(), Some(true));
        };
        check_action(&mut view, "Cancel");
        crate::test_support::press_key(&mut view, "escape");
        assert!(job.cancellation().cancelled());
        view.update(|window, _| {
            let pending =
                gpui::base::test_support::find(window, &[], &"offline-dismiss".into()).unwrap();
            assert_eq!(pending.label(), Some("Cancel"));
            assert_eq!(pending.disabled(), Some(true));
        });
        assert!(complete.send(Err("Cancelled".into())).is_ok());
        wait_for_completion(cx, &mut view);
        check_action(&mut view, "Close");
        crate::test_support::press_key(&mut view, "escape");
        view.update(|window, cx| {
            assert!(!window.has_active_dialog(cx));
            assert!(origin.is_focused(window));
            assert!(shell.read(cx).offline.is_none());
        });
        assert!(!path.exists());
    }
}

#[gpui::test]
fn readonly_project_keeps_export_without_missing_audio_player(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, false);
    view.update(|window, cx| {
        shell.update(cx, |wb, cx| {
            assert!(wb.can_export_project(cx));
            assert!(!wb.can_render_and_play(cx));
            wb.render_and_play(window, cx);
            assert!(wb.offline.is_none());
            assert!(wb.can_export_project(cx));
        })
    });
}

#[gpui::test]
fn completed_render_reveals_one_published_path(cx: &mut TestAppContext) {
    use gpui::component::ActiveTheme;
    let (dir, shell, mut view) = open_score(cx, SINE, true);
    let _observe = cx.update(|cx| {
        cx.observe_new::<super::super::Status>(|status, _, _| {
            status.log = Some("Csound output".into());
        })
    });
    let path = dir.path().join("Render with spaces.wav");
    let export = Export::WaveAndOpen;
    let complete = start(&shell, &mut view, export, &path);
    let log_probe = crate::style::probe::Probe::start();
    view.update(|window, cx| {
        window.draw(cx).clear(cx);
        log_probe.assert_font(
            "export-log",
            crate::style::TextRole::Body,
            gpui::FontWeight::NORMAL,
            gpui::rgb(crate::style::palette::FOREGROUND).into(),
            cx.theme().mono_font_family.clone(),
        );
    });
    drop(log_probe);
    cx.read(|cx| assert!(cx.global::<Workers>().revealed_paths.is_empty()));
    write_track_wave(&path, 8192, -8192);
    assert!(
        complete
            .send(Ok(Completed::Export {
                path: path.clone(),
                export,
            }))
            .is_ok()
    );
    wait_for_completion(cx, &mut view);
    assert!(view.debug_bounds("offline-status").is_some());
    click_transport(&mut view, "offline-dismiss");
    view.executor().advance_clock(Duration::from_secs(1));
    view.run_until_parked();
    cx.read(|cx| assert_eq!(cx.global::<Workers>().revealed_paths, [path]));
}

fn audio_panel(shell: &Workbench, cx: &App) -> (PanelId, Entity<AudioFilePlayer>) {
    let pane = shell.pane_for(PanelKey::AudioPlayer, cx).unwrap();
    let audio = pane
        .read(cx)
        .content
        .clone()
        .downcast::<AudioFilePlayer>()
        .unwrap();
    (pane.entity_id().into(), audio)
}

#[gpui::test]
fn completed_play_render_dismisses_the_dialog_and_opens_the_origin_audio_player(
    cx: &mut TestAppContext,
) {
    let (dir, shell, mut view) = open_score(cx, SINE, true);
    let (_other_dir, other, mut other_view) = open_score(cx, SINE, true);
    let path = dir.path().join("Render with spaces.wav");
    let export = Export::WaveAndPlay;
    let (id, player, other_player) = cx.read(|cx| {
        let (id, player) = audio_panel(shell.read(cx), cx);
        let (_, other_player) = audio_panel(other.read(cx), cx);
        (id, player, other_player)
    });
    let complete = start(&shell, &mut view, export, &path);
    view.update(|window, cx| assert!(window.has_active_dialog(cx)));
    other_view.update(|window, _| window.activate_window());
    cx.read(|cx| assert_eq!(player.read(cx).requested_path(), None));

    // Simulate the output disappearing before the preview stages it. This
    // exercises the handoff without launching the physical audio engine.
    assert!(
        complete
            .send(Ok(Completed::Export {
                path: path.clone(),
                export,
            }))
            .is_ok()
    );
    wait_for_completion(cx, &mut view);
    view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    cx.read(|cx| {
        assert!(shell.read(cx).offline.is_none());
        assert!(shell.read(cx).active_panel(id, cx));
        assert_eq!(player.read(cx).requested_path(), Some(path.as_path()));
        assert_eq!(other_player.read(cx).requested_path(), None);
        assert!(cx.global::<Workers>().revealed_paths.is_empty());
    });
}

#[gpui::test]
fn failed_cancelled_and_retired_origin_renders_never_reveal_a_file(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = open_score(cx, SINE, true);
    let path = dir.path().join("Excluded.wav");
    let export = Export::WaveAndOpen;

    let complete = start(&shell, &mut view, export, &path);
    assert!(
        complete
            .send(Err("Could not publish render".into()))
            .is_ok()
    );
    wait_for_completion(cx, &mut view);
    cx.read(|cx| assert!(cx.global::<Workers>().revealed_paths.is_empty()));
    click_transport(&mut view, "offline-dismiss");

    let complete = start(&shell, &mut view, export, &path);
    // Publish before delivering the result to the app. A Cancel click now
    // keeps the published file and suppresses its still-pending reveal.
    let job = cx.read(|cx| shell.read(cx).offline.as_ref().unwrap().clone());
    let output = crate::engine::offline::Destination::new(&path)
        .unwrap()
        .export_csd("test publication", job.cancellation())
        .unwrap();
    click_transport(&mut view, "offline-dismiss");
    assert!(
        complete
            .send(Ok(Completed::Export {
                path: output,
                export,
            }))
            .is_ok()
    );
    wait_for_completion(cx, &mut view);
    assert!(path.is_file());
    cx.read(|cx| assert!(cx.global::<Workers>().revealed_paths.is_empty()));
    click_transport(&mut view, "offline-dismiss");

    let complete = start(&shell, &mut view, export, &path);
    view.update(|window, cx| {
        window.replace_root(cx, |window, cx| {
            let view = cx.new(|cx| crate::welcome::Welcome::new(window, cx));
            gpui::component::Root::new(crate::document_content(view, cx), window, cx)
        });
    });
    assert!(
        complete
            .send(Ok(Completed::Export { path, export }))
            .is_ok()
    );
    wait_for_completion(cx, &mut view);
    cx.read(|cx| assert!(cx.global::<Workers>().revealed_paths.is_empty()));
}
