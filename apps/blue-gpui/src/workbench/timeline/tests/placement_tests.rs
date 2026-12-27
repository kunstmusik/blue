use super::*;
use gpui::{Bounds, MouseButton::Left, MouseExitEvent, Pixels, Point};

fn setup_snapped(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    let xml = TARGETS.replacen(
        "<score>",
        "<score><timeState><snapEnabled>true</snapEnabled><snapValue>BEAT</snapValue></timeState>",
        1,
    );
    setup(cx, &xml)
}

fn block(view: &mut VisualTestContext) -> Bounds<Pixels> {
    view.debug_bounds(FIRST).unwrap()
}

fn drag(
    view: &mut VisualTestContext,
    from: Point<Pixels>,
    dx: f32,
    modifiers: Modifiers,
) -> Point<Pixels> {
    let to = from + point(px(dx), px(0.));
    view.simulate_mouse_move(from, None, modifiers);
    view.simulate_mouse_down(from, Left, modifiers);
    view.simulate_mouse_move(to, Left, modifiers);
    view.run_until_parked();
    to
}

fn close_to(a: Pixels, b: Pixels) {
    assert!(
        (a - b).abs() <= px(1.),
        "{a:?} should be within one pixel of {b:?}"
    );
}

#[gpui::test]
fn nested_move_previews_locally_while_click_picks_and_undo_restores(cx: &mut TestAppContext) {
    let (_dir, _, p, mut view) = setup_snapped(cx);
    let groups = |cx: &App| p.read(cx).history().unwrap().document().score_timeline();
    let xml = |cx: &App| {
        p.read(cx)
            .history()
            .unwrap()
            .document()
            .project()
            .unwrap()
            .save_xml()
    };
    let csd = |cx: &App| p.read(cx).csd().unwrap().to_owned();
    let selected = |cx: &App| p.read(cx).selected_score().unwrap().to_owned();
    let revision = |cx: &App| p.read(cx).transport().unwrap().patch.revision;
    let original = cx.read(groups);
    let original_xml = cx.read(xml);
    let original_csd = cx.read(csd);
    let original_selection = cx.read(selected);
    let original_revision = cx.read(revision);
    open_group(&mut view, SECOND);
    let before = block(&mut view);
    let dx = f32::from(before.size.width) * 0.65;
    let mods = Modifiers::default();
    let release = drag(&mut view, before.center(), dx, mods);
    let preview = block(&mut view);
    close_to(preview.left(), before.left() + before.size.width / 2.);
    close_to(preview.size.width, before.size.width);
    assert_eq!(cx.read(revision), original_revision);
    assert_eq!(cx.read(selected), original_selection);
    assert_eq!(cx.read(xml), original_xml);
    assert_eq!(cx.read(csd), original_csd);
    view.simulate_mouse_up(release, Left, mods);
    view.simulate_mouse_up(release, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(revision), original_revision + 1);
    assert_eq!(cx.read(selected), original_selection);
    close_to(block(&mut view).left(), preview.left());
    let moved = cx.read(groups);
    let objects = &moved[0].layers[0].objects;
    let nested = &objects[1].layers[0].objects[0];
    assert_eq!(objects[0], original[0].layers[0].objects[0]);
    assert_eq!(nested.name, objects[0].name);
    assert_eq!(
        nested.target,
        original[0].layers[0].objects[1].layers[0].objects[0].target
    );
    assert_eq!((nested.start_beat, nested.duration_beats), (1., 2.));
    assert_ne!(cx.read(csd), original_csd);
    assert!(cx.read(|cx| p.read(cx).history().unwrap().dirty()));

    // No intervening focus change or private project action. The Score's
    // actual post-drag focus path must accept the standard shortcuts.
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    view.simulate_keystrokes(&format!("{modifier}-z"));
    view.run_until_parked();
    assert_eq!(cx.read(xml), original_xml);
    assert!(!cx.read(|cx| p.read(cx).history().unwrap().dirty()));
    view.simulate_keystrokes(&format!("{modifier}-shift-z"));
    view.run_until_parked();
    assert_eq!(cx.read(groups), moved);
    #[cfg(target_os = "windows")]
    {
        view.simulate_keystrokes("ctrl-z");
        view.run_until_parked();
        assert_eq!(cx.read(xml), original_xml);
        view.simulate_keystrokes("ctrl-y");
        view.run_until_parked();
        assert_eq!(cx.read(groups), moved);
    }

    click(&mut view, FIRST);
    let nested_id = nested.target.as_deref().unwrap();
    assert_eq!(cx.read(selected), nested_id);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    close_to(block(&mut view).left(), before.left());
    assert_eq!(cx.read(selected), nested_id);
    assert_eq!(cx.read(xml), original_xml);
    assert_eq!(cx.read(csd), original_csd);
    assert!(!cx.read(|cx| p.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(selected), nested_id);
    assert_eq!(cx.read(groups), moved);
    close_to(block(&mut view).left(), preview.left());
    assert!(cx.read(|cx| p.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn resize_edges_preview_and_preserve_the_opposite_edge(cx: &mut TestAppContext) {
    let (_dir, _, p, mut view) = setup_snapped(cx);
    let geometry = |cx: &App| {
        let groups = p.read(cx).history().unwrap().document().score_timeline();
        let item = &groups[0].layers[0].objects[0];
        (item.start_beat, item.duration_beats)
    };
    let before = block(&mut view);
    let right = point(before.right() - px(2.), before.center().y);
    let mods = Modifiers::default();
    let release = drag(&mut view, right, 57., mods);
    let expanded = block(&mut view);
    close_to(expanded.left(), before.left());
    close_to(expanded.right(), before.right() + px(100.));
    assert_eq!(cx.read(geometry), (0., 2.));
    view.simulate_mouse_up(release, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(geometry), (0., 3.));

    let left = point(expanded.left() + px(2.), expanded.center().y);
    let release = drag(&mut view, left, 38., SHIFT);
    let trimmed = block(&mut view);
    close_to(trimmed.left(), expanded.left() + px(38.));
    close_to(trimmed.right(), expanded.right());
    assert_eq!(cx.read(geometry), (0., 3.));
    view.simulate_mouse_up(release, Left, SHIFT);
    view.run_until_parked();
    let (start, duration) = cx.read(geometry);
    assert!((start - 0.38).abs() < 1e-9);
    assert!((start + duration - 3.).abs() < 1e-9);
    view.dispatch_action(crate::UndoProject);
    assert_eq!(cx.read(geometry), (0., 3.));
    view.dispatch_action(crate::UndoProject);
    assert_eq!(cx.read(geometry), (0., 2.));
    view.dispatch_action(crate::RedoProject);
    view.dispatch_action(crate::RedoProject);
    assert_eq!(cx.read(geometry), (start, duration));
}

#[gpui::test]
fn interrupted_placement_discards_the_preview_and_consumes_no_history(cx: &mut TestAppContext) {
    let (_dir, _, p, mut view) = setup_snapped(cx);
    let base = |cx: &App| p.read(cx).transport().unwrap().patch.clone();
    let before = cx.read(base);
    for interrupted in [
        "escape",
        "blur",
        "button lost",
        "window exit",
        "zoom",
        "outside",
    ] {
        let original = block(&mut view);
        let release = drag(&mut view, original.center(), 150., SHIFT);
        assert_ne!(block(&mut view).left(), original.left());
        let release = match interrupted {
            "escape" => {
                view.simulate_keystrokes("escape");
                release
            }
            "blur" => {
                view.update(|w, cx| w.blur(cx));
                release
            }
            "button lost" => {
                view.simulate_mouse_move(release, None, SHIFT);
                release
            }
            "window exit" => {
                view.simulate_event(MouseExitEvent {
                    position: release,
                    pressed_button: Some(Left),
                    modifiers: SHIFT,
                });
                release
            }
            "zoom" => {
                view.dispatch_action(zoom::ZoomIn);
                view.run_until_parked();
                block(&mut view).center()
            }
            _ => point(px(2.), px(2.)),
        };
        view.simulate_mouse_up(release, Left, SHIFT);
        view.run_until_parked();
        assert_eq!(cx.read(base), before, "{interrupted}");
        assert!(!cx.read(|cx| p.read(cx).history().unwrap().dirty()));
        if interrupted != "zoom" {
            assert_eq!(block(&mut view), original, "{interrupted}");
        }
    }
}

#[gpui::test]
fn drag_settles_selected_text_and_an_undo_cancels_the_gesture(cx: &mut TestAppContext) {
    let (_dir, _, p, mut view) = setup_snapped(cx);
    let base = |cx: &App| p.read(cx).transport().unwrap().patch.clone();
    let before = cx.read(base);
    let first = block(&mut view);
    let mods = Modifiers::default();
    edit(&mut view, &p, "i1 0 2 660 0.2");
    let release = drag(&mut view, first.center(), 100., mods);
    assert!(!cx.has_pending_prompt());
    assert_eq!(cx.read(base).revision, before.revision + 1);
    assert!(!cx.read(|cx| p.read(cx).pending(cx)));
    assert_ne!(block(&mut view), first);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(block(&mut view), first);
    let undone = cx.read(base);
    assert!(undone.revision > before.revision);
    view.simulate_mouse_up(release, Left, mods);
    view.run_until_parked();
    assert_eq!(cx.read(base), undone);
    assert!(!cx.read(|cx| p.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn nested_pattern_sources_remain_clickable_without_a_placement_preview(cx: &mut TestAppContext) {
    let xml = TARGETS.replace("  </score>", r#"
      <patternsLayerGroup name="Parts"><patternBeatsLength>4</patternBeatsLength>
        <patternLayers><patternLayer name="Control">
          <soundObject type="blue.soundObject.PolyObject">
            <soundLayer name="Inside">
              <soundObject type="blue.soundObject.GenericScore"><name>Pattern phrase</name><score>i1 0 1 550 0.2</score></soundObject>
            </soundLayer>
          </soundObject>
          <patternData>11</patternData>
        </patternLayer></patternLayers>
      </patternsLayerGroup>
    </score>"#);
    let (_dir, _, p, mut view) = setup(cx, &xml);
    super::header_context::menu(&mut view, "timeline-layer-name-1-0");
    click(&mut view, "score-header-Edit Sound Object");
    let before = block(&mut view);
    let mods = Modifiers::default();
    let release = drag(&mut view, before.center(), 100., mods);
    assert_eq!(block(&mut view), before);
    view.simulate_mouse_up(release, Left, mods);
    view.run_until_parked();
    click(&mut view, FIRST);
    cx.read(|cx| {
        let editor = p.read(cx);
        assert_eq!(editor.selected_phrase().unwrap().1.name, "Pattern phrase");
        assert!(!editor.history().unwrap().dirty());
    });
}

#[gpui::test]
fn preview_stacks_overlapping_siblings_and_escape_restores_original_lane(cx: &mut TestAppContext) {
    let (_dir, _, p, mut view) = setup_snapped(cx);
    let before = block(&mut view);
    let other = view.debug_bounds(SECOND).unwrap();
    assert_eq!(other.top(), before.top());
    let mods = Modifiers::default();
    let release = drag(
        &mut view,
        before.center(),
        f32::from(other.left() - before.left()),
        mods,
    );
    let preview = block(&mut view);
    let sibling = view.debug_bounds(SECOND).unwrap();
    close_to(preview.left(), sibling.left());
    assert!(preview.bottom() <= sibling.top() || preview.top() >= sibling.bottom());
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(release, Left, mods);
    view.run_until_parked();
    assert_eq!(block(&mut view), before);
    assert_eq!(view.debug_bounds(SECOND).unwrap(), other);
    assert!(!cx.read(|cx| p.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn resize_can_extend_the_score_past_the_old_canvas_limit(cx: &mut TestAppContext) {
    let xml = TARGETS.replacen(
        "<csoundBeats>2</csoundBeats>",
        "<csoundBeats>654</csoundBeats>",
        1,
    );
    let (_dir, shell, p, mut view) = setup(cx, &xml);
    let scroll = cx.read(|cx| {
        shell
            .read(cx)
            .timeline
            .as_ref()
            .unwrap()
            .read(cx)
            .scroll
            .clone()
    });
    scroll.set_offset(point(px(-65000.), px(0.)));
    view.update(|w, _| w.refresh());
    view.run_until_parked();
    let before = block(&mut view);
    let right = point(before.right() - px(2.), before.center().y);
    let release = drag(&mut view, right, 100., SHIFT);
    view.simulate_mouse_up(release, Left, SHIFT);
    view.run_until_parked();
    let duration = cx.read(|cx| {
        p.read(cx).history().unwrap().document().score_timeline()[0].layers[0].objects[0]
            .duration_beats
    });
    assert!((duration - 655.).abs() < 0.01, "duration {duration}");
}

#[gpui::test]
fn triplet_drag_uses_release_modifiers_and_preserves_bypassed_starts(cx: &mut TestAppContext) {
    let xml = TARGETS.replacen(
        "<score>",
        "<score><timeState><snapEnabled>true</snapEnabled><snapValue>QUARTER_TRIPLET</snapValue></timeState>",
        1,
    );
    let (_dir, _, project, mut view) = setup(cx, &xml);
    let start = |cx: &App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_timeline()[0]
            .layers[0]
            .objects[0]
            .start_beat
    };
    let plain = Modifiers::default();
    let before = block(&mut view);
    let at = drag(&mut view, before.center(), 60., plain);
    close_to(block(&mut view).left(), before.left() + px(200. / 3.));
    assert_eq!(cx.read(start), 0.);
    view.simulate_mouse_up(at, Left, SHIFT);
    view.run_until_parked();
    assert!((cx.read(start) - 0.6).abs() < 1e-6);

    let from = block(&mut view).center();
    let at = drag(&mut view, from, 31., plain);
    view.simulate_mouse_up(at, Left, plain);
    view.run_until_parked();
    // Snap the absolute destination, keeping the first drag off the grid on undo.
    assert_eq!(cx.read(start), 1.);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!((cx.read(start) - 0.6).abs() < 1e-6);
}
