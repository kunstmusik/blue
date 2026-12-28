//! Structural dispatch for one admitted assignment. No replacement source
//! travels with the change. Restoration must use the host's confirmed body.
use super::*;
use crate::project::{
    editing::identity::{DetachedKeys, MixerChannelKeys},
    instrument::Arrangement,
    mixer::{Channel, MixerChannelSlot},
};

#[derive(Clone, Debug)]
pub struct SharedOrchestraOwnerChange {
    bank: SharedOrchestraBank,
    target: u32,
    active: bool,
    revision: u32,
    history: HistoryState,
}

impl SharedOrchestraOwnerChange {
    pub fn target(&self) -> u32 {
        self.target
    }
    pub fn active(&self) -> bool {
        self.active
    }
    pub fn revision(&self) -> u32 {
        self.revision
    }
    pub fn history_state(&self) -> HistoryState {
        self.history.clone()
    }
}

/// Keep only the startup rows and their keys, not a second project. They
/// provide the exact missing branch for a deletion on a detached projection.
#[derive(Debug)]
pub(super) struct RetainedOwners {
    arrangement: Arrangement,
    pub(super) rows: Vec<DetachedKeys>,
    pub(super) strips: Vec<(Channel, MixerChannelKeys)>,
}

impl RetainedOwners {
    pub(super) fn capture(doc: &ProjectDocument) -> Result<Self, CompileError> {
        let data = doc.compilable()?;
        let mut keys = doc.identities.clone();
        let rows = doc
            .identities
            .assignments()
            .iter()
            .map(|&key| keys.remove(key).ok_or_else(changed))
            .collect::<Result<Vec<_>, _>>()?;
        let mut strips = data
            .mixer
            .sources
            .iter()
            .enumerate()
            .rev()
            .map(|(slot, channel)| (channel.clone(), keys.remove_mixer_source_channel(slot)))
            .collect::<Vec<_>>();
        strips.reverse();
        let mut arrangement = data.assignment.clone();
        // The immutable startup voices already retain the authored text.
        for assignment in arrangement.iter_mut() {
            assignment.instrument.text = String::new();
        }
        Ok(Self {
            arrangement,
            rows,
            strips,
        })
    }

    fn restore_missing(
        &self,
        doc: &mut ProjectDocument,
        voice: &Voice,
    ) -> Result<(), CompileError> {
        let data = doc.current.as_mut().ok_or_else(changed)?;
        let row = &self.rows[voice.row];
        let (strip, keys) = &self.strips[voice.strip];
        if doc.identities.assignment_slot(row.id()).is_some()
            || doc.identities.mixer_channel_slot(keys.key).is_some()
            || data.assignment.iter().len() + 1 != self.rows.len()
            || data.mixer.sources.len() + 1 != self.strips.len()
        {
            return Err(changed());
        }
        // Preserve every surviving row and its live dependencies. Arrangement
        // order and Mixer strip order can differ, even for two voices.
        let mut arrangement = self.arrangement.clone();
        for (slot, current) in arrangement
            .iter_mut()
            .enumerate()
            .filter(|(index, _)| *index != voice.row)
            .map(|(_, row)| row)
            .zip(data.assignment.iter_mut())
        {
            std::mem::swap(slot, current);
        }
        data.assignment = arrangement;
        doc.identities.insert(None, voice.row, row.clone());
        doc.identities
            .swap_assignment_mark(row.id(), voice.assignment_mark);
        data.mixer.sources.insert(voice.strip, strip.clone());
        doc.identities
            .insert_mixer_source_channel(voice.strip, keys.clone());
        Ok(())
    }
}

impl SharedLiveOrchestraPlan {
    /// Cheap observation only. A missing row must have lost precisely its
    /// own strip. Reusing a row key, number or name cannot acquire the voice.
    pub fn owner_enabled(&self, doc: &ProjectDocument) -> Option<bool> {
        let admitted = &self.bank.0;
        let selected = self.voice();
        let data = doc.compilable().ok()?;
        if doc.routing_projection
            || doc.document_id() != admitted.score.document
            || !data.mixer.enabled
        {
            return None;
        }
        let count = admitted.voices.len();
        let remaining = data.assignment.iter().len();
        if data.mixer.sources.len() != remaining || !(remaining == count || remaining + 1 == count)
        {
            return None;
        }
        let removed = remaining < count;
        let mut active = false;
        for (index, voice) in admitted.voices.iter().enumerate() {
            let key = admitted.retained.rows[voice.row].id();
            let strip = admitted.retained.strips[voice.strip].1.key;
            if removed && index == self.index {
                if doc.identities.assignment_slot(key).is_some()
                    || doc.identities.mixer_channel_slot(strip).is_some()
                {
                    return None;
                }
                continue;
            }
            let row = voice.row - usize::from(removed && voice.row > selected.row);
            let slot = voice.strip - usize::from(removed && voice.strip > selected.strip);
            let assignment = data.assignment.iter().as_slice().get(row)?;
            if doc.identities.assignment_slot(key) != Some(row)
                || doc.identities.assignment_mark(key) != voice.assignment_mark
                || doc.identities.mixer_channel_slot(strip) != Some(MixerChannelSlot::Source(slot))
                || assignment.id != voice.target.to_string()
                || assignment.instrument.kind != GENERIC
                || !assignment.instrument.enabled()
                || (!assignment.enabled && index != self.index)
            {
                return None;
            }
            if index == self.index {
                active = assignment.enabled;
            }
        }
        Some(active)
    }

    pub fn prepare_owner_change(
        &self,
        doc: &ProjectDocument,
    ) -> Result<SharedOrchestraOwnerChange, CompileError> {
        let active = self.owner_enabled(doc).ok_or_else(changed)?;
        if doc.revision <= self.revision {
            return Err(changed());
        }
        let voice = self.voice();
        let mut snapshot = doc.clone();
        if doc.identities.assignments().len() < self.bank.0.voices.len() {
            self.bank.0.retained.restore_missing(&mut snapshot, voice)?;
        }
        let assignment = snapshot
            .current
            .as_mut()
            .ok_or_else(changed)?
            .assignment
            .iter_mut()
            .nth(voice.row)
            .ok_or_else(changed)?;
        assignment.enabled = true;
        assignment.instrument.text = voice.authored.to_string();
        // Reuse the bank checks with every body pinned to startup. This
        // validates Score, Clips, routes, peer ownership and global changes
        // without granting authority to install any of these definitions.
        let projection = self.prepare_replacement(&snapshot)?;
        if projection.source() != voice.source.as_ref() {
            return Err(changed());
        }
        Ok(SharedOrchestraOwnerChange {
            bank: self.bank.clone(),
            target: voice.target,
            active,
            revision: doc.revision,
            history: doc.history_state(),
        })
    }

    pub fn check_owner_change(
        &self,
        change: &SharedOrchestraOwnerChange,
    ) -> Result<(), CompileError> {
        if !Arc::ptr_eq(&self.bank.0, &change.bank.0)
            || self.target() != change.target
            || self.revision >= change.revision
        {
            return Err(changed());
        }
        Ok(())
    }
}
