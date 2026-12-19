//! One roll coordinate system for note bounds, pitch labels and pointer gestures.
use blue_data::project::{PianoNoteProjection, PianoRollProjection};
use gpui_kit::*;
use std::{cell::Cell, ops::Range, rc::Rc};

use crate::{style::scale, zoom::preferences::Level};

pub(super) const PITCH_WIDTH: f32 = 72.;
pub(super) const SCROLLBAR_WIDTH: f32 = 10.;
const MIDI_ROWS: i64 = 128;
const OCTAVES: i64 = 16;
const MIDDLE_OCTAVE: i64 = 8;
const SCROLLBAR_EXTENT: f64 = 16_777_216.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NotePart {
    Left,
    Body,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ResizeEdge {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NoteHit {
    pub(super) index: usize,
    pub(super) part: NotePart,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Scroll {
    pub(super) beat: f64,
    pub(super) row: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Domain {
    pub(super) degrees: i64,
    pub(super) rows: i64,
    pub(super) midi: bool,
    pub(super) beat_width: f64,
    pub(super) row_height: f64,
    pub(super) duration: f64,
    pub(super) snap: Option<f64>,
    end: f64,
    lowest_pitch: i64,
}

impl Domain {
    pub(super) fn new(roll: &PianoRollProjection) -> Self {
        let degrees = if roll.midi {
            12
        } else {
            i64::try_from(roll.degrees.max(1)).unwrap_or(i64::MAX / OCTAVES)
        };
        let rows = if roll.midi {
            MIDI_ROWS
        } else {
            degrees.saturating_mul(OCTAVES)
        };
        let beat_width = roll.pixel_second.max(1) as f64;
        let row_height = roll.note_height.max(1) as f64;
        let max_end = roll
            .notes
            .iter()
            .map(|note| note.start + note.duration)
            .fold(roll.duration_beats.max(0.), f64::max)
            .min(f64::MAX / 2.);
        let lowest_pitch = roll
            .notes
            .iter()
            .filter_map(|note| pitch_index(note, degrees))
            .min()
            .unwrap_or(MIDDLE_OCTAVE.saturating_mul(degrees));
        Self {
            degrees,
            rows,
            midi: roll.midi,
            beat_width,
            row_height,
            duration: roll.duration_beats,
            snap: roll
                .snap_beats
                .filter(|step| step.is_finite() && *step > 0.),
            end: (max_end + 200. / beat_width).max(800. / beat_width),
            lowest_pitch,
        }
    }

    pub(super) fn row(self, note: &PianoNoteProjection) -> Option<i64> {
        let pitch = pitch_index(note, self.degrees)?;
        (0..self.rows)
            .contains(&pitch)
            .then(|| self.rows - 1 - pitch)
    }

    pub(super) fn pitch_at_row(self, row: i64) -> i64 {
        self.rows - 1 - row.clamp(0, self.rows - 1)
    }

    pub(super) fn label(self, row: i64) -> Option<String> {
        let pitch = self.pitch_at_row(row);
        let degree = pitch % self.degrees;
        let octave = pitch / self.degrees;
        if degree != 0 && self.row_height < 10. {
            return None;
        }
        Some(if self.midi {
            const NAMES: [&str; 12] = [
                "C", "C#/Db", "D", "D#/Eb", "E", "F", "F#/Gb", "G", "G#/Ab", "A", "A#/Bb", "B",
            ];
            if degree == 0 {
                format!("C{octave}")
            } else {
                NAMES[degree as usize].into()
            }
        } else if degree == 0 {
            format!("{octave}.00")
        } else {
            format!("{degree:02}")
        })
    }
}

fn pitch_index(note: &PianoNoteProjection, degrees: i64) -> Option<i64> {
    note.octave
        .checked_mul(degrees)?
        .checked_add(note.scale_degree)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Space {
    pub(super) bounds: Bounds<Pixels>,
    pub(super) visible: Bounds<Pixels>,
    grid: Bounds<Pixels>,
    pub(super) rem: Pixels,
    pub(super) scroll: Scroll,
    pub(super) domain: Domain,
    pub(super) beat_px: f64,
    pub(super) row_px: f64,
    zoom_percent: f64,
}

impl Space {
    pub(super) fn new(
        bounds: Bounds<Pixels>,
        visible: Bounds<Pixels>,
        rem: Pixels,
        domain: Domain,
        scroll: Scroll,
        center: bool,
    ) -> Self {
        let factor = scale(rem);
        let percent = f64::from(factor) * 100.;
        // Recover the integer app zoom before it can move an exact snap or hit boundary.
        // Keep the measured scale when the theme uses a different baseline rem.
        let zoom_percent = Level::new(percent.round() as u16)
            .filter(|level| level.factor() == factor)
            .map_or(percent, |level| f64::from(level.percent()));
        let beat_px = scaled_length(domain.beat_width, zoom_percent);
        let row_px = scaled_length(domain.row_height, zoom_percent);
        let track = px(scaled_length(f64::from(SCROLLBAR_WIDTH), zoom_percent) as f32);
        let mut usable = bounds.size;
        let content_width = domain.end * beat_px;
        let content_height = domain.rows as f64 * row_px;
        let initially_horizontal = content_width > pixels(usable.width);
        let height_beside_track = if initially_horizontal {
            (usable.height - track).max(px(0.))
        } else {
            usable.height
        };
        if content_height > pixels(height_beside_track) {
            usable.width = (usable.width - track).max(px(0.));
        }
        if content_width > pixels(usable.width) {
            usable.height = (usable.height - track).max(px(0.));
        }
        let mut space = Self {
            bounds,
            visible,
            grid: Bounds::new(bounds.origin, usable),
            rem,
            scroll,
            domain,
            beat_px,
            row_px,
            zoom_percent,
        };
        if center {
            let span = space.row_span();
            let center_pitch = domain.lowest_pitch as f64 + (span / 4.).floor();
            space.scroll.row = domain.rows as f64 - center_pitch - span / 2.;
        }
        space.scroll = space.clamped_scroll(space.scroll);
        space
    }

    fn scaled(self, length: f64) -> f64 {
        scaled_length(length, self.zoom_percent)
    }

    fn beat_span(self) -> f64 {
        pixels(self.grid.size.width) / self.beat_px
    }

    fn row_span(self) -> f64 {
        pixels(self.grid.size.height) / self.row_px
    }

    fn max_scroll(self) -> Scroll {
        Scroll {
            beat: (self.domain.end - self.beat_span()).max(0.),
            row: (self.domain.rows as f64 - self.row_span()).max(0.),
        }
    }

    pub(super) fn clamped_scroll(self, scroll: Scroll) -> Scroll {
        let limit = self.max_scroll();
        Scroll {
            beat: scroll.beat.clamp(0., limit.beat),
            row: scroll.row.clamp(0., limit.row),
        }
    }

    pub(super) fn beat_at(self, x: Pixels) -> f64 {
        self.scroll.beat + pixels(x - self.bounds.left()) / self.beat_px
    }

    pub(super) fn pitch_at(self, y: Pixels) -> i64 {
        let estimate =
            (self.scroll.row + pixels(y - self.bounds.top()) / self.row_px).floor() as i64;
        let row = estimate.clamp(0, self.domain.rows - 1);
        // Use the same projected half-open intervals as note hit testing.
        let row = if y < self.row_boundary(row) {
            row - 1
        } else if y >= self.row_boundary(row + 1) {
            row + 1
        } else {
            row
        };
        self.domain.pitch_at_row(row)
    }

    pub(super) fn x(self, beat: f64) -> f64 {
        (beat - self.scroll.beat) * self.beat_px
    }

    pub(super) fn y(self, row: i64) -> f64 {
        (row as f64 - self.scroll.row) * self.row_px
    }

    pub(super) fn rows(self) -> Range<i64> {
        let first = self.scroll.row.floor() as i64;
        let end = (self.scroll.row + self.row_span()).ceil() as i64;
        first..end.min(self.domain.rows)
    }

    pub(super) fn ends(self) -> (f64, f64) {
        (pixels(self.grid.size.width), pixels(self.grid.size.height))
    }

    #[cfg(test)]
    pub(super) fn extent_end(self) -> f64 {
        self.domain.end
    }

    pub(super) fn visible_grid(self) -> Bounds<Pixels> {
        let height = pixels(self.grid.size.height)
            .min(self.y(self.domain.rows))
            .max(0.);
        Bounds::new(
            self.grid.origin,
            size(self.grid.size.width, px(height as f32)),
        )
        .intersect(&self.visible)
    }

    pub(super) fn contains_grid(self, position: Point<Pixels>) -> bool {
        let grid = self.visible_grid();
        grid.contains(&position) && position.x < grid.right() && position.y < grid.bottom()
    }

    pub(super) fn viewport_changed(self, previous: Self) -> bool {
        self.rem != previous.rem
            || self.grid.size != previous.grid.size
            || self.visible.size != previous.visible.size
    }

    pub(super) fn reveal_note(mut self, note: &PianoNoteProjection) -> Self {
        let Some(row) = self.domain.row(note) else {
            return self;
        };
        let row = row as f64;
        let clip = self.grid.intersect(&self.visible);
        let row_offset = pixels(clip.top() - self.bounds.top()) / self.row_px;
        let span = pixels(clip.size.height) / self.row_px;
        self.scroll.row = reveal(self.scroll.row + row_offset, span, row, row + 1.) - row_offset;

        let min_width = self.scaled(4.) / self.beat_px;
        let beat_offset = pixels(clip.left() - self.bounds.left()) / self.beat_px;
        let span = pixels(clip.size.width) / self.beat_px;
        let start = note.start;
        let end = start + note.duration.max(min_width);
        self.scroll.beat = reveal(self.scroll.beat + beat_offset, span, start, end) - beat_offset;
        self.scroll = self.clamped_scroll(self.scroll);
        self
    }

    fn note_coords(self, note: &PianoNoteProjection) -> Option<(f64, f64, f64)> {
        let row = self.domain.row(note)?;
        let left = self.x(note.start);
        let right =
            (self.x(note.start + note.duration) - self.scaled(1.)).max(left + self.scaled(4.));
        Some((left, self.y(row), right))
    }

    /// The painted rectangle intersects the viewport before converting to GPUI pixels.
    pub(super) fn visible_note(self, note: &PianoNoteProjection) -> Option<Bounds<Pixels>> {
        let (left, top, right) = self.note_coords(note)?;
        let inset = self.scaled(1.).min(self.row_px / 4.);
        self.clipped_bounds(left, top + inset, right, top + self.row_px - inset)
    }

    #[cfg(test)]
    pub(super) fn note_bounds(self, note: &PianoNoteProjection) -> Option<Bounds<Pixels>> {
        let (left, top, right) = self.note_coords(note)?;
        let inset = self.scaled(1.).min(self.row_px / 4.);
        Some(self.rect(left, top + inset, right, top + self.row_px - inset))
    }

    fn hit_horizontal(self, note: &PianoNoteProjection) -> (f64, f64) {
        let left = self.x(note.start);
        let width = (note.duration * self.beat_px).max(self.scaled(4.));
        (left, width)
    }

    fn absolute_x(self, x: f64) -> Pixels {
        self.bounds.left() + px(x as f32)
    }

    fn row_boundary(self, row: i64) -> Pixels {
        self.bounds.top() + px(self.y(row) as f32)
    }

    #[cfg(test)]
    pub(super) fn note_hit_bounds(self, note: &PianoNoteProjection) -> Option<Bounds<Pixels>> {
        let row = self.domain.row(note)?;
        let (left, width) = self.hit_horizontal(note);
        let origin = point(self.absolute_x(left), self.row_boundary(row));
        Some(Bounds::new(
            origin,
            size(
                self.absolute_x(left + width) - origin.x,
                self.row_boundary(row + 1) - origin.y,
            ),
        ))
    }

    pub(super) fn hit_note_at(
        self,
        point: Point<Pixels>,
        notes: &[PianoNoteProjection],
    ) -> Option<NoteHit> {
        if !self.contains_grid(point) {
            return None;
        }
        notes.iter().enumerate().rev().find_map(|(index, note)| {
            self.hit_note_part(point, note)
                .map(|part| NoteHit { index, part })
        })
    }

    fn hit_note_part(self, point: Point<Pixels>, note: &PianoNoteProjection) -> Option<NotePart> {
        let row = self.domain.row(note)?;
        let (left, width) = self.hit_horizontal(note);
        let right = left + width;
        if !left.is_finite() || !right.is_finite() {
            return None;
        }
        // Use the same rounded pixel coordinates as the grid and pointer events.
        if point.x < self.absolute_x(left)
            || point.x > self.absolute_x(right)
            || point.y < self.row_boundary(row)
            || point.y >= self.row_boundary(row + 1)
        {
            return None;
        }
        let edge = self.scaled(5.).min(width / 3.);
        if point.x < self.absolute_x(left + edge) {
            Some(NotePart::Left)
        } else if point.x > self.absolute_x(right - edge) {
            Some(NotePart::Right)
        } else {
            Some(NotePart::Body)
        }
    }

    pub(super) fn clipped_bounds(
        self,
        left: f64,
        top: f64,
        right: f64,
        bottom: f64,
    ) -> Option<Bounds<Pixels>> {
        let (width, height) = self.ends();
        let left = left.max(0.);
        let top = top.max(0.);
        let right = right.min(width);
        let bottom = bottom.min(height);
        (left < right && top < bottom).then(|| self.rect(left, top, right, bottom))
    }

    fn rect(self, left: f64, top: f64, right: f64, bottom: f64) -> Bounds<Pixels> {
        Bounds::new(
            self.bounds.origin + point(px(left as f32), px(top as f32)),
            size(px((right - left) as f32), px((bottom - top) as f32)),
        )
    }

    pub(super) fn press_beat(self, x: Pixels) -> f64 {
        let beat = self.beat_at(x);
        self.domain.snap.map_or(beat, |step| {
            let index = (beat / step).floor();
            let current = index * step;
            let next = (index + 1.) * step;
            let boundary = self.absolute_x(self.x(current));
            let next_boundary = self.absolute_x(self.x(next));
            // Flooring a beat computed from a rounded pixel can miss its exact grid line.
            if x < boundary {
                (index - 1.) * step
            } else if next_boundary > boundary && x >= next_boundary {
                next
            } else {
                current
            }
        })
    }

    pub(super) fn drag_beat(self, x: Pixels) -> f64 {
        let beat = self.beat_at(x);
        self.domain.snap.map_or(beat, |step| round_snap(beat, step))
    }

    pub(super) fn new_note_at(self, point: Point<Pixels>) -> PianoNoteProjection {
        let pitch = self.pitch_at(point.y);
        PianoNoteProjection {
            start: self.press_beat(point.x).max(0.),
            duration: self.domain.snap.unwrap_or(5. / self.domain.beat_width),
            octave: pitch / self.domain.degrees,
            scale_degree: pitch % self.domain.degrees,
        }
    }

    pub(super) fn creation_duration(
        self,
        note: &PianoNoteProjection,
        press_x: Pixels,
        pointer_x: Pixels,
    ) -> Option<f64> {
        if pointer_x == press_x {
            return Some(note.duration);
        }
        let end = note.start + note.duration;
        let delta = self.edge_displacement(ResizeEdge::Right, end, press_x, pointer_x);
        let raw = note.duration + delta;
        let duration = self
            .domain
            .snap
            .map_or(raw, |step| {
                let snapped = round_snap(end + delta, step) - note.start;
                if snapped < raw {
                    snapped + step
                } else {
                    snapped
                }
            })
            .max(note.duration);
        (duration.is_finite() && (note.start + duration).is_finite()).then_some(duration)
    }

    fn edge_displacement(
        self,
        edge: ResizeEdge,
        anchor: f64,
        press_x: Pixels,
        pointer_x: Pixels,
    ) -> f64 {
        let press = pixels(press_x);
        let pointer = pixels(pointer_x);
        let delta = pointer - press;
        if self.zoom_percent == 100. {
            return delta / self.domain.beat_width;
        }
        // Remove zoom in pixel units first so exact pixel offsets stay exact.
        let raw = (delta * 100. / self.zoom_percent) / self.domain.beat_width;
        if let Some(step) = self.domain.snap {
            let edge_beat = anchor + raw;
            // Right resize advances past the snapped beat and left resize changes at the half step.
            let boundary_beat = match edge {
                ResizeEdge::Right => round_snap(edge_beat, step),
                ResizeEdge::Left => ((edge_beat / step).floor() + 0.5) * step,
            };
            let boundary = boundary_beat - anchor;
            let unzoomed = boundary * self.domain.beat_width;
            let projected = press + self.scaled(unzoomed);
            // An exact unzoomed offset can land between two GPUI pixels at zoom.
            // Recover it only at the pointer coordinate GPUI can represent.
            if unzoomed == f64::from(unzoomed as f32)
                && projected != pointer
                && px(projected as f32) == pointer_x
            {
                return boundary;
            }
        }
        raw
    }

    pub(super) fn resize_note(
        self,
        note: &PianoNoteProjection,
        edge: ResizeEdge,
        press_x: Pixels,
        pointer_x: Pixels,
    ) -> Option<(f64, f64)> {
        let start = note.start;
        let duration = note.duration;
        if pointer_x == press_x {
            return Some((start, duration));
        }
        let end = start + duration;
        let min_duration = 5. / self.domain.beat_width;
        let anchor = match edge {
            ResizeEdge::Right => end,
            ResizeEdge::Left => start,
        };
        let raw = self.edge_displacement(edge, anchor, press_x, pointer_x);
        if raw == 0. {
            return Some((start, duration));
        }
        if !start.is_finite()
            || !duration.is_finite()
            || !end.is_finite()
            || !min_duration.is_finite()
            || !raw.is_finite()
        {
            return None;
        }
        // Keep Electron's arithmetic order so floating-point snap ties match.
        let next = match edge {
            ResizeEdge::Right => {
                let mut adjust = raw.max(-duration + min_duration);
                if let Some(step) = self.domain.snap {
                    let snapped = round_snap(end + adjust, step) - end;
                    adjust = if snapped < adjust {
                        snapped + step
                    } else {
                        snapped
                    };
                }
                (start, min_duration.max(duration + adjust))
            }
            ResizeEdge::Left => {
                if end < min_duration {
                    return Some((start, duration));
                }
                let limit = duration - min_duration;
                let mut adjust = raw.max(-start).min(limit);
                if let Some(step) = self.domain.snap {
                    let snapped = round_snap(start + adjust, step) - start;
                    adjust = if snapped > limit {
                        snapped - step
                    } else {
                        snapped
                    };
                }
                let next_start = (start + adjust).max(0.);
                if next_start == start && duration >= min_duration {
                    return Some((start, duration));
                }
                (next_start, min_duration.max(end - next_start))
            }
        };
        if next == (start, duration) {
            return Some(next);
        }
        if !next.0.is_finite()
            || !next.1.is_finite()
            || next.1 <= 0.
            || !(next.0 + next.1).is_finite()
            || next.0 + next.1 <= next.0
        {
            return None;
        }
        Some(next)
    }

    pub(super) fn displaced_pitch(self, note: &PianoNoteProjection, delta: i64) -> (i64, i64) {
        // A horizontal gesture leaves historical coordinates intact.
        if delta == 0 {
            return (note.octave, note.scale_degree);
        }
        let Some(pitch) = pitch_index(note, self.domain.degrees) else {
            return (note.octave, note.scale_degree);
        };
        let next = pitch.saturating_add(delta).clamp(0, self.domain.rows - 1);
        if next == pitch {
            return (note.octave, note.scale_degree);
        }
        (next / self.domain.degrees, next % self.domain.degrees)
    }
}

fn scaled_length(length: f64, zoom_percent: f64) -> f64 {
    length * zoom_percent / 100.
}

fn round_snap(value: f64, step: f64) -> f64 {
    let steps = value / step;
    let floor = steps.floor();
    // Match Math.round at negative half steps as well.
    let rounded = if steps - floor >= 0.5 {
        floor + 1.
    } else {
        floor
    };
    rounded * step
}

fn reveal(offset: f64, span: f64, start: f64, end: f64) -> f64 {
    if end - start <= span {
        offset.max(end - span).min(start)
    } else if start >= offset + span || end <= offset {
        start
    } else {
        // A note wider than the viewport only needs a visible portion.
        offset
    }
}

pub(super) fn pixels(pixel: Pixels) -> f64 {
    f64::from(pixel / px(1.))
}

/// Kit scrollbars operate in pixels; retain precise offsets in beat/row units.
#[derive(Clone, Default)]
pub(super) struct RollScroll {
    pub(super) offset: Rc<Cell<Scroll>>,
    pub(super) measured: Rc<Cell<Option<Space>>>,
}

impl RollScroll {
    fn mapped_range(space: Space) -> (Scroll, f64, f64) {
        let limit = space.max_scroll();
        (
            limit,
            (limit.beat * space.beat_px).min(SCROLLBAR_EXTENT),
            (limit.row * space.row_px).min(SCROLLBAR_EXTENT),
        )
    }
}

#[cfg(test)]
mod tests;

impl gpui_kit::component::scroll::ScrollbarHandle for RollScroll {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.measured
            .get()
            .map(|space| space.bounds)
            .unwrap_or_default()
    }

    fn offset(&self) -> Point<Pixels> {
        let Some(space) = self.measured.get() else {
            return Point::default();
        };
        let (limit, width, height) = Self::mapped_range(space);
        let scroll = space.clamped_scroll(self.offset.get());
        point(
            px(-(scroll.beat / limit.beat.max(f64::MIN_POSITIVE) * width) as f32),
            px(-(scroll.row / limit.row.max(f64::MIN_POSITIVE) * height) as f32),
        )
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        if let Some(space) = self.measured.get() {
            let (limit, width, height) = Self::mapped_range(space);
            self.offset.set(space.clamped_scroll(Scroll {
                beat: (-pixels(offset.x) / width.max(f64::MIN_POSITIVE)).clamp(0., 1.) * limit.beat,
                row: (-pixels(offset.y) / height.max(f64::MIN_POSITIVE)).clamp(0., 1.) * limit.row,
            }));
        }
    }

    fn content_size(&self) -> Size<Pixels> {
        let Some(space) = self.measured.get() else {
            return Size::default();
        };
        let (_, width, height) = Self::mapped_range(space);
        space.bounds.size + size(px(width as f32), px(height as f32))
    }
}
