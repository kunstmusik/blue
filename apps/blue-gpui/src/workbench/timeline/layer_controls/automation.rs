//! The Score window owns each popup until its row, revision or host changes.
mod catalog;
#[cfg(test)]
mod tests;
use super::*;
use crate::style::{BlueTypography, TextRole};
use blue_data::project::{AutomationEdit, AutomationLayer, AutomationPatch};
pub(in crate::workbench::timeline) use catalog::Catalog;
use catalog::{Entry, Group, Line, Membership, Target};
use gpui_kit::component::{
    Icon, IconName,
    button::ButtonCustomVariant,
    menu::{PopupMenu, PopupMenuItem},
    popover::Popover,
};

pub(in crate::workbench) struct AutomationRequest {
    pub(in crate::workbench) patch: AutomationPatch,
    pub(in crate::workbench) host: AnyWindowHandle,
    pub(in crate::workbench) moving: bool,
}
impl EventEmitter<AutomationRequest> for Timeline {}

#[derive(Default)]
pub(in crate::workbench::timeline) struct AutomationUi {
    catalog: Catalog,
    epoch: u64,
    open: Option<Open>,
}

struct Open {
    scope: LayerScope,
    host: AnyWindowHandle,
    placement: PickerPlacement,
    generation: u64,
    popup: Popup,
    _activation: Subscription,
}

enum Popup {
    Targets {
        view: Entity<PopupMenu>,
        _dismiss: Subscription,
    },
    Color {
        view: Entity<ColorPicker>,
        _subscriptions: Vec<Subscription>,
    },
}

impl AutomationUi {
    pub(in crate::workbench::timeline) fn replace_catalog(&mut self, catalog: Catalog) {
        self.catalog = catalog;
    }
}

impl Timeline {
    pub(in crate::workbench::timeline) fn automation_quiet_for_follow(&self) -> bool {
        self.automation.open.is_none()
    }

    pub(in crate::workbench) fn automation_host_changed(
        &mut self,
        host: Option<AnyWindowHandle>,
        cx: &mut Context<Self>,
    ) {
        self.curve_host_changed(host, cx);
        self.structure_host_changed(host, cx);
        if self
            .automation
            .open
            .as_ref()
            .is_some_and(|open| Some(open.host) != host)
        {
            self.cancel_automation(cx);
        }
    }

    pub(in crate::workbench::timeline) fn cancel_automation(&mut self, cx: &mut Context<Self>) {
        if self.automation.open.take().is_some() {
            cx.notify();
        }
    }

    pub(in crate::workbench::timeline) fn invalidate_automation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .automation
            .open
            .as_ref()
            .is_some_and(|open| !self.automation_current(open, window, cx))
        {
            self.cancel_automation(cx);
        }
    }

    fn automation_current(&self, open: &Open, window: &Window, cx: &App) -> bool {
        open.host == window.window_handle()
            && open.placement == self.picker_placement(window)
            && open.generation == self.structure_generation
            && self.layer_in_scope(&open.scope, cx).is_some()
    }

    fn automation_row(&self, layer: &TimelineLayer) -> Option<&AutomationLayer> {
        self.automation.catalog.rows.get(&layer.key.to_opaque_id())
    }

    fn host_is_current(&self, window: &Window, cx: &App) -> bool {
        self.owner
            .upgrade()
            .and_then(|owner| owner.read(cx).timeline_host(cx))
            == Some(window.window_handle())
    }

    fn emit_automation(
        &self,
        scope: &LayerScope,
        edit: AutomationEdit,
        moving: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.host_is_current(window, cx) || self.layer_in_scope(scope, cx).is_none() {
            return;
        }
        cx.emit(AutomationRequest {
            patch: AutomationPatch {
                document: scope.document.clone(),
                revision: scope.revision,
                layer: scope.target.to_opaque_id(),
                op: edit,
            },
            host: window.window_handle(),
            moving,
        });
    }

    fn choose_automation(
        &mut self,
        epoch: u64,
        edit: AutomationEdit,
        moving: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = &self.automation.open else {
            return;
        };
        if self.automation.epoch != epoch || !self.automation_current(open, window, cx) {
            return;
        }
        let scope = open.scope.clone();
        self.close_automation(epoch, window, cx);
        self.emit_automation(&scope, edit, moving, window, cx);
    }

    fn close_automation(&mut self, epoch: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.automation.epoch != epoch
            || self
                .automation
                .open
                .as_ref()
                .is_none_or(|open| open.host != window.window_handle())
        {
            return;
        }
        self.cancel_automation(cx);
    }

    fn open_automation(
        &mut self,
        scope: &LayerScope,
        color: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.host_is_current(window, cx) || !self.prepare_layer_input(window, cx) {
            return;
        }
        let Some(row) = self
            .layer_in_scope(scope, cx)
            .and_then(|layer| self.automation_row(layer))
        else {
            return;
        };
        let epoch = self.automation.epoch + 1;
        let popup = if color {
            let Line::Resolved(parameter) =
                self.automation.catalog.line(row, row.selected as usize)
            else {
                return;
            };
            let Some(color) = display_line_color(parameter) else {
                return;
            };
            let (owner, id) = (parameter.owner.clone(), parameter.id.clone());
            let input =
                cx.new(|cx| InputState::new(window, cx).default_value(format!("#{color:06x}")));
            let picker = cx.new(|cx| ColorPicker::new(input.clone(), window, cx));
            let apply = move |timeline: &mut Timeline,
                              color: u32,
                              window: &mut Window,
                              cx: &mut Context<Timeline>| {
                timeline.choose_automation(
                    epoch,
                    AutomationEdit::Color {
                        owner: owner.clone(),
                        id: id.clone(),
                        color: color as i32,
                    },
                    false,
                    window,
                    cx,
                );
            };
            let preset = apply.clone();
            let chosen = crate::workbench::listeners::listen(
                cx,
                &picker,
                window,
                move |timeline, _, event: &ColorChosen, window, cx| {
                    preset(timeline, event.0, window, cx);
                },
            );
            let enter = crate::workbench::listeners::listen(
                cx,
                &input,
                window,
                move |timeline, input, event, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. })
                        && let Some(color) = parse_hex(input.read(cx).value().as_ref())
                    {
                        apply(timeline, color, window, cx);
                    }
                },
            );
            let timeline = cx.weak_entity();
            let host = window.window_handle();
            let escape = cx.intercept_keystrokes(move |event, window, cx| {
                if window.window_handle() == host
                    && event.keystroke.key == "escape"
                    && !event.keystroke.modifiers.shift
                {
                    let _ = timeline.update(cx, |timeline, cx| {
                        if timeline.automation.epoch == epoch && timeline.automation.open.is_some()
                        {
                            timeline.close_automation(epoch, window, cx);
                            cx.stop_propagation();
                        }
                    });
                }
            });
            Popup::Color {
                view: picker,
                _subscriptions: vec![chosen, enter, escape],
            }
        } else {
            let root = self.automation.catalog.menu(row);
            let view = cx.weak_entity();
            let menu = PopupMenu::build(window, cx, |menu, window, cx| {
                render_menu(
                    menu.accessibility_label("Automation targets"),
                    root,
                    true,
                    &view,
                    epoch,
                    window,
                    cx,
                )
            });
            let dismiss = crate::workbench::listeners::listen(
                cx,
                &menu,
                window,
                move |timeline, _, _: &DismissEvent, window, cx| {
                    timeline.close_automation(epoch, window, cx);
                },
            );
            window.focus(&menu.focus_handle(cx), cx);
            Popup::Targets {
                view: menu,
                _dismiss: dismiss,
            }
        };
        let activation = cx.observe_window_activation(window, move |timeline, window, cx| {
            if !window.is_window_active() {
                timeline.close_automation(epoch, window, cx);
            }
        });
        self.automation.epoch = epoch;
        self.automation.open = Some(Open {
            scope: scope.clone(),
            host: window.window_handle(),
            placement: self.picker_placement(window),
            generation: self.structure_generation,
            popup,
            _activation: activation,
        });
        cx.notify();
    }

    fn automation_popover(
        &self,
        position: LayerPosition,
        layer: &TimelineLayer,
        scope: Option<&LayerScope>,
        trigger: Button,
        color: bool,
        cx: &Context<Self>,
    ) -> Popover {
        let open = self.automation.open.as_ref().filter(|open| {
            open.scope.target == layer.key && color == matches!(open.popup, Popup::Color { .. })
        });
        let epoch = open.map(|_| self.automation.epoch);
        let timeline = cx.weak_entity();
        let scope = scope.cloned();
        let id = if color {
            "automation-color-popover"
        } else {
            "automation-menu-popover"
        };
        Popover::new(position.selector(id))
            .anchor(if color {
                Anchor::TopLeft
            } else {
                Anchor::TopCenter
            })
            .appearance(false)
            .overlay_closable(color)
            .p_0()
            .trigger(trigger)
            .open(open.is_some())
            .on_open_change(move |open, window, cx| {
                let _ = timeline.update(cx, |timeline, cx| {
                    if *open && let Some(scope) = &scope {
                        timeline.open_automation(scope, color, window, cx);
                    } else if !*open && let Some(epoch) = epoch {
                        timeline.close_automation(epoch, window, cx);
                    }
                });
            })
            .when_some(open, |popover, open| match &open.popup {
                Popup::Targets { view: menu, .. } => {
                    let menu = menu.clone();
                    popover
                        .track_focus(&menu.focus_handle(cx))
                        .content(move |_, _, _| {
                            div()
                                .debug_selector(|| "timeline-automation-popup".into())
                                .child(menu.clone())
                        })
                }
                Popup::Color { view: picker, .. } => {
                    let picker = picker.clone();
                    popover.content(move |_, _, _| picker.clone())
                }
            })
    }

    pub(super) fn automation_button(
        &self,
        position: LayerPosition,
        layer: &TimelineLayer,
        scope: Option<&LayerScope>,
        compact: bool,
        cx: &Context<Self>,
    ) -> Option<Div> {
        self.automation_row(layer)?;
        let width = if compact { 16. } else { 20. };
        let trigger = header::header_button("automation", width - 2.)
            .h(unit(14.))
            .disabled(scope.is_none())
            .accessibility_label("Automation targets")
            .tooltip("Automation targets")
            .child(
                div()
                    .blue_text(TextRole::Callout)
                    .font_weight(FontWeight::NORMAL)
                    .text_color(rgb(palette::LAYER_DETAIL))
                    .child(crate::style::measured("A")),
            );
        Some(
            div()
                .debug_selector(move || position.selector("automation"))
                .flex_none()
                .w(unit(width))
                .h(unit(16.))
                .rounded(unit(3.))
                .border_1()
                .border_color(rgb(palette::BORDER).opacity(0.3))
                .child(self.automation_popover(position, layer, scope, trigger, false, cx)),
        )
    }

    pub(super) fn automation_line(
        &self,
        position: LayerPosition,
        layer: &TimelineLayer,
        scope: Option<&LayerScope>,
        cx: &Context<Self>,
    ) -> Option<Stateful<Div>> {
        let row = self
            .automation_row(layer)
            .filter(|row| !row.ids.is_empty())?;
        let (text, tooltip, color) = match self.automation.catalog.line(row, row.selected as usize)
        {
            Line::Resolved(p) => (p.label.clone(), line_path(p), display_line_color(p)),
            Line::Missing(id) => (
                format!("{id} (missing)"),
                "The assigned parameter is missing".into(),
                None,
            ),
            Line::Unavailable(label) => (
                format!("{label} (unavailable)"),
                "The assigned parameter is unavailable on this row".into(),
                None,
            ),
            Line::Unselected => (
                "No line selected".into(),
                "Choose the previous or next available line".into(),
                None,
            ),
        };
        let swatch = color.map(|color| {
            let trigger = header::header_button("automation-color", 14.)
                .h(unit(14.))
                .bg(rgb(color))
                .custom(
                    ButtonCustomVariant::new(cx)
                        .hover(rgb(color).into())
                        .active(rgb(color).into()),
                )
                .disabled(scope.is_none())
                .accessibility_label("Automation line color")
                .tooltip(format!("Automation line color · #{color:06x}"));
            div()
                .debug_selector(move || position.selector("automation-color"))
                .size(unit(14.))
                .flex_none()
                .child(self.automation_popover(position, layer, scope, trigger, true, cx))
        });
        let arrows = [false, true].map(|next| {
            let (name, icon, id) = if next {
                (
                    "Next automation line",
                    IconName::ChevronRight,
                    "automation-next",
                )
            } else {
                (
                    "Previous automation line",
                    IconName::ChevronLeft,
                    "automation-previous",
                )
            };
            let action = scope.cloned().zip(self.automation.catalog.cycle(row, next));
            div()
                .debug_selector(move || position.selector(id))
                .flex_none()
                .rounded(unit(3.))
                .border_1()
                .border_color(rgb(palette::BORDER).opacity(0.3))
                .child(
                    header::header_button(id, 12.)
                        .h(unit(12.))
                        .disabled(action.is_none())
                        .accessibility_label(name)
                        .tooltip(name)
                        .child(
                            Icon::new(icon)
                                .size(unit(10.))
                                .text_color(rgb(palette::LAYER_DETAIL)),
                        )
                        .on_click(cx.listener(move |timeline, _, window, cx| {
                            cx.stop_propagation();
                            if let Some((scope, edit)) = &action
                                && timeline.prepare_layer_input(window, cx)
                            {
                                timeline.emit_automation(scope, edit.clone(), false, window, cx);
                            }
                        })),
                )
        });
        Some(
            div()
                .id("automation-line")
                .debug_selector(move || position.selector("automation-line"))
                .flex()
                .items_center()
                .gap(unit(4.))
                .pl(unit(6.))
                .pr(unit(4.))
                .pt(unit(1.))
                .children(swatch)
                .child(
                    div()
                        .id("line-label")
                        .flex_1()
                        .min_w_0()
                        .blue_text(TextRole::Callout)
                        .text_color(rgb(palette::LAYER_DETAIL))
                        .line_height(unit(15.))
                        .truncate()
                        .child(text)
                        .tooltip(move |window, cx| {
                            crate::style::hint(tooltip.clone()).build(window, cx)
                        }),
                )
                .children(arrows),
        )
    }
}

// The portable category matches Electron. Only translate its display label.
fn mixer_category_label(kind: &str) -> &str {
    match kind {
        "Sub-Channels" => "Subchannels",
        _ => kind,
    }
}

fn line_path(parameter: &blue_data::project::AutomationParameter) -> String {
    let mut path = parameter.path.clone();
    if parameter.kind == "mixer" && matches!(path.len(), 3 | 5) {
        path[1] = mixer_category_label(&path[1]).to_owned();
    }
    if parameter.kind == "arrangement" {
        path.pop();
        path.push(parameter.owner_label.clone());
    }
    if let Some(index) = parameter.mixer_entry_index
        && let Some(label) = path.last_mut()
    {
        *label = format!("{label} ({})", index + 1);
    }
    if let Some(section) = &parameter.semantic_group {
        path.push(section.clone());
    }
    path.push(parameter.label.clone());
    path.join(" / ")
}

fn display_line_color(parameter: &blue_data::project::AutomationParameter) -> Option<u32> {
    parameter.color.map(|color| color as u32 & 0xffffff)
}

fn render_menu(
    menu: PopupMenu,
    group: Group,
    headings: bool,
    view: &WeakEntity<Timeline>,
    epoch: u64,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    menu_entries(
        menu.min_w(unit(176.).to_pixels(window.rem_size()))
            .max_h(
                (window.viewport_size().height * 0.8).min(unit(500.).to_pixels(window.rem_size())),
            )
            .scrollable(true),
        group,
        headings,
        view,
        epoch,
        window,
        cx,
    )
}

fn menu_entries(
    mut menu: PopupMenu,
    group: Group,
    headings: bool,
    view: &WeakEntity<Timeline>,
    epoch: u64,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    for entry in group.entries {
        menu = match entry {
            Entry::Group(group) if headings => menu_entries(
                menu.label(group.label.clone()),
                group,
                false,
                view,
                epoch,
                window,
                cx,
            ),
            Entry::Group(group) => {
                let label = group.label.clone();
                let submenu = PopupMenu::build(window, cx, |menu, window, cx| {
                    render_menu(menu, group, false, view, epoch, window, cx)
                });
                menu.item(PopupMenuItem::submenu(label, submenu))
            }
            Entry::Detail(label) => menu.label(label),
            Entry::Divider => menu.separator(),
            Entry::Target(target) => menu.item(target_item(target, view.clone(), epoch)),
        };
    }
    menu
}

fn target_item(target: Target, view: WeakEntity<Timeline>, epoch: u64) -> PopupMenuItem {
    let Target {
        label,
        kind,
        location,
        next_note,
        edit,
    } = target;
    let moving = matches!(kind, Membership::Elsewhere(_));
    let accessible_label = match &kind {
        Membership::Here => format!("{label}, assigned to this row"),
        Membership::Elsewhere(row) => format!("{label}, assigned to {row}"),
        Membership::Available => label.clone(),
    };
    let selector = format!("timeline-automation-item-{label}");
    let has_marker = !matches!(edit, AutomationEdit::Clear | AutomationEdit::Cleanup);
    PopupMenuItem::element(move |_, _| {
        let selector = selector.clone();
        div()
            .debug_selector(move || selector.clone())
            .flex()
            .flex_1()
            .items_center()
            .gap(unit(10.))
            .when(has_marker, |el| {
                let color = match kind {
                    Membership::Here => rgb(crate::style::palette::AUTOMATION_LOCAL).into(),
                    Membership::Elsewhere(_) => {
                        rgb(crate::style::palette::AUTOMATION_ELSEWHERE).into()
                    }
                    Membership::Available => transparent_black(),
                };
                el.child(div().size(unit(8.)).flex_none().rounded_full().bg(color))
            })
            .child(div().flex_1().min_w_0().truncate().child(label.clone()))
            .when(next_note, |el| {
                el.child(
                    div()
                        .blue_text(TextRole::Subheadline)
                        .text_color(rgb(palette::WARNING))
                        .child("next note"),
                )
            })
            .children(location.as_ref().map(|text| {
                div()
                    .blue_text(TextRole::Subheadline)
                    .text_color(rgb(palette::MUTED))
                    .child(text.clone())
            }))
            .when_some(
                match &kind {
                    Membership::Elsewhere(label) => Some(label),
                    _ => None,
                },
                |el, name| {
                    el.child(
                        div()
                            .blue_text(TextRole::Subheadline)
                            .text_color(rgb(palette::MUTED))
                            .child(format!("({name})")),
                    )
                },
            )
    })
    .accessibility_label(accessible_label)
    .on_click(move |_, window, cx| {
        let _ = view.update(cx, |timeline, cx| {
            timeline.choose_automation(epoch, edit.clone(), moving, window, cx)
        });
    })
}
