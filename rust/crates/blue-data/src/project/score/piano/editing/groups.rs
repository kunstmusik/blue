//! Validate grouped edits up front and swap only the affected note fields or slots.
use super::{
    Action, ChangeKind, EditError, Event, NodeId, NotePosition, NoteSpan, Piano, PianoRollAction,
    PianoRollEdit, named, validate_move, validate_resize,
};
use serde::{Deserialize, Deserializer, Serialize};
use std::{collections::HashSet, mem};

/// A move in roll-local beats and absolute pitch at the patch's revision.
#[derive(Retained, Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PianoNoteMove {
    pub index: usize,
    pub start: f64,
    pub octave: i64,
    pub scale_degree: i64,
}

impl<'de> Deserialize<'de> for PianoNoteMove {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Fields {
            index: usize,
            start: f64,
            octave: i64,
            scale_degree: i64,
        }

        let Fields {
            index,
            start,
            octave,
            scale_degree,
        } = named(deserializer)?;
        Ok(Self {
            index,
            start,
            octave,
            scale_degree,
        })
    }
}

/// A resize in roll-local beats at the patch's revision.
#[derive(Retained, Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PianoNoteResize {
    pub index: usize,
    pub start: f64,
    pub duration: f64,
}

impl<'de> Deserialize<'de> for PianoNoteResize {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            index: usize,
            start: f64,
            duration: f64,
        }

        let Fields {
            index,
            start,
            duration,
        } = named(deserializer)?;
        Ok(Self {
            index,
            start,
            duration,
        })
    }
}

#[derive(Retained, Clone, Debug)]
pub(super) struct GroupHistory(Inverse);

impl GroupHistory {
    pub(super) fn remove_appended(first_index: usize, keys: &[NodeId]) -> Self {
        let targets = keys
            .iter()
            .enumerate()
            .map(|(offset, &key)| (first_index + offset, key))
            .collect();
        Self(Inverse::Remove(targets))
    }
}

#[derive(Retained, Clone, Debug)]
enum Inverse {
    Positions(Vec<(usize, NotePosition)>),
    Spans(Vec<(usize, NoteSpan)>),
    Remove(Vec<(usize, NodeId)>),
    Restore(Vec<DetachedNote>),
}

#[derive(Retained, Clone, Debug)]
struct DetachedNote {
    index: usize,
    key: NodeId,
    event: Event,
}

pub(super) fn swap(
    piano: &mut Piano,
    keys: &mut Vec<NodeId>,
    action: &mut PianoRollAction,
) -> Result<Option<ChangeKind>, EditError> {
    let mut inverse = match &mut action.0 {
        Action::Edit(PianoRollEdit::MoveNotes { notes }) => {
            let positions = prepare_moves(piano, notes)?;
            if positions.is_empty() {
                return Ok(None);
            }
            Inverse::Positions(positions)
        }
        Action::Edit(PianoRollEdit::ResizeNotes { notes }) => {
            let spans = prepare_resizes(piano, notes)?;
            if spans.is_empty() {
                return Ok(None);
            }
            Inverse::Spans(spans)
        }
        Action::Edit(PianoRollEdit::RemoveNotes { indices }) => {
            validate_indices(keys.len(), indices.iter().copied())?;
            let mut targets: Vec<_> = indices.iter().map(|&index| (index, keys[index])).collect();
            targets.sort_unstable_by_key(|&(index, _)| index);
            Inverse::Remove(targets)
        }
        Action::RestoreGroup(GroupHistory(inverse)) => {
            swap_inverse(piano, keys, inverse)?;
            return Ok(Some(ChangeKind::PianoRoll));
        }
        _ => unreachable!("piano roll group operation"),
    };
    swap_inverse(piano, keys, &mut inverse)?;
    action.0 = Action::RestoreGroup(GroupHistory(inverse));
    Ok(Some(ChangeKind::PianoRoll))
}

pub(super) fn validate_indices(
    len: usize,
    indices: impl ExactSizeIterator<Item = usize>,
) -> Result<(), EditError> {
    if indices.len() == 0 {
        return Err(EditError::EmptyPianoNoteSelection);
    }
    let mut seen = HashSet::with_capacity(len.min(indices.len()));
    for index in indices {
        if index >= len {
            return Err(EditError::PianoNoteIndex);
        }
        if !seen.insert(index) {
            return Err(EditError::DuplicatePianoNoteIndex);
        }
    }
    Ok(())
}

fn prepare_moves(
    piano: &Piano,
    notes: &[PianoNoteMove],
) -> Result<Vec<(usize, NotePosition)>, EditError> {
    validate_indices(piano.events.len(), notes.iter().map(|note| note.index))?;
    let mut positions = Vec::with_capacity(notes.len());
    for note in notes {
        let current = &piano.events[note.index];
        let position = NotePosition {
            start: note.start,
            octave: note.octave,
            degree: note.scale_degree,
        };
        if position != NotePosition::from(current) {
            validate_move(piano, current, position)?;
            positions.push((note.index, position));
        }
    }
    Ok(positions)
}

fn prepare_resizes(
    piano: &Piano,
    notes: &[PianoNoteResize],
) -> Result<Vec<(usize, NoteSpan)>, EditError> {
    validate_indices(piano.events.len(), notes.iter().map(|note| note.index))?;
    let mut spans = Vec::with_capacity(notes.len());
    for note in notes {
        let span = NoteSpan {
            start: note.start,
            duration: note.duration,
        };
        if span != NoteSpan::from(&piano.events[note.index]) {
            validate_resize(span)?;
            spans.push((note.index, span));
        }
    }
    Ok(spans)
}

fn swap_inverse(
    piano: &mut Piano,
    keys: &mut Vec<NodeId>,
    inverse: &mut Inverse,
) -> Result<(), EditError> {
    // The document's linear history guarantees the same state and order for
    // a replay. History swaps exact values, including historical note data.
    match inverse {
        Inverse::Positions(positions) => {
            for (index, position) in positions {
                let event = &mut piano.events[*index];
                mem::swap(&mut event.start, &mut position.start);
                mem::swap(&mut event.octave, &mut position.octave);
                mem::swap(&mut event.degree, &mut position.degree);
            }
        }
        Inverse::Spans(spans) => {
            for (index, span) in spans {
                let event = &mut piano.events[*index];
                mem::swap(&mut event.start, &mut span.start);
                mem::swap(&mut event.duration, &mut span.duration);
            }
        }
        Inverse::Remove(targets) => {
            if targets
                .iter()
                .any(|&(index, key)| keys.get(index) != Some(&key))
            {
                return Err(EditError::HistoryStateMismatch);
            }
            *inverse = Inverse::Restore(detach(&mut piano.events, keys, targets));
        }
        Inverse::Restore(notes) => {
            *inverse = Inverse::Remove(restore(&mut piano.events, keys, mem::take(notes)));
        }
    }
    Ok(())
}

fn detach(
    events: &mut Vec<Event>,
    keys: &mut Vec<NodeId>,
    targets: &[(usize, NodeId)],
) -> Vec<DetachedNote> {
    // Split the ordered list in one pass so deleting a large group does not
    // repeatedly shift the surviving notes and keys.
    let remaining = events.len() - targets.len();
    let removed = mem::replace(events, Vec::with_capacity(remaining));
    let removed_keys = mem::replace(keys, Vec::with_capacity(remaining));
    let mut next = targets.iter().peekable();
    let mut detached = Vec::with_capacity(targets.len());
    for (index, (event, key)) in removed.into_iter().zip(removed_keys).enumerate() {
        if next.next_if(|target| target.0 == index).is_some() {
            detached.push(DetachedNote { index, key, event });
        } else {
            events.push(event);
            keys.push(key);
        }
    }
    detached
}

fn restore(
    events: &mut Vec<Event>,
    keys: &mut Vec<NodeId>,
    detached: Vec<DetachedNote>,
) -> Vec<(usize, NodeId)> {
    let mut targets = Vec::with_capacity(detached.len());
    let len = events.len() + detached.len();
    let mut survivors = mem::replace(events, Vec::with_capacity(len))
        .into_iter()
        .zip(mem::replace(keys, Vec::with_capacity(len)));
    let mut detached = detached.into_iter().peekable();
    for index in 0..len {
        let (event, key) = if let Some(note) = detached.next_if(|note| note.index == index) {
            targets.push((index, note.key));
            (note.event, note.key)
        } else {
            survivors.next().expect("validated note history order")
        };
        events.push(event);
        keys.push(key);
    }
    targets
}
