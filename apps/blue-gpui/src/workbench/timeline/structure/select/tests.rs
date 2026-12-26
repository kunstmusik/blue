use super::{Query, Section, TimelineGroup, selection::object_selection_target};
use crate::test_support::TARGETS;
use blue_data::project::ProjectDocument;

const TRACK: &str =
    include_str!("../../../../../../../rust/fixtures/mixer-track-audio-interleaved.blue");

fn groups(xml: &str, prefix: &str) -> Vec<TimelineGroup> {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "selection", prefix);
    assert!(report.ok, "{:?}", report.diagnostics);
    doc.keyed_score_timeline()
}

fn section(group: &TimelineGroup) -> Section<'_> {
    Section {
        name: &group.name,
        kind: group.kind,
        placement_enabled: true,
        layers: &group.layers,
    }
}

#[test]
fn edges_include_zero_length_exclude_crossings_and_keep_authored_order() {
    let mut sound = groups(TARGETS, "sound").remove(0);
    let mut tracks = groups(TRACK, "tracks").remove(0);
    let [before, crossing] = sound.layers[0].objects.as_mut_slice() else {
        panic!()
    };
    before.start_beat = 1.;
    before.duration_beats = 3.;
    crossing.start_beat = 3.;
    crossing.duration_beats = 2.;
    let [after, zero] = tracks.layers[0].objects.as_mut_slice() else {
        panic!()
    };
    after.start_beat = 4.;
    after.duration_beats = 2.;
    zero.start_beat = 4.;
    zero.duration_beats = 0.;
    for row in &mut tracks.layers {
        row.clips.clear();
    }
    let layer = sound.layers[0].key.to_opaque_id();
    let sound_ids = sound.layers[0]
        .objects
        .iter()
        .map(object_selection_target)
        .collect::<Vec<_>>();
    let track_ids = tracks.layers[0]
        .objects
        .iter()
        .map(object_selection_target)
        .collect::<Vec<_>>();
    let sections = [
        section(&sound),
        Section {
            placement_enabled: false,
            ..section(&tracks)
        },
        section(&tracks),
    ];
    assert_eq!(
        Query::Layer.targets(&sections, &layer, 4.).unwrap(),
        sound_ids
    );
    assert_eq!(
        Query::Before.targets(&sections, &layer, 4.).unwrap(),
        [sound_ids[0].clone(), track_ids[1].clone()]
    );
    assert_eq!(
        Query::After.targets(&sections, &layer, 4.).unwrap(),
        track_ids
    );
    assert!(
        Query::After
            .targets(&sections, &layer, 9.)
            .unwrap()
            .is_empty()
    );
    assert_eq!(Query::Layer.targets(&sections, "missing", 4.), None);
}

#[test]
fn authored_clip_slots_survive_ties_and_unresolved_bounds() {
    let mut group = groups(TRACK, "tracks").remove(0);
    group.layers.truncate(1);
    let row = &mut group.layers[0];
    let layer = row.key.to_opaque_id();
    row.clips[0].start_beat = Some(4.);
    row.clips[1].start_beat = Some(4.);
    let ids = vec![
        row.clips[0].key.to_opaque_id(),
        row.objects[0].target.clone().unwrap(),
        row.clips[1].key.to_opaque_id(),
        row.objects[1].target.clone().unwrap(),
    ];
    assert_eq!(
        Query::After
            .targets(&[section(&group)], &layer, 4.)
            .unwrap(),
        ids
    );
    assert_eq!(
        Query::Layer
            .targets(&[section(&group)], &layer, 4.)
            .unwrap(),
        ids
    );
    group.layers[0].clips[0].duration_beats = None;
    group.layers[0].clips[1].start_beat = None;
    assert_eq!(
        Query::Layer
            .targets(&[section(&group)], &layer, 4.)
            .unwrap(),
        ids
    );
    assert_eq!(
        Query::After
            .targets(&[section(&group)], &layer, 4.)
            .unwrap(),
        [ids[0].clone(), ids[1].clone(), ids[3].clone()]
    );
    assert_eq!(
        Query::Before
            .targets(&[section(&group)], &layer, 6.)
            .unwrap(),
        [ids[1].clone()]
    );
}

use crate::workbench::{
    library_transfer,
    timeline::tests::{click, replace_field, setup, zoom_score},
};
use gpui_kit::{
    self as gpui, App, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px,
};

fn menu(view: &mut VisualTestContext, row: &'static str, x: gpui::Pixels) {
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    let y = view.debug_bounds(row).unwrap().center().y;
    let at = point(x, y);
    let mods = Modifiers::default();
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, MouseButton::Right, mods);
    view.simulate_mouse_up(at, MouseButton::Right, mods);
    view.run_until_parked();
}

const TOP: &str = "timeline-lane-0-0";
const LAYER: &str = "score-select-Select Layer";
const AFTER: &str = "score-select-Select All After";
const BEFORE: &str = "score-select-Select All Before";

#[gpui::test]
fn track_menu_preserves_clip_first_selection_and_leaves_project_and_header_alone(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup(cx, TRACK);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    click(&mut view, "timeline-mute-0-0");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).history().unwrap().redo_label().is_some()));
    click(&mut view, "timeline-layer-name-0-1");
    let row = cx.read(|cx| timeline.read(cx).groups[0].layers[0].clone());
    let expected = [
        row.clips[0].key.to_opaque_id(),
        row.objects[0].target.clone().unwrap(),
        row.clips[1].key.to_opaque_id(),
        row.objects[1].target.clone().unwrap(),
    ];
    let state = |cx: &App| {
        let p = project.read(cx);
        let h = p.history().unwrap();
        let s = timeline.read(cx);
        let player = s.player.read(cx);
        (
            h.document().project().unwrap().save_xml(),
            h.document().revision(),
            h.dirty(),
            h.undo_label(),
            h.redo_label(),
            library_transfer::generation(cx),
            s.layer_selection.keys.clone(),
            p.midi_routing.target(),
            player.active(),
            player.elapsed(),
        )
    };
    let before = cx.read(state);
    let x = view.debug_bounds(TOP).unwrap().left() + px(12.);
    menu(&mut view, TOP, x);
    click(&mut view, LAYER);
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.score_selection(), expected);
        assert_eq!(p.selected_track_clip(), Some(expected[0].as_str()));
        assert_eq!(timeline.read(cx).visible_selection(cx), expected);
        assert!(!shell.read(cx).can_audition(cx));
    });
    assert_eq!(cx.read(state), before);
    menu(&mut view, TOP, x);
    click(&mut view, AFTER);
    assert_eq!(cx.read(|cx| project.read(cx).score_selection().len()), 5);
    menu(&mut view, TOP, x);
    click(&mut view, BEFORE);
    cx.read(|cx| {
        assert!(project.read(cx).score_selection().is_empty());
        assert!(project.read(cx).selected_track_clip().is_none());
    });
    assert_eq!(cx.read(state), before);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn sound_menu_uses_unsnapped_scrolled_zoomed_beat_and_excludes_descendants(
    cx: &mut TestAppContext,
) {
    let xml = TARGETS
        .replacen(
            "<score>",
            "<score><timeState><snapEnabled>true</snapEnabled><snapValue>BEAT</snapValue></timeState>",
            1,
        )
        .replace(
            r#"<soundLayer name="Layer 1">"#,
            r#"<soundLayer name="Blank"/><soundLayer name="Layer 1">"#,
        );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    zoom_score(&mut view, true);
    timeline.update(cx, |s, cx| {
        s.scroll.set_offset(point(px(-72.), px(0.)));
        cx.notify();
    });
    view.run_until_parked();
    let row = cx.read(|cx| {
        let s = timeline.read(cx);
        assert!(s.zoom > 0 && s.scroll.offset().x < px(0.));
        s.groups[0].layers[1].clone()
    });
    let first = row.objects[0].target.clone().unwrap();
    let second = row.objects[1].key.to_opaque_id();
    let selected = |cx: &App| project.read(cx).score_selection().to_vec();
    let blank = TOP;
    let edge = view.debug_bounds("timeline-block-0-1-1").unwrap().left();
    menu(&mut view, blank, edge - px(12.));
    click(&mut view, BEFORE);
    assert!(cx.read(selected).is_empty());
    menu(&mut view, blank, edge - px(12.));
    click(&mut view, AFTER);
    assert_eq!(cx.read(selected), [second]);
    assert_eq!(
        cx.read(|cx| project.read(cx).inspected_object().cloned()),
        Some(row.objects[1].key.clone())
    );
    menu(&mut view, blank, edge + px(12.));
    click(&mut view, BEFORE);
    assert_eq!(cx.read(selected), [first]);
    menu(&mut view, blank, edge + px(12.));
    click(&mut view, AFTER);
    assert!(cx.read(selected).is_empty());
}

#[gpui::test]
fn rejected_property_draft_and_dismissal_cannot_clear_or_redirect_selection(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    click(&mut view, "timeline-block-0-0-1");
    let x = view.debug_bounds("timeline-block-0-0-1").unwrap().right() + px(16.);
    let state = |cx: &App| {
        let p = project.read(cx);
        (
            p.score_selection().to_vec(),
            p.inspected_object().cloned(),
            p.history().unwrap().document().revision(),
        )
    };
    let initial = cx.read(state);
    menu(&mut view, TOP, x);
    assert!(view.debug_bounds(LAYER).is_some());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert_eq!(cx.read(state), initial);
    replace_field(&mut view, "score-properties-duration", "0");
    menu(&mut view, TOP, x);
    if view.debug_bounds(LAYER).is_some() {
        click(&mut view, LAYER);
    }
    assert_eq!(cx.read(state), initial);
    assert!(cx.read(|cx| shell.read(cx).property_draft(cx)));
    replace_field(&mut view, "score-properties-duration", "1");
    // The independent edit changes geometry. Open a fresh menu only
    // after that edit publishes and the new row has been projected.
    view.update(|window, cx| {
        assert!(shell.update(cx, |s, cx| s.settle_editor_drafts(window, cx)));
    });
    view.run_until_parked();
    assert_eq!(cx.read(state).2, initial.2 + 1);
    menu(&mut view, TOP, x);
    click(&mut view, LAYER);
    assert!(!cx.read(|cx| shell.read(cx).property_draft(cx)));
    assert_eq!(cx.read(state).0.len(), 2);
    assert_eq!(cx.read(state).2, initial.2 + 1);
}

#[gpui::test]
fn nested_menu_clears_without_root_fallback_and_navigation_revokes_it(cx: &mut TestAppContext) {
    use crate::workbench::timeline::Navigate;
    let xml = TARGETS.replace(
        r#"<soundLayer name="Inner">"#,
        r#"<soundLayer name="Blank"/><soundLayer name="Inner">"#,
    );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let key = view.update(|_, cx| timeline.read(cx).groups[0].layers[0].objects[1].key.clone());
    timeline.update(cx, |s, cx| s.navigate(&Navigate::Enter(key), cx));
    view.run_until_parked();
    click(&mut view, "timeline-block-0-1-0");
    assert_eq!(cx.read(|cx| project.read(cx).score_selection().len()), 1);
    // The root has an object starting at beat two, the inner view does not.
    let x = view.debug_bounds(TOP).unwrap().left() + px(12.);
    menu(&mut view, TOP, x);
    click(&mut view, AFTER);
    assert!(cx.read(|cx| project.read(cx).score_selection().is_empty()));
    menu(&mut view, TOP, x);
    assert!(view.debug_bounds(LAYER).is_some());
    timeline.update(cx, |s, cx| s.navigate(&Navigate::Ancestor(0), cx));
    view.run_until_parked();
    assert!(view.debug_bounds(LAYER).is_none());
    view.simulate_keystrokes("down down enter");
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).score_selection().is_empty()));
}

#[gpui::test]
fn keyboard_boundary_reaches_offscreen_rows_but_a_scroll_dismisses_the_menu(
    cx: &mut TestAppContext,
) {
    let xml = TARGETS.replace(
        r#"<soundLayer name="Layer 1">"#,
        &format!(
            r#"{}<soundLayer name="Layer 1">"#,
            r#"<soundLayer name="Blank"/>"#.repeat(60)
        ),
    );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let x = view.debug_bounds(TOP).unwrap().left() + px(12.);
    menu(&mut view, TOP, x);
    assert!(view.debug_bounds(AFTER).is_some());
    // Add SoundObject, Select Layer, Select All Before, Select All After.
    view.simulate_keystrokes("down down down down enter");
    view.run_until_parked();
    let expected = cx.read(|cx| {
        timeline.read(cx).groups[0].layers[60].objects[1]
            .key
            .to_opaque_id()
    });
    assert_eq!(
        cx.read(|cx| project.read(cx).score_selection().to_vec()),
        [expected]
    );
    menu(&mut view, TOP, x);
    assert!(view.debug_bounds(LAYER).is_some());
    timeline.update(cx, |s, cx| {
        s.scroll.set_offset(point(px(0.), px(-120.)));
        cx.notify();
    });
    view.run_until_parked();
    assert!(view.debug_bounds(LAYER).is_none());
    assert_eq!(cx.read(|cx| project.read(cx).score_selection().len()), 1);
}

#[gpui::test]
fn deleting_the_leading_track_rebinds_the_surviving_clip(cx: &mut TestAppContext) {
    use blue_data::project::{ProjectOperation, StructureEdit};
    let (_dir, shell, project, mut view) = setup(cx, TRACK);
    let x = view.debug_bounds(TOP).unwrap().left() + px(12.);
    menu(&mut view, TOP, x);
    click(&mut view, AFTER);
    let ids = cx.read(|cx| project.read(cx).score_selection().to_vec());
    assert_eq!(ids.len(), 5);
    view.update(|w, cx| {
        let document = project.read(cx).history().unwrap().document();
        let row = &document.keyed_score_timeline()[0].layers[0];
        let patch = document.structure_patch(StructureEdit::RemoveLayer {
            layer: row.key.to_opaque_id(),
        });
        shell.update(cx, |s, cx| {
            assert!(s.apply_project_command(ProjectOperation::Structure(patch).into(), w, cx))
        });
    });
    view.run_until_parked();
    cx.read(|cx| {
        let editor = project.read(cx);
        assert_eq!(editor.score_selection(), &ids[4..]);
        assert_eq!(editor.selected_track_clip(), Some(ids[4].as_str()));
        assert!(editor.inspected_object().is_none());
    });
}
