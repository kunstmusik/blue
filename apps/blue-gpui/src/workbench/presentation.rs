//! A minimized pane is detached from Kit and retains its return slot. A
//! collapsed dock stays intact in Kit with its strip hidden. Both lend
//! one live pane at a time to the same temporary overlay.
use super::{
    Pane, PaneActivity, Workbench,
    locations::{self, Slot, locate},
    origin::Origin,
};
use gpui_kit::{
    component::{Placement, dock::*},
    *,
};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Rails {
    // Stored in removal order for reverse restoration. Display order can
    // differ when a nested split must be removed before an outer sibling.
    tabs: Vec<(PanelId, Origin)>,
    visible: Vec<(PanelId, Slot)>,
    // Presentation only. Kit already stores these panes, selections and splits.
    collapsed: Vec<(PanelId, Slot)>,
    open: Option<PanelId>,
    hosts: HashMap<PanelId, (AnyWindowHandle, WeakEntity<DockArea>)>,
}

impl Rails {
    pub(super) fn restore_tabs(&mut self, tabs: Vec<(PanelId, Origin)>) {
        self.tabs = tabs;
        self.open = None;
        self.visible = self
            .tabs
            .iter()
            .map(|(id, origin)| (*id, origin.slot))
            .collect();
        // Reconstruct the traversal order from v1 split links. Include the
        // pinned survivor as an anchor but never as a second rail button.
        let mut groups: Vec<Vec<PanelId>> = Vec::new();
        for (_, origin) in self.tabs.iter().rev() {
            let Some((neighbor, side, _)) = origin.neighbor else {
                continue;
            };
            // A surviving tab may already represent this entire group.
            if let Some(group) = groups
                .iter_mut()
                .find(|group| group.iter().any(|id| origin.peers.contains(id)))
            {
                group.clone_from(&origin.peers);
                continue;
            }
            let index = groups
                .iter()
                .position(|group| group.contains(&neighbor))
                .unwrap_or_else(|| {
                    groups.insert(0, vec![neighbor]);
                    0
                });
            let after = matches!(side, Placement::Right | Placement::Bottom);
            groups.insert(index + usize::from(after), origin.peers.clone());
        }
        // Only reorder split-related slots, keeping independent minimized
        // panes in the positions the user chose.
        let order = groups.into_iter().flatten().collect::<Vec<_>>();
        let mut related = self
            .tabs
            .iter()
            .filter(|(_, origin)| origin.neighbor.is_some())
            .map(|(id, origin)| (*id, origin.slot))
            .collect::<Vec<_>>();
        related.sort_by_key(|(id, _)| order.iter().position(|other| other == id));
        let split_slots = self
            .visible
            .iter_mut()
            .zip(&self.tabs)
            .filter(|(_, (_, origin))| origin.neighbor.is_some());
        for ((item, _), next) in split_slots.zip(related) {
            *item = next;
        }
    }

    pub(super) fn set_hosts(
        &mut self,
        hosts: HashMap<PanelId, (AnyWindowHandle, Entity<DockArea>)>,
    ) {
        self.hosts = hosts
            .into_iter()
            .map(|(panel, (window, area))| (panel, (window, area.downgrade())))
            .collect();
    }

    pub(super) fn host(&self, panel: PanelId) -> Option<(AnyWindowHandle, Entity<DockArea>)> {
        let (window, area) = self.hosts.get(&panel)?;
        Some((*window, area.upgrade()?))
    }

    pub(super) fn active(&self, panel: PanelId) -> Option<Slot> {
        self.open.filter(|id| *id == panel)?;
        self.slots()
            .find(|(id, _)| *id == panel)
            .map(|(_, slot)| slot)
    }

    fn slots(&self) -> impl Iterator<Item = (PanelId, Slot)> + '_ {
        self.visible
            .iter()
            .copied()
            .chain(self.collapsed.iter().copied())
    }

    fn remove(&mut self, panel: PanelId) -> Option<Origin> {
        let index = self.tabs.iter().position(|(id, _)| *id == panel)?;
        if self.open == Some(panel) {
            self.open = None;
        }
        self.visible.retain(|(id, _)| *id != panel);
        Some(self.tabs.remove(index).1)
    }
}

// Remove the deepest groups first so that when an outer split is
// removed its neighboring subtree has a single surviving anchor.
fn group_depth(node: &PaneNode, target: NodeId) -> Option<usize> {
    if node.id() == target {
        return Some(0);
    }
    let PaneRef::Split { children, .. } = node.kind() else {
        return None;
    };
    children
        .iter()
        .find_map(|child| group_depth(child, target))
        .map(|depth| depth + 1)
}

impl Workbench {
    pub(super) fn pane_by_id(&self, id: PanelId) -> Option<Entity<Pane>> {
        self.panes()
            .find(|p| PanelId::from(p.entity_id()) == id)
            .cloned()
    }

    pub(super) fn active_panel(&self, id: PanelId, cx: &App) -> bool {
        let rails = self.rails.read(cx);
        let area = rails
            .host(id)
            .map_or_else(|| self.area.clone(), |(_, area)| area);
        rails.active(id).is_some() || locations::selected(area.read(cx), id)
    }

    pub(super) fn rail_origins(&self, cx: &App) -> Vec<(PanelId, Origin)> {
        self.rails.read(cx).tabs.clone()
    }

    pub(super) fn panel_window(&self, id: PanelId, cx: &App) -> AnyWindowHandle {
        self.rails
            .read(cx)
            .host(id)
            .map_or(self.main_window, |(window, _)| window)
    }

    pub(super) fn in_panel_window<R>(
        &self,
        id: PanelId,
        current: &mut Window,
        cx: &mut App,
        update: impl FnOnce(&mut Window, &mut App) -> R,
    ) -> Option<R> {
        let host = self.panel_window(id, cx);
        if host == current.window_handle() {
            Some(update(current, cx))
        } else {
            host.update(cx, |_, window, cx| update(window, cx)).ok()
        }
    }

    // GPUI routes subscribe_in through the subscriber's window. Workbench
    // remains in the parent, but editor requests belong to their panel host.
    pub(super) fn subscribe_panel<T: EventEmitter<E> + 'static, E: 'static>(
        entity: &Entity<T>,
        panel: PanelId,
        cx: &mut Context<Self>,
        mut event: impl FnMut(&mut Self, &Entity<T>, &E, &mut Window, &mut Context<Self>) + 'static,
    ) -> Subscription {
        let owner = cx.weak_entity();
        App::subscribe(cx, entity, move |source, request, cx| {
            let Some(owner) = owner.upgrade() else { return };
            let host = owner.read(cx).panel_window(panel, cx);
            let _ = host.update(cx, |_, window, cx| {
                owner.update(cx, |owner, cx| {
                    if owner.owns_project_window(window, cx) {
                        event(owner, &source, request, window, cx);
                    }
                });
            });
        })
    }

    pub(super) fn rail_items(&self, cx: &App) -> Vec<(PanelId, DockPlacement, &'static str)> {
        self.rails
            .read(cx)
            .slots()
            .filter_map(|(id, slot)| {
                let pane = self.pane_by_id(id)?;
                Some((id, slot.placement, pane.read(cx).title))
            })
            .collect()
    }

    pub(super) fn rail_label(&self, id: PanelId, cx: &App) -> &'static str {
        self.pane_by_id(id)
            .map_or("", |pane| pane.read(cx).key.rail_label())
    }

    pub(super) fn slideout(
        &self,
        cx: &App,
    ) -> Option<(PanelId, DockPlacement, Pixels, Entity<Pane>)> {
        let rails = self.rails.read(cx);
        let id = rails.open?;
        let edge = rails.active(id)?.placement;
        let extent = self.extents.iter().find(|e| e.placement == edge)?;
        let scale = crate::style::scale(component::Theme::global(cx).font_size);
        let height = extent.desired * (scale / extent.resized_at.unwrap_or(1.));
        Some((id, edge, height, self.pane_by_id(id)?))
    }

    fn notify_activity(&self, panel: PanelId, active: bool, cx: &mut App) {
        if let Some(pane) = self.pane_by_id(panel) {
            pane.update(cx, |_, cx| cx.emit(PaneActivity(active)));
        }
    }

    // Kit reports dock visibility changes from its chrome, resize handle
    // and programmatic actions. Project the closed trees in visual order;
    // never detach their members just to preview them.
    pub(super) fn sync_collapsed_docks(&self, cx: &mut App) {
        let area = self.area.read(cx);
        let mut collapsed = Vec::new();
        for edge in [
            DockPlacement::Left,
            DockPlacement::Right,
            DockPlacement::Bottom,
        ] {
            if !area.is_dock_open(edge)
                && let Some(tree) = area.layout(edge)
            {
                tree.root().walk(&mut |node| {
                    if let PaneRef::Tabs { panels, .. } = node.kind() {
                        for (index, &id) in panels.iter().enumerate() {
                            collapsed.push((
                                id,
                                Slot {
                                    placement: edge,
                                    node: node.id(),
                                    index,
                                },
                            ));
                        }
                    }
                });
            }
        }
        if self.rails.read(cx).collapsed == collapsed {
            return;
        }
        let retired = self.rails.update(cx, |rails, cx| {
            rails.collapsed = collapsed;
            cx.notify();
            let id = rails.open?;
            if rails.active(id).is_none() {
                rails.open.take()
            } else {
                None
            }
        });
        if let Some(id) = retired
            && !self.active_panel(id, cx)
        {
            self.notify_activity(id, false, cx);
        }
    }

    pub(super) fn clear_rails(&self, cx: &mut App) {
        if self.rails.read(cx).slots().next().is_none() {
            return;
        }
        let old = self.rails.update(cx, |state, cx| {
            cx.notify();
            state.tabs.clear();
            state.visible.clear();
            state.collapsed.clear();
            state.open.take()
        });
        if let Some(id) = old {
            self.notify_activity(id, false, cx);
        }
    }

    pub(super) fn default_rails(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.minimize(self.output, false, window, cx);
        // The editor starts closed, with a remembered slot for reveal.
        // Only Mixer and Output start on the rail.
        let editor = self
            .pane_for(super::PanelKey::ScoreEditor, cx)
            .map(|pane| PanelId::from(pane.entity_id()));
        self.area.update(cx, |area, cx| {
            if editor.is_some_and(|id| {
                area.layout(DockPlacement::Bottom)
                    .is_some_and(|tree| tree.panels().eq([id]))
            }) {
                area.remove_dock(DockPlacement::Bottom, window, cx);
            } else if area.is_dock_open(DockPlacement::Bottom) {
                area.toggle_dock(DockPlacement::Bottom, window, cx);
            }
        });
    }

    pub(super) fn clean_docks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.area.update(cx, |area, cx| {
            for edge in [
                DockPlacement::Left,
                DockPlacement::Bottom,
                DockPlacement::Right,
            ] {
                if area
                    .layout(edge)
                    .is_some_and(|tree| tree.panels().next().is_none())
                {
                    area.remove_dock(edge, window, cx);
                }
            }
        });
        self.sync_collapsed_docks(cx);
        self.dock_changed(cx);
        self.reflow(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_edge(
        &mut self,
        edge: DockPlacement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.settle_editor_drafts(window, cx) {
            return;
        }
        self.area.update(cx, |area, cx| {
            area.set_zoomed_out(window, cx);
            if area.has_dock(edge) {
                area.toggle_dock(edge, window, cx);
                if area.is_dock_open(edge)
                    && let Some(id) = self.rails.read(cx).open
                    && locate(area, id).is_some_and(|slot| slot.placement == edge)
                {
                    area.select_panel(id, window, cx);
                }
            }
        });
        self.sync_collapsed_docks(cx);
    }

    pub(super) fn minimize(
        &mut self,
        id: PanelId,
        group: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.movable(id, group, cx) || !self.settle_editor_drafts(window, cx) {
            return;
        }
        let area = self.area.read(cx);
        let Some(slot) = locate(area, id) else { return };
        if slot.placement == DockPlacement::Center {
            return;
        }
        let mut items = area
            .layout(slot.placement)
            .into_iter()
            .flat_map(|tree| tree.panels())
            .filter(|panel| group || *panel == id)
            .filter_map(|panel| {
                let origin = Origin::capture(area, panel)?;
                (origin.slot.node == slot.node).then_some((panel, origin))
            })
            .collect::<Vec<_>>();
        items.sort_by_key(|(_, s)| s.slot.index);
        self.park(slot.placement, items, window, cx);
    }

    fn park(
        &mut self,
        edge: DockPlacement,
        mut items: Vec<(PanelId, Origin)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if items.is_empty() {
            return;
        }
        let visible = items
            .iter()
            .map(|(id, origin)| (*id, origin.slot))
            .collect::<Vec<_>>();
        self.locations.remember(self.area.read(cx));
        self.area.update(cx, |area, cx| {
            area.set_zoomed_out(window, cx);
            if let Some(tree) = area.layout(edge) {
                items.sort_by_key(|(_, origin)| {
                    std::cmp::Reverse(group_depth(tree.root(), origin.slot.node))
                });
            }
            for (panel, origin) in &mut items {
                if let Some(pane) = self.pane_by_id(*panel) {
                    // Preserve the original tab order and selection, but link
                    // each split to a neighbor still present at removal. Two
                    // disappearing groups must never point only at each other.
                    if let Some(current) = Origin::capture(area, *panel) {
                        origin.neighbor = current.neighbor;
                    }
                    area.remove_panel(pane, window, cx);
                }
            }
            if area
                .layout(edge)
                .is_some_and(|tree| tree.panels().next().is_none())
            {
                area.remove_dock(edge, window, cx);
            }
        });
        let mut parked = self.frames.parked_origins();
        self.rails.update(cx, |rails, cx| {
            parked.extend_from_slice(&rails.tabs);
            for (id, origin) in &mut items {
                origin.remember_siblings(*id, &parked);
            }
            rails.tabs.extend(items);
            rails.visible.extend(visible);
            cx.notify();
        });
        self.sync_collapsed_docks(cx);
        self.score_panel_layout_changed(cx);
    }

    pub(super) fn release_rail(&self, id: PanelId, cx: &mut App) -> Option<Origin> {
        self.rails.update(cx, |rails, cx| {
            let edge = rails.remove(id)?;
            cx.notify();
            Some(edge)
        })
    }

    pub(super) fn dismiss_overlay_for_zoom(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(id) = self.rails.read(cx).open {
            self.pin_slideout(id, window, cx);
            return self.rails.read(cx).open.is_none();
        }
        true
    }

    pub(super) fn dismiss_slideout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.rails.read(cx).open
            && self.settle_editor_drafts(window, cx)
        {
            self.rails.update(cx, |rails, cx| {
                rails.open = None;
                cx.notify();
            });
            self.notify_activity(id, false, cx);
            self.score_panel_layout_changed(cx);
        }
    }

    pub(super) fn toggle_slideout(
        &mut self,
        id: PanelId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !Self::owns_window(window, cx) || !self.rails.read(cx).slots().any(|(p, _)| p == id) {
            return;
        }
        let closing = self.rails.read(cx).open == Some(id);
        self.dismiss_slideout(window, cx);
        if closing || self.rails.read(cx).open.is_some() {
            return;
        }
        if !self.settle_editor_drafts(window, cx) {
            return;
        }
        self.area
            .update(cx, |area, cx| area.set_zoomed_out(window, cx));
        self.rails.update(cx, |rails, cx| {
            rails.open = Some(id);
            cx.notify();
        });
        self.begin_preview_focus(window, cx);
        self.notify_activity(id, true, cx);
        if let Some(pane) = self.pane_by_id(id) {
            window.focus(&Focusable::focus_handle(&pane, cx), cx);
        }
    }

    pub(super) fn close_slideout(
        &mut self,
        id: PanelId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.rails.read(cx).open == Some(id) && self.settle_editor_drafts(window, cx) {
            if self.release_rail(id, cx).is_some() {
                self.notify_activity(id, false, cx);
            } else if let Some(pane) = self.pane_by_id(id)
                && pane.read(cx).key.closable()
            {
                self.area
                    .update(cx, |area, cx| area.remove_panel(pane, window, cx));
                self.clean_docks(window, cx);
            }
            self.sync_media_tools(cx);
            self.score_panel_layout_changed(cx);
        }
    }

    pub(super) fn pin_slideout(
        &mut self,
        id: PanelId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.rails.read(cx).open == Some(id) && self.settle_editor_drafts(window, cx) {
            // Pinning a single pane opens its edge. Convert only the other
            // hidden panes to ordinary minimized tabs before revealing it.
            if let Some(slot) = self.rails.read(cx).active(id) {
                let area = self.area.read(cx);
                let edge = slot.placement;
                if !area.is_dock_open(edge)
                    && let Some(tree) = area.layout(edge)
                {
                    let others = tree
                        .panels()
                        .filter(|&other| {
                            other != id
                                && self
                                    .pane_by_id(other)
                                    .is_some_and(|p| p.read(cx).key.closable())
                        })
                        .filter_map(|other| Some((other, Origin::capture(area, other)?)))
                        .collect();
                    self.park(edge, others, window, cx);
                }
            }
            self.show_panel(id, window, cx);
            self.sync_collapsed_docks(cx);
            if let Some(pane) = self.pane_by_id(id) {
                window.focus(&Focusable::focus_handle(&pane, cx), cx);
            }
        }
    }

    pub(super) fn restore_edge(
        &mut self,
        edge: DockPlacement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.settle_editor_drafts(window, cx) {
            return;
        }
        let tabs = self.rails.read(cx).tabs.clone();
        let rails = self.rails.read(cx);
        let active = rails
            .open
            .filter(|&id| rails.active(id).is_some_and(|slot| slot.placement == edge));
        let area = self.area.read(cx);
        let mut selected = Vec::new();
        // Existing groups, including the pinned survivor, retain their
        // selection when removed siblings are inserted around them.
        if let Some(tree) = area.layout(edge) {
            tree.root().walk(&mut |node| {
                if let PaneRef::Tabs { panels, active_ix } = node.kind()
                    && let Some(&id) = panels.get(active_ix)
                {
                    selected.push(id);
                }
            });
            if !area.is_dock_open(edge) {
                self.area
                    .update(cx, |area, cx| area.toggle_dock(edge, window, cx));
            }
        }
        let edge_tabs = tabs.iter().filter(|(_, o)| o.slot.placement == edge);
        // The rail preserves removal order across restarts. Rebuild in
        // reverse so each split finds its surviving neighbor or sibling.
        for (id, _) in edge_tabs.clone().rev() {
            self.show_panel(*id, window, cx);
        }
        // Selecting a tab is per group. Restore its active member after all
        // of its siblings have rejoined, with a visible slideout taking priority.
        for (id, origin) in edge_tabs.clone() {
            if origin.active == *id {
                self.show_panel(*id, window, cx);
            }
        }
        for id in selected {
            self.show_panel(id, window, cx);
        }
        if let Some(id) = active {
            self.show_panel(id, window, cx);
        }
        self.sync_collapsed_docks(cx);
    }
}
#[cfg(test)]
mod tests {
    use crate::test_support::{TARGETS, open_score};
    use crate::workbench::{
        locations::{locate, selected},
        registry::PanelKey,
    };
    use gpui_kit::{
        self as gpui, TestAppContext,
        component::dock::{DockPlacement, PanelId},
    };

    #[gpui::test]
    fn group_restore_recovers_active_order_and_separate_split(cx: &mut TestAppContext) {
        check_split(cx, false);
    }

    #[gpui::test]
    fn tabs_minimized_separately_rejoin_the_same_split(cx: &mut TestAppContext) {
        check_split(cx, true);
    }

    fn check_split(cx: &mut TestAppContext, separately: bool) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        crate::test_support::open_editor_and_output(&mut view);
        view.dispatch_action(crate::ShowProperties);
        view.run_until_parked();
        let [editor, output, details] = cx.read(|cx| {
            [
                PanelKey::ScoreEditor,
                PanelKey::Output,
                PanelKey::Properties,
            ]
            .map(|key| PanelId::from(shell.read(cx).pane_for(key, cx).unwrap().entity_id()))
        });
        let right = DockPlacement::Right;
        view.update(|window, cx| {
            shell.update(cx, |s, cx| s.move_panels(output, true, right, window, cx))
        });
        view.run_until_parked();
        if separately {
            view.update(|window, cx| {
                shell.update(cx, |s, cx| s.minimize(output, false, window, cx))
            });
            view.run_until_parked();
        }
        view.update(|window, cx| {
            shell.update(cx, |s, cx| s.minimize(editor, !separately, window, cx))
        });
        view.run_until_parked();
        view.update(|window, cx| {
            shell.update(cx, |s, cx| {
                assert_eq!(
                    s.rail_items(cx)
                        .iter()
                        .filter(|(_, edge, _)| *edge == right)
                        .count(),
                    2
                );
                s.restore_edge(right, window, cx);
            })
        });
        view.run_until_parked();
        cx.read(|cx| {
            let rails = shell.read(cx).rail_items(cx);
            assert_eq!(rails.len(), 1);
            assert_eq!((rails[0].1, rails[0].2), (DockPlacement::Bottom, "Mixer"));
            let area = shell.read(cx).area.read(cx);
            let slot = locate(area, editor).unwrap();
            assert_ne!(slot.node, locate(area, details).unwrap().node);
            assert_eq!(slot.node, locate(area, output).unwrap().node);
            assert_eq!((slot.index, locate(area, output).unwrap().index), (0, 1));
            assert!(selected(area, editor));
        });
    }

    #[gpui::test]
    fn window_reveal_dismisses_a_different_slideout_before_group_zoom(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        let output = cx.read(|cx| shell.read(cx).output);
        view.update(|window, cx| {
            shell.update(cx, |s, cx| {
                s.toggle_slideout(output, window, cx);
            })
        });
        view.run_until_parked();
        assert!(view.debug_bounds("blue-slideout").is_some());
        view.simulate_keystrokes(PanelKey::Score.shortcut().unwrap());
        view.run_until_parked();
        assert!(view.debug_bounds("blue-slideout").is_none());
        view.simulate_keystrokes("shift-escape");
        view.run_until_parked();
        cx.read(|cx| {
            let s = shell.read(cx);
            let score = s.pane_for(PanelKey::Score, cx).unwrap();
            let area = s.area.read(cx);
            assert_eq!(
                area.zoomed_group(),
                Some(locate(area, score.entity_id().into()).unwrap().node)
            );
            assert!(area.panel(output).is_none());
        });
    }
}
