//! Exercise the Window menu's project commands through the rendered dispatch tree.
use super::{Pane, PanelKey, Workbench};
use crate::test_support;
use gpui_kit::{
    self as gpui, Entity, Focusable, MenuItem, TestAppContext, VisualTestContext,
    component::dock::{DockPlacement, PanelId},
};

fn assert_revealed(
    shell: &Entity<Workbench>,
    pane: &Entity<Pane>,
    key: PanelKey,
    view: &mut VisualTestContext,
) {
    view.run_until_parked();
    view.update(|window, cx| {
        let owner = shell.read(cx);
        let id = PanelId::from(pane.entity_id());
        assert_eq!(
            owner.panel_window(id, cx),
            window.window_handle(),
            "{key:?}"
        );
        assert!(owner.active_panel(id, cx), "inactive {key:?}");
        assert_eq!(
            owner
                .panes()
                .filter(|p| p.read(cx).key == key)
                .map(Entity::entity_id)
                .collect::<Vec<_>>(),
            [pane.entity_id()],
            "registered panes for {key:?}"
        );
        let area = owner.area.read(cx);
        assert_eq!(
            [
                DockPlacement::Center,
                DockPlacement::Left,
                DockPlacement::Right,
                DockPlacement::Bottom
            ]
            .into_iter()
            .filter_map(|edge| area.layout(edge))
            .flat_map(|tree| tree.panels())
            .filter(|panel| *panel == id)
            .count(),
            1,
            "docked copies of {key:?}"
        );
        assert!(
            pane.focus_handle(cx).contains_focused(window, cx),
            "focus outside {key:?}"
        );
    });
}

fn window_commands<'a>(
    menus: &'a [gpui::Menu],
    group: &'static str,
) -> impl Iterator<Item = (PanelKey, &'a dyn gpui::Action)> {
    let menu = menus.iter().find(|menu| menu.name == "Window").unwrap();
    let items = menu
        .items
        .iter()
        .find_map(|item| match item {
            MenuItem::Submenu(sub) if sub.name == group => Some(&sub.items),
            _ => None,
        })
        .unwrap();
    items.iter().filter_map(move |item| {
        let MenuItem::Action {
            action,
            name,
            checked: false,
            disabled: false,
            os_action: None,
        } = item
        else {
            panic!("expected enabled, unchecked Window command in {group}");
        };
        let key = PanelKey::ALL
            .into_iter()
            .find(|key| action.partial_eq(&*key.action()))
            .unwrap();
        if matches!(key, PanelKey::Generated | PanelKey::Source) {
            return None;
        }
        assert_eq!(name, key.title());
        assert_eq!(group, key.menu_group());
        Some((key, &**action))
    })
}

fn check_group(cx: &mut TestAppContext, group: &'static str, expected: usize, shortcuts: usize) {
    let (dir, shell, mut view) = test_support::open_score(cx, test_support::TARGETS, true);
    view.simulate_accessibility_activation();
    let area = view.update(|_, cx| {
        let owner = shell.read(cx);
        let files = owner.media_tools.as_ref().unwrap().files().clone();
        let area = owner.area.clone();
        files.update(cx, |files, _| files.use_home(dir.path().to_owned()));
        area
    });
    let menus = crate::menus::application();
    let mut checked = 0;
    let mut bound = 0;
    for (key, action) in window_commands(&menus, group) {
        let pane = view.update(|_, cx| shell.read(cx).pane_for(key, cx).unwrap());
        let id = PanelId::from(pane.entity_id());
        // Reveal first, including Mixer and Output which start on the rail.
        view.update(|window, cx| {
            shell.update(cx, |owner, cx| owner.activate_panel(key, window, cx))
        });
        assert_revealed(&shell, &pane, key, &mut view);

        // Select a sibling so even the last editor can be removed, and the
        // next command starts with a live keyboard target in this window.
        let sibling = match key {
            PanelKey::Score => PanelKey::GlobalOrchestra,
            PanelKey::ScratchPad => PanelKey::Properties,
            PanelKey::Output => PanelKey::ScoreEditor,
            _ => match key.placement() {
                DockPlacement::Center => PanelKey::Score,
                DockPlacement::Right => PanelKey::ScratchPad,
                DockPlacement::Bottom => PanelKey::Output,
                DockPlacement::Left => unreachable!(),
            },
        };
        view.update(|window, cx| {
            shell.update(cx, |owner, cx| owner.activate_panel(sibling, window, cx))
        });
        view.run_until_parked();
        view.update(|window, cx| {
            assert!(area.read(cx).panel(id).is_some(), "missing {key:?}");
            assert!(!shell.read(cx).active_panel(id, cx), "still active {key:?}");
            assert!(window.is_action_available(action, cx), "disabled {key:?}");
        });
        if let Some(binding) = key.shortcut() {
            bound += 1;
            view.simulate_keystrokes(binding);
        } else {
            view.update(|window, cx| window.dispatch_action(action.boxed_clone(), cx));
        }
        assert_revealed(&shell, &pane, key, &mut view);

        view.update(|window, cx| {
            area.update(cx, |area, cx| area.remove_panel(pane.clone(), window, cx))
        });
        view.run_until_parked();
        view.update(|window, cx| {
            shell.update(cx, |owner, cx| owner.activate_panel(sibling, window, cx))
        });
        view.run_until_parked();
        view.update(|window, cx| {
            assert!(area.read(cx).panel(id).is_none(), "not closed {key:?}");
            assert!(window.is_action_available(action, cx), "disabled {key:?}");
            window.dispatch_action(action.boxed_clone(), cx);
        });
        assert_revealed(&shell, &pane, key, &mut view);
        let tabs = crate::style::probe::named_nodes(&mut view, gpui::Role::Tab, key.title());
        assert_eq!(tabs.len(), 1, "named tab for {key:?}");
        assert_eq!(tabs[0]["selected"], true, "unselected tab for {key:?}");
        if key == PanelKey::Libraries {
            let recovery = crate::style::probe::named_nodes(
                &mut view,
                gpui::Role::Group,
                "Libraries need recovery",
            );
            assert_eq!(recovery.len(), 1);
            view.update(|window, cx| {
                let user = &shell.read(cx).library_panels().unwrap().user;
                assert!(user.focus_handle(cx).is_focused(window));
            });
        }
        view.simulate_keystrokes("tab");
        view.run_until_parked();
        view.update(|window, cx| window.dispatch_action(action.boxed_clone(), cx));
        assert_revealed(&shell, &pane, key, &mut view);
        checked += 1;
    }
    assert_eq!((checked, bound), (expected, shortcuts));
}

#[gpui::test]
fn editors(cx: &mut TestAppContext) {
    check_group(cx, "Editors", 9, 8);
}

#[gpui::test]
fn properties(cx: &mut TestAppContext) {
    check_group(cx, "Properties", 9, 5);
}

#[gpui::test]
fn output(cx: &mut TestAppContext) {
    check_group(cx, "Output", 5, 3);
}

#[gpui::test]
fn repl(cx: &mut TestAppContext) {
    check_group(cx, "REPL", 3, 0);
}

#[gpui::test]
fn populated_library_returns_to_the_selected_tree_row(cx: &mut TestAppContext) {
    use blue_host::libraries::{Client, LibraryType, Profile};
    let (dir, shell, mut view) = test_support::open_score(cx, test_support::TARGETS, true);
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, _) = Client::open(&profile, Default::default()).unwrap();
    let root = client.get_root(LibraryType::Instrument).unwrap();
    client
        .create_folder(LibraryType::Instrument, &root.id, "Studies")
        .unwrap();
    client.close().unwrap();
    let library = view.update(|_, cx| {
        let library = shell.read(cx).library_panels().unwrap().user.clone();
        library.update(cx, |panel, _| panel.use_disposable(profile));
        library
    });
    view.simulate_accessibility_activation();
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    for key in ["home", "right", "down"] {
        view.simulate_keystrokes(key);
        view.run_until_parked();
    }
    view.dispatch_action(crate::ShowScratchPad);
    view.run_until_parked();
    assert!(view.debug_bounds("library-tree").is_none());
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    view.update(|window, cx| assert!(library.focus_handle(cx).is_focused(window)));
    let rows = crate::style::probe::named_nodes(&mut view, gpui::Role::TreeItem, "Studies");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["selected"], true);
    // Retire the SQLite worker before dropping its temporary profile.
    let (area, pane) = view.update(|_, cx| {
        let owner = shell.read(cx);
        (
            owner.area.clone(),
            owner.pane_for(PanelKey::Libraries, cx).unwrap(),
        )
    });
    view.update(|window, cx| area.update(cx, |area, cx| area.remove_panel(pane, window, cx)));
    view.run_until_parked();
}

mod populated;
