//! History owns only one direction at a time. Reserve the larger direction
//! up front so that undo can never require evicting its own redo chain.
use super::*;
use blue_data::project::{MixerEdit, PatternGridEdit, PianoRollEdit};
use std::mem::size_of;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Limits {
    pub(super) actions: usize,
    pub(super) bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            actions: 200,
            bytes: 64 * 1024 * 1024,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Reset {
    source: HistoryState,
    revision: u32,
    pub(crate) label: &'static str,
    pub(crate) bytes: usize,
    pub(crate) limit: usize,
    result: String,
}

// Some operations allocate authored IDs from the shared monotonic allocator.
// The same validated request can therefore produce different XML on retry.
// Match the original typed request, including target and document, in these
// cases. Other edits (including compound text) match exact canonical output.
fn typed_request(op: &ProjectOperation) -> Option<String> {
    use ProjectOperation::*;
    let bytes = match op {
        Clips(p) => serde_json::to_vec(&("clips", p)),
        ClipsPlacement(p) => serde_json::to_vec(&("clipsPlacement", p)),
        BlueLive(p) => serde_json::to_vec(&("blueLive", p)),
        Arrangement(p) => serde_json::to_vec(&("arrangement", p)),
        Structure(p) => serde_json::to_vec(&("structure", p)),
        Layer(p) => serde_json::to_vec(&("layer", p)),
        Selection(p) => serde_json::to_vec(&("selection", p)),
        Mixer(p) => serde_json::to_vec(&("mixer", p)),
        SoundObject(p) => serde_json::to_vec(&("object", p)),
        ProjectCode(p) => serde_json::to_vec(&("projectCode", p)),
        ProjectProperties(p) => serde_json::to_vec(&("properties", p)),
        Text(p) => serde_json::to_vec(&("text", p)),
        ScratchPad(p) => serde_json::to_vec(&("scratchPad", p)),
        MidiInput(p) => serde_json::to_vec(&("midi", p)),
        AudioClip(p) => serde_json::to_vec(&("audioClip", p)),
        ProjectOpcode(p) => serde_json::to_vec(&("opcode", p)),
        ProjectOpcodeDefinition(p) => serde_json::to_vec(&("opcodeDefinition", p)),
        Transport(p) => serde_json::to_vec(&("transport", p)),
        ScoreTiming(p) => serde_json::to_vec(&("timing", p)),
        Placement(p) => serde_json::to_vec(&("placement", p)),
        Marker(p) => serde_json::to_vec(&("marker", p)),
        Automation(p) => serde_json::to_vec(&("automation", p)),
        AutomationRange(p) => serde_json::to_vec(&("automationRange", p)),
        ObjectProperties(p) => serde_json::to_vec(&("objectProperties", p)),
        NoteProcessors(p) => serde_json::to_vec(&("noteProcessors", p)),
        PatternGrid(p) => serde_json::to_vec(&("patternGrid", p)),
        PatternSourceGrid(p) => serde_json::to_vec(&("sourceGrid", p)),
        PianoRoll(p) => serde_json::to_vec(&("piano", p)),
        PatternSourcePianoRoll(p) => serde_json::to_vec(&("sourcePiano", p)),
        BlueLivePatternGrid(p) => serde_json::to_vec(&("liveGrid", p)),
        BlueLivePianoRoll(p) => serde_json::to_vec(&("livePiano", p)),
        ClipsPianoRoll(p) => serde_json::to_vec(&("clipPiano", p)),
        Freeze(_) | AudioRepair(_) | ObjectiveDurations(_) => return None,
    }
    .ok()?;
    Some(blue_host::sha256_hex(&bytes))
}

fn strings(values: &[String]) -> usize {
    values.iter().fold(size_of_val(values), |total, value| {
        total.saturating_add(value.capacity())
    })
}

impl ScoreSelection {
    fn bytes(&self) -> usize {
        let spare = (self.before.capacity() - self.before.len())
            + (self.after.capacity() - self.after.len());
        size_of::<Self>()
            .saturating_add(strings(&self.before))
            .saturating_add(strings(&self.after))
            .saturating_add(spare.saturating_mul(size_of::<String>()))
            .saturating_add(self.previous_editor.as_ref().map_or(0, String::capacity))
    }
}

impl Step {
    pub(super) fn measured_bytes(&self, records: &[UndoRecord]) -> usize {
        records.iter().fold(self.metadata_bytes(), |total, record| {
            total.saturating_add(record.retained_bytes())
        })
    }

    fn metadata_bytes(&self) -> usize {
        size_of::<Self>().saturating_add(self.selection.as_deref().map_or(0, ScoreSelection::bytes))
    }
}

impl ProjectHistory {
    // Scalar and fixed-width changes cannot detach a subtree. Keep the
    // interactive paths in place even on very large projects. The threshold
    // leaves room for record headers, keys and both selection endpoints.
    pub(super) fn direct_bytes(
        &self,
        operation: &ProjectOperation,
        selection: &[String],
    ) -> Option<usize> {
        if self.xml_rejected {
            return None;
        }
        let request = operation.retained_bytes();
        if request
            .saturating_add(strings(selection))
            .saturating_add(1024)
            > self.limits.bytes / 8
        {
            return None;
        }
        let fixed = match operation {
            ProjectOperation::Placement(_) | ProjectOperation::Transport(_) => true,
            ProjectOperation::PianoRoll(p) => matches!(
                p.op,
                PianoRollEdit::MoveNote { .. } | PianoRollEdit::ResizeNote { .. }
            ),
            ProjectOperation::BlueLivePianoRoll(p) => matches!(
                p.op,
                PianoRollEdit::MoveNote { .. } | PianoRollEdit::ResizeNote { .. }
            ),
            ProjectOperation::ClipsPianoRoll(p) => matches!(
                p.op,
                PianoRollEdit::MoveNote { .. } | PianoRollEdit::ResizeNote { .. }
            ),
            ProjectOperation::PatternSourcePianoRoll(p) => matches!(
                p.op,
                PianoRollEdit::MoveNote { .. } | PianoRollEdit::ResizeNote { .. }
            ),
            ProjectOperation::PatternGrid(p) => matches!(
                p.op,
                PatternGridEdit::SetSteps { .. } | PatternGridEdit::SetRowMute { .. }
            ),
            ProjectOperation::BlueLivePatternGrid(p) => matches!(
                p.op,
                PatternGridEdit::SetSteps { .. } | PatternGridEdit::SetRowMute { .. }
            ),
            ProjectOperation::PatternSourceGrid(p) => matches!(
                p.op,
                PatternGridEdit::SetSteps { .. } | PatternGridEdit::SetRowMute { .. }
            ),
            ProjectOperation::Mixer(p) => matches!(
                p.op,
                MixerEdit::SetChannelLevel { .. }
                    | MixerEdit::SetPanValue { .. }
                    | MixerEdit::SetSendAmount { .. }
                    | MixerEdit::SetChannelGates { .. }
                    | MixerEdit::SetEnabled { .. }
                    | MixerEdit::SetMetersEnabled { .. }
                    | MixerEdit::SetExtraRenderTime { .. }
            ),
            // A text swap displaces at most the project-owned strings.
            ProjectOperation::Text(_)
            | ProjectOperation::ProjectCode(_)
            | ProjectOperation::ScratchPad(_) => {
                self.document.retained_bytes() < self.limits.bytes / 4
            }
            _ => false,
        };
        fixed.then_some(request + size_of::<UndoRecord>())
    }

    pub(super) fn publish_step(
        &mut self,
        mut candidate: Option<ProjectDocument>,
        mut step: Step,
        direct: Option<usize>,
        request: Option<&ProjectOperation>,
    ) -> Result<(), CommandError> {
        let permission = self.permission.take();
        let inverse = step.inverse.iter().fold(0usize, |total, record| {
            total.saturating_add(record.retained_bytes())
        });
        let forward = if let Some(bytes) = direct {
            bytes
        } else {
            // Structural operations may create a large subtree from only a
            // key (duplicate), or remove one with a tiny redo record. Measure
            // the actual reverse payload in isolation, including whole batches.
            // Rehearse on the original buffers, retaining the compact clone
            // for publication. A clone can shrink unused vector capacity.
            let mut rehearsal = candidate.take().expect("prepared edit");
            candidate = Some(rehearsal.clone());
            let mut bytes = 0usize;
            for record in step.inverse.iter().rev() {
                bytes = bytes.saturating_add(rehearsal.replay(record)?.inverse.retained_bytes());
            }
            bytes
        };
        // An undo with a redo chain can carry a following state ticket
        // absent during isolated rehearsal.
        step.bytes = step
            .metadata_bytes()
            .saturating_add(inverse.max(forward))
            .saturating_add(step.inverse.len().saturating_mul(2 * size_of::<usize>()));
        let reset = step.bytes > self.limits.bytes;
        if self.xml_rejected
            && !reset
            && (!self.redo.is_empty()
                || self.undo.len() >= self.limits.actions
                || self
                    .undo
                    .iter()
                    .fold(step.bytes, |n, item| n.saturating_add(item.bytes))
                    > self.limits.bytes)
        {
            candidate
                .as_ref()
                .and_then(ProjectDocument::project)
                .ok_or(EditError::NoProject)?
                .checked_save_xml()
                .map_err(|_| CommandError::Unsaveable)?;
            self.xml_rejected = false;
        }
        if reset {
            let document = candidate.as_ref().expect("oversized edits are prepared");
            let project = document.project().ok_or(EditError::NoProject)?;
            let xml = project
                .checked_save_xml()
                .map_err(|_| CommandError::Unsaveable)?;
            let proposal = Reset {
                source: self.state(),
                revision: self.document.revision(),
                label: step.label,
                bytes: step.bytes,
                limit: self.limits.bytes,
                result: request
                    .and_then(typed_request)
                    .unwrap_or_else(|| blue_host::sha256_hex(xml.as_bytes())),
            };
            // Generated IDs can cross a decimal digit boundary. The exact
            // command and base are authoritative, not the displayed estimate.
            if !permission.is_some_and(|allowed| {
                allowed.source == proposal.source
                    && allowed.revision == proposal.revision
                    && allowed.label == proposal.label
                    && allowed.limit == proposal.limit
                    && allowed.result == proposal.result
            }) {
                return Err(CommandError::Oversized(proposal));
            }
        }
        if let Some(document) = candidate {
            self.document = document;
        }
        self.redo.clear();
        self.undo.push(step);
        if reset {
            // Pass through only the transient reconciliation data. Never
            // retain the oversized inverse after this command returns.
            self.reset_live = self.live_change(false);
            let last = self.undo.pop().expect("published step");
            self.reset_selection = last.selection;
            self.floor = last.entry_revision;
            self.undo.clear();
        } else {
            let mut total = 0usize;
            let keep = self
                .undo
                .iter()
                .rev()
                .take(self.limits.actions)
                .take_while(|s| {
                    total = total.saturating_add(s.bytes);
                    total <= self.limits.bytes
                })
                .count();
            let remove = self.undo.len() - keep;
            if remove != 0 {
                self.floor = self.undo[remove - 1].entry_revision;
                self.undo.drain(..remove);
            }
        }
        Ok(())
    }

    pub(crate) fn protect_invalid_xml(&mut self) {
        self.xml_rejected = true;
    }

    #[cfg(test)]
    pub(crate) fn set_test_action_limit(&mut self, count: usize) {
        self.limits.actions = count;
    }

    #[cfg(test)]
    pub(crate) fn set_test_byte_limit(&mut self, bytes: usize) {
        self.limits.bytes = bytes;
    }

    pub(crate) fn allow_reset(&mut self, proposal: Reset) {
        self.permission = Some(proposal);
    }

    pub(crate) fn finish_publication(&mut self) {
        self.permission = None;
        self.reset_live = None;
        self.reset_selection = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blue_data::project::{PlacementEdit, ProjectCodeField};

    fn opened() -> ProjectHistory {
        let mut document = ProjectDocument::default();
        assert!(
            document
                .load_xml(crate::test_support::SINE, "project", "retention")
                .ok
        );
        ProjectHistory::new(document)
    }

    fn replace(h: &mut ProjectHistory, value: &str) -> Result<Option<ChangeKind>, CommandError> {
        let patch = h
            .document
            .project_code_patch(ProjectCodeField::GlobalScore, value.into());
        h.perform(
            ProjectOperation::ProjectCode(patch),
            "Change code",
            &[],
            None,
        )
    }

    #[test]
    fn long_session_keeps_the_floor_identity_and_only_a_reachable_checkpoint_becomes_clean() {
        let mut h = opened();
        let identity = h.document.score_targets()[0].id.clone();
        for i in 1..=1000 {
            replace(&mut h, &i.to_string()).unwrap();
            if i == 800 {
                h.mark_saved(h.state());
            }
        }
        let position = h.position();
        assert_eq!(
            (position.cursor, position.len, position.action_limit),
            (200, 200, 200)
        );
        assert_eq!(position.byte_limit, 64 * 1024 * 1024);
        for _ in 0..200 {
            assert!(h.dirty());
            h.travel(false).unwrap();
        }
        assert!(!h.dirty());
        assert_eq!(h.applied_entry_id(), 800);
        assert_eq!(h.position().retained_bytes, position.retained_bytes);
        assert!(h.travel(false).unwrap().is_none());
        assert_eq!(h.document.score_targets()[0].id, identity);
        for _ in 0..200 {
            h.travel(true).unwrap();
        }
        replace(&mut h, "new").unwrap();
        for _ in 0..200 {
            h.travel(false).unwrap();
        }
        assert!(h.dirty());
        assert_eq!(h.applied_entry_id(), 801);
        assert_eq!(h.document.revision(), 1601);
    }

    #[test]
    fn byte_budget_reserves_redo_even_when_the_first_inverse_is_empty() {
        let mut h = opened();
        h.limits.bytes = 12 * 1024;
        for code in ["a", "b", "c"] {
            replace(&mut h, &code.repeat(5000)).unwrap();
        }
        let position = h.position();
        assert_eq!(position.len, 2);
        assert!((10000..=position.byte_limit).contains(&position.retained_bytes));
        h.travel(false).unwrap();
        h.travel(false).unwrap();
        assert_eq!(h.applied_entry_id(), 1);
        assert_eq!(h.position().retained_bytes, position.retained_bytes);
        assert!(
            h.redo
                .iter()
                .all(|step| step.bytes >= step.inverse[0].retained_bytes())
        );
        assert!(replace(&mut h, &"a".repeat(5000)).unwrap().is_none());
        assert_eq!(h.position().len, 2);
        replace(&mut h, "branch").unwrap();
        assert_eq!(h.position().len, 1);
        assert!(h.redo.is_empty());
    }

    #[test]
    fn rejected_reset_preserves_recovery_and_redo_and_only_matching_consent_can_publish() {
        let mut h = opened();
        h.require_save_as();
        h.limits.bytes = 4096;
        replace(&mut h, "first").unwrap();
        replace(&mut h, "second").unwrap();
        h.travel(false).unwrap();
        let before = h.position();
        let state = h.state();
        let large = "x".repeat(8192);
        let Err(CommandError::Oversized(permit)) = replace(&mut h, &large) else {
            panic!()
        };
        assert!(before == h.position());
        assert_eq!(state, h.state());
        assert!(h.dirty());
        h.allow_reset(permit);
        assert!(matches!(
            replace(&mut h, &"y".repeat(8192)),
            Err(CommandError::Oversized(_))
        ));
        assert!(before == h.position());
        h.travel(true).unwrap();
        let Err(CommandError::Oversized(permit)) = replace(&mut h, &large) else {
            panic!()
        };
        h.travel(false).unwrap();
        h.allow_reset(permit);
        let Err(CommandError::Oversized(permit)) = replace(&mut h, &large) else {
            panic!()
        };
        assert_eq!(state, h.state());
        assert_eq!(h.position().len, 2);
        h.allow_reset(permit);
        replace(&mut h, &large).unwrap();
        assert_eq!(
            h.document
                .project_code(ProjectCodeField::GlobalScore)
                .unwrap(),
            large
        );
        assert!(h.dirty());
        assert_eq!(h.position().len, 0);
        assert_eq!(h.position().retained_bytes, 0);
        assert_eq!(h.applied_entry_id(), h.document.revision());
        h.finish_publication();
        h.mark_saved(h.state());
        assert!(!h.dirty());
    }

    #[test]
    fn reset_repeats_the_same_create_scene_request_despite_fresh_allocations() {
        use blue_data::project::ClipsEdit;
        let mut h = opened();
        h.limits.bytes = 256;
        let create = |h: &mut ProjectHistory| {
            let patch = h.document.clips_patch(ClipsEdit::CreateScene {});
            h.perform(ProjectOperation::Clips(patch), "Create scene", &[], None)
        };
        let Err(CommandError::Oversized(permit)) = create(&mut h) else {
            panic!()
        };
        assert_eq!(h.document.revision(), 0);
        h.allow_reset(permit);
        assert!(create(&mut h).unwrap().is_some());
        assert_eq!(h.document.revision(), 1);
        assert_eq!(h.position().len, 0);
    }

    #[test]
    fn structural_replay_repacks_grown_rows_and_binds_approval_to_the_exact_index() {
        use blue_data::project::SelectionEdit;
        let mut h = opened();
        let layer = h.document.keyed_score_timeline()[0].layers[0]
            .key
            .to_opaque_id();
        let rows = "<pattern><values>1000000000000000</values></pattern>".repeat(1024);
        let xml = format!(
            r#"<soundObject type="blue.soundObject.PatternObject"><name>Rows</name><startTime>0.0</startTime><subjectiveDuration>4</subjectiveDuration><patterns>{rows}</patterns></soundObject>"#
        );
        let insert = h
            .document
            .selection_patch(SelectionEdit::InsertSoundObject {
                xml,
                layer,
                start: 1.,
            });
        h.perform(ProjectOperation::Selection(insert), "Insert", &[], None)
            .unwrap();
        let target = h.document.pattern_grid_targets()[0].id.clone();
        let remove = |h: &mut ProjectHistory, row| {
            let patch = h
                .document
                .pattern_grid_patch(target.clone(), PatternGridEdit::RemoveRow { row });
            h.perform(
                ProjectOperation::PatternGrid(patch),
                "Remove row",
                &[],
                None,
            )
        };
        remove(&mut h, 0).unwrap();
        for direction in [false, false, true, true, false] {
            h.travel(direction).unwrap();
            for step in h.undo.iter().chain(&h.redo) {
                let actual = step
                    .inverse
                    .iter()
                    .map(UndoRecord::retained_bytes)
                    .sum::<usize>()
                    + step.metadata_bytes();
                assert!(actual <= step.bytes, "{actual} > {}", step.bytes);
            }
        }
        h.limits.bytes = 256;
        let Err(CommandError::Oversized(permit)) = remove(&mut h, 0) else {
            panic!()
        };
        h.allow_reset(permit);
        assert!(matches!(remove(&mut h, 1), Err(CommandError::Oversized(_))));
        assert_eq!(h.position().len, 2);
    }

    #[test]
    fn eviction_keeps_score_endpoints_and_freeze_high_water() {
        let mut h = opened();
        h.limits.actions = 1;
        let id = h.document.score_targets()[0].id.clone();
        let freeze = h
            .document
            .freeze_operation(id.clone(), "freeze42.wav".into(), 2, 2.)
            .unwrap();
        h.perform(freeze, "Freeze", &[], None).unwrap();
        h.travel(false).unwrap();
        let selected = vec!["previous".into()];
        let patch = h
            .document
            .placement_patch(id.clone(), PlacementEdit::Move { start: 10. });
        h.perform(ProjectOperation::Placement(patch), "Move", &selected, None)
            .unwrap();
        assert_eq!(
            h.selection_after(false).unwrap().0,
            std::slice::from_ref(&id)
        );
        h.travel(false).unwrap();
        assert_eq!(h.selection_after(true).unwrap().0, selected);
        h.travel(true).unwrap();
        replace(&mut h, "evict").unwrap();
        assert_eq!(h.position().len, 1);
        assert_eq!(h.highest_freeze(), Some(42));
        assert_eq!(h.document.score_targets()[0].id, id);
    }
}
