//! Local chooser state is scoped to one strip and window. Portable
//! diagnostics determine both selection eligibility and the displayed reason.
use super::{INPUT, MixerChannel, MixerEdit, MixerPanel, Scope, palette, unit};
use crate::style::{BlueTypography, TextRole};
use gpui_kit::{
    base::{A11yDisabledExt, Popup, Select},
    component::{Icon, IconName},
    prelude::FluentBuilder,
    *,
};
use std::time::{Duration, Instant};

pub(in crate::workbench::mixer) struct OutputMenu {
    source: String,
    scope: Scope,
    focus: FocusHandle,
    rows: Vec<Row>,
    active: Option<usize>,
    search: String,
    last_key: Option<Instant>,
    scroll: ScrollHandle,
    _guards: [Subscription; 3],
}

struct Row {
    destination: Option<String>,
    name: String,
    issue: Option<String>,
    selected: bool,
}

impl Row {
    fn selectable(&self) -> bool {
        self.destination.is_some() && self.issue.is_none()
    }
}

impl MixerPanel {
    pub(in crate::workbench::mixer) fn output_control(
        &self,
        index: usize,
        channel: &MixerChannel,
        display: &str,
        window: &Window,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> Div {
        let menu = self
            .routing
            .menu
            .as_ref()
            .filter(|menu| menu.source == channel.id);
        let output = if channel.output.is_empty() {
            "(empty)"
        } else {
            &channel.output
        };
        let authored = channel.output.clone();
        let focus = self.routing.strips[&channel.id].output.clone();
        let select_scope = scope.clone();
        let select_source = channel.id.clone();
        let pointer_scope = scope.clone();
        let pointer_source = channel.id.clone();
        let view = cx.weak_entity();
        let trigger = Select::new("mixer-output-select")
            .focus_handle(&focus)
            .accessibility_label(format!("Output for {display}"))
            .accessibility_value(output.to_owned())
            .open(menu.is_some())
            .on_open_change(move |open, window, cx| {
                let _ = view.update(cx, |panel, cx| {
                    if open {
                        panel.open_output(&select_scope, &select_source, window, cx);
                    } else if let Some(menu) = &panel.routing.menu
                        && menu.source == select_source
                        && select_scope.current(panel, window, cx)
                    {
                        panel.close_output(None, window, cx);
                    }
                });
            })
            .child(
                div()
                    .id("mixer-output-trigger")
                    .debug_selector(move || format!("mixer-output-{index}"))
                    .flex()
                    .min_w_0()
                    .h(unit(18.))
                    .px(unit(2.))
                    .gap(unit(2.))
                    .items_center()
                    .justify_between()
                    .rounded(unit(3.))
                    .border_1()
                    .border_color(rgb(if focus.is_focused(window) || menu.is_some() {
                        palette::FOCUS
                    } else {
                        palette::SURFACE_EDGE
                    }))
                    .bg(rgb(INPUT))
                    .blue_text(TextRole::Subheadline)
                    .cursor_pointer()
                    .tooltip(move |window, cx| {
                        crate::style::hint(authored.clone()).build(window, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |panel, _, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            if panel
                                .routing
                                .menu
                                .as_ref()
                                .is_some_and(|menu| menu.source == pointer_source)
                            {
                                panel.close_output(None, window, cx);
                            } else {
                                panel.open_output(&pointer_scope, &pointer_source, window, cx);
                            }
                        }),
                    )
                    .child(div().min_w_0().truncate().child(output.to_owned()))
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(unit(12.))
                            .flex_none()
                            .text_color(rgb(palette::MUTED)),
                    ),
            );
        let popup = Popup::new("mixer-output-popup", trigger)
            .anchor(Anchor::BottomLeft)
            .offset(unit(4.).to_pixels(window.rem_size()))
            .flex_1()
            .min_w_0()
            .when_some(menu, |popup, menu| {
                popup.content(menu.view(&format!("Output for {display}"), cx))
            });
        div()
            .flex()
            .flex_none()
            .h(unit(24.))
            .items_center()
            .gap(unit(4.))
            .px(unit(4.))
            .border_t_1()
            .border_color(rgba(palette::DIVIDER))
            .child(
                div()
                    .w(unit(12.))
                    .flex_none()
                    .blue_text(TextRole::Callout)
                    .text_color(rgb(palette::MUTED))
                    .child("→"),
            )
            .child(popup)
            .when_some(
                channel.output_issue.map(crate::history::routing_message),
                |el, reason| {
                    el.child(
                        div()
                            .id("mixer-output-warning")
                            .debug_selector(move || format!("mixer-output-warning-{index}"))
                            .flex_none()
                            .aria_label(reason.clone())
                            .tooltip(move |window, cx| {
                                crate::style::hint(reason.clone()).build(window, cx)
                            })
                            .child(
                                Icon::new(IconName::TriangleAlert)
                                    .size(unit(10.))
                                    .text_color(rgb(palette::WARNING)),
                            ),
                    )
                },
            )
    }

    fn open_output(
        &mut self,
        scope: &Scope,
        source: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.routing_ready(scope, window, cx) {
            return;
        }
        let Some(channel) = self.state.as_ref().and_then(|state| {
            state
                .mixer
                .channels
                .iter()
                .find(|channel| channel.id == source)
        }) else {
            return;
        };
        let mut rows = Vec::new();
        if channel.output_target.is_none() {
            rows.push(Row {
                destination: None,
                name: if channel.output.is_empty() {
                    "(empty)".into()
                } else {
                    channel.output.clone()
                },
                issue: channel.output_issue.map(crate::history::routing_message),
                selected: true,
            });
        }
        rows.extend(channel.output_choices.iter().map(|choice| Row {
            destination: Some(choice.id.clone()),
            name: choice.name.clone(),
            issue: choice.issue.map(crate::history::routing_message),
            selected: Some(choice.id.as_str()) == channel.output_target.as_deref(),
        }));
        let active = rows
            .iter()
            .position(|row| row.selected && row.selectable())
            .or_else(|| rows.iter().position(Row::selectable));
        let scroll = ScrollHandle::new();
        if let Some(index) = active {
            scroll.scroll_to_item(index);
        }
        let focus = cx.focus_handle();
        let blur_focus = focus.clone();
        let blur = cx.on_blur(&focus, window, move |panel, _, cx| {
            if panel
                .routing
                .menu
                .as_ref()
                .is_some_and(|menu| menu.focus == blur_focus)
            {
                panel.routing.menu = None;
                cx.notify();
            }
        });
        let activation_focus = focus.clone();
        let activation = cx.observe_window_activation(window, move |panel, window, cx| {
            if !window.is_window_active()
                && panel
                    .routing
                    .menu
                    .as_ref()
                    .is_some_and(|menu| menu.focus == activation_focus)
            {
                panel.close_output(None, window, cx);
            }
        });
        let owner = window.window_handle();
        let view = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() == owner
                && event.keystroke.modifiers == Modifiers::default()
                && view
                    .update(cx, |panel, cx| {
                        panel.output_key(&event.keystroke.key, window, cx)
                    })
                    .unwrap_or(false)
            {
                cx.stop_propagation();
            }
        });
        self.routing.menu = Some(OutputMenu {
            source: source.to_owned(),
            scope: scope.clone(),
            focus: focus.clone(),
            rows,
            active,
            search: String::new(),
            last_key: None,
            scroll,
            _guards: [blur, activation, keys],
        });
        self.status = None;
        window.focus(&focus, cx);
        cx.notify();
    }

    fn output_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(menu) = self
            .routing
            .menu
            .as_mut()
            .filter(|menu| menu.focus.is_focused(window))
        else {
            return false;
        };
        let index = match key {
            "escape" => {
                self.close_output(None, window, cx);
                return true;
            }
            "space" if menu.is_searching() => menu.find_prefix(" "),
            "enter" | "space" => {
                let active = menu.active;
                self.close_output(active, window, cx);
                return true;
            }
            "down" => (menu.active.map_or(0, |index| index + 1)..menu.rows.len())
                .find(|&index| menu.rows[index].selectable()),
            "home" => (0..menu.rows.len()).find(|&index| menu.rows[index].selectable()),
            "up" => (0..menu.active.unwrap_or(menu.rows.len()))
                .rev()
                .find(|&index| menu.rows[index].selectable()),
            "end" => (0..menu.rows.len())
                .rev()
                .find(|&index| menu.rows[index].selectable()),
            key if key.chars().count() == 1 => menu.find_prefix(key),
            _ => return false,
        };
        if let Some(index) = index {
            menu.active = Some(index);
            menu.scroll.scroll_to_item(index);
            cx.notify();
        }
        true
    }

    fn close_output(&mut self, row: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.routing.menu.take() else {
            return;
        };
        cx.notify();
        if !menu.focus.is_focused(window) || !menu.scope.current(self, window, cx) {
            return;
        }
        window.focus(&self.routing.strips[&menu.source].output, cx);
        if let Some(row) = row
            .and_then(|index| menu.rows.get(index))
            .filter(|row| row.selectable())
            && let Some(destination) = &row.destination
        {
            self.request_routing(
                &menu.scope,
                MixerEdit::SetOutput {
                    target: menu.source,
                    destination: destination.clone(),
                },
                window,
                cx,
            );
        }
    }
}

impl OutputMenu {
    fn is_searching(&self) -> bool {
        self.last_key
            .is_some_and(|then| then.elapsed() < Duration::from_secs(1))
    }

    fn find_prefix(&mut self, key: &str) -> Option<usize> {
        if !self.is_searching() {
            self.search.clear();
        }
        self.last_key = Some(Instant::now());
        let key = key.to_lowercase();
        if self.search != key {
            self.search.push_str(&key);
        }
        let start = self
            .active
            .map_or(0, |index| index + usize::from(self.search == key));
        (0..self.rows.len())
            .map(|offset| (start + offset) % self.rows.len())
            .find(|&index| {
                let row = &self.rows[index];
                row.selectable() && row.name.to_lowercase().starts_with(&self.search)
            })
    }

    fn view(&self, label: &str, cx: &Context<MixerPanel>) -> Stateful<Div> {
        let focus = self.focus.clone();
        div()
            .id("mixer-output-menu")
            .debug_selector(|| "mixer-output-menu".into())
            .role(Role::ListBox)
            .key_context(crate::workbench::preview_focus::PANEL_POPUP)
            .aria_label(label.to_owned())
            .track_focus(&self.focus)
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .occlude()
            .on_mouse_down_out(cx.listener(move |panel, _, window, cx| {
                if focus.is_focused(window) {
                    panel.close_output(None, window, cx);
                    cx.stop_propagation();
                }
            }))
            .flex()
            .flex_col()
            .min_w(unit(86.))
            .max_w(unit(270.))
            .max_h(unit(260.))
            .p(unit(3.))
            .rounded(unit(4.))
            .border_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::POPOVER))
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::EMPHASIS))
            .children(self.rows.iter().enumerate().map(|(index, row)| {
                let active = self.active == Some(index);
                let can_select = row.selectable();
                let pointer_focus = self.focus.clone();
                let click_focus = self.focus.clone();
                let a11y_focus = self.focus.clone();
                div()
                    .id(("mixer-output-choice", index))
                    .debug_selector(move || format!("mixer-output-choice-{index}"))
                    .role(Role::ListBoxOption)
                    .aria_selected(row.selected)
                    .flex()
                    .flex_none()
                    .min_h(unit(25.))
                    .px(unit(7.))
                    .py(unit(2.))
                    .items_center()
                    .gap(unit(7.))
                    .justify_between()
                    .rounded(unit(4.))
                    .border_1()
                    .border_color(if active {
                        rgb(palette::FOCUS).into()
                    } else {
                        transparent_black()
                    })
                    .when(active, |el| {
                        el.aria_active_descendant().bg(rgba(palette::SELECTION))
                    })
                    .when(!can_select, |el| el.text_color(rgb(palette::MUTED)))
                    .when(can_select, |el| {
                        let view = cx.weak_entity();
                        el.cursor_pointer()
                            .on_mouse_move(cx.listener(move |panel, _, window, cx| {
                                if pointer_focus.is_focused(window)
                                    && let Some(menu) = &mut panel.routing.menu
                                    && menu.active != Some(index)
                                {
                                    menu.active = Some(index);
                                    cx.notify();
                                }
                            }))
                            .on_click(cx.listener(move |panel, _, window, cx| {
                                if click_focus.is_focused(window) {
                                    panel.close_output(Some(index), window, cx);
                                }
                            }))
                            .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                                if a11y_focus.is_focused(window) {
                                    let _ = view.update(cx, |panel, cx| {
                                        panel.close_output(Some(index), window, cx);
                                    });
                                }
                            })
                    })
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(row.name.clone())
                            .when_some(row.issue.clone(), |el, reason| {
                                el.child(div().blue_text(TextRole::Subheadline).child(reason))
                            }),
                    )
                    .when(row.selected, |el| {
                        el.child(
                            Icon::new(IconName::Check)
                                .size(unit(12.))
                                .flex_none()
                                .text_color(rgb(palette::PRIMARY)),
                        )
                    })
                    .a11y_disabled(!can_select)
            }))
    }
}
