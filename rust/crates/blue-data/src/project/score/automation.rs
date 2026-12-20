//! Layer memberships and their order share the same traversal as the Score keys.
use super::{Score, nodes::ScoreNodeKind};
use crate::project::{
    AutomationLayer, BlueData, EditError, LayerKey, ProjectDocument,
    editing::{identity::Kind, target_key},
};
use std::{ops::ControlFlow, sync::Arc};

// Match the base-sensitive English reference collation on printable ASCII IDs.
// A legacy list with other characters stays in source order and is read-only.
pub(in crate::project) fn sort_ids(ids: &mut [String]) {
    if !sortable(ids) {
        return;
    }
    const ORDER: &[u8] = br##" _-,;:!?.'"()[]{}@*/\&#%`^+<=>|~$"##;
    ids.sort_by_cached_key(|id| {
        id.bytes()
            .map(|b| {
                ORDER
                    .iter()
                    .position(|c| *c == b)
                    .map_or(b.to_ascii_lowercase(), |p| p as u8)
            })
            .collect::<Vec<_>>()
    });
}

pub(in crate::project) fn sortable(ids: &[String]) -> bool {
    ids.len() < 2
        || ids
            .iter()
            .all(|id| id.bytes().all(|b| b.is_ascii_graphic() || b == b' '))
}

impl ProjectDocument {
    pub(in crate::project) fn automation_layers(&self) -> Vec<AutomationLayer> {
        let Some(project) = self.project() else {
            return vec![];
        };
        let document = Arc::from(self.document.as_str());
        let mut layers = vec![];
        let _: ControlFlow<()> = project.score.visit_keyed_nodes(&self.identities, |n| {
            if let ScoreNodeKind::Layer(layer) = n.node.0 {
                layers.push(AutomationLayer {
                    id: LayerKey::new(&document, n.key).to_opaque_id(),
                    track: layer.id.is_some(),
                    ids: layer.automation_ids.clone(),
                    selected: layer.automation_selection,
                });
            }
            ControlFlow::Continue(())
        });
        layers
    }

    pub(in crate::project) fn set_automation_layer(
        &self,
        score: &mut Score,
        row: &AutomationLayer,
    ) -> Result<(), EditError> {
        let key = row
            .id
            .strip_prefix("layer:")
            .and_then(|id| target_key(&self.document, id))
            .ok_or(EditError::InvalidLayerTarget)?;
        let path = self
            .identities
            .score_path(key, Kind::Layer)
            .ok_or(EditError::MissingLayerTarget)?;
        let layer = score.sound_layer_mut(&path)?;
        layer.automation_ids.clone_from(&row.ids);
        layer.automation_selection = row.selected;
        Ok(())
    }
}

impl BlueData {
    pub(in crate::project) fn other_automation_reference(&self, id: &str) -> bool {
        self.stored_score_roots().skip(self.score.group_nodes().len()).any(|root|{
            fn contains(n:super::nodes::ScoreNode<'_>,id:&str)->bool{
                matches!(n.0,ScoreNodeKind::Layer(layer) if layer.automation_ids.iter().any(|x|x==id)) || n.children().any(|c|contains(c,id))
            }
            contains(root,id)
        })
    }
}
