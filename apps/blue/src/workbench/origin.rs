//! Recover the original tab order and split after a whole group leaves the
//! live Kit tree. Node IDs can go away, so also retain an adjacent live tab.
use super::{
    Pane,
    locations::{Slot, locate},
};
use gpui_kit::{
    component::{Placement, dock::*},
    *,
};

#[derive(Clone)]
pub(super) struct Origin {
    pub(super) slot: Slot,
    pub(super) peers: Vec<PanelId>,
    pub(super) active: PanelId,
    pub(super) neighbor: Option<(PanelId, Placement, Option<Pixels>)>,
}

fn first(node: &PaneNode) -> Option<PanelId> {
    match node.kind() {
        PaneRef::Tabs { panels, .. } => panels.first().copied(),
        PaneRef::Split { children, .. } => children.iter().find_map(first),
    }
}

fn adjacent(root: &PaneNode, group: NodeId) -> Option<(PanelId, Placement, Option<Pixels>)> {
    let PaneRef::Split {
        axis,
        children,
        sizes,
    } = root.kind()
    else {
        return None;
    };
    let Some(index) = children.iter().position(|child| child.id() == group) else {
        return children.iter().find_map(|child| adjacent(child, group));
    };
    let neighbor = if index > 0 { index - 1 } else { index + 1 };
    let edge = match (axis, index > 0) {
        (Axis::Horizontal, true) => Placement::Right,
        (Axis::Horizontal, false) => Placement::Left,
        (Axis::Vertical, true) => Placement::Bottom,
        (Axis::Vertical, false) => Placement::Top,
    };
    Some((
        first(children.get(neighbor)?)?,
        edge,
        sizes.get(index).copied().flatten(),
    ))
}

impl Origin {
    pub(super) fn capture(area: &DockArea, panel: PanelId) -> Option<Self> {
        let slot = locate(area, panel)?;
        let tree = area.layout(slot.placement)?;
        let PaneRef::Tabs { panels, active_ix } = tree.find_node(slot.node)?.kind() else {
            return None;
        };
        Some(Self {
            slot,
            peers: panels.to_vec(),
            active: *panels.get(active_ix)?,
            neighbor: adjacent(tree.root(), slot.node),
        })
    }

    // Removing the last sibling destroys the Kit node. Carry the full order
    // forward so siblings parked one by one can rejoin in either order.
    pub(super) fn remember_siblings(&mut self, id: PanelId, parked: &[(PanelId, Origin)]) {
        for (other, prior) in parked.iter().rev() {
            if prior.slot.node != self.slot.node
                || prior.slot.placement != self.slot.placement
                || !prior.peers.contains(&id)
                || self.peers.contains(other)
            {
                continue;
            }
            let ix = prior
                .peers
                .iter()
                .skip(prior.slot.index + 1)
                .find_map(|next| self.peers.iter().position(|held| held == next))
                .unwrap_or(self.peers.len());
            self.peers.insert(ix, *other);
        }
        if let Some(ix) = self.peers.iter().position(|p| *p == id) {
            self.slot.index = ix;
        }
    }

    pub(super) fn restore(
        &self,
        pane: &Entity<Pane>,
        area: &mut DockArea,
        window: &mut Window,
        cx: &mut Context<DockArea>,
    ) {
        let id = PanelId::from(pane.entity_id());
        let region = self.slot.placement;
        let tree = area.layout(region);
        let peer = self
            .peers
            .iter()
            .find_map(|p| locate(area, *p).filter(|s| s.placement == region));
        let node = peer
            .map(|s| s.node)
            .or_else(|| tree?.find_node(self.slot.node).map(|n| n.id()));
        let split = self.neighbor.and_then(|(other, placement, size)| {
            let other = locate(area, other).filter(|s| s.placement == region)?;
            Some(InsertTarget::Split {
                node: other.node,
                placement,
                size,
            })
        });
        let target = if let Some(node) = node {
            let ix = tree
                .and_then(|t| t.find_node(node))
                .and_then(|n| match n.kind() {
                    PaneRef::Tabs { panels, .. } => self
                        .peers
                        .iter()
                        .skip(self.slot.index + 1)
                        .find_map(|p| panels.iter().position(|held| held == p))
                        .or_else(|| {
                            self.peers.iter().take(self.slot.index).rev().find_map(|p| {
                                panels.iter().position(|held| held == p).map(|ix| ix + 1)
                            })
                        }),
                    _ => None,
                });
            Some(InsertTarget::Tabs {
                node,
                ix: Some(ix.unwrap_or(self.slot.index)),
                activate: true,
            })
        } else {
            split
        };
        let previous = tree.and_then(|t| t.panels().find(|&p| super::locations::selected(area, p)));
        area.set_zoomed_out(window, cx);
        area.add_panel_view(panel_handle(pane.clone()), region, None, window, cx);
        if let Some(target) = target {
            area.move_panel(id, target, window, cx);
            if let Some(prev) = previous {
                area.select_panel(prev, window, cx);
            }
        }
        if region != DockPlacement::Center && !area.is_dock_open(region) {
            area.toggle_dock(region, window, cx);
        }
        area.select_panel(id, window, cx);
    }
}
