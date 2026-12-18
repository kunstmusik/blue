//! One roll coordinate system for note bounds, pitch labels and pointer gestures.
use blue_data::project::{PianoNoteProjection, PianoRollProjection};
use gpui_kit::*;
use std::{cell::Cell, ops::Range, rc::Rc};

use crate::style::scale;

pub(super) const PITCH_WIDTH: f32 = 72.;
pub(super) const SCROLLBAR_WIDTH: f32 = 10.;
const MIDI_ROWS: i64 = 128;
const OCTAVES: i64 = 16;
const MIDDLE_OCTAVE: i64 = 8;
const SCROLLBAR_EXTENT: f64 = 16_777_216.;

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
        let factor = f64::from(scale(rem));
        let beat_px = domain.beat_width * factor;
        let row_px = domain.row_height * factor;
        let track = px(SCROLLBAR_WIDTH) * scale(rem);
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
        };
        if center {
            let span = space.row_span();
            let center_pitch = domain.lowest_pitch as f64 + (span / 4.).floor();
            space.scroll.row = domain.rows as f64 - center_pitch - span / 2.;
        }
        space.scroll = space.clamped_scroll(space.scroll);
        space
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
        self.domain.pitch_at_row(
            (self.scroll.row + pixels(y - self.bounds.top()) / self.row_px).floor() as i64,
        )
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

        let min_width = f64::from(scale(self.rem)) * 4. / self.beat_px;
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
        let scale = f64::from(scale(self.rem));
        let right = (self.x(note.start + note.duration) - scale).max(left + 4. * scale);
        Some((left, self.y(row), right))
    }

    /// The painted rectangle intersects the viewport before converting to GPUI pixels.
    pub(super) fn visible_note(self, note: &PianoNoteProjection) -> Option<Bounds<Pixels>> {
        let (left, top, right) = self.note_coords(note)?;
        let inset = f64::from(scale(self.rem)).min(self.row_px / 4.);
        self.clipped_bounds(left, top + inset, right, top + self.row_px - inset)
    }

    #[cfg(test)]
    pub(super) fn note_bounds(self, note: &PianoNoteProjection) -> Option<Bounds<Pixels>> {
        let (left, top, right) = self.note_coords(note)?;
        let inset = f64::from(scale(self.rem)).min(self.row_px / 4.);
        Some(self.rect(left, top + inset, right, top + self.row_px - inset))
    }

    pub(super) fn hit_note(self, point: Point<Pixels>, note: &PianoNoteProjection) -> bool {
        let Some(row) = self.domain.row(note) else {
            return false;
        };
        let scale = f64::from(scale(self.rem));
        let left = self.x(note.start);
        let top = self.y(row);
        let right = self.x(note.start + note.duration).max(left + 4. * scale);
        let local_x = pixels(point.x - self.bounds.left());
        let local_y = pixels(point.y - self.bounds.top());
        local_x >= left && local_x <= right && local_y >= top && local_y < top + self.row_px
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
        self.domain
            .snap
            .map_or(beat, |step| (beat / step).floor() * step)
    }

    pub(super) fn drag_beat(self, x: Pixels) -> f64 {
        let beat = self.beat_at(x);
        self.domain.snap.map_or(beat, |step| {
            let steps = beat / step;
            let floor = steps.floor();
            // Match Math.round at negative half steps as well.
            let rounded = if steps - floor >= 0.5 {
                floor + 1.
            } else {
                floor
            };
            rounded * step
        })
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
