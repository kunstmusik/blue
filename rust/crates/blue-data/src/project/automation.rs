//! Revision-bound Score automation. Layer membership and parameter state commit together.
mod owners;
mod points;
pub use super::mixer::AutomationCurve;
use super::{
    ChangeKind, EditError, ProjectDocument,
    operation::{named, named_patch},
    score::automation::{sort_ids, sortable},
};
use EditError::InvalidAutomationTarget as Invalid;
pub use owners::AutomationParameter;
pub(super) use owners::{Location as AutomationLocation, locate};

impl AutomationParameter {
    pub fn evaluation_curve(&self) -> AutomationCurve {
        AutomationCurve::from_snapshot(&self.curve, &self.resolution)
    }
}
use serde::{Deserialize, Serialize};
use std::sync::Arc;

// Packed RGB palette from MIT @blue/data automation/line-colors.ts at acb2d8747.
pub(in crate::project) const COLORS: [i64; 30] = [
    0x20dd00, 0x0000ff, 0xffa500, 0x008b00, 0xff00ff, 0xcd3700, 0x682b8b, 0x00688b, 0x2f4f4f,
    0xcd1076, 0x8b6914, 0x458b74, 0x8b4513, 0x4169e1, 0x8b7d6b, 0x000080, 0x7cfc00, 0x483d8b,
    0xffd700, 0x838b8b, 0x8b1a1a, 0x7fff00, 0x8b2323, 0x8b7355, 0x458b74, 0xfa8072, 0x8b3e2f,
    0x008b8b, 0x458b00, 0xa020f0,
];

#[derive(Retained, Clone, Debug, Serialize, PartialEq)]
pub struct AutomationLayer {
    pub id: String,
    pub track: bool,
    pub ids: Vec<String>,
    pub selected: i64,
}
impl AutomationLayer {
    pub fn accepts(&self, p: &AutomationParameter) -> bool {
        p.eligible
            && if self.track {
                p.track.as_deref() == Some(&self.id)
            } else {
                p.kind != "track"
            }
    }
    fn remove(&mut self, id: &str) {
        if let Some(i) = self.ids.iter().position(|x| x == id) {
            self.ids.remove(i);
            if (i as i64) < self.selected || self.selected >= self.ids.len() as i64 {
                self.selected -= 1;
            }
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct AutomationSnapshot {
    pub document: String,
    pub revision: u32,
    pub layers: Vec<AutomationLayer>,
    pub parameters: Vec<AutomationParameter>,
}
#[derive(Retained, Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum AutomationEdit {
    Assign {
        owner: String,
        id: String,
        enable: bool,
    },
    Move {
        owner: String,
        id: String,
        from: String,
    },
    Remove {
        owner: String,
        id: String,
    },
    Select {
        owner: String,
        id: String,
    },
    Color {
        owner: String,
        id: String,
        color: i32,
    },
    InsertPoint {
        owner: String,
        id: String,
        index: usize,
        time: f64,
        value: f64,
    },
    MovePoint {
        owner: String,
        id: String,
        index: usize,
        time: f64,
        value: f64,
    },
    DeletePoint {
        owner: String,
        id: String,
        index: usize,
    },
    MoveRange {
        owner: String,
        id: String,
        start: f64,
        end: f64,
        delta: f64,
    },
    ScaleRange {
        owner: String,
        id: String,
        start: f64,
        end: f64,
        anchor: f64,
        factor: f64,
    },
    ShiftRangeValues {
        owner: String,
        id: String,
        start: f64,
        end: f64,
        delta: f64,
    },
    #[serde(deserialize_with = "empty")]
    Clear,
    #[serde(deserialize_with = "empty")]
    Cleanup,
}
fn empty<'de, D: serde::Deserializer<'de>>(d: D) -> Result<(), D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Empty {}
    let Empty {} = named(d)?;
    Ok(())
}
impl AutomationEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Assign { .. } => "Assign Automation",
            Self::Move { .. } => "Move Automation",
            Self::Remove { .. } => "Remove Automation",
            Self::Clear => "Clear Layer Automation",
            Self::Cleanup => "Clean Up Missing Automation",
            Self::Select { .. } => "Select Automation Line",
            Self::Color { .. } => "Change Automation Color",
            Self::InsertPoint { .. } => "Add Automation Point",
            Self::MovePoint { .. } => "Move Automation Point",
            Self::DeletePoint { .. } => "Delete Automation Point",
            Self::MoveRange { .. } => "Move Automation Range",
            Self::ScaleRange { .. } => "Scale Automation Range",
            Self::ShiftRangeValues { .. } => "Shift Automation Values",
        }
    }
}
#[derive(Retained, Clone, Debug, Serialize)]
pub struct AutomationPatch {
    pub document: String,
    pub revision: u32,
    pub layer: String,
    pub op: AutomationEdit,
}
named_patch!(AutomationPatch {
    layer: String,
    #[serde(deserialize_with = "named")]
    op: AutomationEdit
});

#[derive(Retained, Clone, Debug)]
pub(super) enum Action {
    Edit(String, AutomationEdit),
    RestorePoints {
        owner: String,
        id: String,
        points: Vec<(f64, f64)>,
    },
    Restore {
        layers: Vec<AutomationLayer>,
        parameters: Vec<AutomationParameter>,
    },
}

impl ProjectDocument {
    pub fn automation_snapshot(&self) -> AutomationSnapshot {
        AutomationSnapshot {
            document: self.document.clone(),
            revision: self.revision,
            layers: self.automation_layers(),
            parameters: self.automation_parameters(),
        }
    }
    pub(super) fn automation_parameters(&self) -> Vec<AutomationParameter> {
        self.project().map_or_else(Vec::new, |p| {
            owners::inventory(p, &self.identities, &Arc::from(self.document.as_str()))
        })
    }

    pub fn automation_patch(&self, layer: String, op: AutomationEdit) -> AutomationPatch {
        AutomationPatch {
            document: self.document.clone(),
            revision: self.revision,
            layer,
            op,
        }
    }
    pub(super) fn swap_automation(
        &mut self,
        action: &mut Action,
    ) -> Result<Option<ChangeKind>, EditError> {
        let before = self.automation_snapshot();
        let project = self.current.as_ref().ok_or(EditError::NoProject)?;
        let (layers, parameters) = match action {
            Action::Edit(layer, op) if op.point_target().is_some() => {
                let parameter = before.point_parameter(layer, op, project)?;
                return self.swap_automation_points(
                    parameter,
                    parameter.preview_points(op)?,
                    action,
                );
            }
            Action::RestorePoints { owner, id, points } => {
                let parameter = before
                    .parameters
                    .iter()
                    .find(|p| p.owner == *owner && p.id == *id)
                    .ok_or(Invalid)?;
                return self.swap_automation_points(parameter, std::mem::take(points), action);
            }
            Action::Edit(layer, op) => {
                let mut after = before.clone();
                after.prepare(layer, op, project)?;
                let rows = after
                    .layers
                    .into_iter()
                    .zip(&before.layers)
                    .filter_map(|(a, b)| (&a != b).then_some(a))
                    .collect();
                let controls = after
                    .parameters
                    .into_iter()
                    .zip(&before.parameters)
                    .filter_map(|(a, b)| (&a != b).then_some(a))
                    .collect();
                (rows, controls)
            }
            Action::Restore { layers, parameters } => {
                (std::mem::take(layers), std::mem::take(parameters))
            }
        };
        if layers.is_empty() && parameters.is_empty() {
            return Ok(None);
        }
        // Publication follows complete validation, including every member of Clear.
        let mut next = project.clone();
        let mut old_layers = Vec::new();
        for layer in layers {
            let old = before
                .layers
                .iter()
                .find(|x| x.id == layer.id)
                .ok_or(Invalid)?;
            self.set_automation_layer(&mut next.score, &layer)?;
            old_layers.push(old.clone());
        }
        let doc = Arc::from(self.document.as_str());
        let mut old_parameters = Vec::new();
        for param in parameters {
            let old = before
                .parameters
                .iter()
                .find(|x| x.id == param.id && x.owner == param.owner)
                .ok_or(Invalid)?;
            owners::replace(&mut next, &self.identities, &doc, &param)?;
            old_parameters.push(old.clone());
        }
        self.current = Some(next);
        *action = Action::Restore {
            layers: old_layers,
            parameters: old_parameters,
        };
        Ok(Some(ChangeKind::Automation))
    }
}

impl AutomationSnapshot {
    fn unique(&self, id: &str) -> Result<Option<usize>, EditError> {
        let mut matches = self
            .parameters
            .iter()
            .enumerate()
            .filter(|(_, p)| p.id == id);
        let first = matches.next();
        if matches.next().is_some() {
            return Err(Invalid);
        }
        Ok(first.map(|(i, _)| i))
    }
    fn prepare(
        &mut self,
        layer: &str,
        op: &AutomationEdit,
        data: &super::BlueData,
    ) -> Result<(), EditError> {
        use AutomationEdit::*;
        let dest = self
            .layers
            .iter()
            .position(|r| r.id == layer)
            .ok_or(EditError::MissingLayerTarget)?;
        if !sortable(&self.layers[dest].ids) {
            return Err(Invalid);
        }
        let (owner, id) = match op {
            Clear | Cleanup => {
                for id in self.layers[dest].ids.clone() {
                    if let Some(i) = self.unique(&id)? {
                        if matches!(op, Cleanup) {
                            continue;
                        }
                        if self
                            .layers
                            .iter()
                            .any(|r| r.id != layer && r.ids.contains(&id))
                            || data.other_automation_reference(&id)
                        {
                            return Err(Invalid);
                        }
                        self.parameters[i].enabled = false;
                    }
                    self.layers[dest].remove(&id);
                }
                return Ok(());
            }
            Assign { owner, id, .. }
            | Move { owner, id, .. }
            | Select { owner, id }
            | Color { owner, id, .. }
            | Remove { owner, id } => (owner, id),
            _ => return Err(Invalid),
        };
        let i = self.unique(id)?.ok_or(Invalid)?;
        let p = &mut self.parameters[i];
        if &p.owner != owner {
            return Err(Invalid);
        }
        let mut rows = self
            .layers
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.ids.contains(id).then_some(i))
            .collect::<Vec<_>>();
        if rows.iter().any(|&j| !sortable(&self.layers[j].ids)) {
            return Err(Invalid);
        }
        match op {
            Assign { .. } | Move { .. } => {
                if !self.layers[dest].accepts(p) || data.other_automation_reference(id) {
                    return Err(Invalid);
                }
                if let Move { from, .. } = op
                    && (rows.len() != 1 || &self.layers[rows[0]].id != from)
                {
                    return Err(Invalid);
                }
                let same = rows == [dest];
                if same && matches!(op, Move { .. }) {
                    return Ok(());
                }
                if !same {
                    for j in rows.drain(..) {
                        self.layers[j].remove(id);
                    }
                }
                let target = &mut self.layers[dest];
                if let Assign { enable, .. } = op {
                    p.enabled |= *enable;
                    if p.points.is_empty() {
                        // Apply the XML reader's snap now so save/reopen cannot change the sound.
                        let mut value = p.manual.unwrap_or(p.fixed).clamp(p.min, p.max);
                        let resolution =
                            super::mixer::Resolution::decimal(&p.resolution).ok_or(Invalid)?;
                        if resolution.value > 0.0 && value > p.min && value < p.max {
                            value = resolution
                                .checked_quantize(value - p.min, false)
                                .ok_or(Invalid)?
                                + p.min;
                        }
                        if !resolution.is_stable_line_value(value, p.min, p.max) {
                            return Err(Invalid);
                        }
                        p.points.push((0., value));
                    }
                    if !same {
                        p.color = Some(COLORS[target.ids.len() % COLORS.len()]);
                    }
                }
                if !same {
                    target.ids.push(id.clone());
                }
                if !sortable(&target.ids) {
                    return Err(Invalid);
                }
                sort_ids(&mut target.ids);
                target.selected = target.ids.iter().position(|a| a == id).ok_or(Invalid)? as i64;
            }
            _ if rows != [dest] => return Err(Invalid),
            Remove { .. } => {
                if data.other_automation_reference(id) {
                    return Err(Invalid);
                }
                self.layers[dest].remove(id);
                p.enabled = false;
            }
            Select { .. } => {
                let target = &mut self.layers[dest];
                target.selected = target.ids.iter().position(|a| a == id).ok_or(Invalid)? as i64;
            }
            Color { color, .. } => {
                if !self.layers[dest].accepts(p) {
                    return Err(Invalid);
                }
                p.color = Some(i64::from(*color));
            }
            _ => return Err(Invalid),
        }
        Ok(())
    }
}
