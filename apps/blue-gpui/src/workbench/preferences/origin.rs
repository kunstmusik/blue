//! Persist references through the stable panel catalog. Missing groups get
//! a fresh local identity so separate minimized groups stay independent.
use super::{DockPlacement, HashMap, HashSet, Origin, PanelId, Slot, Workbench, retired_panel};
use gpui_kit::{
    App,
    component::{
        Placement,
        dock::{NodeId, PaneTree, RootKind},
    },
    px,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Return {
    pub(super) panel: String,
    pub(super) edge: DockPlacement,
    peers: Vec<String>,
    active: String,
    neighbor: Option<(String, Placement, Option<f32>)>,
}

impl Return {
    pub(super) fn remove_retired_panels(returns: &mut Vec<Self>) {
        returns.retain(|origin| !retired_panel(&origin.panel));
        for origin in returns {
            let fallback = origin
                .peers
                .iter()
                .position(|key| *key == origin.active && retired_panel(key))
                .map(|index| {
                    origin.peers[..index]
                        .iter()
                        .filter(|key| !retired_panel(key))
                        .count()
                });
            origin.peers.retain(|key| !retired_panel(key));
            if let Some(index) = fallback
                && let Some(active) = origin.peers.get(index).or_else(|| origin.peers.last())
            {
                origin.active = active.clone();
            }
            if origin
                .neighbor
                .as_ref()
                .is_some_and(|(key, _, _)| retired_panel(key))
            {
                origin.neighbor = None;
            }
        }
    }
}

pub(super) struct Catalog {
    names: HashMap<PanelId, String>,
    groups: HashMap<(DockPlacement, Vec<PanelId>), NodeId>,
}

impl Catalog {
    pub(super) fn new(shell: &Workbench, cx: &App) -> Self {
        Self {
            names: shell
                .panes()
                .map(|p| (p.entity_id().into(), p.read(cx).key.name().to_owned()))
                .collect(),
            groups: HashMap::new(),
        }
    }

    fn id(&self, key: &str) -> Option<PanelId> {
        self.names
            .iter()
            .find_map(|(id, name)| (name == key).then_some(*id))
    }

    pub(super) fn save(&self, origins: &[(PanelId, Origin)], scale: f32) -> Option<Vec<Return>> {
        let name = |id: &PanelId| self.names.get(id).cloned();
        origins
            .iter()
            .map(|(id, o)| {
                let neighbor = match o.neighbor {
                    Some((other, edge, size)) => {
                        Some((name(&other)?, edge, size.map(|n| f32::from(n) / scale)))
                    }
                    None => None,
                };
                Some(Return {
                    panel: name(id)?,
                    edge: o.slot.placement,
                    peers: o.peers.iter().map(name).collect::<Option<_>>()?,
                    active: name(&o.active)?,
                    neighbor,
                })
            })
            .collect()
    }

    pub(super) fn load(
        &mut self,
        saved: &[Return],
        scale: f32,
        seen: &mut HashSet<String>,
    ) -> Option<Vec<(PanelId, Origin)>> {
        saved
            .iter()
            .map(|s| {
                if !seen.insert(s.panel.clone()) || s.peers.len() > self.names.len() {
                    return None;
                }
                let id = self.id(&s.panel)?;
                let peers = s
                    .peers
                    .iter()
                    .map(|key| self.id(key))
                    .collect::<Option<Vec<_>>>()?;
                let active = self.id(&s.active)?;
                let index = peers.iter().position(|p| *p == id)?;
                if !peers.contains(&active)
                    || peers.iter().collect::<HashSet<_>>().len() != peers.len()
                {
                    return None;
                }
                let neighbor = match &s.neighbor {
                    None => None,
                    Some((other, side, extent)) => {
                        let peer = self.id(other)?;
                        if peer == id || extent.is_some_and(|e| !(0.0..=65536.).contains(&e)) {
                            return None;
                        }
                        Some((peer, *side, extent.map(|s| px(s * scale))))
                    }
                };
                let node = *self
                    .groups
                    .entry((s.edge, peers.clone()))
                    .or_insert_with(|| PaneTree::new(RootKind::Any).root().id());
                Some((
                    id,
                    Origin {
                        slot: Slot {
                            node,
                            placement: s.edge,
                            index,
                        },
                        active,
                        peers,
                        neighbor,
                    },
                ))
            })
            .collect()
    }
}
