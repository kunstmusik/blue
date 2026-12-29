//! Tab and title-bar menus capture a specific group. A callback for an old
//! menu cannot operate on whichever tab happens to have focus later.
use super::{
    Pane, Workbench,
    locations::{locate, locate_tab},
};
use crate::{
    menus::bounded_popup,
    style::{BlueTypography, TextRole, measured, palette, unit},
};
use gpui_kit::{
    component::{
        Icon, IconName, Sizable,
        button::{Button, ButtonVariants},
        dock::*,
        menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
    },
    prelude::FluentBuilder,
    *,
};

#[derive(Clone)]
struct Target {
    owner: WeakEntity<Workbench>,
    panel: PanelId,
    node: NodeId,
    edge: DockPlacement,
    peers: Vec<PanelId>,
    group_allowed: bool,
    can_move: bool,
    float_group: bool,
    host: Option<AnyWindowHandle>,
}

#[derive(Clone, Copy)]
enum Command {
    Float(bool),
    Dock(bool),
    Close(bool),
    Move(bool, DockPlacement),
    Minimize(bool),
    Size(Option<f32>),
}

impl Target {
    fn applies(&self, area: &DockArea, group: bool) -> bool {
        locate(area, self.panel).is_some_and(|s| s.node == self.node && s.placement == self.edge)
            && (!group
                || super::origin::Origin::capture(area, self.panel)
                    .is_some_and(|o| o.peers == self.peers))
    }

    fn can_close_tab(&self, area: &DockArea) -> bool {
        self.applies(area, false) && allows_close(area, self.edge, self.host.is_some())
    }

    fn close_tab(&self, window: &mut Window, cx: &mut App) {
        if let Some(host) = self.host {
            if window.window_handle() == host {
                self.dispatch_from_child(host, Command::Close(false), cx);
            }
            return;
        }
        _ = self.owner.update(cx, |owner, cx| {
            if !Workbench::owns_window(window, cx)
                || !self.can_close_tab(owner.area.read(cx))
                || !owner.settle_frame_change(window, cx)
                || !self.can_close_tab(owner.area.read(cx))
            {
                return;
            }
            let Some(pane) = owner.pane_by_id(self.panel) else {
                return;
            };
            owner.locations.remember(owner.area.read(cx));
            owner
                .area
                .update(cx, |area, cx| area.remove_panel(pane, window, cx));
        });
    }

    fn dispatch_from_child(&self, host: AnyWindowHandle, command: Command, cx: &mut App) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let main = owner.read(cx).main_window;
        let target = self.clone();
        cx.defer(move |cx| {
            _ = main.update(cx, |_, window, cx| {
                _ = target.owner.update(cx, |shell, cx| {
                    let Some((actual, area)) = shell.frames.host(target.panel) else {
                        return;
                    };
                    let group = matches!(command, Command::Dock(true) | Command::Close(true));
                    if !Workbench::owns_window(window, cx)
                        || actual != host
                        || !target.applies(area.read(cx), group)
                    {
                        return;
                    }
                    match command {
                        Command::Dock(_) => shell.dock_floating(target.panel, group, window, cx),
                        Command::Close(_) => shell.close_floating(target.panel, group, window, cx),
                        _ => {}
                    }
                });
            });
        });
    }

    fn frame_items(&self, mut menu: PopupMenu) -> PopupMenu {
        if self.host.is_some() {
            menu = menu.item(self.item("Dock", Command::Dock(false)));
            if self.peers.len() > 1 {
                menu = menu.item(self.item("Dock Group", Command::Dock(true)));
            }
            menu = menu
                .separator()
                .item(self.item("Close", Command::Close(false)));
            if self.peers.len() > 1 {
                menu = menu.item(self.item("Close Group", Command::Close(true)));
            }
        } else {
            menu = menu.item(self.item("Float", Command::Float(false)));
            if self.float_group {
                menu = menu.item(self.item("Float Group", Command::Float(true)));
            }
        }
        menu
    }

    fn item(&self, label: &'static str, command: Command) -> PopupMenuItem {
        let target = self.clone();
        crate::style::popup::item(label).on_click(move |_, window, cx| {
            if let Some(host) = target.host {
                if window.window_handle() == host {
                    target.dispatch_from_child(host, command, cx);
                }
                return;
            }
            _ = target.owner.update(cx, |owner, cx| {
                let group = matches!(
                    command,
                    Command::Move(true, _) | Command::Minimize(true) | Command::Float(true)
                );
                if !Workbench::owns_window(window, cx)
                    || !target.applies(owner.area.read(cx), group)
                {
                    return;
                }
                match command {
                    Command::Float(group) => owner.float_panels(target.panel, group, window, cx),
                    Command::Move(group, to) if owner.settle_editor_drafts(window, cx) => {
                        owner.move_panels(target.panel, group, to, window, cx)
                    }
                    Command::Minimize(group) => owner.minimize(target.panel, group, window, cx),
                    Command::Size(delta) => owner.resize_group(target.panel, delta, window, cx),
                    _ => {}
                }
            });
        })
    }

    fn menu(
        &self,
        mut menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        menu = self.frame_items(bounded_popup(menu, window));
        if !self.can_move {
            return menu;
        }
        menu = menu.separator();
        for (label, group) in [("Move", false), ("Move Group", true)] {
            if group && !self.group_allowed {
                continue;
            }
            let target = self.clone();
            menu = menu.submenu(label, window, cx, move |menu, window, _| {
                let mut menu = bounded_popup(menu, window);
                for (name, edge) in [
                    ("Left", DockPlacement::Left),
                    ("Bottom", DockPlacement::Bottom),
                    ("Right", DockPlacement::Right),
                ] {
                    menu = menu.item(
                        target
                            .item(name, Command::Move(group, edge))
                            .disabled(edge == target.edge),
                    );
                }
                menu
            });
        }
        if self.edge != DockPlacement::Center {
            let target = self.clone();
            menu = menu
                .submenu("Size Group", window, cx, move |menu, window, _| {
                    bounded_popup(menu, window)
                        .item(target.item("Increase", Command::Size(Some(32.))))
                        .item(target.item("Decrease", Command::Size(Some(-32.))))
                        .item(target.item("Default Size", Command::Size(None)))
                })
                .separator()
                .item(self.item("Minimize", Command::Minimize(false)))
                .item(
                    self.item("Minimize Group", Command::Minimize(true))
                        .disabled(!self.group_allowed),
                );
        }
        menu
    }
}

// A detached frame may close its last tab. The main editor must
// retain a center unless its dock explicitly permits an empty one.
fn allows_close(area: &DockArea, edge: DockPlacement, floating: bool) -> bool {
    !area.is_locked()
        && (floating || !area.is_zoomed())
        && match edge {
            DockPlacement::Center => {
                floating
                    || area.is_center_emptiable()
                    || area
                        .layout(edge)
                        .is_some_and(|tree| tree.panels().nth(1).is_some())
            }
            _ => area.is_dock_open(edge),
        }
}

impl Pane {
    fn target(&self, panel: PanelId, cx: &App) -> Option<Target> {
        let owner = self.owner.upgrade()?;
        let shell = owner.read(cx);
        let host = shell.frames.host(panel);
        let area = host.as_ref().map_or(&shell.area, |(_, area)| area).read(cx);
        let origin = super::origin::Origin::capture(area, panel)?;
        let slot = origin.slot;
        let center = slot.placement == DockPlacement::Center && !area.is_center_emptiable();
        let count = area.layout(slot.placement)?.panels().count();
        if !self.key.closable() || (host.is_none() && area.is_locked()) {
            return None;
        }
        let group_allowed = (!center || count > origin.peers.len())
            && origin.peers.iter().all(|id| {
                *id == panel
                    || shell
                        .pane_by_id(*id)
                        .is_some_and(|p| p.read(cx).key.placement() != DockPlacement::Center)
            });
        let float_group = origin.peers.len() > 1
            && origin.peers.iter().all(|id| {
                *id == panel
                    || shell
                        .pane_by_id(*id)
                        .is_some_and(|p| p.read(cx).key.closable())
            });
        Some(Target {
            can_move: host.is_none()
                && self.key.placement() != DockPlacement::Center
                && (!center || count > 1),
            float_group,
            host: host.map(|(h, _)| h),
            owner: self.owner.clone(),
            panel,
            node: slot.node,
            edge: slot.placement,
            peers: origin.peers,
            group_allowed,
        })
    }

    pub(super) fn tab_title(&self, cx: &Context<Self>) -> AnyElement {
        let title = self.title;
        let pane = cx.weak_entity();
        let group = self.key.name();
        // Only resolve menu commands and sibling policies on click.
        let panel = cx.entity_id().into();
        let placement = self.owner.upgrade().and_then(|owner| {
            let shell = owner.read(cx);
            let host = shell.frames.host(panel);
            let area = host.as_ref().map_or(&shell.area, |(_, area)| area).read(cx);
            let (slot, active) = locate_tab(area, panel)?;
            // Kit paints both sides of the selected tab and the bottom rule
            // behind inactive tabs. Fill only the remaining trailing edges.
            let divider = slot.index != active && slot.index + 1 != active;
            let close = (self.key.closable() && allows_close(area, slot.placement, host.is_some()))
                .then_some((slot, host.map(|(handle, _)| handle)));
            Some((divider, close))
        });
        let (divider, close) = placement.unwrap_or_default();
        let tab = div()
            .id(("dock-tab", cx.entity_id()))
            .debug_selector(move || format!("blue-tab-{title}"))
            .blue_text(TextRole::Callout)
            .font_family(crate::fonts::TAB_FAMILY)
            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
            // Cancel Kit's 0.75rem inset so hover and the divider span the tab.
            .flex()
            .items_center()
            .mx(rems(-0.75))
            .px(unit(if close.is_some() { 19. } else { 12. }))
            .h_full()
            .child(
                div()
                    .debug_selector(move || format!("blue-tab-label-{title}"))
                    .child(measured(title)),
            )
            .when(divider, |tab| {
                tab.child(
                    div()
                        .debug_selector(move || format!("blue-tab-divider-{title}"))
                        .absolute()
                        .right_0()
                        .h_full()
                        .w(px(1.))
                        .bg(rgb(palette::BORDER)),
                )
            });
        if !self.key.closable() {
            return tab.into_any_element();
        }
        tab.when_some(close, |tab, (slot, host)| {
            let pane = pane.clone();
            tab.group(group).child(
                div()
                    .absolute()
                    .right(unit(1.))
                    .invisible()
                    .group_hover(group, |style| style.visible())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        Button::new(("close-panel", cx.entity_id()))
                            .ghost()
                            .xsmall()
                            .w(unit(18.))
                            .px_0()
                            .child(Icon::new(IconName::Close).size(unit(10.)))
                            .tab_stop(false)
                            .accessibility_label(format!("Close {title}"))
                            .debug_selector(move || format!("blue-close-tab-{title}"))
                            .on_click(move |_, window, cx| {
                                cx.stop_propagation();
                                if let Some(pane) = pane.upgrade()
                                    && let Some(target) = pane.read(cx).target(panel, cx)
                                    && target.host == host
                                    && target.node == slot.node
                                    && target.edge == slot.placement
                                {
                                    target.close_tab(window, cx);
                                }
                            }),
                    ),
            )
        })
        .context_menu(move |menu, window, cx| {
            let Some(view) = pane.upgrade() else {
                return menu;
            };
            let Some(target) = view.read(cx).target(view.entity_id().into(), cx) else {
                return menu;
            };
            target.menu(menu, window, cx)
        })
        .into_any_element()
    }

    // Kit supplies the pane context here. The title context menu receives a
    // real PopupMenu context and can nest the same commands as Electron.
    pub(super) fn dock_menu(
        &self,
        mut menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        menu = bounded_popup(menu, window);
        let Some(target) = self.target(cx.entity_id().into(), cx) else {
            return menu;
        };
        menu = target.frame_items(menu);
        if !target.can_move {
            return menu;
        }
        menu = menu.separator();
        for (edge, one, group) in [
            (DockPlacement::Left, "Move Left", "Move Group Left"),
            (
                DockPlacement::Bottom,
                "Move to Bottom",
                "Move Group to Bottom",
            ),
            (DockPlacement::Right, "Move Right", "Move Group Right"),
        ] {
            if edge != target.edge {
                menu = menu
                    .item(target.item(one, Command::Move(false, edge)))
                    .item(
                        target
                            .item(group, Command::Move(true, edge))
                            .disabled(!target.group_allowed),
                    );
            }
        }
        if target.edge != DockPlacement::Center {
            menu = menu
                .separator()
                .item(target.item("Minimize", Command::Minimize(false)))
                .item(
                    target
                        .item("Minimize Group", Command::Minimize(true))
                        .disabled(!target.group_allowed),
                );
        }
        menu
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        test_support::{SINE, open_score},
        workbench::Playback,
    };
    use gpui_kit::{
        self as gpui, Modifiers, MouseButton, TestAppContext, base::test_support::snapshots,
        component::Theme, px, size, test::TestWindowExt,
    };

    #[gpui::test]
    fn rendered_dock_titles_use_semibold_callout_for_fixed_and_closable_tabs(
        cx: &mut TestAppContext,
    ) {
        use crate::style::{TextRole, palette, probe::Probe};
        let probe = Probe::start();
        let (_dir, _shell, _view) = open_score(cx, SINE, true);
        let active = gpui::rgb(palette::EMPHASIS).into();
        probe.assert_font(
            "Score",
            TextRole::Callout,
            gpui::FontWeight::SEMIBOLD,
            active,
            crate::fonts::TAB_FAMILY.into(),
        );
        probe.assert_font(
            "Project Properties",
            TextRole::Callout,
            gpui::FontWeight::SEMIBOLD,
            gpui::rgb(palette::FOREGROUND).into(),
            crate::fonts::TAB_FAMILY.into(),
        );
        for (name, title) in [("notes.orc", "Source"), ("notes.csd", "CSD")] {
            let (_shell, _view) = crate::test_support::open(
                cx,
                crate::Input::Editor {
                    name: name.into(),
                    text: String::new(),
                    directory: None,
                },
            );
            probe.assert_font(
                title,
                TextRole::Callout,
                gpui::FontWeight::SEMIBOLD,
                active,
                crate::fonts::TAB_FAMILY.into(),
            );
        }
    }

    #[gpui::test]
    fn only_edges_not_painted_by_the_active_tab_get_a_divider(cx: &mut TestAppContext) {
        let (_dir, _shell, mut view) = open_score(cx, SINE, true);
        crate::test_support::open_editor_and_output(&mut view);
        view.dispatch_action(crate::ShowMixer);
        view.run_until_parked();

        let mut tabs = [
            ("blue-tab-Output", "blue-tab-divider-Output"),
            (
                "blue-tab-Score Object Editor",
                "blue-tab-divider-Score Object Editor",
            ),
            ("blue-tab-Mixer", "blue-tab-divider-Mixer"),
        ];
        tabs.sort_by_key(|(name, _)| view.debug_bounds(name).unwrap().left());
        for (active, (name, _)) in tabs.iter().enumerate() {
            let at = view.debug_bounds(name).unwrap().center();
            view.simulate_click(at, Modifiers::default());
            view.run_until_parked();
            for (index, (tab, divider)) in tabs.iter().enumerate() {
                let edge = view.debug_bounds(divider);
                assert_eq!(
                    edge.is_some(),
                    index != active && index + 1 != active,
                    "{tab}"
                );
                if let Some(edge) = edge {
                    let bounds = view.debug_bounds(tab).unwrap();
                    assert_eq!(edge.size.width, px(1.));
                    assert_eq!(edge.size.height, bounds.size.height);
                    assert_eq!(edge.right(), bounds.right());
                }
            }
        }
    }

    #[gpui::test]
    fn hover_close_stays_balanced_and_closes_only_the_inactive_tab(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, SINE, true);
        crate::test_support::open_editor_and_output(&mut view);
        let mods = Modifiers::default();
        let output = view.debug_bounds("blue-tab-Output").unwrap();
        let editor = view.debug_bounds("blue-tab-Score Object Editor").unwrap();
        let label = view.debug_bounds("blue-tab-label-Output").unwrap();
        assert_eq!(label.left() - output.left(), px(19.));
        assert_eq!(output.right() - label.right(), px(19.));
        let button = "blue-close-tab-Output";
        assert!(view.debug_bounds(button).is_none());
        // The first four pixels belong to the bottom dock resize handle.
        // Approach above the button itself, within the tab's hit region.
        let top = gpui::point(output.center().x, output.top() + px(4.));
        view.simulate_mouse_move(top, None, mods);
        view.run_until_parked();
        let close = view.debug_bounds(button).unwrap();
        assert_eq!(close.size, size(px(18.), px(20.)));
        assert!(close.left() >= label.right() && close.right() < output.right());
        assert_eq!(view.debug_bounds("blue-tab-label-Output"), Some(label));
        assert!(output.contains(&close.center()));
        assert!(top.y < close.top());
        assert_eq!(view.debug_bounds("blue-tab-Output"), Some(output));
        assert_eq!(
            view.debug_bounds("blue-tab-Score Object Editor"),
            Some(editor)
        );
        view.simulate_mouse_move(editor.center(), None, mods);
        view.run_until_parked();
        assert!(view.debug_bounds(button).is_none());
        assert_eq!(view.debug_bounds("blue-tab-Output"), Some(output));
        view.simulate_mouse_move(close.center(), None, mods);
        view.run_until_parked();
        view.simulate_click(close.center(), mods);
        view.run_until_parked();
        assert!(view.debug_bounds("blue-tab-Output").is_none());
        assert!(view.debug_bounds("blue-tab-Score Object Editor").is_some());
        view.update(|_, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!()
            };
            assert!(!project.read(cx).history().unwrap().dirty());
        });
        view.dispatch_action(crate::ShowOutput);
        view.run_until_parked();
        assert!(view.debug_bounds("blue-tab-Output").is_some());
    }

    #[gpui::test]
    fn dragging_from_close_does_not_move_select_or_close_the_tab(cx: &mut TestAppContext) {
        use crate::workbench::{locations::selected, registry::PanelKey};
        let (_dir, shell, mut view) = open_score(cx, SINE, true);
        crate::test_support::open_editor_and_output(&mut view);
        let mods = Modifiers::default();
        let output = view.debug_bounds("blue-tab-Output").unwrap();
        view.simulate_mouse_move(output.center(), None, mods);
        view.run_until_parked();
        let press = view.debug_bounds("blue-close-tab-Output").unwrap().center();
        view.simulate_mouse_move(press, None, mods);
        view.simulate_mouse_down(press, MouseButton::Left, mods);
        view.simulate_mouse_move(output.center(), MouseButton::Left, mods);
        view.update(|_, cx| assert!(!cx.has_active_drag()));
        view.simulate_mouse_up(output.center(), MouseButton::Left, mods);
        view.run_until_parked();
        assert_eq!(view.debug_bounds("blue-tab-Output"), Some(output));
        view.update(|_, cx| {
            let shell = shell.read(cx);
            let pane = shell.pane_for(PanelKey::ScoreEditor, cx).unwrap();
            assert!(selected(shell.area.read(cx), pane.entity_id().into()));
        });
    }

    #[gpui::test]
    fn fullscreen_blocks_hover_and_stale_close_until_restore(cx: &mut TestAppContext) {
        use crate::workbench::registry::PanelKey;
        let (_dir, shell, mut view) = open_score(cx, SINE, true);
        crate::test_support::open_editor_and_output(&mut view);
        let (area, target) = view.update(|window, cx| {
            let shell = shell.read(cx);
            let pane = shell.pane_for(PanelKey::Output, cx).unwrap();
            let target = pane.read(cx).target(pane.entity_id().into(), cx).unwrap();
            let area = shell.area.clone();
            area.update(cx, |area, cx| area.set_zoomed_in(target.node, window, cx));
            (area, target)
        });
        view.run_until_parked();
        for zoomed in [true, false] {
            let at = view.debug_bounds("blue-tab-Output").unwrap().center();
            view.simulate_mouse_move(at, None, Modifiers::default());
            view.run_until_parked();
            assert_eq!(view.debug_bounds("blue-close-tab-Output").is_none(), zoomed);
            if zoomed {
                view.update(|window, cx| {
                    target.close_tab(window, cx);
                    assert!(area.read(cx).panel(target.panel).is_some());
                    area.update(cx, |area, cx| area.set_zoomed_out(window, cx));
                });
                view.run_until_parked();
            }
        }
    }

    #[gpui::test]
    fn hover_close_retires_the_last_floating_tab_only(cx: &mut TestAppContext) {
        use crate::workbench::registry::PanelKey;
        use gpui_kit::VisualTestContext;
        let (_dir, shell, mut main) = open_score(cx, SINE, true);
        main.dispatch_action(crate::ShowOutput);
        main.run_until_parked();
        let id = main.update(|window, cx| {
            shell.update(cx, |owner, cx| {
                let id = owner
                    .pane_for(PanelKey::Output, cx)
                    .unwrap()
                    .entity_id()
                    .into();
                owner.float_panels(id, false, window, cx);
                id
            })
        });
        main.run_until_parked();
        let host = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
        let mut child = VisualTestContext::from_window(host, cx);
        let at = child.debug_bounds("blue-tab-Output").unwrap().center();
        child.simulate_mouse_move(at, None, Modifiers::default());
        child.run_until_parked();
        let close = child.debug_bounds("blue-close-tab-Output").unwrap();
        child.simulate_click(close.center(), Modifiers::default());
        main.run_until_parked();
        cx.read(|cx| {
            assert!(shell.read(cx).frames.host(id).is_none());
            assert_eq!(cx.windows().len(), 1);
        });
        assert!(main.debug_bounds("blue-tab-Score").is_some());
    }

    #[gpui::test]
    fn tab_close_respects_pending_project_close_and_cancel(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, SINE, true);
        crate::test_support::open_editor_and_output(&mut view);
        let draft = view.update(|window, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!()
            };
            let draft = project.read(cx).draft.as_ref().unwrap().score.clone();
            draft.update(cx, |state, cx| state.set_value("unsaved draft", window, cx));
            draft
        });
        view.run_until_parked();
        view.dispatch_action(crate::CloseWindow);
        view.run_until_parked();
        assert!(cx.has_pending_prompt());
        let at = view
            .debug_bounds("blue-tab-Score Object Editor")
            .unwrap()
            .center();
        view.simulate_mouse_move(at, None, Modifiers::default());
        view.run_until_parked();
        let close = view
            .debug_bounds("blue-close-tab-Score Object Editor")
            .unwrap();
        view.simulate_click(close.center(), Modifiers::default());
        view.run_until_parked();
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("Cancel");
        view.run_until_parked();
        assert!(view.debug_bounds("blue-tab-Score Object Editor").is_some());
        view.update(|_, cx| assert_eq!(draft.read(cx).value().as_ref(), "unsaved draft"));
    }

    #[gpui::test]
    fn zoomed_tab_menu_reveals_last_command_and_allows_escape(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, SINE, true);
        view.dispatch_action(crate::ShowScoreEditor);
        view.run_until_parked();
        view.dispatch_action(crate::ShowOutput);
        view.update(|window, cx| {
            Theme::global_mut(cx).font_size = px(32.);
            window.refresh();
        });
        view.simulate_resize(size(px(1100.), px(400.)));
        view.run_until_parked();

        for confirm in [false, true] {
            let at = view.debug_bounds("blue-tab-Output").unwrap().center();
            let mods = Modifiers::default();
            view.simulate_mouse_move(at, None, mods);
            view.simulate_mouse_down(at, MouseButton::Right, mods);
            view.simulate_mouse_up(at, MouseButton::Right, mods);
            view.run_until_parked();
            view.update(|window, _| {
                let menu = window.find("popup-menu").bounds();
                assert!(menu.size.height <= window.viewport_size().height * 0.75);
                assert!(
                    !snapshots(window)
                        .iter()
                        .any(|row| { row.label() == Some("Minimize Group") && row.visible() })
                );
            });

            // Up wraps from the top to the last available command.
            view.simulate_keystrokes("up");
            view.run_until_parked();
            view.update(|window, _| {
                let row = snapshots(window)
                    .into_iter()
                    .find(|row| row.label() == Some("Minimize Group"))
                    .unwrap();
                assert_eq!(row.selected(), Some(true));
                assert!(row.visible());
                assert!(row.bounds().bottom() <= window.find("popup-menu").bounds().bottom());
            });
            view.simulate_keystrokes(if confirm { "enter" } else { "escape" });
            view.run_until_parked();
            view.update(|window, cx| {
                assert!(window.try_find("popup-menu").is_none());
                let shell = shell.read(cx);
                let rail = shell.rail_items(cx);
                for title in ["Output", "Score Object Editor"] {
                    assert_eq!(rail.iter().any(|(_, _, name)| *name == title), confirm);
                }
                let Playback::Project(project) = &shell.playback else {
                    panic!()
                };
                assert!(!project.read(cx).history().unwrap().dirty());
            });
        }
    }
}
