//! Send authoring and clipboard operations on the mixed chain.
use super::{
    Automation, Entry, Mixer, MixerChannelSlot, MixerEdit, MixerRoutingIssue, MixerTap, Send,
    editing::MixerAction, routing::RoutingGraph,
};
use crate::project::{
    EditError, ProjectDocument,
    bsb::editing::project_binding_ids,
    editing::identity::{MixerEntryLocation, NodeId},
    operation::named,
    xml::{Element, Writer},
};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::{collections::HashSet, mem};

/// Authored amount and route status for one send. The chain entry retains the
/// authored destination label, including when the route cannot resolve.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MixerSend {
    pub destination: Option<String>,
    pub issue: Option<MixerRoutingIssue>,
    pub amount: f64,
    pub amount_automated: bool,
    pub parameter_id: String,
}

/// Candidate owner for a send move. Pre and Post share the same route policy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MixerSendMoveChoice {
    pub id: String,
    pub name: String,
    pub issue: Option<MixerRoutingIssue>,
}

const TRANSFER_VERSION: u8 = 1;

/// An independent copy retains a curve, but never owns the original Score
/// assignments. Only the source document can resolve its destination key.
#[derive(Retained, Clone, Debug)]
pub struct SendTransfer {
    document: String,
    destination: String,
    send: Box<Send>,
}

impl SendTransfer {
    /// Stable identity of the destination in the source document.
    pub fn destination(&self) -> &str {
        &self.destination
    }
}

impl Serialize for SendTransfer {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Fields<'a> {
            version: u8,
            document: &'a str,
            destination: &'a str,
            send_xml: String,
        }

        Fields {
            version: TRANSFER_VERSION,
            document: &self.document,
            destination: &self.destination,
            send_xml: self.send.transfer_xml(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SendTransfer {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Fields {
            version: u8,
            document: String,
            destination: String,
            send_xml: String,
        }

        let fields: Fields = named(deserializer)?;
        if fields.version != TRANSFER_VERSION {
            return Err(de::Error::custom(EditError::InvalidSendTransfer));
        }
        let send = Send::read_transfer(&fields.send_xml).map_err(de::Error::custom)?;
        Ok(Self {
            document: fields.document,
            destination: fields.destination,
            send: Box::new(send),
        })
    }
}

impl Send {
    fn transfer_xml(&self) -> String {
        let mut writer = Writer::default();
        self.write(&mut writer);
        writer.finish()
    }

    fn read_transfer(xml: &str) -> Result<Self, EditError> {
        let invalid = EditError::InvalidSendTransfer;
        let node = Element::parse(xml).map_err(|_| invalid)?;
        if node.name != "send" {
            return Err(invalid);
        }
        let mut warnings = vec![];
        let Entry::Send(send) = Entry::read(&node, false, &mut warnings).map_err(|_| invalid)?
        else {
            return Err(invalid);
        };
        if !warnings.is_empty()
            || send.id.is_empty()
            || check_amount(send.level).is_err()
            || send.transfer_xml() != xml
        {
            return Err(invalid);
        }
        Ok(*send)
    }
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum SendAction {
    Destination {
        key: NodeId,
        destination: String,
    },
    Amount {
        key: NodeId,
        amount: f64,
        fixed: f64,
    },
}

impl ProjectDocument {
    /// Capture a send from the current revision without modifying the project.
    pub fn copy_send(&self, target: &str) -> Result<SendTransfer, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (key, location) = self.resolve_mixer_entry(target)?;
        let send = send_at(&project.mixer, location)?;
        check_amount(send.level)?;
        let graph = RoutingGraph::new(&project.mixer, &self.identities);
        let destination = graph
            .resolve()
            .send_destination(key)
            .map_err(EditError::MixerRouting)?;
        let mut send = send.clone();
        // Removal preserves the previous automated value in project history.
        // The detached XML reader uses the manual level for a dormant lane.
        if !send.automation.enabled {
            send.automation.fixed = send.level;
        }
        Send::read_transfer(&send.transfer_xml())?;
        Ok(SendTransfer {
            document: self.document.clone(),
            destination: self.mixer_channel_id(destination),
            send: Box::new(send),
        })
    }

    pub fn mixer_send_move_choices(
        &self,
        target: &str,
    ) -> Result<Vec<MixerSendMoveChoice>, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (key, location) = self.resolve_mixer_entry(target)?;
        let send = send_at(&project.mixer, location)?;
        let graph = RoutingGraph::new(&project.mixer, &self.identities);
        let routes = graph.resolve();
        let mut choices = routes.send_move_choices(key, |key| self.mixer_channel_id(key));
        if check_amount(send.level).is_err() {
            for choice in &mut choices {
                choice
                    .issue
                    .get_or_insert(MixerRoutingIssue::InvalidSendAmount);
            }
        }
        Ok(choices)
    }

    pub(super) fn apply_send_edit(
        &mut self,
        edit: &MixerEdit,
    ) -> Result<Option<MixerAction>, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let mixer = &project.mixer;
        let action = match edit {
            MixerEdit::AddSend {
                channel,
                tap,
                destination,
            } => {
                let (owner, channel) = self.resolve_mixer_channel(channel)?;
                let (target, _) = self.resolve_mixer_channel(destination)?;
                let graph = RoutingGraph::new(mixer, &self.identities);
                let name = graph
                    .resolve()
                    .send_target_name(owner, target, None)
                    .map_err(EditError::MixerRouting)?;
                let to = chain_end(mixer, channel, *tap);
                let mut automation = Automation::default();
                automation.fixed = 1.0;
                self.insert_send(
                    to,
                    Send {
                        target: name,
                        level: 1.0,
                        enabled: true,
                        id: String::new(),
                        label: Default::default(),
                        automation,
                    },
                )?
            }
            MixerEdit::MoveSend {
                target,
                channel,
                tap,
            } => {
                let (key, from) = self.resolve_mixer_entry(target)?;
                let (owner, channel) = self.resolve_mixer_channel(channel)?;
                self.validate_mixer_send_move(key, owner, from)?;
                if from.channel == channel && from.tap == *tap {
                    return Ok(None);
                }
                let to = chain_end(mixer, channel, *tap);
                self.move_mixer_entry(key, from, to)?
            }
            MixerEdit::SetSendDestination {
                target,
                destination,
            } => {
                let (key, from) = self.resolve_mixer_entry(target)?;
                let send = send_at(mixer, from)?;
                let (destination, _) = self.resolve_mixer_channel(destination)?;
                let owner = self.identities.mixer_channel_key(from.channel);
                let graph = RoutingGraph::new(mixer, &self.identities);
                let name = graph
                    .resolve()
                    .send_target_name(owner, destination, None)
                    .map_err(EditError::MixerRouting)?;
                if send.target == name {
                    return Ok(None);
                }
                self.apply_send_change(SendAction::Destination {
                    key,
                    destination: name,
                })?
            }
            MixerEdit::SetSendAmount { target, amount } => {
                let (key, from) = self.resolve_mixer_entry(target)?;
                let send = send_at(mixer, from)?;
                check_amount(*amount)?;
                if send.automation.enabled {
                    return Err(EditError::AutomatedMixerSendAmount);
                }
                if send.level == *amount {
                    return Ok(None);
                }
                self.apply_send_change(SendAction::Amount {
                    key,
                    amount: *amount,
                    fixed: *amount,
                })?
            }
            MixerEdit::DuplicateSend { target } => {
                let (_, from) = self.resolve_mixer_entry(target)?;
                let owner = self.identities.mixer_channel_key(from.channel);
                let transfer = self.copy_send(target)?;
                self.paste_send(
                    owner,
                    MixerEntryLocation {
                        index: from.index + 1,
                        ..from
                    },
                    &transfer,
                )?
            }
            MixerEdit::PasteSend {
                channel,
                tap,
                after,
                send,
            } => {
                let (owner, channel) = self.resolve_mixer_channel(channel)?;
                let mut to = chain_end(mixer, channel, *tap);
                if let Some(anchor) = after {
                    let (_, location) = self.resolve_mixer_entry(anchor)?;
                    if location.channel != to.channel || location.tap != to.tap {
                        return Err(EditError::MixerEntryIndex);
                    }
                    to.index = location.index + 1;
                }
                self.paste_send(owner, to, send)?
            }
            _ => unreachable!("only send edits are dispatched here"),
        };
        Ok(Some(action))
    }

    pub(super) fn validate_mixer_send_move(
        &self,
        send: NodeId,
        owner: NodeId,
        from: MixerEntryLocation,
    ) -> Result<(), EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        check_amount(send_at(&project.mixer, from)?.level)?;
        let graph = RoutingGraph::new(&project.mixer, &self.identities);
        graph
            .resolve()
            .validate_send_move(send, owner)
            .map_err(EditError::MixerRouting)
    }

    pub(super) fn swap_send(&mut self, action: &mut SendAction) -> Result<(), EditError> {
        let key = match action {
            SendAction::Destination { key, .. } | SendAction::Amount { key, .. } => *key,
        };
        let location = self
            .identities
            .mixer_entry_location(key)
            .ok_or(EditError::HistoryStateMismatch)?;
        let Entry::Send(send) = &mut self.mixer_chain_mut(location)[location.index] else {
            return Err(EditError::HistoryStateMismatch);
        };
        match action {
            SendAction::Destination { destination, .. } => {
                mem::swap(&mut send.target, destination);
            }
            SendAction::Amount { amount, fixed, .. } => {
                mem::swap(&mut send.level, amount);
                mem::swap(&mut send.automation.fixed, fixed);
            }
        }
        Ok(())
    }

    fn apply_send_change(&mut self, mut action: SendAction) -> Result<MixerAction, EditError> {
        self.swap_send(&mut action)?;
        Ok(MixerAction::Send(action))
    }

    fn paste_send(
        &mut self,
        owner: NodeId,
        location: MixerEntryLocation,
        transfer: &SendTransfer,
    ) -> Result<MixerAction, EditError> {
        let send = self.prepare_send_copy(owner, transfer)?;
        self.insert_send(location, send)
    }

    pub(super) fn prepare_send_copy(
        &self,
        owner: NodeId,
        transfer: &SendTransfer,
    ) -> Result<Send, EditError> {
        if self.document != transfer.document {
            return Err(EditError::WrongDocument);
        }
        check_amount(transfer.send.level)?;
        let (destination, _) = self.resolve_mixer_channel(&transfer.destination)?;
        let project = self.project().ok_or(EditError::NoProject)?;
        let graph = RoutingGraph::new(&project.mixer, &self.identities);
        let name = graph
            .resolve()
            .send_target_name(owner, destination, None)
            .map_err(EditError::MixerRouting)?;
        let mut send = (*transfer.send).clone();
        send.target = name;
        send.automation.enabled = false;
        send.automation.fixed = send.level;
        Ok(send)
    }

    fn insert_send(
        &mut self,
        location: MixerEntryLocation,
        mut send: Send,
    ) -> Result<MixerAction, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        send.rekey_parameter(self.revision(), &mut project_binding_ids(project));
        self.insert_mixer_entry(location, Entry::Send(Box::new(send)))
    }
}

impl Send {
    pub(super) fn rekey_parameter(&mut self, revision: u32, reserved: &mut HashSet<String>) {
        self.id = (0..)
            .map(|suffix| format!("mixer-send-{revision}-parameter-{suffix}"))
            .find(|id| *id != self.id && reserved.insert(id.clone()))
            .expect("finite binding set");
    }
}

fn check_amount(amount: f64) -> Result<(), EditError> {
    if (0.0..=1.0).contains(&amount) {
        Ok(())
    } else {
        Err(EditError::InvalidMixerSendAmount)
    }
}

fn chain_end(mixer: &Mixer, channel: MixerChannelSlot, tap: MixerTap) -> MixerEntryLocation {
    MixerEntryLocation {
        channel,
        tap,
        index: mixer.channel(channel).chains[tap.slot()].len(),
    }
}

fn send_at(mixer: &Mixer, location: MixerEntryLocation) -> Result<&Send, EditError> {
    match &mixer.channel(location.channel).chains[location.tap.slot()][location.index] {
        Entry::Send(send) => Ok(send),
        Entry::Effect(_) => Err(EditError::WrongMixerSendKind),
    }
}
