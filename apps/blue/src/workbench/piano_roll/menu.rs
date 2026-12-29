//! Electron's editor menu has five rows without shortcut or icon columns.
//! The popup owns focus only while it is open. Scope and focus both have to
//! match before a deferred row click can reach the grid's command handler.
use super::{
    clipboard::{NoteCommand, NoteMenuScope},
    *,
};
use crate::style::{BlueTypography, TextRole};
use gpui_kit::prelude::FluentBuilder;
use std::time::{Duration, Instant};

const ITEMS: [(NoteCommand, &str); 5] = [
    (NoteCommand::Copy, "Copy"),
    (NoteCommand::Cut, "Cut"),
    (NoteCommand::Paste, "Paste"),
    (NoteCommand::Remove, "Remove"),
    (NoteCommand::SelectAll, "Select All"),
];
const WIDTH: f32 = 176.;
const GAP: f32 = 2.;

pub(super) struct NoteMenu {
    scope: NoteMenuScope,
    focus: FocusHandle,
    position: Point<Pixels>,
    highlight: Option<usize>,
    pointer_highlight: bool,
    search: String,
    typed_at: Option<Instant>,
    scroll: ScrollHandle,
    _guards: [Subscription; 3],
}

impl NoteMenu {
    fn searching(&self, now: Instant) -> bool {
        self.typed_at
            .is_some_and(|last| now.duration_since(last) < Duration::from_secs(1))
    }

    fn typeahead(&mut self, key: &str, now: Instant) -> Option<usize> {
        if !self.searching(now) {
            self.search.clear();
        }
        self.typed_at = Some(now);
        // Repeated initials cycle between Copy and Cut. A longer prefix
        // searches from the highlighted item, so typing "cu" finds Cut.
        if self.search != key && self.search.len() < "select all".len() {
            self.search.push_str(key);
        }
        let first = self
            .highlight
            .map_or(0, |i| i + usize::from(self.search.len() == 1));
        (first..first + ITEMS.len())
            .map(|i| i % ITEMS.len())
            .find(|&i| ITEMS[i].1.to_ascii_lowercase().starts_with(&self.search))
    }

    pub(super) fn geometry(&self) -> &EditGeometry {
        &self.scope.geometry
    }
}

impl PianoRollEditor {
    pub(super) fn open_note_menu(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(scope) = self.capture_note_menu(event.position, window, cx) else {
            return;
        };
        cx.stop_propagation();
        let viewport = scope.geometry.frame.viewport;
        let rem = scope.geometry.space.rem;
        let width = unit(WIDTH).to_pixels(rem);
        let gap = unit(GAP).to_pixels(rem);
        let x = if event.position.x + gap + width > viewport.width {
            event.position.x - gap - width
        } else {
            event.position.x + gap
        };
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let blur = cx.on_blur(&focus, window, |editor, _, cx| {
            if editor.menu.take().is_some() {
                cx.notify();
            }
        });
        let activation = cx.observe_window_activation(window, |editor, window, cx| {
            if !window.is_window_active() && editor.menu.take().is_some() {
                cx.notify();
            }
        });
        // Escape belongs to this menu before it can reach the transport.
        let owner = window.window_handle();
        let view = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() == owner
                && (event.keystroke.modifiers == Modifiers::default()
                    || event.keystroke.key == "tab")
                && view
                    .update(cx, |editor, cx| {
                        editor.menu_key(&event.keystroke.key, window, cx)
                    })
                    .unwrap_or(false)
            {
                cx.stop_propagation();
            }
        });
        self.menu = Some(NoteMenu {
            scope,
            position: point(x, event.position.y),
            highlight: None,
            pointer_highlight: false,
            search: String::new(),
            typed_at: None,
            scroll: ScrollHandle::new(),
            focus,
            _guards: [blur, activation, keys],
        });
        cx.notify();
    }

    fn menu_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(menu) = self
            .menu
            .as_mut()
            .filter(|menu| menu.focus.is_focused(window))
        else {
            return false;
        };
        let last = ITEMS.len() - 1;
        let now = Instant::now();
        let next = match key {
            "down" => menu.highlight.map_or(0, |i| (i + 1).min(last)),
            "up" => menu.highlight.map_or(last, |i| i.saturating_sub(1)),
            "home" | "pageup" => 0,
            "end" | "pagedown" => last,
            "tab" => return true,
            "escape" => {
                self.close_note_menu(None, window, cx);
                return true;
            }
            // While typing e.g. "Select All", Space is part of the search.
            "space" if menu.searching(now) => {
                let Some(index) = menu.typeahead(" ", now) else {
                    return true;
                };
                index
            }
            "enter" | "space" => {
                if let Some(index) = menu.highlight {
                    self.close_note_menu(Some(ITEMS[index].0), window, cx);
                }
                return true;
            }
            key if key.len() == 1 && key.as_bytes()[0].is_ascii_alphabetic() => {
                let Some(index) = menu.typeahead(&key.to_ascii_lowercase(), now) else {
                    return true;
                };
                index
            }
            _ => return false,
        };
        menu.pointer_highlight = false;
        menu.highlight = Some(next);
        // The separator after Paste occupies one child in the scrolling list.
        menu.scroll.scroll_to_item(next + usize::from(next >= 3));
        cx.notify();
        true
    }

    fn close_note_menu(
        &mut self,
        command: Option<NoteCommand>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.menu.take() else { return };
        cx.notify();
        if !menu.focus.is_focused(window) || !self.note_menu_is_current(&menu.scope, window, cx) {
            return;
        }
        window.focus(&self.focus, cx);
        if let Some(command) = command {
            self.execute_note_menu(command, &menu.scope, window, cx);
        }
    }

    pub(super) fn render_note_menu(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let menu = self.menu.as_ref()?;
        let rem = menu.geometry().space.rem;
        let viewport = menu.geometry().frame.viewport;
        let focus = menu.focus.clone();
        let mut list = div()
            .id("piano-note-menu")
            .debug_selector(|| "piano-note-menu".into())
            .role(Role::Menu)
            .aria_label("Piano roll notes")
            .track_focus(&menu.focus)
            .on_mouse_down_out(cx.listener(move |editor, _, window, cx| {
                if focus.is_focused(window) {
                    editor.close_note_menu(None, window, cx);
                    cx.stop_propagation();
                }
            }))
            .occlude()
            .w(unit(WIDTH).to_pixels(rem).min(viewport.width))
            .max_h((viewport.height * 0.8).min(unit(500.).to_pixels(rem)))
            .overflow_y_scroll()
            .track_scroll(&menu.scroll)
            .flex()
            .flex_col()
            .rounded(unit(8.))
            .border_1()
            .border_color(rgba(palette::MENU_BORDER))
            .bg(rgb(palette::POPOVER))
            .text_color(rgb(palette::EMPHASIS))
            .font_weight(FontWeight::NORMAL)
            .blue_text(TextRole::Body)
            .shadow(vec![
                BoxShadow::new(
                    px(0.),
                    unit(14.).to_pixels(rem),
                    rgba(palette::MENU_SHADOW).into(),
                )
                // GPUI takes sigma, half the 28 px CSS shadow blur radius.
                .blur_radius(unit(14.).to_pixels(rem)),
                BoxShadow::new(px(0.), px(0.), rgba(palette::MENU_OUTLINE).into())
                    .spread_radius(px(1.))
                    .inset(),
            ]);
        for (i, (command, label)) in ITEMS.into_iter().enumerate() {
            // Keep the outer border and the divider as one logical pixel hairlines.
            if i == 3 {
                list = list.child(
                    div()
                        .flex_none()
                        .h(px(1.))
                        .bg(rgba(palette::MENU_SEPARATOR)),
                );
            }
            let hover = menu.focus.clone();
            let leave = menu.focus.clone();
            let click = menu.focus.clone();
            list = list.child(
                div()
                    .id(("piano-note-menu-row", i))
                    .debug_selector(move || format!("piano-note-menu-{i}"))
                    .role(Role::MenuItem)
                    .aria_label(label)
                    .flex_none()
                    .flex()
                    .items_center()
                    .h(unit(32.))
                    .px(unit(12.))
                    .cursor_pointer()
                    .when(i == 0, |row| row.rounded_t(unit(7.)))
                    .when(i == ITEMS.len() - 1, |row| row.rounded_b(unit(7.)))
                    .when(menu.highlight == Some(i), |row| {
                        row.bg(rgba(palette::ACCENT))
                            .text_color(rgb(palette::BRIGHT))
                            .shadow(vec![
                                BoxShadow::new(px(0.), px(0.), rgb(palette::FOCUS).into())
                                    .spread_radius(unit(2.).to_pixels(rem))
                                    .inset(),
                            ])
                    })
                    .on_mouse_move(cx.listener(move |editor, _, window, cx| {
                        if hover.is_focused(window)
                            && let Some(menu) = &mut editor.menu
                            && (!menu.pointer_highlight || menu.highlight != Some(i))
                        {
                            menu.pointer_highlight = true;
                            menu.highlight = Some(i);
                            cx.notify();
                        }
                    }))
                    .on_hover(cx.listener(move |editor, hovered, window, cx| {
                        if !hovered
                            && leave.is_focused(window)
                            && let Some(menu) = &mut editor.menu
                            && menu.pointer_highlight
                            && menu.highlight == Some(i)
                        {
                            menu.highlight = None;
                            menu.pointer_highlight = false;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |editor, _, window, cx| {
                        if click.is_focused(window) {
                            editor.close_note_menu(Some(command), window, cx);
                            cx.stop_propagation();
                        }
                    }))
                    .child(label),
            );
        }
        Some(
            deferred(
                anchored().position(Point::default()).child(
                    div()
                        .w(viewport.width)
                        .h(viewport.height)
                        .occlude()
                        .on_scroll(|_, _, cx| cx.stop_propagation())
                        .child(
                            anchored()
                                .position(menu.position)
                                .snap_to_window()
                                .child(list),
                        ),
                ),
            )
            .with_priority(gpui_kit::base::POPUP_PRIORITY),
        )
    }
}
