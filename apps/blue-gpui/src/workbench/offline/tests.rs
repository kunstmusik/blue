mod authoring;
mod disk;
mod followup;
use crate::test_support::stereo_pcm16;

use super::{DiskOutput, Export, Job, Playback, ProjectDocument, ProjectProperties, Target};
use crate::test_support::{SINE, open_score};
use gpui_kit::{self as gpui, TestAppContext};
use std::{
    fs, thread,
    time::{Duration, Instant},
};

#[test]
fn job_runs_bitmask_roundtrips_and_matches_revocations() {
    let job = Job::default();
    assert_eq!(job.runs(), [false; 4]);
    let flags = [false, true, true, false];
    job.set_runs(flags);
    assert_eq!(job.runs(), flags);
    assert!(crate::script_permission::overlaps_revoked(
        job.runs(),
        [false, false, true, false]
    ));
    assert!(!crate::script_permission::overlaps_revoked(
        job.runs(),
        [true, false, false, true]
    ));
    assert!(!job.cancellation().cancelled());
    job.cancel();
    assert!(job.cancellation().cancelled());
}

#[test]
fn offline_paths_honor_project_settings_and_use_explicit_names_for_unsaved_projects() {
    let mut document = ProjectDocument::default();
    assert!(document.load_xml(SINE, "study.blue", "paths").ok);
    let properties = ProjectProperties {
        filename: "stems/first cut".into(),
        ..document.project_properties().unwrap()
    };
    let root = tempfile::tempdir().unwrap();
    let disk = DiskOutput::default();
    let wave = Export::Wave;
    let configured = wave.configured(&properties, Some(root.path())).unwrap();
    assert_eq!(
        wave.destination(configured, &disk).unwrap().0,
        root.path().join("stems/first cut.wav")
    );
    assert!(wave.configured(&properties, None).is_none());
    assert!(
        wave.configured(
            &ProjectProperties {
                ask_on_render: true,
                ..properties.clone()
            },
            Some(root.path())
        )
        .is_none()
    );
    assert_eq!(
        wave.suggested_name(&properties, None, &disk),
        "first cut.wav"
    );
    assert_eq!(
        Export::Csd.suggested_name(
            &properties,
            Some(&root.path().join("study.movement.blue")),
            &disk
        ),
        "study.movement.csd"
    );
    assert!(
        Export::Csd
            .destination(root.path().join("other.wav"), &disk)
            .is_err()
    );
}

#[gpui::test]
fn offline_export_command_uses_the_picker_and_keeps_project_history_unchanged(
    cx: &mut TestAppContext,
) {
    let xml = SINE.replace("<diskSampleRate>44100", "<diskSampleRate>32000");
    let (dir, shell, mut view) = open_score(cx, &xml, true);

    view.dispatch_action(crate::ExportGeneratedCsd);
    view.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    view.run_until_parked();
    assert!(view.debug_bounds("offline-status").is_none());

    view.dispatch_action(crate::ExportGeneratedCsd);
    view.run_until_parked();
    let path = dir.path().join("Generated");
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    view.run_until_parked();
    let path = path.with_extension("csd");
    let stop = Instant::now() + Duration::from_secs(3);
    while !path.is_file() && Instant::now() < stop {
        thread::sleep(Duration::from_millis(10));
        view.run_until_parked();
    }

    let csd = fs::read_to_string(&path).unwrap();
    assert!(csd.contains("sr=32000"));
    assert!(csd.contains("440"));
    assert_eq!(
        fs::read_to_string(dir.path().join("score.blue")).unwrap(),
        xml
    );
    view.update(|_, cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        let history = p.read(cx).history().unwrap();
        assert!(!history.dirty());
        assert!(history.undo_label().is_none());
    });
}

/// The checked target of an explicitly chosen path with default settings.
fn target(export: Export, path: &std::path::Path, document: &ProjectDocument) -> Target {
    export
        .target(
            path.to_owned(),
            &DiskOutput::default(),
            &document.project_properties().unwrap(),
        )
        .unwrap()
}

fn two_tone_disk_score() -> String {
    SINE.replace("<diskSampleRate>44100", "<diskSampleRate>32000")
        .replace(
            "<csoundBeats>2</csoundBeats>",
            "<csoundBeats>1.5</csoundBeats>",
        )
        .replace("i1 0 2 440 0.2", "i1 0.25 0.5 440 0.2\ni1 1 0.5 660 0.2")
}

#[test]
#[ignore = "requires Blue Engine with Csound 7; writes disposable WAV only"]
fn real_offline_wave_has_disk_sample_rate_pitch_and_silence() {
    let xml = two_tone_disk_score();
    let mut document = ProjectDocument::default();
    assert!(document.load_xml(&xml, "study.blue", "disk-render").ok);
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("Rendered stereo.wav");
    let job = Job::default();
    let result = job.run(
        &target(Export::Wave, &path, &document),
        Some(root.path()),
        &document,
        blue_host::Options::default(),
    );
    let log = job.log.lock().unwrap().snapshot();
    assert_eq!(
        result.unwrap_or_else(|error| panic!("{error}\n{log:?}")),
        path.canonicalize().unwrap()
    );

    verify_two_tone_disk_wave(&fs::read(&path).unwrap());
}

fn verify_two_tone_disk_wave(wave: &[u8]) {
    let (rate, samples) = stereo_pcm16(wave);
    assert_eq!(rate, 32_000);
    assert!(
        (47_995..=48_005).contains(&samples.len()),
        "{}",
        samples.len()
    );
    for gap in [0..7500, 24_500..31_500] {
        assert!(samples[gap].iter().all(|sample| sample.unsigned_abs() <= 1));
    }
    for (section, expected) in [(9600..22_400, 176), (33_600..46_400, 264)] {
        let tone = &samples[section];
        assert!(tone.iter().any(|sample| sample.unsigned_abs() > 1000));
        let crosses = tone
            .windows(2)
            .filter(|pair| pair[0] <= 0 && pair[1] > 0)
            .count();
        assert!(
            crosses.abs_diff(expected) <= 1,
            "Expected {expected} upward crossings, got {crosses}"
        );
    }
}

#[cfg(unix)]
#[test]
fn offline_export_cannot_rebind_the_project_audio_root() {
    use crate::test_support::{TRACK_MEDIA, write_track_wave};
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("recordings");
    fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    write_track_wave(&root.join("source.wav"), 10, 20);
    let mut document = ProjectDocument::default();
    assert!(document.load_xml(TRACK_MEDIA, "study.blue", "tracks").ok);
    let options = blue_host::Options {
        audio_root: Some(root.clone()),
        ..Default::default()
    };
    let original = dir.path().join("first.csd");
    let render = |destination: &std::path::Path| {
        Job::default().run(
            &target(Export::Csd, destination, &document),
            Some(dir.path()),
            &document,
            options.clone(),
        )
    };
    assert!(render(&original).is_ok());
    let moved = dir.path().join("moved");
    fs::rename(&root, &moved).unwrap();
    symlink(&moved, &root).unwrap();
    let refused = dir.path().join("second.csd");
    let error = render(&refused).unwrap_err();
    assert!(error.contains("inside the audio root"), "{error}");
    assert!(!refused.exists());
}

#[test]
fn offline_configured_conflict_explains_how_to_use_the_picker() {
    let dir = tempfile::tempdir().unwrap();
    let existing = dir.path().join("existing.wav");
    fs::write(&existing, b"existing recording").unwrap();
    let error = Job::default()
        .run(
            &Target {
                export: Export::Wave,
                path: existing.clone(),
                plan: None,
                exists: Some("Enable Ask on Render."),
            },
            Some(dir.path()),
            &ProjectDocument::default(),
            blue_host::Options::default(),
        )
        .unwrap_err();
    assert!(error.contains("Ask on Render"), "{error}");
    assert_eq!(fs::read(&existing).unwrap(), b"existing recording");
}

#[gpui::test]
fn offline_quit_retains_worker_until_cleanup_after_the_last_window(cx: &mut TestAppContext) {
    use super::{Worker, WorkerStatus, Workers, install, quit};
    use gpui_kit::App;
    use std::sync::{Arc, mpsc};

    let staging = tempfile::tempdir().unwrap();
    let partial = staging.path().join("partial.wav");
    fs::write(&partial, b"partial output").unwrap();
    let job = Arc::new(Job::default());
    let running_job = job.clone();
    let (release, gate) = mpsc::channel();
    let thread = thread::spawn(move || {
        gate.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(running_job.cancel.cancelled());
        drop(staging);
        Err("cancelled fake worker".into())
    });
    cx.update(|cx| {
        install(cx);
        cx.global_mut::<Workers>().active.push(Worker {
            job: job.clone(),
            thread,
        });
        assert!(cx.windows().is_empty());
        quit(cx);
        assert!(cx.global::<Workers>().quit_waiting);
        assert!(matches!(
            cx.global_mut::<Workers>().poll(&job),
            WorkerStatus::Running
        ));
    });
    assert!(job.cancel.cancelled());
    assert!(partial.is_file());

    // The platform can also enter shutdown without the ordinary window path.
    // Its app-lifetime hook must join the worker after cancellation.
    cx.update(|cx| {
        cx.on_app_quit(move |_| {
            release.send(()).unwrap();
            async {}
        })
        .detach();
    });
    cx.update(App::shutdown);
    assert!(!partial.exists());
    cx.read(|cx| assert!(cx.global::<Workers>().active.is_empty()));
}

#[test]
#[ignore = "requires Blue Engine with Csound 7; writes disposable AIFF only"]
fn real_offline_aiff_is_valid_and_does_not_replace_existing_file() {
    let mut document = ProjectDocument::default();
    assert!(
        document
            .load_xml(&two_tone_disk_score(), "study.blue", "disk-render")
            .ok
    );
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("render.aiff");
    let job = Job::default();
    job.run(
        &target(Export::Wave, &path, &document),
        Some(root.path()),
        &document,
        blue_host::Options::default(),
    )
    .unwrap_or_else(|error| panic!("{error}\n{:?}", job.log.lock().unwrap().snapshot()));
    let original = fs::read(&path).unwrap();
    assert_eq!(&original[..4], b"FORM");
    let info = crate::engine::offline::validate_aiff(&fs::File::open(&path).unwrap()).unwrap();
    assert_eq!((info.channels, info.sample_rate), (2, 32000));
    assert!(
        Job::default()
            .run(
                &target(Export::Wave, &path, &document),
                Some(root.path()),
                &document,
                blue_host::Options::default()
            )
            .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), original);
}
