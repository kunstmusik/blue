use super::{
    Pane, Workbench,
    locations::{Slot, locate},
};
use crate::style::unit;
use gpui_kit::{
    component::{ActiveTheme, Icon, IconName, Placement, dock::*},
    *,
};

const EDGES: [DockPlacement; 3] = [
    DockPlacement::Left,
    DockPlacement::Right,
    DockPlacement::Bottom,
];

#[derive(PartialEq, Eq)]
struct Move {
    source: Slot,
    members: Vec<PanelId>,
    active: PanelId,
}

impl Move {
    fn apply(
        self,
        to: DockPlacement,
        area: &mut DockArea,
        window: &mut Window,
        cx: &mut Context<DockArea>,
    ) -> bool {
        area.set_zoomed_out(window, cx);
        let destination = area
            .layout(to)
            .filter(|tree| tree.panels().next().is_some());
        if let Some(tree) = destination {
            // Append a group along the edge's main axis and retain its neighbors.
            let first = self.members[0];
            let placement = if to == DockPlacement::Bottom {
                Placement::Right
            } else {
                Placement::Bottom
            };
            area.move_panel(
                first,
                InsertTarget::Split {
                    node: tree.root().id(),
                    placement,
                    size: None,
                },
                window,
                cx,
            );
            let Some(slot) = locate(area, first).filter(|slot| slot.placement == to) else {
                return false;
            };
            for &panel in &self.members[1..] {
                area.move_panel(
                    panel,
                    InsertTarget::Tabs {
                        node: slot.node,
                        ix: None,
                        activate: false,
                    },
                    window,
                    cx,
                );
            }
        } else {
            let active_index = self
                .members
                .iter()
                .position(|id| *id == self.active)
                .unwrap_or(0);
            let mut tabs = DockLayout::tabs();
            for panel in self.members {
                let Some(handle) = area.panel(panel) else {
                    return false;
                };
                tabs = tabs.panel_view(handle.clone(), cx);
            }
            // Kit detaches the registered views from their old region in the same edit.
            area.set_dock(to, tabs.active_index(active_index), window, cx);
        }
        if !area.is_dock_open(to) {
            area.toggle_dock(to, window, cx);
        }
        area.select_panel(self.active, window, cx);
        if self.source.placement != DockPlacement::Center
            && area
                .layout(self.source.placement)
                .is_some_and(|tree| tree.panels().next().is_none())
        {
            area.remove_dock(self.source.placement, window, cx);
        }
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DragStamp {
    panel: PanelId,
    source: NodeId,
    session: u64,
}

impl From<&DragPanel> for DragStamp {
    fn from(drag: &DragPanel) -> Self {
        Self {
            panel: drag.panel(),
            source: drag.source(),
            session: drag.drag_session_id(),
        }
    }
}

#[derive(PartialEq, Eq)]
pub(super) struct DragGroup {
    node: NodeId,
    placement: DockPlacement,
    members: Vec<PanelId>,
    active: usize,
}

fn group_tabs(
    area: &DockArea,
    placement: DockPlacement,
    node: NodeId,
) -> Option<(&[PanelId], usize)> {
    match area.layout(placement)?.find_node(node)?.kind() {
        PaneRef::Tabs { panels, active_ix } => Some((panels, active_ix)),
        PaneRef::Split { .. } => None,
    }
}

fn empties_required_center(area: &DockArea, placement: DockPlacement, members: usize) -> bool {
    placement == DockPlacement::Center
        && !area.is_center_emptiable()
        && area
            .layout(placement)
            .is_some_and(|tree| tree.panels().count() == members)
}

impl DragGroup {
    fn is_current(&self, area: &DockArea) -> bool {
        !area.is_locked()
            && !area.is_zoomed()
            && (self.placement == DockPlacement::Center || area.is_dock_open(self.placement))
            && !empties_required_center(area, self.placement, 1)
            && group_tabs(area, self.placement, self.node)
                == Some((self.members.as_slice(), self.active))
    }
}

/// Kit starts tab dragging after our pointer capture. Keep the initial group
/// snapshot until the first typed drag event identifies its source.
pub(super) enum EdgeDrag {
    Pressed(Vec<DragGroup>),
    Armed {
        stamp: DragStamp,
        source: Option<DragGroup>,
    },
}

impl Workbench {
    fn is_auxiliary(&self, panel: PanelId, cx: &App) -> bool {
        self.panes().any(|pane| {
            PanelId::from(pane.entity_id()) == panel
                && pane.read(cx).key.placement() != DockPlacement::Center
        })
    }

    fn moving_panels(&self, panel: PanelId, group: bool, cx: &App) -> Option<Move> {
        let area = self.area.read(cx);
        if area.is_locked() || !self.is_auxiliary(panel, cx) {
            return None;
        }
        let source = locate(area, panel)?;
        let (members, active) = if group {
            let (panels, active_ix) = group_tabs(area, source.placement, source.node)?;
            if !panels.iter().all(|&panel| self.is_auxiliary(panel, cx)) {
                return None;
            }
            (panels.to_vec(), *panels.get(active_ix)?)
        } else {
            (vec![panel], panel)
        };
        if empties_required_center(area, source.placement, members.len()) {
            return None;
        }
        Some(Move {
            source,
            members,
            active,
        })
    }

    pub(super) fn movable(&self, panel: PanelId, group: bool, cx: &App) -> bool {
        self.moving_panels(panel, group, cx).is_some()
    }

    pub(super) fn move_panels(
        &mut self,
        id: PanelId,
        group: bool,
        to: DockPlacement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !Self::owns_window(window, cx) || !EDGES.contains(&to) {
            return;
        }
        let Some(before) = self
            .moving_panels(id, group, cx)
            .filter(|movement| movement.source.placement != to)
        else {
            return;
        };
        if !self.settle_editor_drafts(window, cx) {
            return;
        }
        let Some(movement) = self
            .moving_panels(id, group, cx)
            .filter(|movement| *movement == before)
        else {
            return;
        };
        if self
            .area
            .update(cx, |area, cx| movement.apply(to, area, window, cx))
        {
            self.geometry = None;
            self.reflow(window, cx);
            self.score_panel_layout_changed(cx);
        }
    }

    pub(super) fn sync_drag_origins(&self, cx: &mut App) {
        let origins: Vec<_> = self
            .panes()
            .filter_map(|pane| {
                let tab = pane.read(cx);
                let area = self.area.read(cx);
                let id = PanelId::from(pane.entity_id());
                let origin = (tab.key.placement() != DockPlacement::Center
                    && !area.is_locked()
                    && !area.is_zoomed())
                .then(|| {
                    locate(area, id)
                        .filter(|slot| !empties_required_center(area, slot.placement, 1))
                        .map(|slot| slot.node)
                })
                .flatten();
                (tab.drag_origin != origin).then(|| (pane.clone(), origin))
            })
            .collect();
        for (pane, origin) in origins {
            pane.update(cx, |pane, cx| {
                pane.drag_origin = origin;
                cx.notify();
            });
        }
    }

    fn capture_drag_groups(&self, cx: &App) -> Vec<DragGroup> {
        let area = self.area.read(cx);
        let mut groups: Vec<DragGroup> = Vec::new();
        if area.is_locked() || area.is_zoomed() {
            return groups;
        }
        for pane in self.panes() {
            if pane.read(cx).key.placement() == DockPlacement::Center {
                continue;
            }
            let Some(slot) = locate(area, PanelId::from(pane.entity_id())) else {
                continue;
            };
            if (slot.placement != DockPlacement::Center && !area.is_dock_open(slot.placement))
                || groups.iter().any(|group| group.node == slot.node)
            {
                continue;
            }
            if let Some((panels, active)) = group_tabs(area, slot.placement, slot.node) {
                groups.push(DragGroup {
                    node: slot.node,
                    placement: slot.placement,
                    members: panels.to_vec(),
                    active,
                });
            }
        }
        groups
    }

    pub(super) fn invalidate_edge_drag(&mut self, cx: &mut Context<Self>) {
        let area = self.area.read(cx);
        match &mut self.edge_drag {
            Some(EdgeDrag::Pressed(groups)) => groups.retain(|group| group.is_current(area)),
            Some(EdgeDrag::Armed { source, .. })
                if source.as_ref().is_some_and(|group| !group.is_current(area)) =>
            {
                *source = None;
                cx.notify();
            }
            _ => {}
        }
    }

    fn drag_slot(&self, drag: DragStamp, cx: &App) -> Option<Slot> {
        let area = self.area.read(cx);
        let Some(EdgeDrag::Armed {
            stamp,
            source: Some(source),
        }) = &self.edge_drag
        else {
            return None;
        };
        if *stamp != drag || !source.is_current(area) {
            return None;
        }
        locate(area, drag.panel).filter(|slot| slot.node == drag.source)
    }

    fn arm_drag(&mut self, drag: DragStamp, window: &Window, cx: &mut Context<Self>) {
        if !Self::owns_window(window, cx)
            || !self.is_auxiliary(drag.panel, cx)
            || matches!(&self.edge_drag, Some(EdgeDrag::Armed { stamp, .. }) if *stamp == drag)
        {
            return;
        }
        let source = match self.edge_drag.take() {
            Some(EdgeDrag::Pressed(groups)) => groups.into_iter().find(|group| {
                group.node == drag.source
                    && group.members.contains(&drag.panel)
                    && group.is_current(self.area.read(cx))
            }),
            _ => None,
        };
        self.edge_drag = Some(EdgeDrag::Armed {
            stamp: drag,
            source,
        });
        cx.notify();
    }

    pub(super) fn cancel_edge_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edge_drag.take().is_some() {
            cx.stop_active_drag(window);
            cx.notify();
        }
    }

    pub(super) fn edge_drop_targets(
        &self,
        container: Div,
        _window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let mut container = container
            .relative()
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                if event.button == MouseButton::Left
                    && !cx.has_active_drag()
                    && Self::owns_window(window, cx)
                {
                    this.edge_drag = Some(EdgeDrag::Pressed(this.capture_drag_groups(cx)));
                }
            }))
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<DragPanel>, window, cx| {
                    this.arm_drag(DragStamp::from(event.drag(cx)), window, cx);
                }),
            )
            .capture_any_mouse_up(cx.listener(|this, event: &MouseUpEvent, window, cx| {
                if event.button != MouseButton::Left { return; }
                match this.edge_drag.as_ref() {
                    Some(EdgeDrag::Armed { stamp, .. }) if this.drag_slot(*stamp, cx).is_none() => {
                        // Kit's ordinary drop handler trusts the source from the drag start.
                        this.cancel_edge_drag(window, cx);
                    }
                    Some(EdgeDrag::Armed { stamp, .. }) => {
                        let drag = *stamp;
                        // The edge or Kit group handles the release after capture.
                        cx.defer_in(window, move |this, _, cx| {
                            if matches!(&this.edge_drag, Some(EdgeDrag::Armed { stamp, .. }) if *stamp == drag) {
                                this.edge_drag = None;
                                cx.notify();
                            }
                        });
                    }
                    _ => this.edge_drag = None,
                }
            }))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    if this.edge_drag.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape"
                    && this.edge_drag.is_some()
                    && cx.has_active_drag()
                {
                    this.cancel_edge_drag(window, cx);
                    cx.stop_propagation();
                }
            }));
        let Some(EdgeDrag::Armed { stamp: drag, .. }) =
            self.edge_drag.as_ref().filter(|_| cx.has_active_drag())
        else {
            return container;
        };
        let drag = *drag;
        let Some(source) = self.drag_slot(drag, cx) else {
            return container;
        };
        for edge in EDGES.into_iter().filter(|edge| *edge != source.placement) {
            let grouped = self.movable(drag.panel, true, cx);
            container = container.child(
                edge_target(edge, cx)
                    .can_drop(move |data, _, _| {
                        data.downcast_ref::<DragPanel>()
                            .is_some_and(|data| DragStamp::from(data) == drag)
                    })
                    .drag_over::<DragPanel>(move |style, _, window, cx| {
                        if !window.modifiers().shift || grouped {
                            style
                                .bg(cx.theme().primary.opacity(0.24))
                                .border_color(cx.theme().primary.opacity(0.72))
                        } else {
                            style
                        }
                    })
                    .on_drop(cx.listener(move |this, data: &DragPanel, window, cx| {
                        let stamp = DragStamp::from(data);
                        let valid = this.drag_slot(stamp, cx).is_some();
                        this.edge_drag = None;
                        if valid {
                            this.move_panels(
                                stamp.panel,
                                window.modifiers().shift,
                                edge,
                                window,
                                cx,
                            );
                        }
                        cx.notify();
                    })),
            );
        }
        container
    }
}

fn edge_target(edge: DockPlacement, cx: &App) -> Div {
    let el = div()
        .absolute()
        .border_1()
        .bg(cx.theme().primary.opacity(0.10))
        .border_color(cx.theme().primary.opacity(0.24))
        .debug_selector(move || format!("blue-dock-drop-{edge:?}"));
    match edge {
        DockPlacement::Left => el
            .left_0()
            .top_0()
            .bottom_0()
            .w(unit(88.))
            .max_w(relative(0.25)),
        DockPlacement::Right => el
            .right_0()
            .top_0()
            .bottom_0()
            .w(unit(88.))
            .max_w(relative(0.25)),
        DockPlacement::Bottom => el
            .left_0()
            .right_0()
            .bottom_0()
            .h(unit(88.))
            .max_h(relative(0.25)),
        DockPlacement::Center => el,
    }
}

pub(super) fn drag_grip(
    pane: &Pane,
    _window: &Window,
    cx: &Context<Pane>,
) -> Option<impl IntoElement> {
    let origin = pane.drag_origin?;
    let drag = DragPanel::new(cx.entity_id().into(), origin);
    let owner = pane.owner.clone();
    let name = pane.key.name();
    let title = pane.title;
    // Kit reserves a region's last tab. This grip supplies the same payload
    // so a singleton can reach Blue's edge destinations as well.
    Some(
        div()
            .id("dock-drag-grip")
            .debug_selector(move || format!("blue-dock-grip-{name}"))
            .cursor_grab()
            .flex()
            .items_center()
            .justify_center()
            .size(unit(22.))
            .child(Icon::new(IconName::Menu).size(unit(13.)))
            .tooltip(|window, cx| {
                crate::style::hint("Drag to move tab. Hold Shift to move group.").build(window, cx)
            })
            .on_drag(drag, move |drag, offset, window, cx| {
                cx.stop_propagation();
                drag.set_drag_offset(offset);
                let _ = owner.update(cx, |owner, cx| {
                    owner.arm_drag(DragStamp::from(drag), window, cx)
                });
                cx.new(|_| DragLabel(title))
            }),
    )
}

pub(super) struct DragLabel(pub(super) &'static str);

impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::style::drag_root(cx)
            .px(unit(8.))
            .py(unit(4.))
            .rounded(cx.theme().radius)
            .text_color(cx.theme().tab_active_foreground)
            .bg(cx.theme().tab_active)
            .child(crate::style::observed("drag-preview", self.0))
    }
}

#[cfg(test)]
mod tests {
    use super::{EdgeDrag, Workbench, locate};
    use crate::{
        test_support::{TARGETS, open_score},
        workbench::registry::PanelKey,
    };
    use gpui_kit::{
        self as gpui, App, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext,
        component::dock::{DockPlacement, InsertTarget, PaneRef, PanelId},
        point, px,
    };

    fn id(shell: &Entity<Workbench>, key: PanelKey, cx: &App) -> PanelId {
        shell.read(cx).pane_for(key, cx).unwrap().entity_id().into()
    }

    fn move_panel(
        shell: &Entity<Workbench>,
        panel: PanelId,
        group: bool,
        edge: DockPlacement,
        view: &mut VisualTestContext,
    ) {
        view.update(|window, cx| {
            shell.update(cx, |this, cx| {
                this.move_panels(panel, group, edge, window, cx)
            })
        });
        view.run_until_parked();
    }

    #[gpui::test]
    fn edge_move_keeps_tab_order_and_active_member_and_removes_the_old_dock(
        cx: &mut TestAppContext,
    ) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        crate::test_support::open_editor_and_output(&mut view);
        view.dispatch_action(crate::ShowProperties);
        view.run_until_parked();
        let (area, editor, output, properties, properties_slot) = view.update(|window, cx| {
            let area = shell.read(cx).area.clone();
            let editor = id(&shell, PanelKey::ScoreEditor, cx);
            let output = id(&shell, PanelKey::Output, cx);
            let properties = id(&shell, PanelKey::Properties, cx);
            let properties_slot = locate(area.read(cx), properties).unwrap();
            area.update(cx, |area, cx| {
                let slot = locate(area, editor).unwrap();
                area.select_panel(editor, window, cx);
                area.set_zoomed_in(slot.node, window, cx);
                assert_eq!(area.zoomed_group(), Some(slot.node));
            });
            (area, editor, output, properties, properties_slot)
        });
        view.run_until_parked();
        move_panel(&shell, output, true, DockPlacement::Right, &mut view);
        view.update(|_, cx| {
            let area = area.read(cx);
            let slot = locate(area, output).unwrap();
            assert_eq!(slot.placement, DockPlacement::Right);
            assert_eq!(locate(area, properties), Some(properties_slot));
            assert_ne!(slot.node, properties_slot.node);
            let PaneRef::Tabs { panels, active_ix } = area
                .layout(slot.placement)
                .unwrap()
                .find_node(slot.node)
                .unwrap()
                .kind()
            else {
                panic!("moved group should contain tabs");
            };
            assert_eq!(panels, [editor, output]);
            assert_eq!(panels[active_ix], editor);
            assert!(!area.has_dock(DockPlacement::Bottom));
            assert!(!area.is_zoomed());
        });

        let score = view.update(|window, cx| {
            let score = id(&shell, PanelKey::Score, cx);
            area.update(cx, |area, cx| {
                let slot = locate(area, output).unwrap();
                area.move_panel(
                    score,
                    InsertTarget::Tabs {
                        node: slot.node,
                        ix: None,
                        activate: false,
                    },
                    window,
                    cx,
                );
            });
            score
        });
        view.run_until_parked();
        move_panel(&shell, output, true, DockPlacement::Left, &mut view);
        view.update(|_, cx| {
            let area = area.read(cx);
            assert_eq!(
                locate(area, output).unwrap().placement,
                DockPlacement::Right
            );
            assert!(!area.has_dock(DockPlacement::Left));
        });
        move_panel(&shell, output, false, DockPlacement::Left, &mut view);
        view.update(|_, cx| {
            let area = area.read(cx);
            assert_eq!(locate(area, output).unwrap().placement, DockPlacement::Left);
            assert_eq!(locate(area, score).unwrap().placement, DockPlacement::Right);
        });
    }

    #[gpui::test]
    fn mouse_drag_moves_a_singleton_to_an_empty_edge_and_ignores_stale_origins(
        cx: &mut TestAppContext,
    ) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        crate::test_support::open_editor_and_output(&mut view);
        let (editor, output) = view.update(|_, cx| {
            (
                id(&shell, PanelKey::ScoreEditor, cx),
                id(&shell, PanelKey::Output, cx),
            )
        });
        move_panel(&shell, editor, false, DockPlacement::Right, &mut view);

        let begin_drag = |view: &mut VisualTestContext, edge| {
            let from = view
                .debug_bounds("blue-dock-grip-OutputTopComponent")
                .unwrap()
                .center();
            let modifiers = Modifiers::default();
            view.simulate_mouse_down(from, MouseButton::Left, modifiers);
            view.simulate_mouse_move(
                point(from.x - px(16.), from.y),
                MouseButton::Left,
                modifiers,
            );
            view.run_until_parked();
            let destination = view.debug_bounds(edge).unwrap().center();
            view.simulate_mouse_move(destination, MouseButton::Left, modifiers);
            view.run_until_parked();
            destination
        };
        let left = begin_drag(&mut view, "blue-dock-drop-Left");
        view.simulate_mouse_up(left, MouseButton::Left, Modifiers::default());
        view.run_until_parked();
        view.update(|_, cx| {
            let area = shell.read(cx).area.read(cx);
            assert_eq!(locate(area, output).unwrap().placement, DockPlacement::Left);
            assert!(!area.has_dock(DockPlacement::Bottom));
        });

        let probe = crate::style::probe::Probe::start();
        let bottom = begin_drag(&mut view, "blue-dock-drop-Bottom");
        probe.assert_label(
            "drag-preview",
            crate::style::TextRole::Body,
            gpui::rgb(crate::style::palette::EMPHASIS).into(),
        );
        drop(probe);
        view.simulate_keystrokes("escape");
        view.update(|_, cx| assert!(!cx.has_active_drag()));
        view.simulate_mouse_up(bottom, MouseButton::Left, Modifiers::default());
        view.run_until_parked();
        view.update(|_, cx| {
            assert_eq!(
                locate(shell.read(cx).area.read(cx), output)
                    .unwrap()
                    .placement,
                DockPlacement::Left
            )
        });

        let bottom = begin_drag(&mut view, "blue-dock-drop-Bottom");
        move_panel(&shell, output, false, DockPlacement::Right, &mut view);
        view.simulate_mouse_up(bottom, MouseButton::Left, Modifiers::default());
        view.run_until_parked();
        view.update(|_, cx| {
            let area = shell.read(cx).area.read(cx);
            assert_eq!(
                locate(area, output).unwrap().placement,
                DockPlacement::Right
            );
            assert!(!area.has_dock(DockPlacement::Left));
            assert!(!area.has_dock(DockPlacement::Bottom));
        });
    }

    #[gpui::test]
    fn kit_tab_drag_cancels_at_threshold_and_after_the_source_group_changes(
        cx: &mut TestAppContext,
    ) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        crate::test_support::open_editor_and_output(&mut view);
        let output = cx.read(|cx| id(&shell, PanelKey::Output, cx));
        move_panel(&shell, output, false, DockPlacement::Right, &mut view);
        view.dispatch_action(crate::ShowMidiInput);
        view.run_until_parked();
        view.dispatch_action(crate::ShowOutput);
        view.run_until_parked();

        let modifiers = Modifiers::default();
        let begin = |view: &mut VisualTestContext| {
            let from = view.debug_bounds("blue-tab-Output").unwrap().center();
            let threshold = point(from.x - px(16.), from.y);
            view.simulate_mouse_move(from, None, modifiers);
            view.simulate_mouse_down(from, MouseButton::Left, modifiers);
            view.simulate_mouse_move(threshold, MouseButton::Left, modifiers);
            view.update(|_, cx| assert!(cx.has_active_drag()));
            threshold
        };
        let threshold = begin(&mut view);
        view.update(|_, cx| {
            assert!(matches!(
                shell.read(cx).edge_drag,
                Some(EdgeDrag::Pressed(_))
            ))
        });
        view.simulate_keystrokes("escape");
        view.update(|_, cx| assert!(!cx.has_active_drag()));
        view.simulate_mouse_up(threshold, MouseButton::Left, modifiers);
        view.run_until_parked();

        for action in [true, false] {
            let threshold = begin(&mut view);
            view.simulate_mouse_move(
                point(threshold.x - px(5.), threshold.y),
                MouseButton::Left,
                modifiers,
            );
            view.run_until_parked();
            let left = view.debug_bounds("blue-dock-drop-Left").unwrap().center();
            if action {
                view.dispatch_action(crate::ToggleRightDock);
                view.run_until_parked();
                view.dispatch_action(crate::ToggleRightDock);
            } else {
                view.dispatch_action(crate::ShowProperties);
            }
            view.run_until_parked();
            let shift = Modifiers {
                shift: true,
                ..modifiers
            };
            view.simulate_mouse_move(left, MouseButton::Left, shift);
            view.simulate_mouse_up(left, MouseButton::Left, shift);
            view.run_until_parked();
            view.update(|_, cx| {
                let area = shell.read(cx).area.read(cx);
                assert_eq!(
                    locate(area, output).unwrap().placement,
                    DockPlacement::Right
                );
                assert!(!area.has_dock(DockPlacement::Left));
            });
        }
        view.update(|_, cx| {
            let area = shell.read(cx).area.read(cx);
            let properties = id(&shell, PanelKey::Properties, cx);
            assert_eq!(
                locate(area, properties).unwrap().node,
                locate(area, output).unwrap().node
            );
        });
    }
}
