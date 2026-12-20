//! Detached preparation and revision-bound publication for automation curves.
mod range;

use super::{
    Action, AutomationEdit, AutomationParameter, AutomationPatch, AutomationSnapshot, Invalid,
    owners,
};
use crate::project::{BlueData, ChangeKind, EditError, ProjectDocument, mixer::Resolution};
use std::sync::Arc;

type Point = (f64, f64);

impl AutomationEdit {
    pub(super) fn point_target(&self) -> Option<(&str, &str)> {
        match self {
            Self::InsertPoint { owner, id, .. }
            | Self::MovePoint { owner, id, .. }
            | Self::DeletePoint { owner, id, .. }
            | Self::MoveRange { owner, id, .. }
            | Self::ScaleRange { owner, id, .. }
            | Self::ShiftRangeValues { owner, id, .. } => Some((owner, id)),
            _ => None,
        }
    }
}

impl AutomationSnapshot {
    pub(super) fn point_parameter(
        &self,
        layer: &str,
        edit: &AutomationEdit,
        project: &BlueData,
    ) -> Result<&AutomationParameter, EditError> {
        let (owner, id) = edit.point_target().ok_or(Invalid)?;
        let layer = self
            .layers
            .iter()
            .find(|r| r.id == layer)
            .ok_or(EditError::MissingLayerTarget)?;
        let selected = usize::try_from(layer.selected)
            .ok()
            .and_then(|i| layer.ids.get(i));
        if selected.map(String::as_str) != Some(id) {
            return Err(Invalid);
        }
        self.assigned_parameter(layer, owner, id, project)
    }

    pub(in crate::project) fn assigned_parameter(
        &self,
        layer: &super::AutomationLayer,
        owner: &str,
        id: &str,
        project: &BlueData,
    ) -> Result<&AutomationParameter, EditError> {
        let param = &self.parameters[self.unique(id)?.ok_or(Invalid)?];
        let mut references = self.layers.iter().flat_map(|r| &r.ids).filter(|r| *r == id);
        if param.owner != owner
            || !layer.accepts(param)
            || !super::sortable(&layer.ids)
            || !layer.ids.iter().any(|assigned| assigned == id)
            || references.nth(1).is_some()
            || project.other_automation_reference(id)
        {
            return Err(Invalid);
        }
        Ok(param)
    }
}

impl ProjectDocument {
    /// Check the same target and prepare the same curve as submission, without publishing.
    pub fn preview_automation_points(
        &self,
        patch: &AutomationPatch,
    ) -> Result<Vec<Point>, EditError> {
        if patch.document != self.document {
            return Err(EditError::WrongDocument);
        }
        if patch.revision != self.revision {
            return Err(EditError::StaleRevision);
        }
        let project = self.project().ok_or(EditError::NoProject)?;
        self.automation_snapshot()
            .point_parameter(&patch.layer, &patch.op, project)?
            .preview_points(&patch.op)
    }

    pub(super) fn swap_automation_points(
        &mut self,
        parameter: &AutomationParameter,
        points: Vec<Point>,
        action: &mut Action,
    ) -> Result<Option<ChangeKind>, EditError> {
        if parameter.points == points {
            return Ok(None);
        }
        let mut next = self.current.as_ref().ok_or(EditError::NoProject)?.clone();
        let mut replacement = parameter.clone();
        replacement.points = points;
        owners::replace(
            &mut next,
            &self.identities,
            &Arc::from(self.document.as_str()),
            &replacement,
        )?;
        self.current = Some(next);
        *action = Action::RestorePoints {
            owner: parameter.owner.clone(),
            id: parameter.id.clone(),
            points: parameter.points.clone(),
        };
        Ok(Some(ChangeKind::Automation))
    }
}

impl AutomationParameter {
    /// Prepare a detached curve against the captured parameter's original point list.
    /// Use the document patch to revalidate the layer, owner and revision at publication.
    ///
    /// For an insertion capture the slot after equal-time points at pointer press.
    /// The subsequent drag stays in this slot even when it ends against a neighbor.
    pub fn preview_points(&self, edit: &AutomationEdit) -> Result<Vec<Point>, EditError> {
        if edit.point_target() != Some((self.owner.as_str(), self.id.as_str()))
            || !self.eligible
            || !self.min.is_finite()
            || !self.max.is_finite()
            || self.min > self.max
            || self
                .points
                .iter()
                .any(|p| !p.0.is_finite() || !p.1.is_finite())
            || self.points.windows(2).any(|pair| pair[0].0 > pair[1].0)
        {
            return Err(Invalid);
        }
        let resolution = Resolution::decimal(&self.resolution).ok_or(Invalid)?;
        let mut points = self.points.clone();
        use AutomationEdit::*;
        match *edit {
            InsertPoint {
                index, time, value, ..
            } => {
                finite(time)?;
                let time = if points.is_empty() && index == 0 {
                    0.
                } else if index == 0 || index > points.len() {
                    return Err(Invalid);
                } else {
                    // A captured insertion can land against a neighbor, but no
                    // original press can produce a slot inside an equal-time run.
                    if points
                        .get(index)
                        .is_some_and(|p| p.0 <= points[index - 1].0.max(0.))
                    {
                        return Err(Invalid);
                    }
                    drag_time(&points, index, index, time)?
                };
                points.insert(index, (time, self.author_value(&resolution, value)?));
            }
            MovePoint {
                index, time, value, ..
            } => {
                finite(time)?;
                let old = *points.get(index).ok_or(Invalid)?;
                let time = if index == 0 || time == old.0 {
                    old.0
                } else {
                    drag_time(&points, index, index + 1, time)?
                };
                let value = if value == old.1 {
                    old.1
                } else {
                    self.author_value(&resolution, value)?
                };
                points[index] = (time, value);
            }
            DeletePoint { index, .. } if index > 0 && index < points.len() => {
                points.remove(index);
            }
            MoveRange {
                start, end, delta, ..
            } => {
                finite(delta)?;
                return range::transform(self, &resolution, start, end, |x| x + delta);
            }
            ScaleRange {
                start,
                end,
                anchor,
                factor,
                ..
            } => {
                finite(anchor)?;
                if !factor.is_finite() || factor <= 0. || !(start..=end).contains(&anchor) {
                    return Err(Invalid);
                }
                if factor == 1. {
                    range::span(start, end)?;
                    return Ok(points);
                }
                return range::transform(self, &resolution, start, end, |x| {
                    anchor + (x - anchor) * factor
                });
            }
            ShiftRangeValues {
                start, end, delta, ..
            } => {
                let selected = range::span(start, end)?;
                finite(delta)?;
                if delta != 0. {
                    for (_, y) in points.iter_mut().filter(|p| selected.contains(&p.0)) {
                        *y = self.author_value(&resolution, *y + delta)?;
                    }
                }
            }
            _ => return Err(Invalid),
        }
        Ok(points)
    }

    fn author_value(&self, resolution: &Resolution, value: f64) -> Result<f64, EditError> {
        finite(value)?;
        let clamped = value.clamp(self.min, self.max);
        let snapped = if resolution.value > 0. {
            (self.min + resolution.nearest_step(clamped - self.min).ok_or(Invalid)?)
                .clamp(self.min, self.max)
        } else {
            clamped
        };
        if resolution.normalize_line_value(snapped, self.min, self.max) != snapped {
            return Err(Invalid);
        }
        Ok(snapped)
    }
}

fn finite(value: f64) -> Result<f64, EditError> {
    value.is_finite().then_some(value).ok_or(Invalid)
}

fn drag_time(points: &[Point], index: usize, next: usize, time: f64) -> Result<f64, EditError> {
    let min = points[index - 1].0.max(0.);
    let max = points.get(next).map_or(f64::INFINITY, |p| p.0);
    if min > max {
        return Err(Invalid);
    }
    Ok(time.clamp(min, max))
}
