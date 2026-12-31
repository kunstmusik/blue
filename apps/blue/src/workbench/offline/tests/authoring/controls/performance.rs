//! Real engine checks on the same simulated desktop session as the authoring test.
use super::super::{
    MeterObservation, Workers, capture, directory_entries, finish_observing, verify_wave,
    wait_for_render_worker, wait_until,
};
use super::{
    Entity, TestAppContext, VisualTestContext, Workbench, click, fs, gpui, reopened, shortcut,
    workbench,
};
use std::{
    io::{self, Write},
    path::Path,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

fn perform(
    cx: &TestAppContext,
    view: &mut VisualTestContext,
    shell: &Entity<Workbench>,
    root: &Path,
) {
    // Bind both passes to paced null output before sending any transport input.
    let player = capture(shell, view, &root.join("first.pcm"));
    click(view, "blue-play");
    wait_until(view, "waiting for playback progress", || {
        cx.read(|cx| {
            let player = player.read(cx);
            assert!(
                player.active(),
                "{}: {}",
                player.status(),
                player.messages()
            );
            player.elapsed().is_some_and(|elapsed| elapsed > 0.)
        })
    });
    click(view, "blue-stop");
    let retirement = cx.read(|cx| {
        let player = player.read(cx);
        assert!(!player.active());
        assert_eq!(player.status(), "Stopped");
        player.generation.clone()
    });
    wait_until(view, "stopped engine did not retire", || {
        assert!(!retirement.is_poisoned());
        retirement.try_lock().is_ok()
    });

    let replay = root.join("replay.pcm");
    assert_eq!(capture(shell, view, &replay), player);
    shortcut(view, "r");
    let mut metered = false;
    let (status, log, _) = finish_observing(&player, view, 3., |meters| match meters {
        MeterObservation::Unavailable { .. } => {}
        MeterObservation::Data(frame) => {
            metered |= frame.lanes.iter().any(|lane| lane.peak > 0.01);
        }
        other => panic!("Expected metered playback, got {other:?}"),
    });
    assert_eq!(status, "Finished", "{log}");
    assert!(metered, "No replay meter signal: {log}");
    let bytes = fs::read(replay).unwrap();
    assert!(bytes.len() > 16, "missing replay PCM");
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 44_100);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let (frames, remainder) = bytes[16..].as_chunks::<16>();
    assert!(remainder.is_empty());
    let mut peak = [0_f64; 2];
    for frame in frames {
        for (channel, sample) in peak.iter_mut().zip(frame.as_chunks::<8>().0) {
            let value = f64::from_le_bytes(*sample);
            assert!(value.is_finite());
            *channel = channel.max(value.abs());
        }
    }
    eprintln!(
        "Realtime replay, {} frames, channel peaks {peak:?}",
        frames.len()
    );
    assert!(peak.iter().all(|p| *p > 0.01), "replay peaks {peak:?}");
}

fn start_render(cx: &mut TestAppContext, view: &mut VisualTestContext, output: &Path) {
    shortcut(view, "shift-f9");
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(output.to_owned()));
    view.run_until_parked();
    assert!(view.debug_bounds("offline-status").is_some());
}

fn render_and_check(cx: &mut TestAppContext, view: &mut VisualTestContext, output: &Path) {
    start_render(cx, view, output);
    wait_until(view, "WAV publication timed out", || output.is_file());
    wait_for_render_worker(cx, view);
    assert!(cx.read(|cx| cx.global::<Workers>().failed.is_none()));
    verify_wave(&fs::read(output).unwrap());
    click(view, "offline-dismiss");
    assert!(view.debug_bounds("offline-status").is_none());
}

fn cancel_before_publication(cx: &mut TestAppContext, view: &mut VisualTestContext, output: &Path) {
    // Hold a real staged WAV before publication. Only the dialog can cancel it.
    let (ready, staged) = mpsc::channel();
    let (seen, cancelled) = mpsc::channel();
    cx.update(|cx| {
        cx.global_mut::<Workers>().before_wave_publication = Some(Box::new(move |cancel| {
            ready.send(()).map_err(io::Error::other)?;
            let deadline = Instant::now() + Duration::from_secs(10);
            while !cancel.cancelled() {
                if Instant::now() >= deadline {
                    return Err(io::Error::other("Cancel did not reach the render worker."));
                }
                thread::sleep(Duration::from_millis(1));
            }
            seen.send(()).map_err(io::Error::other)
        }));
    });
    let directory = output.parent().unwrap();
    let mut expected = directory_entries(directory);
    start_render(cx, view, output);
    wait_until(view, "second WAV did not reach publication", || {
        staged.try_recv().is_ok()
    });
    // Existing files are refused at the picker. Create a competing file after preflight.
    let sentinel = b"independent writer";
    fs::File::create_new(output)
        .unwrap()
        .write_all(sentinel)
        .unwrap();
    expected.push(output.file_name().unwrap().to_owned());
    expected.sort();
    click(view, "offline-dismiss");
    wait_for_render_worker(cx, view);
    assert_eq!(
        cx.update(|cx| cx.global_mut::<Workers>().failed.take())
            .as_deref(),
        Some("Cancelled")
    );
    cancelled
        .try_recv()
        .expect("worker did not observe cancellation");
    click(view, "offline-dismiss");
    assert!(view.debug_bounds("offline-status").is_none());
    assert_eq!(fs::read(output).unwrap(), sentinel);
    assert_eq!(directory_entries(directory), expected);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null playback and disposable WAV only"]
fn perform_ui_authored_composition(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = reopened(cx);
    let (owner, project) = workbench(&mut view);
    assert_eq!(owner, shell);
    let path = view.document_path().unwrap();
    let saved = fs::read(&path).unwrap();
    perform(cx, &mut view, &shell, dir.path());
    let outputs = dir.path().join("renders");
    fs::create_dir(&outputs).unwrap();
    let first = outputs.join("composition.wav");
    let second = outputs.join("competing.wav");
    render_and_check(cx, &mut view, &first);
    let published = fs::read(&first).unwrap();
    // Leave a real edit on the redo stack. Neither cancellation nor
    // publishing the retry may consume it, dirty the document or save it.
    let check = |view: &mut VisualTestContext, tempo: bool| {
        assert_eq!(view.document_path().as_ref(), Some(&path));
        assert_eq!(workbench(view).1, project);
        assert_eq!(fs::read(&path).unwrap(), saved);
        view.update(|window, cx| {
            window.draw(cx).clear(cx);
            let toggle =
                gpui::base::test_support::find(window, &[], &"timeline-use-tempo".into()).unwrap();
            assert_eq!(toggle.label(), Some("Use Tempo"));
            assert!(toggle.visible() && !toggle.disabled().unwrap_or(false));
            assert_eq!(toggle.checked(), Some(tempo));
            let editor = project.read(cx);
            assert!(!editor.pending(cx));
            let history = editor.history().unwrap();
            assert_eq!(history.dirty(), !tempo);
            assert_eq!(
                history.undo_label(),
                (!tempo).then_some("Disable Tempo Map")
            );
            assert_eq!(history.redo_label(), tempo.then_some("Disable Tempo Map"));
            let doc = history.document();
            assert_eq!(doc.score_timing().unwrap().tempo_enabled, tempo);
            let xml = doc.project().unwrap().save_xml();
            assert_eq!(xml.as_bytes() == saved, tempo);
            (doc.revision(), xml)
        })
    };
    click(&mut view, "timeline-use-tempo");
    let (_, edited) = check(&mut view, false);
    shortcut(&mut view, "z");
    let clean = check(&mut view, true);
    cancel_before_publication(cx, &mut view, &second);
    assert_eq!(fs::read(&first).unwrap(), published);
    assert_eq!(check(&mut view, true), clean);
    shortcut(&mut view, "shift-z");
    assert_eq!(check(&mut view, false).1, edited);
    shortcut(&mut view, "z");
    let restored = check(&mut view, true);

    // Measure a newly published WAV at the restored tempo, then exercise
    // the history again through the focused workbench after dismissal.
    render_and_check(cx, &mut view, &outputs.join("retry.wav"));
    assert_eq!(check(&mut view, true), restored);
    shortcut(&mut view, "shift-z");
    assert_eq!(check(&mut view, false).1, edited);
    shortcut(&mut view, "z");
    check(&mut view, true);
    assert_eq!(fs::read(&first).unwrap(), published);
    assert_eq!(fs::read(&second).unwrap(), b"independent writer");
    assert_eq!(directory_entries(&outputs).len(), 3);
}
