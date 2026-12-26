//! Detached BlueX7 controls and compact inverses for authored voice changes.
use super::{
    BlueX7, Control, DEFAULT_POST, OPERATOR_CONTROLS, OPERATOR_START, PITCH_START,
    default_controls, sysex,
};
use crate::project::{EditError, mixer::Parameter};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, mem};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueX7View {
    pub controls: Vec<BlueX7Control>,
    /// Historical XML can store different values for each operator.
    pub operator_sync: [i64; 6],
    pub operator_pms: [i64; 6],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueX7Control {
    pub key: String,
    pub label: String,
    pub value: i64,
    pub min: i64,
    pub max: i64,
    pub parameter_id: String,
    pub automated: bool,
}

#[derive(Retained, Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum BlueX7Edit {
    SetControl {
        key: String,
        value: i64,
    },
    /// Operator and stage indexes start at zero. Omitting the operator edits pitch.
    SetEnvelopePoint {
        operator: Option<u8>,
        stage: u8,
        rate: i64,
        level: i64,
    },
    ResetControl {
        key: String,
    },
    ResetVoice {},
    ImportSysex {
        bytes: Vec<u8>,
        slot: Option<u8>,
    },
}

impl BlueX7Edit {
    pub(in crate::project) fn label(&self) -> &'static str {
        match self {
            Self::SetControl { .. } => "Edit BlueX7 Control",
            Self::SetEnvelopePoint { .. } => "Edit BlueX7 Envelope",
            Self::ResetControl { .. } => "Reset BlueX7 Control",
            Self::ResetVoice {} => "Reset BlueX7 Voice",
            Self::ImportSysex { .. } => "Import DX7 Voice",
        }
    }
}

/// Holds only changed fixed values, preserving the parameter objects and curves.
#[derive(Retained, Clone, Debug, Default)]
pub(in crate::project) struct VoiceChange {
    fixed: Vec<(usize, i64)>,
    sync: Option<[i64; 6]>,
    pitch: Option<[i64; 6]>,
    post: Option<String>,
}

impl BlueX7 {
    pub(in crate::project) fn default_voice() -> Self {
        let mut slots = [None; 155];
        let params = default_controls()
            .into_iter()
            .enumerate()
            .map(|(i, control)| {
                if let Some(slot) = control.slot {
                    slots[slot] = Some(i);
                }
                control.reconcile(None, format!("blue-x7-{i}"))
            })
            .collect();
        Self {
            name: "BlueX7".into(),
            enabled: true,
            comment: String::new(),
            post: DEFAULT_POST.into(),
            params,
            slots,
            sync: [1; 6],
            pitch: [0; 6],
        }
    }

    pub(in crate::project) fn rekey(&mut self, seed: &str, mut used: HashSet<String>) {
        used.extend(self.params.iter().map(|parameter| parameter.id.clone()));
        let mut next = (0..).map(|index| format!("{seed}-x7-{index}"));
        for parameter in &mut self.params {
            parameter.id = next
                .find(|id| used.insert(id.clone()))
                .expect("finite set of identities");
        }
    }

    pub(in crate::project) fn view(&self) -> BlueX7View {
        let controls = self
            .params
            .iter()
            .map(|parameter| {
                let control = parameter.control();
                BlueX7Control {
                    key: parameter.name.clone(),
                    label: control.label.to_owned(),
                    value: parameter.automation.fixed as i64,
                    min: control.bounds.0 as i64,
                    max: control.bounds.1 as i64,
                    parameter_id: parameter.id.clone(),
                    automated: parameter.automation.enabled,
                }
            })
            .collect();
        let mut operator_sync = self.sync;
        let mut operator_pms = self.pitch;
        operator_sync[0] = self.params[3].automation.fixed as i64;
        operator_pms[0] = self.params[10].automation.fixed as i64;
        BlueX7View {
            controls,
            operator_sync,
            operator_pms,
        }
    }

    pub(in crate::project) fn has_default_post(&self) -> bool {
        self.post == DEFAULT_POST
    }

    pub(in crate::project) fn prepare_edit(
        &self,
        edit: &BlueX7Edit,
    ) -> Result<Option<VoiceChange>, EditError> {
        let mut change = VoiceChange::default();
        match edit {
            BlueX7Edit::SetControl { key, value } => {
                change.control(self, self.control_index(key)?, *value, true)?;
            }
            BlueX7Edit::SetEnvelopePoint {
                operator,
                stage,
                rate,
                level,
            } => {
                let base = match operator {
                    None => PITCH_START,
                    Some(operator @ 0..=5) => {
                        OPERATOR_START + usize::from(*operator) * OPERATOR_CONTROLS
                    }
                    _ => return Err(EditError::InvalidBlueX7Envelope),
                };
                if *stage > 3 {
                    return Err(EditError::InvalidBlueX7Envelope);
                }
                let index = base + usize::from(*stage) * 2;
                change.control(self, index, *rate, true)?;
                change.control(self, index + 1, *level, true)?;
            }
            BlueX7Edit::ResetControl { key } => {
                let index = self.control_index(key)?;
                change.control(self, index, default_controls()[index].value, true)?;
            }
            BlueX7Edit::ResetVoice {} => change.replace_voice(self, default_controls())?,
            BlueX7Edit::ImportSysex { bytes, slot } => {
                let mut controls = sysex::decode(bytes, *slot).map_err(EditError::BlueX7Sysex)?;
                // The Electron bank picker keeps the assignment's operator gates.
                if slot.is_some() {
                    for index in (OPERATOR_START + 21..controls.len()).step_by(OPERATOR_CONTROLS) {
                        controls[index].value = self.params[index].automation.fixed as i64;
                    }
                }
                change.replace_voice(self, controls)?;
            }
        }
        let changed = !change.fixed.is_empty()
            || change.sync.is_some()
            || change.pitch.is_some()
            || change.post.is_some();
        Ok(changed.then_some(change))
    }

    fn control_index(&self, key: &str) -> Result<usize, EditError> {
        self.params
            .iter()
            .position(|p| p.name == key)
            .ok_or(EditError::InvalidBlueX7Control)
    }
}

impl VoiceChange {
    fn control(
        &mut self,
        voice: &BlueX7,
        index: usize,
        next: i64,
        manual: bool,
    ) -> Result<(), EditError> {
        let parameter: &Parameter = &voice.params[index];
        let (min, max) = parameter.control().bounds;
        if !(min as i64..=max as i64).contains(&next) {
            return Err(EditError::InvalidBlueX7Value);
        }
        let fixed = parameter.automation.fixed as i64;
        // Operator 1 is represented in the canonical parameter. The other
        // five copies can differ in historical XML until the shared edit.
        let shared = match index {
            3 => Some((&voice.sync, &mut self.sync)),
            10 => Some((&voice.pitch, &mut self.pitch)),
            _ => None,
        };
        let needs_shared = shared
            .as_ref()
            .is_some_and(|(values, _)| values[1..].iter().any(|&value| value != next));
        if fixed == next && !needs_shared {
            return Ok(());
        }
        if manual && parameter.automation.enabled {
            return Err(EditError::AutomatedBlueX7Control);
        }
        if fixed != next {
            self.fixed.push((index, next));
        }
        if let Some((_, proposed)) = shared
            && needs_shared
        {
            *proposed = Some([next; 6]);
        }
        Ok(())
    }

    fn replace_voice(&mut self, voice: &BlueX7, controls: Vec<Control>) -> Result<(), EditError> {
        // A voice replacement changes its fixed fallbacks and post code.
        // Automation remains on the owning parameters, including live values.
        for (index, control) in controls.into_iter().enumerate() {
            self.control(voice, index, control.value, false)?;
        }
        if voice.post != DEFAULT_POST {
            self.post = Some(DEFAULT_POST.to_owned());
        }
        Ok(())
    }

    pub(in crate::project) fn swap(&mut self, voice: &mut BlueX7) {
        for (index, value) in &mut self.fixed {
            let fixed = &mut voice.params[*index].automation.fixed;
            *value = mem::replace(fixed, *value as f64) as i64;
        }
        if let Some(next) = &mut self.sync {
            mem::swap(&mut voice.sync, next);
        }
        if let Some(next) = &mut self.pitch {
            mem::swap(&mut voice.pitch, next);
        }
        if let Some(next) = &mut self.post {
            mem::swap(&mut voice.post, next);
        }
    }
}
