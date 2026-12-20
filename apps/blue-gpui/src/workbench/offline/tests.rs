mod authoring;

use super::{Export, Job, Playback, ProjectDocument, ProjectProperties};
use crate::test_support::{SINE, open_score};
use gpui_kit::{self as gpui, TestAppContext};
use std::{
    fs, thread,
    time::{Duration, Instant},
};

#[test]
fn offline_paths_honor_project_settings_and_use_explicit_names_for_unsaved_projects() {
    let mut document = ProjectDocument::default();
    assert!(document.load_xml(SINE, "study.blue", "paths").ok);
    let properties = ProjectProperties {
        filename: "stems/first cut".into(),
        ..document.project_properties().unwrap()
    };
    let root = tempfile::tempdir().unwrap();
    let wave = Export::Wave;
    let configured = wave.configured(&properties, Some(root.path())).unwrap();
    assert_eq!(
        wave.destination(configured).unwrap(),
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
    assert_eq!(wave.suggested_name(&properties, None), "first cut.wav");
    assert_eq!(
        Export::Csd.suggested_name(&properties, Some(&root.path().join("study.movement.blue"))),
        "study.movement.csd"
    );
    assert!(wave.destination(root.path().join("other.csd")).is_err());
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

#[test]
#[ignore = "requires Blue Engine with Csound 7; writes disposable WAV only"]
fn real_offline_wave_has_disk_sample_rate_pitch_and_silence() {
    let xml = SINE
        .replace("<diskSampleRate>44100", "<diskSampleRate>32000")
        .replace(
            "<csoundBeats>2</csoundBeats>",
            "<csoundBeats>1.5</csoundBeats>",
        )
        .replace("i1 0 2 440 0.2", "i1 0.25 0.5 440 0.2\ni1 1 0.5 660 0.2");
    let mut document = ProjectDocument::default();
    assert!(document.load_xml(&xml, "study.blue", "disk-render").ok);
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("Rendered stereo.wav");
    let job = Job::default();
    let result = job.run(
        Export::Wave,
        &path,
        false,
        Some(root.path()),
        &document,
        blue_host::Options::default(),
    );
    let log = job.log.lock().unwrap().snapshot();
    assert_eq!(
        result.unwrap_or_else(|error| panic!("{error}\n{log:?}")),
        path.canonicalize().unwrap()
    );

    let (rate, samples) = stereo_pcm16(&fs::read(&path).unwrap());
    assert_eq!(rate, 32_000);
    assert!(
        (47_995..=48_005).contains(&samples.len()),
        "{}",
        samples.len()
    );
    for gap in [0..7500, 24_500..31_500] {
        assert!(samples[gap].iter().all(|sample| sample.abs() <= 1));
    }
    for (section, expected) in [(9600..22_400, 176), (33_600..46_400, 264)] {
        let crosses = samples[section]
            .windows(2)
            .filter(|pair| pair[0] <= 0 && pair[1] > 0)
            .count();
        assert!(
            crosses.abs_diff(expected) <= 1,
            "Expected {expected} upward crossings, got {crosses}"
        );
    }
}

fn stereo_pcm16(wav: &[u8]) -> (u32, Vec<i16>) {
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    let field = |start| u32::from_le_bytes(wav[start..start + 4].try_into().unwrap());
    let mut chunk = 12;
    let mut format = None;
    let data = loop {
        let end = chunk + 8 + field(chunk + 4) as usize;
        match &wav[chunk..chunk + 4] {
            b"fmt " => format = Some(chunk + 8),
            b"data" => break &wav[chunk + 8..end],
            _ => {}
        }
        chunk = end + end % 2;
    };
    let format = format.unwrap();
    assert_eq!(&wav[format + 2..format + 4], &2_u16.to_le_bytes());
    let rate = field(format + 4);
    assert_eq!(&wav[format + 14..format + 16], &16_u16.to_le_bytes());
    let samples = data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|frame| {
            let left = i16::from_le_bytes([frame[0], frame[1]]);
            assert_eq!(left, i16::from_le_bytes([frame[2], frame[3]]));
            left
        })
        .collect::<Vec<_>>();
    (rate, samples)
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
            Export::Csd,
            destination,
            false,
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
            Export::Wave,
            &existing,
            true,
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
