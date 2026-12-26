//! Joint geometry for a single visible Multi Line surface.
use super::{
    nodes::ScoreNodeMut,
    placement::{
        Coordinate,
        edit::{checked_end, coordinate_at},
    },
    selection::{Surface, clipboard_fields as named_fields, layer_path, parse_layer},
};
use crate::{
    project::{
        AutomationEdit, ChangeKind, EditError, ProjectDocument,
        automation::{AutomationLocation, locate},
        operation::{named, named_patch},
    },
    time::TimeContext,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};

named_fields!(AutomationRangeLine {
    owner: String,
    id: String
});

named_fields!(AutomationRangeRow {
    layer: String,
    lines: Vec<AutomationRangeLine>
});

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "String")]
pub enum AutomationScaleEdge {
    Left,
    Right,
}

impl TryFrom<String> for AutomationScaleEdge {
    type Error = &'static str;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        match s.as_str() {
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            _ => Err("Expected left or right scale edge"),
        }
    }
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum AutomationRangeTransform {
    Move {
        delta: f64,
    },
    Scale {
        edge: AutomationScaleEdge,
        factor: f64,
    },
}

impl AutomationRangeTransform {
    pub fn label(self) -> &'static str {
        match self {
            Self::Move { .. } => "Move Automation and Placements",
            Self::Scale { .. } => "Scale Automation and Placements",
        }
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
pub struct AutomationRangePatch {
    pub document: String,
    pub revision: u32,
    pub start: f64,
    pub end: f64,
    pub rows: Vec<AutomationRangeRow>,
    /// Opaque ClipKey or PlacementKey IDs. Only explicitly captured items are transformed.
    pub placements: Vec<String>,
    pub transform: AutomationRangeTransform,
}

named_patch!(AutomationRangePatch {
    start: f64,
    end: f64,
    rows: Vec<AutomationRangeRow>,
    placements: Vec<String>,
    #[serde(deserialize_with = "named")]
    transform: AutomationRangeTransform
});

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AutomationRangePreview {
    pub start: f64,
    pub end: f64,
    pub lines: Vec<AutomationRangeLinePreview>,
    pub placements: Vec<AutomationRangePlacementPreview>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AutomationRangeLinePreview {
    pub layer: String,
    pub owner: String,
    pub id: String,
    pub points: Vec<(f64, f64)>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationRangePlacementPreview {
    pub target: String,
    pub start_beat: f64,
    pub duration_beats: f64,
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum AutomationRangeAction {
    Edit(AutomationRangePatch),
    History(AutomationRangeHistory),
}

#[derive(Retained, Clone, Debug, Default)]
pub(in crate::project) struct AutomationRangeHistory {
    lines: Vec<LineChange>,
    placements: Vec<PlacementChange>,
}

#[derive(Retained, Clone, Debug)]
struct LineChange {
    line: AutomationRangeLine,
    points: Vec<(f64, f64)>,
}

#[derive(Retained, Clone, Debug)]
struct PlacementChange {
    target: String,
    bounds: Bounds,
}

#[derive(Retained, Clone, Copy, Debug, PartialEq)]
struct Bounds {
    start: Coordinate,
    duration: Coordinate,
}

#[derive(Clone, Copy)]
enum Geometry {
    Move { delta: f64 },
    Scale { anchor: f64, factor: f64 },
}

impl Geometry {
    fn at(self, beat: f64) -> f64 {
        match self {
            Self::Move { delta } => beat + delta,
            Self::Scale { factor: 1.0, .. } => beat,
            Self::Scale { anchor, factor } => (anchor + (beat - anchor) * factor).max(0.),
        }
    }

    fn line_edit(self, line: &AutomationRangeLine, start: f64, end: f64) -> AutomationEdit {
        let AutomationRangeLine { owner, id } = line.clone();
        match self {
            Self::Move { delta } => AutomationEdit::MoveRange {
                owner,
                id,
                start,
                end,
                delta,
            },
            Self::Scale { anchor, factor } => AutomationEdit::ScaleRange {
                owner,
                id,
                start,
                end,
                anchor,
                factor,
            },
        }
    }
}

struct LocatedPlacement {
    path: Vec<usize>,
    is_clip: bool,
    bounds: Bounds,
}

impl ProjectDocument {
    pub fn automation_range_patch(
        &self,
        start: f64,
        end: f64,
        rows: Vec<AutomationRangeRow>,
        placements: Vec<String>,
        transform: AutomationRangeTransform,
    ) -> AutomationRangePatch {
        AutomationRangePatch {
            document: self.document.clone(),
            revision: self.revision,
            start,
            end,
            rows,
            placements,
            transform,
        }
    }

    /// Check every captured target before preparing detached geometry.
    pub fn preview_automation_range(
        &self,
        patch: &AutomationRangePatch,
    ) -> Result<AutomationRangePreview, EditError> {
        self.checked_revision(&patch.document, Some(patch.revision))?;
        self.prepare_automation_range(patch)
            .map(|(preview, _)| preview)
    }

    fn automation_range_placement(&self, target: &str) -> Result<LocatedPlacement, EditError> {
        let score = &self.project().ok_or(EditError::NoProject)?.score;
        let is_clip = target.starts_with("clip:");
        let path;
        let bounds = if is_clip {
            (_, path) = self.placed_clip_address(target)?;
            let clip = score
                .placed_clip(&path)
                .ok_or(EditError::MissingClipTarget)?;
            let (start, duration) = clip.authored_placement();
            Bounds {
                start: Coordinate::from_authored(start, false, &score.context)
                    .map_err(|_| EditError::InvalidPlacementBounds)?,
                duration: Coordinate::from_authored(duration, true, &score.context)
                    .map_err(|_| EditError::InvalidPlacementBounds)?,
            }
        } else {
            path = self.placed_object_path(
                target,
                EditError::InvalidScoreTarget,
                EditError::MissingScoreTarget,
                EditError::PatternPlacement,
            )?;
            let fields = &score
                .placed_object(&path)
                .ok_or(EditError::MissingScoreTarget)?
                .basic;
            Bounds {
                start: fields.start,
                duration: fields.duration,
            }
        };
        Ok(LocatedPlacement {
            path,
            is_clip,
            bounds,
        })
    }

    fn prepare_automation_range(
        &self,
        patch: &AutomationRangePatch,
    ) -> Result<(AutomationRangePreview, AutomationRangeHistory), EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let score = &project.score;
        let context = &score.context;
        let (start, end) = (patch.start, patch.end);
        checked_end(start, end - start, context)?;
        if !end.is_finite() {
            return Err(EditError::InvalidPlacementBounds);
        }

        let snapshot = self.automation_snapshot();
        let first = patch.rows.first().ok_or(EditError::EmptyScoreSelection)?;
        let surface =
            Surface::for_layer(&self.identities, parse_layer(&self.document, &first.layer)?)?;
        let mut row_paths = HashSet::new();
        let mut rows = Vec::with_capacity(patch.rows.len());
        for row in &patch.rows {
            let layer = parse_layer(&self.document, &row.layer)?;
            surface.row(layer)?;
            let path = layer_path(&self.identities, layer)?;
            if !row_paths.insert(path) {
                return Err(EditError::DuplicateScoreTarget);
            }
            let layer = snapshot
                .layers
                .iter()
                .find(|l| l.id == row.layer)
                .ok_or(EditError::MissingLayerTarget)?;
            rows.push((row, layer));
        }

        let mut earliest = start;
        let mut items = Vec::with_capacity(patch.placements.len());
        let mut seen = HashSet::new();
        for target in &patch.placements {
            if !seen.insert(target) {
                return Err(EditError::DuplicateScoreTarget);
            }
            let item = self.automation_range_placement(target)?;
            let layer_path = item.path.split_last().expect("placed target has a row").1;
            if !row_paths.contains(layer_path) {
                return Err(EditError::MissingLayerTarget);
            }
            let item_start = item.bounds.start.beats;
            let item_end = checked_end(item_start, item.bounds.duration.beats, context)?;
            if item_start >= end
                || item_end <= start
                || matches!(patch.transform, AutomationRangeTransform::Scale { .. })
                    && (item_start < start || item_end > end)
            {
                return Err(EditError::InvalidPlacementBounds);
            }
            earliest = earliest.min(item_start);
            items.push((target, item, item_end));
        }

        let geometry = match patch.transform {
            AutomationRangeTransform::Move { delta } if delta.is_finite() => Geometry::Move {
                delta: delta.max(-earliest),
            },
            AutomationRangeTransform::Scale { edge, factor }
                if factor.is_finite() && factor > 0. =>
            {
                let anchor = match edge {
                    // Reject a real negative destination before allowing the
                    // rounded multiply at the exact left limit to clamp to zero.
                    AutomationScaleEdge::Left if factor > end / (end - start) => {
                        return Err(EditError::InvalidPlacementBounds);
                    }
                    AutomationScaleEdge::Left => end,
                    AutomationScaleEdge::Right => start,
                };
                Geometry::Scale { anchor, factor }
            }
            _ => return Err(EditError::InvalidPlacementBounds),
        };
        let moved_start = geometry.at(start);
        let moved_end = geometry.at(end);
        checked_end(moved_start, moved_end - moved_start, context)?;
        let mut preview = AutomationRangePreview {
            start: moved_start,
            end: moved_end,
            lines: vec![],
            placements: Vec::with_capacity(items.len()),
        };
        let mut changes = AutomationRangeHistory::default();
        for (target, item, item_end) in items {
            let mut bounds = transform_placement(item.bounds, item_end, geometry, context)?;
            if item.is_clip {
                let clip = score
                    .placed_clip(&item.path)
                    .ok_or(EditError::MissingClipTarget)?;
                let duration = clip
                    .normalize_placement_duration(bounds.duration.authored)
                    .ok_or(EditError::InvalidPlacementBounds)?;
                bounds.duration = Coordinate::from_authored(duration, true, context)
                    .map_err(|_| EditError::InvalidPlacementBounds)?;
                checked_end(bounds.start.beats, bounds.duration.beats, context)?;
            }
            if bounds != item.bounds {
                changes.placements.push(PlacementChange {
                    target: target.clone(),
                    bounds,
                });
            }
            preview.placements.push(AutomationRangePlacementPreview {
                target: target.clone(),
                start_beat: bounds.start.beats,
                duration_beats: bounds.duration.beats,
            });
        }
        let mut seen_lines = HashSet::new();
        for (row, layer) in rows {
            for line in &row.lines {
                if !seen_lines.insert(&line.id) {
                    return Err(EditError::DuplicateScoreTarget);
                }
                let parameter =
                    snapshot.assigned_parameter(layer, &line.owner, &line.id, project)?;
                let points = parameter.preview_points(&geometry.line_edit(line, start, end))?;
                if points != parameter.points {
                    changes.lines.push(LineChange {
                        line: line.clone(),
                        points: points.clone(),
                    });
                }
                preview.lines.push(AutomationRangeLinePreview {
                    layer: row.layer.clone(),
                    owner: line.owner.clone(),
                    id: line.id.clone(),
                    points,
                });
            }
        }
        Ok((preview, changes))
    }

    pub(in crate::project) fn swap_automation_range(
        &mut self,
        action: &mut AutomationRangeAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let changes = match action {
            AutomationRangeAction::Edit(patch) => self.prepare_automation_range(patch)?.1,
            AutomationRangeAction::History(changes) => std::mem::take(changes),
        };
        let points = !changes.lines.is_empty();
        let placements = !changes.placements.is_empty();
        if !points && !placements {
            return Ok(None);
        }
        let project = self.project().ok_or(EditError::NoProject)?;
        let document = Arc::from(self.document.as_str());
        let locations: Vec<AutomationLocation> = changes
            .lines
            .iter()
            .map(|change| {
                locate(
                    project,
                    &self.identities,
                    &document,
                    &change.line.owner,
                    &change.line.id,
                )
            })
            .collect::<Result<_, _>>()?;
        let located = changes
            .placements
            .iter()
            .map(|p| self.automation_range_placement(&p.target))
            .collect::<Result<Vec<_>, _>>()?;

        // All mutable slots were resolved against this exact model. Neither
        // coordinate writes nor replacing points can change those slots.
        let model = self
            .current
            .as_mut()
            .expect("all resolved targets belong to this project");
        let mut inverse = changes;
        for (change, location) in inverse.lines.iter_mut().zip(locations) {
            let control = location.automation_mut(model).expect("resolved parameter");
            std::mem::swap(&mut control.points, &mut change.points);
        }
        for (change, item) in inverse.placements.iter_mut().zip(located) {
            let Bounds { start, duration } = change.bounds;
            if item.is_clip {
                model
                    .score
                    .placed_clip_mut(&item.path)
                    .expect("resolved clip")
                    .set_placement(start.authored, duration.authored);
            } else if let Some(ScoreNodeMut::Placement(object)) = model.score.node_mut(&item.path) {
                object.basic.start = start;
                object.basic.duration = duration;
            } else {
                unreachable!("resolved SoundObject");
            }
            change.bounds = item.bounds;
        }
        *action = AutomationRangeAction::History(inverse);
        Ok(Some(ChangeKind::AutomationRange { points, placements }))
    }
}

fn transform_placement(
    before: Bounds,
    end: f64,
    geometry: Geometry,
    context: &TimeContext,
) -> Result<Bounds, EditError> {
    // The authored start may snap to a frame or BBF tick. Scale both
    // endpoints in continuous beat space before converting either one.
    let moved_start = geometry.at(before.start.beats);
    let start = coordinate_at(before.start, moved_start, false, context)?;
    let duration = match geometry {
        Geometry::Move { .. } | Geometry::Scale { factor: 1.0, .. } => before.duration,
        Geometry::Scale { .. } => coordinate_at(
            before.duration,
            geometry.at(end) - moved_start,
            true,
            context,
        )?,
    };
    checked_end(start.beats, duration.beats, context)?;
    Ok(Bounds { start, duration })
}
