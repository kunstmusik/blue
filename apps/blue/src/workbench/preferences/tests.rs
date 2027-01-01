use super::{
    Detached, Envelope, Layout, PanelKey, Playback, VERSION, Workbench, locations, storage,
    tree::Node,
};
use crate::{Input, project::ProjectEditor, test_support};
use gpui_kit::{self as gpui, TestAppContext, VisualTestContext};
use gpui_kit::{
    App, Context, Entity, Window,
    component::dock::{DockPlacement, PanelId},
};

const SCHEDULED: &str = include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue");

fn project(cx: &mut TestAppContext) -> (Entity<Workbench>, VisualTestContext) {
    test_support::open(cx, Input::from(ProjectEditor::untitled()))
}

fn no_phrase_project(
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<Workbench>, VisualTestContext) {
    test_support::open_score(cx, SCHEDULED, true)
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

fn assert_score_rails(shell: &Entity<Workbench>, cx: &App) {
    let s = shell.read(cx);
    assert!(!s.area.read(cx).has_dock(DockPlacement::Bottom));
    let bottom = s
        .rail_items(cx)
        .into_iter()
        .filter(|(_, edge, _)| *edge == DockPlacement::Bottom)
        .map(|(panel, _, _)| panel)
        .collect::<Vec<_>>();
    assert_eq!(bottom, [id(shell, PanelKey::Mixer, cx), s.output]);
}

#[gpui::test]
fn sine_editor_opens_on_request_survives_restore_and_resets_without_losing_the_draft(
    cx: &mut TestAppContext,
) {
    test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sine.blue");
    std::fs::write(&path, test_support::SINE).unwrap();
    let open = |cx: &mut TestAppContext| {
        test_support::open(cx, Input::from(ProjectEditor::open(path.clone(), true)))
    };
    let (shell, mut main) = open(cx);
    cx.read(|cx| assert_score_rails(&shell, cx));
    assert!(main.debug_bounds("project-score").is_none());
    let phrase = main.debug_bounds("timeline-block-0-0-0").unwrap();
    main.simulate_click(phrase.center(), gpui::Modifiers::default());
    main.run_until_parked();
    assert!(main.debug_bounds("project-score").is_some());

    let (restored, mut view) = open(cx);
    assert!(view.debug_bounds("project-score").is_some());
    let (project, score) = view.update(|w, cx| {
        let s = restored.read(cx);
        assert!(locations::selected(
            s.area.read(cx),
            id(&restored, PanelKey::ScoreEditor, cx)
        ));
        let Playback::Project(p) = &s.playback else {
            unreachable!()
        };
        let p = p.clone();
        let score = p.read(cx).draft.as_ref().unwrap().score.clone();
        assert_eq!(score.read(cx).value().as_ref(), "i1 0 2 440 0.2");
        score.update(cx, |e, cx| e.set_value("i1 0 2 660 0.2", w, cx));
        (p, score)
    });
    view.run_until_parked();
    view.dispatch_action(crate::ResetLayout);
    view.run_until_parked();
    cx.read(|cx| assert_score_rails(&restored, cx));
    assert!(view.debug_bounds("project-score").is_none());
    view.simulate_keystrokes(PanelKey::ScoreEditor.shortcut().unwrap());
    view.run_until_parked();
    assert!(view.debug_bounds("project-score").is_some());
    view.update(|w, cx| {
        use gpui::Focusable;
        let project = project.read(cx);
        assert_eq!(project.draft.as_ref().unwrap().score, score);
        assert_eq!(score.read(cx).value().as_ref(), "i1 0 2 660 0.2");
        assert!(score.focus_handle(cx).is_focused(w));
        assert!(project.pending(cx));
        assert!(!project.history().unwrap().dirty());
        assert!(project.history().unwrap().undo_label().is_none());
    });
}

#[gpui::test]
fn fresh_session_reopens_two_frames_and_recovers_rails_order_and_clean_history(
    cx: &mut TestAppContext,
) {
    test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let start = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            crate::window_layout::storage::install(cx, Some(dir.path().to_owned()));
            storage::install(cx, Some(dir.path().to_owned()));
        })
    };
    start(cx);
    let (shell, mut main) = project(cx);
    let [editor, output, properties, score] = cx.read(|cx| {
        [
            PanelKey::ScoreEditor,
            PanelKey::Output,
            PanelKey::Properties,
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
    main.dispatch_action(crate::ShowProperties);
    main.run_until_parked();
    change(&shell, &mut main, |s, w, cx| {
        s.minimize(properties, false, w, cx)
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
        assert_eq!(layout.rails.len(), 2);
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
    let [new_editor, new_score, new_output, new_properties] = cx.read(|cx| {
        [
            PanelKey::ScoreEditor,
            PanelKey::Score,
            PanelKey::Output,
            PanelKey::Properties,
        ]
        .map(|k| id(&next, k, cx))
    });
    cx.read(|cx| {
        let s = next.read(cx);
        assert_ne!(new_editor, editor);
        assert_eq!(cx.windows().len(), 3, "{text}");
        assert!(s.frames.host(new_score).is_some());
        assert!(s.frames.host(new_editor).is_some());
        assert_eq!(
            s.rail_origins(cx)
                .iter()
                .map(|(panel, _)| *panel)
                .collect::<Vec<_>>(),
            vec![id(&next, PanelKey::Mixer, cx), new_properties]
        );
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
        assert_score_rails(&fresh, cx);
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
fn reset_waits_for_another_projects_modal(cx: &mut TestAppContext) {
    use gpui_kit::component::WindowExt;
    test_support::init(cx);
    let (first, mut main) = project(cx);
    let (_, mut peer) = project(cx);
    peer.update(|window, cx| window.open_dialog(cx, |dialog, _, _| dialog.title("Draft")));
    peer.run_until_parked();
    main.update(|_, cx| first.update(cx, |shell, cx| assert!(!shell.peers_ready_for_reset(cx))));
    peer.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        window.close_dialog(cx);
    });
    peer.run_until_parked();
    main.update(|_, cx| first.update(cx, |shell, cx| assert!(shell.peers_ready_for_reset(cx))));
}

#[gpui::test]
fn passive_updates_from_a_second_project_cannot_reverse_an_explicit_reset(cx: &mut TestAppContext) {
    test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (first, mut main) = project(cx);
    main.dispatch_action(crate::ShowOutput);
    main.run_until_parked();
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
        assert_score_rails(&second, cx);
        assert_eq!(storage::load(cx, "project").unwrap(), reset);
    });
}

#[gpui::test]
fn legacy_preview_replaces_the_only_generated_tab_with_project_properties(cx: &mut TestAppContext) {
    let (_dir, shell, _) = test_support::open_score(cx, test_support::SINE, false);
    cx.read(|cx| {
        let shell = shell.read(cx);
        let mut legacy = Layout::capture(shell, cx).unwrap();
        let tab = |name: &str| {
            Some(Node::Tabs {
                panels: vec![name.into()],
                active: 0,
            })
        };
        legacy.regions[0].tree = tab("GeneratedCsd");
        legacy.regions[2].tree = tab("ProjectDetails");
        legacy.regions[2].open = true;
        let (mut migrated, _) = legacy.clone().prepare_restore(shell, cx).unwrap();
        assert_eq!(
            migrated.regions[0].tree,
            tab(PanelKey::ProjectProperties.name())
        );
        assert!(migrated.prepare(shell, cx).is_some());
        migrated.regions[0].tree = None;
        assert!(migrated.prepare(shell, cx).is_none());

        let properties = PanelKey::ProjectProperties.name();
        let origin: super::Return = serde_json::from_value(serde_json::json!({
            "panel": properties, "edge": DockPlacement::Right,
            "peers": ["GeneratedCsd", properties], "active": "GeneratedCsd", "neighbor": null,
        }))
        .unwrap();
        for minimized in [false, true] {
            let mut saved = legacy.clone();
            if minimized {
                saved.rails.push(origin.clone());
            } else {
                saved.closed.push(origin.clone());
            }
            let (restored, _) = saved.prepare_restore(shell, cx).unwrap();
            assert_eq!(restored.regions[0].tree, tab(properties));
            assert_eq!(restored.rails, legacy.rails);
            assert_eq!(restored.closed, legacy.closed);
        }

        // A later layout may already place Properties away from the center.
        let mut floating = legacy.clone();
        floating.windows.push(Detached {
            bounds: [40., 40., 580., 420.],
            inset: [0., 0.],
            display: None,
            tree: tab(properties).unwrap(),
            origins: vec![origin],
        });
        let (restored, _) = floating.prepare_restore(shell, cx).unwrap();
        assert!(restored.regions[0].tree.is_none());
        assert_eq!(restored.windows[0].tree.active_key(), Some(properties));

        legacy.regions[2].tree = tab(properties);
        let (migrated, _) = legacy.prepare_restore(shell, cx).unwrap();
        assert!(migrated.regions[0].tree.is_none());
        assert_eq!(
            migrated.regions[2].tree,
            tab(PanelKey::ProjectProperties.name())
        );
        assert!(migrated.prepare(shell, cx).is_some());
    });
}

#[gpui::test]
fn legacy_preview_opens_collapsed_properties_in_place_when_no_other_view_survives(
    cx: &mut TestAppContext,
) {
    test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (_dir, shell, mut view) = test_support::open_score_in_app(cx, test_support::SINE, false);
    change(&shell, &mut view, |s, w, cx| {
        s.minimize(s.output, false, w, cx)
    });
    cx.update(|cx| {
        let mut layout = Layout::capture(shell.read(cx), cx).unwrap();
        layout.regions[2].tree = layout.regions[0].tree.take();
        layout.regions[2].open = false;
        layout.regions[0].tree = Some(Node::Tabs {
            panels: vec!["GeneratedCsd".into()],
            active: 0,
        });
        storage::save(
            cx,
            "preview",
            serde_json::to_vec(&Envelope {
                version: VERSION,
                layout: Some(layout),
            })
            .unwrap(),
        );
    });

    let (_restored_dir, restored, mut view) =
        test_support::open_score_in_app(cx, test_support::SINE, false);
    cx.read(|cx| {
        let shell = restored.read(cx);
        let properties = id(&restored, PanelKey::ProjectProperties, cx);
        assert_eq!(locate_edge(shell, properties, cx), DockPlacement::Right);
        assert!(locations::selected(shell.area.read(cx), properties));
        assert!(
            shell
                .rail_origins(cx)
                .iter()
                .any(|(panel, _)| *panel == shell.output)
        );
    });
    assert!(view.debug_bounds("project-properties").is_some());
}

#[gpui::test]
fn legacy_layout_restores_surviving_windows_rails_and_closed_tabs(cx: &mut TestAppContext) {
    use gpui_kit::component::Placement;
    use serde_json::json;

    test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (shell, _) = project(cx);
    let mut legacy = cx.read(|cx| Layout::capture(shell.read(cx), cx).unwrap());
    let tabs = |panels: &[&str], active| Node::Tabs {
        panels: panels.iter().map(|key| (*key).to_owned()).collect(),
        active,
    };
    let returns = |panel, edge, peers, active, neighbor| {
        serde_json::from_value(json!({
            "panel": panel,
            "edge": edge,
            "peers": peers,
            "active": active,
            "neighbor": neighbor,
        }))
        .unwrap()
    };
    let right = DockPlacement::Right;
    let left = DockPlacement::Left;
    let generated = "GeneratedCsd";
    let opcodes = PanelKey::Opcodes.name();
    let properties = PanelKey::Properties.name();
    let orchestra = PanelKey::Orchestra.name();
    let details = "ProjectDetails";
    let syntax = "Syntax";
    legacy.regions[2].tree = Some(tabs(&[details], 0));
    legacy.regions[2].open = true;
    legacy.rails.push(returns(
        properties,
        right,
        [details, properties],
        details,
        json!(null),
    ));
    legacy.closed.push(returns(
        orchestra,
        left,
        [syntax, orchestra],
        syntax,
        json!([details, Placement::Right, 160.]),
    ));
    legacy.windows.push(Detached {
        bounds: [40., 40., 580., 420.],
        inset: [0., 0.],
        display: None,
        tree: tabs(&[generated, opcodes], 0),
        origins: vec![
            returns(
                generated,
                right,
                [generated, opcodes],
                generated,
                json!(null),
            ),
            returns(opcodes, right, [generated, opcodes], generated, json!(null)),
        ],
    });
    cx.update(|cx| {
        storage::save(
            cx,
            "project",
            serde_json::to_vec(&Envelope {
                version: VERSION,
                layout: Some(legacy),
            })
            .unwrap(),
        )
    });

    let (restored, mut view) = project(cx);
    cx.read(|cx| {
        let shell = restored.read(cx);
        assert!(!shell.area.read(cx).has_dock(right));
        let (_, area) = shell
            .frames
            .host(id(&restored, PanelKey::Opcodes, cx))
            .unwrap();
        assert!(locations::selected(
            area.read(cx),
            id(&restored, PanelKey::Opcodes, cx)
        ));
        assert!(shell.rail_origins(cx).iter().any(|(panel, origin)| {
            *panel == id(&restored, PanelKey::Properties, cx) && origin.slot.placement == right
        }));
        assert_eq!(cx.windows().len(), 3);
        let captured = serde_json::to_string(&Layout::capture(shell, cx).unwrap()).unwrap();
        assert!(!captured.contains(details));
        assert!(!captured.contains(syntax));
        assert!(!captured.contains(generated));
    });
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    cx.read(|cx| {
        let shell = restored.read(cx);
        assert_eq!(
            locate_edge(shell, id(&restored, PanelKey::Orchestra, cx), cx),
            left
        );
    });
}

#[test]
fn removing_the_last_retired_panel_discards_its_detached_window() {
    use serde_json::json;

    let region = |edge, extent| {
        json!({
            "edge": edge,
            "extent": extent,
            "tree": null,
            "open": edge == DockPlacement::Center,
            "manual": false,
        })
    };
    let layout: Layout = serde_json::from_value(json!({
        "regions": [
            region(DockPlacement::Center, None),
            region(DockPlacement::Left, Some(240.)),
            region(DockPlacement::Right, Some(240.)),
            region(DockPlacement::Bottom, Some(240.)),
        ],
        "rails": [{"panel": "Syntax", "edge": DockPlacement::Bottom,
            "peers": ["Syntax"], "active": "Syntax", "neighbor": null}],
        "closed": [{"panel": "GeneratedCsd", "edge": DockPlacement::Center,
            "peers": ["GeneratedCsd"], "active": "GeneratedCsd", "neighbor": null}],
        "preview_sizes": [{"panel": "GeneratedCsd", "edge": DockPlacement::Left, "extent": 140.}],
        "windows": [{
            "bounds": [40., 40., 580., 420.],
            "inset": [0., 0.],
            "display": null,
            "tree": {"kind": "tabs", "panels": ["ProjectDetails"], "active": 0},
            "origins": [{"panel": "ProjectDetails", "edge": DockPlacement::Right,
                "peers": ["ProjectDetails"], "active": "ProjectDetails", "neighbor": null}],
        }],
    }))
    .unwrap();
    let migrated = layout.without_retired_panels().unwrap();
    assert!(migrated.closed.is_empty());
    assert!(migrated.preview_sizes.is_empty());
    assert!(migrated.windows.is_empty());
    assert!(migrated.rails.is_empty());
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

#[gpui::test]
fn legacy_v1_layout_without_mixer_restores_surviving_state_and_show_mixer_works(
    cx: &mut TestAppContext,
) {
    use serde_json::json;

    test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (shell, mut main) = project(cx);
    let [output, properties, orchestra] = cx.read(|cx| {
        [PanelKey::Output, PanelKey::Properties, PanelKey::Orchestra].map(|k| id(&shell, k, cx))
    });
    main.dispatch_action(crate::ShowOutput);
    main.run_until_parked();
    change(&shell, &mut main, |s, w, cx| {
        s.move_panels(output, false, DockPlacement::Left, w, cx)
    });
    change(&shell, &mut main, |s, w, cx| {
        s.resize_group(output, Some(30.), w, cx)
    });
    main.dispatch_action(crate::ShowProperties);
    main.run_until_parked();
    change(&shell, &mut main, |s, w, cx| {
        s.minimize(properties, false, w, cx)
    });
    main.dispatch_action(crate::ShowOrchestra);
    main.run_until_parked();
    change(&shell, &mut main, |s, w, cx| {
        s.float_panels(orchestra, false, w, cx)
    });
    let mut legacy = cx.read(|cx| Layout::capture(shell.read(cx), cx).unwrap());
    let left_extent = legacy.regions[1].extent;
    // Simulate a pre-Phase 162 v1 project layout saved when Mixer was not offered.
    let mixer_name = PanelKey::Mixer.name();
    let score_editor_name = PanelKey::ScoreEditor.name();
    legacy.rails.retain(|r| r.panel != mixer_name);
    legacy
        .closed
        .retain(|r| r.panel != mixer_name && r.panel != score_editor_name);
    for region in &mut legacy.regions {
        if let Some(Node::Tabs { panels, active }) = &mut region.tree {
            panels.retain(|p| p != mixer_name && p != score_editor_name);
            *active = (*active).min(panels.len().saturating_sub(1));
        }
        if region
            .tree
            .as_ref()
            .is_some_and(|t| matches!(t, Node::Tabs { panels, .. } if panels.is_empty()))
        {
            region.tree = None;
            if region.edge != DockPlacement::Center {
                region.open = false;
            }
        }
    }
    legacy.closed.push(
        serde_json::from_value(json!({
            "panel": score_editor_name,
            "edge": DockPlacement::Bottom,
            "peers": [score_editor_name],
            "active": score_editor_name,
            "neighbor": null,
        }))
        .unwrap(),
    );
    let legacy_json = serde_json::to_string(&legacy).unwrap();
    assert!(!legacy_json.contains(mixer_name));
    main.update(|w, _| w.remove_window());
    cx.run_until_parked();
    cx.update(|cx| {
        storage::save(
            cx,
            "project",
            serde_json::to_vec(&Envelope {
                version: VERSION,
                layout: Some(legacy),
            })
            .unwrap(),
        )
    });

    let (restored, mut view) = project(cx);
    cx.read(|cx| {
        let s = restored.read(cx);
        assert_eq!(cx.windows().len(), 2);
        assert_eq!(
            locate_edge(s, id(&restored, PanelKey::Output, cx), cx),
            DockPlacement::Left
        );
        assert_eq!(
            Layout::capture(s, cx).unwrap().regions[1].extent,
            left_extent
        );
        assert!(
            s.rail_origins(cx)
                .iter()
                .any(|(p, o)| *p == id(&restored, PanelKey::Properties, cx)
                    && o.slot.placement == DockPlacement::Right)
        );
        assert!(
            s.frames
                .host(id(&restored, PanelKey::Orchestra, cx))
                .is_some()
        );
        let Playback::Project(p) = &s.playback else {
            unreachable!()
        };
        assert!(!p.read(cx).history().unwrap().dirty());
    });
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    cx.read(|cx| {
        let s = restored.read(cx);
        assert_eq!(
            locate_edge(s, id(&restored, PanelKey::ScoreEditor, cx), cx),
            DockPlacement::Bottom
        );
    });
    view.dispatch_action(crate::ShowMixer);
    view.run_until_parked();
    cx.read(|cx| {
        let s = restored.read(cx);
        assert_eq!(
            locate_edge(s, id(&restored, PanelKey::Mixer, cx), cx),
            DockPlacement::Bottom
        );
        assert!(locations::selected(
            s.area.read(cx),
            id(&restored, PanelKey::Mixer, cx)
        ));
    });
}

#[gpui::test]
fn saved_v1_layout_with_mixer_and_output_on_bottom_rail_restores_order_and_extents(
    cx: &mut TestAppContext,
) {
    test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (_dir, shell, mut main) = no_phrase_project(cx);
    let [mixer, output] =
        cx.read(|cx| [PanelKey::Mixer, PanelKey::Output].map(|k| id(&shell, k, cx)));
    cx.read(|cx| {
        let s = shell.read(cx);
        let bottom: Vec<_> = s
            .rail_items(cx)
            .into_iter()
            .filter(|&(_, edge, _)| edge == DockPlacement::Bottom)
            .map(|(id, _, _)| id)
            .collect();
        assert_eq!(bottom, vec![mixer, output]);
        assert!(!s.area.read(cx).has_dock(DockPlacement::Bottom));
        let layout = Layout::capture(s, cx).unwrap();
        assert!(
            layout
                .closed
                .iter()
                .any(|entry| entry.panel == PanelKey::ScoreEditor.name())
        );
        assert!(layout.prepare(s, cx).is_some());
    });
    // Exercise an older layout with the editor in a collapsed Kit dock.
    main.dispatch_action(crate::ShowScoreEditor);
    main.run_until_parked();
    // Set a known bottom extent while docked, then park Mixer then Output back onto the rail.
    main.dispatch_action(crate::ShowOutput);
    main.run_until_parked();
    change(&shell, &mut main, |s, w, cx| {
        s.resize_group(output, Some(28.), w, cx)
    });
    change(&shell, &mut main, |s, w, cx| {
        s.minimize(output, false, w, cx)
    });
    // The Score Object Editor remains docked after Output is minimized, so
    // explicitly collapse that dock before capturing the intended layout.
    change(&shell, &mut main, |s, w, cx| {
        s.area.update(cx, |area, cx| {
            if area.is_dock_open(DockPlacement::Bottom) {
                area.toggle_dock(DockPlacement::Bottom, w, cx);
            }
        });
    });
    // Reorder saved rail to [Mixer, Output] explicitly via restore after saving.
    let saved = cx.read(|cx| {
        let mut layout = Layout::capture(shell.read(cx), cx).unwrap();
        let mixer_pos = layout
            .rails
            .iter()
            .position(|r| r.panel == PanelKey::Mixer.name())
            .unwrap();
        let output_pos = layout
            .rails
            .iter()
            .position(|r| r.panel == PanelKey::Output.name())
            .unwrap();
        if mixer_pos > output_pos {
            layout.rails.swap(mixer_pos, output_pos);
        }
        layout
    });
    let bottom_extent = saved.regions[3].extent;
    assert!(
        !saved.regions[3].open,
        "expected a collapsed saved bottom dock"
    );
    assert_eq!(
        saved
            .rails
            .iter()
            .filter(|r| r.edge == DockPlacement::Bottom)
            .map(|r| r.panel.as_str())
            .collect::<Vec<_>>(),
        vec![PanelKey::Mixer.name(), PanelKey::Output.name()]
    );
    cx.update(|cx| {
        storage::save(
            cx,
            "project",
            serde_json::to_vec(&Envelope {
                version: VERSION,
                layout: Some(saved),
            })
            .unwrap(),
        )
    });

    let (_dir2, restored, mut view) = no_phrase_project(cx);
    cx.read(|cx| {
        let s = restored.read(cx);
        let [new_mixer, new_output] =
            [PanelKey::Mixer, PanelKey::Output].map(|k| id(&restored, k, cx));
        let bottom: Vec<_> = s
            .rail_items(cx)
            .into_iter()
            .filter(|&(_, edge, _)| edge == DockPlacement::Bottom)
            .map(|(id, _, _)| id)
            .collect();
        let editor = id(&restored, PanelKey::ScoreEditor, cx);
        assert_eq!(bottom, vec![new_mixer, new_output, editor]);
        assert_eq!(Layout::capture(s, cx).unwrap().rails.len(), 2);
        assert!(
            !s.area.read(cx).is_dock_open(DockPlacement::Bottom),
            "expected restored bottom dock collapsed"
        );
        assert!(
            bottom_extent.is_some(),
            "expected resized bottom extent to persist"
        );
        assert_eq!(
            Layout::capture(s, cx).unwrap().regions[3].extent,
            bottom_extent
        );
        let Playback::Project(p) = &s.playback else {
            unreachable!()
        };
        assert!(!p.read(cx).history().unwrap().dirty());
    });
    click_dock(&mut view, "blue-rail-Score Object Editor");
    cx.read(|cx| {
        let s = restored.read(cx);
        assert_eq!(
            s.slideout(cx).unwrap().0,
            id(&restored, PanelKey::ScoreEditor, cx)
        );
        assert!(!s.area.read(cx).is_dock_open(DockPlacement::Bottom));
    });
    view.dispatch_action(crate::ToggleBottomDock);
    view.run_until_parked();
    cx.read(|cx| {
        let s = restored.read(cx);
        assert!(s.slideout(cx).is_none());
        assert!(locations::selected(
            s.area.read(cx),
            id(&restored, PanelKey::ScoreEditor, cx)
        ));
        assert_eq!(
            s.rail_items(cx).iter().map(|row| row.0).collect::<Vec<_>>(),
            [PanelKey::Mixer, PanelKey::Output].map(|key| id(&restored, key, cx))
        );
    });
}

fn click_dock(view: &mut VisualTestContext, selector: &'static str) {
    let target = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    view.simulate_click(target.center(), gpui::Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn collapsed_dock_chrome_previews_without_changing_splits_or_saved_selection(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, mut view) = no_phrase_project(cx);
    test_support::open_editor_and_output(&mut view);
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    let [output, editor, properties] = cx.read(|cx| {
        [
            PanelKey::Output,
            PanelKey::ScoreEditor,
            PanelKey::Properties,
        ]
        .map(|k| id(&shell, k, cx))
    });
    change(&shell, &mut view, |s, w, cx| {
        s.move_panels(properties, false, DockPlacement::Bottom, w, cx)
    });
    let capture = |cx: &TestAppContext| cx.read(|cx| Layout::capture(shell.read(cx), cx).unwrap());
    let expanded = capture(cx);
    assert!(matches!(expanded.regions[3].tree, Some(Node::Split { .. })));
    click_dock(&mut view, "dock-toggle-Bottom");
    let collapsed = capture(cx);
    assert!(!collapsed.regions[3].open);
    assert_eq!(collapsed.regions[3].tree, expanded.regions[3].tree);
    assert_eq!(collapsed.rails, expanded.rails);
    let bounds = cx.read(|cx| shell.read(cx).area.read(cx).bounds());
    for (selector, expected) in [
        ("blue-rail-Score Object Editor", Some(editor)),
        ("blue-rail-Output", Some(output)),
        ("blue-rail-Output", None),
    ] {
        click_dock(&mut view, selector);
        cx.read(|cx| {
            let s = shell.read(cx);
            assert_eq!(s.slideout(cx).map(|p| p.0), expected);
            assert_eq!(s.area.read(cx).bounds(), bounds);
        });
        assert_eq!(capture(cx), collapsed);
    }
    view.dispatch_action(crate::ToggleBottomDock);
    view.run_until_parked();
    assert_eq!(capture(cx).regions[3], expanded.regions[3]);
    view.dispatch_action(crate::ToggleBottomDock);
    view.run_until_parked();
    click_dock(&mut view, "blue-rail-Output");
    change(&shell, &mut view, |s, w, cx| {
        s.restore_edge(DockPlacement::Bottom, w, cx)
    });
    cx.read(|cx| {
        let s = shell.read(cx);
        let area = s.area.read(cx);
        assert!(s.slideout(cx).is_none());
        assert!(locations::selected(area, output));
        assert!(locations::selected(area, properties));
        assert_eq!(
            locations::locate(area, editor).unwrap().node,
            locations::locate(area, output).unwrap().node
        );
    });
}

#[gpui::test]
fn collapsed_dock_resize_to_zero_uses_the_same_rail(cx: &mut TestAppContext) {
    use gpui::{Modifiers, MouseButton, point, px};
    let (_dir, shell, mut view) = no_phrase_project(cx);
    test_support::open_editor_and_output(&mut view);
    let (bottom, height) = cx.read(|cx| {
        let area = shell.read(cx).area.read(cx);
        (
            point(area.bounds().center().x, area.bounds().bottom()),
            area.dock_size(DockPlacement::Bottom).unwrap(),
        )
    });
    let start = point(bottom.x, bottom.y - height + px(0.5));
    view.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    for at in [point(start.x, start.y + px(8.)), bottom] {
        view.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
        view.run_until_parked();
    }
    view.simulate_mouse_up(bottom, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    click_dock(&mut view, "blue-rail-Output");
    cx.read(|cx| {
        let s = shell.read(cx);
        assert_eq!(s.slideout(cx).unwrap().0, s.output);
        assert!(!s.area.read(cx).is_dock_open(DockPlacement::Bottom));
        assert_eq!(
            s.area.read(cx).dock_size(DockPlacement::Bottom),
            Some(height)
        );
    });
}

#[gpui::test]
fn collapsed_dock_sides_preview_and_reveal_existing_panel(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = no_phrase_project(cx);
    test_support::open_editor_and_output(&mut view);
    for (edge, selector) in [
        (DockPlacement::Left, "dock-toggle-Left"),
        (DockPlacement::Right, "dock-toggle-Right"),
    ] {
        change(&shell, &mut view, |s, w, cx| {
            s.move_panels(s.output, true, edge, w, cx)
        });
        click_dock(&mut view, selector);
        let before = cx.read(|cx| Layout::capture(shell.read(cx), cx).unwrap());
        click_dock(&mut view, "blue-rail-Output");
        cx.read(|cx| {
            let s = shell.read(cx);
            assert_eq!(s.slideout(cx).unwrap().0, s.output);
            assert_eq!(Layout::capture(s, cx).unwrap(), before);
            assert!(!s.area.read(cx).is_dock_open(edge));
        });
        view.dispatch_action(crate::ShowOutput);
        view.run_until_parked();
        cx.read(|cx| {
            let s = shell.read(cx);
            let area = s.area.read(cx);
            assert!(s.slideout(cx).is_none());
            assert!(locations::selected(area, s.output));
            assert_eq!(locations::locate(area, s.output).unwrap().placement, edge);
            assert!(Layout::capture(s, cx).unwrap().prepare(s, cx).is_some());
        });
    }
}

#[gpui::test]
fn collapsed_dock_float_transfers_only_the_preview_and_reset_clears_the_rest(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, mut view) = no_phrase_project(cx);
    test_support::open_editor_and_output(&mut view);
    view.dispatch_action(crate::ToggleBottomDock);
    view.run_until_parked();
    click_dock(&mut view, "blue-rail-Output");
    click_dock(&mut view, "blue-slideout-float");
    cx.read(|cx| {
        let s = shell.read(cx);
        assert!(s.frames.host(s.output).is_some());
        assert!(s.slideout(cx).is_none());
        assert!(!s.area.read(cx).is_dock_open(DockPlacement::Bottom));
        assert!(s.rail_items(cx).iter().all(|row| row.0 != s.output));
        assert!(Layout::capture(s, cx).unwrap().prepare(s, cx).is_some());
    });
    click_dock(&mut view, "blue-rail-Score Object Editor");
    view.dispatch_action(crate::ResetLayout);
    view.run_until_parked();
    cx.read(|cx| {
        assert!(shell.read(cx).slideout(cx).is_none());
        assert_score_rails(&shell, cx);
    });
}

#[gpui::test]
fn collapsed_dock_pin_second_tab_restores_three_groups_after_restart(cx: &mut TestAppContext) {
    check_three_groups(cx, false);
}

#[gpui::test]
fn collapsed_dock_pin_retains_a_vertical_subtree_beside_a_horizontal_sibling(
    cx: &mut TestAppContext,
) {
    check_three_groups(cx, true);
}

fn check_three_groups(cx: &mut TestAppContext, nested: bool) {
    use super::tree::SplitAxis;
    use PanelKey::{Markers, Mixer, Output, Properties, ScoreEditor};
    test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (_dir, shell, mut view) = no_phrase_project(cx);
    let tabs = |keys: &[PanelKey], active| Node::Tabs {
        panels: keys.iter().map(|key| key.name().to_owned()).collect(),
        active,
    };
    let left = tabs(&[ScoreEditor, Output], 0);
    let top = tabs(&[Properties], 0);
    let bottom = tabs(&[Mixer, Markers], 1);
    let (expected, sizes) = if nested {
        (
            vec![
                left,
                Node::Split {
                    axis: SplitAxis::Vertical,
                    children: vec![top, bottom],
                    sizes: vec![110., 135.],
                },
            ],
            vec![420., 880.],
        )
    } else {
        (vec![left, top, bottom], vec![420., 330., 550.])
    };
    change(&shell, &mut view, |s, w, cx| {
        let mut layout = Layout::capture(s, cx).unwrap();
        layout.rails.clear();
        layout
            .closed
            .retain(|entry| entry.panel != ScoreEditor.name());
        layout.regions[3].tree = Some(Node::Split {
            axis: super::tree::SplitAxis::Horizontal,
            children: expected.clone(),
            sizes,
        });
        layout.regions[3].open = false;
        s.apply_layout(layout.prepare(s, cx).unwrap(), w, cx);
    });
    click_dock(&mut view, "blue-rail-Markers");
    click_dock(&mut view, "blue-slideout-pin");
    let parked = [ScoreEditor, Output, Properties, Mixer].map(|key| key.name());
    cx.read(|cx| {
        let saved = Layout::capture(shell.read(cx), cx).unwrap();
        assert_eq!(saved.regions[3].tree, Some(tabs(&[Markers], 0)));
        assert_eq!(
            shell
                .read(cx)
                .rail_items(cx)
                .iter()
                .map(|row| shell
                    .read(cx)
                    .pane_by_id(row.0)
                    .unwrap()
                    .read(cx)
                    .key
                    .name())
                .collect::<Vec<_>>(),
            parked
        );
    });
    view.update(|w, _| w.remove_window());
    cx.run_until_parked();
    let (_dir2, restored, mut view) = no_phrase_project(cx);
    change(&restored, &mut view, |s, w, cx| {
        assert_eq!(
            s.rail_items(cx)
                .iter()
                .map(|row| s.pane_by_id(row.0).unwrap().read(cx).key.name())
                .collect::<Vec<_>>(),
            parked
        );
        s.restore_edge(DockPlacement::Bottom, w, cx);
    });
    cx.read(|cx| {
        let layout = Layout::capture(restored.read(cx), cx).unwrap();
        let Some(Node::Split {
            axis: SplitAxis::Horizontal,
            children,
            ..
        }) = &layout.regions[3].tree
        else {
            panic!("Expected three restored groups")
        };
        if nested {
            assert_eq!(children.len(), 2);
            assert_eq!(children[0], expected[0]);
            let Node::Split {
                axis: SplitAxis::Vertical,
                children: inside,
                ..
            } = &children[1]
            else {
                panic!("Expected a vertical split beside the first group")
            };
            assert_eq!(
                inside,
                &[tabs(&[Properties], 0), tabs(&[Mixer, Markers], 1)]
            );
        } else {
            assert_eq!(children, &expected);
        }
        assert!(layout.rails.is_empty());
    });
}

#[gpui::test]
fn collapsed_dock_pin_and_close_change_only_the_previewed_tab(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = no_phrase_project(cx);
    test_support::open_editor_and_output(&mut view);
    let [output, editor] =
        cx.read(|cx| [PanelKey::Output, PanelKey::ScoreEditor].map(|k| id(&shell, k, cx)));
    view.dispatch_action(crate::ToggleBottomDock);
    view.run_until_parked();
    click_dock(&mut view, "blue-rail-Output");
    click_dock(&mut view, "blue-slideout-close");
    cx.read(|cx| {
        let s = shell.read(cx);
        assert!(s.slideout(cx).is_none());
        assert!(locations::locate(s.area.read(cx), output).is_none());
        assert!(!s.area.read(cx).is_dock_open(DockPlacement::Bottom));
        assert!(s.rail_items(cx).iter().any(|row| row.0 == editor));
        assert!(Layout::capture(s, cx).unwrap().prepare(s, cx).is_some());
    });
    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    view.dispatch_action(crate::ToggleBottomDock);
    view.run_until_parked();
    click_dock(&mut view, "blue-rail-Output");
    view.simulate_keystrokes("shift-escape");
    view.run_until_parked();
    cx.read(|cx| {
        let s = shell.read(cx);
        let area = s.area.read(cx);
        assert!(s.slideout(cx).is_none());
        assert_eq!(
            area.zoomed_group(),
            Some(locations::locate(area, output).unwrap().node)
        );
        assert!(locations::locate(area, editor).is_none());
        assert!(s.rail_items(cx).iter().any(|row| row.0 == editor));
    });
}

#[gpui::test]
fn reset_layout_restores_defaults_and_preserves_unsaved_edits_and_history(cx: &mut TestAppContext) {
    test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (_dir, shell, mut view) = no_phrase_project(cx);
    let [output, orchestra, properties] = cx.read(|cx| {
        [PanelKey::Output, PanelKey::Orchestra, PanelKey::Properties].map(|k| id(&shell, k, cx))
    });
    // Customize docks and select a different center tab.
    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    change(&shell, &mut view, |s, w, cx| {
        s.move_panels(output, false, DockPlacement::Left, w, cx)
    });
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    change(&shell, &mut view, |s, w, cx| {
        s.minimize(properties, false, w, cx)
    });
    // Make a committed undoable edit (dirty history) and a pending unsaved draft edit.
    let project_entity = view.update(|w, cx| {
        let (p, title) = {
            let Playback::Project(p) = &shell.read(cx).playback else {
                unreachable!()
            };
            let d = p.read(cx).draft.as_ref().unwrap();
            (p.clone(), d.title.clone())
        };
        title.update(cx, |e, cx| e.set_value("Renamed Project", w, cx));
        shell.update(cx, |s, cx| {
            s.project_command(crate::project::Command::Apply, w, cx);
        });
        p
    });
    view.run_until_parked();
    let title_draft = view.update(|w, cx| {
        let title = project_entity
            .read(cx)
            .draft
            .as_ref()
            .unwrap()
            .title
            .clone();
        title.update(cx, |e, cx| e.set_value("Unsaved Rename", w, cx));
        title
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert!(project_entity.read(cx).history().unwrap().dirty());
        assert!(
            project_entity
                .read(cx)
                .history()
                .unwrap()
                .undo_label()
                .is_some()
        );
        assert!(project_entity.read(cx).pending(cx));
    });
    let undo_label = cx.read(|cx| {
        project_entity
            .read(cx)
            .history()
            .unwrap()
            .undo_label()
            .map(str::to_owned)
    });

    view.dispatch_action(crate::ResetLayout);
    view.run_until_parked();

    cx.read(|cx| {
        let s = shell.read(cx);
        let area = s.area.read(cx);
        let [score, project_props, mixer, output] = [
            PanelKey::Score,
            PanelKey::ProjectProperties,
            PanelKey::Mixer,
            PanelKey::Output,
        ]
        .map(|k| id(&shell, k, cx));
        assert!(!area.has_dock(DockPlacement::Left));
        assert!(!area.is_dock_open(DockPlacement::Bottom));
        assert!(locations::selected(area, score));
        assert_eq!(locate_edge(s, project_props, cx), DockPlacement::Center);
        assert!(locations::locate(area, orchestra).is_none());
        let bottom: Vec<_> = s
            .rail_items(cx)
            .into_iter()
            .filter(|&(_, edge, _)| edge == DockPlacement::Bottom)
            .map(|(id, _, _)| id)
            .collect();
        assert_eq!(bottom, vec![mixer, output]);
        assert!(project_entity.read(cx).pending(cx));
        assert_eq!(
            project_entity.read(cx).draft.as_ref().unwrap().title,
            title_draft
        );
        assert_eq!(title_draft.read(cx).value().as_ref(), "Unsaved Rename");
        let history = project_entity.read(cx).history().unwrap();
        assert!(history.dirty());
        assert_eq!(history.undo_label(), undo_label.as_deref());
    });
}

#[gpui::test]
fn score_split_width_persists_across_sessions_ignores_cancel_and_resets(cx: &mut TestAppContext) {
    use gpui::{Modifiers, MouseButton::Left, point, px, size};

    test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let start = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            crate::window_layout::storage::install(cx, Some(dir.path().to_owned()));
            storage::install(cx, Some(dir.path().to_owned()));
        })
    };
    start(cx);
    let (shell, mut view) = project(cx);
    view.run_until_parked();
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    let width = |view: &mut VisualTestContext, timeline: &Entity<crate::workbench::Timeline>| {
        view.update(|_, cx| timeline.read(cx).split_width())
    };
    let baseline = width(&mut view, &timeline);
    assert!((baseline - 200.).abs() <= 1.);

    let divider = view.debug_bounds("score-split-divider").unwrap();
    let start_pos = divider.center();
    let mods = Modifiers::default();

    // Cancelled drag must not overwrite the persisted width.
    view.simulate_mouse_move(start_pos, None, mods);
    view.simulate_mouse_down(start_pos, Left, mods);
    view.simulate_mouse_move(start_pos + point(px(60.), px(0.)), Left, mods);
    view.run_until_parked();
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(start_pos + point(px(60.), px(0.)), Left, mods);
    view.run_until_parked();
    cx.read(|cx| {
        storage::flush(cx);
        crate::window_layout::storage::flush(cx);
    });
    assert!((width(&mut view, &timeline) - baseline).abs() <= 1.);
    let path = dir.path().join("window-layout.json");
    if let Ok(bytes) = std::fs::read(&path) {
        let persisted_after_cancel = crate::window_layout::parse_snapshot(&bytes).unwrap();
        assert!(
            persisted_after_cancel
                .splits
                .score_main
                .is_none_or(|w| (w - baseline).abs() <= 1.)
        );
    }

    // Committed drag persists without dirtying project history.
    view.simulate_mouse_move(start_pos, None, mods);
    view.simulate_mouse_down(start_pos, Left, mods);
    view.simulate_mouse_move(start_pos + point(px(50.), px(0.)), Left, mods);
    view.simulate_mouse_up(start_pos + point(px(50.), px(0.)), Left, mods);
    view.run_until_parked();
    assert!((width(&mut view, &timeline) - (baseline + 50.)).abs() <= 1.);

    // Committed keyboard resize persists on top of the dragged width.
    view.simulate_keystrokes("right");
    view.run_until_parked();
    let expected = baseline + 74.;
    assert!((width(&mut view, &timeline) - expected).abs() <= 1.);

    cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            unreachable!()
        };
        assert!(!p.read(cx).history().unwrap().dirty());
        storage::flush(cx);
        crate::window_layout::storage::flush(cx);
    });
    let text = std::fs::read_to_string(dir.path().join("window-layout.json")).unwrap();
    assert!(text.contains("\"score.main\""), "{text}");

    // Close and reopen in a fresh session reading from disk.
    view.update(|w, _| w.remove_window());
    cx.run_until_parked();
    start(cx);
    let (reopened, mut view) = project(cx);
    view.run_until_parked();
    let timeline = cx.read(|cx| reopened.read(cx).timeline.clone().unwrap());
    assert!((width(&mut view, &timeline) - expected).abs() <= 1.);

    // Narrowing the window clamps display only; committed logical width stays intact.
    view.simulate_resize(size(px(400.), px(600.)));
    view.run_until_parked();
    assert!((width(&mut view, &timeline) - expected).abs() <= 1.);

    // Reset Windows restores the default split width both live and on disk.
    view.dispatch_action(crate::ResetLayout);
    view.run_until_parked();
    assert!((width(&mut view, &timeline) - baseline).abs() <= 1.);
    cx.read(|cx| {
        storage::flush(cx);
        crate::window_layout::storage::flush(cx);
    });
    view.update(|w, _| w.remove_window());
    cx.run_until_parked();
    start(cx);
    let (fresh, mut view) = project(cx);
    view.run_until_parked();
    let timeline = cx.read(|cx| fresh.read(cx).timeline.clone().unwrap());
    assert!((width(&mut view, &timeline) - baseline).abs() <= 1.);
}

#[gpui::test]
fn invalid_score_header_width_is_rejected_atomically(cx: &mut TestAppContext) {
    test_support::init(cx);
    cx.update(|cx| storage::install(cx, None));
    let (shell, mut view) = project(cx);
    let before = cx.read(|cx| Layout::capture(shell.read(cx), cx).unwrap());

    for invalid in [0., -12., f32::NAN, 100_000.] {
        let mut bogus = before.clone();
        bogus.score_header_width = Some(invalid);
        assert!(cx.read(|cx| bogus.prepare(shell.read(cx), cx).is_none()));
    }

    // Legacy JSON without score_header_width still loads and defaults to 200.
    let mut legacy = serde_json::to_value(&before).unwrap();
    legacy.as_object_mut().unwrap().remove("score_header_width");
    let decoded: Layout = serde_json::from_value(legacy).unwrap();
    assert!(decoded.score_header_width.is_none());
    let envelope = Envelope {
        version: VERSION,
        layout: Some(decoded),
    };
    cx.update(|cx| storage::save(cx, "project", serde_json::to_vec(&envelope).unwrap()));
    view.update(|w, _| w.remove_window());
    cx.run_until_parked();
    let (reopened, view) = project(cx);
    view.run_until_parked();
    cx.read(|cx| {
        let timeline = reopened.read(cx).timeline.clone().unwrap();
        assert!((timeline.read(cx).split_width() - 200.).abs() <= 1.);
    });
}

#[gpui::test]
fn preview_sizes_accept_v1_omission_and_reject_invalid_entries_before_applying(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, _view) = no_phrase_project(cx);
    cx.read(|cx| {
        let s = shell.read(cx);
        let original = Layout::capture(s, cx).unwrap();
        let legacy = serde_json::to_value(&original).unwrap();
        assert!(legacy.get("preview_sizes").is_none());
        let mut layout: Layout = serde_json::from_value(legacy).unwrap();
        assert!(layout.prepare(s, cx).is_some());
        let valid = super::PreviewSize {
            panel: PanelKey::Output.name().into(),
            edge: DockPlacement::Bottom,
            extent: 6000.,
        };
        layout.preview_sizes.push(valid.clone());
        assert!(layout.prepare(s, cx).is_some());
        for bad in [
            valid.clone(),
            super::PreviewSize {
                edge: DockPlacement::Center,
                ..valid.clone()
            },
            super::PreviewSize {
                panel: "MissingPane".into(),
                ..valid.clone()
            },
            super::PreviewSize {
                extent: f32::NAN,
                ..valid.clone()
            },
            super::PreviewSize {
                extent: 0.,
                ..valid.clone()
            },
            super::PreviewSize {
                extent: 65537.,
                ..valid.clone()
            },
        ] {
            layout.preview_sizes.push(bad);
            assert!(layout.prepare(s, cx).is_none());
            layout.preview_sizes.pop();
        }
        assert_eq!(Layout::capture(s, cx).unwrap(), original);
    });
}

pub(in crate::workbench) fn assert_warning_at_max_zoom(
    view: &mut VisualTestContext,
    selector: &'static str,
) {
    use gpui::{px, size};
    view.simulate_resize(size(px(1280.), px(720.)));
    for _ in 0..20 {
        view.dispatch_action(crate::zoom::ZoomIn);
    }
    view.run_until_parked();
    view.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    assert_eq!(view.read(crate::zoom::percent), 300);
    let probe = crate::style::probe::Probe::start();
    view.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    probe.assert_label(
        match selector {
            "layout-restore-warning" => "Use Window → Reset Windows.",
            "frame-restore-warning" => "Right-click a tab and choose Float.",
            _ => panic!("unknown warning {selector}"),
        },
        crate::style::TextRole::Body,
        gpui::rgb(crate::style::palette::FOREGROUND).into(),
    );
    let bounds = view.debug_bounds(selector).unwrap();
    let instruction = view.debug_bounds("restore-instruction").unwrap();
    assert!(
        instruction.size.height >= px(48.) && instruction.bottom() == bounds.bottom(),
        "{selector} {bounds:?} {instruction:?}"
    );
    assert!(
        bounds.top() >= px(0.) && bounds.bottom() <= px(720. - 44.),
        "{selector} {bounds:?}"
    );
    view.dispatch_action(crate::zoom::ActualSize);
    view.run_until_parked();
}

#[gpui::test]
fn damaged_layout_warns_once_and_preserves_files_until_reset(cx: &mut TestAppContext) {
    use crate::window_layout::{self, storage as windows};
    use gpui::component::WindowExt;
    use std::fs;
    test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let panels = dir.path().join("workbench-project.json");
    let bounds = dir.path().join(window_layout::FILENAME);
    let invalid = br#"{"version":99,"layout":null}"#;
    fs::write(&panels, invalid).unwrap();
    fs::write(&bounds, b"bad").unwrap();
    cx.update(|cx| {
        storage::install(cx, Some(dir.path().to_owned()));
        windows::install(cx, Some(dir.path().to_owned()));
    });
    let (_shell, mut view) = project(cx);
    assert_warning_at_max_zoom(&mut view, "layout-restore-warning");
    view.update(|window, cx| {
        assert_eq!(window.notifications(cx).len(), 1);
        assert!(!window.has_active_prompt());
        window_layout::save_split(window_layout::SplitKey::ScoreMain, Some(300.), cx);
        storage::save(cx, "source", b"other profile".to_vec());
    });
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    cx.read(|cx| {
        storage::flush(cx);
        windows::flush(cx);
        assert_ne!(storage::load(cx, "project").unwrap(), invalid);
        assert_eq!(
            window_layout::split(window_layout::SplitKey::ScoreMain, cx),
            Some(300.)
        );
    });
    assert_eq!(fs::read(&panels).unwrap(), invalid);
    assert_eq!(fs::read(&bounds).unwrap(), b"bad");
    assert_eq!(
        fs::read(dir.path().join("workbench-source.json")).unwrap(),
        b"other profile"
    );
    let (_dir, _preview, mut preview) = test_support::open_score_in_app(cx, SCHEDULED, false);
    preview.dispatch_action(crate::ResetLayout);
    preview.run_until_parked();
    view.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    assert!(view.debug_bounds("layout-restore-warning").is_some());
    assert_eq!(fs::read(&panels).unwrap(), invalid);
    let (_second, mut second) = project(cx);
    assert!(second.debug_bounds("layout-restore-warning").is_none());
    second.dispatch_action(crate::ResetLayout);
    second.run_until_parked();
    view.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    view.run_until_parked();
    assert!(view.debug_bounds("layout-restore-warning").is_none());
    view.update(|window, cx| assert!(window.notifications(cx).is_empty()));
    cx.update(App::shutdown);
    let reset: Envelope = serde_json::from_slice(&fs::read(panels).unwrap()).unwrap();
    assert!(reset.layout.is_none());
    assert!(window_layout::parse_snapshot(&fs::read(bounds).unwrap()).is_some());
}

#[gpui::test]
fn unreadable_profile_is_preserved_through_shutdown(cx: &mut TestAppContext) {
    test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workbench-project.json");
    let bytes = vec![b'x'; crate::layout_storage::MAX_FILE_BYTES + 1];
    std::fs::write(&path, &bytes).unwrap();
    cx.update(|cx| storage::install(cx, Some(dir.path().to_owned())));
    let (_shell, mut view) = project(cx);
    assert!(view.debug_bounds("layout-restore-warning").is_some());
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    cx.update(App::shutdown);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}
