//! Grid views and reversible row and step edits for placed PatternObjects.
use super::{
    Content, Group,
    nodes::{ScoreNodeKind, ScoreNodeMut},
};
use crate::project::{
    ChangeKind, EditError, PlacementKey, ProjectDocument,
    editing::{identity::Kind, target_key},
    operation::{named, named_patch},
    valid_text,
};
use serde::{Deserialize, Deserializer, Serialize};
use std::{ops::ControlFlow, sync::Arc};

/// A direct PatternObject placement in score order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PatternGridTarget {
    pub id: String,
    pub name: String,
}

/// Detached PatternObject data. The opaque ID addresses the placement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PatternGridProjection {
    pub id: String,
    pub beats: usize,
    pub subdivisions: usize,
    pub rows: Vec<PatternRowProjection>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PatternRowProjection {
    pub name: String,
    pub score: String,
    pub muted: bool,
    pub solo: bool,
    /// One ASCII digit per step, with `1` for enabled and `0` for disabled.
    pub steps: String,
}

/// Zero-based row and step indexes in the grid at the patch revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct PatternCell {
    pub row: usize,
    pub step: usize,
}

impl<'de> Deserialize<'de> for PatternCell {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            row: usize,
            step: usize,
        }
        let Fields { row, step } = named(d)?;
        Ok(Self { row, step })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum PatternGridEdit {
    SetSteps {
        cells: Vec<PatternCell>,
        enabled: bool,
    },
    SetRowMute {
        row: usize,
        muted: bool,
    },
    SetRowName {
        row: usize,
        name: String,
    },
    SetRowScore {
        row: usize,
        score: String,
    },
}

impl PatternGridEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::SetSteps { .. } => "Set Pattern Steps",
            Self::SetRowMute { muted: true, .. } => "Mute Pattern Row",
            Self::SetRowMute { muted: false, .. } => "Unmute Pattern Row",
            Self::SetRowName { .. } => "Rename Pattern Row",
            Self::SetRowScore { .. } => "Set Pattern Row Score",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PatternGridPatch {
    pub document: String,
    pub revision: u32,
    /// The opaque ID from the grid projection or the keyed timeline.
    pub target: String,
    pub op: PatternGridEdit,
}

named_patch! { PatternGridPatch {
    target: String,
    #[serde(deserialize_with = "named")]
    op: PatternGridEdit,
} }

impl ProjectDocument {
    pub fn pattern_grid_patch(&self, target: String, op: PatternGridEdit) -> PatternGridPatch {
        PatternGridPatch {
            document: self.document.clone(),
            revision: self.revision,
            target,
            op,
        }
    }

    pub fn pattern_grid(&self, target: &str) -> Result<PatternGridProjection, EditError> {
        let path = self.pattern_grid_path(target)?;
        let project = self.current.as_ref().ok_or(EditError::NoProject)?;
        let object = project
            .score
            .placed_object(&path)
            .ok_or(EditError::MissingPatternGridTarget)?;
        let Content::Pattern(grid) = &object.content else {
            return Err(EditError::UnsupportedPatternGridTarget);
        };
        Ok(PatternGridProjection {
            id: target.into(),
            beats: grid.beats,
            subdivisions: grid.subdivisions,
            rows: grid
                .rows
                .iter()
                .map(|row| PatternRowProjection {
                    name: row.name.clone(),
                    score: row.score.clone(),
                    muted: row.muted,
                    solo: row.solo,
                    steps: row.steps.clone(),
                })
                .collect(),
        })
    }

    pub fn pattern_grid_targets(&self) -> Vec<PatternGridTarget> {
        let Some(project) = self.project() else {
            return vec![];
        };
        let mut targets = vec![];
        let document = Arc::from(self.document.as_str());
        for group in project.score.keyed_groups(&self.identities) {
            if matches!(group.node.0, ScoreNodeKind::Group(Group::Patterns(_))) {
                continue;
            }
            let _: ControlFlow<()> = group.visit(&mut |node| {
                if let ScoreNodeKind::Placement(object) = node.node.0
                    && matches!(object.content, Content::Pattern(_))
                {
                    targets.push(PatternGridTarget {
                        id: PlacementKey::new(&document, node.key).to_opaque_id(),
                        name: object.basic.name.clone(),
                    });
                }
                ControlFlow::Continue(())
            });
        }
        targets
    }

    fn pattern_grid_path(&self, target: &str) -> Result<Vec<usize>, EditError> {
        let project = self.current.as_ref().ok_or(EditError::NoProject)?;
        let key = target
            .strip_prefix("placement:")
            .and_then(|id| target_key(&self.document, id))
            .ok_or(EditError::InvalidPatternGridTarget)?;
        let path = self
            .identities
            .score_path(key, Kind::Placement)
            .ok_or(EditError::MissingPatternGridTarget)?;
        if project.score.in_pattern_group(&path) {
            return Err(EditError::UnsupportedPatternGridTarget);
        }
        Ok(path)
    }

    pub(in crate::project) fn swap_pattern_grid(
        &mut self,
        target: &str,
        edit: &mut PatternGridEdit,
    ) -> Result<Option<ChangeKind>, EditError> {
        let path = self.pattern_grid_path(target)?;
        let score = &mut self.current.as_mut().ok_or(EditError::NoProject)?.score;
        let Some(ScoreNodeMut::Placement(object)) = score.node_mut(&path) else {
            return Err(EditError::MissingPatternGridTarget);
        };
        let Content::Pattern(grid) = &mut object.content else {
            return Err(EditError::UnsupportedPatternGridTarget);
        };

        match edit {
            PatternGridEdit::SetSteps { cells, enabled } => {
                cells.sort_unstable();
                cells.dedup();
                for cell in &*cells {
                    let row = grid.rows.get(cell.row).ok_or(EditError::PatternGridRow)?;
                    if cell.step >= row.steps.len() {
                        return Err(EditError::PatternGridStep);
                    }
                }
                let replacement = if *enabled { "1" } else { "0" };
                cells.retain(|cell| {
                    let steps = &mut grid.rows[cell.row].steps;
                    // The XML reader enforces ASCII binary digits, so a byte
                    // index is a valid string boundary.
                    let step = &steps[cell.step..=cell.step];
                    if step == replacement {
                        return false;
                    }
                    steps.replace_range(cell.step..=cell.step, replacement);
                    true
                });
                if cells.is_empty() {
                    return Ok(None);
                }
                // Every displaced cell contained the opposite of the new value.
                *enabled = !*enabled;
            }
            PatternGridEdit::SetRowMute { row, muted } => {
                let row = grid.rows.get_mut(*row).ok_or(EditError::PatternGridRow)?;
                if row.muted == *muted {
                    return Ok(None);
                }
                std::mem::swap(&mut row.muted, muted);
            }
            PatternGridEdit::SetRowName { row, name } => {
                let row = grid.rows.get_mut(*row).ok_or(EditError::PatternGridRow)?;
                return swap_row_text(&mut row.name, name);
            }
            PatternGridEdit::SetRowScore { row, score } => {
                let row = grid.rows.get_mut(*row).ok_or(EditError::PatternGridRow)?;
                // XML-safe source may be incomplete. The compiler reports
                // score errors when generating notes for an active row.
                return swap_row_text(&mut row.score, score);
            }
        }
        Ok(Some(ChangeKind::PatternGrid))
    }
}

fn swap_row_text(
    current: &mut String,
    replacement: &mut String,
) -> Result<Option<ChangeKind>, EditError> {
    if !valid_text(replacement) {
        return Err(EditError::InvalidProjectText);
    }
    if current == replacement {
        return Ok(None);
    }
    std::mem::swap(current, replacement);
    Ok(Some(ChangeKind::PatternGrid))
}
