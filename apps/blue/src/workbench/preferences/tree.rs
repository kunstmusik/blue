//! Saved dock shape uses stable panel names and unzoomed split sizes.
use super::retired_panel;
use crate::workbench::{Pane, registry::PanelKey};
use gpui_kit::{
    App, Entity,
    component::dock::{
        DockArea, DockAreaState, DockLayout, DockPlacement, PanelInfo, PanelState, panel_handle,
    },
    px,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// Allow room for the center wrapper and nested splits, but bound the
// recursion on malformed preferences.
const MAX_DEPTH: usize = 16;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::workbench) enum SplitAxis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(in crate::workbench) enum Node {
    Tabs {
        panels: Vec<String>,
        active: usize,
    },
    Split {
        axis: SplitAxis,
        children: Vec<Node>,
        sizes: Vec<f32>,
    },
}

impl Node {
    pub(in crate::workbench) fn active_key(&self) -> Option<&str> {
        match self {
            Self::Tabs { panels, active } => panels.get(*active).map(String::as_str),
            Self::Split { children, .. } => children.first()?.active_key(),
        }
    }

    pub(in crate::workbench) fn capture(
        area: &DockArea,
        edge: DockPlacement,
        scale: f32,
        cx: &App,
    ) -> Option<Self> {
        if !positive(scale) {
            return None;
        }
        area.layout(edge)?.panels().next()?;
        // Kit resolves split sizes from its measurements before dumping.
        // Read the value form without using the global panel factory to load it.
        Self::capture_region(&area.dump(cx), edge, scale)
    }

    pub(super) fn capture_region(
        state: &DockAreaState,
        edge: DockPlacement,
        scale: f32,
    ) -> Option<Self> {
        let root = match edge {
            DockPlacement::Center => &state.center,
            DockPlacement::Left => state.left_dock.as_ref()?.panel(),
            DockPlacement::Right => state.right_dock.as_ref()?.panel(),
            DockPlacement::Bottom => state.bottom_dock.as_ref()?.panel(),
        };
        let node = Self::capture_node(root, scale, 0).ok()??;
        node.keys()?;
        Some(node)
    }

    fn capture_node(state: &PanelState, scale: f32, depth: usize) -> Result<Option<Self>, ()> {
        if depth > MAX_DEPTH {
            return Err(());
        }
        match &state.info {
            PanelInfo::Tabs { active_index } => {
                if state.children.is_empty() {
                    return Ok(None);
                }
                if *active_index >= state.children.len()
                    || state.children.iter().any(|child| {
                        !child.children.is_empty() || !matches!(child.info, PanelInfo::Panel(_))
                    })
                {
                    return Err(());
                }
                let panels = state
                    .children
                    .iter()
                    .map(|leaf| leaf.panel_name.clone())
                    .collect();
                Ok(Some(Self::Tabs {
                    panels,
                    active: *active_index,
                }))
            }
            PanelInfo::Stack { axis, sizes } => {
                let axis = match axis {
                    0 => SplitAxis::Horizontal,
                    1 => SplitAxis::Vertical,
                    _ => return Err(()),
                };
                if sizes.len() != state.children.len() {
                    return Err(());
                }
                let mut children = Vec::new();
                let mut extents = Vec::new();
                for (child, size) in state.children.iter().zip(sizes) {
                    if let Some(child) = Self::capture_node(child, scale, depth + 1)? {
                        children.push(child);
                        extents.push(f32::from(*size) / scale);
                    }
                }
                match children.len() {
                    0 | 1 => Ok(children.pop()),
                    _ => Ok(Some(Self::Split {
                        axis,
                        children,
                        sizes: extents,
                    })),
                }
            }
            PanelInfo::Panel(_) => Err(()),
        }
    }

    /// Stable panel names in depth-first tab order, after validating the tree.
    pub(in crate::workbench) fn keys(&self) -> Option<Vec<String>> {
        let mut keys = Vec::new();
        self.collect_keys(0, &mut keys, false).then_some(keys)
    }

    pub(super) fn contains_panel(&self, name: &str) -> bool {
        match self {
            Self::Tabs { panels, .. } => panels.iter().any(|panel| panel == name),
            Self::Split { children, .. } => children.iter().any(|child| child.contains_panel(name)),
        }
    }

    pub(super) fn append_tab(&mut self, name: &str) -> Result<(), ()> {
        match self {
            Self::Tabs { panels, .. } => panels.push(name.into()),
            Self::Split { children, .. } => children.first_mut().ok_or(())?.append_tab(name)?,
        }
        Ok(())
    }

    pub(super) fn without_retired_panels(self) -> Result<Option<Self>, ()> {
        let mut keys = Vec::new();
        if !self.collect_keys(0, &mut keys, true) {
            return Err(());
        }
        if keys.iter().any(|key| retired_panel(key)) {
            Ok(self.prune_retired_panels())
        } else {
            Ok(Some(self))
        }
    }

    fn prune_retired_panels(self) -> Option<Self> {
        match self {
            Self::Tabs { mut panels, active } => {
                let next = panels[..active]
                    .iter()
                    .filter(|name| !retired_panel(name))
                    .count();
                panels.retain(|name| !retired_panel(name));
                let last = panels.len().checked_sub(1)?;
                Some(Self::Tabs {
                    panels,
                    active: next.min(last),
                })
            }
            Self::Split {
                axis,
                children,
                sizes,
            } => {
                let (mut children, sizes): (Vec<_>, Vec<_>) = children
                    .into_iter()
                    .zip(sizes)
                    .filter_map(|(child, size)| Some((child.prune_retired_panels()?, size)))
                    .unzip();
                match children.len() {
                    0 | 1 => children.pop(),
                    _ => Some(Self::Split {
                        axis,
                        children,
                        sizes,
                    }),
                }
            }
        }
    }

    fn collect_keys(&self, depth: usize, keys: &mut Vec<String>, allow_retired: bool) -> bool {
        if depth > MAX_DEPTH {
            return false;
        }
        match self {
            Self::Tabs { panels, active } => {
                if *active >= panels.len() {
                    return false;
                }
                for name in panels {
                    if (!(allow_retired && retired_panel(name))
                        && !PanelKey::ALL.iter().any(|key| key.name() == name))
                        || keys.contains(name)
                    {
                        return false;
                    }
                    keys.push(name.clone());
                }
                true
            }
            Self::Split {
                children, sizes, ..
            } => {
                !children.is_empty()
                    && children.len() == sizes.len()
                    && sizes.iter().copied().all(positive)
                    && sizes.iter().sum::<f32>().is_finite()
                    && children
                        .iter()
                        .all(|child| child.collect_keys(depth + 1, keys, allow_retired))
            }
        }
    }

    pub(in crate::workbench) fn build(
        &self,
        panes: &HashMap<String, Entity<Pane>>,
        scale: f32,
        cx: &App,
    ) -> Option<DockLayout> {
        if !positive(scale) {
            return None;
        }
        self.keys()?;
        self.build_node(panes, scale, cx)
    }

    fn build_node(
        &self,
        panes: &HashMap<String, Entity<Pane>>,
        scale: f32,
        cx: &App,
    ) -> Option<DockLayout> {
        match self {
            Self::Tabs { panels, active } => {
                let mut layout = DockLayout::tabs().active_index(*active);
                for name in panels {
                    let pane = panes.get(name)?;
                    if pane.read(cx).key.name() != name {
                        return None;
                    }
                    layout = layout.panel_view(panel_handle(pane.clone()), cx);
                }
                Some(layout)
            }
            Self::Split {
                axis,
                children,
                sizes,
            } => {
                if let [child] = children.as_slice() {
                    return child.build_node(panes, scale, cx);
                }
                if !(sizes.iter().sum::<f32>() * scale).is_finite() {
                    return None;
                }
                let mut layout = match axis {
                    SplitAxis::Horizontal => DockLayout::h_split(),
                    SplitAxis::Vertical => DockLayout::v_split(),
                };
                for (child, size) in children.iter().zip(sizes) {
                    let size = size * scale;
                    if !positive(size) {
                        return None;
                    }
                    layout = layout.child(child.build_node(panes, scale, cx)?, Some(px(size)));
                }
                Some(layout)
            }
        }
    }
}

fn positive(value: f32) -> bool {
    value.is_finite() && value > 0.
}

#[cfg(test)]
mod tests {
    use super::{Node, SplitAxis};
    use crate::{
        test_support::{TARGETS, open_score},
        workbench::registry::PanelKey,
    };
    use gpui_kit::{
        self as gpui, TestAppContext,
        component::dock::{DockPlacement, DockSkin, PaneRef, PanelId},
        px,
    };
    use std::collections::HashMap;

    fn tabs(keys: &[PanelKey], active: usize) -> Node {
        Node::Tabs {
            panels: keys.iter().map(|key| key.name().into()).collect(),
            active,
        }
    }

    fn split(children: Vec<Node>, sizes: Vec<f32>) -> Node {
        Node::Split {
            axis: SplitAxis::Vertical,
            children,
            sizes,
        }
    }

    #[test]
    fn invalid_tree_shapes_and_keys_are_rejected() {
        let score = tabs(&[PanelKey::Score], 0);
        let invalid = [
            tabs(&[], 0),
            tabs(&[PanelKey::Score], 1),
            tabs(&[PanelKey::Score, PanelKey::Score], 0),
            Node::Tabs {
                panels: vec!["Unknown".into()],
                active: 0,
            },
            split(vec![], vec![]),
            split(vec![score.clone(), score.clone()], vec![90., 120.]),
            split(vec![score.clone()], vec![]),
            split(vec![score.clone()], vec![-1.]),
            split(vec![score.clone()], vec![0.]),
            split(vec![score.clone()], vec![f32::INFINITY]),
            split(vec![score.clone()], vec![f32::NAN]),
            (0..=super::MAX_DEPTH).fold(score, |node, _| split(vec![node], vec![100.])),
        ];
        for node in invalid {
            assert_eq!(node.keys(), None, "{node:?}");
        }
        let wrong = r#"{"kind":"tabs","panels":["ScoreTopComponent"],"active":0,"other":12}"#;
        assert!(serde_json::from_str::<Node>(wrong).is_err());
    }

    #[test]
    fn retired_panels_prune_empty_splits_and_keep_surviving_order_and_selection() {
        let retired = |panels: &[&str], active| Node::Tabs {
            panels: panels.iter().map(|name| (*name).to_owned()).collect(),
            active,
        };
        let properties = PanelKey::ProjectProperties.name();
        let score = PanelKey::Score.name();
        let output = tabs(&[PanelKey::Output], 0);
        let legacy = split(
            vec![
                retired(&["Syntax"], 0),
                retired(&[score, "ProjectDetails", "GeneratedCsd", properties], 2),
                output.clone(),
            ],
            vec![100., 120., 180.],
        );
        assert_eq!(
            legacy.without_retired_panels(),
            Ok(Some(split(
                vec![
                    tabs(&[PanelKey::Score, PanelKey::ProjectProperties], 1),
                    output
                ],
                vec![120., 180.],
            )))
        );
        assert!(
            retired(&["ProjectDetails", "Unknown"], 0)
                .without_retired_panels()
                .is_err()
        );
        assert!(retired(&["Syntax"], 1).without_retired_panels().is_err());
    }

    #[gpui::test]
    fn capture_and_rebuild_keep_entities_order_active_tab_and_scaled_sizes(
        cx: &mut TestAppContext,
    ) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        view.update(|window, cx| {
            let keys = [PanelKey::Orchestra, PanelKey::Opcodes, PanelKey::Properties];
            let panes: HashMap<_, _> = keys
                .iter()
                .map(|key| {
                    (
                        key.name().into(),
                        shell.read(cx).pane_for(*key, cx).unwrap(),
                    )
                })
                .collect();
            let node = split(
                vec![tabs(&keys[..2], 1), tabs(&keys[2..], 0)],
                vec![120., 180.],
            );
            let saved = serde_json::to_string(&node).unwrap();
            let saved: Node = serde_json::from_str(&saved).unwrap();
            assert_eq!(saved, node);
            assert_eq!(saved.keys().unwrap(), keys.map(|key| key.name().to_owned()));
            assert!(saved.build(&HashMap::new(), 2., cx).is_none());
            assert!(saved.build(&panes, f32::NAN, cx).is_none());

            // An undrawn area retains the supplied split sizes, even when
            // the displayed workbench's viewport is a different size.
            let (area, _) = DockSkin::dock_area("layout-tree-test", None, window, cx);
            let wrapper = split(vec![saved], vec![1.]);
            let layout = wrapper.build(&panes, 2., cx).unwrap();
            area.update(cx, |area, cx| {
                area.set_dock(DockPlacement::Left, layout, window, cx);
            });
            let area = area.read(cx);
            let tree = area.layout(DockPlacement::Left).unwrap();
            let PaneRef::Split {
                children, sizes, ..
            } = tree.root().kind()
            else {
                panic!("Expected the original split");
            };
            assert_eq!(sizes, [Some(px(240.)), Some(px(360.))]);
            let PaneRef::Tabs { panels, active_ix } = children[0].kind() else {
                panic!("Expected the original tab group");
            };
            let ids = keys[..2]
                .iter()
                .map(|key| PanelId::from(panes[key.name()].entity_id()))
                .collect::<Vec<_>>();
            assert_eq!(panels, ids);
            assert_eq!(active_ix, 1);
            assert_eq!(Node::capture(area, DockPlacement::Left, 2., cx), Some(node));
            assert_eq!(Node::capture(area, DockPlacement::Center, 2., cx), None);
        });
    }
}
