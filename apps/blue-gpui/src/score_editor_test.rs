use super::{
    Playback, Workbench,
    zoom_test::{init, open},
};
use crate::{Input, project::Preview};
use gpui_kit::{
    self as gpui, Entity, Focusable, Modifiers, TestAppContext, VisualTestContext,
    component::dock::{DockPlacement, InsertTarget, PanelId},
    px, size,
};

const TARGETS: &str = include_str!("../../../rust/crates/blue-data/tests/targets.blue");
const FIRST: &str = "timeline-block-0-0-0";

fn setup(
    cx: &mut TestAppContext,
    xml: &str,
    edit: bool,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<Preview>,
    VisualTestContext,
) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("score.blue");
    std::fs::write(&path, xml).unwrap();
    let (shell, view) = open(cx, Input::from(Preview::open(path, edit)));
    view.simulate_resize(size(px(1300.), px(920.)));
    view.run_until_parked();
    let preview = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    (dir, shell, preview, view)
}

fn click(view: &mut VisualTestContext, id: &'static str) {
    let bounds = view
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"));
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

fn assert_editor(view: &mut VisualTestContext, p: &Entity<Preview>, text: &str) {
    let bounds = view.debug_bounds("project-score").unwrap();
    assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
    view.update(|window, cx| {
        let score = &p.read(cx).draft.as_ref().unwrap().score;
        assert_eq!(score.read(cx).value().as_ref(), text);
        assert!(score.focus_handle(cx).is_focused(window));
    });
}

#[gpui::test]
fn list_and_timeline_picks_replace_output(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, TARGETS, true);
    cx.read(|cx| {
        let bottom = &shell.read(cx).groups[2].1;
        assert_eq!(bottom[0].read(cx).title, "Score Object Editor");
        assert_eq!(bottom.last().unwrap().read(cx).title, "Output");
    });
    assert!(
        view.debug_bounds("project-score").unwrap().top()
            > view.debug_bounds(FIRST).unwrap().bottom()
    );
    for (id, expected) in [("score-1", "i1 0 2 550 0.2"), (FIRST, "i1 0 2 440 0.2")] {
        view.update(|window, cx| {
            shell.read(cx).area.clone().update(cx, |area, cx| {
                area.select_panel(shell.read(cx).output, window, cx)
            })
        });
        view.run_until_parked();
        assert!(view.debug_bounds("project-score").is_none());
        click(&mut view, id);
        assert_editor(&mut view, &p, expected);
    }
}

#[gpui::test]
fn hidden_editor_waits_for_discard_before_switching(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, TARGETS, true);
    let area = cx.read(|cx| shell.read(cx).area.clone());
    let score = cx.read(|cx| p.read(cx).draft.as_ref().unwrap().score.clone());
    view.update(|window, cx| {
        score.update(cx, |editor, cx| editor.set_value("draft", window, cx));
        area.update(cx, |area, cx| {
            area.toggle_dock(DockPlacement::Bottom, window, cx)
        });
    });
    view.run_until_parked();
    for answer in ["Cancel", "Discard"] {
        click(&mut view, "score-1");
        assert!(cx.has_pending_prompt());
        assert!(!cx.read(|cx| area.read(cx).is_dock_open(DockPlacement::Bottom)));
        cx.simulate_prompt_answer(answer);
        view.run_until_parked();
        if answer == "Cancel" {
            cx.read(|cx| {
                assert!(!area.read(cx).is_dock_open(DockPlacement::Bottom));
                assert_eq!(p.read(cx).draft.as_ref().unwrap().score, score);
                assert_eq!(score.read(cx).value().as_ref(), "draft");
            });
        }
    }
    assert!(cx.read(|cx| area.read(cx).is_dock_open(DockPlacement::Bottom)));
    assert_editor(&mut view, &p, "i1 0 2 550 0.2");
}

#[gpui::test]
fn list_pick_selects_moved_editor_without_opening_bottom(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx, TARGETS, true);
    view.update(|window, cx| {
        let shell = shell.read(cx);
        let panel = PanelId::from(shell.groups[2].1[0].entity_id());
        let timeline = PanelId::from(shell.groups[0].1[0].entity_id());
        shell.area.clone().update(cx, |area, cx| {
            let node = area
                .layout(DockPlacement::Center)
                .unwrap()
                .find_panel_node(timeline)
                .unwrap();
            area.move_panel(
                panel,
                InsertTarget::Tabs {
                    node,
                    ix: None,
                    activate: false,
                },
                window,
                cx,
            );
            assert!(
                area.layout(DockPlacement::Center)
                    .unwrap()
                    .contains_panel(panel)
            );
            area.select_panel(timeline, window, cx);
            area.toggle_dock(DockPlacement::Bottom, window, cx);
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds("project-score").is_none());
    click(&mut view, "score-1");
    assert_editor(&mut view, &p, "i1 0 2 550 0.2");
    assert!(!cx.read(|cx| {
        shell
            .read(cx)
            .area
            .read(cx)
            .is_dock_open(DockPlacement::Bottom)
    }));
}

fn assert_output_only(shell: &Entity<Workbench>, view: &mut VisualTestContext) {
    view.update(|_, cx| {
        let bottom = &shell.read(cx).groups[2].1;
        assert_eq!(bottom.len(), 1);
        assert_eq!(bottom[0].read(cx).title, "Output");
    });
    assert!(view.debug_bounds("project-score").is_none());
}

#[gpui::test]
fn read_only_project_keeps_output_only(cx: &mut TestAppContext) {
    let (_dir, shell, _p, mut view) = setup(cx, TARGETS, false);
    assert_output_only(&shell, &mut view);
}

#[gpui::test]
fn project_without_generic_score_keeps_output_only(cx: &mut TestAppContext) {
    let mut xml = TARGETS.to_owned();
    xml.replace_range(
        xml.find("<soundLayer ").unwrap()
            ..xml.rfind("</soundLayer>").unwrap() + "</soundLayer>".len(),
        "<soundLayer/>",
    );
    let (_dir, shell, p, mut view) = setup(cx, &xml, true);
    cx.read(|cx| {
        assert!(
            p.read(cx)
                .history
                .as_ref()
                .unwrap()
                .document()
                .score_targets()
                .is_empty()
        )
    });
    assert_output_only(&shell, &mut view);
}

#[gpui::test]
fn score_columns_and_selection_survive_commit_save_and_layout_changes(cx: &mut TestAppContext) {
    let (dir, shell, p, mut view) = setup(cx, TARGETS, true);
    let score = |cx: &gpui::App| p.read(cx).draft.as_ref().unwrap().score.clone();
    let original = cx.read(score);
    let line = format!("i1 0 2 330 0.2 ; {}\n; second line", "notes ".repeat(60));
    view.update(|window, cx| {
        original.update(cx, |e, cx| {
            e.set_value(line.clone(), window, cx);
            e.set_selected_range(7..10, cx);
            e.focus(window, cx);
        });
    });
    view.run_until_parked();
    let verify = |cx: &gpui::App| {
        let editor = score(cx);
        let state = editor.read(cx);
        assert_eq!(state.language_name().as_ref(), "csound");
        assert_eq!(state.display_map().wrap_row_count(), 2);
        assert_eq!(state.value().as_ref(), line);
        assert_eq!(state.selections(), vec![(7..10, false)]);
    };
    cx.read(verify);
    view.dispatch_action(crate::zoom::ZoomIn);
    view.update(|window, cx| shell.update(cx, |s, cx| s.layout(window, cx)));
    view.run_until_parked();
    assert_eq!(cx.read(score), original);
    cx.read(verify);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    cx.read(verify);
    let saved = Preview::open(dir.path().join("score.blue"), true);
    assert_eq!(
        saved.history.unwrap().document().score_targets()[0].text,
        line
    );
    cx.read(|cx| assert!(!p.read(cx).history.as_ref().unwrap().dirty()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| score(cx).read(cx).value()).as_ref(),
        "i1 0 2 440 0.2"
    );
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(score(cx).read(cx).value().as_ref(), line);
        assert!(!p.read(cx).history.as_ref().unwrap().dirty());
    });
}

#[gpui::test]
fn identical_score_text_has_independent_editors(cx: &mut TestAppContext) {
    let (_dir, _shell, p, mut view) = setup(cx, &TARGETS.replace("550", "440"), true);
    let score = |cx: &gpui::App| p.read(cx).draft.as_ref().unwrap().score.clone();
    let initial = cx.read(score);
    click(&mut view, "score-1");
    let second = cx.read(score);
    assert_ne!(initial, second);
    view.update(|window, cx| {
        initial.update(cx, |e, cx| e.set_value("stale", window, cx));
        assert_eq!(second.read(cx).value().as_ref(), "i1 0 2 440 0.2");
        assert!(!p.read(cx).pending(cx));
    });
}

#[gpui::test]
fn score_caret_stays_in_view_when_the_dock_is_constrained(cx: &mut TestAppContext) {
    let (_dir, _shell, p, mut view) = setup(cx, include_str!("../samples/Untitled.blue"), true);
    let editor = cx.read(|cx| p.read(cx).draft.as_ref().unwrap().score.clone());
    let before = view.debug_bounds("project-score").unwrap();
    view.update(|window, cx| {
        editor.update(cx, |e, cx| {
            e.focus(window, cx);
            let end = e.value().len();
            e.set_selected_range(end..end, cx);
        });
    });
    view.run_until_parked();
    view.simulate_resize(size(px(780.), px(640.)));
    for step in 0..45 {
        if step == 19 {
            view.simulate_resize(size(px(480.), px(510.)));
        }
        if step == 20 {
            view.simulate_resize(size(px(780.), px(640.)));
        }
        if step < 20 {
            view.dispatch_action(crate::zoom::ZoomIn);
        } else {
            view.dispatch_action(crate::zoom::ZoomOut);
        }
        view.run_until_parked();
        let bounds = view.debug_bounds("project-score").unwrap();
        view.update(|window, cx| {
            let cursor = editor
                .read(cx)
                .prepaint_caret_geometry()
                .unwrap()
                .cursor_bounds();
            assert!(
                cursor.top() >= bounds.top().max(editor.read(cx).input_bounds().top()) - px(1.)
                    && cursor.bottom()
                        <= bounds.bottom().min(window.viewport_size().height) + px(1.)
                    && cursor.left()
                        >= editor.read(cx).input_bounds().left()
                            + editor.read(cx).line_number_width()
                            - px(1.)
                    && cursor.right() <= editor.read(cx).input_bounds().right() + px(1.),
                "zoom {:?} caret {cursor:?} beyond {bounds:?} input {:?} offset {:?}",
                window.rem_size(),
                editor.read(cx).input_bounds(),
                editor.read(cx).scroll_offset()
            );
        });
    }
    view.dispatch_action(crate::zoom::ActualSize);
    view.simulate_resize(size(px(1300.), px(920.)));
    view.run_until_parked();
    assert_eq!(view.debug_bounds("project-score").unwrap(), before);
}

#[gpui::test]
fn picking_the_same_score_reveals_a_caret_resized_while_unfocused(cx: &mut TestAppContext) {
    let (_dir, _shell, p, mut view) = setup(cx, include_str!("../samples/Untitled.blue"), true);
    let editor = cx.read(|cx| p.read(cx).draft.as_ref().unwrap().score.clone());
    let end = view.update(|window, cx| {
        editor.update(cx, |e, cx| {
            e.set_value(
                format!(
                    "{}i1 0 4 440 ; {}",
                    "; previous\n".repeat(100),
                    "last note ".repeat(6)
                ),
                window,
                cx,
            );
            e.focus(window, cx);
            let end = e.value().len();
            e.set_selected_range(end..end, cx);
            end
        })
    });
    view.run_until_parked();
    click(&mut view, "project-title");
    view.update(|window, cx| assert!(!editor.focus_handle(cx).is_focused(window)));
    view.simulate_resize(size(px(780.), px(640.)));
    for _ in 0..10 {
        view.dispatch_action(crate::zoom::ZoomIn);
    }
    view.run_until_parked();
    click(&mut view, "score-0");
    view.update(|window, cx| {
        assert!(editor.focus_handle(cx).is_focused(window));
        let state = editor.read(cx);
        assert_eq!(state.cursor(), end);
        let frame = state.prepaint_caret_geometry().unwrap();
        let caret = frame.cursor_bounds();
        let bounds = frame.input_bounds();
        assert!(
            caret.left() >= bounds.left() + state.line_number_width() - px(1.)
                && caret.right() <= bounds.right() + px(1.),
            "caret {caret:?} in {bounds:?}"
        );
    });
}
