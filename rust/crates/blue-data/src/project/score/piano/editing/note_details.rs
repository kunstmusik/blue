//! Reversible single-note templates and batches of values for one definition.
use super::super::note_template_override;
use super::{
    Action, ChangeKind, EditError, Piano, PianoRollAction, PianoRollEdit, groups::validate_indices,
    named,
};
use crate::project::xml::valid_text;
use serde::{Deserialize, Deserializer, Serialize};
use std::mem;

/// Authored data separate from the note geometry projection.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PianoNoteDetails {
    pub note_template: Option<String>,
    /// Values in the roll's definition order, independent of XML entry order.
    pub field_values: Vec<f64>,
}

#[derive(Retained, Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PianoFieldValue {
    /// Note index in the patch's authored order and revision.
    pub index: usize,
    pub value: f64,
}

impl<'de> Deserialize<'de> for PianoFieldValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            index: usize,
            value: f64,
        }

        let Fields { index, value } = named(deserializer)?;
        Ok(Self { index, value })
    }
}

#[derive(Retained, Clone, Debug)]
pub(super) struct NoteDetailsHistory(Inverse);

#[derive(Retained, Clone, Debug)]
enum Inverse {
    Template {
        index: usize,
        template: Option<String>,
    },
    FieldValues(Vec<ValueChange>),
}

#[derive(Retained, Clone, Debug)]
struct ValueChange {
    note: usize,
    slot: usize,
    value: f64,
}

pub(super) fn swap(
    piano: &mut Piano,
    action: &mut PianoRollAction,
) -> Result<Option<ChangeKind>, EditError> {
    let mut inverse = match &mut action.0 {
        Action::Edit(PianoRollEdit::SetNoteTemplate { index, template }) => {
            let note = piano.events.get(*index).ok_or(EditError::PianoNoteIndex)?;
            if !valid_text(template) {
                return Err(EditError::InvalidPianoNoteTemplate);
            }
            let replacement = note_template_override(template, &piano.template);
            if replacement == note.template.as_deref() {
                return Ok(None);
            }
            Inverse::Template {
                index: *index,
                template: replacement.is_some().then(|| mem::take(template)),
            }
        }
        Action::Edit(PianoRollEdit::SetFieldValues { field, values }) => {
            let changes = prepare_field_values(piano, *field, values)?;
            if changes.is_empty() {
                return Ok(None);
            }
            Inverse::FieldValues(changes)
        }
        Action::RestoreNoteDetails(NoteDetailsHistory(inverse)) => {
            inverse.swap(piano);
            return Ok(Some(ChangeKind::PianoRoll));
        }
        _ => unreachable!("piano roll note details operation"),
    };
    inverse.swap(piano);
    action.0 = Action::RestoreNoteDetails(NoteDetailsHistory(inverse));
    Ok(Some(ChangeKind::PianoRoll))
}

fn prepare_field_values(
    piano: &Piano,
    field: usize,
    values: &[PianoFieldValue],
) -> Result<Vec<ValueChange>, EditError> {
    let definition = piano.defs.get(field).ok_or(EditError::PianoFieldIndex)?;
    validate_indices(piano.events.len(), values.iter().map(|value| value.index))?;
    let mut changes = Vec::new();
    for &PianoFieldValue { index, value } in values {
        if !value.is_finite() || definition.convert(value) != Some(value) {
            return Err(EditError::InvalidPianoNoteFieldValue);
        }
        let (slot, &(_, previous)) = piano.events[index]
            .values
            .iter()
            .enumerate()
            .find(|&(_, &(definition, _))| definition == field)
            .expect("each note contains every field");
        if previous != value {
            changes.push(ValueChange {
                note: index,
                slot,
                value,
            });
        }
    }
    Ok(changes)
}

impl Inverse {
    fn swap(&mut self, piano: &mut Piano) {
        match self {
            Self::Template { index, template } => {
                mem::swap(&mut piano.events[*index].template, template);
            }
            Self::FieldValues(changes) => {
                for change in changes {
                    mem::swap(
                        &mut piano.events[change.note].values[change.slot].1,
                        &mut change.value,
                    );
                }
            }
        }
    }
}
