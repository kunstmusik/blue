use super::*;
use crate::{
    Input,
    test_support::{self, drop_files, hover_files, write_track_wave},
    workbench::{
        file_drop::{
            PENDING, SCORE_CHANGED,
            tests::{drop_files_then, drop_files_then_edit, said},
        },
        library_transfer::{self, Transfer},
    },
};
use blue_data::project::{ProjectOperation, StructureEdit};
use blue_host::libraries::LibraryType;
use std::{fs, path::PathBuf};

const LANE: &str = "timeline-lane-0-0";

struct Study {
    _dir: tempfile::TempDir,
    _sources: tempfile::TempDir,
    root: PathBuf,
    file: PathBuf,
    recording: PathBuf,
    shell: Entity<Workbench>,
    project: Entity<ProjectEditor>,
}

/// A saved Track study and a recording outside its folder.
fn study(cx: &mut TestAppContext, copy: bool, grant: bool) -> (Study, VisualTestContext) {
    study_from(cx, copy, grant, "")
}

/// `settings` goes at the start of the Score element.
fn study_from(
    cx: &mut TestAppContext,
    copy: bool,
    grant: bool,
    settings: &str,
) -> (Study, VisualTestContext) {
    let dir = tempfile::tempdir().unwrap();
    let sources = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let file = root.join("study.blue");
    let recording = if copy {
        sources.path().join("Percussion.wav")
    } else {
        root.join("Percussion.wav")
    };
    write_track_wave(&recording, 3000, -2000);
    write_track_wave(&root.join("source.wav"), 100, 200);
    let mut xml = test_support::TRACK_MEDIA.to_owned();
    if copy {
        xml = xml.replace(
            "<projectProperties>",
            "<projectProperties><mediaFolder>media</mediaFolder><copyToMediaFileOnImport>true</copyToMediaFileOnImport>",
        );
    }
    let open = "<score trackLayerMuteSoloMode=\"audio\">";
    fs::write(&file, xml.replace(open, &format!("{open}{settings}"))).unwrap();
    test_support::init(cx);
    let (shell, view) = test_support::open(
        cx,
        Input::from(ProjectEditor::with_runtime(
            file.clone(),
            true,
            None,
            grant.then(|| root.clone()),
        )),
    );
    view.simulate_resize(size(px(1300.), px(920.)));
    view.run_until_parked();
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        project.clone()
    });
    let study = Study {
        _dir: dir,
        _sources: sources,
        root,
        file,
        recording,
        shell,
        project,
    };
    (study, view)
}

fn clips(study: &Study, cx: &TestAppContext) -> Vec<String> {
    cx.read(|cx| {
        study
            .project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[0]
            .layers[0]
            .clips
            .iter()
            .map(|clip| clip.media.path.clone())
            .collect()
    })
}

fn dirty(study: &Study, cx: &TestAppContext) -> bool {
    cx.read(|cx| study.project.read(cx).history().unwrap().dirty())
}

#[gpui::test]
fn recording_released_on_a_track_previews_then_adds_one_undoable_clip(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx, false, true);
    let before = clips(&study, cx);
    hover_files(&mut view, LANE, std::slice::from_ref(&study.recording));
    assert!(view.debug_bounds("score-file-ghost").is_some());
    assert!(view.debug_bounds("score-file-guide").is_some());
    view.simulate_event(gpui_kit::FileDropEvent::Exited);
    view.run_until_parked();
    assert!(view.debug_bounds("score-file-ghost").is_none());
    assert_eq!(clips(&study, cx), before);

    drop_files(&mut view, LANE, std::slice::from_ref(&study.recording));
    assert!(view.debug_bounds("score-file-ghost").is_none());
    let added = clips(&study, cx);
    assert_eq!(added.len(), 2);
    assert!(
        added.iter().any(|path| path.ends_with("Percussion.wav")),
        "{added:?}"
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(clips(&study, cx), before);
    assert!(!dirty(&study, cx));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(clips(&study, cx), added);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened =
        ProjectEditor::with_runtime(study.file.clone(), true, None, Some(study.root.clone()));
    assert_eq!(
        reopened
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[0]
            .layers[0]
            .clips
            .len(),
        2
    );
}

#[gpui::test]
fn dropped_recording_is_copied_and_no_longer_depends_on_its_source(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx, true, true);
    drop_files(&mut view, LANE, std::slice::from_ref(&study.recording));
    assert!(clips(&study, cx).contains(&"media/Percussion.wav".to_owned()));
    let original = fs::read(&study.recording).unwrap();
    fs::remove_file(&study.recording).unwrap();
    assert_eq!(
        fs::read(study.root.join("media/Percussion.wav")).unwrap(),
        original
    );
}

#[gpui::test]
fn refused_track_drops_change_neither_project_nor_media(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx, true, true);
    let before = clips(&study, cx);
    let text = study.root.join("notes.txt");
    fs::write(&text, "text").unwrap();
    let fake = study.root.join("fake.wav");
    fs::write(&fake, "not a recording").unwrap();
    let folder = study.root.join("takes.wav");
    fs::create_dir(&folder).unwrap();
    let cases: [(Vec<PathBuf>, &str); 4] = [
        (vec![text], "Drop a WAV recording"),
        (vec![fake], "Cannot use audio file"),
        (vec![folder], "not a folder"),
        (
            vec![study.recording.clone(), study.recording.clone()],
            "one file at a time",
        ),
    ];
    for (paths, message) in cases {
        drop_files(&mut view, LANE, &paths);
        said(&mut view, cx, message);
        assert_eq!(clips(&study, cx), before);
        assert!(!dirty(&study, cx));
        assert!(!study.root.join("media").exists());
    }
}

#[gpui::test]
fn track_drop_without_an_audio_folder_grant_is_refused(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx, false, false);
    drop_files(&mut view, LANE, std::slice::from_ref(&study.recording));
    assert!(cx.pending_prompt().is_some());
    assert_eq!(clips(&study, cx).len(), 1);
}

#[gpui::test]
fn a_project_change_or_cancel_during_the_copy_leaves_no_clip_or_file(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx, true, true);
    drop_files_then_edit(
        &mut view,
        &study.shell,
        LANE,
        std::slice::from_ref(&study.recording),
    );
    said(&mut view, cx, SCORE_CHANGED);
    assert_eq!(clips(&study, cx).len(), 1);
    assert!(!study.root.join("media").exists());

    let timeline = cx.read(|cx| study.shell.read(cx).timeline.clone().unwrap());
    let position = hover_files(&mut view, LANE, std::slice::from_ref(&study.recording));
    view.update(|window, cx| {
        window.dispatch_event(
            gpui_kit::InputEvent::to_platform_input(gpui_kit::FileDropEvent::Submit { position }),
            cx,
        );
        timeline.update(cx, |timeline, _| timeline.audio_picker.cancel());
    });
    view.run_until_parked();
    assert_eq!(clips(&study, cx).len(), 1);
    assert!(!study.root.join("media").exists());
}

#[gpui::test]
fn saved_sound_object_file_pastes_on_a_layer_and_other_xml_is_refused(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let block = "<soundObject type=\"blue.soundObject.GenericScore\"><name>Dropped</name><startTime>0</startTime><subjectiveDuration>2</subjectiveDuration><timeBehavior>2</timeBehavior><score>i1 0 1</score></soundObject>";
    let good = root.path().join("phrase.blueObject");
    fs::write(&good, block).unwrap();
    let bad = root.path().join("other.blueObject");
    fs::write(&bad, "<instrument/>").unwrap();
    // Sound objects belong on sound layers.
    let (_targets, _shell, project, mut view) = setup(cx, TARGETS);
    let count = |cx: &TestAppContext| {
        cx.read(|cx| {
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .score_targets()
                .len()
        })
    };
    let before = count(cx);
    let empty = root.path().join("empty.blueObject");
    fs::write(&empty, "").unwrap();
    for path in [bad, empty] {
        drop_files(&mut view, LANE, &[path]);
        said(&mut view, cx, "");
        assert_eq!(count(cx), before);
        assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    }
    drop_files_then_edit(&mut view, &_shell, LANE, std::slice::from_ref(&good));
    said(&mut view, cx, SCORE_CHANGED);
    assert_eq!(count(cx), before);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    drop_files(&mut view, LANE, std::slice::from_ref(&good));
    assert_eq!(count(cx), before + 1);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(count(cx), before);
}

#[gpui::test]
fn project_file_on_a_layer_opens_beside_the_current_one_without_grants(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx, false, true);
    let other = study.root.join("other.blue");
    fs::write(&other, test_support::SINE).unwrap();
    let windows = cx.update(|cx| cx.windows().len());
    drop_files(&mut view, LANE, std::slice::from_ref(&other));
    assert_eq!(cx.update(|cx| cx.windows().len()), windows);
    cx.simulate_prompt_answer("Open in New Window");
    view.run_until_parked();
    assert_eq!(cx.update(|cx| cx.windows().len()), windows + 1);
    cx.read(|cx| {
        assert_eq!(study.project.read(cx).path(), Some(study.file.as_path()));
    });
    assert!(!dirty(&study, cx));
    let opened = cx.update(|cx| cx.windows().pop().unwrap());
    gpui_kit::AppContext::update_window(cx, opened, |_, window, cx| {
        let root = window
            .root::<gpui_kit::component::Root>()
            .flatten()
            .unwrap();
        let shell = crate::window_content(root.read(cx), cx)
            .downcast::<Workbench>()
            .unwrap();
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        assert!(project.read(cx).track_audio_root().is_none());
        assert_eq!(
            project.read(cx).path(),
            Some(blue_host::conventional_path(&other).as_path())
        );
    })
    .unwrap();
}

#[gpui::test]
fn track_header_paste_assigns_a_library_instrument_as_one_step(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx, false, true);
    let name = |cx: &TestAppContext| {
        cx.read(|cx| {
            study
                .project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .keyed_score_timeline()[0]
                .layers[0]
                .instrument
                .clone()
        })
    };
    assert_eq!(name(cx), None);
    view.update(|_, cx| {
        library_transfer::copy(
            Transfer::detached(
                LibraryType::Instrument,
                "Voice".into(),
                "<instrument type=\"blue.orchestra.GenericInstrument\"><name>Voice</name><instrumentText>out a1</instrumentText></instrument>".into(),
            ),
            cx,
        )
    });
    let at = view
        .debug_bounds("timeline-instrument-0-0")
        .unwrap()
        .center();
    view.simulate_mouse_down(at, gpui_kit::MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(at, gpui_kit::MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    view.simulate_keystrokes("up enter");
    view.run_until_parked();
    assert_eq!(name(cx).as_deref(), Some("Voice"));
    // A BlueSynthBuilder, with its own interface and parameters, replaces it.
    let knobbed = r#"<instrument type="blue.orchestra.BlueSynthBuilder"><name>Knobbed</name>
        <instrumentText>aTone poscil 0.1, 440
outs aTone, aTone</instrumentText>
        <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup"/></graphicInterface>
        <parameterList/></instrument>"#;
    view.update(|_, cx| {
        library_transfer::copy(
            Transfer::detached(LibraryType::Instrument, "Knobbed".into(), knobbed.into()),
            cx,
        )
    });
    view.simulate_mouse_down(at, gpui_kit::MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(at, gpui_kit::MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    view.simulate_keystrokes("up enter");
    view.run_until_parked();
    assert_eq!(name(cx).as_deref(), Some("Knobbed"));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(name(cx), None);
}

#[cfg(unix)]
#[gpui::test]
fn linked_source_is_copied_by_content_beside_an_existing_name(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx, true, true);
    let media = study.root.join("media");
    fs::create_dir(&media).unwrap();
    fs::write(media.join("Linked.wav"), "keep me").unwrap();
    let link = study.recording.with_file_name("Linked.wav");
    std::os::unix::fs::symlink(&study.recording, &link).unwrap();
    drop_files(&mut view, LANE, std::slice::from_ref(&link));
    assert!(clips(&study, cx).contains(&"media/Linked-001.wav".to_owned()));
    assert_eq!(fs::read(media.join("Linked.wav")).unwrap(), b"keep me");
    let copy = media.join("Linked-001.wav");
    assert!(!fs::symlink_metadata(&copy).unwrap().is_symlink());
    assert_eq!(fs::read(copy).unwrap(), fs::read(&study.recording).unwrap());
}

#[gpui::test]
fn detached_score_window_takes_recordings_and_projects(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx, false, true);
    let id = cx.read(|cx| {
        study
            .shell
            .read(cx)
            .pane_for(crate::workbench::PanelKey::Score, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    view.update(|window, cx| {
        study
            .shell
            .update(cx, |shell, cx| shell.float_panels(id, false, window, cx))
    });
    view.run_until_parked();
    let handle = cx.read(|cx| study.shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(handle, cx);
    child.simulate_resize(size(px(900.), px(650.)));
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    drop_files(&mut child, LANE, std::slice::from_ref(&study.recording));
    assert_eq!(clips(&study, cx).len(), 2);

    let other = study.root.join("other.blue");
    fs::write(&other, test_support::SINE).unwrap();
    let windows = cx.update(|cx| cx.windows().len());
    drop_files(&mut child, LANE, std::slice::from_ref(&other));
    assert_eq!(cx.update(|cx| cx.windows().len()), windows);
    cx.simulate_prompt_answer("Open in New Window");
    view.run_until_parked();
    assert_eq!(cx.update(|cx| cx.windows().len()), windows + 1);
}

/// A 120 BPM Score, so the one second recording is two beats long.
fn timed(snap: bool) -> String {
    format!(
        "<timeState><snapEnabled>{snap}</snapEnabled><snapValue>BEAT</snapValue></timeState>\
         <timeContext><tempoMap><enabled>true</enabled><tempoPoint beat=\"0\" tempo=\"120\" curve=\"CONSTANT\"/></tempoMap></timeContext>"
    )
}

/// Pixels per beat, from the authored clip that starts at beat one.
fn scale(view: &mut VisualTestContext) -> f32 {
    let lane = view.debug_bounds(LANE).unwrap().left();
    let clip = view.debug_bounds("timeline-clip-0-0-0").unwrap().left();
    f32::from(clip - lane)
}

/// The start and duration in beats of the clip added to the fixture's one.
fn added_clip(study: &Study, cx: &TestAppContext) -> (f64, f64) {
    cx.read(|cx| {
        let document = study.project.read(cx).history().unwrap().document();
        let timeline = document.keyed_score_timeline();
        let clip = timeline[0].layers[0]
            .clips
            .iter()
            .find(|clip| clip.media.path != "source.wav")
            .unwrap();
        (clip.start_beat.unwrap(), clip.duration_beats.unwrap())
    })
}

fn place_at_pointer(cx: &mut TestAppContext, snap: bool) {
    let (study, mut view) = study_from(cx, false, true, &timed(snap));
    for change in ["none", "scroll", "zoom"] {
        match change {
            "scroll" => {
                let position = view.debug_bounds("timeline-clip-0-0-0").unwrap().center();
                let before = view.debug_bounds(LANE).unwrap().left();
                view.simulate_event(gpui_kit::ScrollEvent {
                    position,
                    delta: gpui_kit::ScrollDelta::Pixels(point(px(-130.), px(0.))),
                    ..Default::default()
                });
                view.run_until_parked();
                assert!(view.debug_bounds(LANE).unwrap().left() < before);
            }
            "zoom" => {
                let before = scale(&mut view);
                zoom_score(&mut view, true);
                assert!(scale(&mut view) > before);
            }
            _ => {}
        }
        let beat = scale(&mut view);
        let lane = view.debug_bounds(LANE).unwrap();
        // Half way through the fourth beat, which every view shows.
        let whole = 3.;
        let position = point(lane.left() + px(beat * (whole + 0.5)), lane.center().y);
        let expected = f64::from(whole) + if snap { 0. } else { 0.5 };

        view.simulate_event(gpui_kit::FileDropEvent::Entered {
            position,
            paths: gpui_kit::ExternalPaths([study.recording.clone()].into_iter().collect()),
        });
        view.simulate_event(gpui_kit::FileDropEvent::Pending { position });
        view.run_until_parked();
        let ghost = view.debug_bounds("score-file-ghost").unwrap();
        let left = lane.left() + px(beat * expected as f32);
        assert!(
            (ghost.left() - left).abs() < px(1.),
            "{change} {ghost:?} {left:?}"
        );
        // An external file is not measured while it hovers.
        assert!((f32::from(ghost.size.width) - 4. * beat).abs() < 1.);
        view.simulate_event(gpui_kit::FileDropEvent::Submit { position });
        view.run_until_parked();
        let (start, duration) = added_clip(&study, cx);
        assert!(
            (start - expected).abs() < 0.05,
            "{change} {start} {expected}"
        );
        assert!((duration - 2.).abs() < 1e-9, "{duration}");
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
}

#[gpui::test]
fn snapped_recording_lands_on_the_ghost_scrolled_and_zoomed(cx: &mut TestAppContext) {
    place_at_pointer(cx, true);
}

#[gpui::test]
fn unsnapped_recording_lands_under_the_pointer_scrolled_and_zoomed(cx: &mut TestAppContext) {
    place_at_pointer(cx, false);
}

#[gpui::test]
fn file_manager_drag_shows_the_recording_length_and_drops_it(cx: &mut TestAppContext) {
    let timing = timed(true).replace(
        "</tempoMap>",
        r#"<tempoPoint beat="4" tempo="60" curve="CONSTANT"/></tempoMap>"#,
    );
    let (study, mut view) = study_from(cx, false, true, &timing);
    let files = cx.read(|cx| {
        let shell = study.shell.read(cx);
        shell.media_tools.as_ref().unwrap().files().clone()
    });
    let home = study.root.clone();
    view.update(|window, cx| {
        files.update(cx, |files, _| files.use_home(home));
        study.shell.update(cx, |shell, cx| {
            shell.activate_panel(crate::workbench::PanelKey::FileManager, window, cx)
        });
    });
    view.run_until_parked();
    click(&mut view, "file-manager-row-Home");
    view.simulate_keystrokes("right");
    view.run_until_parked();
    let from = view
        .debug_bounds("file-manager-row-Percussion.wav")
        .unwrap()
        .center();
    let beat = scale(&mut view);
    let lane = view.debug_bounds(LANE).unwrap();
    let to = point(lane.left() + px(beat * 5.5), lane.center().y);
    let held = gpui_kit::MouseButton::Left;
    view.simulate_mouse_down(from, held, Modifiers::default());
    view.simulate_mouse_move(from + point(px(12.), px(0.)), held, Modifiers::default());
    view.simulate_mouse_move(to, held, Modifiers::default());
    view.simulate_mouse_move(to + point(px(1.), px(0.)), held, Modifiers::default());
    view.run_until_parked();
    let width = |view: &mut VisualTestContext| {
        f32::from(view.debug_bounds("score-file-ghost").unwrap().size.width)
    };
    // The measured callback lands after the tempo change. One second
    // at 60 BPM spans one beat, even though the project starts at 120.
    assert!((width(&mut view) - beat).abs() < 1.);
    // The cached measurement must follow the start, including a tempo
    // change inside the preview. At beat 3 one second spans 1.5 beats.
    let earlier = point(lane.left() + px(beat * 3.5), lane.center().y);
    view.simulate_mouse_move(earlier, held, Modifiers::default());
    view.run_until_parked();
    assert!((width(&mut view) - 1.5 * beat).abs() < 1.);
    view.simulate_mouse_move(to, held, Modifiers::default());
    view.run_until_parked();
    let timeline = cx.read(|cx| study.shell.read(cx).timeline.clone().unwrap());
    let stale = std::rc::Rc::new(blue_host::file_manager::Entry {
        path: study.recording.clone(),
        canonical: study.recording.canonicalize().unwrap(),
        kind: blue_host::file_manager::Kind::File,
    });
    view.update(|_, cx| {
        timeline.update(cx, |timeline, cx| timeline.measured(&stale, Some(30.), cx))
    });
    view.run_until_parked();
    assert!((width(&mut view) - beat).abs() < 1.);
    // Scroll after release but before the validation worker replies.
    // The old pointer now lies two beats farther into the score.
    view.update(|window, cx| {
        let release = gpui_kit::MouseUpEvent {
            position: to,
            button: held,
            click_count: 1,
            ..Default::default()
        };
        window.dispatch_event(gpui_kit::InputEvent::to_platform_input(release), cx);
        assert!(!cx.has_active_drag());
        timeline.update(cx, |timeline, cx| {
            let before = timeline.scroll.offset();
            timeline
                .scroll
                .set_offset(before - point(px(2. * beat), px(0.)));
            assert!(timeline.scroll.offset().x < before.x);
            cx.notify();
        });
    });
    view.run_until_parked();
    assert_eq!(added_clip(&study, cx), (5., 1.));
    assert!(view.debug_bounds("score-file-ghost").is_none());
}

#[gpui::test]
fn a_new_selection_during_the_copy_does_not_refuse_the_drop(cx: &mut TestAppContext) {
    // A sound object to select, on a layer group above the Track.
    let objects = r#"<soundObject type="blue.soundObject.PolyObject"><name>Objects</name>
        <soundLayer name="Upper"><soundObject type="blue.soundObject.GenericScore">
        <name>A</name><startTime>1</startTime><subjectiveDuration>1</subjectiveDuration>
        <score>i1 0 1</score></soundObject></soundLayer></soundObject>"#;
    let (study, mut view) = study_from(cx, true, true, objects);
    let selection =
        |cx: &TestAppContext| cx.read(|cx| study.project.read(cx).score_selection().to_vec());
    let track = |cx: &TestAppContext| {
        cx.read(|cx| {
            let document = study.project.read(cx).history().unwrap().document();
            document.keyed_score_timeline()[1].layers[0]
                .clips
                .iter()
                .map(|clip| clip.media.path.clone())
                .collect::<Vec<_>>()
        })
    };
    let before = track(cx);
    let at = view.debug_bounds("timeline-block-0-0-0").unwrap().center();
    assert!(selection(cx).is_empty());
    let position = hover_files(
        &mut view,
        "timeline-lane-1-0",
        std::slice::from_ref(&study.recording),
    );
    // Each update draws a frame, but the worker does not run until parked.
    let button = gpui_kit::MouseButton::Left;
    let send = |view: &mut VisualTestContext, input: gpui_kit::PlatformInput| {
        view.update(|window, cx| {
            window.dispatch_event(input, cx);
        });
    };
    let release = gpui_kit::FileDropEvent::Submit { position };
    send(&mut view, gpui_kit::InputEvent::to_platform_input(release));
    let down = gpui_kit::MouseDownEvent {
        position: at,
        button,
        click_count: 1,
        ..Default::default()
    };
    send(&mut view, gpui_kit::InputEvent::to_platform_input(down));
    let up = gpui_kit::MouseUpEvent {
        position: at,
        button,
        click_count: 1,
        ..Default::default()
    };
    send(&mut view, gpui_kit::InputEvent::to_platform_input(up));
    assert_eq!(selection(cx).len(), 1);
    assert_eq!(track(cx), before, "still copying");
    view.run_until_parked();
    assert!(cx.pending_prompt().is_none());
    let added = track(cx);
    assert_eq!(added.len(), 2);
    assert!(
        added.contains(&"media/Percussion.wav".to_owned()),
        "{added:?}"
    );
    // The edit settles the selection just as a file picker's edit does.
    assert!(selection(cx).is_empty());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(track(cx), before);
    assert!(!dirty(&study, cx));
}

#[gpui::test]
fn a_drop_blocked_by_a_pending_edit_says_so(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx, true, true);
    let before = clips(&study, cx);
    let recording = std::slice::from_ref(&study.recording);
    // An open file picker at the release.
    study.shell.update(cx, |shell, _| shell.picking = true);
    drop_files(&mut view, LANE, recording);
    said(&mut view, cx, PENDING);
    study.shell.update(cx, |shell, _| shell.picking = false);
    // A project prompt that opens during the copy.
    let project = study.project.clone();
    drop_files_then(&mut view, LANE, recording, move |_, cx| {
        project.update(cx, |project, cx| {
            project.begin_prompt(cx).unwrap();
        });
    });
    said(&mut view, cx, PENDING);
    assert_eq!(clips(&study, cx), before);
    assert!(!study.root.join("media").exists());
}

#[gpui::test]
fn a_track_removed_during_the_copy_takes_nothing(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx, true, true);
    // A second Track, which undoing its creation removes again.
    view.update(|window, cx| {
        study.shell.update(cx, |shell, cx| {
            let document = study.project.read(cx).history().unwrap().document();
            let group = document.keyed_score_timeline()[0].key.to_opaque_id();
            let patch = document.structure_patch(StructureEdit::AddLayer { group, index: 1 });
            assert!(shell.apply_project_command(
                ProjectOperation::Structure(patch).into(),
                window,
                cx
            ));
        })
    });
    view.run_until_parked();
    let shell = study.shell.clone();
    drop_files_then(
        &mut view,
        "timeline-lane-0-1",
        std::slice::from_ref(&study.recording),
        move |window, cx| {
            shell.update(cx, |shell, cx| {
                assert!(shell.apply_project_command(crate::project::Command::Undo, window, cx));
            });
        },
    );
    said(&mut view, cx, SCORE_CHANGED);
    assert_eq!(clips(&study, cx).len(), 1);
    assert!(view.debug_bounds("timeline-lane-0-1").is_none());
    assert!(!study.root.join("media").exists());
}

#[gpui::test]
fn a_dialog_in_the_main_window_blocks_a_project_dropped_on_a_detached_frame(
    cx: &mut TestAppContext,
) {
    use gpui_kit::component::WindowExt;
    let (study, mut view) = study(cx, false, true);
    let mut child = float_score(&study, &mut view, cx);
    view.update(|window, cx| window.open_dialog(cx, |dialog, _, _| dialog));
    view.run_until_parked();
    let other = study.root.join("other.blue");
    fs::write(&other, test_support::SINE).unwrap();
    let windows = cx.update(|cx| cx.windows().len());
    drop_files(&mut child, LANE, std::slice::from_ref(&other));
    assert_eq!(cx.update(|cx| cx.windows().len()), windows);
}

fn float_score(
    study: &Study,
    view: &mut VisualTestContext,
    cx: &mut TestAppContext,
) -> VisualTestContext {
    let id = cx.read(|cx| {
        let shell = study.shell.read(cx);
        let pane = shell.pane_for(crate::workbench::PanelKey::Score, cx);
        pane.unwrap().entity_id().into()
    });
    view.update(|window, cx| {
        study
            .shell
            .update(cx, |shell, cx| shell.float_panels(id, false, window, cx))
    });
    view.run_until_parked();
    let handle = cx.read(|cx| study.shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(handle, cx);
    child.simulate_resize(size(px(900.), px(650.)));
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    child
}

fn instrument_name(study: &Study, cx: &TestAppContext) -> Option<String> {
    cx.read(|cx| {
        let document = study.project.read(cx).history().unwrap().document();
        document.keyed_score_timeline()[0].layers[0]
            .instrument
            .clone()
    })
}

#[gpui::test]
fn an_instrument_dragged_from_the_orchestra_lands_on_the_track_header(cx: &mut TestAppContext) {
    let (study, mut view) = study(cx, false, true);
    // Split the editors so the arrangement sits beside the Score.
    let held = gpui_kit::MouseButton::Left;
    view.update(|window, cx| {
        study.shell.update(cx, |shell, cx| {
            shell.activate_panel(crate::workbench::PanelKey::Orchestra, window, cx)
        })
    });
    view.run_until_parked();
    let tab = view.debug_bounds("blue-tab-Orchestra").unwrap().center();
    let beside = point(px(1270.), px(500.));
    view.simulate_mouse_down(tab, held, Modifiers::default());
    view.simulate_mouse_move(tab + point(px(12.), px(0.)), held, Modifiers::default());
    view.simulate_mouse_move(beside, held, Modifiers::default());
    view.simulate_mouse_up(beside, held, Modifiers::default());
    view.run_until_parked();
    click(&mut view, "orchestra-add");
    click(&mut view, "orchestra-add-generic");
    // Clear of the split handle at the group's left edge.
    let from = view.debug_bounds("instrument-0").unwrap();
    let from = point(from.left() + px(60.), from.center().y);
    click(&mut view, "blue-tab-Score");
    let to = view
        .debug_bounds("timeline-instrument-0-0")
        .unwrap()
        .center();
    assert_eq!(instrument_name(&study, cx), None);
    view.simulate_mouse_down(from, held, Modifiers::default());
    view.simulate_mouse_move(from + point(px(12.), px(0.)), held, Modifiers::default());
    view.simulate_mouse_move(to, held, Modifiers::default());
    view.update(|_, cx| assert!(cx.has_active_drag()));
    view.simulate_mouse_up(to, held, Modifiers::default());
    view.run_until_parked();
    assert!(instrument_name(&study, cx).is_some());
}
