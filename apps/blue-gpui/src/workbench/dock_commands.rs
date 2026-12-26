//! Tab and title-bar menus capture a specific group. A callback for an old
//! menu cannot operate on whichever tab happens to have focus later.
use super::{Pane, Workbench, locations::locate};
use crate::menus::bounded_popup;
use gpui_kit::{
    component::{
        dock::*,
        menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
    },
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
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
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
        if self.key == super::registry::PanelKey::Source || (host.is_none() && area.is_locked()) {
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
        if self.key == super::registry::PanelKey::Source {
            return title.into_any_element();
        }
        let pane = cx.weak_entity();
        div()
            .id(("dock-tab", cx.entity_id()))
            .debug_selector(move || format!("blue-tab-{title}"))
            .child(title)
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
