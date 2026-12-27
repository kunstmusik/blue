//! Grid views and reversible row and step edits for placed and Pattern row source PatternObjects.
use super::{
    Content, Object,
    generators::{PatternGrid, Row},
    nodes::ScoreNodeMut,
};
use crate::project::{
    ChangeKind, EditError, ProjectDocument,
    operation::{named, named_patch},
    valid_text,
};
use serde::{Deserialize, Deserializer, Serialize};

/// A direct PatternObject placement in score order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PatternGridTarget {
    pub id: String,
    pub name: String,
}

/// Detached PatternObject data. The opaque ID identifies the object.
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
#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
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

#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    AddRow {},
    RemoveRow {
        row: usize,
    },
    /// Move to the final index in the authored list.
    MoveRow {
        row: usize,
        to: usize,
    },
    SetBeats {
        beats: usize,
    },
    SetSubdivisions {
        subdivisions: usize,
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
            Self::AddRow {} => "Add Pattern Row",
            Self::RemoveRow { .. } => "Remove Pattern Row",
            Self::MoveRow { .. } => "Move Pattern Row",
            Self::SetBeats { .. } => "Set Pattern Beats",
            Self::SetSubdivisions { .. } => "Set Pattern Subdivisions",
        }
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize)]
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

/// Both identities are required even when two rows have identical names.
#[derive(Retained, Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PatternSourceGridPatch {
    pub document: String,
    pub revision: u32,
    pub row: String,
    pub target: String,
    pub op: PatternGridEdit,
}

named_patch! { PatternSourceGridPatch {
    row: String,
    target: String,
    #[serde(deserialize_with = "named")]
    op: PatternGridEdit,
} }

/// A committed row-list change in the direction that was just applied.
/// Indices before and after the change let editors follow the selected row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternRowChange {
    Inserted { row: usize },
    Removed { row: usize },
    Moved { row: usize, to: usize },
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct PatternGridAction(Action);

impl PatternGridAction {
    pub(in crate::project) fn edit(&self) -> Option<&PatternGridEdit> {
        match &self.0 {
            Action::Edit(edit) => Some(edit),
            _ => None,
        }
    }
}

impl From<PatternGridEdit> for PatternGridAction {
    fn from(edit: PatternGridEdit) -> Self {
        Self(Action::Edit(edit))
    }
}

#[derive(Retained, Clone, Debug)]
enum Action {
    Edit(PatternGridEdit),
    RestoreRow { row: usize, value: Row },
    RestoreDimensions(GridDimensions),
}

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
        self.grid_projection(target, &self.pattern_grid_path(target)?)
    }

    pub fn pattern_source_grid_patch(
        &self,
        row: String,
        target: String,
        op: PatternGridEdit,
    ) -> PatternSourceGridPatch {
        PatternSourceGridPatch {
            document: self.document.clone(),
            revision: self.revision,
            row,
            target,
            op,
        }
    }

    pub fn pattern_source_grid(
        &self,
        row: &str,
        target: &str,
    ) -> Result<PatternGridProjection, EditError> {
        self.grid_projection(target, &self.pattern_source_path(row, target)?)
    }

    fn grid_projection(
        &self,
        target: &str,
        path: &[usize],
    ) -> Result<PatternGridProjection, EditError> {
        let project = self.current.as_ref().ok_or(EditError::NoProject)?;
        let object = project
            .score
            .placed_object(path)
            .ok_or(EditError::MissingPatternGridTarget)?;
        Self::direct_grid(target, object)
    }

    pub(in crate::project) fn direct_grid(
        target: &str,
        object: &Object,
    ) -> Result<PatternGridProjection, EditError> {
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
        self.placed_object_targets(|key, object| {
            matches!(object.content, Content::Pattern(_)).then(|| PatternGridTarget {
                id: key.to_opaque_id(),
                name: object.basic.name.clone(),
            })
        })
    }

    fn pattern_grid_path(&self, target: &str) -> Result<Vec<usize>, EditError> {
        self.placed_object_path(
            target,
            EditError::InvalidPatternGridTarget,
            EditError::MissingPatternGridTarget,
            EditError::UnsupportedPatternGridTarget,
        )
    }

    pub(in crate::project) fn swap_pattern_grid(
        &mut self,
        source_row: Option<&str>,
        target: &str,
        action: &mut PatternGridAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        use PatternGridEdit as Edit;

        let path = match source_row {
            Some(row) => self.pattern_source_path(row, target)?,
            None => self.pattern_grid_path(target)?,
        };
        let score = &mut self.current.as_mut().ok_or(EditError::NoProject)?.score;
        // Direct Pattern sources have a fixed shallow XML depth. Only
        // placed objects may be nested under arbitrarily many PolyObjects.
        let can_add = source_row.is_some()
            || !matches!(&action.0, Action::Edit(Edit::AddRow {}))
            || path
                .split_last()
                .is_some_and(|(_, parent)| score.accepts_phrase_depth(parent, 3));
        let Some(ScoreNodeMut::Placement(object)) = score.node_mut(&path) else {
            return Err(EditError::MissingPatternGridTarget);
        };
        Self::swap_direct_grid(object, target, action, can_add)
    }

    pub(in crate::project) fn swap_direct_grid(
        object: &mut Object,
        target: &str,
        action: &mut PatternGridAction,
        can_add: bool,
    ) -> Result<Option<ChangeKind>, EditError> {
        use PatternGridEdit as Edit;
        let Content::Pattern(grid) = &mut object.content else {
            return Err(EditError::UnsupportedPatternGridTarget);
        };

        let rows_changed = match &mut action.0 {
            Action::Edit(Edit::SetSteps { cells, enabled }) => {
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
                return Ok(Some(ChangeKind::PatternGrid));
            }
            Action::Edit(Edit::SetRowMute { row, muted }) => {
                let row = grid.rows.get_mut(*row).ok_or(EditError::PatternGridRow)?;
                if row.muted == *muted {
                    return Ok(None);
                }
                std::mem::swap(&mut row.muted, muted);
                return Ok(Some(ChangeKind::PatternGrid));
            }
            Action::Edit(Edit::SetRowName { row, name }) => {
                let row = grid.rows.get_mut(*row).ok_or(EditError::PatternGridRow)?;
                return swap_row_text(&mut row.name, name);
            }
            Action::Edit(Edit::SetRowScore { row, score }) => {
                let row = grid.rows.get_mut(*row).ok_or(EditError::PatternGridRow)?;
                // XML-safe source may be incomplete. The compiler reports
                // score errors when generating notes for an active row.
                return swap_row_text(&mut row.score, score);
            }
            Action::Edit(Edit::AddRow {}) => {
                if !can_add {
                    return Err(EditError::PatternGridXmlLimit);
                }
                let row = grid.rows.len();
                let steps = grid.checked_step_count(grid.beats, grid.subdivisions, row + 1)?;
                let value = Row {
                    name: "pattern".into(),
                    score: String::new(),
                    muted: false,
                    solo: false,
                    steps: resized_steps("", steps)?,
                };
                grid.rows
                    .try_reserve(1)
                    .map_err(|_| EditError::PatternGridLimit)?;
                grid.rows.push(value);
                action.0 = Action::Edit(Edit::RemoveRow { row });
                PatternRowChange::Inserted { row }
            }
            Action::Edit(Edit::RemoveRow { row }) => {
                let row = *row;
                if row >= grid.rows.len() {
                    return Err(EditError::PatternGridRow);
                }
                let value = grid.rows.remove(row);
                action.0 = Action::RestoreRow { row, value };
                PatternRowChange::Removed { row }
            }
            Action::Edit(Edit::MoveRow { row, to }) => {
                let (from, destination) = (*row, *to);
                if from.max(destination) >= grid.rows.len() {
                    return Err(EditError::PatternGridRow);
                }
                match from.cmp(&destination) {
                    std::cmp::Ordering::Less => grid.rows[from..=destination].rotate_left(1),
                    std::cmp::Ordering::Greater => grid.rows[destination..=from].rotate_right(1),
                    std::cmp::Ordering::Equal => return Ok(None),
                }
                std::mem::swap(row, to);
                PatternRowChange::Moved {
                    row: from,
                    to: destination,
                }
            }
            Action::Edit(Edit::SetBeats { beats }) => {
                let beats = authored_dimension(*beats)?;
                let subdivisions = grid.subdivisions;
                return resize_grid(grid, action, beats, subdivisions);
            }
            Action::Edit(Edit::SetSubdivisions { subdivisions }) => {
                let subdivisions = authored_dimension(*subdivisions)?;
                let beats = grid.beats;
                return resize_grid(grid, action, beats, subdivisions);
            }
            Action::RestoreRow { row, .. } => {
                let row = *row;
                grid.rows
                    .try_reserve(1)
                    .map_err(|_| EditError::PatternGridLimit)?;
                let inverse = Action::Edit(Edit::RemoveRow { row });
                let Action::RestoreRow { value, .. } = std::mem::replace(&mut action.0, inverse)
                else {
                    unreachable!("matched the stored row above");
                };
                grid.rows.insert(row, value);
                PatternRowChange::Inserted { row }
            }
            Action::RestoreDimensions(dimensions) => {
                dimensions.swap(grid);
                return Ok(Some(ChangeKind::PatternGrid));
            }
        };
        Ok(Some(ChangeKind::PatternRows {
            target: target.into(),
            change: rows_changed,
        }))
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

fn authored_dimension(value: usize) -> Result<usize, EditError> {
    (1..=64)
        .contains(&value)
        .then_some(value)
        .ok_or(EditError::PatternGridDimension)
}

// Cap growth in stored binary digits, counting one byte per step per row.
// Larger imported grids can still be reduced and their history revisited.
const MAX_EDITED_STEP_BYTES: usize = 16 * 1024 * 1024;

impl PatternGrid {
    fn checked_step_count(
        &self,
        beats: usize,
        subdivisions: usize,
        row_count: usize,
    ) -> Result<usize, EditError> {
        let steps = beats
            .checked_mul(subdivisions)
            .ok_or(EditError::PatternGridLimit)?;
        let proposed = steps
            .checked_mul(row_count)
            .ok_or(EditError::PatternGridLimit)?;
        if proposed > MAX_EDITED_STEP_BYTES {
            let previous = self.rows.first().map_or(0, |row| row.steps.len());
            let previous = previous
                .checked_mul(self.rows.len())
                .ok_or(EditError::PatternGridLimit)?;
            if proposed > previous {
                return Err(EditError::PatternGridLimit);
            }
        }
        Ok(steps)
    }
}

fn resized_steps(prefix: &str, steps: usize) -> Result<String, EditError> {
    let mut value = String::new();
    value
        .try_reserve_exact(steps)
        .map_err(|_| EditError::PatternGridLimit)?;
    // Loaded and authored step strings only contain ASCII binary digits.
    value.push_str(&prefix[..prefix.len().min(steps)]);
    value.extend(std::iter::repeat_n('0', steps - value.len()));
    Ok(value)
}

#[derive(Retained, Clone, Debug)]
struct GridDimensions {
    beats: usize,
    subdivisions: usize,
    steps: Vec<String>,
}

impl GridDimensions {
    fn swap(&mut self, grid: &mut PatternGrid) {
        std::mem::swap(&mut self.beats, &mut grid.beats);
        std::mem::swap(&mut self.subdivisions, &mut grid.subdivisions);
        for (row, steps) in grid.rows.iter_mut().zip(&mut self.steps) {
            std::mem::swap(&mut row.steps, steps);
        }
    }
}

fn resize_grid(
    grid: &mut PatternGrid,
    action: &mut PatternGridAction,
    beats: usize,
    subdivisions: usize,
) -> Result<Option<ChangeKind>, EditError> {
    if (beats, subdivisions) == (grid.beats, grid.subdivisions) {
        return Ok(None);
    }
    let steps = grid.checked_step_count(beats, subdivisions, grid.rows.len())?;
    let preserve_prefix = subdivisions == grid.subdivisions;
    let mut rows = Vec::new();
    rows.try_reserve_exact(grid.rows.len())
        .map_err(|_| EditError::PatternGridLimit)?;
    for row in &grid.rows {
        let prefix = if preserve_prefix { &row.steps } else { "" };
        rows.push(resized_steps(prefix, steps)?);
    }
    let mut dimensions = GridDimensions {
        beats,
        subdivisions,
        steps: rows,
    };
    dimensions.swap(grid);
    action.0 = Action::RestoreDimensions(dimensions);
    Ok(Some(ChangeKind::PatternGrid))
}
