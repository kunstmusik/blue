//! A Machine is edited through its placement. A template parameter ID is
//! local to that placement, even when another Machine carries the same ID.
mod controls;
mod opcodes;

use super::Machine;
use crate::project::{
    BsbEdit, BsbInterface, EditError, ProjectDocument, ProjectOpcodeEdit, ProjectOpcodeSnapshot,
    ScoreLinePoint,
    bsb::editing::subchannels,
    instrument::machine_controls::MachineControlHistory,
    mixer::{Curve, Parameter, Resolution},
    opcode::OpcodeListAction,
    score::{Content, TimeBehavior},
    xml::valid_text,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, mem};

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MachineOutput {
    Audio,
    Score,
    Both,
}

impl MachineOutput {
    fn name(self) -> &'static str {
        match self {
            Self::Audio => "AUDIO",
            Self::Score => "SCORE",
            Self::Both => "BOTH",
        }
    }
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MachineScoreMode {
    CsoundScore,
    Script,
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MachineLanguage {
    Python,
    #[serde(rename = "JAVASCRIPT")]
    JavaScript,
    Clojure,
    External,
}

impl MachineLanguage {
    fn name(self) -> &'static str {
        match self {
            Self::Python => "PYTHON",
            Self::JavaScript => "JAVASCRIPT",
            Self::Clojure => "CLOJURE",
            Self::External => "EXTERNAL",
        }
    }
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MachineTextField {
    Code,
    NoteText,
    CommandLine,
    InstrumentText,
    AlwaysOn,
    GlobalOrc,
    GlobalSco,
    Comment,
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MachineTextChange {
    pub field: MachineTextField,
    pub value: String,
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum MachineEdit {
    Bsb {
        #[serde(deserialize_with = "crate::project::operation::named")]
        edit: Box<BsbEdit>,
        phase: Option<f64>,
    },
    SetInterfaceEditEnabled {
        enabled: bool,
    },
    SetConfiguration {
        output: MachineOutput,
        score_mode: MachineScoreMode,
        language: MachineLanguage,
        edit_enabled: bool,
    },
    SetText {
        field: MachineTextField,
        value: String,
    },
    SetTexts {
        #[serde(deserialize_with = "crate::project::operation::named_list")]
        changes: Vec<MachineTextChange>,
    },
    SetParameterValue {
        parameter: String,
        value: f64,
    },
    SetAutomation {
        parameter: String,
        enabled: bool,
        curve: String,
        resolution: String,
        #[serde(deserialize_with = "crate::project::operation::named_list")]
        points: Vec<ScoreLinePoint>,
    },
    Opcode {
        #[serde(deserialize_with = "crate::project::operation::named")]
        edit: ProjectOpcodeEdit,
    },
}

impl MachineEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Bsb { edit, .. } => edit.label(),
            Self::SetInterfaceEditEnabled { .. } => "Change Machine interface edit mode",
            Self::SetConfiguration { .. } => "Change Machine configuration",
            Self::SetText {
                field: MachineTextField::Comment,
                ..
            } => "Edit Machine comment",
            Self::SetText {
                field:
                    MachineTextField::Code | MachineTextField::NoteText | MachineTextField::CommandLine,
                ..
            } => "Edit Machine score",
            Self::SetText { .. } => "Edit Machine instrument",
            Self::SetTexts { .. } => "Edit Machine text",
            Self::SetParameterValue { .. } => "Change Machine control",
            Self::SetAutomation { .. } => "Edit Machine automation",
            Self::Opcode { .. } => "Edit Machine UDO",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineSound {
    pub output: MachineOutput,
    pub score_mode: MachineScoreMode,
    pub language: MachineLanguage,
    pub edit_enabled: bool,
    pub interface_edit_enabled: bool,
    pub code: String,
    pub note_text: String,
    pub command_line: String,
    pub instrument_text: String,
    pub always_on: String,
    pub global_orc: String,
    pub global_sco: String,
    pub comment: String,
    pub interface: BsbInterface,
    pub parameters: Vec<MachineParameter>,
    pub opcodes: Vec<ProjectOpcodeSnapshot>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineParameter {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub curve: String,
    pub resolution: String,
    pub points: Vec<ScoreLinePoint>,
    pub value_editable: bool,
}

#[derive(Retained, Clone, Copy, Debug, PartialEq)]
struct Configuration {
    output: MachineOutput,
    score_mode: MachineScoreMode,
    language: MachineLanguage,
    edit_enabled: bool,
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct MachineUndo(Inverse);

#[derive(Retained, Clone, Debug)]
enum Inverse {
    Configuration(Configuration, TimeBehavior),
    InterfaceEditEnabled(bool),
    Texts(Vec<MachineTextChange>),
    Control(MachineControlHistory),
    Opcode(OpcodeListAction),
    Automation {
        index: usize,
        enabled: bool,
        curve: Curve,
        resolution: Resolution,
        // Metadata-only edits do not retain a second copy of an unchanged line.
        points: Option<Vec<(f64, f64)>>,
    },
}

impl ProjectDocument {
    fn machine_at(&self, target: &str) -> Result<&Machine, EditError> {
        self.placed_machine(target).map(|(_, machine)| machine)
    }
    /// Top-level Machine bounds in score beats. A nested placement may
    /// repeat or scale under an ancestor and has no single global range.
    pub fn machine_timeline_range(&self, target: &str) -> Option<(f64, f64)> {
        let path = self.sound_object_path(target).ok()?;
        if path.len() != 3 {
            return None;
        }
        let object = self.project()?.score.placed_object(&path)?;
        let Content::Machine(_) = &object.content else {
            return None;
        };
        let start = object.basic.start.beats;
        let end = start + object.basic.duration.beats;
        (start.is_finite() && end.is_finite() && start < end).then_some((start, end))
    }
    pub fn copy_machine_widgets(
        &self,
        target: &str,
        widgets: &[String],
    ) -> Result<String, EditError> {
        self.machine_at(target)?
            .template
            .copy_machine_widgets(widgets)
    }
    pub fn export_machine_preset(&self, target: &str, path: &[usize]) -> Result<String, EditError> {
        self.machine_at(target)?
            .template
            .export_machine_preset(path)
    }
    /// The template and output mode of a placed Machine.
    pub(in crate::project) fn machine_source(
        &self,
        target: &str,
    ) -> Option<(&crate::project::instrument::GenericInstrument, &str)> {
        let (_, machine) = self.placed_machine(target).ok()?;
        Some((&machine.template, &machine.output))
    }

    pub fn machine_sound(&self, target: &str) -> Result<MachineSound, EditError> {
        let (key, machine) = self.placed_machine(target)?;
        let project = self.project().ok_or(EditError::NoProject)?;
        machine.editor_projection(
            subchannels(project),
            self.project_machine_opcodes(key, machine).opcodes,
        )
    }
}

impl Machine {
    fn configuration(&self) -> Configuration {
        Configuration {
            output: match self.output.as_str() {
                "SCORE" => MachineOutput::Score,
                "BOTH" => MachineOutput::Both,
                _ => MachineOutput::Audio,
            },
            score_mode: if self.scripted {
                MachineScoreMode::Script
            } else {
                MachineScoreMode::CsoundScore
            },
            language: match self.language.as_str() {
                "EXTERNAL" => MachineLanguage::External,
                "JAVASCRIPT" => MachineLanguage::JavaScript,
                "CLOJURE" => MachineLanguage::Clojure,
                _ => MachineLanguage::Python,
            },
            edit_enabled: self.template.machine_code_editable(),
        }
    }

    fn editor_projection(
        &self,
        channels: Vec<String>,
        opcodes: Vec<ProjectOpcodeSnapshot>,
    ) -> Result<MachineSound, EditError> {
        let Configuration {
            output,
            score_mode,
            language,
            edit_enabled,
        } = self.configuration();
        let interface = self.template.machine_interface(channels)?;
        let parameters = self
            .template
            .parameters()
            .iter()
            .map(|parameter| {
                let bounds = parameter.control().bounds;
                let automation = &parameter.automation;
                MachineParameter {
                    id: parameter.id.clone(),
                    name: parameter.name.clone(),
                    enabled: automation.enabled,
                    value: automation.fixed,
                    min: bounds.0,
                    max: bounds.1,
                    curve: automation.curve_name().into(),
                    resolution: automation.resolution_text().into(),
                    points: automation
                        .points
                        .iter()
                        .map(|&(x, y)| ScoreLinePoint { x, y })
                        .collect(),
                    value_editable: !automation.enabled
                        && controls::find(&interface.widgets, &parameter.id).is_some(),
                }
            })
            .collect();
        Ok(MachineSound {
            output,
            score_mode,
            language,
            edit_enabled,
            interface_edit_enabled: self.template.machine_interface_editable(),
            code: self.code.clone(),
            note_text: self.notes.clone(),
            command_line: self.command.clone(),
            instrument_text: self.template.text.clone(),
            always_on: self.template.always_on.clone(),
            global_orc: self.template.global_orc.clone(),
            global_sco: self.template.global_sco.clone(),
            comment: self.comment.clone(),
            interface,
            parameters,
            opcodes,
        })
    }

    fn text_mut(&mut self, field: MachineTextField) -> &mut String {
        match field {
            MachineTextField::Code => &mut self.code,
            MachineTextField::NoteText => &mut self.notes,
            MachineTextField::CommandLine => &mut self.command,
            MachineTextField::InstrumentText => &mut self.template.text,
            MachineTextField::AlwaysOn => &mut self.template.always_on,
            MachineTextField::GlobalOrc => &mut self.template.global_orc,
            MachineTextField::GlobalSco => &mut self.template.global_sco,
            MachineTextField::Comment => &mut self.comment,
        }
    }

    pub(in crate::project) fn edit(
        &mut self,
        edit: &MachineEdit,
        channels: Vec<String>,
        behavior: &mut TimeBehavior,
    ) -> Result<Option<MachineUndo>, EditError> {
        let inverse = match edit {
            MachineEdit::Opcode { .. } => return Err(EditError::UnsupportedSoundObjectContent),
            MachineEdit::Bsb { edit, phase } => {
                return Ok(self
                    .template
                    .edit_machine_interface(
                        &channels,
                        edit,
                        *phase,
                        self.output == "BOTH",
                        [&self.code, &self.notes],
                    )?
                    .map(|old| MachineUndo(Inverse::Control(old))));
            }
            MachineEdit::SetInterfaceEditEnabled { enabled } => {
                if *enabled == self.template.machine_interface_editable() {
                    return Ok(None);
                }
                Inverse::InterfaceEditEnabled(*enabled)
            }
            MachineEdit::SetConfiguration {
                output,
                score_mode,
                language,
                edit_enabled,
            } => {
                let next = Configuration {
                    output: *output,
                    score_mode: *score_mode,
                    language: *language,
                    edit_enabled: *edit_enabled,
                };
                if next == self.configuration() {
                    return Ok(None);
                }
                if *output == MachineOutput::Both && self.template.machine_has_reserved_control() {
                    return Err(EditError::ReservedMachineControl);
                }
                // Activating the score path resets only the inactive sentinel.
                // Swap it with the configuration so undo restores the original XML.
                let timing =
                    if *output != MachineOutput::Audio && *behavior == TimeBehavior::NotSupported {
                        TimeBehavior::Scale
                    } else {
                        *behavior
                    };
                Inverse::Configuration(next, timing)
            }
            MachineEdit::SetText { field, value } => {
                if self.text_mut(*field) == value {
                    return Ok(None);
                }
                if !valid_text(value) {
                    return Err(EditError::InvalidProjectText);
                }
                Inverse::Texts(vec![MachineTextChange {
                    field: *field,
                    value: value.clone(),
                }])
            }
            MachineEdit::SetTexts { changes } => {
                let mut seen = HashSet::new();
                let mut changed = Vec::new();
                for change in changes {
                    if !seen.insert(change.field) {
                        return Err(EditError::DuplicateMachineText);
                    }
                    if self.text_mut(change.field) == &change.value {
                        continue;
                    }
                    if !valid_text(&change.value) {
                        return Err(EditError::InvalidProjectText);
                    }
                    changed.push(change.clone());
                }
                if changed.is_empty() {
                    return Ok(None);
                }
                Inverse::Texts(changed)
            }
            MachineEdit::SetParameterValue { parameter, value } => {
                let index = parameter_index(self.template.parameters(), parameter)?;
                if self.template.parameters()[index].automation.enabled {
                    return Err(EditError::BsbAutomation);
                }
                let interface = self.template.machine_interface(channels)?;
                let edit = controls::find(&interface.widgets, parameter)
                    .ok_or(EditError::InvalidMachineParameter)?
                    .edit(*value)?;
                return Ok(self
                    .template
                    .edit_machine_control(&interface.channels, &edit)?
                    .map(|saved| MachineUndo(Inverse::Control(saved))));
            }
            MachineEdit::SetAutomation {
                parameter,
                enabled,
                curve,
                resolution,
                points,
            } => {
                let index = parameter_index(self.template.parameters(), parameter)?;
                let original = &self.template.parameters()[index];
                if *enabled
                    && !original.automation.enabled
                    && self
                        .template
                        .automation_interface()
                        .is_some_and(|view| view.root.blocks_automation(&original.name))
                {
                    return Err(EditError::BsbAutomation);
                }
                let curve = Curve::from_name(curve).ok_or(EditError::InvalidMachineAutomation)?;
                let resolution =
                    Resolution::decimal(resolution).ok_or(EditError::InvalidMachineAutomation)?;
                let automation = &original.automation;
                let (old_curve, old_resolution) = automation.stored_curve();
                if resolution.text != old_resolution.text
                    && resolution.value < 0.
                    && resolution.value != -1.
                {
                    return Err(EditError::InvalidMachineAutomation);
                }
                let points_changed = !points
                    .iter()
                    .map(|p| (p.x, p.y))
                    .eq(automation.points.iter().copied());
                let seed = *enabled && !automation.enabled && points.len() < 2;
                let points = if points_changed || resolution.text != old_resolution.text || seed {
                    let (min, max) = original.control().bounds;
                    if points_changed
                        && (points.iter().any(|point| {
                            !(0. ..=1.).contains(&point.x) || !(min..=max).contains(&point.y)
                        }) || points.windows(2).any(|pair| pair[0].x > pair[1].x))
                    {
                        return Err(EditError::InvalidMachineAutomation);
                    }
                    let normalize = |y| resolution.normalize_line_value(y, min, max);
                    let mut next: Vec<_> = points.iter().map(|p| (p.x, normalize(p.y))).collect();
                    if seed {
                        match next.as_slice() {
                            [] => {
                                let y = normalize(automation.fixed);
                                next = vec![(0., y), (1., y)];
                            }
                            &[(x, y)] if x < 1. => next.push((1., y)),
                            &[(_, y)] => next.insert(0, (0., y)),
                            _ => unreachable!("only short lanes need initial points"),
                        }
                    }
                    if next
                        .iter()
                        .any(|&(_, y)| !resolution.is_stable_line_value(y, min, max))
                    {
                        return Err(EditError::InvalidMachineAutomation);
                    }
                    (next != automation.points).then_some(next)
                } else {
                    None
                };
                if points.is_none()
                    && *enabled == automation.enabled
                    && curve == old_curve
                    && resolution.text == old_resolution.text
                {
                    return Ok(None);
                }
                Inverse::Automation {
                    index,
                    enabled: *enabled,
                    curve,
                    resolution,
                    points,
                }
            }
        };
        let mut undo = MachineUndo(inverse);
        self.restore(&mut undo, behavior);
        Ok(Some(undo))
    }

    pub(in crate::project) fn restore(
        &mut self,
        saved: &mut MachineUndo,
        behavior: &mut TimeBehavior,
    ) {
        match &mut saved.0 {
            Inverse::Opcode(_) => unreachable!("Machine UDO restore requires placement row keys"),
            Inverse::Configuration(next, timing) => {
                mem::swap(behavior, timing);
                let previous = self.configuration();
                self.output = next.output.name().into();
                self.scripted = next.score_mode == MachineScoreMode::Script;
                self.language = next.language.name().into();
                self.template
                    .swap_machine_code_editable(&mut next.edit_enabled);
                *next = previous;
            }
            Inverse::InterfaceEditEnabled(enabled) => {
                self.template.swap_machine_interface_editable(enabled);
            }
            Inverse::Texts(changes) => {
                for change in changes {
                    mem::swap(self.text_mut(change.field), &mut change.value);
                }
            }
            Inverse::Control(control) => self.template.restore_machine_control(control),
            Inverse::Automation {
                index,
                enabled,
                curve,
                resolution,
                points,
            } => {
                let automation = &mut self.template.automation_parameters_mut()[*index].automation;
                automation.swap_line_metadata(enabled, curve, resolution);
                if let Some(points) = points {
                    mem::swap(&mut automation.points, points);
                }
            }
        }
    }
}

fn parameter_index(parameters: &[Parameter], id: &str) -> Result<usize, EditError> {
    let mut matches = parameters
        .iter()
        .enumerate()
        .filter(|(_, parameter)| parameter.id == id);
    let (index, _) = matches.next().ok_or(EditError::InvalidMachineParameter)?;
    if matches.next().is_some() {
        return Err(EditError::InvalidMachineParameter);
    }
    Ok(index)
}
