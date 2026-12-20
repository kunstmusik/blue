//! Routing controls own only focus and the chooser. Each action carries the
//! document revision and presentation that supplied its stable channel keys.
use super::{MixerPanel, Workbench, drafts::Field, inserts::Scope};
use crate::style::{palette, unit};
use crate::workbench::{PanelId, PreparedField};
use blue_data::project::{MixerChannel, MixerChannelKind, MixerEdit};
use gpui_kit::{
    component::{
        Icon, IconName,
        button::Button,
        input::Textarea,
        menu::{ContextMenuExt, PopupMenuItem},
        tooltip::Tooltip,
    },
    prelude::FluentBuilder,
    *,
};
use std::collections::HashMap;

mod output;
use output::OutputMenu;

const INPUT: u32 = 0x0a0f1a;
const ADD: &str = "Add Subchannel";

pub(super) struct Routing {
    pub(super) strips: HashMap<String, StripFocus>,
    pub(super) menu: Option<OutputMenu>,
    add_focus: FocusHandle,
}

pub(super) struct StripFocus {
    pub(super) name: FocusHandle,
    output: FocusHandle,
}

impl StripFocus {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            name: cx.focus_handle().tab_stop(true),
            output: cx.focus_handle().tab_stop(true),
        }
    }
}

impl Routing {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            strips: HashMap::new(),
            menu: None,
            add_focus: cx.focus_handle().tab_stop(true),
        }
    }
}

pub(in crate::workbench) struct RoutingRequest {
    scope: Scope,
    edit: MixerEdit,
}
impl EventEmitter<RoutingRequest> for MixerPanel {}

impl MixerPanel {
    pub(super) fn add_subchannel_button(
        &self,
        scope: &Scope,
        rem: Pixels,
        cx: &Context<Self>,
    ) -> Div {
        let scope = scope.clone();
        div()
            .debug_selector(|| "mixer-add-subchannel".into())
            .flex_none()
            .child(
                Button::new("mixer-add-subchannel")
                    .track_focus(&self.routing.add_focus)
                    .compact()
                    .outline()
                    .h(unit(25.))
                    .px(unit(10.))
                    .rounded(unit(8.).to_pixels(rem))
                    .border_color(rgb(palette::BORDER))
                    .bg(rgb(palette::SURFACE_EDGE))
                    .text_color(rgb(palette::BRIGHT))
                    .accessibility_label(ADD)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(unit(8.))
                            .text_size(unit(12.))
                            .child(Icon::new(IconName::Plus).size(unit(14.)))
                            .child(ADD),
                    )
                    .on_click(cx.listener(move |panel, _, window, cx| {
                        panel.request_routing(&scope, MixerEdit::AddSubchannel {}, window, cx);
                    })),
            )
    }

    pub(super) fn strip_name(
        &self,
        index: usize,
        channel: &MixerChannel,
        display: &str,
        is_fallback: bool,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let target = &channel.id;
        let base = div()
            .id("mixer-strip-name")
            .debug_selector(move || format!("mixer-strip-name-{index}"))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(unit(25.))
            .px(unit(2.))
            .bg(rgb(palette::SURFACE))
            .border_b_1()
            .border_color(rgba(palette::DIVIDER))
            .text_size(unit(13.))
            .font_weight(FontWeight::BOLD)
            .when(is_fallback, |name| name.italic());
        if let Some(draft) = &self.draft
            && let Some(input) = draft.input.as_textarea()
            && matches!(&draft.kind, Field::SubchannelRename { target: id, .. } if id == target)
        {
            return base.child(
                div()
                    .debug_selector(move || format!("mixer-subchannel-name-input-{index}"))
                    .w_full()
                    .h(unit(22.))
                    .rounded(unit(2.))
                    .border_1()
                    .border_color(rgb(palette::FOCUS))
                    .bg(rgb(INPUT))
                    .child(
                        Textarea::new(input)
                            .px_0()
                            .py_0()
                            .line_height(unit(20.))
                            .appearance(false)
                            .h(unit(20.))
                            .text_size(unit(13.))
                            .font_weight(FontWeight::BOLD)
                            .text_center()
                            .aria_label("Subchannel name"),
                    ),
            );
        }
        let base = base.child(div().truncate().child(display.to_owned()));
        if channel.kind != MixerChannelKind::Submix {
            return base;
        }
        let focus = &self.routing.strips[target].name;
        let pointer_focus = focus.clone();
        let scope_pointer = scope.clone();
        let scope_key = scope.clone();
        let scope_a11y = scope.clone();
        let pointer_target = target.clone();
        let key_target = target.clone();
        let a11y_target = target.clone();
        base.track_focus(focus)
            .role(Role::Button)
            .aria_label(format!("Rename {display}"))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(palette::SELECTED_TAB)))
            .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
            .tooltip(|window, cx| Tooltip::new("Double-click to rename").build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |panel, event: &MouseDownEvent, window, cx| {
                    if !panel.routing_ready(&scope_pointer, window, cx) {
                        window.prevent_default();
                        return;
                    }
                    window.focus(&pointer_focus, cx);
                    if event.click_count == 2 {
                        panel.rename_subchannel(&scope_pointer, &pointer_target, window, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                }),
            )
            .on_key_down(cx.listener(move |panel, event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers != Modifiers::default() {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "f2" | "enter" | "space" => {
                        panel.rename_subchannel(&scope_key, &key_target, window, cx)
                    }
                    "delete" => panel.remove_subchannel(&scope_key, &key_target, window, cx),
                    _ => return,
                }
                window.prevent_default();
                cx.stop_propagation();
            }))
            .on_a11y_action(AccessibleAction::Click, {
                let view = cx.weak_entity();
                move |_, window, cx| {
                    let _ = view.update(cx, |panel, cx| {
                        panel.rename_subchannel(&scope_a11y, &a11y_target, window, cx);
                    });
                }
            })
    }

    pub(super) fn subchannel_context_menu(
        strip: Stateful<Div>,
        channel: &MixerChannel,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> AnyElement {
        let target = channel.id.clone();
        let scope = scope.clone();
        let view = cx.weak_entity();
        strip
            .context_menu(move |menu, window, cx| {
                let Some(panel) = view.upgrade() else {
                    return menu;
                };
                let panel = panel.read(cx);
                if !scope.current(panel, window, cx)
                    || panel.draft.is_some()
                    || panel.project.read(cx).prompt_active()
                {
                    return menu;
                }
                let focus = panel.routing.strips[&target].name.clone();
                let view = view.clone();
                let target = target.clone();
                let scope = scope.clone();
                menu.action_context(focus)
                    .min_w(unit(176.).to_pixels(window.rem_size()))
                    .item(
                        PopupMenuItem::element(|_, _| {
                            div()
                                .debug_selector(|| "mixer-remove-subchannel".into())
                                .child("Remove SubChannel")
                        })
                        .accessibility_label("Remove SubChannel")
                        .on_click(move |_, window, cx| {
                            let _ = view.update(cx, |panel, cx| {
                                panel.remove_subchannel(&scope, &target, window, cx);
                            });
                        }),
                    )
            })
            .into_any_element()
    }

    fn routing_ready(&mut self, scope: &Scope, window: &Window, cx: &mut Context<Self>) -> bool {
        if !scope.current(self, window, cx) || self.project.read(cx).prompt_active() {
            return false;
        }
        if self.draft.is_some() {
            self.status =
                Some("Finish the pending Mixer edit or press Escape in its field first.".into());
            cx.notify();
            return false;
        }
        true
    }

    fn request_routing(
        &mut self,
        scope: &Scope,
        edit: MixerEdit,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.routing_ready(scope, window, cx) {
            self.status = None;
            cx.emit(RoutingRequest {
                scope: scope.clone(),
                edit,
            });
            cx.notify();
        }
    }

    fn subchannel(&self, target: &str) -> Option<&MixerChannel> {
        self.state
            .as_ref()?
            .mixer
            .channels
            .iter()
            .find(|channel| channel.kind == MixerChannelKind::Submix && channel.id == target)
    }

    fn rename_subchannel(
        &mut self,
        scope: &Scope,
        target: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(channel) = self.subchannel(target) else {
            return;
        };
        let original = channel.name.clone();
        self.start_draft(
            scope,
            Field::SubchannelRename {
                target: target.to_owned(),
                original: original.clone(),
            },
            original,
            window,
            cx,
        );
    }

    fn remove_subchannel(
        &mut self,
        scope: &Scope,
        target: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.routing_ready(scope, window, cx) {
            return;
        }
        let Some(channel) = self.subchannel(target) else {
            return;
        };
        let message = format!(
            "Remove \"{}\" and its inserts? Incoming routes will go to Master.",
            channel.name,
        );
        let target = target.to_owned();
        self.confirm_removal(
            scope,
            "Remove subchannel?",
            &message,
            window,
            cx,
            move |panel, scope, window, cx| {
                panel.request_routing(scope, MixerEdit::RemoveSubchannel { target }, window, cx);
            },
        );
    }

    fn adjacent_subchannel(&self, target: &str) -> Option<String> {
        let mut previous = None;
        let mut found = false;
        for channel in &self.state.as_ref()?.mixer.channels {
            if channel.kind != MixerChannelKind::Submix {
                continue;
            }
            if found {
                return Some(channel.id.clone());
            }
            if channel.id == target {
                found = true;
            } else {
                previous = Some(channel.id.clone());
            }
        }
        previous.filter(|_| found)
    }
}

impl Workbench {
    pub(in crate::workbench) fn publish_mixer_routing(
        &mut self,
        id: PanelId,
        view: &Entity<MixerPanel>,
        request: &RoutingRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.active_panel(id, cx)
            || self.in_panel_window(id, window, cx, |window, cx| {
                request.scope.matches_host(view.read(cx), window, cx)
            }) != Some(true)
            || !self.ready_for_arrangement(window, cx)
            || !self.prepare_mixer_control(window, cx)
            || !self.active_panel(id, cx)
            || !request
                .scope
                .live(view.read(cx), self.panel_window(id, cx), cx)
        {
            return;
        }
        let removal_focus = match &request.edit {
            MixerEdit::RemoveSubchannel { target } => {
                Some(view.read(cx).adjacent_subchannel(target))
            }
            _ => None,
        };
        if self.run_prepared_project_command(
            request.scope.operation(request.edit.clone()).into(),
            Some(PreparedField::MixerControl),
            window,
            cx,
        ) && let Some(neighbor) = removal_focus
        {
            self.in_panel_window(id, window, cx, |window, cx| {
                view.update(cx, |panel, cx| {
                    panel.refresh(cx);
                    let focus = neighbor
                        .and_then(|id| panel.routing.strips.get(&id))
                        .map(|strip| &strip.name)
                        .unwrap_or(&panel.routing.add_focus);
                    window.focus(focus, cx);
                });
            });
        }
    }
}
