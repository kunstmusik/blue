//! Opt-in public-number move. The native transition carries the host's last
//! confirmed body. The assignment key and physical bus never change hands.
use super::*;

#[derive(Clone, Debug)]
pub struct SharedOrchestraMove {
    bank: SharedOrchestraBank,
    target: u32,
    from: u32,
    to: u32,
    revision: u32,
    history: HistoryState,
}

impl SharedOrchestraMove {
    pub fn target(&self) -> u32 {
        self.target
    }
    pub fn from(&self) -> u32 {
        self.from
    }
    pub fn to(&self) -> u32 {
        self.to
    }
    pub fn revision(&self) -> u32 {
        self.revision
    }
    pub fn history_state(&self) -> HistoryState {
        self.history.clone()
    }

    /// Literal notes for the withdrawn number stay literal. The native
    /// dispatcher owns attack eligibility and the release of existing notes.
    pub fn accepts_events(&self, score: &PreparedClipScore) -> bool {
        self.bank.accepts_with_alias(score, self.to != self.target)
    }
}

impl SharedLiveOrchestraPlan {
    pub fn prepare_move(&self, doc: &ProjectDocument) -> Result<SharedOrchestraMove, CompileError> {
        let admitted = &self.bank.0;
        let (target, reserved) = admitted.reservation.ok_or_else(changed)?;
        if self.target() != target
            || doc.revision <= self.revision
            || doc.document_id() != admitted.score.document
        {
            return Err(changed());
        }
        let voice = self.voice();
        let keys = &admitted.retained.rows;
        let slot = doc
            .identities
            .assignment_slot(keys[voice.row].id())
            .ok_or_else(changed)?;
        let data = doc.compilable()?;
        let row = data.assignment.iter().nth(slot).ok_or_else(changed)?;
        let (from, to) = if row.id == target.to_string() {
            (reserved, target)
        } else if row.id == reserved.to_string() {
            (target, reserved)
        } else {
            return Err(changed());
        };
        let mut snapshot = doc.clone();
        if to == reserved {
            let owners = data.shared_assignment_numbers().ok_or_else(changed)?;
            if owners.get(voice.strip) != Some(&reserved)
                || doc.identities.assignments().len() != keys.len()
                || !doc
                    .identities
                    .assignments()
                    .iter()
                    .copied()
                    .filter(|&id| id != keys[voice.row].id())
                    .eq(keys
                        .iter()
                        .map(|key| key.id())
                        .filter(|&id| id != keys[voice.row].id()))
            {
                return Err(changed());
            }

            // Renumber sorts the Arrangement. Restore only the selected
            // number and its exact linked strip on a disposable projection.
            // Neither Score nor Clips is rewritten to follow a number.
            let projected = snapshot.current.as_mut().ok_or_else(changed)?;
            let rows = projected.assignment.iter_mut().into_slice();
            rows[slot].id = target.to_string();
            let order = keys.iter().map(|key| key.id()).collect::<Vec<_>>();
            snapshot
                .identities
                .reorder_assignments(&order, |a, b| rows.swap(a, b));
            let channel = &mut projected.mixer.sources[voice.strip];
            let original = &admitted.retained.strips[voice.strip].0;
            if channel.association != reserved.to_string() {
                return Err(changed());
            }
            if original.name == target.to_string() {
                if channel.name != reserved.to_string() {
                    return Err(changed());
                }
                channel.name.clone_from(&original.name);
            }
            channel.association.clone_from(&original.association);
        }
        // Recheck all keys, marks, peer definitions, startup routes and
        // event dependencies with pending bodies excluded.
        if !self.prepare_owner_change(&snapshot)?.active() {
            return Err(changed());
        }
        Ok(SharedOrchestraMove {
            bank: self.bank.clone(),
            target,
            from,
            to,
            revision: doc.revision,
            history: doc.history_state(),
        })
    }

    pub fn check_move(&self, change: &SharedOrchestraMove) -> Result<(), CompileError> {
        if !Arc::ptr_eq(&self.bank.0, &change.bank.0)
            || self.target() != change.target
            || self.revision >= change.revision
        {
            return Err(changed());
        }
        Ok(())
    }
}
