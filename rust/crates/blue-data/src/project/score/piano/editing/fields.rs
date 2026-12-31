//! Ordered definitions and reversible note value relinking.
use super::super::{is_ecmascript_whitespace, substitute};
use super::{Action, ChangeKind, EditError, Piano, PianoRollAction, PianoRollEdit};
use crate::project::xml::{MAX_NODES, valid_text};
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, mem};

#[derive(Retained, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE", try_from = "String")]
pub enum PianoFieldType {
    Continuous,
    Discrete,
}

impl TryFrom<String> for PianoFieldType {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "CONTINUOUS" => Ok(Self::Continuous),
            "DISCRETE" => Ok(Self::Discrete),
            _ => Err("Invalid piano roll field type"),
        }
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PianoFieldDefinition {
    pub field_name: String,
    pub field_type: PianoFieldType,
    pub min_value: f64,
    pub max_value: f64,
    pub default_value: f64,
}

#[derive(Retained, Clone, Debug)]
pub(super) enum FieldHistory {
    Replace {
        index: usize,
        definition: PianoFieldDefinition,
    },
    Remove {
        index: usize,
    },
    Insert {
        index: usize,
        definition: PianoFieldDefinition,
        /// Entry position and value in each note's authored order.
        values: Vec<(usize, f64)>,
    },
    Move {
        index: usize,
        to: usize,
        move_values: Vec<bool>,
    },
}

pub(super) fn swap(
    piano: &mut Piano,
    action: &mut PianoRollAction,
) -> Result<Option<ChangeKind>, EditError> {
    let change = match &action.0 {
        Action::Edit(PianoRollEdit::AddField { definition }) => {
            validate_definition(piano, None, definition)?;
            validate_capacity(piano)?;
            FieldHistory::Insert {
                index: piano.defs.len(),
                definition: definition.clone(),
                values: piano
                    .events
                    .iter()
                    .map(|note| (note.values.len(), definition.default_value))
                    .collect(),
            }
        }
        Action::Edit(PianoRollEdit::UpdateField { index, definition }) => {
            let current = get_definition(piano, *index)?;
            if current == definition {
                return Ok(None);
            }
            validate_definition(piano, Some(*index), definition)?;
            if current.field_name != definition.field_name {
                validate_template_dependencies(piano, Some(current))?;
            }
            if piano
                .events
                .iter()
                .flat_map(|note| &note.values)
                .any(|&(field, value)| field == *index && definition.convert(value) != Some(value))
            {
                return Err(EditError::InvalidPianoNoteFieldValue);
            }
            FieldHistory::Replace {
                index: *index,
                definition: definition.clone(),
            }
        }
        Action::Edit(PianoRollEdit::RemoveField { index }) => {
            validate_template_dependencies(piano, Some(get_definition(piano, *index)?))?;
            FieldHistory::Remove { index: *index }
        }
        Action::Edit(PianoRollEdit::MoveField { index, to }) => {
            get_definition(piano, *index)?;
            get_definition(piano, *to)?;
            if index == to {
                return Ok(None);
            }
            validate_template_dependencies(piano, None)?;
            FieldHistory::Move {
                index: *index,
                to: *to,
                move_values: piano
                    .events
                    .iter()
                    .map(|note| {
                        note.values
                            .iter()
                            .enumerate()
                            .all(|(slot, &(field, _))| slot == field)
                    })
                    .collect(),
            }
        }
        Action::RestoreField(change) => change.clone(),
        _ => unreachable!("piano roll field operation"),
    };
    action.0 = Action::RestoreField(apply(piano, change));
    Ok(Some(ChangeKind::PianoRoll))
}

fn get_definition(piano: &Piano, index: usize) -> Result<&PianoFieldDefinition, EditError> {
    piano.defs.get(index).ok_or(EditError::PianoFieldIndex)
}

fn validate_definition(
    piano: &Piano,
    index: Option<usize>,
    definition: &PianoFieldDefinition,
) -> Result<(), EditError> {
    let name = &definition.field_name;
    // Electron rejects blank names on reload, even in older files.
    if name.trim_matches(is_ecmascript_whitespace).is_empty() || !valid_text(name) {
        return Err(EditError::InvalidPianoFieldName);
    }
    // A nonblank loaded name may predate the authoring rules.
    let name_changed = index.is_none_or(|index| piano.defs[index].field_name != *name);
    if name_changed
        && (name
            .chars()
            .any(|character| character.is_control() || matches!(character, '<' | '>'))
            || matches!(
                name.as_str(),
                "INSTR_ID" | "INSTR_NAME" | "START" | "DUR" | "FREQ"
            ))
    {
        return Err(EditError::InvalidPianoFieldName);
    }
    if piano
        .defs
        .iter()
        .enumerate()
        .any(|(position, field)| index != Some(position) && field.field_name == *name)
    {
        return Err(EditError::DuplicatePianoFieldName);
    }
    if !definition.min_value.is_finite()
        || !definition.max_value.is_finite()
        || !definition.default_value.is_finite()
        || definition.convert(definition.default_value) != Some(definition.default_value)
    {
        return Err(EditError::InvalidPianoFieldDefinition);
    }
    Ok(())
}

fn validate_capacity(piano: &Piano) -> Result<(), EditError> {
    // Each canonical note contributes nine basic nodes and one element per
    // authored field. This lower bound excludes project and template nodes.
    let fields = piano.defs.len() + 1;
    let minimum_nodes = piano
        .events
        .len()
        .checked_mul(fields + 9)
        .and_then(|notes| notes.checked_add(fields));
    if minimum_nodes.is_none_or(|count| count >= MAX_NODES as usize) {
        return Err(EditError::PianoFieldXmlLimit);
    }
    Ok(())
}

fn validate_template_dependencies(
    piano: &Piano,
    definition: Option<&PianoFieldDefinition>,
) -> Result<(), EditError> {
    let token = definition.map(|definition| format!("<{}>", definition.field_name));
    let may_break_template = |template: &str| {
        let references_changed_field = |text: &str| {
            token.as_deref().is_some_and(|token| text.contains(token))
                || has_nested_angle_pairs(text)
        };
        if references_changed_field(template) {
            return true;
        }
        if !piano.instrument.contains(['<', '>']) {
            return false;
        }

        // Instrument substitution can introduce a complete token or open an
        // outer pair around a later placeholder. Use the compiler's bounded
        // substitution so this check cannot expand an arbitrarily large name.
        let mut expanded = Cow::Borrowed(template);
        let trimmed = piano.instrument.trim_matches(is_ecmascript_whitespace);
        substitute(&mut expanded, "<INSTR_ID>", &[trimmed]).is_err()
            || substitute(&mut expanded, "<INSTR_NAME>", &[&piano.instrument]).is_err()
            || references_changed_field(&expanded)
    };
    if may_break_template(&piano.template)
        || piano
            .events
            .iter()
            .filter_map(|event| event.template.as_deref())
            .any(may_break_template)
    {
        return Err(EditError::PianoFieldTemplateReference);
    }
    Ok(())
}

fn has_nested_angle_pairs(template: &str) -> bool {
    let mut level = 0usize;
    let mut inner_pair = false;
    for byte in template.bytes() {
        match byte {
            b'<' => {
                // An unmatched literal '<' before ordinary sibling tokens does
                // not make those siblings a nested substitution.
                inner_pair = false;
                level += 1;
            }
            b'>' if level > 0 => {
                level -= 1;
                if inner_pair {
                    return true;
                }
                inner_pair = level > 0;
            }
            _ => {}
        }
    }
    false
}

fn apply(piano: &mut Piano, change: FieldHistory) -> FieldHistory {
    match change {
        FieldHistory::Replace { index, definition } => FieldHistory::Replace {
            index,
            definition: mem::replace(&mut piano.defs[index], definition),
        },
        FieldHistory::Remove { index } => {
            let definition = piano.defs.remove(index);
            let values = piano
                .events
                .iter_mut()
                .map(|note| {
                    let slot = note
                        .values
                        .iter()
                        .position(|&(field, _)| field == index)
                        .expect("each note contains every field");
                    let (_, removed) = note.values.remove(slot);
                    for (field, _) in &mut note.values {
                        if *field > index {
                            *field -= 1;
                        }
                    }
                    (slot, removed)
                })
                .collect();
            FieldHistory::Insert {
                index,
                definition,
                values,
            }
        }
        FieldHistory::Insert {
            index,
            definition,
            values,
        } => {
            debug_assert_eq!(piano.events.len(), values.len());
            piano.defs.insert(index, definition);
            for (note, (slot, value)) in piano.events.iter_mut().zip(values) {
                for (field, _) in &mut note.values {
                    if *field >= index {
                        *field += 1;
                    }
                }
                note.values.insert(slot, (index, value));
            }
            FieldHistory::Remove { index }
        }
        FieldHistory::Move {
            index,
            to,
            move_values,
        } => {
            let definition = piano.defs.remove(index);
            piano.defs.insert(to, definition);
            for (note, &move_value) in piano.events.iter_mut().zip(&move_values) {
                // Conventional notes follow the definition order. Legacy
                // note slots stay in authored order, even if the definition
                // move happens to bring their slots into alignment.
                if move_value {
                    let value = note.values.remove(index);
                    note.values.insert(to, value);
                }
                for (field, _) in &mut note.values {
                    if *field == index {
                        *field = to;
                    } else if index < *field && *field <= to {
                        *field -= 1;
                    } else if to <= *field && *field < index {
                        *field += 1;
                    }
                }
            }
            FieldHistory::Move {
                index: to,
                to: index,
                move_values,
            }
        }
    }
}
