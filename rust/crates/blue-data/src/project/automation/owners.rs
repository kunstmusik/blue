//! Order follows the MIT Blue data parameter catalog and mixer collection at
//! acb2d8747. Keys come from the Rust document, independent of names and slots.
use crate::project::{
    AssignmentKey, BlueData, EditError, LayerKey,
    blue_x7::BlueX7,
    editing::identity::IdentityIndex,
    instrument::GenericInstrument,
    mixer::{
        Automation, CHANNEL_PREFIX, ChannelControlSlot, Control, ENTRY_PREFIX, Entry,
        MixerChannelSlot, MixerTap,
    },
};
use serde::Serialize;
use std::{collections::HashMap, sync::Arc};

/// A stored control, qualified by its owner within the current document.
#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationParameter {
    pub owner: String,
    pub owner_label: String,
    pub mixer_channel: Option<String>,
    pub mixer_entry_index: Option<usize>,
    pub semantic_group: Option<String>,
    pub path: Vec<String>,
    pub name: String,
    pub label: String,
    #[serde(skip)]
    pub unit: String,
    pub min: f64,
    pub max: f64,
    pub id: String,
    pub enabled: bool,
    pub points: Vec<(f64, f64)>,
    pub color: Option<i64>,
    pub resolution: String,
    pub curve: String,
    pub fixed: f64,
    pub manual: Option<f64>,
    pub eligible: bool,
    pub menu: bool,
    pub track: Option<String>,
    pub kind: String,
    pub policy: String,
    #[serde(skip)]
    pub(in crate::project) live: bool,
}

#[derive(Clone, Copy)]
pub(in crate::project) enum Location {
    Arrangement {
        assignment: usize,
        parameter: usize,
    },
    Track {
        group: usize,
        layer: usize,
        parameter: usize,
    },
    Mixer(MixerChannelSlot, ChannelControlSlot),
}

impl Location {
    pub(in crate::project) fn automation_mut(self, data: &mut BlueData) -> Option<&mut Automation> {
        let instrument = match self {
            Self::Arrangement {
                assignment,
                parameter,
            } => (
                &mut data.assignment.iter_mut().nth(assignment)?.instrument,
                parameter,
            ),
            Self::Track {
                group,
                layer,
                parameter,
            } => (data.score.track_instrument_mut(group, layer)?, parameter),
            Self::Mixer(channel, slot) => {
                return Some(data.mixer.channel_mut(channel).control_mut(slot));
            }
        };
        Some(
            &mut instrument
                .0
                .automation_parameters_mut()
                .get_mut(instrument.1)?
                .automation,
        )
    }
}

struct Owner<'a> {
    mixer_channel: Option<String>,
    mixer_entry_index: Option<usize>,
    blue_x7: bool,
    interface: Option<&'a crate::project::bsb::Interface>,
    key: String,
    label: String,
    path: Vec<String>,
    eligible: bool,
    live: bool,
    menu: bool,
    track: Option<String>,
    kind: &'static str,
}

impl Owner<'_> {
    fn project(&self, control: Control<'_>, policy: &str) -> AutomationParameter {
        let a = control.automation;
        let label = if !control.label.is_empty() {
            control.label
        } else if !control.name.is_empty() {
            control.name
        } else {
            control.id
        };
        let blocked = self
            .interface
            .is_some_and(|interface| interface.root.blocks_automation(control.name));
        AutomationParameter {
            owner: self.key.clone(),
            owner_label: self.label.clone(),
            mixer_channel: self.mixer_channel.clone(),
            mixer_entry_index: self.mixer_entry_index,
            semantic_group: self.blue_x7.then(|| blue_x7_group(control.name)),
            path: self.path.clone(),
            name: control.name.into(),
            label: label.into(),
            unit: control.label.into(),
            min: control.bounds.0,
            max: control.bounds.1,
            id: control.id.into(),
            enabled: a.enabled,
            points: a.points.clone(),
            color: Some(a.color()),
            resolution: a.resolution_text().into(),
            curve: a.curve_name().into(),
            fixed: a.fixed,
            manual: control.manual,
            eligible: self.eligible && !blocked,
            menu: self.menu && !blocked,
            track: self.track.clone(),
            kind: self.kind.into(),
            policy: policy.into(),
            live: self.live,
        }
    }
}

// The semantic name is already canonical for every reconciled BlueX7 parameter.
fn blue_x7_group(name: &str) -> String {
    match name.split('.').next() {
        Some("common") => "Common".into(),
        Some("lfo") => "LFO".into(),
        Some("pitchEnvelope") => "Pitch Envelope".into(),
        _ => format!("Operator {}", name.split('.').nth(1).unwrap_or_default()),
    }
}

fn policy(instrument: &GenericInstrument, parameter: usize) -> &'static str {
    if instrument.blue_x7.is_none() {
        "continuous"
    } else if BlueX7::active_note(parameter) {
        "active-note"
    } else {
        "next-note"
    }
}

fn visit(
    data: &BlueData,
    index: &IdentityIndex,
    document: &Arc<str>,
    mut visit: impl FnMut(Location, &Owner, Control<'_>, &str),
) {
    for (assignment, (model, &key)) in data.assignment.iter().zip(index.assignments()).enumerate() {
        let owner = Owner {
            key: AssignmentKey::new(document, key).to_opaque_id(),
            label: format!("{}) {}", model.id, model.instrument.name),
            path: vec!["Instruments".into(), model.instrument.name.clone()],
            eligible: model.enabled,
            live: model.enabled,
            menu: model.enabled,
            track: None,
            kind: "arrangement",
            mixer_channel: None,
            mixer_entry_index: None,
            blue_x7: model.instrument.blue_x7.is_some(),
            interface: model.instrument.automation_interface(),
        };
        for (parameter, value) in model.instrument.automation_parameters().iter().enumerate() {
            visit(
                Location::Arrangement {
                    assignment,
                    parameter,
                },
                &owner,
                value.control(),
                policy(&model.instrument, parameter),
            );
        }
    }

    let mut tracks = HashMap::new();
    for (group, row, _, id, layer) in data.score.instrument_track_layers() {
        let key = index.children(index.groups()[group])[row];
        let key = LayerKey::new(document, key).to_opaque_id();
        tracks.insert(id, key.clone());
        if let Some(instrument) = &layer.instrument {
            let group_name = data.score.track_group_name(group).unwrap_or_default();
            let owner = Owner {
                key: key.clone(),
                label: format!("{group_name} / {}", layer.name),
                path: vec![group_name.into(), layer.name.clone()],
                eligible: instrument.enabled(),
                live: instrument.enabled(),
                menu: instrument.enabled(),
                track: Some(key),
                kind: "track",
                mixer_channel: None,
                mixer_entry_index: None,
                blue_x7: instrument.blue_x7.is_some(),
                interface: instrument.automation_interface(),
            };
            for (parameter, value) in instrument.automation_parameters().iter().enumerate() {
                visit(
                    Location::Track {
                        group,
                        layer: row,
                        parameter,
                    },
                    &owner,
                    value.control(),
                    policy(instrument, parameter),
                );
            }
        }
    }

    let mixer = &data.mixer;
    let mut source_links = HashMap::new();
    for channel in &mixer.sources {
        if tracks.contains_key(channel.association.as_str()) {
            *source_links
                .entry(channel.association.as_str())
                .or_insert(0usize) += 1;
        }
    }
    for (channel_slot, channel) in mixer.channels() {
        let key = index.mixer_channel_key(channel_slot);
        let mut path = vec!["Mixer".into()];
        let track = match channel_slot {
            MixerChannelSlot::Source(_) => {
                path.push("Channels".into());
                let association = channel.association.as_str();
                tracks
                    .get(association)
                    .filter(|_| source_links[association] == 1)
                    .cloned()
            }
            MixerChannelSlot::Submix(_) => {
                path.push("Sub-Channels".into());
                None
            }
            MixerChannelSlot::Master => None,
        };
        path.push(channel.name.clone());
        let channel_key = format!("{CHANNEL_PREFIX}{}", key.score_target_id(document));
        let channel_owner = Owner {
            key: channel_key.clone(),
            mixer_channel: Some(channel_key),
            mixer_entry_index: None,
            blue_x7: false,
            label: channel.name.clone(),
            path,
            eligible: mixer.enabled,
            live: mixer.enabled,
            menu: mixer.enabled,
            track,
            kind: "mixer",
            interface: None,
        };
        for (slot, control) in channel.controls(true) {
            let owner = match slot {
                ChannelControlSlot::Fader(0) => &channel_owner,
                ChannelControlSlot::Fader(_) => &Owner {
                    mixer_channel: channel_owner.mixer_channel.clone(),
                    mixer_entry_index: None,
                    blue_x7: false,
                    eligible: mixer.enabled && mixer.panning,
                    live: mixer.enabled && mixer.panning,
                    menu: false,
                    key: channel_owner.key.clone(),
                    label: channel_owner.label.clone(),
                    path: channel_owner.path.clone(),
                    track: channel_owner.track.clone(),
                    kind: "mixer",
                    interface: None,
                },
                ChannelControlSlot::Effect { tap, entry, .. }
                | ChannelControlSlot::Send { tap, entry } => {
                    let key = index.mixer_entry_keys(channel_slot, tap)[entry];
                    let label = match &channel.chains[tap.slot()][entry] {
                        Entry::Effect(effect) => effect.name.clone(),
                        Entry::Send(send) => format!("Send: {}", send.target),
                    };
                    let mut path = channel_owner.path.clone();
                    path.push(match tap {
                        MixerTap::Pre => "Pre-Effects".into(),
                        MixerTap::Post => "Post-Effects".into(),
                    });
                    path.push(label.clone());
                    &Owner {
                        key: format!("{ENTRY_PREFIX}{}", key.score_target_id(document)),
                        label,
                        path,
                        mixer_channel: channel_owner.mixer_channel.clone(),
                        mixer_entry_index: Some(entry),
                        blue_x7: false,
                        eligible: mixer.enabled,
                        live: mixer.enabled
                            && match &channel.chains[tap.slot()][entry] {
                                Entry::Effect(effect) => effect.enabled && !effect.code.is_empty(),
                                Entry::Send(send) => send.enabled,
                            },
                        menu: mixer.enabled,
                        track: channel_owner.track.clone(),
                        kind: "mixer",
                        interface: match &channel.chains[tap.slot()][entry] {
                            Entry::Effect(effect) => Some(&effect.interface),
                            Entry::Send(_) => None,
                        },
                    }
                }
            };
            visit(
                Location::Mixer(channel_slot, slot),
                owner,
                control,
                "continuous",
            );
        }
    }
}

pub(super) fn inventory(
    data: &BlueData,
    index: &IdentityIndex,
    document: &Arc<str>,
) -> Vec<AutomationParameter> {
    let mut parameters = vec![];
    visit(data, index, document, |_, owner, control, policy| {
        parameters.push(owner.project(control, policy));
    });
    // Layer references are unqualified. Never advertise an ambiguous ID as assignable.
    let mut counts = HashMap::new();
    for p in &parameters {
        *counts.entry(p.id.clone()).or_insert(0usize) += 1;
    }
    for p in &mut parameters {
        if counts[&p.id] != 1 {
            p.eligible = false;
            p.menu = false;
        }
    }
    parameters
}

pub(in crate::project) fn locate(
    data: &BlueData,
    index: &IdentityIndex,
    document: &Arc<str>,
    owner: &str,
    id: &str,
) -> Result<Location, EditError> {
    let mut location = None;
    let mut ambiguous = false;
    visit(data, index, document, |at, candidate, control, _| {
        if candidate.key == owner && control.id == id {
            ambiguous |= location.replace(at).is_some();
        }
    });
    location
        .filter(|_| !ambiguous)
        .ok_or(EditError::InvalidAutomationTarget)
}

pub(super) fn replace(
    data: &mut BlueData,
    index: &IdentityIndex,
    document: &Arc<str>,
    parameter: &AutomationParameter,
) -> Result<(), EditError> {
    let automation = locate(data, index, document, &parameter.owner, &parameter.id)?
        .automation_mut(data)
        .ok_or(EditError::InvalidAutomationTarget)?;
    automation.enabled = parameter.enabled;
    automation.points.clone_from(&parameter.points);
    automation.fixed = parameter.fixed;
    automation.set_color(parameter.color);
    Ok(())
}
