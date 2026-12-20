//! Project-owned MIDI configuration and numeric p-fields. The host owns
//! hardware, routing to the installed target, and sounding note lifetimes.
use super::{MidiInputProcessor, MidiKeyMapping, MidiVelocityMapping, Scale};
use crate::project::{
    ChangeKind, EditError, ProjectDocument,
    format::{blue_number, is_ecmascript_whitespace},
    operation::{named, named_patch},
    xml::valid_text,
};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiInputScale {
    pub name: String,
    pub base_frequency: f64,
    pub octave: f64,
    pub ratios: Vec<f64>,
}

impl Default for MidiInputScale {
    fn default() -> Self {
        Scale::default().into()
    }
}

impl From<Scale> for MidiInputScale {
    fn from(scale: Scale) -> Self {
        Self {
            name: scale.name,
            base_frequency: scale.base,
            octave: scale.octave,
            ratios: scale.ratios,
        }
    }
}

impl From<MidiInputScale> for Scale {
    fn from(scale: MidiInputScale) -> Self {
        Self {
            name: scale.name,
            base: scale.base_frequency,
            octave: scale.octave,
            ratios: scale.ratios,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiInputSnapshot {
    pub key_mapping: MidiKeyMapping,
    pub velocity_mapping: MidiVelocityMapping,
    pub pitch_constant: String,
    pub amp_constant: String,
    pub scale: MidiInputScale,
}

fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

fn scale<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<MidiInputScale>, D::Error> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Fields {
        name: String,
        base_frequency: f64,
        octave: f64,
        ratios: Vec<f64>,
    }
    let Fields {
        name,
        base_frequency,
        octave,
        ratios,
    } = named(d)?;
    Ok(Some(MidiInputScale {
        name,
        base_frequency,
        octave,
        ratios,
    }))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MidiInputEdit {
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub key_mapping: Option<MidiKeyMapping>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub velocity_mapping: Option<MidiVelocityMapping>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub pitch_constant: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub amp_constant: Option<String>,
    #[serde(
        default,
        deserialize_with = "scale",
        skip_serializing_if = "Option::is_none"
    )]
    pub scale: Option<MidiInputScale>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MidiInputPatch {
    pub document: String,
    pub revision: u32,
    pub edit: MidiInputEdit,
}

named_patch! { MidiInputPatch {
    #[serde(deserialize_with = "named")]
    edit: MidiInputEdit,
} }

impl ProjectDocument {
    pub fn midi_input(&self) -> Result<MidiInputSnapshot, EditError> {
        let midi = &self.project().ok_or(EditError::NoProject)?.midi;
        Ok(MidiInputSnapshot {
            key_mapping: midi.key,
            velocity_mapping: midi.velocity,
            pitch_constant: midi.pitch_constant.clone(),
            amp_constant: midi.amp_constant.clone(),
            scale: midi.scale.clone().into(),
        })
    }

    pub fn midi_input_patch(&self, edit: MidiInputEdit) -> MidiInputPatch {
        MidiInputPatch {
            document: self.document.clone(),
            revision: self.revision,
            edit,
        }
    }

    pub fn validate_midi_input(&self, patch: &MidiInputPatch) -> Result<(), EditError> {
        self.checked_revision(&patch.document, Some(patch.revision))?;
        self.project().ok_or(EditError::NoProject)?;
        patch.edit.validate()
    }

    /// Convert incoming note and velocity to numeric Csound p4 and p5.
    /// The same representation drives hardware and virtual keys.
    pub fn map_midi_input(&self, key: u8, velocity: u8) -> Result<(f64, f64), EditError> {
        let midi = &self.project().ok_or(EditError::NoProject)?.midi;
        midi.map_note(key.min(127), velocity.min(127))
    }

    pub(in crate::project) fn swap_midi_input(
        &mut self,
        edit: &mut MidiInputEdit,
        replay: bool,
    ) -> Result<Option<ChangeKind>, EditError> {
        if !replay {
            edit.validate()?;
        }
        let midi = &mut self.current.as_mut().ok_or(EditError::NoProject)?.midi;
        let mut changed = swap(&mut midi.key, &mut edit.key_mapping);
        changed |= swap(&mut midi.velocity, &mut edit.velocity_mapping);
        changed |= swap(&mut midi.pitch_constant, &mut edit.pitch_constant);
        changed |= swap(&mut midi.amp_constant, &mut edit.amp_constant);
        if let Some(scale) = edit.scale.take() {
            let scale = scale.into();
            if midi.scale != scale {
                edit.scale = Some(std::mem::replace(&mut midi.scale, scale).into());
                changed = true;
            }
        }
        Ok(changed.then_some(ChangeKind::MidiInput))
    }
}

fn swap<T: PartialEq>(value: &mut T, edit: &mut Option<T>) -> bool {
    if let Some(next) = edit.take().filter(|next| *next != *value) {
        *edit = Some(std::mem::replace(value, next));
        true
    } else {
        false
    }
}

impl MidiInputEdit {
    fn validate(&self) -> Result<(), EditError> {
        if self
            .pitch_constant
            .as_deref()
            .is_some_and(|text| !valid_text(text))
            || self
                .amp_constant
                .as_deref()
                .is_some_and(|text| !valid_text(text))
        {
            return Err(EditError::InvalidProjectText);
        }
        if let Some(scale) = &self.scale {
            let valid_ratio = |ratio: f64| ratio.is_finite() && ratio > 0.;
            if !valid_text(&scale.name) {
                return Err(EditError::InvalidProjectText);
            }
            if !valid_ratio(scale.base_frequency)
                || !valid_ratio(scale.octave)
                || scale.ratios.is_empty()
                || !scale.ratios.iter().copied().all(valid_ratio)
            {
                return Err(EditError::InvalidMidiInputScale);
            }
        }
        Ok(())
    }
}

impl MidiInputProcessor {
    fn map_note(&self, key: u8, velocity: u8) -> Result<(f64, f64), EditError> {
        let pitch = match self.key {
            MidiKeyMapping::Midi => Some(f64::from(key)),
            MidiKeyMapping::Pch => format!("{}.{:02}", key / 12 + 3, key % 12).parse().ok(),
            MidiKeyMapping::Oct => rounded(f64::from(key) / 12. + 3.),
            MidiKeyMapping::Constant
            | MidiKeyMapping::TuningCps
            | MidiKeyMapping::TuningBluePch => {
                // Java's CONSTANT falls through to tuning and Electron preserves
                // the resulting pitch. Its stored constant remains editable.
                let degrees = self.scale.ratios.len() as i64;
                let offset = i64::from(key) - 60;
                let period = offset.div_euclid(degrees);
                let degree = offset.rem_euclid(degrees) as usize;
                if self.key == MidiKeyMapping::TuningBluePch {
                    format!("{}.{degree}", 8 + period).parse().ok()
                } else {
                    rounded(
                        self.scale.octave.powf(period as f64)
                            * self.scale.base
                            * self.scale.ratios[degree],
                    )
                }
            }
        }
        .ok_or(EditError::InvalidMidiInputPitch)?;
        let squared = f64::from(velocity) * f64::from(velocity) / 16_129.;
        let amplitude = match self.velocity {
            MidiVelocityMapping::Midi => Some(f64::from(velocity)),
            MidiVelocityMapping::Amp0Dbfs => Some(squared),
            MidiVelocityMapping::Amp => Some(squared * 30_000.),
            MidiVelocityMapping::Constant => constant(&self.amp_constant),
        }
        .ok_or(EditError::InvalidMidiInputAmplitude)?;
        Ok((pitch, amplitude))
    }
}

fn rounded(value: f64) -> Option<f64> {
    value
        .is_finite()
        .then(|| blue_number(value).parse().ok())
        .flatten()
}

fn constant(value: &str) -> Option<f64> {
    let value = value.trim_matches(is_ecmascript_whitespace);
    if value.is_empty() {
        // Electron converts the returned text with Number before admission.
        return Some(0.);
    }
    for (prefix, radix) in [
        ("0x", 16),
        ("0X", 16),
        ("0b", 2),
        ("0B", 2),
        ("0o", 8),
        ("0O", 8),
    ] {
        if let Some(digits) = value.strip_prefix(prefix) {
            return (!digits.is_empty())
                .then(|| {
                    digits.chars().try_fold(0., |n, digit| {
                        digit
                            .to_digit(radix)
                            .map(|digit| n * f64::from(radix) + f64::from(digit))
                    })
                })
                .flatten()
                .filter(|number| number.is_finite());
        }
    }
    value
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
}
