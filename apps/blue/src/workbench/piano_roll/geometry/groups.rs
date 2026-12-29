//! Geometry shared by selection, live preview and the final drag position.
use super::*;

impl Space {
    pub(in super::super) fn notes_in_rect(
        self,
        notes: &[PianoNoteProjection],
        from: Point<Pixels>,
        to: Point<Pixels>,
    ) -> Vec<usize> {
        let grid = self.visible_grid();
        let left = from.x.min(to.x).max(grid.left());
        let right = from.x.max(to.x).min(grid.right());
        let top = from.y.min(to.y).max(grid.top());
        let bottom = from.y.max(to.y).min(grid.bottom());
        if left > right
            || top > bottom
            || grid.left() >= grid.right()
            || grid.top() >= grid.bottom()
        {
            return Vec::new();
        }
        // Electron includes touching edges and uses the full authored span, without
        // the paint inset or the four-pixel minimum used by single-note hit testing.
        notes
            .iter()
            .enumerate()
            .filter_map(|(index, note)| {
                let row = self.domain.row(note)?;
                (self.row_boundary(row) <= bottom
                    && self.row_boundary(row + 1) >= top
                    && self.absolute_x(self.x(note.start)) <= right
                    && self.absolute_x(self.x(note.start + note.duration)) >= left)
                    .then_some(index)
            })
            .collect()
    }

    pub(in super::super) fn move_group(
        self,
        notes: &[PianoNoteProjection],
        indices: &[usize],
        delta_beats: f64,
        mut delta_pitch: i64,
    ) -> Option<Vec<PianoNoteProjection>> {
        if indices.is_empty() || !delta_beats.is_finite() {
            return None;
        }
        // Intersect the allowed displacement ranges before moving any note.
        // Horizontal moves also work with imported pitches outside the grid.
        if delta_pitch != 0 {
            for &index in indices {
                let pitch = pitch_index(notes.get(index)?, self.domain.degrees)?;
                // Imported notes may already lie outside the grid. Permit a
                // drag back into range but never force motion the other way.
                let lower = pitch.saturating_neg().min(0);
                let upper = (self.domain.rows - 1).saturating_sub(pitch).max(0);
                delta_pitch = delta_pitch.clamp(lower, upper);
            }
        }
        indices
            .iter()
            .map(|&index| {
                let note = notes.get(index)?;
                let start = note.start + delta_beats;
                if delta_pitch != 0 {
                    let next = pitch_index(note, self.domain.degrees)?.checked_add(delta_pitch)?;
                    if !(0..self.domain.rows).contains(&next) {
                        return None;
                    }
                }
                let (octave, scale_degree) = self.displaced_pitch(note, delta_pitch);
                (start.is_finite() && (start + note.duration).is_finite()).then_some(
                    PianoNoteProjection {
                        start,
                        octave,
                        scale_degree,
                        ..note.clone()
                    },
                )
            })
            .collect()
    }

    pub(in super::super) fn resize_group(
        self,
        notes: &[PianoNoteProjection],
        indices: &[usize],
        grabbed: usize,
        edge: ResizeEdge,
        press_x: Pixels,
        pointer_x: Pixels,
    ) -> Option<Vec<PianoNoteProjection>> {
        let anchor = notes.get(grabbed)?;
        if !indices.contains(&grabbed) {
            return None;
        }
        let mut earliest = f64::INFINITY;
        let mut shortest = f64::INFINITY;
        let mut result = Vec::with_capacity(indices.len());
        for &index in indices {
            let note = notes.get(index)?;
            earliest = earliest.min(note.start);
            shortest = shortest.min(note.duration);
            result.push(note.clone());
        }
        let minimum = 5. / self.domain.beat_width;
        if pointer_x == press_x || (edge == ResizeEdge::Left && earliest + shortest < minimum) {
            return Some(result);
        }
        let beat = match edge {
            ResizeEdge::Left => anchor.start,
            ResizeEdge::Right => anchor.start + anchor.duration,
        };
        let raw = self.edge_displacement(edge, beat, press_x, pointer_x);
        if !raw.is_finite() || !beat.is_finite() {
            return None;
        }
        if raw == 0. {
            return Some(result);
        }

        // Snap the grabbed edge once. Preserve Electron's operation order for
        // floating point ties, then reapply the shared limits after rounding.
        let delta = match edge {
            ResizeEdge::Right => {
                let lower = -shortest + minimum;
                let delta = raw.max(lower);
                self.domain
                    .snap
                    .map_or(delta, |step| {
                        let snapped = round_snap(beat + delta, step) - beat;
                        if snapped < delta {
                            snapped + step
                        } else {
                            snapped
                        }
                    })
                    .max(lower)
            }
            ResizeEdge::Left => {
                // When earliest + shortest == minimum, subtraction can round
                // below the only feasible displacement, -earliest.
                let upper = (shortest - minimum).max(-earliest);
                let delta = raw.clamp(-earliest, upper);
                self.domain
                    .snap
                    .map_or(delta, |step| {
                        let snapped = round_snap(beat + delta, step) - beat;
                        if snapped > upper {
                            snapped - step
                        } else {
                            snapped
                        }
                    })
                    .clamp(-earliest, upper)
            }
        };
        for note in &mut result {
            let end = note.start + note.duration;
            if !end.is_finite() {
                return None;
            }
            match edge {
                ResizeEdge::Right => note.duration = (note.duration + delta).max(minimum),
                ResizeEdge::Left => {
                    let start = (note.start + delta).max(0.);
                    if start == note.start && note.duration >= minimum {
                        continue;
                    }
                    note.start = start;
                    note.duration = (end - start).max(minimum);
                }
            }
            let next_end = note.start + note.duration;
            if !next_end.is_finite() || next_end <= note.start {
                return None;
            }
        }
        Some(result)
    }
}
