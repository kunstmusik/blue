use super::{PanelKey, ZoomIn, row};
use gpui_kit::{
    self as gpui,
    component::{Root, Theme},
};
use gpui_kit::{
    AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, Modifiers,
    ParentElement, Render, Styled, TestAppContext, VisualTestContext, Window, div, px, size,
};
use std::{cell::Cell, rc::Rc};

struct MenuHost {
    editor: FocusHandle,
    next: usize,
    previous: bool,
    orchestra: bool,
    sharing: bool,
}

impl Render for MenuHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .on_action(cx.listener(|this, _: &crate::PreviousMarker, _, _| this.previous = true))
            .on_action(cx.listener(|this, _: &crate::OpenBlueShare, _, _| this.sharing = true))
            .child(row(
                window,
                cx,
                super::PlaybackChecks {
                    follow: true,
                    ..Default::default()
                },
            ))
            .child(
                div()
                    .track_focus(&self.editor)
                    .key_context("MenuEditor")
                    .on_action(cx.listener(|this, _: &crate::NextMarker, _, _| this.next += 1))
                    .on_action(
                        cx.listener(|this, _: &crate::ShowOrchestra, _, _| this.orchestra = true),
                    ),
            )
    }
}

fn open(
    cx: &mut TestAppContext,
    width: f32,
) -> (Entity<MenuHost>, Rc<Cell<bool>>, &mut VisualTestContext) {
    let zoom = Rc::new(Cell::new(false));
    cx.update(|cx| {
        gpui::init(cx);
        crate::fonts::install(cx);
        crate::style::apply_theme(cx);
        Theme::global_mut(cx).font_size = px(32.);
        let zoom = zoom.clone();
        cx.on_action(move |_: &ZoomIn, _| zoom.set(true));
    });
    let mut host = None;
    let (_, view) = cx.add_window_view(|window, cx| {
        let editor = cx.focus_handle();
        editor.focus(window, cx);
        let content = cx.new(|_| MenuHost {
            editor,
            next: 0,
            previous: false,
            orchestra: false,
            sharing: false,
        });
        host = Some(content.clone());
        Root::new(content, window, cx)
    });
    let host = host.unwrap();
    view.simulate_resize(size(px(width), px(480.)));
    view.run_until_parked();
    (host, zoom, view)
}

#[gpui::test]
fn keyboard_first(cx: &mut TestAppContext) {
    let (host, zoom, view) = open(cx, 480.);
    // Exercise the in-window menu even on desktops with a native menu.
    view.simulate_resize(size(px(480.), px(420.)));
    view.run_until_parked();
    assert_eq!(view.debug_bounds("blue-file").unwrap().size.height, px(40.));
    // The trigger inherits workbench actions, but not the editor's own actions.
    view.update(|window, cx| window.focus_next(cx));
    view.run_until_parked();
    view.update(|window, cx| {
        assert!(!host.read(cx).editor.is_focused(window));
        assert!(window.is_action_available(&crate::PreviousMarker, cx));
        assert!(!window.is_action_available(&crate::NextMarker, cx));
    });
    // The compact menu opens on checked Follow Playback. With the trigger
    // focused, the nearest available commands are Zoom In and Previous Marker.
    view.simulate_keystrokes("enter up enter");
    view.run_until_parked();
    assert!(zoom.get());
    view.simulate_keystrokes("space down enter");
    view.run_until_parked();
    view.update(|_, cx| assert!(host.read(cx).previous));
}

fn exercise(cx: &mut TestAppContext, width: f32, compact: bool) {
    let (host, zoom, view) = open(cx, width);
    assert_eq!(view.debug_bounds("blue-view").is_none(), compact);
    assert_eq!(view.debug_bounds("blue-window").is_none(), compact);
    let help = view.debug_bounds("blue-help");
    assert_eq!(help.is_none(), compact);
    if let Some(bounds) = help {
        assert!(bounds.right() <= px(width));
    }
    // The editor also enables Next Marker directly below the checked option.
    for (id, compact_keys, separate_keys) in [
        ("blue-view", "up enter", "home enter"),
        ("blue-project", "down enter", "home enter"),
        ("blue-tools", "end up up up up enter", "home enter"),
        (
            "blue-window",
            "end up up up enter enter",
            "home enter enter",
        ),
    ] {
        let button = view
            .debug_bounds(if compact { "blue-file" } else { id })
            .unwrap();
        assert!(button.right() <= px(width));
        view.simulate_click(button.center(), Modifiers::default());
        view.run_until_parked();
        view.simulate_keystrokes(if compact { compact_keys } else { separate_keys });
        view.run_until_parked();
        assert_eq!(zoom.get(), id == "blue-view");
        zoom.set(false);
        view.update(|window, cx| assert!(host.read(cx).editor.is_focused(window)));
    }
    view.update(|_, cx| {
        let host = host.read(cx);
        assert_eq!(host.next, 1);
        assert!(host.orchestra);
        assert!(host.sharing);
    });
}

#[gpui::test]
fn separate_menus(cx: &mut TestAppContext) {
    exercise(cx, 1260., false);
}

#[gpui::test]
fn compact_menu(cx: &mut TestAppContext) {
    exercise(cx, 900., true);
}

#[test]
fn script_menu_matches_interpreter_order_and_targets() {
    let menus = super::application();
    let script = menus.iter().find(|menu| menu.name == "Script").unwrap();
    assert!(
        matches!(&script.items[0], gpui::MenuItem::Action { name, action, .. }
        if name == "Reinitialize JavaScript Interpreter" && action.as_any().is::<crate::ReinitializeJavaScript>())
    );
    assert!(
        matches!(&script.items[1], gpui::MenuItem::Action { name, action, .. }
        if name == "Reinitialize Python Interpreter (Jython)" && action.as_any().is::<crate::ReinitializeJython>())
    );
}

#[test]
fn project_menu_keeps_both_csd_inspections() {
    let menus = super::application();
    let project = menus
        .iter()
        .find(|menu| menu.name == super::PROJECT_MENU)
        .unwrap();
    assert!(project.items.iter().any(|item| matches!(item,
        gpui::MenuItem::Action { name, action, .. }
        if name == "Generate CSD to Screen" && action.as_any().is::<crate::ShowDiskCsd>()
    )));
    assert!(project.items.iter().any(|item| matches!(item,
        gpui::MenuItem::Action { name, action, .. }
        if name == "Generate Realtime CSD to Screen" && action.as_any().is::<crate::ShowRealtimeCsd>()
    )));
}

#[test]
fn window_menu_has_only_registered_commands() {
    let menus = super::application();
    let window = menus.iter().find(|menu| menu.name == "Window").unwrap();
    let expected = [
        (
            "Editors",
            &[
                PanelKey::Score,
                PanelKey::Orchestra,
                PanelKey::Opcodes,
                PanelKey::Tables,
                PanelKey::GlobalOrchestra,
                PanelKey::GlobalScore,
                PanelKey::ProjectProperties,
                PanelKey::BlueLive,
                PanelKey::Clips,
                PanelKey::Source,
            ][..],
        ),
        (
            "Properties",
            &[
                PanelKey::ScratchPad,
                PanelKey::Properties,
                PanelKey::Libraries,
                PanelKey::AudioPlayer,
                PanelKey::SoundFontViewer,
                PanelKey::Markers,
                PanelKey::UndoHistory,
                PanelKey::MidiInput,
                PanelKey::ProjectSounds,
            ],
        ),
        (
            "Output",
            &[
                PanelKey::ScoreEditor,
                PanelKey::Output,
                PanelKey::Mixer,
                PanelKey::VirtualKeyboard,
                PanelKey::FileManager,
            ],
        ),
        (
            "REPL",
            &[
                PanelKey::JavaScriptConsole,
                PanelKey::PythonConsole,
                PanelKey::ClojureConsole,
            ],
        ),
    ];
    assert_eq!(window.items.len(), expected.len() + 2);
    for (item, (name, keys)) in window.items.iter().zip(expected) {
        let gpui::MenuItem::Submenu(group) = item else {
            panic!("Expected a submenu for {name}");
        };
        assert_eq!(group.name, name);
        assert_eq!(group.items.len(), keys.len());
        for (item, key) in group.items.iter().zip(keys) {
            let gpui::MenuItem::Action { name, action, .. } = item else {
                panic!("Expected a command for {}", key.title());
            };
            assert_eq!(name, key.title());
            assert!(action.partial_eq(&*key.action()));
        }
    }
    assert!(matches!(window.items[4], gpui::MenuItem::Separator));
    assert!(matches!(
        &window.items[5],
        gpui::MenuItem::Action { name, action, .. }
            if name == "Reset Windows" && action.as_any().is::<crate::ResetLayout>()
    ));
}

#[gpui::test]
fn orchestra_shortcut_from_tables_editor(cx: &mut TestAppContext) {
    let (_dir, _shell, mut view) =
        crate::test_support::open_score(cx, crate::test_support::SINE, true);
    assert!(view.debug_bounds("orchestra").is_none());
    view.dispatch_action(crate::ShowTables);
    view.run_until_parked();
    let source = view.debug_bounds("project-code-tables").unwrap();
    view.simulate_click(source.center(), Modifiers::default());
    view.run_until_parked();
    let editor = view.update(|window, cx| window.focused(cx).unwrap());

    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-2"
    } else {
        "ctrl-2"
    });
    view.run_until_parked();
    assert!(view.debug_bounds("orchestra").is_some());
    assert!(view.debug_bounds("project-code-tables").is_none());
    view.update(|window, _| assert!(!editor.is_focused(window)));
}

#[gpui::test]
fn native_checks_update_without_reinstalling_menus(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.set_menus(super::application());
        for (follow, looping) in [
            (false, false),
            (true, false),
            (false, true),
            (true, true),
            (false, false),
        ] {
            let checks = super::PlaybackChecks {
                follow,
                looping,
                follow_on_start: !follow,
            };
            super::sync_native(checks, cx);
            assert_eq!(
                cx.try_global::<super::PlaybackChecks>()
                    .copied()
                    .unwrap_or_default(),
                checks
            );

            // The headless platform only sees the initial menu installation.
            let menus = cx.get_menus().unwrap();
            let playback = menus
                .iter()
                .find(|menu| menu.name == super::PROJECT_MENU)
                .unwrap();
            let checked = |label: &str| {
                playback
                    .items
                    .iter()
                    .find_map(|item| match item {
                        gpui::OwnedMenuItem::Action { name, checked, .. } if name == label => {
                            Some(*checked)
                        }
                        _ => None,
                    })
                    .unwrap()
            };
            assert!(!checked(super::FOLLOW_PLAYBACK));
            assert!(!checked(super::FOLLOW_ON_START));
            assert_eq!(
                checks.native_items(),
                [
                    (super::FOLLOW_PLAYBACK, follow),
                    (super::FOLLOW_ON_START, !follow),
                    (super::LOOP_RENDERING, looping)
                ]
            );
            assert!(!checked(super::LOOP_RENDERING));
        }
    });
}

#[test]
fn file_menu_recent_projects_empty_populated_and_clear_order() {
    let empty_menus = super::application();
    let file = empty_menus.iter().find(|menu| menu.name == "File").unwrap();
    let opens = file
        .items
        .iter()
        .filter_map(|entry| match entry {
            gpui::MenuItem::Action { name, action, .. } if name.starts_with("Open") => {
                Some((name.to_string(), action.as_any().type_id()))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        opens,
        [
            ("Open…".into(), std::any::TypeId::of::<crate::OpenProject>()),
            (
                "Open Example Project…".into(),
                std::any::TypeId::of::<crate::OpenExample>()
            ),
            (
                "Open CSD Demo".into(),
                std::any::TypeId::of::<crate::OpenDemo>()
            ),
        ]
    );
    let render_idx = file
        .items
        .iter()
        .position(|item| {
            matches!(
                item,
                gpui::MenuItem::Action { name, .. } if name == "Render to Disk and Open"
            )
        })
        .unwrap();
    assert!(matches!(
        file.items[render_idx + 1],
        gpui::MenuItem::Separator
    ));
    let gpui::MenuItem::Submenu(recent) = &file.items[render_idx + 2] else {
        panic!("expected Recent Projects submenu after Render to Disk and Open");
    };
    assert_eq!(recent.name, "Recent Projects");
    assert_eq!(recent.items.len(), 1);
    assert!(matches!(
        &recent.items[0],
        gpui::MenuItem::Action { name, action, disabled, .. }
            if name == "No Recent Projects"
                && *disabled
                && action.as_any().is::<crate::NoRecentProjects>()
    ));

    let a = std::path::PathBuf::from("/alpha/song.blue");
    let b = std::path::PathBuf::from("/beta/song.blue");
    let populated = crate::workbench::files::menu(&[a.clone(), b.clone()]);
    let gpui::MenuItem::Submenu(recent) = &populated.items[render_idx + 2] else {
        panic!("expected Recent Projects submenu");
    };
    assert_eq!(recent.items.len(), 4);
    assert!(matches!(
        &recent.items[0],
        gpui::MenuItem::Action { name, action, disabled, .. }
            if name == "song.blue — /alpha"
                && !*disabled
                && action.as_any().downcast_ref::<crate::OpenRecentProject>()
                    == Some(&crate::OpenRecentProject { path: a })
    ));
    assert!(matches!(
        &recent.items[1],
        gpui::MenuItem::Action { name, action, disabled, .. }
            if name == "song.blue — /beta"
                && !*disabled
                && action.as_any().downcast_ref::<crate::OpenRecentProject>()
                    == Some(&crate::OpenRecentProject { path: b })
    ));
    assert!(matches!(recent.items[2], gpui::MenuItem::Separator));
    assert!(matches!(
        &recent.items[3],
        gpui::MenuItem::Action { name, action, disabled, .. }
            if name == "Clear Recent"
                && !*disabled
                && action.as_any().is::<crate::ClearRecentProjects>()
    ));
}

#[gpui::test]
fn menu_row_disables_no_recent_and_enables_recent_only_with_listener(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("recent-test.blue");
    let (_, _, view) = open(cx, 1260.);
    let up_to_recent = if cfg!(target_os = "macos") {
        "up up up"
    } else {
        "up up up up"
    };
    let open_action = crate::OpenRecentProject {
        path: target.clone(),
    };

    // Empty recents: No Recent Projects stays disabled even when all actions are available.
    view.update(|window, cx| {
        crate::recents::install_at(dir.path().join("recents"), cx);
        crate::menus::install(cx);
        let actions = window.available_actions(cx);
        assert!(super::item_disabled(
            &crate::NoRecentProjects,
            true,
            &actions,
            true,
        ));
        assert!(super::item_disabled(&open_action, false, &actions, false,));
        assert!(super::item_disabled(
            &crate::ClearRecentProjects,
            false,
            &actions,
            false,
        ));
    });

    // Record a recent project live (without rebuilding MenuHost). Without a
    // listener, menus::row must keep both OpenRecentProject and ClearRecentProjects disabled.
    view.update(|window, cx| {
        crate::recents::record(&target, cx);
        let can_open_recent = window.is_action_available(
            &crate::OpenRecentProject {
                path: std::path::PathBuf::new(),
            },
            cx,
        );
        let actions = window.available_actions(cx);
        assert!(!can_open_recent);
        assert!(super::item_disabled(
            &open_action,
            false,
            &actions,
            can_open_recent,
        ));
        assert!(super::item_disabled(
            &crate::ClearRecentProjects,
            false,
            &actions,
            can_open_recent,
        ));
    });

    // Register global listeners for OpenRecentProject and ClearRecentProjects:
    // both become enabled and menus::row dispatches the exact payload path.
    let opened = Rc::new(std::cell::RefCell::new(None));
    let capture = opened.clone();
    let cleared = Rc::new(Cell::new(false));
    let cleared_flag = cleared.clone();
    view.update(|window, cx| {
        cx.on_action(move |action: &crate::OpenRecentProject, _| {
            *capture.borrow_mut() = Some(action.path.clone());
        });
        cx.on_action(move |_: &crate::ClearRecentProjects, _| {
            cleared_flag.set(true);
        });
        let can_open_recent = window.is_action_available(
            &crate::OpenRecentProject {
                path: std::path::PathBuf::new(),
            },
            cx,
        );
        let actions = window.available_actions(cx);
        assert!(can_open_recent);
        assert!(!super::item_disabled(
            &open_action,
            false,
            &actions,
            can_open_recent,
        ));
        assert!(!super::item_disabled(
            &crate::ClearRecentProjects,
            false,
            &actions,
            can_open_recent,
        ));
        assert!(super::item_disabled(
            &crate::NoRecentProjects,
            true,
            &actions,
            can_open_recent,
        ));
    });
    let file_button = view.debug_bounds("blue-file").unwrap();
    view.simulate_click(file_button.center(), Modifiers::default());
    view.run_until_parked();
    view.simulate_keystrokes(&format!("{up_to_recent} enter enter"));
    view.run_until_parked();
    assert_eq!(*opened.borrow(), Some(target.clone()));

    let file_button = view.debug_bounds("blue-file").unwrap();
    view.simulate_click(file_button.center(), Modifiers::default());
    view.run_until_parked();
    view.simulate_keystrokes(&format!("{up_to_recent} enter up enter"));
    view.run_until_parked();
    assert!(cleared.get());
}

#[gpui::test]
fn synced_recents_refreshes_on_distinct_native_spellings_and_preserves_checks(
    cx: &mut TestAppContext,
) {
    use gpui_kit::OwnedMenuItem;

    let dir = tempfile::tempdir().unwrap();
    let canonical = dir.path().join("same.blue");
    let dotted = dir.path().join(".").join("same.blue");
    assert_ne!(canonical.as_os_str(), dotted.as_os_str());
    let checks = super::PlaybackChecks {
        follow: true,
        follow_on_start: false,
        looping: true,
    };

    cx.update(|cx| {
        crate::recents::install_at(dir.path().join("recents"), cx);
        cx.set_global(checks);
        super::install(cx);
        crate::recents::record(&canonical, cx);
        crate::recents::record(&dotted, cx);
    });
    cx.run_until_parked();
    let recent_paths = |cx: &TestAppContext| {
        cx.read(|cx| {
            let menus = cx.get_menus().unwrap();
            let file = menus.iter().find(|menu| menu.name == "File").unwrap();
            file.items
                .iter()
                .find_map(|item| match item {
                    OwnedMenuItem::Submenu(sub) if sub.name == "Recent Projects" => Some(
                        sub.items
                            .iter()
                            .filter_map(|item| match item {
                                OwnedMenuItem::Action { action, .. } => action
                                    .as_any()
                                    .downcast_ref::<crate::OpenRecentProject>()
                                    .map(|open| open.path.as_os_str().to_owned()),
                                _ => None,
                            })
                            .collect::<Vec<_>>(),
                    ),
                    _ => None,
                })
                .unwrap()
        })
    };
    assert_eq!(
        recent_paths(cx),
        [
            dotted.as_os_str().to_owned(),
            canonical.as_os_str().to_owned()
        ]
    );

    // Reordering distinct native spellings that compare equal under Path::eq
    // must still rebuild the submenu and keep PlaybackChecks intact.
    cx.update(|cx| crate::recents::record(&canonical, cx));
    cx.run_until_parked();
    assert_eq!(
        recent_paths(cx),
        [
            canonical.as_os_str().to_owned(),
            dotted.as_os_str().to_owned()
        ]
    );
    cx.read(|cx| {
        let menus = cx.get_menus().unwrap();
        let project = menus
            .iter()
            .find(|menu| menu.name == super::PROJECT_MENU)
            .unwrap();
        let checked = |label: &str| {
            project
                .items
                .iter()
                .find_map(|item| match item {
                    OwnedMenuItem::Action { name, checked, .. } if name == label => Some(*checked),
                    _ => None,
                })
                .unwrap()
        };
        assert!(checked(super::FOLLOW_PLAYBACK));
        assert!(!checked(super::FOLLOW_ON_START));
        assert!(checked(super::LOOP_RENDERING));
    });
}

#[gpui::test]
fn rendered_command_uses_the_editors_binding_and_dispatches_once(cx: &mut TestAppContext) {
    use crate::style::{TextRole, palette, probe::Probe};
    use gpui::base::test_support::snapshots;
    let (host, _, view) = open(cx, 1920.);
    view.update(|_, cx| {
        cx.bind_keys([
            gpui::KeyBinding::new("f9", crate::NextMarker, None),
            gpui::KeyBinding::new("f8", crate::NextMarker, Some("MenuEditor")),
        ]);
    });
    view.simulate_resize(size(px(1920.), px(1800.)));
    view.run_until_parked();
    let probe = Probe::start();
    view.update(|window, cx| window.draw(cx).clear(cx));
    probe.assert_label(
        "Project",
        TextRole::Body,
        gpui::rgb(palette::FOREGROUND).into(),
    );
    let button = view.debug_bounds("blue-project").unwrap();
    view.simulate_click(button.center(), Modifiers::default());
    view.run_until_parked();
    let item = |view: &mut VisualTestContext, name: &str| {
        view.update(|window, _| {
            snapshots(window)
                .into_iter()
                .find(|row| row.role() == Some(gpui::Role::MenuItem) && row.label() == Some(name))
                .unwrap_or_else(|| panic!("missing menu item {name}"))
        })
    };
    let command = "Navigate to Next Marker";
    let disabled = "Rewind to Start";
    let muted = gpui::rgb(palette::CONTROL_MUTED).into();
    probe.assert_label(
        command,
        TextRole::Body,
        gpui::rgb(palette::FOREGROUND).into(),
    );
    probe.assert_label(disabled, TextRole::Body, muted);
    probe.assert_label("F8", TextRole::Callout, muted);
    assert_eq!(item(view, command).checked(), None);
    assert_eq!(item(view, super::FOLLOW_PLAYBACK).checked(), Some(true));
    assert_eq!(item(view, super::FOLLOW_ON_START).checked(), Some(false));
    let inactive = item(view, disabled);
    assert_eq!(inactive.disabled(), Some(true));
    view.simulate_click(inactive.bounds().center(), Modifiers::default());
    view.run_until_parked();
    view.update(|_, cx| assert_eq!(host.read(cx).next, 0));
    let next = item(view, command);
    assert!(next.visible());
    assert_eq!(next.bounds().size.height, px(56.));
    view.simulate_click(next.bounds().center(), Modifiers::default());
    view.run_until_parked();
    view.update(|window, cx| {
        assert_eq!(host.read(cx).next, 1);
        assert!(host.read(cx).editor.is_focused(window));
    });
}

#[gpui::test]
fn output_preview_copy_survives_in_window_edit_menu_dismissal(cx: &mut TestAppContext) {
    use crate::panels::Output;
    struct Preview {
        output: Entity<Output>,
        open: bool,
    }
    impl Render for Preview {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .flex()
                .flex_col()
                .size_full()
                .child(super::row_with_preview(
                    window,
                    cx,
                    Default::default(),
                    self.open.then(|| self.output.clone()),
                ))
                .children(self.open.then(|| {
                    div()
                        .flex_1()
                        .child(self.output.clone())
                        .on_mouse_down_out(cx.listener(|this, _: &gpui::MouseDownEvent, _, cx| {
                            this.open = false;
                            cx.notify();
                        }))
                }))
        }
    }

    crate::test_support::init(cx);
    let player = cx.new(|_| crate::engine::Player::default());
    player.update(cx, |player, _| {
        player.append_test_output(b"only this selection")
    });
    let output = cx.new(|cx| Output::new(&player, cx));
    let (_, view) = cx.add_window_view(|window, cx| {
        let content = cx.new(|_| Preview {
            output: output.clone(),
            open: true,
        });
        Root::new(content, window, cx)
    });
    view.simulate_resize(size(px(1000.), px(480.)));
    view.run_until_parked();
    let (start, end) = view.update(|window, cx| {
        window.draw(cx).clear(cx);
        (
            output.read(cx).message_point(5).unwrap(),
            output.read(cx).message_point(9).unwrap(),
        )
    });
    view.simulate_mouse_down(start, gpui::MouseButton::Left, Modifiers::default());
    view.simulate_mouse_up(end, gpui::MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    let edit = view.debug_bounds("blue-edit").unwrap().center();
    view.simulate_click(edit, Modifiers::default());
    view.run_until_parked();
    assert!(view.debug_bounds("output-log").is_none());
    // Only Copy and Select All were available on the Output host.
    view.simulate_keystrokes("home enter");
    view.run_until_parked();
    view.update(|_, cx| assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "this"));
}

#[test]
fn chooser_labels_keep_their_command_bindings() {
    let menus = super::application();
    let label = |kind: std::any::TypeId| {
        menus
            .iter()
            .flat_map(|menu| &menu.items)
            .find_map(|item| match item {
                gpui::MenuItem::Action { name, action, .. }
                    if action.as_any().type_id() == kind =>
                {
                    Some(name.as_str())
                }
                _ => None,
            })
            .unwrap()
    };
    use std::any::TypeId;
    assert_eq!(label(TypeId::of::<crate::ShowSettings>()), "Settings…");
    assert_eq!(
        label(TypeId::of::<crate::EditTempoMap>()),
        "Edit Tempo Map…"
    );
    assert_eq!(
        label(TypeId::of::<crate::EditMeterMap>()),
        "Edit Time Signature Map…"
    );
    assert_eq!(
        label(TypeId::of::<crate::ExportGeneratedCsd>()),
        "Generate CSD to File…"
    );
}
