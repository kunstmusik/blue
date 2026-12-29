use super::{click, setup};
use crate::{
    project::{InstrumentTab, ProjectEditor},
    workbench::registry::PanelKey,
};
use gpui_kit::{self as gpui, Entity, Focusable, TestAppContext, VisualTestContext};

pub(super) fn edit_page(
    view: &mut VisualTestContext,
    project: &Entity<ProjectEditor>,
    tab: InstrumentTab,
    text: &'static str,
) {
    view.update(|window, cx| {
        let p = project.read(cx);
        assert_eq!(p.instrument_tab(), tab);
        let editor = p.instrument_editor(tab).unwrap().clone();
        editor.update(cx, |e, cx| {
            e.set_value(text, window, cx);
            e.focus(window, cx);
        });
    });
    view.run_until_parked();
}

#[gpui::test]
fn hidden_text_and_score_apply_together_and_round_trip(cx: &mut TestAppContext) {
    let (dir, _shell, project, mut view) = setup(cx);
    let before = cx.read(|cx| project.read(cx).instruments().to_vec());
    click(&mut view, "instrument-1");
    edit_page(
        &mut view,
        &project,
        InstrumentTab::Body,
        "aTone poscil giLevel, 330\nout aTone, aTone",
    );
    click(&mut view, "orchestra-tab-global-orc");
    edit_page(
        &mut view,
        &project,
        InstrumentTab::GlobalOrc,
        "giLevel init 0.03",
    );
    click(&mut view, "orchestra-tab-global-sco");
    edit_page(
        &mut view,
        &project,
        InstrumentTab::GlobalSco,
        "; score <&>\n; second line",
    );
    click(&mut view, "orchestra-tab-comments");
    edit_page(
        &mut view,
        &project,
        InstrumentTab::Comments,
        "A & B\n\t<notes>",
    );
    click(&mut view, "orchestra-tab-editor");
    assert_eq!(
        cx.read(|cx| project.read(cx).instrument_tab()),
        InstrumentTab::GlobalSco
    );
    click(&mut view, "orchestra-tab-udo");
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    view.update(|w, cx| {
        let score = project.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |e, cx| e.set_value("i2 0 1", w, cx));
    });
    view.run_until_parked();
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let after = cx.read(|cx| {
        let p = project.read(cx);
        assert!(!p.pending(cx));
        let h = p.history().unwrap();
        assert!(!h.dirty());
        assert_eq!(h.undo_label(), Some("Edit score and instrument"));
        assert_eq!(p.instruments()[0], before[0]);
        assert_eq!(p.instruments()[2], before[2]);
        assert_eq!(p.instruments()[1].id, before[1].id);
        let csd = p.csd().unwrap();
        assert!(csd.contains("giLevel init 0.03") && csd.contains("poscil giLevel, 330"));
        h.document().project().unwrap().save_xml()
    });
    let reopened = ProjectEditor::open(dir.path().join("voices.blue"), true);
    let doc = reopened.history().unwrap().document();
    let v = &doc.instrument_targets()[1];
    assert_eq!(v.comment.as_deref(), Some("A & B\n\t<notes>"));
    assert_eq!(v.global_sco.as_deref(), Some("; score <&>\n; second line"));
    assert_eq!(v.global_orc.as_deref(), Some("giLevel init 0.03"));
    assert_eq!(doc.score_targets()[0].text, "i2 0 1");
    assert_eq!(doc.project().unwrap().save_xml(), after);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments(), before);
        assert_eq!(p.history().unwrap().undo_label(), None);
        assert!(p.history().unwrap().dirty());
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let h = project.read(cx).history().unwrap();
        assert_eq!(h.document().project().unwrap().save_xml(), after);
        assert!(!h.dirty());
    });
}

#[gpui::test]
fn a_hidden_comment_vetoes_switch_and_late_discard(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    click(&mut view, "orchestra-tab-comments");
    edit_page(&mut view, &project, InstrumentTab::Comments, "pending");
    click(&mut view, "orchestra-tab-editor");
    click(&mut view, "instrument-1");
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    click(&mut view, "instrument-1");
    view.update(|w, cx| {
        let hidden = project
            .read(cx)
            .instrument_editor(InstrumentTab::Comments)
            .unwrap()
            .clone();
        hidden.update(cx, |e, cx| e.set_value("newer", w, cx));
    });
    cx.simulate_prompt_answer("Discard");
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(p.pending(cx));
        assert_eq!(
            p.selected_instrument(),
            Some(p.instruments()[0].id.as_str())
        );
        assert_eq!(
            p.instrument_editor(InstrumentTab::Comments)
                .unwrap()
                .read(cx)
                .value()
                .as_ref(),
            "newer"
        );
        assert!(!p.history().unwrap().dirty());
    });
    click(&mut view, "instrument-1");
    cx.simulate_prompt_answer("Apply");
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(
            p.selected_instrument(),
            Some(p.instruments()[1].id.as_str())
        );
        assert_eq!(p.instruments()[0].comment.as_deref(), Some("newer"));
        assert!(!p.pending(cx));
    });
}

#[gpui::test]
fn floating_orchestra_reveals_the_visible_editor_and_keeps_it_on_save(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let id = view.update(|window, cx| {
        shell.update(cx, |s, cx| {
            let id = s
                .pane_for(PanelKey::Orchestra, cx)
                .unwrap()
                .entity_id()
                .into();
            s.float_panels(id, false, window, cx);
            id
        })
    });
    view.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut frame = VisualTestContext::from_window(host, cx);
    click(&mut frame, "orchestra-tab-comments");
    edit_page(
        &mut frame,
        &project,
        InstrumentTab::Comments,
        "written in its own window",
    );
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    frame.dispatch_action(crate::SaveProject);
    frame.run_until_parked();
    frame.update(|window, cx| {
        let p = project.read(cx);
        assert!(!p.pending(cx));
        assert_eq!(
            p.instruments()[0].comment.as_deref(),
            Some("written in its own window")
        );
        assert!(
            p.instrument_editor(InstrumentTab::Comments)
                .unwrap()
                .focus_handle(cx)
                .is_focused(window)
        );
    });
    // A page that was focused in a different window must not keep
    // waking the owner once another page is showing.
    let comments = cx.read(|cx| {
        project
            .read(cx)
            .instrument_editor(InstrumentTab::Comments)
            .unwrap()
            .clone()
    });
    click(&mut frame, "orchestra-tab-editor");
    click(&mut frame, "orchestra-tab-global-sco");
    frame
        .executor()
        .advance_clock(std::time::Duration::from_secs(6));
    frame.run_until_parked();
    let observed = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = observed.clone();
    let _subscription =
        cx.update(|cx| cx.observe(&comments, move |_, _| count.set(count.get() + 1)));
    for _ in 0..5 {
        frame
            .executor()
            .advance_clock(std::time::Duration::from_millis(520));
        frame.run_until_parked();
    }
    assert_eq!(observed.get(), 0);
    click(&mut frame, "orchestra-tab-comments");
    frame.simulate_input("!");
    frame.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    click(&mut frame, "orchestra-tab-editor");
    click(&mut frame, "orchestra-tab-comments");
    frame.dispatch_action(gpui::component::input::Undo);
    frame.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).pending(cx)));
    frame.simulate_input("discard");
    frame.run_until_parked();
    frame.dispatch_action(crate::DiscardProject);
    frame.run_until_parked();
    let next = frame.update(|w, cx| {
        let p = project.read(cx);
        assert!(!p.pending(cx));
        let next = p
            .instrument_editor(InstrumentTab::Comments)
            .unwrap()
            .clone();
        assert_ne!(next, comments);
        assert!(next.focus_handle(cx).is_focused(w));
        next
    });
    let blink = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = blink.clone();
    let _blinking = cx.update(|cx| cx.observe(&next, move |_, _| count.set(count.get() + 1)));
    frame
        .executor()
        .advance_clock(std::time::Duration::from_millis(520));
    frame.run_until_parked();
    assert!(blink.get() > 0);
    view.update(|w, cx| shell.update(cx, |s, cx| s.dock_floating(id, false, w, cx)));
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    assert!(view.debug_bounds("orchestra-tab-comments").is_some());
}

#[gpui::test]
fn the_divider_resizes_without_moving_the_edit_and_zoom_keeps_comments_reachable(
    cx: &mut TestAppContext,
) {
    use gpui::{Modifiers, MouseButton::Left, point, px, size};
    let (_dir, _shell, project, mut view) = setup(cx);
    let first = view.debug_bounds("instrument-0").unwrap();
    let body = view.debug_bounds("instrument-body").unwrap();
    let panel = view.debug_bounds("orchestra").unwrap();
    assert!(
        (body.bottom() - panel.bottom()).abs() < px(28.),
        "{body:?} {panel:?}"
    );
    let divider = view.debug_bounds("orchestra-divider").unwrap();
    assert!((first.size.width - px(300.)).abs() <= px(2.));
    assert!((divider.size.width - px(12.)).abs() <= px(1.));
    let start = divider.center();
    let end = start + point(px(60.), px(0.));
    let mods = Modifiers::default();
    edit_page(&mut view, &project, InstrumentTab::Body, "; draft");
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, Left, mods);
    view.simulate_mouse_move(end, Left, mods);
    view.simulate_mouse_up(end, Left, mods);
    view.run_until_parked();
    assert!(
        (view.debug_bounds("instrument-0").unwrap().size.width - first.size.width - px(60.)).abs()
            <= px(2.)
    );
    view.simulate_resize(size(px(900.), px(650.)));
    view.run_until_parked();
    view.dispatch_action(crate::zoom::ZoomIn);
    view.run_until_parked();
    let bounds = view.debug_bounds("orchestra").unwrap();
    for id in ["instrument-0", "orchestra-tab-comments", "instrument-body"] {
        let b = view.debug_bounds(id).unwrap();
        assert!(bounds.contains(&b.center()), "{id} {b:?} in {bounds:?}");
    }
    click(&mut view, "orchestra-tab-comments");
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instrument_tab(), InstrumentTab::Comments);
        assert_eq!(
            p.instrument_editor(InstrumentTab::Body)
                .unwrap()
                .read(cx)
                .value()
                .as_ref(),
            "; draft"
        );
        assert!(p.pending(cx));
        assert!(!p.history().unwrap().dirty());
    });
}

#[gpui::test]
fn comments_are_plain_text_even_when_typing_csound_punctuation(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    click(&mut view, "orchestra-tab-comments");
    view.simulate_input("(");
    view.run_until_parked();
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments()[0].comment.as_deref(), Some("("));
    });
}

#[gpui::test]
fn preview_has_no_authoring_panel(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = crate::test_support::open_score(cx, super::XML, false);
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).pane_for(PanelKey::Orchestra, cx).is_none()));
    assert!(view.debug_bounds("instrument-body").is_none());
}

#[gpui::test]
fn divider_joins_keyboard_traversal_and_escape_discards_the_preview(cx: &mut TestAppContext) {
    use gpui::{Modifiers, MouseButton::Left, point, px};
    let (_dir, _shell, _project, mut view) = setup(cx);
    let center = |v: &mut VisualTestContext| v.debug_bounds("orchestra-divider").unwrap().center();
    let before = center(&mut view);
    click(&mut view, "orchestra-divider");
    view.update(|w, cx| w.focus_prev(cx));
    view.run_until_parked();
    view.update(|w, cx| w.focus_next(cx));
    view.run_until_parked();
    view.simulate_keystrokes("right");
    view.run_until_parked();
    let start = center(&mut view);
    assert_eq!(start.x, before.x + px(24.));
    let mods = Modifiers::default();
    let end = start + point(px(60.), px(0.));
    view.simulate_mouse_down(start, Left, mods);
    view.simulate_mouse_move(end, Left, mods);
    view.run_until_parked();
    assert_eq!(center(&mut view), end);
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(end, Left, mods);
    view.run_until_parked();
    assert_eq!(center(&mut view), start);
}

#[gpui::test]
fn revealing_orchestra_at_max_zoom_reprojects_a_manually_resized_bottom_dock(
    cx: &mut TestAppContext,
) {
    use gpui::{px, size};
    let (_dir, shell, _project, mut view) = setup(cx);
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    view.update(|window, cx| {
        shell.update(cx, |s, cx| {
            let id = s
                .pane_for(PanelKey::ScoreEditor, cx)
                .unwrap()
                .entity_id()
                .into();
            s.resize_group(id, Some(100.), window, cx);
        })
    });
    view.simulate_resize(size(px(900.), px(650.)));
    view.run_until_parked();
    for _ in 0..20 {
        view.dispatch_action(crate::zoom::ZoomIn);
    }
    view.run_until_parked();
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    let panel = view.debug_bounds("orchestra").unwrap();
    assert!(panel.size.height > px(60.), "{panel:?}");
    // A direct Kit tab switch does not reset the Workbench geometry cache.
    view.update(|window, cx| {
        let s = shell.read(cx);
        let score = s.pane_for(PanelKey::Score, cx).unwrap().entity_id().into();
        s.area
            .clone()
            .update(cx, |area, cx| area.select_panel(score, window, cx));
    });
    view.run_until_parked();
    let editor = view.debug_bounds("project-score").unwrap();
    assert!(editor.size.height >= px(60.), "{editor:?}");
    view.dispatch_action(crate::zoom::ActualSize);
    view.simulate_resize(size(px(1300.), px(920.)));
    view.run_until_parked();
    cx.read(|cx| {
        let s = shell.read(cx);
        assert_eq!(
            s.area
                .read(cx)
                .dock_size(gpui::component::dock::DockPlacement::Bottom),
            Some(px(345.))
        );
    });
}

#[gpui::test]
fn at_maximum_zoom_the_panel_scrolls_to_actual_tab_and_editor_content(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent, point, px, size};
    let (_dir, _shell, project, mut view) = setup(cx);
    view.simulate_resize(size(px(900.), px(650.)));
    view.run_until_parked();
    for _ in 0..20 {
        view.dispatch_action(crate::zoom::ZoomIn);
        view.run_until_parked();
    }
    assert_eq!(cx.read(crate::zoom::percent), 300);
    let bounds = view.debug_bounds("orchestra").unwrap();
    assert!(bounds.size.height > px(60.), "{bounds:?}");
    let row = view.debug_bounds("instrument-0").unwrap();
    assert!(row.size.height >= px(95.));
    let scroll_to = |view: &mut VisualTestContext, id: &'static str| {
        let target = view.debug_bounds(id).unwrap().center();
        let position = point(bounds.left() + px(6.), bounds.top() + px(6.));
        view.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(bounds.center() - target),
            ..Default::default()
        });
        view.run_until_parked();
        let actual = view.debug_bounds(id).unwrap();
        assert!(
            bounds.contains(&actual.center()),
            "{id} {actual:?} in {bounds:?}, before {target:?}"
        );
    };
    scroll_to(&mut view, "orchestra-tab-comments");
    click(&mut view, "orchestra-tab-comments");
    assert_eq!(
        cx.read(|cx| project.read(cx).instrument_tab()),
        InstrumentTab::Comments
    );
    scroll_to(&mut view, "instrument-comments");
    assert!(
        view.debug_bounds("instrument-comments")
            .unwrap()
            .size
            .height
            > px(120.)
    );
    click(&mut view, "instrument-comments");
    view.update(|w, cx| {
        assert!(
            project
                .read(cx)
                .instrument_editor(InstrumentTab::Comments)
                .unwrap()
                .focus_handle(cx)
                .is_focused(w)
        )
    });
}
