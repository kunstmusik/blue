//! Sparse edits to the Score's Pattern Layer Groups, independent of PatternObject.
use super::Patterns;
use crate::project::{
    ChangeKind, EditError,
    editing::{
        identity::{IdentityIndex, Kind, NodeId},
        target_key,
    },
    score::{
        Group, Score,
        layers::{LayerAction, LayerEdit, LayerValue},
        selection::parse_layer,
    },
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One MiB of binary XML text per newly extended row, in complete 16-cell blocks.
/// Existing longer rows stay readable and retain all cells beyond this limit.
pub const MAX_PATTERN_CELL_INDEX: u32 = (1 << 20) - 1;
/// Bounds domain work on a submitted edit. Wire decoding has already
/// materialized the named updates by the time this limit is checked.
pub const MAX_PATTERN_CELL_WRITES: usize = 65_536;
const MAX_AFFECTED_BYTES: usize = 16 * 1024 * 1024;

#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatternCellUpdate {
    pub layer: String,
    pub index: u32,
    pub active: bool,
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct CellSwap {
    key: NodeId,
    index: u32,
    active: bool,
}

pub(in crate::project::score) fn swap_pattern(
    score: &mut Score,
    index: &IdentityIndex,
    document: &str,
    target: &str,
    action: &mut LayerAction,
) -> Result<Option<ChangeKind>, EditError> {
    let key = target
        .strip_prefix("group:")
        .and_then(|id| target_key(document, id))
        .ok_or(EditError::InvalidGroupTarget)?;
    let path = index
        .score_path(key, Kind::Group)
        .ok_or(EditError::MissingGroupTarget)?;
    let Group::Patterns(group) = &mut score.groups[path[0]] else {
        return Err(EditError::InvalidGroupTarget);
    };
    let mut cells = BTreeMap::new();
    let mut add = |cell: CellSwap| -> Result<(), EditError> {
        let (owner, row) = index
            .layer_slot(cell.key)
            .ok_or(EditError::MissingLayerTarget)?;
        if owner != key {
            return Err(EditError::InvalidLayerTarget);
        }
        if cell.index > MAX_PATTERN_CELL_INDEX {
            return Err(EditError::PatternCellLimit);
        }
        cells.insert((row, cell.index), cell);
        Ok(())
    };
    match action {
        LayerAction::Edit(LayerEdit::SetPatternBeatsLength { length }) => {
            if !(1..=i64::from(i32::MAX)).contains(length) {
                return Err(EditError::InvalidPatternBeatsLength);
            }
            if group.length == *length {
                return Ok(None);
            }
            std::mem::swap(&mut group.length, length);
            return Ok(Some(ChangeKind::Layer));
        }
        LayerAction::Edit(LayerEdit::SetPatternCells { updates }) => {
            if updates.len() > MAX_PATTERN_CELL_WRITES {
                return Err(EditError::PatternCellLimit);
            }
            for update in updates {
                add(CellSwap {
                    key: parse_layer(document, &update.layer)?,
                    index: update.index,
                    active: update.active,
                })?;
            }
        }
        LayerAction::Restore(LayerValue::PatternCells(saved)) => {
            for cell in saved.drain(..) {
                add(cell)?;
            }
        }
        _ => unreachable!("only pattern layer edits reach this swap"),
    }
    let inverse = group.swap_cells(cells)?;
    if inverse.is_empty() {
        return Ok(None);
    }
    *action = LayerAction::Restore(LayerValue::PatternCells(inverse));
    Ok(Some(ChangeKind::Layer))
}

impl Patterns {
    fn swap_cells(
        &mut self,
        cells: BTreeMap<(usize, u32), CellSwap>,
    ) -> Result<Vec<CellSwap>, EditError> {
        // Last write wins. Discard unchanged cells, including clears beyond
        // storage, before planning a single allocation per changed row.
        let mut changes: Vec<_> = cells
            .into_iter()
            .filter_map(|((row, step), cell)| {
                let old = self.rows[row].steps.as_bytes().get(step as usize) == Some(&b'1');
                (old != cell.active).then_some((row, cell))
            })
            .collect();
        let mut remaining = MAX_AFFECTED_BYTES;
        for batch in changes.chunk_by(|a, b| a.0 == b.0) {
            let slot = batch[0].0;
            let last = batch.last().unwrap().1.index as usize;
            // The index check above bounds this arithmetic on wasm32 too.
            let capacity = self.rows[slot].steps.len().max((last / 16 + 1) * 16);
            remaining = remaining
                .checked_sub(capacity)
                .ok_or(EditError::PatternCellLimit)?;
        }
        for batch in changes.chunk_by_mut(|a, b| a.0 == b.0) {
            let row = &mut self.rows[batch[0].0];
            let mut bytes = std::mem::take(&mut row.steps).into_bytes();
            let last = batch.last().unwrap().1.index as usize;
            bytes.resize(bytes.len().max((last / 16 + 1) * 16), b'0');
            for (_, cell) in batch {
                bytes[cell.index as usize] = if cell.active { b'1' } else { b'0' };
                cell.active = !cell.active;
            }
            let end = bytes.iter().rposition(|&b| b == b'1').unwrap_or(0);
            let size = (end / 16 + 1) * 16;
            if size < bytes.len() {
                bytes.truncate(size);
                // Reuse space during ordinary painting, but release large
                // allocations when clearing or undoing a distant last cell.
                if bytes.capacity() > 4096 && bytes.capacity() > size * 2 {
                    bytes.shrink_to_fit();
                }
            }
            row.steps = String::from_utf8(bytes).expect("binary pattern cells");
        }
        Ok(changes.into_iter().map(|(_, cell)| cell).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{ProjectDocument, ProjectOperation};

    fn steps(doc: &ProjectDocument) -> &String {
        let Group::Patterns(group) = &doc.project().unwrap().score.groups[0] else {
            panic!("expected a pattern group");
        };
        &group.rows[0].steps
    }

    #[test]
    fn clearing_or_undoing_a_far_cell_releases_oversized_storage() {
        let mut doc = ProjectDocument::default();
        let xml = r#"<blueData version="2.10.1"><score><patternsLayerGroup><patternLayers>
            <patternLayer name="Pulse"><patternData>1</patternData></patternLayer>
        </patternLayers></patternsLayerGroup></score></blueData>"#;
        let report = doc.load_xml(xml, "cells.blue", "seed");
        assert!(report.ok, "{report:?}");
        let group = &doc.keyed_score_timeline()[0];
        let paint = |doc: &mut ProjectDocument, active| {
            let op = LayerEdit::SetPatternCells {
                updates: vec![PatternCellUpdate {
                    layer: group.layers[0].key.to_opaque_id(),
                    index: MAX_PATTERN_CELL_INDEX,
                    active,
                }],
            };
            let patch = doc.layer_patch(group.key.to_opaque_id(), op);
            doc.submit(ProjectOperation::Layer(patch)).unwrap().unwrap()
        };
        let change = paint(&mut doc, true);
        assert_eq!(steps(&doc).len(), MAX_PATTERN_CELL_INDEX as usize + 1);
        let undone = doc.replay(&change.inverse).unwrap();
        assert_eq!(steps(&doc), "1000000000000000");
        assert!(steps(&doc).capacity() <= 4096);
        doc.replay(&undone.inverse).unwrap();
        paint(&mut doc, false);
        assert_eq!(steps(&doc), "1000000000000000");
        assert!(steps(&doc).capacity() <= 4096);
    }
}
