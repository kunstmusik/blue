//! Kit sets text_sm on each popup row. Set the role inside that row and let
//! Kit own the highlight, checks, key hints, activation and focus transfer.
use super::{BlueTypography, TextRole, measured, unit};
use gpui_kit::{
    Div, InteractiveElement, ParentElement, SharedString, Styled, component::menu::PopupMenuItem,
    div,
};

/// Keep the text distinct from the hit target. Truncation doesn't change the
/// full name exposed by the menu item.
pub(crate) fn label(text: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .min_h(unit(28.))
        .items_center()
        .blue_text(TextRole::Body)
        .whitespace_nowrap()
        // Keep distinguishing suffixes such as MIDI source ordinals visible.
        .text_ellipsis_middle()
        .child(measured(text))
}

pub(crate) fn action_label(text: impl Into<SharedString>, danger: bool) -> Div {
    let content = label(text);
    if danger {
        content.text_color(gpui_kit::rgb(super::palette::POPUP_DANGER))
    } else {
        content
    }
}

// The wrapping Kit row sizes its custom child at its intrinsic width. Leave
// space for the border, padding and an optional check or arrow at either end.
fn contents(text: SharedString, window: &gpui_kit::Window) -> Div {
    let rem = window.rem_size();
    let popup = crate::menus::popup_width(window);
    label(text).max_w((popup - rem * 4.).max(rem))
}

/// For ordinary commands, including those inside submenus. Keep Kit's
/// dedicated menu_with_check* for action toggles (it tracks unchecked state)
/// and its native danger() rows where it owns destructive highlighting.
pub(crate) fn item(text: impl Into<SharedString>) -> PopupMenuItem {
    let text = text.into();
    let name = text.clone();
    PopupMenuItem::element(move |window, _| contents(text.clone(), window))
        .accessibility_label(name)
}

pub(crate) fn identified(
    text: impl Into<SharedString>,
    selector: impl Into<String>,
) -> PopupMenuItem {
    let text = text.into();
    let name = text.clone();
    let selector = selector.into();
    PopupMenuItem::element(move |window, _| {
        contents(text.clone(), window).debug_selector(|| selector.clone())
    })
    .accessibility_label(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        style::{palette, probe::Probe},
        test_support,
    };
    use gpui_kit::{
        self as gpui, Context, Entity, Focusable, IntoElement, Render, TestAppContext, Window,
        base::test_support::find, component::menu::PopupMenu, px, rgb,
    };
    use std::{cell::Cell, rc::Rc};

    struct Menu(Entity<PopupMenu>);

    impl Render for Menu {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .flex()
                .items_start()
                .font_family("Roboto")
                .blue_text(TextRole::Title2)
                .child(self.0.clone())
        }
    }

    #[gpui::test]
    fn zoomed_short_menus_scroll_to_the_last_row_and_escape_to_the_trigger(
        cx: &mut TestAppContext,
    ) {
        use crate::style::BlueButton;
        use gpui_kit::{
            AppContext, FocusHandle, Modifiers,
            component::{Root, Theme, button::Button, menu::DropdownMenu},
            size,
        };
        struct Trigger(FocusHandle, Rc<Cell<usize>>);
        impl Render for Trigger {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let calls = self.1.clone();
                div().size_full().child(
                    Button::new("snap-test")
                        .track_focus(&self.0)
                        .debug_selector(|| "snap-test".into())
                        .blue_label("Grid")
                        .dropdown_menu(move |menu, window, _| {
                            (0..17).fold(crate::menus::bounded_popup(menu, window), |menu, i| {
                                let calls = calls.clone();
                                menu.item(
                                    identified(format!("Choice {i}"), format!("choice-{i}"))
                                        .on_click(move |_, _, _| {
                                            assert_eq!(i, 16);
                                            calls.set(calls.get() + 1);
                                        }),
                                )
                            })
                        }),
                )
            }
        }
        test_support::init(cx);
        cx.update(|cx| Theme::global_mut(cx).font_size = px(32.));
        let calls = Rc::new(Cell::new(0));
        let (_, view) = cx.add_window_view(|window, cx| {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            let button = cx.new(|_| Trigger(focus, calls.clone()));
            Root::new(button, window, cx)
        });
        view.simulate_resize(size(px(520.), px(440.)));
        view.run_until_parked();
        let open = view.debug_bounds("snap-test").unwrap().center();
        view.simulate_click(open, Modifiers::default());
        view.run_until_parked();
        view.simulate_keystrokes("up");
        view.run_until_parked();
        let last = view.debug_bounds("choice-16").unwrap();
        assert!(
            last.top() >= px(0.) && last.bottom() <= px(440.),
            "{last:?}"
        );
        view.simulate_keystrokes("escape");
        view.run_until_parked();
        assert_eq!(calls.get(), 0);
        assert!(view.debug_bounds("choice-16").is_none());
        view.simulate_keystrokes("enter up enter");
        view.run_until_parked();
        assert_eq!(calls.get(), 1);
    }

    #[gpui::test]
    fn popup_labels_keep_names_states_and_keyboard_dispatch(cx: &mut TestAppContext) {
        const LONG: &str = "A very long command that will not fit in this constrained popup";
        test_support::init(cx);
        let probe = Probe::start();
        let count = Rc::new(Cell::new(0));
        let called = count.clone();
        let (_, view) = cx.add_window_view(|window, cx| {
            let menu = PopupMenu::build(window, cx, |menu, window, cx| {
                menu.max_w(px(200.))
                    .item(identified(LONG, "long-command"))
                    .item(
                        item("Unavailable")
                            .disabled(true)
                            .on_click(|_, _, _| panic!("disabled")),
                    )
                    .item(item("Active").checked(true))
                    .menu_with_check("Inactive", false, Box::new(crate::ShowOrchestra))
                    // Libraries use a custom danger label. Native danger items
                    // must stay native for Kit's icon and hover treatment.
                    .item(
                        PopupMenuItem::element(|_, _| action_label("Delete…", true))
                            .accessibility_label("Delete…"),
                    )
                    .item(PopupMenuItem::new("Remove").danger())
                    .submenu("More", window, cx, move |menu, _, _| {
                        let called = called.clone();
                        menu.item(
                            item("Duplicate").on_click(move |_, _, _| called.set(called.get() + 1)),
                        )
                    })
            });
            menu.read(cx).focus_handle(cx).focus(window, cx);
            Menu(menu)
        });
        view.simulate_resize(gpui::size(px(210.), px(470.)));
        view.run_until_parked();
        view.update(|window, cx| window.draw(cx).clear(cx));
        probe.assert_label(LONG, TextRole::Body, rgb(palette::FOREGROUND).into());
        probe.assert_label(
            "Unavailable",
            TextRole::Body,
            rgb(palette::CONTROL_MUTED).into(),
        );
        // The checked item opens highlighted in Kit 1.2.
        probe.assert_label("Active", TextRole::Body, rgb(palette::BRIGHT).into());
        probe.assert_label("Delete…", TextRole::Body, rgb(palette::POPUP_DANGER).into());
        view.update(|window, _| {
            let row = |index: usize| find(window, &[], &index.into()).unwrap();
            assert_eq!(row(0).label(), Some(LONG));
            assert_eq!(row(0).checked(), None);
            assert_eq!(row(0).bounds().size.height, px(28.));
            assert_eq!(row(1).disabled(), Some(true));
            assert_eq!(row(2).checked(), Some(true));
            assert_eq!(row(3).checked(), Some(false));
            assert_eq!(row(4).label(), Some("Delete…"));
            assert_eq!(row(5).label(), Some("Remove"));
            assert_eq!(row(6).label(), Some("More"));
        });
        let width = view.debug_bounds("long-command").unwrap().size.width;
        assert!(width > px(0.) && width <= px(200.), "label width {width:?}");
        // Skip the disabled row, enter the submenu, activate its first command.
        view.simulate_keystrokes("home down down down down down enter enter");
        view.run_until_parked();
        assert_eq!(count.get(), 1);
    }
}
