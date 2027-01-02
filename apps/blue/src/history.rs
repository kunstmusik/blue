mod retention;
use retention::Limits;
pub(crate) use retention::Reset;

use std::time::SystemTime;

use blue_data::project::{
    ChangeKind, EditError, HistoryState, InstrumentEdit, ProjectCodeField, ProjectCodePatch,
    ProjectDocument, ProjectEdit, ProjectOperation, ProjectPatch, SelectionChange, UndoRecord,
};

/// Rejections before publication. File errors are a separate outcome because
/// an edit can succeed even when the following save fails.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CommandError {
    ReadOnly,
    Oversized(Reset),
    Unsaveable,
    ReplayLimit,
    InstrumentDraftMismatch,
    Edit(EditError),
}

impl From<EditError> for CommandError {
    fn from(error: EditError) -> Self {
        Self::Edit(error)
    }
}

// The portable diagnostics are also JavaScript API messages. Only adapt
// fixed Mixer text here, never a project name or a runtime diagnostic.
pub(crate) fn routing_message(issue: blue_data::project::MixerRoutingIssue) -> String {
    issue.to_string().replace("subchannel", "Subchannel")
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Oversized(reset) => write!(f, "{} exceeds this project's undo limit ({} bytes). No changes were applied.", reset.label, reset.limit),
            Self::ReplayLimit => f.write_str("This history step would exceed the undo limit. The project and history have not changed."),
            Self::Unsaveable => f.write_str("This edit would discard undo history while the project cannot be saved. Undo or reduce the project first."),
            Self::ReadOnly => f.write_str("Project is read only"),
            Self::InstrumentDraftMismatch => {
                f.write_str("Instrument draft does not match its target")
            }
            Self::Edit(EditError::MixerRouting(issue)) => f.write_str(&routing_message(*issue)),
            Self::Edit(EditError::MixerBsbReference) => f.write_str("Select a different Subchannel in BlueSynthBuilder before changing this one"),
            Self::Edit(error @ (EditError::InvalidBsbChannel
                | EditError::InvalidMixerSend
                | EditError::InvalidMixerSubchannelName
                | EditError::MixerSubchannelRequired
                | EditError::MixerRouteRetargeting
                | EditError::MixerTrackReference
                | EditError::MixerWriterReference
                | EditError::MixerUnresolvedWriter)) => f.write_str(&error.to_string().replace("subchannel", "Subchannel")),
            Self::Edit(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for CommandError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Edit(error) => Some(error),
            _ => None,
        }
    }
}

/// A single placement can replace an unrelated group. Both ends stay with the
/// history entry, so later clicks cannot change what Undo or Redo restores.
struct ScoreSelection {
    before: Vec<String>,
    // A blank canvas click clears highlights but keeps the editor open.
    previous_editor: Option<String>,
    after: Vec<String>,
}

impl ScoreSelection {
    fn new(before: &[String], editor: Option<&str>, change: &SelectionChange) -> Self {
        let after = match change {
            SelectionChange::SharedDefinition { .. } => before.to_vec(),
            SelectionChange::Removed { .. } => Vec::new(),
            SelectionChange::Added { targets } => targets.clone(),
            SelectionChange::Moved { targets } => {
                // Source traversal order may differ from the order clicked.
                // Keep the first selected editor when the group is unchanged.
                let moved: std::collections::HashSet<_> = targets.iter().collect();
                if moved.len() == before.len() && before.iter().all(|t| moved.contains(t)) {
                    before.to_vec()
                } else {
                    targets.clone()
                }
            }
        };
        Self {
            before: before.to_vec(),
            previous_editor: editor.filter(|_| before.is_empty()).map(str::to_owned),
            after,
        }
    }
}

pub(crate) fn instrument_label(
    old: &InstrumentEdit,
    next: &InstrumentEdit,
    instrument_kind: Option<&str>,
) -> &'static str {
    let changed =
        |old: Option<&str>, next: Option<&str>| next.is_some_and(|value| old != Some(value));
    let fields = [
        old.text != next.text,
        changed(old.always_on.as_deref(), next.always_on.as_deref()),
        changed(old.global_orc.as_deref(), next.global_orc.as_deref()),
        changed(old.global_sco.as_deref(), next.global_sco.as_deref()),
        changed(old.comment.as_deref(), next.comment.as_deref()),
    ];
    match instrument_kind {
        Some("blue.orchestra.PythonInstrument") => {
            return match fields {
                [true, false, false, false, false] => "Edit Python instrument source",
                [false, false, true, false, false] => "Edit Python instrument global orchestra",
                [false, false, false, true, false] => "Edit Python instrument global score",
                [false, false, false, false, true] => "Edit Python instrument comments",
                _ => "Edit Python instrument fields",
            };
        }
        Some("blue.orchestra.JavaScriptInstrument") => {
            return match fields {
                [true, false, false, false, false] => "Edit JavaScript instrument source",
                [false, false, true, false, false] => "Edit JavaScript instrument global orchestra",
                [false, false, false, true, false] => "Edit JavaScript instrument global score",
                [false, false, false, false, true] => "Edit JavaScript instrument comments",
                _ => "Edit JavaScript instrument fields",
            };
        }
        _ => {}
    }
    // Only BlueX7 has a post-processing buffer without global code buffers.
    if old.global_orc.is_none() && old.global_sco.is_none() && old.always_on.is_none() {
        return match fields {
            [true, false, false, false, false] => "Edit BlueX7 post code",
            [false, false, false, false, true] => "Edit BlueX7 comments",
            _ => "Edit BlueX7 fields",
        };
    }
    match (old.always_on.is_some(), fields) {
        (false, [true, false, false, false, false]) => "Edit GenericInstrument body",
        (false, [false, false, true, false, false]) => "Edit GenericInstrument global orchestra",
        (false, [false, false, false, true, false]) => "Edit GenericInstrument global score",
        (false, [false, false, false, false, true]) => "Edit GenericInstrument comments",
        (false, _) => "Edit GenericInstrument fields",
        (true, [true, false, false, false, false]) => "Edit BlueSynthBuilder body",
        (true, [false, true, false, false, false]) => "Edit BlueSynthBuilder always-on code",
        (true, [false, false, true, false, false]) => "Edit BlueSynthBuilder global orchestra",
        (true, [false, false, false, true, false]) => "Edit BlueSynthBuilder global score",
        (true, [false, false, false, false, true]) => "Edit BlueSynthBuilder comments",
        (true, _) => "Edit BlueSynthBuilder fields",
    }
}

fn change_label(kind: &ChangeKind, label: &'static str) -> &'static str {
    match kind {
        ChangeKind::Text {
            title,
            score,
            instrument,
        } => match (*title, *score, *instrument) {
            (false, false, true) if label == "Edit project" => "Edit GenericInstrument body",
            (false, false, true) => label,
            (false, true, true) => "Edit score and instrument",
            (true, false, true) => "Edit project title and instrument",
            (true, true, true) => "Edit project title, score and instrument",
            (true, true, false) => "Edit project title and score",
            (true, false, false) => "Rename project",
            (false, true, false) => "Edit GenericScore text",
            (false, false, false) => unreachable!("no-op edits have no inverse"),
        },
        ChangeKind::ProjectCode(_)
        | ChangeKind::BlueLive
        | ChangeKind::ScratchPad
        | ChangeKind::MidiInput
        | ChangeKind::ProjectProperties
        | ChangeKind::Clips
        | ChangeKind::ScoreTiming
        | ChangeKind::Transport
        | ChangeKind::Arrangement(_)
        | ChangeKind::ObjectProperties
        | ChangeKind::AudioClip
        | ChangeKind::AudioClipMedia { .. }
        | ChangeKind::AudioAssetsRelinked
        | ChangeKind::Freeze { .. }
        | ChangeKind::PatternGrid
        | ChangeKind::PianoRoll
        | ChangeKind::SoundObject
        | ChangeKind::NoteProcessors
        | ChangeKind::BlueLivePatternRows { .. }
        | ChangeKind::PatternRows { .. }
        | ChangeKind::Layer
        | ChangeKind::Marker
        | ChangeKind::ProjectOpcode
        | ChangeKind::Mixer
        | ChangeKind::Automation
        | ChangeKind::AutomationRange { .. }
        | ChangeKind::MixerAndScore
        | ChangeKind::Placement
        | ChangeKind::Selection(_)
        | ChangeKind::Structure(_) => label,
    }
}

/// A project-wide buffer may only claim a step that changed it alone.
/// Keep the original scope across replay, before combining view invalidations.
#[derive(Clone, Copy)]
pub(crate) enum ProjectTextField {
    Title,
    Code(ProjectCodeField),
}

impl ProjectTextField {
    fn from_changes(changes: &[ChangeKind]) -> Option<Self> {
        match changes {
            [
                ChangeKind::Text {
                    title: true,
                    score: false,
                    instrument: false,
                },
            ] => Some(Self::Title),
            [ChangeKind::ProjectCode(field)] => Some(Self::Code(*field)),
            _ => None,
        }
    }
}

struct Step {
    bytes: usize,
    staged: bool,
    selection: Option<Box<ScoreSelection>>,
    /// Usually one. Compound drafts and tool edits keep records in application order.
    inverse: Vec<UndoRecord>,
    text_field: Option<ProjectTextField>,
    label: &'static str,
    committed_at: SystemTime,
    entry_revision: u32,
    after: HistoryState,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct HistoryPosition {
    pub(crate) retained_bytes: usize,
    pub(crate) byte_limit: usize,
    pub(crate) action_limit: usize,
    pub(crate) revision: u32,
    pub(crate) cursor: usize,
    pub(crate) len: usize,
    saved: Option<HistoryState>,
}

pub(crate) struct HistoryEntry {
    pub(crate) id: u32,
    pub(crate) label: &'static str,
    pub(crate) committed_at: SystemTime,
    pub(crate) applied: bool,
    pub(crate) saved: bool,
}

/// The change whose views also cover those of the other changes in one step.
fn widest_change(kinds: Vec<ChangeKind>) -> Option<ChangeKind> {
    // A text batch can touch both editor lists. Merge these flags in either
    // replay direction. The editor compares the effective Track clock separately.
    if kinds
        .iter()
        .all(|kind| matches!(kind, ChangeKind::Text { .. } | ChangeKind::ProjectCode(_)))
    {
        let (mut title, mut score, mut instrument) = (false, false, false);
        for kind in &kinds {
            if let ChangeKind::Text {
                title: t,
                score: s,
                instrument: i,
            } = kind
            {
                title |= t;
                score |= s;
                instrument |= i;
            }
        }
        if title || score || instrument {
            return Some(ChangeKind::Text {
                title,
                score,
                instrument,
            });
        }
    }
    kinds.into_iter().max_by_key(|kind| match kind {
        ChangeKind::ObjectProperties => 3,
        ChangeKind::AudioClip => 2,
        ChangeKind::Arrangement(_) => 1,
        _ => 0,
    })
}

pub(crate) fn freeze_number(path: &str) -> Option<u64> {
    let name = path.rsplit(['/', '\\']).next()?;
    let (prefix, tail) = name.split_at_checked(6)?;
    if !prefix.eq_ignore_ascii_case("freeze") {
        return None;
    }
    tail.split_once('.')?.0.parse().ok()
}

fn referenced_freeze(document: &ProjectDocument) -> Option<u64> {
    document
        .project()?
        .stored_audio_paths()
        .into_iter()
        .filter_map(freeze_number)
        .max()
}

pub struct ProjectHistory {
    limits: Limits,
    floor: u32,
    xml_rejected: bool,
    permission: Option<Reset>,
    reset_live: Option<blue_data::project::LiveEdit>,
    reset_selection: Option<Box<ScoreSelection>>,
    // A missing file can still be named by the saved project or an inverse.
    // This high-water mark never rewinds when undoing or branching.
    highest_freeze: Option<u64>,
    document: ProjectDocument,
    undo: Vec<Step>,
    redo: Vec<Step>,
    saved: Option<HistoryState>,
}

impl ProjectHistory {
    pub fn new(document: ProjectDocument) -> Self {
        Self {
            limits: Limits::default(),
            floor: 0,
            xml_rejected: false,
            permission: None,
            reset_live: None,
            reset_selection: None,
            saved: Some(document.history_state()),
            highest_freeze: referenced_freeze(&document),
            document,
            undo: vec![],
            redo: vec![],
        }
    }

    pub(crate) fn highest_freeze(&self) -> Option<u64> {
        self.highest_freeze
    }

    pub(crate) fn require_save_as(&mut self) {
        self.saved = None;
    }

    pub(crate) fn unsaved(document: ProjectDocument) -> Self {
        Self {
            saved: None,
            ..Self::new(document)
        }
    }

    pub fn document(&self) -> &ProjectDocument {
        &self.document
    }
    pub fn dirty(&self) -> bool {
        Some(self.state()) != self.saved
    }
    /// The applied entry survives redo, unlike the document revision.
    pub(crate) fn applied_entry_id(&self) -> u32 {
        self.undo
            .last()
            .map_or(self.floor, |step| step.entry_revision)
    }

    pub fn undo_label(&self) -> Option<&'static str> {
        self.undo.last().map(|s| s.label)
    }
    pub fn redo_label(&self) -> Option<&'static str> {
        self.redo.last().map(|s| s.label)
    }

    pub(crate) fn next_text_field(&self, redo: bool) -> Option<ProjectTextField> {
        let steps = if redo { &self.redo } else { &self.undo };
        steps.last()?.text_field
    }

    pub(crate) fn next_edits_object(
        &self,
        redo: bool,
        key: &blue_data::project::PlacementKey,
    ) -> bool {
        let steps = if redo { &self.redo } else { &self.undo };
        steps.last().is_some_and(|step| {
            matches!(step.inverse.as_slice(), [record] if record.edits_only_score_object(key))
        })
    }

    pub(crate) fn position(&self) -> HistoryPosition {
        HistoryPosition {
            revision: self.document.revision(),
            retained_bytes: self
                .undo
                .iter()
                .chain(&self.redo)
                .map(|step| step.bytes)
                .sum(),
            byte_limit: self.limits.bytes,
            action_limit: self.limits.actions,
            cursor: self.undo.len(),
            len: self.undo.len() + self.redo.len(),
            saved: self.saved.clone(),
        }
    }

    /// Read one row in stack order (newest first). The redo stack already
    /// has this order, while the undo stack is stored oldest first.
    pub(crate) fn entry(&self, index: usize) -> Option<HistoryEntry> {
        let applied = index >= self.redo.len();
        let step = if applied {
            self.undo.iter().rev().nth(index - self.redo.len())?
        } else {
            self.redo.get(index)?
        };
        Some(HistoryEntry {
            id: step.entry_revision,
            label: step.label,
            committed_at: step.committed_at,
            applied,
            saved: self.saved.as_ref() == Some(&step.after),
        })
    }

    pub(crate) fn commit_drafts(
        &mut self,
        base: &ProjectPatch,
        edit: ProjectEdit,
        instrument_kind: Option<&str>,
        code: Vec<ProjectCodePatch>,
        tracks: Vec<(InstrumentEdit, InstrumentEdit)>,
    ) -> Result<Option<ChangeKind>, CommandError> {
        let label = match (&base.edit.instrument, &edit.instrument) {
            (Some(old), Some(next)) if old.target == next.target => {
                instrument_label(old, next, instrument_kind)
            }
            (None, None) => "Edit project",
            _ => return Err(CommandError::InstrumentDraftMismatch),
        };
        let patch = ProjectPatch {
            document: base.document.clone(),
            revision: base.revision,
            target: base.target.clone(),
            edit,
        };
        if code.is_empty() && tracks.is_empty() {
            return self.perform(ProjectOperation::Text(patch), label, &[], None);
        }

        // The editors share a base revision. Validate incoming code against
        // that base before assigning any private intermediate revisions.
        for field in &code {
            self.document.validate_project_code(field)?;
        }
        let mut copy = self.document.clone();
        let mut inverse = Vec::new();
        let mut kinds = Vec::new();
        let mut single_label = label;
        let mut record = |change: Option<blue_data::project::ProjectChange>, label| {
            if let Some(change) = change {
                single_label = change_label(&change.kind, label);
                inverse.push(change.inverse);
                kinds.push(change.kind);
            }
        };
        record(copy.submit(ProjectOperation::Text(patch))?, label);
        for mut patch in code {
            patch.revision = copy.revision();
            let label = patch.field.label();
            record(copy.submit(ProjectOperation::ProjectCode(patch))?, label);
        }
        for (before, next) in tracks {
            if before.target != next.target {
                return Err(CommandError::InstrumentDraftMismatch);
            }
            let row = self
                .document
                .track_instrument_target(&before.target)
                .ok_or(EditError::MissingInstrumentTarget)?;
            let label = instrument_label(&before, &next, Some(row.kind));
            let patch = copy.patch(
                None,
                ProjectEdit {
                    instrument: Some(next),
                    ..Default::default()
                },
            );
            record(copy.submit(ProjectOperation::Text(patch))?, label);
        }
        let label = if inverse.len() > 1 {
            "Edit project drafts"
        } else {
            single_label
        };
        copy.publish_as_one(self.document.revision());
        self.adopt(copy, inverse, kinds, label)
    }

    pub(crate) fn perform(
        &mut self,
        operation: ProjectOperation,
        label: &'static str,
        selection: &[String],
        editor: Option<&str>,
    ) -> Result<Option<ChangeKind>, CommandError> {
        // A drag on a different bar gives the canvas keyboard focus. Keep
        // a subsequent Cut or Delete from targeting the old selection.
        let retarget = match &operation {
            ProjectOperation::Placement(p)
                if !selection.is_empty() && !selection.contains(&p.target) =>
            {
                Some(p.target.clone())
            }
            _ => None,
        };
        let direct = self.direct_bytes(&operation, selection);
        let request = direct.is_none().then(|| operation.clone());
        let mut candidate = direct.is_none().then(|| self.document.clone());
        let document = candidate.as_mut().unwrap_or(&mut self.document);
        let Some(change) = document.submit(operation)? else {
            return Ok(None);
        };
        let update_freeze = matches!(
            change.kind,
            ChangeKind::Freeze { .. }
                | ChangeKind::SoundObject
                | ChangeKind::AudioClipMedia { .. }
                | ChangeKind::AudioAssetsRelinked
                | ChangeKind::Clips
                | ChangeKind::Structure(_)
                | ChangeKind::Selection(_)
        );
        let label = change_label(&change.kind, label);
        let selection = match &change.kind {
            ChangeKind::Selection(SelectionChange::SharedDefinition { .. }) => None,
            ChangeKind::Selection(change) => {
                Some(Box::new(ScoreSelection::new(selection, editor, change)))
            }
            ChangeKind::Freeze { text_targets } => {
                let restored: Vec<_> = text_targets
                    .iter()
                    .filter(|id| document.score_placement_key(id).is_some())
                    .collect();
                let mut after: Vec<_> = selection
                    .iter()
                    .filter_map(|target| {
                        let id = target.strip_prefix("placement:").unwrap_or(target);
                        if text_targets.iter().any(|changed| changed == id) {
                            restored
                                .iter()
                                .any(|restored| *restored == id)
                                .then(|| id.to_owned())
                        } else {
                            Some(target.clone())
                        }
                    })
                    .collect();
                // A context click outside the selection addresses only the
                // clicked placement. Its restored editor becomes primary.
                if restored.len() == 1 && !after.contains(restored[0]) {
                    after.clear();
                }
                for target in restored {
                    if !after.contains(target) {
                        after.push(target.clone());
                    }
                }
                Some(Box::new(ScoreSelection {
                    before: selection.to_vec(),
                    previous_editor: editor.filter(|_| selection.is_empty()).map(str::to_owned),
                    after,
                }))
            }
            ChangeKind::Placement => retarget.map(|id| {
                Box::new(ScoreSelection {
                    before: selection.to_vec(),
                    previous_editor: None,
                    after: vec![id],
                })
            }),
            _ => None,
        };
        let step = Step {
            bytes: 0,
            staged: direct.is_none(),
            selection,
            inverse: vec![change.inverse],
            text_field: ProjectTextField::from_changes(std::slice::from_ref(&change.kind)),
            label,
            committed_at: SystemTime::now(),
            entry_revision: document.revision(),
            after: document.history_state(),
        };
        self.publish_step(candidate, step, direct, request.as_ref())?;
        if update_freeze {
            self.highest_freeze = self.highest_freeze.max(referenced_freeze(&self.document));
        }
        Ok(Some(change.kind))
    }

    pub fn travel(&mut self, redo: bool) -> Result<Option<ChangeKind>, CommandError> {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let Some(step) = from.last() else {
            return Ok(None);
        };
        // Replaying structural changes on a compact copy avoids moving
        // spare Vec capacity into a shared restore record after a later
        // edit expanded a collection. Multi-record replay is also atomic.
        let mut copy = step.staged.then(|| self.document.clone());
        let document = copy.as_mut().unwrap_or(&mut self.document);
        let mut inverse = Vec::with_capacity(step.inverse.len());
        let mut kinds = Vec::with_capacity(step.inverse.len());
        for record in step.inverse.iter().rev() {
            let change = document.replay(record)?;
            inverse.push(change.inverse);
            kinds.push(change.kind);
        }
        let measured = step.measured_bytes(&inverse);
        if let Some(mut copy) = copy {
            if measured > step.bytes
                && from
                    .iter()
                    .chain(to.iter())
                    .fold(measured - step.bytes, |total, other| {
                        total.saturating_add(other.bytes)
                    })
                    > self.limits.bytes
            {
                return Err(CommandError::ReplayLimit);
            }
            copy.publish_as_one(self.document.revision());
            self.document = copy;
        }
        let mut step = from.pop().expect("replayed the last step");
        step.inverse = inverse;
        step.bytes = step.bytes.max(measured);
        to.push(step);
        Ok(widest_change(kinds))
    }

    /// Publish a batch prepared on a copy of the current document as one
    /// step. Nothing changed when it holds no record.
    pub(crate) fn adopt(
        &mut self,
        document: ProjectDocument,
        inverse: Vec<UndoRecord>,
        kinds: Vec<ChangeKind>,
        label: &'static str,
    ) -> Result<Option<ChangeKind>, CommandError> {
        if inverse.is_empty() {
            return Ok(None);
        }
        let step = Step {
            bytes: 0,
            staged: true,
            selection: None,
            inverse: inverse.into_boxed_slice().into_vec(),
            text_field: ProjectTextField::from_changes(&kinds),
            label,
            committed_at: SystemTime::now(),
            entry_revision: document.revision(),
            after: document.history_state(),
        };
        self.publish_step(Some(document), step, None, None)?;
        self.highest_freeze = self.highest_freeze.max(referenced_freeze(&self.document));
        Ok(widest_change(kinds))
    }

    pub(crate) fn live_change(&self, undo: bool) -> Option<blue_data::project::LiveEdit> {
        if let Some(live) = self.reset_live {
            return Some(live);
        }
        let step = if undo { &self.redo } else { &self.undo }.last()?;
        // Records of different kinds have no one live rule, except that a
        // stored setting adds nothing to hear, and control and Mixer edits
        // can be taken together.
        use blue_data::project::LiveEdit::{self, *};
        let parts = |kind| match kind {
            Compiled => Some((true, false, false)),
            // A pure route edit keeps its own classification. When a draft
            // or another edit shares the step, retain the replay warning
            // unless every constituent is known to be live.
            MixerStructure => Some((true, true, false)),
            Manual | Gates | Bypass | Automation | MixerSendAmount | MixerSendEnabled => {
                Some((false, false, false))
            }
            MixerRouting => Some((false, true, false)),
            MixerEffects => Some((false, false, true)),
            Mixed {
                structural,
                routes,
                effects,
            } => Some((structural, routes, effects)),
            _ => None,
        };
        let together = |a, b| -> Option<LiveEdit> {
            let (a, b) = (parts(a)?, parts(b)?);
            Some(Mixed {
                structural: a.0 || b.0,
                routes: a.1 || b.1,
                effects: a.2 || b.2,
            })
        };
        step.inverse
            .iter()
            .map(|record| record.live_edit())
            .try_fold(Stored, |whole, kind| match (whole, kind?) {
                (whole, Stored) => Some(whole),
                (Stored, kind) => Some(kind),
                (Compiled, Orchestra) | (Orchestra, Compiled) => Some(Compiled),
                (whole, kind) if whole == kind => Some(kind),
                (whole, kind) => together(whole, kind),
            })
    }

    pub(crate) fn selection_after(&self, undo: bool) -> Option<(&[String], Option<&str>)> {
        if undo {
            let restored = self.redo.last()?.selection.as_ref()?;
            Some((&restored.before, restored.previous_editor.as_deref()))
        } else {
            let selected = self
                .reset_selection
                .as_ref()
                .or_else(|| self.undo.last()?.selection.as_ref())?;
            Some((&selected.after, None))
        }
    }

    pub(crate) fn state(&self) -> HistoryState {
        self.document.history_state()
    }

    pub(crate) fn mark_saved(&mut self, state: HistoryState) {
        self.saved = Some(state);
        self.xml_rejected = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::SINE;

    #[test]
    fn mixer_messages_use_desktop_labels_without_changing_portable_errors() {
        let issue = blue_data::project::MixerRoutingIssue::SourceDestination;
        assert_eq!(
            routing_message(issue),
            "Choose a Subchannel or Master as the mixer destination"
        );
        for error in [
            EditError::MixerRouting(issue),
            EditError::MixerSubchannelRequired,
            EditError::MixerBsbReference,
        ] {
            assert!(error.to_string().contains("subchannel"));
            let message = CommandError::Edit(error).to_string();
            assert!(message.contains("Subchannel"));
            assert!(!message.contains("this return"));
        }
    }

    impl ProjectHistory {
        fn commit(
            &mut self,
            base: &ProjectPatch,
            title: String,
            score: String,
            instrument: Option<InstrumentEdit>,
            instrument_kind: Option<&str>,
        ) -> Result<Option<ChangeKind>, CommandError> {
            self.commit_drafts(
                base,
                ProjectEdit {
                    title: Some(title),
                    score_text: (base.target.is_some() || !score.is_empty()).then_some(score),
                    instrument,
                },
                instrument_kind,
                vec![],
                vec![],
            )
        }
    }
    fn opened() -> ProjectHistory {
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(SINE, "test", "test").ok);
        ProjectHistory::new(doc)
    }
    fn base(h: &ProjectHistory) -> ProjectPatch {
        let doc = h.document();
        let score = doc.score_targets().remove(0);
        doc.patch(
            Some(score.id),
            ProjectEdit {
                title: Some(doc.project().unwrap().view().title.into()),
                score_text: Some(score.text),
                instrument: None,
            },
        )
    }
    #[test]
    fn focused_object_history_stops_at_unrelated_and_combined_edits() {
        let mut h = opened();
        let patch = base(&h);
        let key = h
            .document()
            .score_placement_key(patch.target.as_ref().unwrap())
            .unwrap();
        for (title, text) in [
            ("Title only", patch.edit.score_text.unwrap()),
            ("Title and phrase", "i1 0 2 441 0.2".to_string()),
        ] {
            let title_only = text == base(&h).edit.score_text.unwrap();
            h.commit(&base(&h), title.into(), text, None, None).unwrap();
            assert!(!h.next_edits_object(false, &key));
            assert_eq!(
                matches!(h.next_text_field(false), Some(ProjectTextField::Title)),
                title_only
            );
            h.travel(false).unwrap();
            assert!(!h.next_edits_object(true, &key));
            assert_eq!(
                matches!(h.next_text_field(true), Some(ProjectTextField::Title)),
                title_only
            );
            h.travel(true).unwrap();
        }
    }

    #[test]
    fn focused_history_cannot_claim_a_combined_title_and_code_step() {
        let mut h = opened();
        let patch = base(&h);
        let mut edit = patch.edit.clone();
        edit.title = Some("New title".into());
        let code = ProjectCodePatch {
            document: patch.document.clone(),
            revision: patch.revision,
            field: ProjectCodeField::GlobalOrchestra,
            text: "; extra".into(),
        };
        h.commit_drafts(&patch, edit, None, vec![code], vec![])
            .unwrap();
        assert_eq!(h.position().len, 1);
        assert!(h.next_text_field(false).is_none());
        h.travel(false).unwrap();
        assert!(h.next_text_field(true).is_none());
        assert!(!h.dirty());
    }

    #[test]
    fn stale_and_replaced_drafts_do_not_branch_history() {
        let mut h = opened();
        let stale = base(&h);
        h.commit(&stale, "First".into(), "".into(), None, None)
            .unwrap();
        h.travel(false).unwrap();
        let before = h.document().project().unwrap().save_xml();
        for (rejected, expected) in [
            (stale, EditError::StaleRevision),
            (base(&opened()), EditError::WrongDocument),
        ] {
            assert!(matches!(
                h.commit(&rejected, "Later".into(), "changed".into(), None, None),
                Err(CommandError::Edit(actual)) if actual == expected
            ));
            assert!(!h.dirty());
            assert_eq!(h.undo_label(), None);
            assert_eq!(h.redo_label(), Some("Edit project title and score"));
            assert_eq!(h.document().project().unwrap().save_xml(), before);
        }
    }
    #[test]
    fn blue_x7_history_distinguishes_post_code_and_comments() {
        let mut h = opened();
        let patch = h
            .document()
            .arrangement_patch(blue_data::project::ArrangementEdit::AddBlueX7 {});
        h.perform(
            ProjectOperation::Arrangement(patch),
            "Add BlueX7",
            &[],
            None,
        )
        .unwrap();
        for (post, label) in [
            (true, "Edit BlueX7 post code"),
            (false, "Edit BlueX7 comments"),
        ] {
            let row = h.document().instrument_targets().pop().unwrap();
            let mut patch = base(&h);
            let mut draft = InstrumentEdit {
                target: row.id,
                text: row.text.unwrap(),
                comment: row.comment,
                ..Default::default()
            };
            patch.edit.instrument = Some(draft.clone());
            if post {
                draft.text.push_str("\n; new post");
            } else {
                draft.comment = Some("Voice notes".into());
            }
            h.commit(
                &patch,
                patch.edit.title.clone().unwrap(),
                patch.edit.score_text.clone().unwrap(),
                Some(draft),
                Some(row.kind),
            )
            .unwrap();
            assert_eq!(h.undo_label(), Some(label));
            h.travel(false).unwrap();
            assert_eq!(h.redo_label(), Some(label));
            h.travel(true).unwrap();
        }
    }

    #[test]
    fn editing_instrument_comments_has_its_own_history_label() {
        let mut h = opened();
        let mut base = base(&h);
        let original = h.document().instrument_targets().remove(0);
        let old = InstrumentEdit {
            target: original.id.clone(),
            text: original.text.clone().unwrap(),
            always_on: original.always_on.clone(),
            comment: original.comment.clone(),
            global_orc: original.global_orc.clone(),
            global_sco: original.global_sco.clone(),
        };
        base.edit.instrument = Some(old.clone());
        let next = InstrumentEdit {
            comment: Some("One\n\tTwo".into()),
            ..old
        };
        let title = base.edit.title.clone().unwrap();
        let score = base.edit.score_text.clone().unwrap();

        assert!(
            h.commit(&base, title, score, Some(next.clone()), Some(original.kind))
                .unwrap()
                .is_some()
        );
        assert_eq!(h.undo_label(), Some("Edit GenericInstrument comments"));
        assert!(h.dirty());
        let edited = h.document().instrument_targets().remove(0);
        assert_eq!(edited.id, original.id);
        assert_eq!(edited.comment, next.comment);

        h.travel(false).unwrap();
        assert_eq!(h.redo_label(), Some("Edit GenericInstrument comments"));
        assert_eq!(h.document().instrument_targets().remove(0), original);
        assert!(!h.dirty());
        h.travel(true).unwrap();
        assert_eq!(h.document().instrument_targets().remove(0), edited);
    }

    #[test]
    fn history_entries_keep_their_identity_on_replay_and_replace_the_redo_branch() {
        let mut h = opened();
        let rename = |h: &mut ProjectHistory, title: &str| {
            let patch = base(h);
            let score = patch.edit.score_text.clone().unwrap();
            h.commit(&patch, title.into(), score, None, None)
                .unwrap()
                .is_some()
        };
        assert_eq!((h.position().cursor, h.position().len), (0, 0));
        assert!(rename(&mut h, "First"));
        assert!(rename(&mut h, "Second"));
        let second = h.entry(0).unwrap();
        let first = h.entry(1).unwrap();
        assert!(second.id > first.id);
        assert_eq!(h.applied_entry_id(), second.id);
        assert_eq!(second.label, first.label);
        assert!(first.applied && second.applied);
        assert!(!first.saved && !second.saved);
        assert!(h.entry(2).is_none());

        let before_save = h.position();
        h.mark_saved(h.state());
        assert!(before_save != h.position());
        assert_eq!(before_save.revision, h.position().revision);
        assert!(h.entry(0).unwrap().saved);

        h.travel(false).unwrap();
        assert_eq!((h.position().cursor, h.position().len), (1, 2));
        let undone = h.entry(0).unwrap();
        assert_eq!(undone.id, second.id);
        assert_eq!(h.applied_entry_id(), first.id);
        assert_eq!(undone.committed_at, second.committed_at);
        assert!(!undone.applied && undone.saved);
        assert_eq!(h.entry(1).unwrap().id, first.id);
        assert!(!rename(&mut h, "First"));
        assert_eq!(h.entry(0).unwrap().id, second.id);

        h.travel(false).unwrap();
        assert_eq!((h.position().cursor, h.position().len), (0, 2));
        assert_eq!(h.entry(0).unwrap().id, second.id);
        assert_eq!(h.entry(1).unwrap().id, first.id);
        assert!(!h.entry(1).unwrap().applied);
        assert_eq!(h.applied_entry_id(), 0);
        h.travel(true).unwrap();
        h.travel(true).unwrap();
        assert!(h.entry(0).unwrap().applied && h.entry(0).unwrap().saved);
        assert_eq!(h.applied_entry_id(), second.id);

        h.travel(false).unwrap();
        assert!(rename(&mut h, "Second"));
        let branch = h.entry(0).unwrap();
        assert!(branch.id > second.id);
        assert_eq!(h.applied_entry_id(), branch.id);
        assert!(!branch.saved);
        assert!(h.dirty());
        assert_eq!((h.position().cursor, h.position().len), (2, 2));
        assert!(h.travel(true).unwrap().is_none());
    }

    #[test]
    fn branch_and_checkpoint_preserve_identity() {
        let mut h = opened();
        let xml = |h: &ProjectHistory| h.document().project().unwrap().save_xml();
        let original = xml(&h);
        let ids = |h: &ProjectHistory| {
            h.document()
                .project()
                .unwrap()
                .view()
                .parameter_ids
                .map(str::to_owned)
        };
        let before = ids(&h);
        assert!(
            h.commit(
                &base(&h),
                "New".into(),
                "i1 0 2 660 0.25".into(),
                None,
                None
            )
            .unwrap()
            .is_some()
        );
        assert_eq!(h.undo_label(), Some("Edit project title and score"));
        assert!(h.dirty());
        let edited = xml(&h);
        h.mark_saved(h.state());
        assert!(!h.dirty());
        h.travel(false).unwrap();
        assert_eq!(xml(&h), original);
        assert!(h.dirty());
        assert!(
            h.commit(&base(&h), "bad\0".into(), "".into(), None, None)
                .is_err()
        );
        assert_eq!(xml(&h), original);
        h.travel(true).unwrap();
        assert_eq!(xml(&h), edited);
        assert_eq!(ids(&h), before);
        assert!(!h.dirty());
        h.travel(false).unwrap();
        let score = h.document.project().unwrap().view().score_text.to_owned();
        h.commit(&base(&h), "Branch".into(), score, None, None)
            .unwrap();
        assert_eq!(h.undo_label(), Some("Rename project"));
        assert!(h.dirty());
        assert!(h.travel(true).unwrap().is_none());
    }

    /// A tool can change several things in one step. Its undo must still
    /// have a rule that keeps the pass playing and takes every part.
    #[test]
    fn one_step_of_different_mixer_edits_takes_each_part() {
        use blue_data::project::{LiveEdit, MixerEdit, ProjectOperation};

        let xml = include_str!("../../../rust/fixtures/automation-gain.blue");
        for structural in [true, false] {
            let mut doc = ProjectDocument::default();
            assert!(doc.load_xml(xml, "gain.blue", "history").ok);
            let mut history = ProjectHistory::new(doc);
            let mut copy = history.document().clone();
            let target = copy.mixer_snapshot().channels[0].id.clone();
            let (mut inverse, mut kinds) = (vec![], vec![]);
            let first = if structural {
                MixerEdit::AddSubchannel {}
            } else {
                MixerEdit::SetChannelGates {
                    target: target.clone(),
                    muted: Some(true),
                    solo: None,
                }
            };
            let level = MixerEdit::SetChannelLevel {
                target,
                level: -6.0,
            };
            for edit in [first, level] {
                let patch = copy.mixer_patch(edit);
                let change = copy.submit(ProjectOperation::Mixer(patch)).unwrap();
                let change = change.unwrap();
                inverse.push(change.inverse);
                kinds.push(change.kind);
            }
            history.adopt(copy, inverse, kinds, "Tool edit").unwrap();
            let whole = Some(LiveEdit::Mixed {
                structural,
                routes: structural,
                effects: false,
            });
            assert_eq!(history.live_change(false), whole);
            history.travel(false).unwrap();
            assert_eq!(history.live_change(true), whole);
        }
    }
}
