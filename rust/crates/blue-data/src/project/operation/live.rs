//! Only typed mutations known to preserve the sounding graph can reconcile.
use super::{UndoOperation, UndoRecord};
use crate::project::{
    ArrangementEdit, BlueX7Edit, BsbEdit, BsbInterface, EffectEdit, LayerEdit, MixerEdit, MixerTap,
    ProjectDocument,
    editing::target_key,
    instrument::{BSB, GENERIC, editing::ArrangementAction},
    mixer::{Entry, MixerAction, MixerChannelSlot},
    score::layers::LayerAction,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveEdit {
    ManagedInput,
    Manual,
    Gates,
    MixerEffects,
    MixerRouting,
    MixerSendAmount,
    MixerSendEnabled,
    Automation,
    ScheduledNoteMove,
    Orchestra,
    Clips,
}

impl UndoRecord {
    /// Classification of a successful change, shared by commit, undo and redo.
    /// Compiled bindings and the current automation owner still need validation.
    pub fn live_edit(&self) -> Option<LiveEdit> {
        self.live_edit
    }
}

pub(super) enum Candidate {
    Incompatible,
    Classified(LiveEdit),
    Preset(String, Box<BsbInterface>),
}

impl Candidate {
    pub(super) fn resolve(self, document: &ProjectDocument) -> Option<LiveEdit> {
        match self {
            Self::Incompatible => None,
            Self::Classified(kind) => Some(kind),
            Self::Preset(owner, before) => {
                let after = document.bsb_interface(&owner).ok()?;
                before
                    .matches_except_bound_values(after)
                    .then_some(LiveEdit::Manual)
            }
        }
    }
}

impl UndoOperation {
    pub(super) fn live_edit_candidate(&self, document: &ProjectDocument) -> Candidate {
        let kind = match self {
            Self::MidiInput(_) | Self::BlueLive(_) => Some(LiveEdit::ManagedInput),
            Self::Mixer(MixerAction::Edit(edit)) => match edit {
                MixerEdit::SetChannelLevel { .. } | MixerEdit::SetPanValue { .. } => {
                    Some(LiveEdit::Manual)
                }
                MixerEdit::SetSendAmount { .. } => Some(LiveEdit::MixerSendAmount),
                MixerEdit::SetChannelGates { .. } => Some(LiveEdit::Gates),
                MixerEdit::SetEntryEnabled { target, .. } if mixer_send(document, target) => {
                    Some(LiveEdit::MixerSendEnabled)
                }
                MixerEdit::SetOutput { .. } | MixerEdit::SetSendDestination { .. } => {
                    Some(LiveEdit::MixerRouting)
                }
                MixerEdit::AddEffect { channel, tap, .. }
                | MixerEdit::PasteEffect { channel, tap, .. }
                    if *tap == MixerTap::Post
                        && document
                            .resolve_mixer_channel(channel)
                            .is_ok_and(|(_, slot)| slot == MixerChannelSlot::Master) =>
                {
                    Some(LiveEdit::MixerEffects)
                }
                MixerEdit::MoveEntry {
                    target,
                    tap: MixerTap::Post,
                    ..
                }
                | MixerEdit::DuplicateEffect { target }
                | MixerEdit::SetEntryEnabled { target, .. }
                | MixerEdit::RemoveEntry { target }
                    if master_post_effect(document, target) =>
                {
                    Some(LiveEdit::MixerEffects)
                }
                MixerEdit::EditEffect { target, edits }
                    if master_post_effect(document, target)
                        && edits
                            .iter()
                            .all(|edit| matches!(edit, EffectEdit::Definition { .. })) =>
                {
                    Some(LiveEdit::MixerEffects)
                }
                MixerEdit::EditEffect { target, edits } => document
                    .effect_snapshot(target)
                    .ok()
                    .filter(|effect| {
                        edits.iter().all(|edit| {
                            matches!(edit, EffectEdit::Widget { edit }
                            if effect.interface.numeric_parameter_ids(edit).is_some())
                        })
                    })
                    .map(|_| LiveEdit::Manual),
                _ => None,
            },
            Self::Layer {
                target,
                action: LayerAction::Edit(LayerEdit::SetMuted { .. } | LayerEdit::SetSolo { .. }),
            } if document.layer_uses_audio_gates(target) => Some(LiveEdit::Gates),
            Self::Arrangement(ArrangementAction::Edit(ArrangementEdit::Bsb { target, edit })) => {
                let Ok(interface) = document.bsb_interface(target) else {
                    return Candidate::Incompatible;
                };
                if matches!(edit, BsbEdit::Recall { .. }) {
                    return Candidate::Preset(target.clone(), Box::new(interface));
                }
                interface
                    .numeric_parameter_ids(edit)
                    .map(|_| LiveEdit::Manual)
            }
            // A whole voice also restores the default post code, which is compiled.
            Self::Arrangement(ArrangementAction::Edit(ArrangementEdit::BlueX7 {
                target,
                edit,
            })) => (!matches!(
                edit,
                BlueX7Edit::ResetVoice {} | BlueX7Edit::ImportSysex { .. }
            ) || document.blue_x7_has_default_post(target))
            .then_some(LiveEdit::Manual),
            Self::Text { edit, .. } => edit.instrument.as_ref().and_then(|edit| {
                let key = target_key(&document.document, edit.target.strip_prefix("instrument:")?)?;
                let slot = document.identities.assignment_slot(key)?;
                let assignment = document.project()?.assignment.iter().nth(slot)?;
                let voice = &assignment.instrument;
                let eligible_source = match voice.kind {
                    GENERIC => edit.always_on.is_none(),
                    BSB => {
                        voice.always_on.trim().is_empty()
                            && edit
                                .always_on
                                .as_ref()
                                .is_none_or(|text| text == &voice.always_on)
                    }
                    _ => false,
                };
                (assignment.enabled
                    && eligible_source
                    && edit.text != voice.text
                    && edit
                        .global_orc
                        .as_ref()
                        .is_none_or(|text| text == &voice.global_orc)
                    && edit
                        .global_sco
                        .as_ref()
                        .is_none_or(|text| text == &voice.global_sco))
                .then_some(LiveEdit::Orchestra)
            }),
            Self::PianoRoll { action, .. } if action.is_single_note_move() => {
                Some(LiveEdit::ScheduledNoteMove)
            }
            _ => None,
        };
        kind.map_or(Candidate::Incompatible, Candidate::Classified)
    }
}

fn master_post_effect(document: &ProjectDocument, target: &str) -> bool {
    let Ok((_, location)) = document.resolve_mixer_entry(target) else {
        return false;
    };
    location.channel == MixerChannelSlot::Master
        && location.tap == MixerTap::Post
        && document.project().is_some_and(|project| {
            matches!(
                project.mixer.master.chains[MixerTap::Post.slot()].get(location.index),
                Some(Entry::Effect(_))
            )
        })
}

fn mixer_send(document: &ProjectDocument, target: &str) -> bool {
    let Ok((_, location)) = document.resolve_mixer_entry(target) else {
        return false;
    };
    document.project().is_some_and(|project| {
        project
            .mixer
            .channels()
            .find(|(slot, _)| *slot == location.channel)
            .is_some_and(|(_, channel)| {
                matches!(
                    channel.chains[location.tap.slot()].get(location.index),
                    Some(Entry::Send(_))
                )
            })
    })
}
