//! Ordered project transfers. Every member is prepared against the same
//! destination, with shared reservations for the new controls and widgets.
use super::{
    EditError, EffectTransfer, Entry, MixerEntryLocation, MixerEntryTransfer, MixerTap, NodeId,
    ProjectDocument, allocate_id,
};
use crate::project::{bsb::editing::project_binding_ids, editing::identity::allocate_opcode_keys};

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct PasteHistory {
    owner: NodeId,
    tap: MixerTap,
    index: usize,
    keys: Vec<NodeId>,
    // While attached, the document alone owns the entries and private UDO keys.
    detached: Option<Vec<(Entry, Vec<NodeId>)>>,
}

impl ProjectDocument {
    pub(super) fn paste_chain_entries(
        &mut self,
        target: &str,
        tap: MixerTap,
        after: Option<&str>,
        transfers: &[MixerEntryTransfer],
    ) -> Result<PasteHistory, EditError> {
        if transfers.is_empty() {
            return Err(EditError::EmptyMixerPaste);
        }
        let (owner, channel) = self.resolve_mixer_channel(target)?;
        let index = match after {
            Some(anchor) => {
                let (_, at) = self.resolve_mixer_entry(anchor)?;
                if at.channel != channel || at.tap != tap {
                    return Err(EditError::MixerEntryIndex);
                }
                at.index + 1
            }
            None => self.identities.mixer_entry_keys(channel, tap).len(),
        };
        let project = self.project().ok_or(EditError::NoProject)?;
        let mut bindings = project_binding_ids(project);
        let mut widgets = EffectTransfer::widget_ids(project);
        let mut entries = Vec::with_capacity(transfers.len());
        for transfer in transfers {
            entries.push(match transfer {
                MixerEntryTransfer::Effect { effect } => {
                    Entry::Effect(effect.prepare_reserved_copy(
                        self,
                        project,
                        channel,
                        &mut widgets,
                        &mut bindings,
                    )?)
                }
                MixerEntryTransfer::Send { send } => {
                    // All added edges leave the same owner. Any cycle must
                    // already have a path from one destination back to it.
                    let mut send = self.prepare_send_copy(owner, send)?;
                    send.rekey_parameter(self.revision(), &mut bindings);
                    Entry::Send(Box::new(send))
                }
            });
        }

        let at = MixerEntryLocation {
            channel,
            tap,
            index,
        };
        crate::project::opcode::guard_entry_order_opcodes(
            project,
            super::super::EntryOrder::Paste(at, &entries),
        )?;
        super::super::routing_references::guard_pasted_writers(project, at, &entries)?;

        // Document clones share the frontier. Claim every key in one step,
        // after validation, including the private opcodes of later members.
        let (keys, opcodes) = self.identities.allocate(|next| {
            let mut keys = Vec::with_capacity(entries.len());
            let mut opcodes = Vec::with_capacity(entries.len());
            for entry in &entries {
                keys.push(allocate_id(next)?);
                opcodes.push(match entry {
                    Entry::Effect(effect) => allocate_opcode_keys(next, effect.opcodes.len())?,
                    Entry::Send(_) => Vec::new(),
                });
            }
            Ok((keys, opcodes))
        })?;
        let history = PasteHistory {
            owner,
            tap,
            index,
            keys,
            detached: None,
        };
        history.attach(self, at, entries.into_iter().zip(opcodes));
        Ok(history)
    }
}

impl PasteHistory {
    fn attach(
        &self,
        document: &mut ProjectDocument,
        mut at: MixerEntryLocation,
        entries: impl IntoIterator<Item = (Entry, Vec<NodeId>)>,
    ) {
        for (&key, (entry, opcodes)) in self.keys.iter().zip(entries) {
            document.attach_mixer_entry(at, key, entry, opcodes);
            at.index += 1;
        }
    }

    pub(super) fn swap(&mut self, document: &mut ProjectDocument) -> Result<(), EditError> {
        let channel = document
            .identities
            .mixer_channel_slot(self.owner)
            .ok_or(EditError::HistoryStateMismatch)?;
        let at = MixerEntryLocation {
            channel,
            tap: self.tap,
            index: self.index,
        };
        let chain = document.identities.mixer_entry_keys(channel, self.tap);
        if let Some(entries) = &self.detached {
            if self.index > chain.len()
                || entries.len() != self.keys.len()
                || self
                    .keys
                    .iter()
                    .any(|key| document.identities.mixer_entry_location(*key).is_some())
            {
                return Err(EditError::HistoryStateMismatch);
            }
            let entries = self.detached.take().unwrap();
            self.attach(document, at, entries);
        } else {
            if !chain
                .get(self.index..)
                .is_some_and(|tail| tail.starts_with(&self.keys))
            {
                return Err(EditError::HistoryStateMismatch);
            }
            // Every removal exposes the next member at the original index.
            self.detached = Some(
                self.keys
                    .iter()
                    .map(|&key| document.take_mixer_entry(key, at))
                    .collect(),
            );
        }
        Ok(())
    }
}
