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
}

#[derive(Clone, Copy)]
enum Command {
    Move(bool, DockPlacement),
    Minimize(bool),
    Size(Option<f32>),
}

impl Target {
    fn item(&self, label: &'static str, command: Command) -> PopupMenuItem {
        let target = self.clone();
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            _ = target.owner.update(cx, |owner, cx| {
                if !Workbench::owns_window(window, cx)
                    || !locate(owner.area.read(cx), target.panel)
                        .is_some_and(|s| s.node == target.node && s.placement == target.edge)
                {
                    return;
                }
                if matches!(command, Command::Move(true, _) | Command::Minimize(true))
                    && !super::origin::Origin::capture(owner.area.read(cx), target.panel)
                        .is_some_and(|origin| origin.peers == target.peers)
                {
                    return;
                }
                match command {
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
        let area = shell.area.read(cx);
        let origin = super::origin::Origin::capture(area, panel)?;
        let slot = origin.slot;
        let center = slot.placement == DockPlacement::Center && !area.is_center_emptiable();
        let count = area.layout(slot.placement)?.panels().count();
        if area.is_locked() || (center && count <= 1) {
            return None;
        }
        let group_allowed = (!center || count > origin.peers.len())
            && origin.peers.iter().all(|id| {
                *id == panel
                    || shell
                        .pane_by_id(*id)
                        .is_some_and(|p| p.read(cx).key.placement() != DockPlacement::Center)
            });
        Some(Target {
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
        if self.key.placement() == DockPlacement::Center {
            return title.into_any_element();
        }
        let pane = cx.weak_entity();
        div()
            .id(("dock-tab", cx.entity_id()))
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
        if self.key.placement() == DockPlacement::Center {
            return menu;
        }
        let Some(target) = self.target(cx.entity_id().into(), cx) else {
            return menu;
        };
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
