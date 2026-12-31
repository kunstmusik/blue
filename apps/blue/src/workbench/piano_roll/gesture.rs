//! Captured roll gestures and their disposable feedback.
use super::{
    EditGeometry, NoteSelection, PianoRollBinding, drawing::Overlay, field_lane::FieldDrag,
    geometry::ResizeEdge,
};
use blue_data::project::{
    PianoFieldValue, PianoNoteMove, PianoNoteProjection, PianoNoteResize, PianoRollEdit,
};
use gpui_kit::{Bounds, Pixels, Point, Subscription, point, size};
use std::rc::Rc;

pub(super) enum GestureMode {
    Move { anchor_beat: f64, anchor_pitch: i64 },
    Resize { index: usize, edge: ResizeEdge },
    Create(PianoNoteProjection),
    Field(FieldDrag),
    Marquee,
}

impl GestureMode {
    pub(super) fn is_marquee(&self) -> bool {
        matches!(self, Self::Marquee)
    }
}

#[derive(PartialEq)]
pub(super) enum Preview {
    Group(Vec<PianoNoteProjection>),
    Create(PianoNoteProjection),
    Field(Vec<PianoFieldValue>),
    Marquee(Bounds<Pixels>),
}

pub(super) struct Gesture {
    pub(super) binding: Rc<PianoRollBinding>,
    pub(super) selection: Rc<NoteSelection>,
    pub(super) indices: Vec<usize>,
    pub(super) mode: GestureMode,
    pub(super) geometry: EditGeometry,
    pub(super) pressed: Point<Pixels>,
    pub(super) dragged: bool,
    pub(super) preview: Option<Preview>,
    pub(super) guards: [Subscription; 3],
}

impl Gesture {
    pub(super) fn overlay(&self) -> Option<Overlay<'_>> {
        Some(match self.preview.as_ref()? {
            Preview::Group(notes) => Overlay::Group(&self.indices, notes),
            Preview::Create(note) => Overlay::Create(note),
            Preview::Marquee(bounds) => Overlay::Marquee(*bounds),
            Preview::Field(_) => return None,
        })
    }

    #[cfg(test)]
    pub(super) fn preview_note(&self, index: usize, count: usize) -> Option<&PianoNoteProjection> {
        match self.preview.as_ref()? {
            Preview::Group(notes) => notes.get(self.indices.binary_search(&index).ok()?),
            Preview::Create(note) if index == count => Some(note),
            _ => None,
        }
    }

    pub(super) fn accepts_cursor(&self, position: Point<Pixels>) -> bool {
        matches!(self.mode, GestureMode::Field(_)) || self.geometry.space.contains_grid(position)
    }

    pub(super) fn candidate(&self, position: Point<Pixels>) -> Option<Preview> {
        let space = self.geometry.space;
        let notes = &self.binding.roll.notes;
        Some(match &self.mode {
            GestureMode::Move {
                anchor_beat,
                anchor_pitch,
            } => {
                let (delta_beats, delta_pitch) = if position == self.pressed {
                    (0., 0)
                } else {
                    (
                        space.drag_beat(position.x) - anchor_beat,
                        space.pitch_at(position.y) - anchor_pitch,
                    )
                };
                Preview::Group(space.move_group(notes, &self.indices, delta_beats, delta_pitch)?)
            }
            GestureMode::Resize { index, edge } => Preview::Group(space.resize_group(
                notes,
                &self.indices,
                *index,
                *edge,
                self.pressed.x,
                position.x,
            )?),
            GestureMode::Create(note) => {
                // A release can report a different coordinate without a drag event.
                let duration = if self.dragged {
                    space.creation_duration(note, self.pressed.x, position.x)?
                } else {
                    note.duration
                };
                Preview::Create(PianoNoteProjection {
                    duration,
                    ..note.clone()
                })
            }
            GestureMode::Field(field) => Preview::Field(field.candidate(self, position.y)),
            GestureMode::Marquee => {
                let press = self.pressed;
                let left = press.x.min(position.x);
                let top = press.y.min(position.y);
                Preview::Marquee(Bounds::new(
                    point(left, top),
                    size(
                        press.x.max(position.x) - left,
                        press.y.max(position.y) - top,
                    ),
                ))
            }
        })
    }

    pub(super) fn edit(&self, preview: &Preview) -> Option<PianoRollEdit> {
        let notes = match preview {
            Preview::Create(note) => {
                return Some(PianoRollEdit::AddNote {
                    start: note.start,
                    duration: note.duration,
                    octave: note.octave,
                    scale_degree: note.scale_degree,
                });
            }
            Preview::Field(values) => {
                let GestureMode::Field(drag) = &self.mode else {
                    return None;
                };
                return drag.operation(&self.binding.roll, values);
            }
            Preview::Group(notes) => notes,
            Preview::Marquee(_) => return None,
        };
        let entries = self.indices.iter().copied().zip(notes);
        if !entries
            .clone()
            .any(|(index, note)| self.binding.roll.notes[index] != *note)
        {
            return None;
        }
        Some(
            match (&self.mode, self.indices.as_slice(), notes.as_slice()) {
                (GestureMode::Move { .. }, &[index], [note]) => PianoRollEdit::MoveNote {
                    index,
                    start: note.start,
                    octave: note.octave,
                    scale_degree: note.scale_degree,
                },
                (GestureMode::Resize { .. }, &[index], [note]) => PianoRollEdit::ResizeNote {
                    index,
                    start: note.start,
                    duration: note.duration,
                },
                (GestureMode::Move { .. }, _, _) => PianoRollEdit::MoveNotes {
                    notes: entries
                        .map(|(index, note)| PianoNoteMove {
                            index,
                            start: note.start,
                            octave: note.octave,
                            scale_degree: note.scale_degree,
                        })
                        .collect(),
                },
                (GestureMode::Resize { .. }, _, _) => PianoRollEdit::ResizeNotes {
                    notes: entries
                        .map(|(index, note)| PianoNoteResize {
                            index,
                            start: note.start,
                            duration: note.duration,
                        })
                        .collect(),
                },
                _ => return None,
            },
        )
    }
}
