use super::{Pane, origin::Origin};
use gpui_kit::{
    Context, Entity, Window,
    component::dock::{
        DockArea, DockPlacement, InsertTarget, NodeId, PaneRef, PaneTree, PanelId, panel_handle,
    },
};
use std::collections::HashMap;

const REGIONS: [DockPlacement; 4] = [
    DockPlacement::Center,
    DockPlacement::Left,
    DockPlacement::Right,
    DockPlacement::Bottom,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Slot {
    pub(super) placement: DockPlacement,
    pub(super) node: NodeId,
    pub(super) index: usize,
}

pub(super) fn locate(area: &DockArea, panel: PanelId) -> Option<Slot> {
    locate_tab(area, panel).map(|(slot, _)| slot)
}

/// Return the panel slot and the selected index in the same group.
pub(super) fn locate_tab(area: &DockArea, panel: PanelId) -> Option<(Slot, usize)> {
    REGIONS.into_iter().find_map(|placement| {
        let tree = area.layout(placement)?;
        let node = tree.find_panel_node(panel)?;
        let (panels, active) = tabs_at(tree, node)?;
        let index = panels.iter().position(|held| *held == panel)?;
        Some((
            Slot {
                placement,
                node,
                index,
            },
            active,
        ))
    })
}

/// Match Kit's active tracker. A collapsed dock deactivates its selected
/// tab, but temporarily zooming a different group does not.
pub(super) fn selected(area: &DockArea, panel: PanelId) -> bool {
    locate_tab(area, panel).is_some_and(|(slot, active)| {
        active == slot.index
            && (slot.placement == DockPlacement::Center || area.is_dock_open(slot.placement))
    })
}

fn tabs_at(tree: &PaneTree, node: NodeId) -> Option<(&[PanelId], usize)> {
    match tree.find_node(node)?.kind() {
        PaneRef::Tabs { panels, active_ix } => Some((panels, active_ix)),
        PaneRef::Split { .. } => None,
    }
}

#[derive(Default)]
pub(super) struct PanelLocations {
    last: HashMap<PanelId, Origin>,
}

impl PanelLocations {
    pub(super) fn remember(&mut self, area: &DockArea) {
        for placement in REGIONS {
            if let Some(tree) = area.layout(placement) {
                for id in tree.panels() {
                    if let Some(origin) = Origin::capture(area, id) {
                        self.last.insert(id, origin);
                    }
                }
            }
        }
    }

    pub(super) fn origin(&self, id: PanelId) -> Option<Origin> {
        self.last.get(&id).cloned()
    }

    pub(super) fn reveal(
        &self,
        pane: &Entity<Pane>,
        default: DockPlacement,
        area: &mut DockArea,
        window: &mut Window,
        cx: &mut Context<DockArea>,
    ) {
        let panel = PanelId::from(pane.entity_id());
        let existing = locate(area, panel);
        let remembered = self.last.get(&panel).map(|o| &o.slot);
        let placement = existing
            .or(remembered.copied())
            .map_or(default, |slot| slot.placement);
        let tree = area.layout(placement);
        let first = tree.and_then(|tree| {
            let node = tree.find_panel_node(tree.panels().next()?)?;
            let (panels, active) = tabs_at(tree, node)?;
            Some((node, *panels.get(active)?))
        });
        let target = existing.map(|slot| slot.node).or_else(|| {
            remembered
                .filter(|slot| tree.and_then(|tree| tabs_at(tree, slot.node)).is_some())
                .map(|slot| slot.node)
                .or(first.map(|(node, _)| node))
        });
        if let Some(zoomed) = area.zoomed_group()
            && Some(zoomed) != target
        {
            area.set_zoomed_out(window, cx);
        }

        if existing.is_none() {
            // Kit registers a view by appending it to the region's first group.
            // Move the same entity within the region when restoring a saved slot.
            area.add_panel_view(panel_handle(pane.clone()), placement, None, window, cx);
            if let (Some(node), Some(saved), Some(added)) =
                (target, remembered, locate(area, panel))
                && (node != added.node || saved.index < added.index)
            {
                area.move_panel(
                    panel,
                    InsertTarget::Tabs {
                        node,
                        ix: Some(saved.index),
                        activate: true,
                    },
                    window,
                    cx,
                );
                if let Some((first_node, active)) = first
                    && first_node != node
                {
                    area.select_panel(active, window, cx);
                }
            }
        }
        if placement != DockPlacement::Center && !area.is_dock_open(placement) {
            area.toggle_dock(placement, window, cx);
        }
        area.select_panel(panel, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TARGETS, open_score};
    use crate::workbench::registry::PanelKey;
    use gpui_kit::{
        self as gpui, Modifiers, MouseButton, TestAppContext, component::dock::DockLayout,
    };

    #[gpui::test]
    fn reopening_a_closed_tab_restores_its_index_in_a_zoomed_left_split(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        crate::test_support::open_editor_and_output(&mut view);
        let (area, output, slot) = view.update(|window, cx| {
            let workbench = shell.read(cx);
            let area = workbench.area.clone();
            let pane = |key| workbench.pane_for(key, cx).unwrap();
            let (orchestra, details, generated, output) = (
                pane(PanelKey::Orchestra),
                pane(PanelKey::Properties),
                pane(PanelKey::Generated),
                PanelId::from(pane(PanelKey::Output).entity_id()),
            );
            let details_id = PanelId::from(details.entity_id());
            let properties = pane(PanelKey::ProjectProperties);
            let slot = area.update(cx, |area, cx| {
                // The test locates the middle-click target by Kit's per-group
                // tab index. Leave just Score in the center group.
                area.remove_panel(properties, window, cx);
                let layout = DockLayout::v_split()
                    .child(
                        DockLayout::tabs().panel_view(panel_handle(orchestra), cx),
                        None,
                    )
                    .child(
                        DockLayout::tabs()
                            .panel_view(panel_handle(details), cx)
                            .panel_view(panel_handle(generated), cx),
                        None,
                    );
                area.set_dock(DockPlacement::Left, layout, window, cx);
                let node = locate(area, details_id).unwrap().node;
                area.move_panel(
                    output,
                    InsertTarget::Tabs {
                        node,
                        ix: Some(1),
                        activate: true,
                    },
                    window,
                    cx,
                );
                Slot {
                    placement: DockPlacement::Left,
                    node,
                    index: 1,
                }
            });
            (area, output, slot)
        });
        view.run_until_parked();
        assert_eq!(
            view.update(|_, cx| locate(area.read(cx), output)),
            Some(slot)
        );

        let tab = view.debug_bounds("dock-tab-1").unwrap().center();
        let modifiers = Modifiers::default();
        view.simulate_mouse_down(tab, MouseButton::Middle, modifiers);
        view.simulate_mouse_up(tab, MouseButton::Middle, modifiers);
        view.run_until_parked();
        view.update(|window, cx| {
            area.update(cx, |area, cx| {
                assert!(area.panel(output).is_none());
                area.set_zoomed_in(slot.node, window, cx);
                assert_eq!(area.zoomed_group(), Some(slot.node));
            });
            shell.update(cx, |shell, cx| shell.show_panel(output, window, cx));
            let area = area.read(cx);
            assert_eq!(locate(area, output), Some(slot));
            let (panels, active) =
                tabs_at(area.layout(slot.placement).unwrap(), slot.node).unwrap();
            assert_eq!((panels.len(), active, panels[active]), (3, 1, output));
            assert_eq!(area.zoomed_group(), Some(slot.node));
        });
        view.run_until_parked();

        view.update(|window, cx| {
            let orchestra = shell.read(cx).pane_for(PanelKey::Orchestra, cx).unwrap();
            area.update(cx, |area, cx| {
                area.set_dock(
                    DockPlacement::Left,
                    DockLayout::tabs().panel_view(panel_handle(orchestra), cx),
                    window,
                    cx,
                );
            });
        });
        view.run_until_parked();
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.show_panel(output, window, cx));
            let restored = locate(area.read(cx), output).unwrap();
            assert_eq!(restored.placement, slot.placement);
            assert_ne!(restored.node, slot.node);
            assert_eq!(restored.index, 1);
        });
    }

    #[gpui::test]
    fn reopening_a_tab_recreates_its_missing_dock_and_reveals_it_when_collapsed(
        cx: &mut TestAppContext,
    ) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        crate::test_support::open_editor_and_output(&mut view);
        let (area, output, center) = view.update(|window, cx| {
            let shell = shell.read(cx);
            let area = shell.area.clone();
            let output = shell.pane_for(PanelKey::Output, cx).unwrap();
            let panel = PanelId::from(output.entity_id());
            let score = shell.pane_for(PanelKey::Score, cx).unwrap();
            let center = locate(area.read(cx), score.entity_id().into())
                .unwrap()
                .node;
            area.update(cx, |area, cx| {
                area.set_dock(
                    DockPlacement::Left,
                    DockLayout::tabs().panel_view(panel_handle(output), cx),
                    window,
                    cx,
                );
            });
            (area, panel, center)
        });
        view.run_until_parked();
        view.update(|window, cx| {
            area.update(cx, |area, cx| {
                area.remove_dock(DockPlacement::Left, window, cx)
            });
        });
        view.run_until_parked();

        for dock_existed in [false, true] {
            view.update(|window, cx| {
                area.update(cx, |area, cx| {
                    assert_eq!(area.has_dock(DockPlacement::Left), dock_existed);
                    if dock_existed {
                        area.toggle_dock(DockPlacement::Left, window, cx);
                    }
                    assert!(!area.is_dock_open(DockPlacement::Left));
                    assert!(!super::selected(area, output));
                    area.set_zoomed_in(center, window, cx);
                    assert_eq!(area.zoomed_group(), Some(center));
                });
            });
            // Kit forwards group zoom to its area on the app event queue.
            // Deliver that event before simulating the next Window command.
            view.run_until_parked();
            view.update(|window, cx| {
                shell.update(cx, |shell, cx| shell.show_panel(output, window, cx));
                let area = area.read(cx);
                assert!(area.is_dock_open(DockPlacement::Left));
                assert!(super::selected(area, output));
                assert_eq!(locate(area, output).unwrap().placement, DockPlacement::Left);
                assert_eq!(
                    area.layout(DockPlacement::Left).unwrap().panels().count(),
                    1
                );
                assert!(!area.is_zoomed());
            });
            view.run_until_parked();
        }
    }
}
