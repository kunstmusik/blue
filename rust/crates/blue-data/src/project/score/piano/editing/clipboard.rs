//! Detached authored note phrases and validation of their destination payloads.
use super::super::note_template_override;
use super::{
    EditError, Event, NoteSpan, Piano, PianoRollEdit, PianoRollOwner, PianoRollProjection,
    ProjectDocument, groups::validate_indices, named, validate_grid_pitch, validate_pitch,
};
use crate::project::xml::{MAX_NODES, valid_text};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashMap;

/// One absolute authored note in a paste operation. Fields are in definition order.
#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PianoNotePaste {
    pub start: f64,
    pub duration: f64,
    pub octave: i64,
    pub scale_degree: i64,
    pub field_values: Vec<f64>,
    pub note_template: Option<String>,
}

impl<'de> Deserialize<'de> for PianoNotePaste {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Fields {
            start: f64,
            duration: f64,
            octave: i64,
            scale_degree: i64,
            field_values: Vec<f64>,
            // Null is explicit in the wire record, so a missing key is an error.
            #[serde(deserialize_with = "Deserialize::deserialize")]
            note_template: Option<String>,
        }

        let Fields {
            start,
            duration,
            octave,
            scale_degree,
            field_values,
            note_template,
        } = named(deserializer)?;
        Ok(Self {
            start,
            duration,
            octave,
            scale_degree,
            field_values,
            note_template,
        })
    }
}

/// A detached phrase in selection order. It contains no runtime note identities.
#[derive(Clone, Debug)]
pub struct PianoNoteClipboard {
    source_owner: PianoRollOwner,
    source_roll: String,
    source_fields: Vec<String>,
    source_degrees: i64,
    earliest_start: f64,
    notes: Vec<PianoNotePaste>,
}

impl ProjectDocument {
    /// Copy chosen notes without changing their project or revision.
    pub fn copy_piano_notes(
        &self,
        target: &str,
        indices: &[usize],
    ) -> Result<PianoNoteClipboard, EditError> {
        let (_, _, piano) = self.placed_piano_roll(target)?;
        Self::copy_authored_notes(piano, PianoRollOwner::Placement, target, indices)
    }

    pub fn copy_pattern_source_piano_notes(
        &self,
        row: &str,
        target: &str,
        indices: &[usize],
    ) -> Result<PianoNoteClipboard, EditError> {
        let (_, _, piano) = self.resolve_piano_roll(Some(row), target)?;
        Self::copy_authored_notes(piano, PianoRollOwner::PatternSource, target, indices)
    }

    pub fn copy_blue_live_piano_notes(
        &self,
        slot: &crate::project::BlueLiveSlot,
        target: &str,
        indices: &[usize],
    ) -> Result<PianoNoteClipboard, EditError> {
        let (object, _) = self.blue_live_roll_source(slot, target)?;
        Self::copy_authored_notes(
            object.direct_roll()?,
            PianoRollOwner::BlueLive,
            target,
            indices,
        )
    }

    pub fn copy_clips_piano_notes(
        &self,
        slot: &crate::project::ClipsSlot,
        target: &str,
        indices: &[usize],
    ) -> Result<PianoNoteClipboard, EditError> {
        let (object, _) = self.clips_roll_source(slot, target)?;
        Self::copy_authored_notes(
            object.direct_roll()?,
            PianoRollOwner::Clips,
            target,
            indices,
        )
    }

    pub(super) fn copy_authored_notes(
        piano: &Piano,
        owner: PianoRollOwner,
        target: &str,
        indices: &[usize],
    ) -> Result<PianoNoteClipboard, EditError> {
        validate_indices(piano.events.len(), indices.iter().copied())?;
        let notes: Vec<_> = indices
            .iter()
            .map(|&index| {
                let event = &piano.events[index];
                PianoNotePaste {
                    start: event.start,
                    duration: event.duration,
                    octave: event.octave,
                    scale_degree: event.degree,
                    field_values: event.field_values_in_definition_order(),
                    note_template: event.template.clone(),
                }
            })
            .collect();
        let earliest_start = notes
            .iter()
            .map(|note| note.start)
            .reduce(f64::min)
            .expect("validated nonempty selection");
        Ok(PianoNoteClipboard {
            source_owner: owner,
            source_roll: target.to_owned(),
            source_fields: piano.defs.iter().map(|d| d.field_name.clone()).collect(),
            source_degrees: piano.degree_count() as i64,
            earliest_start,
            notes,
        })
    }
}

impl PianoNoteClipboard {
    // Pasting across rolls uses the destination's positional contract. Within
    // the same roll preserve a copied column through an unambiguous reorder.
    // Reject missing names rather than silently transferring a deleted field.
    fn source_order(&self, roll: &PianoRollProjection) -> Result<Option<Vec<usize>>, EditError> {
        if self.source_owner != roll.owner
            || self.source_roll != roll.id
            || self.source_fields.is_empty()
        {
            return Ok(None);
        }
        let columns = roll
            .field_definitions
            .get(..self.source_fields.len())
            .ok_or(EditError::PianoClipboardFieldChanged)?;
        if columns
            .iter()
            .map(|field| &field.field_name)
            .eq(&self.source_fields)
        {
            return Ok(None);
        }
        let by_name: HashMap<_, _> = self
            .source_fields
            .iter()
            .enumerate()
            .map(|(index, name)| (name, index))
            .collect();
        columns
            .iter()
            .map(|field| {
                by_name
                    .get(&field.field_name)
                    .copied()
                    .ok_or(EditError::PianoClipboardFieldChanged)
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    }

    /// Anchor time at the earliest source note and pitch at the first selected note.
    pub fn paste_at(
        &self,
        roll: &PianoRollProjection,
        start: f64,
        octave: i64,
        scale_degree: i64,
    ) -> Result<PianoRollEdit, EditError> {
        validate_paste_span(NoteSpan {
            start,
            duration: 0.,
        })?;
        let degrees = if roll.midi {
            12
        } else {
            i64::try_from(roll.degrees).map_err(|_| EditError::InvalidPianoNotePitch)?
        };
        validate_grid_pitch(degrees, roll.midi, octave, scale_degree)?;
        let anchor = pitch_index(degrees, octave, scale_degree)?;
        let order = self.source_order(roll)?;
        let first = &self.notes[0];
        let source_anchor = pitch_index(self.source_degrees, first.octave, first.scale_degree)?;
        let mut source_starts = HashMap::with_capacity(self.notes.len());
        let notes = self
            .notes
            .iter()
            .map(|source| {
                let pitch = pitch_index(self.source_degrees, source.octave, source.scale_degree)?
                    .checked_sub(source_anchor)
                    .and_then(|interval| anchor.checked_add(interval))
                    .ok_or(EditError::InvalidPianoNotePitch)?;
                let octave = pitch.div_euclid(degrees);
                let scale_degree = pitch.rem_euclid(degrees);
                validate_grid_pitch(degrees, roll.midi, octave, scale_degree)?;

                let offset = source.start - self.earliest_start;
                let relocated = start + offset;
                validate_paste_span(NoteSpan {
                    start: relocated,
                    duration: source.duration,
                })?;
                // Distinct source positions can round to the same destination
                // beat even when both advance past the anchor.
                if source_starts
                    .insert(relocated.to_bits(), source.start)
                    .is_some_and(|previous| previous != source.start)
                {
                    return Err(EditError::CollapsedPianoNoteInterval);
                }
                Ok(PianoNotePaste {
                    start: relocated,
                    octave,
                    scale_degree,
                    duration: source.duration,
                    note_template: source.note_template.clone(),
                    field_values: match &order {
                        None => source.field_values.clone(),
                        Some(order) => order.iter().map(|&i| source.field_values[i]).collect(),
                    },
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(PianoRollEdit::PasteNotes { notes })
    }
}

fn pitch_index(degrees: i64, octave: i64, scale_degree: i64) -> Result<i64, EditError> {
    octave
        .checked_mul(degrees)
        .and_then(|index| index.checked_add(scale_degree))
        .ok_or(EditError::InvalidPianoNotePitch)
}

fn validate_paste_span(span: NoteSpan) -> Result<(), EditError> {
    let end = span.start + span.duration;
    if !span.start.is_finite() || !span.duration.is_finite() || !end.is_finite() {
        return Err(EditError::InvalidPianoNoteTime);
    }
    if span.start < 0. {
        return Err(EditError::InvalidPianoNoteStart);
    }
    // Zero-length notes are legal in historical XML. Positive spans must
    // still advance on the destination's floating-point beat axis.
    if span.duration < 0. || (span.duration > 0. && end <= span.start) {
        return Err(EditError::InvalidPianoNoteDuration);
    }
    Ok(())
}

pub(super) fn prepare_paste(
    piano: &Piano,
    notes: &[PianoNotePaste],
) -> Result<Vec<Event>, EditError> {
    if notes.is_empty() {
        return Err(EditError::EmptyPianoNoteSelection);
    }
    // Every canonical note writes a container, four numeric element/text
    // pairs and one field element per definition, including defaulted fields.
    // Count a lower bound for this roll without serializing the whole project.
    let fields = piano.defs.len();
    let minimum_nodes = fields.checked_add(9).and_then(|nodes_per_note| {
        let total_notes = piano.events.len().checked_add(notes.len())?;
        total_notes.checked_mul(nodes_per_note)?.checked_add(fields)
    });
    if minimum_nodes.is_none_or(|count| count >= MAX_NODES as usize) {
        return Err(EditError::PianoNotePasteXmlLimit);
    }
    notes.iter().map(|note| prepare_note(piano, note)).collect()
}

fn prepare_note(piano: &Piano, note: &PianoNotePaste) -> Result<Event, EditError> {
    validate_paste_span(NoteSpan {
        start: note.start,
        duration: note.duration,
    })?;
    validate_pitch(piano, note.octave, note.scale_degree)?;
    if note.field_values.len() > piano.defs.len() {
        return Err(EditError::PianoNoteFieldCount);
    }
    if note
        .note_template
        .as_deref()
        .is_some_and(|text| !valid_text(text))
    {
        return Err(EditError::InvalidPianoNoteTemplate);
    }
    let values = piano
        .defs
        .iter()
        .enumerate()
        .map(|(index, field)| {
            let value = match note.field_values.get(index) {
                Some(&value) if (field.min_value..=field.max_value).contains(&value) => field
                    .convert(value)
                    .ok_or(EditError::InvalidPianoNoteFieldValue)?,
                Some(_) => return Err(EditError::InvalidPianoNoteFieldValue),
                None => field
                    .convert(field.default_value)
                    .ok_or(EditError::InvalidPianoNoteFieldDefault)?,
            };
            Ok((index, value))
        })
        .collect::<Result<_, _>>()?;
    Ok(Event {
        start: note.start,
        duration: note.duration,
        octave: note.octave,
        degree: note.scale_degree,
        template: note
            .note_template
            .as_deref()
            .and_then(|text| note_template_override(text, &piano.template))
            .map(str::to_owned),
        values,
    })
}
