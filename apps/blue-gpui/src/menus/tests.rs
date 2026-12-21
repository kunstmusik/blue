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
    next: bool,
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
            .child(row(window, cx, super::PlaybackChecks::default()))
            .child(
                div()
                    .track_focus(&self.editor)
                    .on_action(cx.listener(|this, _: &crate::NextMarker, _, _| this.next = true))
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
            next: false,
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
    // The trigger inherits workbench actions, but not the editor's own actions.
    view.update(|window, cx| window.focus_next(cx));
    view.run_until_parked();
    view.update(|window, cx| {
        assert!(!host.read(cx).editor.is_focused(window));
        assert!(window.is_action_available(&crate::PreviousMarker, cx));
        assert!(!window.is_action_available(&crate::NextMarker, cx));
    });
    view.simulate_keystrokes("enter up up up up up up up enter");
    view.run_until_parked();
    assert!(zoom.get());
    view.simulate_keystrokes("space up up up up up up enter");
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
    for (id, keys) in [
        (
            "blue-view",
            if compact {
                "up up up up up up up up enter"
            } else {
                "down enter"
            },
        ),
        (
            "blue-project",
            if compact {
                "up up up up up up up enter"
            } else {
                "down enter"
            },
        ),
        (
            "blue-tools",
            if compact {
                "up up up up up enter"
            } else {
                "down enter"
            },
        ),
        (
            "blue-window",
            if compact {
                "up up up up enter enter"
            } else {
                "down enter enter"
            },
        ),
    ] {
        let button = view
            .debug_bounds(if compact { "blue-file" } else { id })
            .unwrap();
        assert!(button.right() <= px(width));
        view.simulate_click(button.center(), Modifiers::default());
        view.run_until_parked();
        view.simulate_keystrokes(keys);
        view.run_until_parked();
        assert_eq!(zoom.get(), id == "blue-view");
        zoom.set(false);
        view.update(|window, cx| assert!(host.read(cx).editor.is_focused(window)));
    }
    view.update(|_, cx| {
        let host = host.read(cx);
        assert!(host.next);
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
        if name == "Reinitialize Jython Interpreter" && action.as_any().is::<crate::ReinitializeJython>())
    );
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
                PanelKey::Generated,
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
fn orchestra_shortcut_from_generated_editor(cx: &mut TestAppContext) {
    let (_dir, _shell, mut view) =
        crate::test_support::open_score(cx, crate::test_support::SINE, true);
    assert!(view.debug_bounds("orchestra").is_none());
    view.dispatch_action(crate::ShowGenerated);
    view.run_until_parked();
    let source = view.debug_bounds("source-editor").unwrap();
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
    assert!(view.debug_bounds("source-editor").is_none());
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
