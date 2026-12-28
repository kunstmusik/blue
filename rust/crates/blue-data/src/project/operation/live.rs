//! Only typed mutations known to preserve the sounding graph can reconcile.
use super::{UndoOperation, UndoRecord};
use crate::project::{
    ArrangementEdit, BlueX7Edit, BsbEdit, BsbInterface, EffectEdit, LayerEdit, LiveMixerGain,
    MixerEdit, MixerTap, ProjectDocument, ProjectOpcodeEdit,
    editing::target_key,
    instrument::{BSB, GENERIC, editing::ArrangementAction},
    mixer::{Entry, MixerAction, MixerChannelSlot},
    opcode::OpcodeOwner,
    score::layers::LayerAction,
    score::{
        machine::editing::{MachineEdit, MachineTextField},
        selection::{SelectionAction, SelectionEdit},
        sound_object_editing::{SoundObjectAction, SoundObjectEdit},
    },
};

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveEdit {
    ManagedInput,
    /// A saved input preference or a phrase for future triggers. No input
    /// target or compiled value changes, so queued notes stay valid.
    Preference,
    /// A control edit whose changed values all have a channel.
    Manual,
    /// A control edit with a value that a running pass holds in compiled form.
    Compiled,
    Gates,
    /// An effect switched on or off.
    Bypass,
    /// A stored setting with nothing to hear.
    Stored,
    MixerEffects,
    MixerRouting,
    /// Whole-route intent, including insert placement, private code and paired selectors.
    MixerStructure,
    MixerSendAmount,
    MixerSendEnabled,
    Automation,
    ScheduledNoteMove,
    Orchestra,
    Clips,
    /// One step holding several kinds of control or Mixer edit.
    Mixed {
        /// Part of it only the next Play takes.
        structural: bool,
        /// It changes routes.
        routes: bool,
        /// It changes the Master Post chain.
        effects: bool,
    },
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
    Selector(String, Box<LiveMixerGain>),
    /// A preset recalled on the Machine of a placement.
    MachinePreset(String, Box<BsbInterface>),
}

impl Candidate {
    pub(super) fn resolve(self, document: &ProjectDocument) -> Option<LiveEdit> {
        match self {
            Self::Incompatible => None,
            Self::Classified(kind) => Some(kind),
            Self::Selector(target, before) => Some(
                if selector_binding(document, &target).as_ref() == Some(before.as_ref()) {
                    LiveEdit::MixerStructure
                } else {
                    LiveEdit::Compiled
                },
            ),
            Self::Preset(owner, before) => {
                let after = document.bsb_interface(&owner).ok()?;
                Some(recalled(*before, after))
            }
            Self::MachinePreset(target, before) => {
                let after = document.machine_sound(&target).ok()?.interface;
                Some(recalled(*before, after))
            }
        }
    }
}

impl UndoOperation {
    pub(super) fn live_edit_candidate(&self, document: &ProjectDocument) -> Candidate {
        if self.is_silent() {
            return Candidate::Classified(LiveEdit::Stored);
        }
        let kind = match self {
            Self::BlueLive(action) if action.is_preference() => Some(LiveEdit::Preference),
            // Preparing a new trigger reads the edited phrase. Already accepted
            // input, including held MIDI keys, keeps its original lease.
            Self::BlueLivePianoRoll { .. } | Self::BlueLivePatternGrid { .. } => {
                Some(LiveEdit::Preference)
            }
            Self::MidiInput(_) | Self::BlueLive(_) => Some(LiveEdit::ManagedInput),
            Self::Mixer(MixerAction::Edit(edit)) => match edit {
                MixerEdit::SetChannelLevel { .. }
                | MixerEdit::SetPanValue { .. }
                | MixerEdit::SetPanLaw { .. }
                | MixerEdit::SetPanBoost { .. }
                | MixerEdit::SetPanMode { .. } => Some(LiveEdit::Manual),
                MixerEdit::SetSendAmount { .. } => Some(LiveEdit::MixerSendAmount),
                MixerEdit::SetChannelGates { .. } => Some(LiveEdit::Gates),
                MixerEdit::SetEntryEnabled { target, .. } => {
                    Some(if mixer_send(document, target) {
                        LiveEdit::MixerSendEnabled
                    } else {
                        LiveEdit::Bypass
                    })
                }
                MixerEdit::SetEnabled { .. }
                | MixerEdit::SetPanningEnabled { .. }
                | MixerEdit::SetMetersEnabled { .. }
                | MixerEdit::SetExtraRenderTime { .. } => Some(LiveEdit::Compiled),
                MixerEdit::SetMeterProfile { .. } => Some(LiveEdit::Stored),
                MixerEdit::SetOutput { .. } | MixerEdit::SetSendDestination { .. } => {
                    Some(LiveEdit::MixerRouting)
                }
                MixerEdit::MoveEntry { target, tap, .. }
                    if single_send_move(document, target, None, *tap) =>
                {
                    Some(LiveEdit::MixerRouting)
                }
                MixerEdit::MoveEntryTo {
                    target,
                    channel,
                    tap,
                    ..
                }
                | MixerEdit::MoveSend {
                    target,
                    channel,
                    tap,
                } if single_send_move(document, target, Some(channel), *tap) => {
                    Some(LiveEdit::MixerRouting)
                }
                MixerEdit::AddEffect { channel, tap, .. }
                | MixerEdit::PasteEffect { channel, tap, .. }
                | MixerEdit::PasteEffectBefore { channel, tap, .. }
                    if *tap == MixerTap::Post
                        && document
                            .resolve_mixer_channel(channel)
                            .is_ok_and(|(_, slot)| slot == MixerChannelSlot::Master) =>
                {
                    Some(LiveEdit::MixerEffects)
                }
                // Selector moves and copies carry the complete bank, including
                // at Master Post. Qualification still checks the destination.
                MixerEdit::MoveEntryTo { target, .. }
                | MixerEdit::MoveEntry { target, .. }
                | MixerEdit::DuplicateEffect { target }
                | MixerEdit::RemoveEntry { target }
                    if selector_binding(document, target).is_some() =>
                {
                    Some(LiveEdit::MixerStructure)
                }
                MixerEdit::MoveEntryTo {
                    target,
                    channel,
                    tap: MixerTap::Post,
                    ..
                } if master_post_effect(document, target)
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
                | MixerEdit::RemoveEntry { target }
                    if master_post_effect(document, target) =>
                {
                    Some(LiveEdit::MixerEffects)
                }
                MixerEdit::EditEffect { target, edits }
                    if master_post_effect(document, target)
                        && edits.iter().all(|edit| {
                            matches!(edit, EffectEdit::Definition { .. }) || opcode_body(edit)
                        }) =>
                {
                    Some(LiveEdit::MixerEffects)
                }
                MixerEdit::EditEffect { target, edits }
                    if private_body_edit(document, target, edits) =>
                {
                    Some(LiveEdit::MixerStructure)
                }
                // A selector and its knob require a single private routing
                // publication. A compiled startup pass has no such writer.
                MixerEdit::EditEffect { target, edits }
                    if selector_controls_edit(document, target, edits) =>
                {
                    if let Some(binding) = selector_binding(document, target) {
                        return Candidate::Selector(target.clone(), Box::new(binding));
                    }
                    Some(LiveEdit::Compiled)
                }
                // Only widget changes can use the separate continuous control path.
                MixerEdit::EditEffect { target, edits } => Some(
                    (document.effect_snapshot(target).ok())
                        .and_then(|effect| {
                            edits.iter().try_fold(LiveEdit::Stored, |class, edit| {
                                let EffectEdit::Widget { edit } = edit else {
                                    return None;
                                };
                                let next = widget_edit(Some(&effect.interface), edit)?;
                                Some(match (class, next) {
                                    (LiveEdit::Compiled, _) | (_, LiveEdit::Compiled) => {
                                        LiveEdit::Compiled
                                    }
                                    (LiveEdit::Stored, next) => next,
                                    (class, _) => class,
                                })
                            })
                        })
                        .unwrap_or(LiveEdit::Compiled),
                ),
                // Names make no sound.
                MixerEdit::RenameSubchannel { .. } | MixerEdit::RenameGroup { .. } => {
                    Some(LiveEdit::Stored)
                }
                // These are placement intents. Only a qualified dynamic
                // pass may apply them. Preserve the class through Undo and
                // Redo even when the source or destination no longer exists.
                MixerEdit::AddSubchannel {}
                | MixerEdit::RemoveSubchannel { .. }
                | MixerEdit::AddSend { .. }
                | MixerEdit::MoveSend { .. }
                | MixerEdit::DuplicateSend { .. }
                | MixerEdit::PasteSend { .. }
                | MixerEdit::PasteChainEntries { .. }
                | MixerEdit::MoveEntry { .. }
                | MixerEdit::MoveEntryTo { .. }
                | MixerEdit::RemoveEntry { .. }
                | MixerEdit::AddEffect { .. }
                | MixerEdit::DuplicateEffect { .. }
                | MixerEdit::PasteEffect { .. }
                | MixerEdit::PasteEffectBefore { .. } => Some(LiveEdit::MixerStructure),
            },
            Self::Layer {
                target,
                action: LayerAction::Edit(LayerEdit::SetMuted { .. } | LayerEdit::SetSolo { .. }),
            } => Some(if document.layer_uses_audio_gates(target) {
                LiveEdit::Gates
            } else {
                LiveEdit::Compiled
            }),
            // A pass keeps the Track instruments it compiled, so whatever it
            // cannot take live is heard at the next Play and never stops it.
            Self::Layer {
                action:
                    LayerAction::Edit(
                        LayerEdit::SetInstrument { .. }
                        | LayerEdit::NewInstrument { .. }
                        | LayerEdit::ClearInstrument,
                    ),
                ..
            } => Some(LiveEdit::Compiled),
            Self::Arrangement(ArrangementAction::Edit(ArrangementEdit::Opcode {
                target, ..
            })) if on_track(target) => Some(LiveEdit::Compiled),
            // The pass keeps what it compiled. These are heard at the next Play.
            Self::Arrangement(ArrangementAction::Edit(
                ArrangementEdit::SetEnabled { .. }
                | ArrangementEdit::Add {}
                | ArrangementEdit::AddAt { .. }
                | ArrangementEdit::AddBsb {}
                | ArrangementEdit::AddPython {}
                | ArrangementEdit::AddJavaScript {}
                | ArrangementEdit::AddBlueX7 {}
                | ArrangementEdit::Paste { .. }
                | ArrangementEdit::ImportInstrument { .. }
                | ArrangementEdit::Renumber { .. }
                | ArrangementEdit::Remove { .. },
            )) => Some(LiveEdit::Compiled),
            // A name makes no sound.
            Self::Arrangement(ArrangementAction::Edit(ArrangementEdit::Rename { .. })) => {
                Some(LiveEdit::Stored)
            }
            Self::Structure(action) if action.changes_tracks(document) => Some(LiveEdit::Compiled),
            Self::Arrangement(ArrangementAction::Edit(ArrangementEdit::Bsb { target, edit })) => {
                let Ok(interface) = document.bsb_interface(target) else {
                    return Candidate::Incompatible;
                };
                if matches!(edit, BsbEdit::Recall { .. }) {
                    return Candidate::Preset(target.clone(), Box::new(interface));
                }
                widget_edit(Some(&interface), edit)
                    .or_else(|| on_track(target).then_some(LiveEdit::Compiled))
            }
            // A whole voice also restores the default post code, which is compiled.
            Self::Arrangement(ArrangementAction::Edit(ArrangementEdit::BlueX7 {
                target,
                edit,
            })) => Some(
                if matches!(
                    edit,
                    BlueX7Edit::ResetVoice {} | BlueX7Edit::ImportSysex { .. }
                ) && !document.blue_x7_has_default_post(target)
                {
                    LiveEdit::Compiled
                } else {
                    LiveEdit::Manual
                },
            ),
            // Each private channel of a Machine takes its values and curves.
            // Its code and layout are compiled, so a pass keeps what it has.
            Self::SoundObject {
                target,
                action: SoundObjectAction::Edit(SoundObjectEdit::Machine { edit }),
            } => match edit {
                MachineEdit::Bsb { edit, phase } => {
                    let Ok(sound) = document.machine_sound(target) else {
                        return Candidate::Incompatible;
                    };
                    let interface = sound.interface;
                    Some(match &**edit {
                        BsbEdit::Recall { .. } => {
                            return Candidate::MachinePreset(target.clone(), Box::new(interface));
                        }
                        // An automated control takes a point at the phase.
                        edit if phase.is_some() && interface.sets_parameters(edit) => {
                            LiveEdit::Manual
                        }
                        edit => widget_edit(Some(&interface), edit).unwrap_or(LiveEdit::Compiled),
                    })
                }
                MachineEdit::SetParameterValue { .. } => Some(LiveEdit::Manual),
                MachineEdit::SetAutomation { .. } => Some(LiveEdit::Automation),
                // Edit Mode only changes the editor.
                MachineEdit::SetInterfaceEditEnabled { .. } => Some(LiveEdit::Stored),
                MachineEdit::SetConfiguration {
                    output,
                    score_mode,
                    language,
                    ..
                } => {
                    let Ok(sound) = document.machine_sound(target) else {
                        return Candidate::Incompatible;
                    };
                    Some(
                        if (sound.output, sound.score_mode, sound.language)
                            == (*output, *score_mode, *language)
                        {
                            LiveEdit::Stored
                        } else {
                            LiveEdit::Compiled
                        },
                    )
                }
                MachineEdit::SetText { field, .. } => Some(machine_text([*field])),
                MachineEdit::SetTexts { changes } => {
                    Some(machine_text(changes.iter().map(|change| change.field)))
                }
                MachineEdit::Opcode { .. } => Some(LiveEdit::Compiled),
            },
            Self::Text { edit, .. } => edit.instrument.as_ref().and_then(|edit| {
                if on_track(&edit.target) {
                    let now = document.track_instrument_target(&edit.target)?;
                    let code_kept = now.text.as_ref().is_none_or(|text| *text == edit.text)
                        && [
                            (&edit.global_orc, &now.global_orc),
                            (&edit.global_sco, &now.global_sco),
                            (&edit.always_on, &now.always_on),
                        ]
                        .into_iter()
                        .all(|(next, now)| next.is_none() || next == now);
                    return Some(if code_kept {
                        LiveEdit::Stored
                    } else {
                        LiveEdit::Compiled
                    });
                }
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
            Self::NoteProcessors { target, .. } => {
                clip_only_note_processor(document, target).then_some(LiveEdit::Clips)
            }
            Self::Selection(SelectionAction::Edit(SelectionEdit::ReplaceShared { id, .. })) => {
                document
                    .project()
                    .is_some_and(|project| {
                        project
                            .score
                            .library_id_is_clip_only(id, project.clips.as_ref())
                    })
                    .then_some(LiveEdit::Clips)
            }
            // Scheduled note replacement addresses one placed voice. A Pattern
            // source can generate many occurrences of the same authored note.
            Self::PianoRoll {
                source_row: None,
                action,
                ..
            } if action.is_single_note_move() => Some(LiveEdit::ScheduledNoteMove),
            _ => None,
        };
        kind.map_or(Candidate::Incompatible, Candidate::Classified)
    }
}

fn clip_only_note_processor(
    document: &ProjectDocument,
    target: &crate::project::NoteProcessorTarget,
) -> bool {
    let crate::project::NoteProcessorTarget::Layer { target } = target else {
        return false;
    };
    let Some(key) = target
        .strip_prefix("layer:")
        .and_then(|id| target_key(&document.document, id))
    else {
        return false;
    };
    let Some(path) = document
        .identities
        .score_path(key, crate::project::editing::identity::Kind::Layer)
    else {
        return false;
    };
    document
        .project()
        .is_some_and(|project| project.score.layer_has_no_score_items(&path))
}

fn on_track(target: &str) -> bool {
    target.starts_with("layer:")
}

/// Comments are never compiled.
fn machine_text(fields: impl IntoIterator<Item = MachineTextField>) -> LiveEdit {
    if fields
        .into_iter()
        .all(|field| field == MachineTextField::Comment)
    {
        LiveEdit::Stored
    } else {
        LiveEdit::Compiled
    }
}

fn recalled(before: BsbInterface, after: BsbInterface) -> LiveEdit {
    if before.matches_except_bound_values(after) {
        LiveEdit::Manual
    } else {
        LiveEdit::Compiled
    }
}

/// A value edit of one widget, or `None` for a design change. Recall is
/// classified by comparing the interface before and after.
fn widget_edit(interface: Option<&BsbInterface>, edit: &BsbEdit) -> Option<LiveEdit> {
    match edit {
        BsbEdit::SetValue { .. }
        | BsbEdit::SetChecked { .. }
        | BsbEdit::SelectItem { .. }
        | BsbEdit::SetSlider { .. }
        | BsbEdit::SetX { .. }
        | BsbEdit::SetY { .. }
        | BsbEdit::SetXy { .. } => Some(
            if interface.is_some_and(|i| i.numeric_parameter_ids(edit).is_some()) {
                LiveEdit::Manual
            } else {
                LiveEdit::Compiled
            },
        ),
        BsbEdit::SetText { .. } | BsbEdit::SetChannel { .. } | BsbEdit::SetLine { .. } => {
            Some(LiveEdit::Compiled)
        }
        // Preset storage has no sound of its own.
        BsbEdit::Presets { .. } => Some(LiveEdit::Stored),
        BsbEdit::Recall { .. }
        | BsbEdit::MakeGroup { .. }
        | BsbEdit::BreakGroup { .. }
        | BsbEdit::PasteWidgets { .. }
        | BsbEdit::AddWidget { .. }
        | BsbEdit::RemoveWidgets { .. }
        | BsbEdit::RenameWidget { .. }
        | BsbEdit::MoveWidgets { .. }
        | BsbEdit::ResizeFrom { .. }
        | BsbEdit::Resize { .. }
        | BsbEdit::SetGrid { .. }
        | BsbEdit::SetProperty { .. }
        | BsbEdit::DropdownItem { .. }
        | BsbEdit::LineDefinition { .. } => None,
    }
}

fn opcode_body(edit: &EffectEdit) -> bool {
    matches!(
        edit,
        EffectEdit::Opcode {
            edit: ProjectOpcodeEdit::Edit {
                code: Some(_),
                name: None,
                inputs: None,
                out_types: None,
                ..
            }
        }
    )
}

// The effect dialog appends its current Definition on OK. Only an unchanged
// definition can accompany the opcode edits. This is an intent, not proof
// of a gain: the running layout still checks identity, callers and code.
fn private_body_edit(document: &ProjectDocument, target: &str, edits: &[EffectEdit]) -> bool {
    let (bodies, definition) = match edits {
        [bodies @ .., definition @ EffectEdit::Definition { .. }] => (bodies, Some(definition)),
        _ => (edits, None),
    };
    if bodies.is_empty() || !bodies.iter().all(opcode_body) {
        return false;
    }
    let Ok((_, OpcodeOwner::Effect { effect, .. })) = document.effect_opcode_owner(target) else {
        return false;
    };
    effect.opcodes.len() == 1 && unchanged_definition(effect, definition)
}

fn selector_controls_edit(document: &ProjectDocument, target: &str, edits: &[EffectEdit]) -> bool {
    let (widgets, definition) = match edits {
        [widgets @ .., definition @ EffectEdit::Definition { .. }] => (widgets, Some(definition)),
        _ => (edits, None),
    };
    let mut text = false;
    for edit in widgets {
        match edit {
            EffectEdit::Widget {
                edit: BsbEdit::SetText { .. },
            } => text = true,
            EffectEdit::Widget {
                edit: BsbEdit::SetValue { .. },
            } => {}
            _ => return false,
        }
    }
    (text || (!widgets.is_empty() && definition.is_some())) && document.effect_opcode_owner(target).is_ok_and(|(_, owner)| {
        matches!(owner, OpcodeOwner::Effect { effect, .. } if effect.interface.requires_string_channels() && unchanged_definition(effect, definition))
    })
}

fn unchanged_definition(
    effect: &crate::project::mixer::Effect,
    definition: Option<&EffectEdit>,
) -> bool {
    match definition {
        None => true,
        Some(EffectEdit::Definition {
            name,
            inputs,
            outputs,
            modern,
            code,
            comments,
        }) => {
            *name == effect.name
                && *inputs == effect.inputs
                && *outputs == effect.outputs
                && *modern == effect.modern
                && *code == effect.code
                && comments == effect.comments()
        }
        _ => false,
    }
}

// This identifies an authored intent. Only an empty-start Score pass
// can prove the private ports and issue the complete routing proposal.
fn selector_binding(document: &ProjectDocument, target: &str) -> Option<LiveMixerGain> {
    let (
        _,
        OpcodeOwner::Effect {
            effect, location, ..
        },
    ) = document.effect_opcode_owner(target).ok()?
    else {
        return None;
    };
    if !LiveMixerGain::selector_site(location.channel, location.tap) {
        return None;
    }
    let (binding, _) = LiveMixerGain::cold_selector(effect)?;
    Some(binding)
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

// This identifies an authored routing gesture. The running layout still
// decides whether this key actually owns both taps of its source.
fn single_send_move(
    document: &ProjectDocument,
    target: &str,
    channel: Option<&str>,
    tap: MixerTap,
) -> bool {
    let Ok((_, location)) = document.resolve_mixer_entry(target) else {
        return false;
    };
    let MixerChannelSlot::Source(index) = location.channel else {
        return false;
    };
    location.tap != tap
        && channel.is_none_or(|id| {
            document
                .resolve_mixer_channel(id)
                .is_ok_and(|(_, slot)| slot == location.channel)
        })
        && document.project().is_some_and(|project| {
            let chains = &project.mixer.sources[index].chains;
            chains[0].len() + chains[1].len() == 1
                && matches!(chains[location.tap.slot()].first(), Some(Entry::Send(_)))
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
