//! A placed object can share the inspector without owning a score text buffer.
//! Cache the selected editor projection once per revision, never per paint or player tick.
use super::ProjectEditor;
use blue_data::project::{
    BlueLivePianoRollPatch, BlueLiveSlot, ChangeKind, ClipsPianoRollPatch, ClipsSlot, MachineEdit,
    MachineSound, ObjectPropertiesKind, PatternGridEdit, PatternGridPatch, PatternGridProjection,
    PatternRowChange, PatternSourcePianoRollPatch, PianoNoteKey, PianoRollEdit, PianoRollPatch,
    PianoRollProjection, PlacementKey, PolyObjectChild, ProjectDocument, ProjectOperation,
    SoundObjectContent, SoundObjectEdit, SoundObjectPatch,
};
use std::rc::Rc;

pub(super) struct Inspection {
    key: Option<PlacementKey>,
    editor: ObjectEditor,
}

enum ObjectEditor {
    Group(Rc<PolyBinding>),
    Pattern(Rc<PatternBinding>),
    PianoRoll(Rc<PianoRollBinding>),
    Content(Rc<SoundObjectBinding>),
    Machine(Rc<MachineBinding>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PatternBinding {
    pub(crate) document: String,
    pub(crate) revision: u32,
    pub(crate) grid: PatternGridProjection,
    pub(crate) source_row: Option<String>,
    pub(crate) live_slot: Option<BlueLiveSlot>,
    /// Positional transition into this revision only. Repeated names and
    /// duplicate contents cannot tell us which row moved.
    pub(crate) rows_changed: Option<PatternRowChange>,
}

impl PatternBinding {
    pub(crate) fn placed(&self) -> bool {
        self.source_row.is_none() && self.live_slot.is_none()
    }

    pub(crate) fn patch(&self, op: PatternGridEdit) -> PatternGridPatch {
        PatternGridPatch {
            document: self.document.clone(),
            revision: self.revision,
            target: self.grid.id.clone(),
            op,
        }
    }

    pub(crate) fn matches(&self, patch: &PatternGridPatch) -> bool {
        self.document == patch.document
            && self.revision == patch.revision
            && self.grid.id == patch.target
    }
}

/// The projection ID identifies the roll within this owner. A bin has no
/// Score placement, and its clip ID alone never authorizes a cell edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RollOwner {
    Placement,
    Pattern(String),
    Clip(ClipsSlot),
    Live(BlueLiveSlot),
    Resource,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PianoRollBinding {
    pub(crate) document: String,
    pub(crate) revision: u32,
    pub(crate) owner: RollOwner,
    pub(crate) roll: PianoRollProjection,
    /// Same authored order as roll.notes, including visually identical notes.
    pub(crate) keys: Vec<PianoNoteKey>,
}

/// Capture the owner when preparing the edit, including drafts settled on blur.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PianoRollChange {
    pub(crate) owner: RollOwner,
    pub(crate) patch: PianoRollPatch,
}

impl PianoRollChange {
    pub(crate) fn operation(self) -> ProjectOperation {
        let patch = self.patch;
        match self.owner {
            RollOwner::Resource => unreachable!("resource notes are local to the library draft"),
            RollOwner::Placement => ProjectOperation::PianoRoll(patch),
            RollOwner::Clip(slot) => ProjectOperation::ClipsPianoRoll(ClipsPianoRollPatch {
                document: patch.document,
                revision: patch.revision,
                slot,
                target: patch.target,
                op: patch.op,
            }),
            RollOwner::Live(slot) => ProjectOperation::BlueLivePianoRoll(BlueLivePianoRollPatch {
                document: patch.document,
                revision: patch.revision,
                slot,
                target: patch.target,
                op: patch.op,
            }),
            RollOwner::Pattern(row) => {
                ProjectOperation::PatternSourcePianoRoll(PatternSourcePianoRollPatch {
                    document: patch.document,
                    revision: patch.revision,
                    row,
                    target: patch.target,
                    op: patch.op,
                })
            }
        }
    }
}

impl PianoRollBinding {
    pub(crate) fn source_row(&self) -> Option<&str> {
        match &self.owner {
            RollOwner::Pattern(row) => Some(row),
            _ => None,
        }
    }

    pub(crate) fn placed(&self) -> bool {
        matches!(self.owner, RollOwner::Placement)
    }

    pub(crate) fn patch(&self, op: PianoRollEdit) -> PianoRollChange {
        PianoRollChange {
            owner: self.owner.clone(),
            patch: PianoRollPatch {
                document: self.document.clone(),
                revision: self.revision,
                target: self.roll.id.clone(),
                op,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SoundObjectBinding {
    pub(crate) duration_beats: f64,
    pub(crate) document: String,
    pub(crate) revision: u32,
    pub(crate) target: String,
    pub(crate) content: SoundObjectContent,
}

impl SoundObjectBinding {
    pub(crate) fn patch(&self, op: SoundObjectEdit) -> SoundObjectPatch {
        SoundObjectPatch {
            document: self.document.clone(),
            revision: self.revision,
            target: self.target.clone(),
            op,
        }
    }
}

pub(crate) struct PolyBinding {
    pub(crate) target: String,
    pub(crate) children: Vec<PolyObjectChild>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MachineBinding {
    pub(crate) document: String,
    pub(crate) revision: u32,
    pub(crate) target: String,
    pub(crate) sound: MachineSound,
}

impl MachineBinding {
    pub(crate) fn patch(&self, edit: MachineEdit) -> SoundObjectPatch {
        SoundObjectPatch {
            document: self.document.clone(),
            revision: self.revision,
            target: self.target.clone(),
            op: SoundObjectEdit::Machine { edit },
        }
    }
}

impl ProjectEditor {
    pub(crate) fn inspected_source_row(&self) -> Option<&str> {
        match &self.inspection.as_ref()?.editor {
            ObjectEditor::Pattern(binding) => binding.source_row.as_deref(),
            ObjectEditor::PianoRoll(binding) => binding.source_row(),
            _ => None,
        }
    }

    pub(crate) fn inspected_bin(&self) -> Option<(&ClipsSlot, &str)> {
        let ObjectEditor::PianoRoll(binding) = &self.inspection.as_ref()?.editor else {
            return None;
        };
        let RollOwner::Clip(slot) = &binding.owner else {
            return None;
        };
        Some((slot, &binding.roll.id))
    }

    pub(crate) fn inspected_live_cell(&self) -> Option<(&BlueLiveSlot, &str)> {
        match &self.inspection.as_ref()?.editor {
            ObjectEditor::PianoRoll(binding) => {
                let RollOwner::Live(slot) = &binding.owner else {
                    return None;
                };
                Some((slot, &binding.roll.id))
            }
            ObjectEditor::Pattern(binding) => Some((binding.live_slot.as_ref()?, &binding.grid.id)),
            _ => None,
        }
    }

    pub(super) fn inspect_live_cell(
        &self,
        slot: &BlueLiveSlot,
        id: &str,
        change: Option<&ChangeKind>,
    ) -> Option<Inspection> {
        let doc = self.history()?.document();
        let Ok(grid) = doc.blue_live_pattern_grid(slot, id) else {
            return self.inspect_roll(None, RollOwner::Live(*slot), id);
        };
        let rows_changed = match change {
            Some(ChangeKind::BlueLivePatternRows { target, change }) if target == id => {
                Some(change.clone())
            }
            _ => None,
        };
        Some(Inspection {
            key: None,
            editor: ObjectEditor::Pattern(Rc::new(PatternBinding {
                document: self.draft.as_ref()?.base.document.clone(),
                revision: doc.revision(),
                grid,
                source_row: None,
                live_slot: Some(*slot),
                rows_changed,
            })),
        })
    }

    pub(super) fn inspect_bin(&self, slot: &ClipsSlot, id: &str) -> Option<Inspection> {
        self.inspect_roll(None, RollOwner::Clip(slot.clone()), id)
    }

    pub(super) fn inspect_source(
        &self,
        key: &PlacementKey,
        row: &str,
        change: Option<&ChangeKind>,
    ) -> Option<Inspection> {
        self.inspect_pattern(key, Some(row), change).or_else(|| {
            self.inspect_roll(
                Some(key),
                RollOwner::Pattern(row.to_owned()),
                &key.to_opaque_id(),
            )
        })
    }

    fn inspect_roll(
        &self,
        key: Option<&PlacementKey>,
        owner: RollOwner,
        id: &str,
    ) -> Option<Inspection> {
        let doc = self.history()?.document();
        let (roll, keys) = match &owner {
            RollOwner::Pattern(row) => (
                doc.pattern_source_piano_roll(row, id).ok()?,
                doc.pattern_source_piano_note_keys(row, id).ok()?,
            ),
            RollOwner::Live(slot) => (
                doc.blue_live_piano_roll(slot, id).ok()?,
                doc.blue_live_piano_note_keys(slot, id).ok()?,
            ),
            RollOwner::Clip(slot) => (
                doc.clips_piano_roll(slot, id).ok()?,
                doc.clips_piano_note_keys(slot, id).ok()?,
            ),
            RollOwner::Resource => return None,
            RollOwner::Placement => (doc.piano_roll(id).ok()?, doc.piano_note_keys(id).ok()?),
        };
        Some(Inspection {
            key: key.cloned(),
            editor: ObjectEditor::PianoRoll(Rc::new(PianoRollBinding {
                document: self.draft.as_ref()?.base.document.clone(),
                revision: doc.revision(),
                owner,
                roll,
                keys,
            })),
        })
    }

    fn inspect_pattern(
        &self,
        key: &PlacementKey,
        row: Option<&str>,
        change: Option<&ChangeKind>,
    ) -> Option<Inspection> {
        let doc = self.history()?.document();
        let id = key.to_opaque_id();
        let grid = match row {
            Some(row) => doc.pattern_source_grid(row, &id),
            None => doc.pattern_grid(&id),
        }
        .ok()?;
        let rows_changed = match change {
            Some(ChangeKind::PatternRows { target, change }) if target == &id => {
                Some(change.clone())
            }
            _ => None,
        };
        Some(Inspection {
            key: Some(key.clone()),
            editor: ObjectEditor::Pattern(Rc::new(PatternBinding {
                document: self.draft.as_ref()?.base.document.clone(),
                revision: doc.revision(),
                grid,
                source_row: row.map(str::to_owned),
                live_slot: None,
                rows_changed,
            })),
        })
    }

    pub(super) fn inspect(
        &self,
        key: &PlacementKey,
        change: Option<&ChangeKind>,
    ) -> Option<Inspection> {
        let doc = self.history()?.document();
        let id = key.to_opaque_id();
        let properties = doc.object_properties(&id).ok()?;
        let editor = match properties.kind {
            ObjectPropertiesKind::GenericScore => return None,
            ObjectPropertiesKind::Machine => ObjectEditor::Machine(Rc::new(MachineBinding {
                document: self.draft.as_ref()?.base.document.clone(),
                revision: doc.revision(),
                sound: doc.machine_sound(&id).ok()?,
                target: id,
            })),
            ObjectPropertiesKind::PolyObject => ObjectEditor::Group(Rc::new(PolyBinding {
                children: doc.poly_object_children(&id)?,
                target: id,
            })),
            ObjectPropertiesKind::Comment
            | ObjectPropertiesKind::AudioFile
            | ObjectPropertiesKind::External
            | ObjectPropertiesKind::LineObject
            | ObjectPropertiesKind::ZakLineObject
            | ObjectPropertiesKind::JMask
            | ObjectPropertiesKind::TrackerObject
            | ObjectPropertiesKind::PythonObject
            | ObjectPropertiesKind::JavaScriptObject
            | ObjectPropertiesKind::ClojureObject => {
                ObjectEditor::Content(Rc::new(SoundObjectBinding {
                    duration_beats: properties.duration.beats,
                    document: self.draft.as_ref()?.base.document.clone(),
                    revision: doc.revision(),
                    content: doc.sound_object_content(&id).ok()?,
                    target: id,
                }))
            }
            ObjectPropertiesKind::PianoRoll => {
                return self.inspect_roll(Some(key), RollOwner::Placement, &id);
            }
            ObjectPropertiesKind::PatternObject => return self.inspect_pattern(key, None, change),
        };
        Some(Inspection {
            key: Some(key.clone()),
            editor,
        })
    }

    pub(super) fn refresh_inspection(&mut self, change: Option<&ChangeKind>) {
        if let Some(inspection) = &self.inspection
            && (!matches!(inspection.editor, ObjectEditor::Group(_))
                || matches!(
                    change,
                    Some(
                        ChangeKind::Structure(_)
                            | ChangeKind::Selection(_)
                            | ChangeKind::Layer
                            | ChangeKind::ObjectProperties
                            | ChangeKind::Placement
                            | ChangeKind::ScoreTiming
                    )
                ))
        {
            self.inspection = if let Some((slot, id)) = self.inspected_bin() {
                self.inspect_bin(slot, id)
            } else if let Some((slot, id)) = self.inspected_live_cell() {
                // A row or column insertion can move the surviving object. Only
                // a fresh projection may follow its ID, never an in-flight edit.
                self.inspect_live_cell(slot, id, change).or_else(|| {
                    let live = self.history()?.document().blue_live().ok()?;
                    let cell = live.cells.iter().find(|cell| cell.id == id)?;
                    self.inspect_live_cell(&cell.slot, id, change)
                })
            } else {
                inspection
                    .key
                    .as_ref()
                    .and_then(|key| match self.inspected_source_row() {
                        Some(row) => self.inspect_source(key, row, change),
                        None => self.inspect(key, change),
                    })
            };
        }
    }

    pub(crate) fn selected_track_clip_document(&self) -> Option<(&str, &ProjectDocument)> {
        Some((self.selected_track_clip()?, self.history()?.document()))
    }

    pub(crate) fn inspected_pattern(&self) -> Option<Rc<PatternBinding>> {
        match &self.inspection.as_ref()?.editor {
            ObjectEditor::Pattern(binding) => Some(binding.clone()),
            _ => None,
        }
    }

    pub(crate) fn inspected_piano_roll(&self) -> Option<Rc<PianoRollBinding>> {
        match &self.inspection.as_ref()?.editor {
            ObjectEditor::PianoRoll(binding) => Some(binding.clone()),
            _ => None,
        }
    }

    pub(crate) fn inspected_sound_object(&self) -> Option<Rc<SoundObjectBinding>> {
        match &self.inspection.as_ref()?.editor {
            ObjectEditor::Content(binding) => Some(binding.clone()),
            _ => None,
        }
    }

    pub(crate) fn inspected_poly(&self) -> Option<Rc<PolyBinding>> {
        match &self.inspection.as_ref()?.editor {
            ObjectEditor::Group(binding) => Some(binding.clone()),
            _ => None,
        }
    }

    pub(crate) fn inspected_machine(&self) -> Option<Rc<MachineBinding>> {
        match &self.inspection.as_ref()?.editor {
            ObjectEditor::Machine(binding) => Some(binding.clone()),
            _ => None,
        }
    }

    pub(crate) fn has_object_editor(&self) -> bool {
        self.selected_track_clip().is_some() || self.inspection.is_some()
    }

    pub(crate) fn inspected_object(&self) -> Option<&PlacementKey> {
        self.inspection.as_ref()?.key.as_ref()
    }
}
