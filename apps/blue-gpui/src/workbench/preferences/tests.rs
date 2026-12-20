use super::{Envelope, Layout, PanelKey, Playback, VERSION, Workbench, locations, storage};
use crate::{Input, project::ProjectEditor, test_support};
use gpui_kit::{self as gpui, TestAppContext, VisualTestContext};
use gpui_kit::{
    App, Context, Entity, Window,
    component::dock::{DockPlacement, PanelId},
};

fn project(cx: &mut TestAppContext) -> (Entity<Workbench>, VisualTestContext) {
    test_support::open(cx, Input::from(ProjectEditor::untitled()))
}

fn id(shell: &Entity<Workbench>, key: PanelKey, cx: &App) -> PanelId {
    shell.read(cx).pane_for(key, cx).unwrap().entity_id().into()
}

fn change(
    shell: &Entity<Workbench>,
    view: &mut VisualTestContext,
    edit: impl FnOnce(&mut Workbench, &mut Window, &mut Context<Workbench>),
) {
    view.update(|w, cx| shell.update(cx, |s, cx| edit(s, w, cx)));
    view.run_until_parked();
}

#[gpui::test]
fn fresh_session_reopens_two_frames_and_recovers_rails_order_and_clean_history(
    cx: &mut TestAppContext,
) {
    test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let start =
        |cx: &mut TestAppContext| cx.update(|cx| storage::install(cx, Some(dir.path().to_owned())));
    start(cx);
    let (shell, mut main) = project(cx);
    let [editor, output, details, score] = cx.read(|cx| {
        [
            PanelKey::ScoreEditor,
            PanelKey::Output,
            PanelKey::Details,
            PanelKey::Score,
        ]
        .map(|k| id(&shell, k, cx))
    });
    main.dispatch_action(crate::ShowOutput);
    main.run_until_parked();
    change(&shell, &mut main, |s, w, cx| {
        s.move_panels(output, false, DockPlacement::Left, w, cx)
    });
    change(&shell, &mut main, |s, w, cx| {
        s.resize_group(output, Some(32.), w, cx)
    });
    change(&shell, &mut main, |s, w, cx| {
        s.minimize(details, false, w, cx)
    });
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    change(&shell, &mut main, |s, w, cx| {
        s.float_panels(editor, false, w, cx)
    });
    change(&shell, &mut main, |s, w, cx| {
        s.float_panels(score, false, w, cx)
    });
    let left = cx.read(|cx| {
        let s = shell.read(cx);
        assert_eq!(cx.windows().len(), 3);
        assert_eq!(locate_edge(s, output, cx), DockPlacement::Left);
        let layout = Layout::capture(s, cx).expect("complete layout");
        assert!(layout.prepare(s, cx).is_some(), "{layout:#?}");
        assert_eq!(layout.windows.len(), 2);
        assert_eq!(layout.rails.len(), 1);
        storage::flush(cx);
        s.area.read(cx).dock_size(DockPlacement::Left)
    });
    main.update(|w, _| w.remove_window());
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 0);
    start(cx);
    let text = std::fs::read_to_string(dir.path().join("workbench-project.json")).unwrap();
    assert!(text.contains("ScoreObjectEditorTopComponent"));
    assert!(!text.contains("entity_id") && !text.contains("NodeId") && !text.contains("Untitled"));
    let (next, mut view) = project(cx);
    let [new_editor, new_score, new_output, new_details] = cx.read(|cx| {
        [
            PanelKey::ScoreEditor,
            PanelKey::Score,
            PanelKey::Output,
            PanelKey::Details,
        ]
        .map(|k| id(&next, k, cx))
    });
    cx.read(|cx| {
        let s = next.read(cx);
        assert_ne!(new_editor, editor);
        assert_eq!(cx.windows().len(), 3, "{text}");
        assert!(s.frames.host(new_score).is_some());
        assert!(s.frames.host(new_editor).is_some());
        assert_eq!(s.rail_origins(cx)[0].0, new_details);
        assert_eq!(locate_edge(s, new_output, cx), DockPlacement::Left);
        assert_eq!(s.area.read(cx).dock_size(DockPlacement::Left), left);
        let Playback::Project(p) = &s.playback else {
            unreachable!()
        };
        assert!(!p.read(cx).history().unwrap().dirty());
    });
    change(&next, &mut view, |s, w, cx| {
        s.dock_floating(new_editor, false, w, cx)
    });
    cx.read(|cx| {
        assert_eq!(
            locate_edge(next.read(cx), new_editor, cx),
            DockPlacement::Bottom
        )
    });
    let draft = view.update(|w, cx| {
        let Playback::Project(p) = &next.read(cx).playback else {
            unreachable!()
        };
        let draft = p.read(cx).draft.as_ref().unwrap().score.clone();
        draft.update(cx, |e, cx| e.set_value("leave this unsaved", w, cx));
        draft
    });
    view.run_until_parked();
    view.dispatch_action(crate::ResetLayout);
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(cx.windows().len(), 1);
        let s = next.read(cx);
        let Playback::Project(p) = &s.playback else {
            unreachable!()
        };
        assert!(p.read(cx).pending(cx));
        assert_eq!(p.read(cx).draft.as_ref().unwrap().score, draft);
        assert_eq!(draft.read(cx).value().as_ref(), "leave this unsaved");
        assert!(!p.read(cx).history().unwrap().dirty());
        assert!(!s.area.read(cx).has_dock(DockPlacement::Left));
        storage::flush(cx);
    });
    start(cx);
    let (fresh, _) = project(cx);
    cx.read(|cx| {
        assert_eq!(cx.windows().len(), 2);
        assert!(!fresh.read(cx).area.read(cx).has_dock(DockPlacement::Left));
        assert_eq!(
            locate_edge(fresh.read(cx), fresh.read(cx).output, cx),
            DockPlacement::Bottom
        );
    });
}

#[gpui::test]
fn restores_the_opcode_frame_by_panel_key_and_can_dock_it(cx: &mut TestAppContext) {
    test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (shell, mut main) = project(cx);
    main.dispatch_action(crate::ShowOpcodes);
    main.run_until_parked();
    let original = cx.read(|cx| id(&shell, PanelKey::Opcodes, cx));
    change(&shell, &mut main, |s, w, cx| {
        s.float_panels(original, false, w, cx)
    });
    cx.read(|cx| {
        assert!(shell.read(cx).frames.host(original).is_some());
        let bytes = storage::load(cx, "project").unwrap();
        assert!(
            String::from_utf8(bytes)
                .unwrap()
                .contains(PanelKey::Opcodes.name())
        );
    });
    main.update(|w, _| w.remove_window());
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 0);

    let (restored, mut main) = project(cx);
    let (panel, host, area) = cx.read(|cx| {
        let panel = id(&restored, PanelKey::Opcodes, cx);
        assert_ne!(panel, original);
        let (host, area) = restored.read(cx).frames.host(panel).unwrap();
        (panel, host, area)
    });
    for _ in 0..2 {
        main.simulate_keystrokes(PanelKey::Opcodes.shortcut().unwrap());
        main.run_until_parked();
        cx.read(|cx| {
            assert_eq!(cx.windows().len(), 2);
            assert_eq!(
                restored.read(cx).frames.host(panel).unwrap(),
                (host, area.clone())
            );
            assert!(locations::selected(area.read(cx), panel));
        });
    }
    change(&restored, &mut main, |s, w, cx| {
        s.dock_floating(panel, false, w, cx)
    });
    cx.read(|cx| {
        let shell = restored.read(cx);
        assert_eq!(cx.windows().len(), 1);
        assert_eq!(locate_edge(shell, panel, cx), DockPlacement::Center);
        assert!(locations::selected(shell.area.read(cx), panel));
    });
}

fn locate_edge(s: &Workbench, id: PanelId, cx: &App) -> DockPlacement {
    locations::locate(s.area.read(cx), id).unwrap().placement
}

#[gpui::test]
fn reopening_preserves_a_large_manual_extent_across_a_constrained_resize(cx: &mut TestAppContext) {
    use gpui::{px, size};
    test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (shell, mut main) = project(cx);
    main.simulate_resize(size(px(1200.), px(900.)));
    main.run_until_parked();
    main.dispatch_action(crate::ShowOutput);
    main.run_until_parked();
    let output = cx.read(|cx| shell.read(cx).output);
    change(&shell, &mut main, |s, w, cx| {
        s.resize_group(output, Some(295.), w, cx)
    });
    let height = |s: &Entity<Workbench>, cx: &App| {
        s.read(cx)
            .area
            .read(cx)
            .dock_size(DockPlacement::Bottom)
            .unwrap()
    };
    let desired = cx.read(|cx| height(&shell, cx));
    assert!(desired > px(450.));
    main.simulate_resize(size(px(800.), px(480.)));
    main.run_until_parked();
    assert!(cx.read(|cx| height(&shell, cx)) < desired);
    let (other, view) = project(cx);
    view.simulate_resize(size(px(1200.), px(900.)));
    view.run_until_parked();
    assert_eq!(cx.read(|cx| height(&other, cx)), desired);
}

#[gpui::test]
fn passive_updates_from_a_second_project_cannot_reverse_an_explicit_reset(cx: &mut TestAppContext) {
    test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (first, mut main) = project(cx);
    let output = cx.read(|cx| first.read(cx).output);
    change(&first, &mut main, |s, w, cx| {
        s.move_panels(output, true, DockPlacement::Right, w, cx)
    });
    let (second, background) = project(cx);
    main.update(|w, _| w.activate_window());
    main.run_until_parked();
    main.dispatch_action(crate::ResetLayout);
    main.run_until_parked();
    let reset = cx.read(|cx| storage::load(cx, "project").unwrap());
    assert!(
        serde_json::from_slice::<Envelope>(&reset)
            .unwrap()
            .layout
            .is_none()
    );
    main.dispatch_action(crate::zoom::ZoomIn);
    main.run_until_parked();
    background.simulate_resize(gpui::size(gpui::px(720.), gpui::px(510.)));
    background.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            locate_edge(second.read(cx), second.read(cx).output, cx),
            DockPlacement::Right
        );
        assert_eq!(storage::load(cx, "project").unwrap(), reset);
    });
}

#[gpui::test]
fn rejected_saved_layout_is_atomic_and_profiles_are_isolated(cx: &mut TestAppContext) {
    test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (shell, mut view) = project(cx);
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    let before = cx.read(|cx| Layout::capture(shell.read(cx), cx).unwrap());
    let mut duplicate = before.clone();
    duplicate.regions[1].tree = duplicate.regions[0].tree.clone();
    let mut bogus = before.clone();
    bogus.regions[1].extent = Some(-42.);
    for layout in [duplicate, bogus] {
        assert!(cx.read(|cx| layout.prepare(shell.read(cx), cx).is_none()));
        assert_eq!(
            cx.read(|cx| Layout::capture(shell.read(cx), cx).unwrap()),
            before
        );
    }
    for bytes in [
        b"{bad".to_vec(),
        br#"{"version":99,"layout":null}"#.to_vec(),
    ] {
        cx.update(|cx| storage::save(cx, "project", bytes));
        let (fresh, mut view) = project(cx);
        cx.read(|cx| {
            let s = fresh.read(cx);
            assert!(locations::selected(
                s.area.read(cx),
                id(&fresh, PanelKey::Score, cx)
            ));
            assert!(
                locations::locate(s.area.read(cx), id(&fresh, PanelKey::Orchestra, cx)).is_none()
            );
        });
        view.dispatch_action(crate::ShowOrchestra);
        view.run_until_parked();
        cx.read(|cx| {
            let envelope: Envelope =
                serde_json::from_slice(&storage::load(cx, "project").unwrap()).unwrap();
            assert_eq!(envelope.version, VERSION);
            assert!(
                envelope
                    .layout
                    .unwrap()
                    .prepare(fresh.read(cx), cx)
                    .is_some()
            );
            assert!(storage::load(cx, "source").is_none());
            assert!(storage::load(cx, "preview").is_none());
        });
    }
}

#[gpui::test]
fn closed_and_minimized_tabs_restore_to_their_remembered_edges(cx: &mut TestAppContext) {
    test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (shell, mut view) = project(cx);
    let output = cx.read(|cx| shell.read(cx).output);
    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    change(&shell, &mut view, |s, w, cx| {
        s.move_panels(output, false, DockPlacement::Left, w, cx)
    });
    change(&shell, &mut view, |s, w, cx| {
        let pane = s.pane_by_id(output).unwrap();
        s.area.update(cx, |a, cx| a.remove_panel(pane, w, cx));
    });
    let (fresh, mut other) = project(cx);
    cx.read(|cx| {
        let s = fresh.read(cx);
        assert!(locations::locate(s.area.read(cx), s.output).is_none());
        assert!(!s.area.read(cx).has_dock(DockPlacement::Left));
    });
    other.dispatch_action(crate::ShowOutput);
    other.run_until_parked();
    cx.read(|cx| {
        let s = fresh.read(cx);
        assert_eq!(locate_edge(s, s.output, cx), DockPlacement::Left);
        assert!(s.area.read(cx).is_dock_open(DockPlacement::Left));
    });
}
