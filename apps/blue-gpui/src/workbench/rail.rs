//! Render the workbench's minimized tabs and its current slideout.
use super::{Pane, Workbench, transport};
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use gpui_kit::{
    assets::IconName,
    component::{
        Icon, WindowExt,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        dock::{DockPlacement, PanelId},
    },
    prelude::FluentBuilder,
    *,
};

const SIDE: f32 = 40.;
const BOTTOM: f32 = 36.;
type RailItem = (PanelId, DockPlacement, &'static str);

pub(super) fn dock_height_and_rail_size(
    viewport: Size<Pixels>,
    rem: Pixels,
    project_messages: Rems,
) -> (Pixels, Size<Pixels>) {
    let top = transport::Layout::for_viewport(viewport, rem).height_rem()
        + crate::menus::row_rem(viewport.height, rem);
    let height = (viewport.height - rem * top - project_messages.to_pixels(rem)).max(px(0.));
    let rail = size(
        unit(SIDE).to_pixels(rem).min(viewport.width * 0.18),
        // At maximum zoom reserve room for both Kit tab bars, the note
        // ruler and one editable row. Trim rail padding before the buttons.
        unit(BOTTOM).to_pixels(rem).min(height * 0.22),
    );
    (height, rail)
}

#[derive(Clone, Copy)]
struct RailBounds {
    left: Pixels,
    right: Pixels,
    bottom: bool,
}

impl RailBounds {
    fn contains(self, area: Bounds<Pixels>, at: Point<Pixels>) -> bool {
        if at.y >= area.bottom() {
            return self.bottom;
        }
        if at.y < area.top() {
            return false;
        }
        (area.left() - self.left..area.left()).contains(&at.x)
            || (area.right()..area.right() + self.right).contains(&at.x)
    }
}

impl Workbench {
    pub(super) fn rail_layout(&self, body: Div, window: &Window, cx: &Context<Self>) -> Div {
        let items = self.rail_items(cx);
        if items.is_empty() || self.area.read(cx).is_zoomed() {
            return body;
        }

        let slideout = self.slideout(cx);
        let viewport = crate::window_frame::content_size(window);
        let (_, rail) = dock_height_and_rail_size(
            viewport,
            window.rem_size(),
            self.project_message_height(viewport.height, window.rem_size(), cx),
        );
        let side = rail.width;
        let active = slideout.as_ref().map(|(id, _, _, _)| *id);
        let [left, right, bottom] = [
            DockPlacement::Left,
            DockPlacement::Right,
            DockPlacement::Bottom,
        ]
        .map(|edge| self.edge_rail(edge, &items, active, side, cx));
        let rails = RailBounds {
            left: if left.is_some() { side } else { px(0.) },
            right: if right.is_some() { side } else { px(0.) },
            bottom: bottom.is_some(),
        };
        let center = div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(body.size_full())
            .when_some(slideout, |center, (id, edge, extent, pane)| {
                center.child(self.slideout_view(id, edge, extent, pane, rails, cx))
            });
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .children(left)
                    .child(center)
                    .children(right),
            )
            .when_some(bottom, |frame, bottom| {
                frame.child(
                    div()
                        .flex()
                        .flex_none()
                        .h(rail.height)
                        .bg(rgb(palette::SIDEBAR))
                        .pl(rails.left)
                        .pr(rails.right)
                        .child(bottom),
                )
            })
    }

    fn edge_rail(
        &self,
        edge: DockPlacement,
        items: &[RailItem],
        active: Option<PanelId>,
        side: Pixels,
        cx: &Context<Self>,
    ) -> Option<Stateful<Div>> {
        let mut items = items
            .iter()
            .filter(|(_, placement, _)| *placement == edge)
            .peekable();
        items.peek()?;
        let bottom = edge == DockPlacement::Bottom;
        let name = match edge {
            DockPlacement::Left => "blue-rail-left",
            DockPlacement::Right => "blue-rail-right",
            DockPlacement::Bottom => "blue-rail-bottom",
            DockPlacement::Center => return None,
        };
        let rail = div()
            .id(name)
            .debug_selector(move || name.into())
            .flex()
            .min_w_0()
            .min_h_0()
            .gap(unit(4.))
            .bg(rgb(palette::SIDEBAR))
            .border_color(rgb(palette::BORDER))
            .when(bottom, |rail| {
                rail.flex_1()
                    .h_full()
                    .items_center()
                    .overflow_x_scroll()
                    .border_t_1()
                    .px(unit(8.))
            })
            .when(!bottom, |rail| {
                rail.flex_col()
                    .flex_none()
                    .w(side)
                    .overflow_y_scroll()
                    .px(unit(4.))
                    .py(unit(8.))
                    .when(edge == DockPlacement::Left, |rail| rail.border_r_1())
                    .when(edge == DockPlacement::Right, |rail| rail.border_l_1())
            })
            .child(
                icon_button(
                    "Restore minimized tool windows on this edge",
                    edge_icon(edge),
                    cx,
                )
                .h(unit(27.))
                .w(unit(27.))
                .max_w_full()
                .on_click(cx.listener(move |this, _, window, cx| {
                    if Self::owns_window(window, cx) {
                        this.restore_edge(edge, window, cx);
                    }
                })),
            )
            .children(items.map(|&(id, _, title)| {
                let selected = active == Some(id);
                let rail_label = self.rail_label(id, cx);
                let label = if bottom {
                    rail_label
                } else {
                    side_label(title)
                };
                chrome_button(("blue-rail-item", id.as_u64()), title, selected, cx)
                    .debug_selector(move || format!("blue-rail-{title}"))
                    .aria_expanded(selected)
                    .h(unit(27.))
                    .px(unit(2.))
                    .when(bottom, |button| button.min_w(unit(116.)).px(unit(10.)))
                    .when(!bottom, |button| button.w_full())
                    .child(
                        div()
                            .debug_selector(move || format!("blue-rail-label-{label}"))
                            .min_w_0()
                            .truncate()
                            .blue_text(if bottom {
                                TextRole::Body
                            } else {
                                TextRole::Subheadline
                            })
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if Self::owns_window(window, cx) {
                            this.toggle_slideout(id, window, cx);
                        }
                    }))
            }));
        Some(rail)
    }

    fn slideout_view(
        &self,
        id: PanelId,
        edge: DockPlacement,
        extent: Pixels,
        pane: Entity<Pane>,
        rails: RailBounds,
        cx: &Context<Self>,
    ) -> Div {
        let title = pane.read(cx).title;
        let label = self.rail_label(id, cx);
        div()
            .debug_selector(|| "blue-slideout".into())
            .absolute()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .occlude()
            .border_1()
            .border_color(rgb(palette::BORDER))
            .bg(rgb(palette::SURFACE))
            .shadow_lg()
            .map(|overlay| match edge {
                DockPlacement::Left => overlay
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(extent)
                    .max_w(relative(0.8)),
                DockPlacement::Right => overlay
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .w(extent)
                    .max_w(relative(0.8)),
                DockPlacement::Bottom | DockPlacement::Center => overlay
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(extent)
                    .max_h(relative(0.8)),
            })
            .on_mouse_down_out(
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    // A rail click owns its toggle. Dismissing on its mouse-down
                    // would let the click reopen the just-dismissed slideout.
                    if Self::owns_window(window, cx)
                        && !window.has_active_dialog(cx)
                        && this
                            .slideout(cx)
                            .is_some_and(|(current, _, _, _)| current == id)
                        && !rails.contains(this.area.read(cx).bounds(), event.position)
                    {
                        this.dismiss_slideout(window, cx);
                        // An invalid inline draft still owns the overlay. Suppress
                        // underlying docking commands, but leave transport reachable.
                        if this.slideout(cx).is_some()
                            && this.area.read(cx).bounds().contains(&event.position)
                        {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    }
                }),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(unit(6.))
                    .h(unit(34.))
                    .px(unit(10.))
                    .bg(rgb(palette::PANEL_HEADER))
                    .border_b_1()
                    .border_color(rgb(palette::BORDER))
                    .child(
                        div()
                            .id("blue-slideout-title")
                            .debug_selector(move || format!("blue-slideout-label-{label}"))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .aria_label(title)
                            .blue_text(TextRole::Body)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(palette::EMPHASIS))
                            .child(label),
                    )
                    .child(
                        icon_button("Float", IconName::SquareArrowOutUpRight, cx)
                            .debug_selector(|| "blue-slideout-float".into())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if Self::owns_window(window, cx)
                                    && this.rails.read(cx).active(id).is_some()
                                {
                                    this.float_panels(id, false, window, cx);
                                }
                            })),
                    )
                    .child(
                        icon_button("Dock tool window", edge_icon(edge), cx)
                            .debug_selector(|| "blue-slideout-pin".into())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if Self::owns_window(window, cx) {
                                    this.pin_slideout(id, window, cx);
                                }
                            })),
                    )
                    .child(
                        icon_button("Close tool window", IconName::Close, cx)
                            .debug_selector(|| "blue-slideout-close".into())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if Self::owns_window(window, cx) {
                                    this.close_slideout(id, window, cx);
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .child(pane)
                    .children(self.panel_playhead(id, cx)),
            )
    }
}

fn edge_icon(edge: DockPlacement) -> IconName {
    match edge {
        DockPlacement::Left => IconName::PanelLeftOpen,
        DockPlacement::Right => IconName::PanelRightOpen,
        DockPlacement::Bottom | DockPlacement::Center => IconName::PanelBottomOpen,
    }
}

fn side_label(title: &'static str) -> &'static str {
    match title {
        "Score Object Properties" => "Prop",
        "Score Object Editor" => "Edit",
        "Output" => "Out",
        _ => title,
    }
}

fn chrome_button(
    id: impl Into<ElementId>,
    label: &'static str,
    selected: bool,
    cx: &App,
) -> Button {
    let foreground = if selected {
        palette::EMPHASIS
    } else {
        palette::FOREGROUND
    };
    let fill = if selected {
        palette::SELECTED_TAB
    } else {
        palette::BUTTON
    };
    let edge = if selected {
        palette::PRIMARY
    } else {
        palette::BORDER
    };
    let variant = ButtonCustomVariant::new(cx)
        .foreground(rgb(foreground).into())
        .hover(rgb(palette::BUTTON_HOVER).into())
        .active(rgb(palette::SELECTED_TAB).into());
    let button = Button::new(id)
        .custom(variant)
        .accessibility_label(label)
        .tooltip(label)
        .bg(rgb(fill))
        .text_color(rgb(foreground))
        .border_1()
        .border_color(rgb(edge));
    Styled::rounded(button, unit(4.))
}

fn icon_button(label: &'static str, icon: IconName, cx: &App) -> Button {
    chrome_button(label, label, false, cx)
        .size(unit(22.))
        .px_0()
        .child(Icon::new(icon).size(unit(14.)))
}

#[cfg(test)]
mod tests {
    use super::Workbench;
    use crate::{test_support, workbench::registry::PanelKey, zoom};
    use gpui_kit::{
        self as gpui, Entity, Modifiers, TestAppContext, VisualTestContext,
        component::dock::{DockPlacement, PanelId},
        px, size,
    };

    const OUTPUT: &str = "blue-rail-Output";
    const EDITOR: &str = "blue-rail-Score Object Editor";
    const SLIDEOUT: &str = "blue-slideout";
    const PIN: &str = "blue-slideout-pin";
    const CLOSE: &str = "blue-slideout-close";

    fn minimize(shell: &Entity<Workbench>, view: &mut VisualTestContext, key: PanelKey) -> PanelId {
        let id = view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                let pane = shell.pane_for(key, cx).unwrap();
                let id = PanelId::from(pane.entity_id());
                if !shell.rail_items(cx).iter().any(|&(item, _, _)| item == id) {
                    shell.minimize(id, false, window, cx);
                }
                id
            })
        });
        view.run_until_parked();
        id
    }

    fn click(view: &mut VisualTestContext, selector: &'static str) {
        let bounds = view
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("missing {selector}"));
        assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
        view.simulate_click(bounds.center(), Modifiers::default());
        view.run_until_parked();
    }

    fn active(shell: &Entity<Workbench>, view: &mut VisualTestContext) -> Option<PanelId> {
        view.update(|_, cx| {
            shell.read(cx).slideout(cx).map(|(id, _, _, pane)| {
                assert_eq!(PanelId::from(pane.entity_id()), id);
                id
            })
        })
    }

    #[gpui::test]
    fn rail_toggles_switches_and_pins_the_same_pane(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = test_support::open_score(cx, test_support::TARGETS, true);
        let output = minimize(&shell, &mut view, PanelKey::Output);
        view.dispatch_action(crate::ShowScoreEditor);
        view.run_until_parked();
        let editor = minimize(&shell, &mut view, PanelKey::ScoreEditor);
        click(&mut view, OUTPUT);
        assert_eq!(active(&shell, &mut view), Some(output));
        click(&mut view, OUTPUT);
        assert_eq!(active(&shell, &mut view), None);
        click(&mut view, OUTPUT);
        click(&mut view, EDITOR);
        assert_eq!(active(&shell, &mut view), Some(editor));
        click(&mut view, PIN);
        assert_eq!(active(&shell, &mut view), None);
        view.update(|_, cx| {
            let shell = shell.read(cx);
            let area = shell.area.read(cx);
            assert!(
                area.layout(DockPlacement::Bottom)
                    .unwrap()
                    .contains_panel(editor)
            );
            assert!(shell.rail_items(cx).iter().any(|&(id, _, _)| id == output));
            assert!(!shell.rail_items(cx).iter().any(|&(id, _, _)| id == editor));
        });
    }

    #[gpui::test]
    fn outside_press_reaches_the_toolbar_and_close_removes_the_rail_item(cx: &mut TestAppContext) {
        let profile = tempfile::tempdir().unwrap();
        cx.update(|cx| crate::settings::install_at(profile.path().join("settings.json"), cx));
        let (_dir, shell, mut view) = test_support::open_score(cx, test_support::TARGETS, true);
        let output = minimize(&shell, &mut view, PanelKey::Output);
        click(&mut view, OUTPUT);
        let before = view.update(|_, cx| shell.read(cx).follow(cx));
        click(&mut view, "blue-follow");
        assert_eq!(active(&shell, &mut view), None);
        assert_ne!(view.update(|_, cx| shell.read(cx).follow(cx)), before);
        click(&mut view, OUTPUT);
        assert_eq!(active(&shell, &mut view), Some(output));
        click(&mut view, CLOSE);
        assert_eq!(active(&shell, &mut view), None);
        assert!(view.debug_bounds(OUTPUT).is_none());
    }

    #[gpui::test]
    fn narrow_zoomed_slideout_keeps_header_controls_above_the_rail(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = test_support::open_score(cx, test_support::TARGETS, true);
        let output = minimize(&shell, &mut view, PanelKey::Output);
        view.simulate_resize(size(px(470.), px(490.)));
        for _ in 0..11 {
            view.dispatch_action(zoom::ZoomIn);
        }
        view.run_until_parked();
        click(&mut view, OUTPUT);
        assert_eq!(active(&shell, &mut view), Some(output));
        let rail = view.debug_bounds("blue-rail-bottom").unwrap();
        let overlay = view.debug_bounds(SLIDEOUT).unwrap();
        let area = view.update(|_, cx| shell.read(cx).area.read(cx).bounds());
        assert!(overlay.top() >= area.top() && overlay.bottom() <= rail.top());
        assert!(overlay.left() >= area.left() && overlay.right() <= area.right());
        for selector in [PIN, CLOSE] {
            let bounds = view.debug_bounds(selector).unwrap();
            assert!(
                overlay.contains(&bounds.center()),
                "{selector} {bounds:?} {overlay:?}"
            );
        }
        click(&mut view, PIN);
        assert_eq!(active(&shell, &mut view), None);
    }

    #[gpui::test]
    fn side_rail_keeps_compact_properties_label(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = test_support::open_score(cx, test_support::TARGETS, true);
        view.dispatch_action(crate::ShowProperties);
        view.run_until_parked();
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                let pane = shell.pane_for(PanelKey::Properties, cx).unwrap();
                let id = PanelId::from(pane.entity_id());
                shell.move_panels(id, false, DockPlacement::Left, window, cx);
                shell.minimize(id, false, window, cx);
            })
        });
        view.run_until_parked();
        assert!(view.debug_bounds("blue-rail-label-Prop").is_some());
        click(&mut view, "blue-rail-Score Object Properties");
        assert!(
            view.debug_bounds("blue-slideout-label-Properties")
                .is_some()
        );
    }

    #[gpui::test]
    fn rail_and_slideout_use_electron_auxiliary_labels(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = test_support::open_score(cx, test_support::TARGETS, true);
        view.dispatch_action(crate::ShowProperties);
        view.run_until_parked();
        let properties = view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                let pane = shell.pane_for(PanelKey::Properties, cx).unwrap();
                let id = PanelId::from(pane.entity_id());
                shell.move_panels(id, false, DockPlacement::Bottom, window, cx);
                id
            })
        });
        view.run_until_parked();
        view.dispatch_action(crate::ShowMixer);
        view.run_until_parked();
        let mixer = minimize(&shell, &mut view, PanelKey::Mixer);
        let output = minimize(&shell, &mut view, PanelKey::Output);
        view.dispatch_action(crate::ShowScoreEditor);
        view.run_until_parked();
        let editor = minimize(&shell, &mut view, PanelKey::ScoreEditor);
        let props = minimize(&shell, &mut view, PanelKey::Properties);
        assert_eq!(props, properties);
        cx.read(|cx| {
            let s = shell.read(cx);
            assert_eq!(s.rail_label(editor, cx), "Score Editor");
            assert_eq!(s.rail_label(props, cx), "Properties");
            assert_eq!(s.rail_label(mixer, cx), "Mixer");
            assert_eq!(s.rail_label(output, cx), "Output");
            assert_eq!(PanelKey::ProjectSounds.rail_label(), "SoundObjects");
            assert_eq!(PanelKey::AudioPlayer.rail_label(), "Audio Player");
            assert_eq!(PanelKey::FileManager.rail_label(), "Files");
            assert_eq!(PanelKey::JavaScriptConsole.rail_label(), "JS Console");
        });
        for (selector, id, label) in [
            (EDITOR, editor, "Score Editor"),
            ("blue-rail-Score Object Properties", props, "Properties"),
            ("blue-rail-Mixer", mixer, "Mixer"),
            (OUTPUT, output, "Output"),
        ] {
            let rail_sel: &'static str =
                Box::leak(format!("blue-rail-label-{label}").into_boxed_str());
            let slideout_sel: &'static str =
                Box::leak(format!("blue-slideout-label-{label}").into_boxed_str());
            assert!(
                view.debug_bounds(rail_sel).is_some(),
                "expected rendered rail label selector {rail_sel}"
            );
            click(&mut view, selector);
            assert_eq!(active(&shell, &mut view), Some(id));
            assert!(view.debug_bounds(SLIDEOUT).is_some());
            assert!(
                view.debug_bounds(slideout_sel).is_some(),
                "expected rendered slideout label selector {slideout_sel}"
            );
        }
    }
}
