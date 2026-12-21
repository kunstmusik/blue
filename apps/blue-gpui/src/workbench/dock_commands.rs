//! Tab and title-bar menus capture a specific group. A callback for an old
//! menu cannot operate on whichever tab happens to have focus later.
use super::{Pane, Workbench, locations::locate};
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
        menu = self.frame_items(menu);
        if !self.can_move {
            return menu;
        }
        menu = menu.separator();
        for (label, group) in [("Move", false), ("Move Group", true)] {
            if group && !self.group_allowed {
                continue;
            }
            let target = self.clone();
            menu = menu.submenu(label, window, cx, move |mut menu, _, _| {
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
                .submenu("Size Group", window, cx, move |menu, _, _| {
                    menu.item(target.item("Increase", Command::Size(Some(32.))))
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
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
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
