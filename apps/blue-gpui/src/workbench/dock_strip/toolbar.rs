//! Keep fixed panel controls outside the scroll viewport, in the same order
//! and using the same actions as the rest of the workbench.
use super::super::registry::PanelKey;
use gpui_kit::{
    base::Selectable,
    component::{
        ActiveTheme, IconName, Sizable,
        button::{Button, ButtonVariants},
        dock::*,
        menu::DropdownMenu,
        tab::TabBar,
    },
    prelude::FluentBuilder,
    *,
};

pub(super) fn decorate(
    mut bar: TabBar,
    group: &TabGroupContext,
    panel: &PanelHandle,
    area: &WeakEntity<DockArea>,
    window: &mut Window,
    cx: &mut App,
) -> TabBar {
    let toggle = |edge| toggle_button(group, area, edge, cx);
    if let Some(button) = toggle(DockPlacement::Left).or_else(|| toggle(DockPlacement::Bottom)) {
        bar = bar.prefix(controls(cx).border_r_1().child(button));
    }
    let right = toggle(DockPlacement::Right);
    let zoomed = group.is_zoomed();
    let show_zoom = zoomed
        || panel.zoomable(cx)
            && panel
                .zoom_control(cx)
                .is_some_and(|control| control.toolbar_visible());
    let show_menu = panel.panel_name(cx) != PanelKey::Source.name();
    let closable = group.is_closable();
    let panel = panel.panel();
    let grip = panel.title_suffix(window, cx);
    let group = group.clone();
    bar.suffix(
        controls(cx)
            .debug_selector(|| "dock-tab-bar-suffix".into())
            .border_l_1()
            .gap_1()
            .children(grip)
            .when(show_zoom, |row| {
                let (icon, label) = if zoomed {
                    (IconName::Minimize, "Restore panel group")
                } else {
                    (IconName::Maximize, "Maximize panel group")
                };
                row.child(
                    Button::new("group-zoom")
                        .icon(icon)
                        .xsmall()
                        .ghost()
                        .tab_stop(false)
                        .selected(zoomed)
                        .accessibility_label(label)
                        .tooltip_with_action(label, &ToggleZoom, None)
                        .debug_selector(|| "dock-tab-bar-zoom-control".into())
                        .on_click(move |_, window, cx| group.toggle_zoom(window, cx)),
                )
            })
            .when(show_menu, |row| {
                row.child(
                    Button::new("group-menu")
                        .icon(IconName::Ellipsis)
                        .xsmall()
                        .ghost()
                        .tab_stop(false)
                        .accessibility_label("Panel menu")
                        .debug_selector(|| "dock-tab-bar-menu-button".into())
                        .dropdown_menu(move |menu, window, cx| {
                            panel
                                .dropdown_menu(menu, window, cx)
                                .when(closable, |menu| {
                                    menu.separator().menu("Close", Box::new(ClosePanel))
                                })
                        })
                        .anchor(Anchor::TopRight),
                )
            })
            .children(right),
    )
}

fn controls(cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .self_stretch()
        .px_2()
        .bg(cx.theme().tokens.tab_bar)
        .border_b_1()
        .border_color(cx.theme().border)
}

// Only the outermost group on each side of the top row owns its edge button.
fn toggle_button(
    group: &TabGroupContext,
    area: &WeakEntity<DockArea>,
    edge: DockPlacement,
    cx: &App,
) -> Option<Button> {
    use DockPlacement::*;
    let host = area.upgrade()?;
    let dock = host.read(cx);
    if group.is_zoomed() || !dock.is_dock_collapsible(edge) {
        return None;
    }
    let mut corner = dock
        .layout(if edge == Bottom { Bottom } else { Center })?
        .root();
    while let PaneRef::Split { axis, children, .. } = corner.kind() {
        corner = if edge == Right && axis == Axis::Horizontal {
            children.last()?
        } else {
            children.first()?
        };
    }
    if corner.id() != group.node() {
        return None;
    }
    let open = dock.is_dock_open(edge);
    let icon = match (edge, open) {
        (Left, true) => IconName::PanelLeft,
        (Right, true) => IconName::PanelRight,
        (Bottom, true) => IconName::PanelBottom,
        (Left, false) => IconName::PanelLeftOpen,
        (Right, false) => IconName::PanelRightOpen,
        (Bottom, false) => IconName::PanelBottomOpen,
        (Center, _) => return None,
    };
    let label = format!("{} {edge:?} dock", if open { "Collapse" } else { "Expand" });
    let area = area.clone();
    Some(
        Button::new(("dock-toggle", edge as usize))
            .icon(icon)
            .xsmall()
            .ghost()
            .tab_stop(false)
            .accessibility_label(label.clone())
            .tooltip(label)
            .debug_selector(move || format!("dock-toggle-{edge:?}"))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                _ = area.update(cx, |dock, cx| dock.toggle_dock(edge, window, cx));
            }),
    )
}
