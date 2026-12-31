//! Program Settings' disk format, override planning and the Open command.
use super::super::{Completed, Export, Job, Run, Workbench, WorkerResult, Workers};
use super::{DiskOutput, ProjectDocument, ProjectProperties, target};
use crate::{
    engine::offline::{
        Destination,
        command::{Container, SampleFormat},
    },
    settings::install_disk_output,
    test_support::{SINE, open_score},
    workbench::docking_test::click_transport,
};
use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext};
use std::{
    path::Path,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

fn properties() -> ProjectProperties {
    let mut document = ProjectDocument::default();
    assert!(document.load_xml(SINE, "study.blue", "disk").ok);
    document.project_properties().unwrap()
}

#[test]
fn extension_and_settings_select_the_container() {
    let document = {
        let mut document = ProjectDocument::default();
        assert!(document.load_xml(SINE, "study.blue", "disk").ok);
        document
    };
    let root = tempfile::tempdir().unwrap();
    let container = |export, name: &str| {
        let target = target(export, &root.path().join(name), &document);
        (
            target.path,
            target.plan.unwrap().resolved.unwrap().container,
        )
    };
    for export in [Export::Wave, Export::WaveAndOpen] {
        assert_eq!(container(export, "a.AIFF").1, Container::Aiff);
        assert_eq!(container(export, "a.flac").1, Container::Flac);
        assert_eq!(
            container(export, "a.take"),
            (root.path().join("a.take"), Container::Wav)
        );
    }
    let flac = DiskOutput {
        format: Container::Flac,
        ..Default::default()
    };
    let (path, format) = Export::Wave
        .destination(root.path().join("a"), &flac)
        .unwrap();
    assert_eq!(path, root.path().join("a.flac"));
    assert_eq!(format.unwrap().container, Container::Flac);
    let play = |name: &str| Export::WaveAndPlay.destination(root.path().join(name), &flac);
    assert_eq!(play("a").unwrap().0, root.path().join("a.wav"));
    assert!(play("a.flac").is_err());
}

#[test]
fn suggested_names_follow_the_configured_container() {
    let mut properties = properties();
    let flac = DiskOutput {
        format: Container::Flac,
        ..Default::default()
    };
    let path = Path::new("/projects/study.blue");
    let name = |export: Export, properties: &ProjectProperties| {
        export.suggested_name(properties, Some(path), &flac)
    };
    properties.filename.clear();
    assert_eq!(name(Export::Wave, &properties), "study.flac");
    assert_eq!(name(Export::WaveAndPlay, &properties), "study.wav");
    properties.filename = "out/take.aiff".into();
    assert_eq!(name(Export::WaveAndOpen, &properties), "take.aiff");
    assert_eq!(name(Export::WaveAndPlay, &properties), "take.wav");
    assert_eq!(name(Export::Csd, &properties), "study.csd");
}

#[test]
fn complete_override_names_its_own_output() {
    let mut properties = properties();
    properties.disk_complete_override = true;
    properties.disk_advanced = "-W -o takes/a.wav".into();
    let directory = std::env::temp_dir();
    let target = Export::Wave
        .override_target(&properties, "", Some(&directory))
        .unwrap();
    assert_eq!(target.path, directory.join("takes/a.wav"));
    assert_eq!(target.plan.unwrap().args, ["-W"]);
    assert!(target.exists.unwrap().contains("-o"));
    assert!(
        Export::Wave
            .override_target(&properties, "", None)
            .is_err_and(|error| error.contains("Save the project"))
    );
    properties.disk_advanced.clear();
    let target = Export::WaveAndPlay
        .override_target(&properties, "csound -o legacy", Some(&directory))
        .unwrap();
    assert_eq!(target.path, directory.join("legacy.wav"));
}

#[test]
fn vorbis_allows_choosing_ogg_but_rejects_wav_and_play() {
    let mut properties = properties();
    properties.ask_on_render = true;
    properties.disk_advanced = "--format=vorbis".into();
    let disk = DiskOutput::default();
    let dir = tempfile::tempdir().unwrap();
    for export in [Export::Wave, Export::WaveAndOpen] {
        export.preflight(&disk, &properties).unwrap();
        let target = export
            .target(dir.path().join("take.ogg"), &disk, &properties)
            .unwrap();
        let format = target.plan.unwrap().resolved.unwrap();
        assert_eq!(format.container, Container::Ogg);
        assert_eq!(format.sample, None);
        assert!(
            export
                .target(dir.path().join("take.wav"), &disk, &properties)
                .is_err_and(|error| error.contains("Vorbis output requires OGG"))
        );
    }
    assert!(Export::WaveAndPlay.preflight(&disk, &properties).is_err());
}

#[gpui::test]
fn default_wav_render_reaches_the_picker_and_cancels_without_a_worker(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    cx.update(|cx| install_disk_output(DiskOutput::default(), cx));
    view.dispatch_action(crate::RenderToDisk);
    view.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    view.run_until_parked();
    cx.read(|cx| {
        assert!(!shell.read(cx).picking);
        assert!(shell.read(cx).offline.is_none());
        assert!(cx.global::<Workers>().active.is_empty());
    });
}

#[gpui::test]
fn refusals_appear_before_the_picker_and_the_engine(cx: &mut TestAppContext) {
    let alaw = DiskOutput {
        sample: SampleFormat::Alaw,
        ..Default::default()
    };
    let quoted = SINE.replace(
        "<diskSampleRate>",
        "<diskAdvancedSettings>\"open</diskAdvancedSettings><diskSampleRate>",
    );
    let overridden = SINE.replace(
        "<diskSampleRate>",
        "<diskCompleteOverride>true</diskCompleteOverride><diskAdvancedSettings>-W</diskAdvancedSettings><diskSampleRate>",
    );
    for (xml, settings, export) in [
        (SINE.to_owned(), alaw, Export::WaveAndPlay),
        (quoted, DiskOutput::default(), Export::Wave),
        (overridden, DiskOutput::default(), Export::WaveAndOpen),
    ] {
        let (_dir, shell, mut view) = open_score(cx, &xml, true);
        view.update(|window, cx| {
            install_disk_output(settings.clone(), cx);
            shell.update(cx, |shell, cx| shell.export_project(export, window, cx));
        });
        view.run_until_parked();
        assert!(!cx.did_prompt_for_new_path(), "{xml}");
        cx.read(|cx| {
            assert!(shell.read(cx).offline.is_none());
            assert!(cx.global::<Workers>().active.is_empty());
        });
    }
}

/// Start an Open render whose worker has not yet reported publication.
fn start(
    shell: &Entity<Workbench>,
    view: &mut VisualTestContext,
    path: &Path,
    open_command: &str,
) -> mpsc::Sender<WorkerResult> {
    let (complete, result) = mpsc::channel();
    let worker = thread::spawn(move || result.recv_timeout(Duration::from_secs(5)).unwrap());
    let job = Arc::new(Job {
        open_command: open_command.into(),
        ..Job::default()
    });
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.show_export(
                Run {
                    title: Export::WaveAndOpen.title(),
                    path: path.to_owned(),
                    job,
                    worker,
                },
                window,
                cx,
            );
        });
    });
    view.run_until_parked();
    complete
}

fn publish(complete: &mpsc::Sender<WorkerResult>, path: &Path) {
    let done = Completed::Export {
        path: path.to_owned(),
        export: Export::WaveAndOpen,
    };
    assert!(complete.send(Ok(done)).is_ok());
}

/// Advance the app until `done`, allowing real worker threads and processes to run.
fn wait(view: &mut VisualTestContext, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done(view) {
        assert!(Instant::now() < deadline, "timed out");
        thread::sleep(Duration::from_millis(5));
        view.executor().advance_clock(Duration::from_millis(75));
        view.run_until_parked();
    }
}

fn finished(view: &mut VisualTestContext) -> bool {
    view.update(|_, cx| cx.global::<Workers>().active.is_empty())
}

#[cfg(unix)]
#[gpui::test]
fn open_command_runs_once_with_the_published_path(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = open_score(cx, SINE, true);
    let path = dir.path().join("Render with spaces.wav");
    std::fs::write(&path, b"audio").unwrap();
    let program = crate::test_support::script(
        &dir.path().join("editor"),
        "printf '[%s]\\n' \"$@\" >> \"$0.log\"",
    );
    let complete = start(
        &shell,
        &mut view,
        &path,
        &format!("'{}' $outfile", program.display()),
    );
    publish(&complete, &path);
    let log = dir.path().join("editor.log");
    wait(&mut view, |view| finished(view) && log.is_file());
    view.executor().advance_clock(Duration::from_secs(1));
    view.run_until_parked();
    thread::sleep(Duration::from_millis(100));
    assert_eq!(
        std::fs::read_to_string(log).unwrap(),
        format!("[{}]\n", path.display())
    );
    assert!(view.debug_bounds("offline-note").is_none());
    cx.read(|cx| assert!(cx.global::<Workers>().revealed_paths.is_empty()));
}

#[cfg(unix)]
#[gpui::test]
fn open_command_failures_are_reported_and_keep_the_file(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = open_score(cx, SINE, true);
    let path = dir.path().join("kept.wav");
    std::fs::write(&path, b"audio").unwrap();
    let failing = crate::test_support::script(&dir.path().join("fails"), "exit 2");
    for command in [
        "/no/such/program $outfile".to_owned(),
        format!("'{}'", failing.display()),
    ] {
        let complete = start(&shell, &mut view, &path, &command);
        publish(&complete, &path);
        wait(&mut view, |view| {
            view.debug_bounds("offline-note").is_some()
        });
        assert!(path.is_file());
        click_transport(&mut view, "offline-dismiss");
        cx.read(|cx| assert!(shell.read(cx).offline.is_none()));
    }
}

#[gpui::test]
fn failed_cancelled_and_early_dismissed_renders_launch_nothing(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = open_score(cx, SINE, true);
    let path = dir.path().join("excluded.wav");
    // Any launch of this program would add a note to the dialog.
    let command = "/no/such/program $outfile";

    let complete = start(&shell, &mut view, &path, command);
    assert!(complete.send(Err("Cancelled".into())).is_ok());
    wait(&mut view, finished);
    assert!(view.debug_bounds("offline-note").is_none());
    click_transport(&mut view, "offline-dismiss");

    let complete = start(&shell, &mut view, &path, command);
    let job = cx.read(|cx| shell.read(cx).offline.as_ref().unwrap().clone());
    Destination::new(&path)
        .unwrap()
        .export_csd("published", job.cancellation())
        .unwrap();
    // Dismissal before the completion reaches the app only cancels.
    click_transport(&mut view, "offline-dismiss");
    publish(&complete, &path);
    wait(&mut view, finished);
    assert!(path.is_file());
    assert!(view.debug_bounds("offline-note").is_none());
    cx.read(|cx| assert!(cx.global::<Workers>().revealed_paths.is_empty()));
}

#[gpui::test]
fn freeze_progress_cancel_waits_for_the_worker_before_dismissal(cx: &mut TestAppContext) {
    use blue_data::project::FreezeMode;
    let (dir, shell, mut view) = open_score(cx, SINE, true);
    let mut doc = ProjectDocument::default();
    let (_, rest) = SINE.split_once("<soundLayer name=\"Layer 1\">").unwrap();
    let (phrase, _) = rest.split_once("</soundLayer>").unwrap();
    let source = SINE.replace("</soundLayer>", &format!("{phrase}</soundLayer>"));
    assert!(doc.load_xml(&source, "freeze.blue", "test").ok);
    let items: Vec<_> = doc
        .score_targets()
        .into_iter()
        .map(|target| (target.id, FreezeMode::Freeze))
        .collect();
    assert_eq!(items.len(), 2);
    let job = Arc::new(Job::default());
    job.start_freeze(&doc, &items);
    job.staged_item(0);
    job.render_progress(1.25);
    view.simulate_resize(gpui::size(gpui::px(900.), gpui::px(420.)));
    view.run_until_parked();
    let probe = crate::style::probe::Probe::start();
    let (complete, result) = mpsc::channel();
    let worker = thread::spawn(move || result.recv_timeout(Duration::from_secs(5)).unwrap());
    let title = "Freeze/Unfreeze ScoreObjects";
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.show_offline(
                Run {
                    title,
                    path: dir.path().to_owned(),
                    job: job.clone(),
                    worker,
                },
                |_, _, _, _| panic!("cancelled batch cannot publish"),
                window,
                cx,
            );
        });
    });
    view.run_until_parked();
    view.update(|window, _| probe.assert_dialog(window, title, "freeze-item-status"));
    probe.assert_dialog_button(
        &mut view,
        "offline-dismiss",
        "Cancel",
        crate::style::palette::BRIGHT,
    );
    click_transport(&mut view, "offline-dismiss");
    assert!(job.cancellation().cancelled());
    assert!(
        job.cancellation()
            .compilation()
            .load(std::sync::atomic::Ordering::Acquire)
    );
    assert!(view.debug_bounds("offline-status").is_some());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds("offline-status").is_some());
    assert!(!finished(&mut view));
    assert!(complete.send(Err("Cancelled".into())).is_ok());
    wait(&mut view, finished);
    assert!(view.debug_bounds("offline-status").is_some());
    click_transport(&mut view, "offline-dismiss");
    cx.read(|cx| assert!(shell.read(cx).offline.is_none()));
}
