use super::{Keyboard, Mode, computer_note, piano::Layout};
use crate::{
    engine::{
        Player,
        input::{Performer, Port},
    },
    project::ProjectEditor,
    test_support,
};
use gpui_kit::{self as gpui, component::Root, *};

use core::prelude::v1::test;

#[test]
fn piano_uses_the_same_key_bounds_for_paint_and_hit_testing() {
    for width in [600., 900., 1200.] {
        let layout = Layout {
            bounds: Bounds::new(point(px(11.), px(51.)), size(px(width), px(120.))),
        };
        for black in [false, true] {
            let keys: Vec<_> = layout.keys(black).collect();
            assert_eq!(keys.len(), if black { 36 } else { 52 });
            for (note, bounds) in keys {
                let y = if black {
                    bounds.center().y
                } else {
                    bounds.bottom() - px(2.)
                };
                assert_eq!(layout.note_at(point(bounds.center().x, y)), Some(note));
            }
        }
        assert_eq!(layout.note_at(point(px(10.), px(52.))), None);
        assert_eq!(layout.note_at(point(px(11.), px(50.))), None);
    }
    assert_eq!(computer_note("z", 5), Some(60));
    assert_eq!(computer_note("2", 5), Some(73));
    assert_eq!(computer_note("P", 7), Some(112));
    assert_eq!(computer_note("option-z", 5), None);
}

fn key_down(view: &mut VisualTestContext, key: &str, held: bool) {
    view.simulate_event(KeyDownEvent {
        keystroke: Keystroke {
            key: key.into(),
            ..Default::default()
        },
        is_held: held,
        prefer_character_input: false,
    });
}

#[gpui::test]
fn releases_on_key_up_mouse_up_escape_blur_and_replaced_playback(cx: &mut TestAppContext) {
    test_support::init(cx);
    let port = Port::default();
    let _worker = Performer::new(port.clone());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("console.blue");
    std::fs::write(
        &path,
        include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue"),
    )
    .unwrap();
    let (project, player, keyboard) = cx.update(|cx| {
        let project = cx.new(|_| ProjectEditor::open(path, true));
        project.update(cx, |project, _| {
            project.midi_routing.set_mode(Mode::Direct);
        });
        let player = cx.new(|_| Player::default());
        player.update(cx, |player, cx| {
            player.set_test_input_port(Some(port));
            cx.notify();
        });
        let keyboard = cx.new(|cx| Keyboard::new(project.clone(), player.clone(), cx));
        (project, player, keyboard)
    });
    let handle = cx.open_window(size(px(900.), px(250.)), |window, cx| {
        Root::new(keyboard.clone(), window, cx)
    });
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let bounds = view.debug_bounds("virtual-keyboard-piano").unwrap();
    let first = point(bounds.left() + px(4.), bounds.bottom() - px(10.));
    let last = point(bounds.right() - px(4.), bounds.bottom() - px(10.));
    let pressed = |cx: &App| keyboard.read(cx).pressed();
    let any_pressed = |cx: &App| pressed(cx).into_iter().any(|note| note);

    view.simulate_mouse_down(first, MouseButton::Left, Modifiers::default());
    assert!(cx.read(pressed)[21]);
    view.simulate_mouse_move(last, MouseButton::Left, Modifiers::default());
    assert!(!cx.read(pressed)[21]);
    assert!(cx.read(pressed)[108]);
    view.simulate_mouse_up(
        point(px(1.), px(1.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    assert!(!cx.read(any_pressed));

    key_down(&mut view, "z", false);
    key_down(&mut view, "z", true);
    key_down(&mut view, "2", false);
    assert_eq!(cx.read(|cx| keyboard.read(cx).computer.len()), 2);
    view.simulate_event(KeyUpEvent {
        keystroke: Keystroke {
            key: "@".into(),
            ..Default::default()
        },
    });
    assert_eq!(cx.read(|cx| keyboard.read(cx).computer.len()), 1);
    view.simulate_keystrokes("up");
    assert!(cx.read(pressed)[60]);
    view.simulate_event(KeyUpEvent {
        keystroke: Keystroke {
            key: "z".into(),
            modifiers: Modifiers::shift(),
            ..Default::default()
        },
    });
    assert!(!cx.read(any_pressed));
    key_down(&mut view, "z", false);
    assert!(cx.read(pressed)[72]);
    key_down(&mut view, "escape", false);
    assert!(!cx.read(any_pressed));

    key_down(&mut view, "z", false);
    let replacement = Port::default();
    let _replacement_worker = Performer::new(replacement.clone());
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_test_input_port(Some(replacement.clone()));
            cx.notify();
        })
    });
    assert!(!cx.read(any_pressed));

    view.simulate_keystrokes("shift-up");
    assert_eq!(cx.read(|cx| keyboard.read(cx).channel), 2);
    key_down(&mut view, "z", false);
    assert!(!cx.read(any_pressed));
    view.simulate_keystrokes("shift-down");

    key_down(&mut view, "z", false);
    assert!(cx.read(pressed)[72]);
    let velocity = view
        .debug_bounds("virtual-keyboard-velocity-override")
        .unwrap()
        .center();
    view.simulate_click(velocity, Modifiers::default());
    assert!(cx.read(|cx| keyboard.read(cx).velocity_override));
    assert!(!cx.read(any_pressed));

    let field = view
        .debug_bounds("virtual-keyboard-velocity")
        .unwrap()
        .center();
    view.simulate_click(field, Modifiers::default());
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("92");
    view.simulate_keystrokes("enter");
    assert_eq!(cx.read(|cx| keyboard.read(cx).velocity), 92);

    view.simulate_click(first, Modifiers::default());
    key_down(&mut view, "z", false);
    assert!(cx.read(pressed)[72]);
    view.deactivate_window();
    assert!(!cx.read(any_pressed));

    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    view.simulate_mouse_down(first, MouseButton::Left, Modifiers::default());
    assert!(cx.read(pressed)[21]);
    view.simulate_resize(size(px(1000.), px(250.)));
    view.run_until_parked();
    assert!(!cx.read(any_pressed));
    view.simulate_mouse_up(first, MouseButton::Left, Modifiers::default());

    key_down(&mut view, "z", false);
    assert!(cx.read(pressed)[72]);
    let panic = view
        .debug_bounds("virtual-keyboard-all-notes-off")
        .unwrap()
        .center();
    view.simulate_click(panic, Modifiers::default());
    assert!(!cx.read(any_pressed));
    assert!(!replacement.ready());
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn focused_keyboard_follows_explicit_orchestra_and_track_selection_without_guessing(
    cx: &mut TestAppContext,
) {
    use super::FocusedTarget;
    use crate::workbench::Playback;

    let xml = include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue").replace(
        "</score>",
        r#"<trackLayerGroup name="Tracks" uniqueId="midi-track-group">
            <tracks><track name="Listening Track" uniqueId="midi-track"/></tracks>
          </trackLayerGroup></score>"#,
    );
    let (_dir, shell, mut view) = test_support::open_score(cx, &xml, true);
    let (project, player, keyboard) = cx.read(|cx| {
        let shell = shell.read(cx);
        let Playback::Project(project) = &shell.playback else {
            panic!("expected editable project");
        };
        (
            project.clone(),
            shell.player.clone(),
            shell.keyboard.clone().unwrap(),
        )
    });
    let port = Port::default();
    let _worker = Performer::new(port.clone());
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_test_input_port(Some(port));
            cx.notify();
        });
    });
    view.update(|window, _| window.activate_window());
    view.dispatch_action(crate::ShowVirtualKeyboard);
    view.run_until_parked();
    let press = |cx: &mut TestAppContext| {
        cx.update(|cx| keyboard.update(cx, |keyboard, cx| keyboard.press(60, cx).is_some()))
    };
    assert!(
        view.debug_bounds("virtual-keyboard-focused-target")
            .is_some()
    );
    assert!(view.debug_bounds("virtual-keyboard-channel").is_none());
    assert!(!press(cx));

    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    let row = view.debug_bounds("instrument-0").unwrap();
    view.simulate_click(
        point(row.left() + px(4.), row.center().y),
        Modifiers::default(),
    );
    view.run_until_parked();
    assert!(matches!(
        cx.read(|cx| project.read(cx).midi_routing.target()),
        Some(FocusedTarget::Orchestra(_))
    ));
    assert!(press(cx));

    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    let row = view.debug_bounds("timeline-layer-name-1-0").unwrap();
    view.simulate_click(row.center(), Modifiers::default());
    view.run_until_parked();
    assert!(matches!(
        cx.read(|cx| project.read(cx).midi_routing.target()),
        Some(FocusedTarget::Track(_))
    ));
    assert!(cx.read(|cx| {
        keyboard
            .read(cx)
            .routing_view
            .1
            .starts_with("Track: Listening Track")
    }));
    assert!(!press(cx));

    let click = |view: &mut VisualTestContext, selector| {
        let point = view.debug_bounds(selector).unwrap().center();
        view.simulate_click(point, Modifiers::default());
        view.run_until_parked();
    };
    click(&mut view, "virtual-keyboard-routing");
    assert!(view.debug_bounds("keyboard-route-focused").is_some());
    click(&mut view, "keyboard-route-direct");
    assert!(
        view.debug_bounds("virtual-keyboard-focused-target")
            .is_none()
    );
    assert!(view.debug_bounds("virtual-keyboard-channel").is_some());
    assert!(press(cx));

    click(&mut view, "virtual-keyboard-routing");
    click(&mut view, "keyboard-route-focused");
    assert!(
        view.debug_bounds("virtual-keyboard-focused-target")
            .is_some()
    );
    assert!(view.debug_bounds("virtual-keyboard-channel").is_none());
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn stale_routing_menu_cannot_change_a_replaced_project(cx: &mut TestAppContext) {
    use super::RoutingSelector;
    use crate::workbench::{PanelKey, file_drop::window_owner};

    let (dir, owner, mut view) = test_support::open_score(cx, test_support::SINE, true);
    view.update(|window, _| window.activate_window());
    view.update(|window, cx| {
        owner.update(cx, |owner, cx| {
            owner.activate_panel(PanelKey::MidiInput, window, cx)
        });
    });
    view.run_until_parked();
    let (selector, scope, project) = view.update(|window, cx| {
        let selector = RoutingSelector::Mapping(owner.read(cx).midi.as_ref().unwrap().entity_id());
        let (scope, project) = selector.scope(window, cx).unwrap();
        (selector, scope, project)
    });
    view.update(|window, cx| {
        crate::replace_project(
            ProjectEditor::open(dir.path().join("score.blue"), true),
            window,
            cx,
        );
        selector.apply(&scope, Mode::Direct, window, cx);
        let replacement = window_owner(window, cx)
            .unwrap()
            .read(cx)
            .script_project()
            .unwrap();
        assert_ne!(project.entity_id(), replacement.entity_id());
        for editor in [&project, &replacement] {
            assert_eq!(editor.read(cx).midi_routing.mode(), Mode::Focused);
            assert!(!editor.read(cx).history().unwrap().dirty());
        }
    });
}

#[gpui::test]
fn detached_mapping_owns_its_routing_menu_after_a_move(cx: &mut TestAppContext) {
    use crate::workbench::PanelKey;
    let click = |view: &mut VisualTestContext, selector: &'static str| {
        let point = view
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("Missing {selector}"))
            .center();
        view.simulate_click(point, Modifiers::default());
        view.run_until_parked();
    };
    use crate::workbench::keyboard::RoutingSelector;
    let (_dir, owner, mut view) = test_support::open_score(cx, test_support::SINE, true);
    view.update(|window, cx| {
        window.activate_window();
        owner.update(cx, |owner, cx| {
            owner.activate_panel(PanelKey::MidiInput, window, cx)
        });
    });
    view.run_until_parked();
    let (pane, project, selector, scope) = view.update(|window, cx| {
        let selector = RoutingSelector::Mapping(owner.read(cx).midi.as_ref().unwrap().entity_id());
        let (scope, project) = selector.scope(window, cx).unwrap();
        let pane = owner
            .read(cx)
            .pane_for(PanelKey::MidiInput, cx)
            .unwrap()
            .entity_id()
            .into();
        owner.update(cx, |owner, cx| owner.float_panels(pane, false, window, cx));
        (pane, project, selector, scope)
    });
    // Floating publishes the new host only after its window opens.
    view.run_until_parked();
    let handle = cx.read(|cx| owner.read(cx).frames.host(pane).unwrap().0);
    view.update(|window, cx| {
        window.activate_window();
        selector.apply(&scope, Mode::Direct, window, cx);
        assert_eq!(project.read(cx).midi_routing.mode(), Mode::Focused);
    });
    let mut frame = gpui::VisualTestContext::from_window(handle, cx);
    frame.update(|window, _| window.activate_window());
    frame.run_until_parked();
    click(&mut frame, "midi-input-routing");
    click(&mut frame, "midi-input-route-direct");
    assert_eq!(
        frame.read(|cx| project.read(cx).midi_routing.mode()),
        Mode::Direct
    );
    assert!(!frame.read(|cx| project.read(cx).history().unwrap().dirty()));
}
