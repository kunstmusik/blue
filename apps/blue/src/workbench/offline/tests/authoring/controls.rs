//! Ordinary desktop input. Keep the reopened window available for playback checks.
//! Project reads are checkpoints. The harness answers prompts and native file pickers.
mod automation;
mod exchange;
mod performance;
mod recording;

use super::{
    Entity, Modifiers, ProjectDocument, ProjectEditor, TestAppContext, VisualTestContext,
    Workbench, click, fs, gpui, px, read, test_support, welcome, workbench,
};
use gpui::{MouseButton, Pixels, Point, ScrollDelta, ScrollEvent, point};
use tempfile::TempDir;

const HARMONY: &str = "aTone poscil 0.08, p4\nblueMixerOut aTone, aTone";
const PULSE: &str = "aPulse poscil 0.08, p4\nblueMixerOut aPulse, aPulse";
const TEMPLATE: &str = "i <INSTR_ID> <START> <DUR> <FREQ>";
const RHYTHM: &str = "i2 0 0.125 550";
const FIRST: &str = "timeline-block-0-0-0";

fn keys(view: &mut VisualTestContext, sequence: &str) {
    view.simulate_keystrokes(sequence);
    view.run_until_parked();
}

fn shortcut(view: &mut VisualTestContext, suffix: &str) {
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    keys(view, &format!("{modifier}-{suffix}"));
}

fn replace(view: &mut VisualTestContext, selector: &'static str, value: &'static str) {
    click(view, selector);
    shortcut(view, "a");
    view.simulate_input(value);
    view.run_until_parked();
}

fn field(view: &mut VisualTestContext, selector: &'static str, value: &'static str) {
    replace(view, selector, value);
    keys(view, "enter");
}

fn instruments(view: &mut VisualTestContext, project: &Entity<ProjectEditor>) {
    view.update(|window, _| window.activate_window());
    for (selector, code) in [("instrument-0", HARMONY), ("instrument-1", PULSE)] {
        shortcut(view, "2");
        click(view, "orchestra-add");
        click(view, "orchestra-add-generic");
        // Click the row margin, outside the Arrangement's inline editors.
        let row = view.debug_bounds(selector).unwrap();
        view.simulate_click(
            point(row.left() + px(4.), row.center().y),
            Modifiers::default(),
        );
        view.run_until_parked();
        replace(view, "instrument-body", code);
        view.executor()
            .advance_clock(std::time::Duration::from_millis(510));
        view.run_until_parked();
        shortcut(view, "1");
        view.read(|cx| {
            let editor = project.read(cx);
            assert!(!editor.pending(cx), "settle {selector}");
            assert_eq!(
                editor.instruments().last().unwrap().text.as_deref(),
                Some(code)
            );
        });
    }
}

fn layers(view: &mut VisualTestContext, project: &Entity<ProjectEditor>) {
    click(view, "score-manager-open");
    click(view, "score-manager-group-add");
    click(view, "score-manager-add-sound-object");
    let added = read(view, project, ProjectDocument::keyed_score_timeline);
    assert_eq!(added.len(), 2);
    click(view, "score-manager-group-up");
    click(view, "score-manager-layer-add");
    click(view, "score-manager-close");
    let groups = read(view, project, ProjectDocument::keyed_score_timeline);
    assert_eq!(groups[0].key, added[1].key);
    assert_eq!(groups[1].key, added[0].key);
    assert_eq!(groups[0].layers.len(), 2);
    assert_eq!(groups[0].layers[0].key, added[1].layers[0].key);
}

fn timing(view: &mut VisualTestContext, project: &Entity<ProjectEditor>) {
    for (selector, first, second) in [
        ("timeline-edit-tempo-map", "120", "60"),
        ("timeline-edit-meter-map", "3/4", "7/8"),
    ] {
        click(view, "timeline-ruler-menu");
        click(view, selector);
        replace(view, "timing-value-0", first);
        click(view, "timing-map-add");
        replace(view, "timing-coordinate-1", "2");
        replace(view, "timing-value-1", second);
        click(view, "timing-map-ok");
        assert!(
            view.debug_bounds("timing-map-error").is_none(),
            "{selector}"
        );
    }
    if !read(view, project, |doc| {
        doc.score_timing().unwrap().tempo_enabled
    }) {
        click(view, "timeline-use-tempo");
    }
    read(view, project, check_timing);
}

fn check_timing(doc: &ProjectDocument) {
    let timing = doc.score_timing().unwrap();
    assert!(timing.tempo_enabled);
    assert_eq!(
        timing
            .tempo_points
            .iter()
            .map(|t| (t.beat, t.bpm, t.curve))
            .collect::<Vec<_>>(),
        [
            (0., 120., super::Curve::Constant),
            (2., 60., super::Curve::Constant)
        ]
    );
    assert_eq!(
        timing
            .meters
            .iter()
            .map(|m| (m.bar, m.numerator, m.denominator))
            .collect::<Vec<_>>(),
        [(1, 3, 4), (2, 7, 8)]
    );
}

fn begin(
    cx: &mut TestAppContext,
) -> (
    TempDir,
    VisualTestContext,
    Entity<Workbench>,
    Entity<ProjectEditor>,
) {
    let dir = crate::test_support::project_dir();
    test_support::init(cx);
    cx.update(|cx| crate::recents::install_at(dir.path().join("recents.json"), cx));
    let mut view = welcome(cx);
    click(&mut view, "welcome-new");
    let (shell, project) = workbench(&mut view);
    assert!(view.document_path().is_none());
    cx.read(|cx| assert!(project.read(cx).instruments().is_empty()));
    instruments(&mut view, &project);
    layers(&mut view, &project);
    timing(&mut view, &project);
    (dir, view, shell, project)
}

fn check_instruments(editor: &ProjectEditor) {
    let [first, second] = editor.instruments() else {
        panic!("expected two assignments")
    };
    assert_ne!(first.id, second.id);
    for (instrument, assignment, code) in [(first, "1", HARMONY), (second, "2", PULSE)] {
        assert!(instrument.enabled);
        assert_eq!(instrument.arrangement_id, assignment);
        assert_eq!(instrument.text.as_deref(), Some(code));
    }
}

#[gpui::test]
fn welcome_arrangement_and_timing_controls(cx: &mut TestAppContext) {
    let (_dir, _view, _shell, project) = begin(cx);
    cx.read(|cx| {
        let editor = project.read(cx);
        assert!(editor.history().unwrap().dirty());
        check_instruments(editor);
    });
}

fn insert(view: &mut VisualTestContext, lane: &'static str, choice: &str) {
    let bounds = view.debug_bounds(lane).unwrap();
    let at = point(bounds.left() + px(4.), bounds.center().y);
    context_menu(view, at);
    keys(view, choice);
    // Place precisely even when the project has snapping disabled.
    keys(view, "f3");
    field(view, "score-properties-start", "0");
}

fn context_menu(view: &mut VisualTestContext, at: Point<Pixels>) {
    let mods = Modifiers::default();
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, MouseButton::Right, mods);
    view.simulate_mouse_up(at, MouseButton::Right, mods);
    view.run_until_parked();
}

fn enter_phrase(view: &mut VisualTestContext, project: &Entity<ProjectEditor>) {
    insert(view, "timeline-lane-0-0", "down enter down down down enter");
    // The parent must preserve the local note times, including the opening rest.
    assert!(view.debug_bounds("score-properties-suspended").is_none());
    click(view, "score-properties-behavior");
    let none = view.update(|window, _| {
        gpui::base::test_support::snapshots(window)
            .iter()
            .find(|n| n.label() == Some("None"))
            .expect("Time Behavior menu did not open")
            .bounds()
            .center()
    });
    view.simulate_click(none, Modifiers::default());
    view.run_until_parked();
    read(view, project, |doc| {
        let layers = doc.keyed_score_timeline();
        let phrase = &layers[0].layers[0].objects[0];
        assert_eq!(
            doc.object_properties(&phrase.key.to_opaque_id())
                .unwrap()
                .time_behavior,
            super::TimeBehavior::None
        );
    });
    open_phrase(view, FIRST);
    insert(view, "timeline-lane-0-0", "down enter down down enter");
}

fn open_phrase(view: &mut VisualTestContext, selector: &'static str) {
    click(view, selector);
    let position = view.debug_bounds(selector).unwrap().center();
    view.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position,
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    });
    view.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Left,
        position,
        modifiers: Modifiers::default(),
        click_count: 2,
    });
    view.run_until_parked();
    assert!(view.debug_bounds("timeline-back").is_some());
}

fn drag(view: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>, shift: bool) {
    let mods = Modifiers {
        shift,
        ..Default::default()
    };
    view.simulate_mouse_move(from, None, mods);
    view.simulate_mouse_down(from, MouseButton::Left, mods);
    view.simulate_mouse_move(to, MouseButton::Left, mods);
    view.run_until_parked();
    view.simulate_mouse_up(to, MouseButton::Left, mods);
    view.run_until_parked();
}

fn melody(
    view: &mut VisualTestContext,
    shell: &Entity<Workbench>,
    project: &Entity<ProjectEditor>,
) -> std::rc::Rc<crate::project::PianoRollBinding> {
    enter_phrase(view, project);
    shortcut(view, "shift-e");
    keys(view, "shift-escape");
    click(view, "piano-roll-tab-properties");
    field(view, "piano-roll-template", TEMPLATE);
    field(view, "piano-roll-base-frequency", "440");
    click(view, "piano-roll-tab-notes");
    let roll = view.read(|cx| shell.read(cx).score_panel().unwrap().piano_roll.clone());
    let bound = |cx: &gpui::App| {
        let editor = project.read(cx);
        let current = editor.inspected_piano_roll().unwrap();
        let doc = editor.history().unwrap().document();
        assert_eq!(doc.piano_roll(&current.roll.id).unwrap(), current.roll);
        assert_eq!(doc.piano_note_keys(&current.roll.id).unwrap(), current.keys);
        current
    };
    assert_eq!(view.read(bound).roll.snap_beats, Some(0.25));
    // Maximizing an empty roll can retain the smaller dock's top pitch.
    // Scroll toward the higher octave only if the fifth is above the viewport.
    if view.read(|cx| roll.read(cx).grid_point(1.5, 8, 7).is_none()) {
        let position = view.debug_bounds("piano-roll-grid").unwrap().center();
        view.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(0.), px(120.))),
            ..Default::default()
        });
        view.run_until_parked();
    }
    for (beat, degree) in [(0.5, 0), (1.5, 7)] {
        // Start just inside the sixteenth and drag one more grid cell.
        let (from, to) = view.read(|cx| {
            let editor = roll.read(cx);
            let at = |beat| {
                editor
                    .grid_point(beat, 8, degree)
                    .unwrap_or_else(|| panic!("missing 8.{degree:02} at {beat}"))
            };
            (at(beat + 0.0625), at(beat + 0.3125))
        });
        drag(view, from, to, true);
    }
    let initial = view.read(bound);
    assert_eq!(initial.roll.notes.len(), 2);
    assert_eq!(
        initial
            .roll
            .notes
            .iter()
            .map(|n| (n.start, n.duration, n.octave, n.scale_degree))
            .collect::<Vec<_>>(),
        [(0.5, 0.5, 8, 0), (1.5, 0.5, 8, 7)]
    );
    assert_ne!(initial.keys[0], initial.keys[1]);
    let (from, to) = view.read(|cx| {
        let editor = roll.read(cx);
        (
            editor.note_hit_bounds(1).unwrap().center(),
            editor.grid_point(2.25, 8, 7).unwrap(),
        )
    });
    drag(view, from, to, false);
    let moved = view.read(bound);
    assert_eq!(moved.roll.notes[1].start, 2.);
    assert_eq!(moved.keys, initial.keys);
    shortcut(view, "z");
    assert_eq!(view.read(bound).roll, initial.roll);
    assert_eq!(view.read(bound).keys, initial.keys);
    shortcut(view, "shift-z");
    assert_eq!(view.read(bound).roll, moved.roll);
    assert_eq!(view.read(bound).keys, moved.keys);
    keys(view, "shift-escape");
    click(view, "timeline-back");
    moved
}

fn rhythm(view: &mut VisualTestContext) {
    insert(view, "timeline-lane-0-1", "down enter down enter");
    shortcut(view, "shift-e");
    keys(view, "shift-escape");
    click(view, "pattern-row-add");
    replace(view, "pattern-row-score", RHYTHM);
    // Paint settles a pending row instead of changing a step on that press.
    // Transfer focus so the row settles before painting.
    shortcut(view, "shift-e");
    for step in [12., 14.] {
        // Pattern cells measure 20 units at actual size.
        let grid = view.debug_bounds("pattern-grid").unwrap();
        let at = grid.origin + point(px(step * 20. + 10.), px(10.));
        assert!(grid.contains(&at));
        view.simulate_click(at, Modifiers::default());
        view.run_until_parked();
    }
    keys(view, "shift-escape");
}

fn reorder(
    view: &mut VisualTestContext,
    project: &Entity<ProjectEditor>,
    melody: &crate::project::PianoRollBinding,
) {
    let before = read(view, project, ProjectDocument::keyed_score_timeline);
    let nested = &before[0].layers[0].objects[0].layers[0].objects[0].key;
    assert_eq!(nested.to_opaque_id(), melody.roll.id);
    let check_notes = |doc: &ProjectDocument| {
        assert_eq!(doc.piano_note_keys(&melody.roll.id).unwrap(), melody.keys);
        assert_eq!(doc.piano_roll(&melody.roll.id).unwrap(), melody.roll);
    };
    read(view, project, check_notes);
    let mut after = before.clone();
    after[0].layers.swap(0, 1);
    for selector in [
        "score-manager-open",
        "score-manager-group-0",
        "score-manager-layer-1",
        "score-manager-layer-up",
        "score-manager-close",
    ] {
        click(view, selector);
    }
    assert_eq!(
        read(view, project, ProjectDocument::keyed_score_timeline),
        after
    );
    read(view, project, check_notes);
    shortcut(view, "z");
    assert_eq!(
        read(view, project, ProjectDocument::keyed_score_timeline),
        before
    );
    read(view, project, check_notes);
    shortcut(view, "shift-z");
    assert_eq!(
        read(view, project, ProjectDocument::keyed_score_timeline),
        after
    );
    read(view, project, check_notes);
    // Follow the moved placement, including the editor's original note keys.
    open_phrase(view, "timeline-block-0-1-0");
    click(view, FIRST);
    shortcut(view, "shift-e");
    assert!(view.debug_bounds("piano-roll-grid").is_some());
    view.read(|cx| {
        let editor = project.read(cx);
        assert_eq!(editor.inspected_object(), Some(nested));
        let binding = editor.inspected_piano_roll().unwrap();
        assert_eq!(binding.keys, melody.keys);
        assert_eq!(binding.roll.instrument_id, "1");
    });
    click(view, "timeline-back");
}

fn verify(doc: &ProjectDocument) -> [String; 2] {
    verify_with_media(doc, &Default::default(), false)
}

fn verify_with_media(
    doc: &ProjectDocument,
    options: &blue_host::Options,
    edited: bool,
) -> [String; 2] {
    check_timing(doc);
    let groups = doc.keyed_score_timeline();
    assert_eq!(groups.len(), 2);
    let [rhythm, melody] = groups[0].layers.as_slice() else {
        panic!("expected two layers")
    };
    let [pattern] = rhythm.objects.as_slice() else {
        panic!("expected the pattern")
    };
    let [phrase] = melody.objects.as_slice() else {
        panic!("expected the phrase")
    };
    let [child] = phrase.layers[0].objects.as_slice() else {
        panic!("expected the nested roll")
    };
    for (object, name) in [
        (pattern, "PatternObject"),
        (phrase, "PolyObject"),
        (child, "PianoRoll"),
    ] {
        assert_eq!(object.name, name);
        assert_eq!((object.start_beat, object.duration_beats), (0., 4.));
    }
    assert_eq!(
        doc.object_properties(&phrase.key.to_opaque_id())
            .unwrap()
            .time_behavior,
        super::TimeBehavior::None
    );
    let pattern = doc.pattern_grid(&pattern.key.to_opaque_id()).unwrap();
    assert_eq!(pattern.rows.len(), 1);
    assert_eq!(pattern.rows[0].score, RHYTHM);
    assert_eq!(
        pattern.rows[0].steps,
        if edited {
            "0000000000001110"
        } else {
            "0000000000001010"
        }
    );
    let roll = doc.piano_roll(&child.key.to_opaque_id()).unwrap();
    assert_eq!(roll.instrument_id, "1");
    assert_eq!(roll.template, TEMPLATE);
    assert_eq!(roll.base_frequency, 440.);
    assert_eq!(
        roll.notes
            .iter()
            .map(|n| (n.start, n.duration, n.octave, n.scale_degree))
            .collect::<Vec<_>>(),
        [(0.5, 0.5, 8, 0), (2., 0.5, 8, 7)]
    );

    [false, true].map(|disk| {
        let csd = blue_host::compile(doc, disk, options).unwrap();
        let score = csd
            .split_once("<CsScore>")
            .unwrap()
            .1
            .split_once("</CsScore>")
            .unwrap()
            .0;
        let tempo = score
            .lines()
            .filter(|line| line.trim_start().starts_with("t "))
            .collect::<Vec<_>>();
        assert_eq!(tempo.len(), 1);
        let tempo = tempo[0];
        let map: Vec<f64> = tempo
            .split_whitespace()
            .skip(1)
            .map(|token| token.parse().unwrap())
            .collect();
        assert_eq!(map, [0., 120., 2., 120., 2., 60.], "disk={disk}");
        let mut events = Vec::new();
        for line in score.lines() {
            let mut fields = line.split_whitespace();
            let Some(instrument @ ("i1" | "i2")) = fields.next() else {
                continue;
            };
            let mut number = || fields.next().unwrap().parse::<f64>().unwrap();
            events.push((instrument, number(), number(), number()));
        }
        events.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut expected = vec![
            ("i1", 0.5, 0.5, 440.),
            ("i1", 2., 0.5, 440. * 2_f64.powf(7. / 12.)),
            ("i2", 3., 0.125, 550.),
            ("i2", 3.5, 0.125, 550.),
        ];
        if edited {
            expected.insert(3, ("i2", 3.25, 0.125, 550.));
        }
        assert_eq!(events.len(), expected.len(), "disk={disk}: {events:?}");
        for (event, (id, start, duration, hz)) in events.iter().zip(expected) {
            assert_eq!((event.0, event.1, event.2), (id, start, duration));
            assert!((event.3 - hz).abs() < 0.001, "disk={disk}: {event:?}");
        }
        csd
    })
}

/// Leave the same project and its disposable directory live for the engine run.
pub(super) fn reopened(cx: &mut TestAppContext) -> (TempDir, Entity<Workbench>, VisualTestContext) {
    let (dir, mut view, shell, project) = begin(cx);
    let notes = melody(&mut view, &shell, &project);
    rhythm(&mut view);
    reorder(&mut view, &project, &notes);
    let profiles = read(&mut view, &project, verify);
    let xml = |doc: &ProjectDocument| doc.project().unwrap().save_xml();
    let authored = read(&mut view, &project, xml);
    let dirty = |cx: &gpui::App| project.read(cx).history().unwrap().dirty();

    let path = dir.path().join("From Welcome.blue");
    assert!(cx.read(dirty));
    shortcut(&mut view, "s");
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    view.run_until_parked();
    assert!(cx.read(dirty));
    assert!(view.document_path().is_none());
    assert!(!path.exists());
    assert_eq!(read(&mut view, &project, xml), authored);
    shortcut(&mut view, "s");
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    view.run_until_parked();
    assert!(!cx.read(dirty));
    assert_eq!(view.document_path().as_ref(), Some(&path));
    assert_eq!(fs::read_to_string(&path).unwrap(), authored);
    click(&mut view, "timeline-use-tempo");
    assert!(cx.read(dirty));
    assert!(!read(&mut view, &project, |doc| doc
        .score_timing()
        .unwrap()
        .tempo_enabled));
    shortcut(&mut view, "z");
    assert!(!cx.read(dirty));
    assert_eq!(read(&mut view, &project, xml), authored);

    shortcut(&mut view, "shift-w");
    assert!(view.debug_bounds("welcome").is_some());
    assert!(view.document_path().is_none());
    click(&mut view, "welcome-open");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    view.run_until_parked();
    let (next, reopened) = workbench(&mut view);
    assert_ne!(next, shell);
    assert_ne!(reopened, project);
    assert_eq!(view.document_path().as_ref(), Some(&path));
    cx.read(|cx| {
        let editor = reopened.read(cx);
        let history = editor.history().unwrap();
        assert!(!history.dirty());
        assert!(history.undo_label().is_none());
        check_instruments(editor);
        assert_eq!(xml(history.document()), authored);
        assert_eq!(verify(history.document()), profiles);
    });
    crate::recents::flush(cx);
    (dir, next, view)
}

#[gpui::test]
fn compose_through_desktop_controls_save_and_reopen(cx: &mut TestAppContext) {
    let _ = reopened(cx);
}

#[gpui::test]
fn snap_the_reopened_study_on_score_and_tempo_then_save_again(cx: &mut TestAppContext) {
    let (_dir, _shell, mut view) = reopened(cx);
    let path = view.document_path().unwrap();
    let (_, project) = workbench(&mut view);
    let timing = |doc: &ProjectDocument| doc.score_timing().unwrap();
    let xml = |doc: &ProjectDocument| doc.project().unwrap().save_xml();
    let mut score = read(&mut view, &project, ProjectDocument::keyed_score_timeline);
    let mut map = read(&mut view, &project, timing);
    let pattern = score[0].layers[0].objects[0].key.clone();
    let child = &score[0].layers[1].objects[0].layers[0].objects[0].key;
    let roll = child.to_opaque_id();
    let notes = read(&mut view, &project, |doc| {
        doc.piano_note_keys(&roll).unwrap()
    });
    let revision = read(&mut view, &project, ProjectDocument::revision);
    let expand = !map.tempo_visible;
    cx.read(|cx| {
        let state = project.read(cx).marker_state().unwrap();
        assert!(!state.snap_enabled);
        assert_eq!(state.snap_value, "BEAT");
    });
    click(&mut view, "timeline-snap-toggle");
    assert!(cx.read(|cx| project.read(cx).marker_state().unwrap().snap_enabled));
    if expand {
        click(&mut view, "timeline-tempo-expand");
        map.tempo_visible = true;
    }
    view.update(|window, _| window.refresh());
    view.run_until_parked();
    let before_move = read(&mut view, &project, ProjectDocument::revision);
    assert_eq!(before_move, revision + 1 + u32::from(expand));

    // Drag the four-beat Pattern 0.83 beats. Its sibling PolyObject and the
    // nested PianoRoll keep their original timing and runtime identities.
    click(&mut view, FIRST);
    let block = view.debug_bounds(FIRST).unwrap();
    let from = block.center();
    let beat = block.size.width / 4.;
    let to = from + point(beat * 0.83, px(0.));
    drag(&mut view, from, to, false);
    score[0].layers[0].objects[0].start_beat = 1.;
    let check_move = |doc: &ProjectDocument| {
        assert_eq!(doc.keyed_score_timeline(), score);
        assert_eq!(doc.piano_note_keys(&roll).unwrap(), notes);
    };
    read(&mut view, &project, check_move);
    assert_eq!(read(&mut view, &project, timing), map);
    cx.read(|cx| assert_eq!(project.read(cx).inspected_object(), Some(&pattern)));

    // Beat 2.83 should land on the 7/8 downbeat.
    let graph = view.debug_bounds("timeline-tempo-graph").unwrap();
    let at = point(graph.left() + beat * 2.83, graph.center().y);
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
    let changed = read(&mut view, &project, timing);
    assert_eq!(changed.tempo_points.len(), 3);
    assert_eq!(changed.tempo_points[2].beat, 3.);
    map.tempo_points.push(changed.tempo_points[2]);
    assert_eq!(changed, map);
    read(&mut view, &project, check_move);
    assert_eq!(
        read(&mut view, &project, ProjectDocument::revision),
        before_move + 2
    );

    let edited = read(&mut view, &project, xml);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    read(&mut view, &project, check_move);
    read(&mut view, &project, check_timing);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let _ = read(&mut view, &project, verify);
    let settings = 1 + u32::from(expand);
    for _ in 0..settings {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert!(!history.dirty());
        assert!(history.undo_label().is_none());
    });
    for _ in 0..settings {
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
    }
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    read(&mut view, &project, check_move);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(read(&mut view, &project, xml), edited);
    shortcut(&mut view, "s");
    assert_eq!(fs::read_to_string(&path).unwrap(), edited);
    shortcut(&mut view, "shift-w");
    click(&mut view, "welcome-open");
    cx.simulate_path_prompt_response(|_| Some(vec![path]));
    view.run_until_parked();
    let (_, next) = workbench(&mut view);
    assert_ne!(next, project);
    assert_eq!(read(&mut view, &next, xml), edited);
    crate::recents::flush(cx);
}

#[gpui::test]
fn reverse_unequal_track_phrases_in_the_reopened_study(cx: &mut TestAppContext) {
    let (_dir, _shell, mut view) = reopened(cx);
    let path = view.document_path().unwrap();
    let (_, project) = workbench(&mut view);
    let score = ProjectDocument::keyed_score_timeline;
    let original = read(&mut view, &project, score);
    for selector in [
        "score-manager-open",
        "score-manager-group-add",
        "score-manager-add-track",
        "score-manager-group-up",
        "score-manager-close",
    ] {
        click(&mut view, selector);
    }
    assert_eq!(read(&mut view, &project, score)[0].kind, "tracks");
    insert(&mut view, "timeline-lane-0-0", "down enter down enter");
    field(&mut view, "score-properties-duration", "1");
    let first = view.debug_bounds(FIRST).unwrap();
    context_menu(&mut view, point(first.right() + px(20.), first.center().y));
    keys(&mut view, "down enter down enter");
    keys(&mut view, "f3");
    field(&mut view, "score-properties-start", "5");
    field(&mut view, "score-properties-duration", "3");

    let before = read(&mut view, &project, score);
    assert_eq!(before[1..], original);
    let objects = &before[0].layers[0].objects;
    assert_eq!(objects.len(), 2);
    assert_eq!((objects[0].start_beat, objects[0].duration_beats), (0., 1.));
    assert_eq!((objects[1].start_beat, objects[1].duration_beats), (5., 3.));
    // Track phrases use placement keys. Shift-click makes the last
    // clicked phrase the primary target.
    let ids = objects
        .iter()
        .rev()
        .map(|object| object.key.to_opaque_id())
        .collect::<Vec<_>>();
    click(&mut view, FIRST);
    let second = view.debug_bounds("timeline-block-0-0-1").unwrap().center();
    view.simulate_click(
        second,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    view.run_until_parked();
    let selected = |cx: &gpui::App| project.read(cx).score_selection().to_vec();
    assert_eq!(cx.read(selected), ids);
    let at = view.debug_bounds(FIRST).unwrap().center();
    context_menu(&mut view, at);
    click(&mut view, "score-reverse");
    // Reflect intervals inside [0, 8]. Exchanging start slots would put
    // the short phrase at 5 and miss the Track-specific reversal.
    let mut reversed = before.clone();
    let phrases = &mut reversed[0].layers[0].objects;
    phrases[0].start_beat = 7.;
    phrases[1].start_beat = 0.;
    assert_eq!(read(&mut view, &project, score), reversed);
    assert_eq!(cx.read(selected), ids);
    shortcut(&mut view, "z");
    assert_eq!(read(&mut view, &project, score), before);
    shortcut(&mut view, "shift-z");
    assert_eq!(read(&mut view, &project, score), reversed);

    let xml = |doc: &ProjectDocument| doc.project().unwrap().save_xml();
    let saved = read(&mut view, &project, xml);
    shortcut(&mut view, "s");
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    shortcut(&mut view, "shift-w");
    click(&mut view, "welcome-open");
    cx.simulate_path_prompt_response(|_| Some(vec![path]));
    view.run_until_parked();
    let (_, next) = workbench(&mut view);
    assert_ne!(next, project);
    assert_eq!(read(&mut view, &next, xml), saved);
    crate::recents::flush(cx);
}

fn complete_profiles(editor: &ProjectEditor, edited: bool) -> [String; 2] {
    check_instruments(editor);
    let doc = editor.history().unwrap().document();
    assert!(doc.stored_scripts().is_empty());
    automation::check(doc, edited);
    recording::check(doc);
    let options = editor.audio_probe_options().expect("explicit folder grant");
    let profiles = verify_with_media(doc, &options, edited);
    for profile in &profiles {
        assert!(profile.contains("source.wav"));
    }
    profiles
}

#[gpui::test]
fn compose_with_automation_and_a_track_recording(cx: &mut TestAppContext) {
    let _ = complete_study(cx);
}

fn complete_study(cx: &mut TestAppContext) -> (TempDir, std::path::PathBuf, [String; 2]) {
    let (dir, shell, mut view) = reopened(cx);
    let path = view.document_path().unwrap();
    let (_, project) = workbench(&mut view);
    let original = fs::read_to_string(&path).unwrap();
    automation::author(&mut view, &project);
    recording::author(cx, &mut view, &project, dir.path());
    let xml = |doc: &ProjectDocument| doc.project().unwrap().save_xml();
    let profiles = cx.read(|cx| complete_profiles(project.read(cx), false));
    let saved = read(&mut view, &project, xml);
    let dirty = |cx: &gpui::App| project.read(cx).history().unwrap().dirty();
    assert!(cx.read(dirty));
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    shortcut(&mut view, "s");
    assert!(!cx.read(dirty));
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);

    click(&mut view, "timeline-use-tempo");
    let edited = read(&mut view, &project, xml);
    assert_ne!(edited, saved);
    assert!(cx.read(dirty));
    shortcut(&mut view, "z");
    assert!(!cx.read(dirty));
    assert_eq!(read(&mut view, &project, xml), saved);
    shortcut(&mut view, "shift-z");
    assert!(cx.read(dirty));
    assert_eq!(read(&mut view, &project, xml), edited);
    shortcut(&mut view, "z");
    assert!(!cx.read(dirty));
    assert_eq!(read(&mut view, &project, xml), saved);
    shortcut(&mut view, "shift-w");
    assert!(view.debug_bounds("welcome").is_some());
    click(&mut view, "welcome-open");
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    view.run_until_parked();
    let (next, fresh) = workbench(&mut view);
    assert_ne!(next, shell);
    assert_ne!(fresh, project);
    assert_eq!(view.document_path().as_ref(), Some(&path));
    recording::consent(cx, &mut view, &fresh, dir.path());
    cx.read(|cx| {
        let editor = fresh.read(cx);
        let history = editor.history().unwrap();
        assert!(!history.dirty());
        assert!(history.undo_label().is_none());
        assert_eq!(xml(history.document()), saved);
        assert_eq!(complete_profiles(editor, false), profiles);
    });
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    crate::recents::flush(cx);
    (dir, path, profiles)
}

#[gpui::test]
fn first_recording_requires_explicit_folder_consent(cx: &mut TestAppContext) {
    let dir = test_support::project_dir();
    let path = dir.path().join("New Track.blue");
    test_support::init(cx);
    cx.update(|cx| crate::recents::install_at(dir.path().join("recents.json"), cx));
    let mut view = welcome(cx);
    click(&mut view, "welcome-new");
    let (shell, project) = workbench(&mut view);
    shortcut(&mut view, "s");
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    view.run_until_parked();

    let snapshot = |cx: &gpui::App| {
        let history = project.read(cx).history().unwrap();
        let doc = history.document();
        assert!(doc.keyed_score_timeline()[0].layers[0].clips.is_empty());
        (
            doc.project().unwrap().save_xml(),
            doc.revision(),
            history.dirty(),
            history.undo_label(),
            history.redo_label(),
        )
    };
    let saved = cx.read(snapshot);
    assert_eq!(fs::read_to_string(&path).unwrap(), saved.0);
    assert!(!saved.2);
    let choose = |view: &mut VisualTestContext| {
        let lane = view.debug_bounds("timeline-lane-0-0").unwrap();
        context_menu(view, point(lane.left() + px(20.), lane.center().y));
        click(view, "score-add-audio-clip");
        assert!(
            view.pending_prompt()
                .unwrap()
                .1
                .contains("folder containing this project")
        );
        view.simulate_prompt_answer("Choose Folder…");
        view.run_until_parked();
        assert!(view.did_prompt_for_paths());
        assert!(view.read(|cx| shell.read(cx).picking));
    };
    let settled = |view: &mut VisualTestContext, root: Option<&std::path::Path>| {
        view.run_until_parked();
        assert!(!view.has_pending_prompt());
        assert!(!view.did_prompt_for_paths());
        view.read(|cx| {
            assert!(!shell.read(cx).picking);
            assert_eq!(project.read(cx).track_audio_root(), root);
        });
    };

    choose(&mut view);
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        None
    });
    settled(&mut view, None);
    assert_eq!(cx.read(snapshot), saved);

    // Copy Imported Media requires the project folder, even for the first clip.
    let other = test_support::project_dir();
    choose(&mut view);
    cx.simulate_path_prompt_response(|_| Some(vec![other.path().to_owned()]));
    view.run_until_parked();
    assert!(
        view.pending_prompt()
            .unwrap()
            .1
            .contains("folder containing the saved project")
    );
    view.simulate_prompt_answer("OK");
    settled(&mut view, None);
    assert_eq!(cx.read(snapshot), saved);

    choose(&mut view);
    click(&mut view, "timeline-use-tempo");
    let edited = cx.read(snapshot);
    assert_ne!(edited.0, saved.0);
    assert!(edited.2);
    cx.simulate_path_prompt_response(|_| Some(vec![dir.path().to_owned()]));
    settled(&mut view, None);
    assert_eq!(cx.read(snapshot), edited);
    shortcut(&mut view, "z");
    let restored = cx.read(snapshot);
    assert_eq!(restored.0, saved.0);
    assert!(!restored.2);
    assert!(restored.4.is_some());

    // The retry advances straight to the WAV picker. Cancelling it keeps
    // only the explicitly granted folder and leaves the tempo edit redoable.
    choose(&mut view);
    cx.simulate_path_prompt_response(|_| Some(vec![dir.path().to_owned()]));
    view.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).picking));
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && !options.multiple);
        None
    });
    settled(&mut view, Some(&dir.path().canonicalize().unwrap()));
    assert_eq!(cx.read(snapshot), restored);
    assert_eq!(fs::read_to_string(&path).unwrap(), saved.0);
    assert!(!dir.path().join("media").exists());
    crate::recents::flush(cx);
}
