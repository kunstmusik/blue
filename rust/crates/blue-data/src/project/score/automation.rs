//! Layer memberships and their order share the same traversal as the Score keys.
use super::{Content, Group, Object, Score, SoundLayer, nodes::ScoreNodeKind};
use crate::project::{
    AutomationLayer, BlueData, EditError, LayerKey, ProjectDocument,
    editing::{identity::Kind, target_key},
};
use std::{collections::HashSet, ops::ControlFlow, sync::Arc};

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

/// Line lists and selections of stored layers, addressed in traversal order.
#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct LayerLines(Vec<(usize, Vec<String>, i64)>);

impl BlueData {
    /// Take the lines for these parameters off every stored layer.
    pub(in crate::project) fn strip_automation_lines(
        &mut self,
        ids: &HashSet<String>,
    ) -> LayerLines {
        let mut saved = vec![];
        let mut slot = 0;
        self.visit_stored_layers_mut(&mut |layer| {
            if layer.automation_ids.iter().any(|id| ids.contains(id)) {
                saved.push((
                    slot,
                    layer.automation_ids.clone(),
                    layer.automation_selection,
                ));
                // Keep the selection on its line, or move it to the one before.
                let selected = layer.automation_selection;
                let before = layer
                    .automation_ids
                    .iter()
                    .take(usize::try_from(selected).map_or(0, |i| i + 1))
                    .filter(|id| ids.contains(*id))
                    .count();
                layer.automation_ids.retain(|id| !ids.contains(id));
                layer.automation_selection =
                    (selected - before as i64).max(if layer.automation_ids.is_empty() {
                        -1
                    } else {
                        0
                    });
            }
            slot += 1;
        });
        LayerLines(saved)
    }

    /// Exchange saved line lists with the current ones.
    pub(in crate::project) fn swap_automation_lines(&mut self, lines: &mut LayerLines) {
        let mut rows = lines.0.iter_mut().peekable();
        let mut slot = 0;
        self.visit_stored_layers_mut(&mut |layer| {
            if let Some((_, ids, selected)) = rows.next_if(|row| row.0 == slot) {
                std::mem::swap(&mut layer.automation_ids, ids);
                std::mem::swap(&mut layer.automation_selection, selected);
            }
            slot += 1;
        });
    }

    fn visit_stored_layers_mut(&mut self, visit: &mut impl FnMut(&mut SoundLayer)) {
        fn object(value: &mut Object, visit: &mut impl FnMut(&mut SoundLayer)) {
            match &mut value.content {
                Content::Poly(poly) => layers(&mut poly.layers, visit),
                Content::Frozen {
                    original: Some(original),
                    ..
                } => object(original, visit),
                _ => {}
            }
        }
        fn layers(rows: &mut [SoundLayer], visit: &mut impl FnMut(&mut SoundLayer)) {
            for layer in rows {
                visit(layer);
                for value in &mut layer.objects {
                    object(value, visit);
                }
            }
        }
        for group in &mut self.score.groups {
            match group {
                Group::Poly(root) => object(root, visit),
                Group::Tracks { layers: rows, .. } => layers(rows, visit),
                Group::Patterns(patterns) => {
                    for row in &mut patterns.rows {
                        object(&mut row.object, visit);
                    }
                }
            }
        }
        for (_, value) in &mut self.score.library {
            object(value, visit);
        }
        for value in self.live.sounds_mut() {
            object(value, visit);
        }
        for value in self.clips.iter_mut().flat_map(|clips| clips.sounds_mut()) {
            object(value, visit);
        }
    }
}
