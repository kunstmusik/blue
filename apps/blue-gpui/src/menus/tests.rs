use super::{ZoomIn, row};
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
}

impl Render for MenuHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .on_action(cx.listener(|this, _: &crate::PreviousMarker, _, _| this.previous = true))
            .child(row(window, cx, super::PlaybackChecks::default()))
            .child(
                div()
                    .track_focus(&self.editor)
                    .on_action(cx.listener(|this, _: &crate::NextMarker, _, _| this.next = true)),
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
    view.simulate_keystrokes("enter up up enter");
    view.run_until_parked();
    assert!(zoom.get());
    view.simulate_keystrokes("space up enter");
    view.run_until_parked();
    view.update(|_, cx| assert!(host.read(cx).previous));
}

fn exercise(cx: &mut TestAppContext, width: f32, compact: bool) {
    let (host, zoom, view) = open(cx, width);
    assert_eq!(view.debug_bounds("blue-view").is_none(), compact);
    for (id, keys) in [
        (
            "blue-view",
            if compact {
                "up up up enter"
            } else {
                "down enter"
            },
        ),
        ("blue-playback", "up enter"),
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
    view.update(|_, cx| assert!(host.read(cx).next));
}

#[gpui::test]
fn separate_menus(cx: &mut TestAppContext) {
    exercise(cx, 900., false);
}

#[gpui::test]
fn compact_menu(cx: &mut TestAppContext) {
    exercise(cx, 480., true);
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
            let checks = super::PlaybackChecks { follow, looping };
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
                .find(|menu| menu.name == super::PLAYBACK_MENU)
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
            assert!(!checked(super::LOOP_RENDERING));
        }
    });
}
