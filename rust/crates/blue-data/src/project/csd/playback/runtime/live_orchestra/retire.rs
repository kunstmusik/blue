//! Structural dispatch only. The engine owns the last accepted body.
use super::*;

#[derive(Clone, Debug)]
pub struct LiveOrchestraOwnerChange {
    startup: Arc<ProjectDocument>,
    active: bool,
    score: ScheduledScore,
}

impl LiveOrchestraOwnerChange {
    pub fn active(&self) -> bool {
        self.active
    }

    /// Identity of the authored revision, retained through the detached
    /// startup-body projection. A fork may have the same revision number.
    pub fn history_state(&self) -> HistoryState {
        self.score.source.history_state()
    }

    pub fn revision(&self) -> u32 {
        self.score.revision
    }
}

fn unsupported() -> CompileError {
    CompileError::new(
        PATH,
        "Live ownership requires the original single Generic assignment and its applied Score.",
    )
}

impl LiveOrchestraPlan {
    /// Cheap observation only. No body or Score is compiled on the UI thread.
    /// A replacement, including one retaining the row key, is not retirement.
    pub fn owner_enabled(&self, document: &ProjectDocument) -> Option<bool> {
        let original = &self.score.source;
        let [key] = original.identities.assignments() else {
            return None;
        };
        if self.builder.is_some()
            || self.track_owner().is_some()
            || document.document_id() != original.document_id()
        {
            return None;
        }
        let data = document.compilable().ok()?;
        match document.identities.assignments() {
            [] => Some(false),
            [current]
                if current == key
                    && document.identities.assignment_mark(*key) == self.assignment_mark =>
            {
                let row = data.assignment.iter().next()?;
                (row.id == self.target.to_string()
                    && row.instrument.kind == GENERIC
                    && row.instrument.enabled())
                .then_some(row.enabled)
            }
            _ => None,
        }
    }

    /// Qualify the existing route without compiling any pending instrument text.
    /// Reactivation gives the native host no authority to install that text.
    pub fn prepare_owner_change(
        &self,
        document: &ProjectDocument,
    ) -> Result<LiveOrchestraOwnerChange, CompileError> {
        let original = &self.score.source;
        let [key] = original.identities.assignments() else {
            return Err(unsupported());
        };
        if self.builder.is_some()
            || document.document_id() != original.document_id()
            || document.revision() <= original.revision()
        {
            return Err(unsupported());
        }
        document.compilable()?;
        let mut snapshot = document.clone();
        let data = snapshot.current.as_mut().ok_or_else(unsupported)?;
        let active = match snapshot.identities.assignments() {
            [current] if current == key => {
                let row = data.assignment.iter_mut().next().ok_or_else(unsupported)?;
                let enabled = row.enabled;
                row.enabled = true;
                row.instrument.text.clone_from(&self.authored);
                row.instrument.name.clone_from(&self.authored_name);
                enabled
            }
            [] => {
                // Removal also detaches the linked source strip. Reconstruct
                // only the missing startup branch on this disposable copy.
                // Other Score, Master and routing changes must remain visible.
                let startup = original.compilable()?;
                let mut keys = original.identities.clone();
                let branch = keys.remove(*key).ok_or_else(unsupported)?;
                snapshot.identities.insert(None, 0, branch);
                snapshot
                    .identities
                    .swap_assignment_mark(*key, self.assignment_mark);
                data.assignment = startup.assignment.clone();
                if self.has_mixer_writer() {
                    if !data.mixer.sources.is_empty() {
                        return Err(unsupported());
                    }
                    data.mixer.sources.clone_from(&startup.mixer.sources);
                    snapshot
                        .identities
                        .insert_mixer_source_channel(0, keys.remove_mixer_source_channel(0));
                }
                false
            }
            _ => return Err(unsupported()),
        };
        if !self.same_assignment(&snapshot.live_orchestra_owner(self.has_mixer_writer())?) {
            return Err(unsupported());
        }
        let candidate = self.prepare_replacement(&snapshot, self.metering)?;
        self.check_fixed_program(&candidate)?;
        Ok(LiveOrchestraOwnerChange {
            startup: original.clone(),
            active,
            score: candidate.score,
        })
    }

    pub fn check_owner_change(
        &self,
        change: &LiveOrchestraOwnerChange,
        scheduled: &ScheduledScore,
    ) -> Result<(), CompileError> {
        let score = &change.score;
        if !Arc::ptr_eq(&self.score.source, &change.startup)
            || scheduled.document != self.score.document
            || scheduled.revision < self.score.revision
            || scheduled.revision >= score.revision
            || scheduled.startup.csd_text != self.score.startup.csd_text
            || scheduled.startup_dependency_signature != self.score.startup_dependency_signature
            || scheduled.instrument_numbers != self.score.instrument_numbers
            || scheduled.events != score.events
            || scheduled.tempo != score.tempo
            || scheduled.start_beat != score.start_beat
            || scheduled.end_beat != score.end_beat
            || scheduled.bounded != score.bounded
            || scheduled.tail_seconds != score.tail_seconds
        {
            return Err(unsupported());
        }
        Ok(())
    }
}
