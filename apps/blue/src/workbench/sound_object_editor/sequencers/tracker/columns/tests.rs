use super::{SoundObjectEditor, remap_rows};
use crate::{
    project::ProjectEditor,
    test_support::{SINE, open_score},
    workbench::Playback,
};
use blue_data::project::{SoundObjectContent, TrackerColumnKind, TrackerRow, TrackerTrack};
use gpui_kit::{self as gpui, App, Entity, Modifiers, TestAppContext, VisualTestContext};

fn fixture() -> String {
    let mut xml = SINE.to_owned();
    let start = xml
        .find("<soundObject type=\"blue.soundObject.GenericScore\">")
        .unwrap();
    let end = start + xml[start..].find("</soundObject>").unwrap() + "</soundObject>".len();
    xml.replace_range(start..end, r#"
      <soundObject type="blue.soundObject.TrackerObject">
        <name>Tracker</name>
        <startTime type="BEATS"><csoundBeats>0</csoundBeats></startTime>
        <subjectiveDuration type="BEATS"><csoundBeats>1</csoundBeats></subjectiveDuration>
        <stepsPerBeat>4</stepsPerBeat>
        <trackList><steps>1</steps><track><name>Notes</name><instrumentId>1</instrumentId>
          <noteTemplate>i &lt;INSTR_ID&gt; &lt;START&gt; &lt;DUR&gt; &lt;pch&gt; &lt;db&gt;</noteTemplate>
          <columns>
            <column><name>pch</name><type>0</type></column>
            <column><name>db</name><type>4</type></column>
            <column><name>legacy</name><type>3</type></column>
          </columns>
          <trackerNotes><trackerNote>
            <field val="8.00"/><field val="70"/><field val="old"/>
          </trackerNote></trackerNotes>
        </track></trackList>
      </soundObject>
    "#);
    xml
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let target = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    view.simulate_click(target.center(), Modifiers::default());
    view.run_until_parked();
}

fn set_field(view: &mut VisualTestContext, selector: &'static str, text: &str) {
    click(view, selector);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input(text);
    view.run_until_parked();
}

fn open_columns(view: &mut VisualTestContext, editor: &Entity<SoundObjectEditor>) {
    view.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            let scope = editor.scope(window, cx).expect("selected Tracker");
            editor.edit_tracker_columns(0, &scope, window, cx);
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds("tracker-track-properties").is_some());
}

#[gpui::test]
fn tracker_track_menu_duplicates_and_clears_independently(cx: &mut TestAppContext) {
    let (_folder, shell, mut view) = open_score(cx, &fixture(), true);
    view.update(|window, _| window.activate_window());
    click(&mut view, "timeline-block-0-0-0");
    let tracks = |cx: &App| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("Tracker project")
        };
        let SoundObjectContent::TrackerObject { grid } =
            &project.read(cx).inspected_sound_object().unwrap().content
        else {
            panic!("Tracker")
        };
        grid.tracks.clone()
    };
    let choose = |view: &mut VisualTestContext, keys: &str| {
        let point = view.debug_bounds("tracker-track-0").unwrap().center();
        view.simulate_mouse_down(point, gpui::MouseButton::Right, Modifiers::default());
        view.simulate_mouse_up(point, gpui::MouseButton::Right, Modifiers::default());
        view.run_until_parked();
        view.simulate_keystrokes(keys);
        view.run_until_parked();
    };
    let original = cx.read(tracks);
    choose(&mut view, "down enter");
    let duplicated = cx.read(tracks);
    assert_eq!(duplicated, [original[0].clone(), original[0].clone()]);
    choose(&mut view, "down down enter");
    let cleared = cx.read(tracks);
    assert_eq!(cleared[0].notes[0].cells, ["", "", ""]);
    assert_eq!(cleared[1], original[0]);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(tracks), duplicated);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(tracks), cleared);
}

#[gpui::test]
fn tracker_track_context_menu_opens_the_column_dialog(cx: &mut TestAppContext) {
    let (_folder, _shell, mut view) = open_score(cx, &fixture(), true);
    view.update(|window, _| window.activate_window());
    click(&mut view, "timeline-block-0-0-0");
    let point = view.debug_bounds("tracker-track-0").unwrap().center();
    view.simulate_mouse_down(point, gpui::MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(point, gpui::MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    click(&mut view, "tracker-edit-properties");
    assert!(view.debug_bounds("tracker-track-properties").is_some());
}

#[gpui::test]
fn tracker_column_edit_moves_cells_and_round_trips_with_one_undo(cx: &mut TestAppContext) {
    let (folder, shell, mut view) = open_score(cx, &fixture(), true);
    let (project, editor) = cx.read(|cx| {
        let shell = shell.read(cx);
        let Playback::Project(project) = &shell.playback else {
            panic!("Tracker project")
        };
        (
            project.clone(),
            shell.score_panel().unwrap().sound_object.clone(),
        )
    });
    view.update(|window, _| window.activate_window());
    click(&mut view, "timeline-block-0-0-0");
    let binding = |cx: &App| project.read(cx).inspected_sound_object().unwrap();
    let initial = cx.read(binding);

    open_columns(&mut view, &editor);
    click(&mut view, "tracker-column-remove-2");
    click(&mut view, "tracker-column-cancel");
    assert_eq!(cx.read(binding), initial);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));

    open_columns(&mut view, &editor);
    click(&mut view, "tracker-column-remove-2");
    click(&mut view, "tracker-column-add");
    set_field(&mut view, "tracker-column-name-2", "extra");
    click(&mut view, "tracker-column-up-2");
    click(&mut view, "tracker-column-up-1");
    click(&mut view, "tracker-column-row-1");
    click(&mut view, "tracker-column-kind-2");
    click(&mut view, "tracker-column-config-cancel");
    set_field(&mut view, "tracker-track-name", "Phrase");
    assert_eq!(cx.read(binding), initial);
    click(&mut view, "tracker-column-apply");

    let edited = cx.read(binding);
    assert_eq!(edited.target, initial.target);
    assert_eq!(edited.revision, initial.revision + 1);
    assert!(view.debug_bounds("tracker-track-properties").is_none());
    let SoundObjectContent::TrackerObject { grid } = &edited.content else {
        panic!("Tracker")
    };
    let track = &grid.tracks[0];
    assert_eq!(track.name, "Phrase");
    assert_eq!(track.notes[0].cells, ["", "8.00", "70"]);
    assert_eq!(
        track
            .columns
            .iter()
            .map(|col| col.name.as_str())
            .collect::<Vec<_>>(),
        ["extra", "pch", "db"]
    );
    let score = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .test_score_object(&initial.target)
            .unwrap()
    };
    let generated = cx.read(score);
    assert!(generated.contains("\t8.00\t70"));

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(binding).content, initial.content);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));

    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(binding).content, edited.content);
    assert_eq!(cx.read(score), generated);

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(folder.path().join("score.blue"), true);
    let document = reopened.history().unwrap().document();
    let key = document.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    assert_eq!(document.sound_object_content(&key).unwrap(), edited.content);
    assert_eq!(document.test_score_object(&key).unwrap(), generated);
}

#[gpui::test]
fn tracker_column_rejection_retains_draft_and_scala_changes_stay_local_until_apply(
    cx: &mut TestAppContext,
) {
    let (folder, shell, mut view) = open_score(cx, &fixture(), true);
    let (project, editor) = cx.read(|cx| {
        let shell = shell.read(cx);
        let Playback::Project(project) = &shell.playback else {
            panic!("Tracker project")
        };
        (
            project.clone(),
            shell.score_panel().unwrap().sound_object.clone(),
        )
    });
    view.update(|window, _| window.activate_window());
    click(&mut view, "timeline-block-0-0-0");
    let binding = |cx: &App| project.read(cx).inspected_sound_object().unwrap();
    let initial = cx.read(binding);
    open_columns(&mut view, &editor);
    set_field(&mut view, "tracker-track-name", "Still here");
    // The existing 8.00 value is not a MIDI key.
    click(&mut view, "tracker-column-row-0");
    click(&mut view, "tracker-column-kind-2");
    click(&mut view, "tracker-column-config-save");
    click(&mut view, "tracker-column-apply");
    assert_eq!(cx.read(binding), initial);
    if cx.has_pending_prompt() {
        cx.simulate_prompt_answer("OK");
        view.run_until_parked();
    }
    assert!(view.debug_bounds("tracker-column-error").is_some());

    click(&mut view, "tracker-column-add");
    click(&mut view, "tracker-column-row-3");
    click(&mut view, "tracker-column-kind-1");
    let scale = folder.path().join("Test tuning.scl");
    std::fs::write(&scale, "! header\nTest tuning\n2\n3/2\n2").unwrap();
    click(&mut view, "tracker-column-scala");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![scale]));
    view.run_until_parked();
    assert_eq!(cx.read(binding), initial);
    set_field(&mut view, "tracker-column-base", "300");
    click(&mut view, "tracker-column-frequency");
    click(&mut view, "tracker-column-config-save");
    click(&mut view, "tracker-column-row-0");
    click(&mut view, "tracker-column-kind-0");
    click(&mut view, "tracker-column-config-save");
    click(&mut view, "tracker-column-row-1");
    click(&mut view, "tracker-column-range");
    click(&mut view, "tracker-column-integer");
    set_field(&mut view, "tracker-column-minimum", "90.1");
    set_field(&mut view, "tracker-column-maximum", "60.9");
    click(&mut view, "tracker-column-config-save");
    click(&mut view, "tracker-column-apply");

    let committed = cx.read(binding);
    let SoundObjectContent::TrackerObject { grid } = &committed.content else {
        panic!("Tracker")
    };
    let track = &grid.tracks[0];
    assert_eq!(track.name, "Still here");
    assert_eq!(track.notes[0].cells, ["8.00", "70", "old", ""]);
    let numeric = &track.columns[1];
    assert!(numeric.using_range && numeric.restricted_to_integer);
    assert_eq!((numeric.range_min, numeric.range_max), (60., 90.));
    let column = &track.columns[3];
    assert_eq!(column.kind, TrackerColumnKind::BluePitch);
    assert!(!column.output_frequency);
    assert_eq!(column.scale.name, "Test tuning");
    assert_eq!(column.scale.ratios, [1.5, 2.]);
    assert_eq!(column.scale.base_frequency, 300.);

    // A model change while the dialog is open cannot retarget its draft.
    open_columns(&mut view, &editor);
    set_field(&mut view, "tracker-track-name", "Stale draft");
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.run_project_command(crate::project::Command::Undo, window, cx));
        });
    });
    view.run_until_parked();
    assert_eq!(cx.read(binding).content, initial.content);
    if view.debug_bounds("tracker-column-apply").is_some() {
        click(&mut view, "tracker-column-apply");
        assert_eq!(cx.read(binding).content, initial.content);
        click(&mut view, "tracker-column-cancel");
    }
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(binding).content, committed.content);
}

#[test]
fn row_remap_keeps_legacy_surplus_outside_the_authored_columns() {
    let mut original = TrackerTrack::authored(3).unwrap();
    original.notes = vec![
        TrackerRow {
            tied: true,
            cells: vec!["8.01".into(), "11".into(), "surplus".into()],
            off: false,
        },
        TrackerRow {
            tied: false,
            cells: vec!["8.02".into()],
            off: false,
        },
        TrackerRow {
            tied: false,
            cells: vec![],
            off: true,
        },
    ];
    assert!(
        remap_rows(&original, &[Some(0), Some(1)])
            .unwrap()
            .is_none()
    );
    let projected = remap_rows(&original, &[Some(1), None, Some(0)])
        .unwrap()
        .unwrap();
    assert_eq!(projected[0].cells, ["11", "", "8.01", "surplus"]);
    assert!(projected[0].tied);
    assert_eq!(projected[1].cells, ["", "", "8.02"]);
    assert!(projected[2].off);
    assert!(original.check_column_growth(usize::MAX).is_err());
}

#[gpui::test]
fn tracker_column_keeps_and_validates_edited_details_when_disabled(cx: &mut TestAppContext) {
    let (_folder, shell, mut view) = open_score(cx, &fixture(), true);
    let (project, editor) = cx.read(|cx| {
        let shell = shell.read(cx);
        let Playback::Project(project) = &shell.playback else {
            panic!("Tracker project");
        };
        (
            project.clone(),
            shell.score_panel().unwrap().sound_object.clone(),
        )
    });
    view.update(|window, _| window.activate_window());
    click(&mut view, "timeline-block-0-0-0");
    let binding = |cx: &App| project.read(cx).inspected_sound_object().unwrap();
    let initial = cx.read(binding);
    open_columns(&mut view, &editor);

    click(&mut view, "tracker-column-row-0");
    click(&mut view, "tracker-column-kind-1");
    set_field(&mut view, "tracker-column-base", "invalid");
    click(&mut view, "tracker-column-kind-3");
    click(&mut view, "tracker-column-config-save");
    assert!(view.debug_bounds("tracker-column-error").is_some());
    assert_eq!(cx.read(binding), initial);

    click(&mut view, "tracker-column-kind-1");
    set_field(&mut view, "tracker-column-base", "315.5");
    click(&mut view, "tracker-column-kind-3");
    click(&mut view, "tracker-column-config-save");
    click(&mut view, "tracker-column-row-1");
    click(&mut view, "tracker-column-range");
    set_field(&mut view, "tracker-column-minimum", "-10.5");
    set_field(&mut view, "tracker-column-maximum", "10.5");
    click(&mut view, "tracker-column-range");
    click(&mut view, "tracker-column-config-save");
    assert_eq!(cx.read(binding), initial);
    click(&mut view, "tracker-column-apply");

    let committed = cx.read(binding);
    let SoundObjectContent::TrackerObject { grid } = &committed.content else {
        panic!("Tracker");
    };
    let track = &grid.tracks[0];
    assert_eq!(track.columns[0].kind, TrackerColumnKind::Text);
    assert_eq!(track.columns[0].scale.base_frequency, 315.5);
    assert!(!track.columns[1].using_range);
    assert_eq!(
        (track.columns[1].range_min, track.columns[1].range_max),
        (-10.5, 10.5)
    );
    assert_eq!(track.notes[0].cells, ["8.00", "70", "old"]);
}
