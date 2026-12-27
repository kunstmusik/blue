//! A placed object can share the inspector without owning a score text buffer.
//! Cache the selected editor projection once per revision, never per paint or player tick.
use super::ProjectEditor;
use blue_data::project::{
    ChangeKind, MachineEdit, MachineSound, ObjectPropertiesKind, PatternGridEdit, PatternGridPatch,
    PatternGridProjection, PatternRowChange, PatternSourcePianoRollPatch, PianoNoteKey,
    PianoRollEdit, PianoRollPatch, PianoRollProjection, PlacementKey, PolyObjectChild,
    ProjectDocument, ProjectOperation, SoundObjectContent, SoundObjectEdit, SoundObjectPatch,
};
use std::rc::Rc;

pub(super) struct Inspection {
    key: PlacementKey,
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
    /// Positional transition into this revision only. Repeated names and
    /// duplicate contents cannot tell us which row moved.
    pub(crate) rows_changed: Option<PatternRowChange>,
}

impl PatternBinding {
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

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PianoRollBinding {
    pub(crate) document: String,
    pub(crate) revision: u32,
    pub(crate) source_row: Option<String>,
    pub(crate) roll: PianoRollProjection,
    /// Same authored order as roll.notes, including visually identical notes.
    pub(crate) keys: Vec<PianoNoteKey>,
}

/// Capture the owner when preparing the edit, including drafts settled on blur.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PianoRollChange {
    pub(crate) source_row: Option<String>,
    pub(crate) patch: PianoRollPatch,
}

impl PianoRollChange {
    pub(crate) fn operation(self) -> ProjectOperation {
        let patch = self.patch;
        match self.source_row {
            None => ProjectOperation::PianoRoll(patch),
            Some(row) => ProjectOperation::PatternSourcePianoRoll(PatternSourcePianoRollPatch {
                document: patch.document,
                revision: patch.revision,
                row,
                target: patch.target,
                op: patch.op,
            }),
        }
    }
}

impl PianoRollBinding {
    pub(crate) fn patch(&self, op: PianoRollEdit) -> PianoRollChange {
        PianoRollChange {
            source_row: self.source_row.clone(),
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
            ObjectEditor::PianoRoll(binding) => binding.source_row.as_deref(),
            _ => None,
        }
    }

    pub(super) fn inspect_source(
        &self,
        key: &PlacementKey,
        row: &str,
        change: Option<&ChangeKind>,
    ) -> Option<Inspection> {
        self.inspect_pattern(key, Some(row), change)
            .or_else(|| self.inspect_roll(key, Some(row)))
    }

    fn inspect_roll(&self, key: &PlacementKey, row: Option<&str>) -> Option<Inspection> {
        let doc = self.history()?.document();
        let id = key.to_opaque_id();
        let (roll, keys) = match row {
            Some(row) => (
                doc.pattern_source_piano_roll(row, &id).ok()?,
                doc.pattern_source_piano_note_keys(row, &id).ok()?,
            ),
            None => (doc.piano_roll(&id).ok()?, doc.piano_note_keys(&id).ok()?),
        };
        Some(Inspection {
            key: key.clone(),
            editor: ObjectEditor::PianoRoll(Rc::new(PianoRollBinding {
                document: self.draft.as_ref()?.base.document.clone(),
                revision: doc.revision(),
                source_row: row.map(str::to_owned),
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
            key: key.clone(),
            editor: ObjectEditor::Pattern(Rc::new(PatternBinding {
                document: self.draft.as_ref()?.base.document.clone(),
                revision: doc.revision(),
                grid,
                source_row: row.map(str::to_owned),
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
            ObjectPropertiesKind::PianoRoll => return self.inspect_roll(key, None),
            ObjectPropertiesKind::PatternObject => return self.inspect_pattern(key, None, change),
        };
        Some(Inspection {
            key: key.clone(),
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
            self.inspection = match self.inspected_source_row() {
                Some(row) => self.inspect_source(&inspection.key, row, change),
                None => self.inspect(&inspection.key, change),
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
        Some(&self.inspection.as_ref()?.key)
    }
}
