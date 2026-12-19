//! Visible beat, pitch and note styling from Blue's Electron piano roll.
use super::geometry::{PITCH_WIDTH, Space};
use crate::style::{palette, unit};
use crate::workbench::timeline::marks::piano_marks;
use blue_data::project::{PianoNoteProjection, PianoRollProjection, Transport};
use gpui_kit::{prelude::FluentBuilder, *};
use std::collections::HashSet;

pub(super) fn ruler(
    space: Option<Space>,
    transport: Option<&Transport>,
    format: &str,
    secondary: bool,
) -> Div {
    let marks = space.zip(transport).map(|(space, project)| {
        // Include labels that start just outside the left edge. Geometry is
        // scaled once, while tick spacing uses the authored magnification.
        let start = (space.scroll.beat - 128. / space.domain.beat_width).max(0.);
        let end = space.scroll.beat + space.ends().0 / space.beat_px;
        piano_marks(
            project,
            format,
            start..=end,
            space.extent_end().max(end),
            space.domain.beat_width,
        )
        .into_iter()
        .map(move |mark| {
            div()
                .absolute()
                .top(unit(if mark.major { 0. } else { 10. }))
                .left(px(space.x(mark.beat) as f32))
                .h(unit(if mark.major { 20. } else { 10. }))
                .w(px(1.))
                .bg(rgba(if mark.major {
                    palette::PIANO_TICK_MAJOR
                } else {
                    palette::PIANO_TICK_MINOR
                }))
                .children(mark.label.map(|label| {
                    div()
                        .absolute()
                        .top(unit(if mark.major { 2. } else { -8. }))
                        .left(unit(5.))
                        .whitespace_nowrap()
                        .child(label)
                }))
        })
    });
    div()
        .debug_selector(move || {
            if secondary {
                "piano-roll-secondary-ruler".into()
            } else {
                "piano-roll-time-ruler".into()
            }
        })
        .flex()
        .flex_none()
        .h(unit(20.))
        .bg(rgb(palette::SIDEBAR))
        .border_b_1()
        .border_color(rgba(palette::FAINT_DIVIDER))
        .child(
            div()
                .w(unit(PITCH_WIDTH))
                .flex_none()
                .border_r_1()
                .border_color(rgba(palette::FAINT_DIVIDER)),
        )
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .when(secondary, |row| row.bg(rgb(palette::PIANO_SECONDARY_RULER)))
                .text_size(unit(11.))
                .line_height(unit(14.))
                .text_color(rgb(palette::MUTED))
                .children(marks.into_iter().flatten()),
        )
}

pub(super) fn pitch_header(
    space: Option<Space>,
    selected_pitches: &HashSet<i64>,
    preview_pitch: Option<i64>,
) -> Div {
    div()
        .debug_selector(|| "piano-roll-pitch-header".into())
        .relative()
        .w(unit(PITCH_WIDTH))
        .flex_none()
        .overflow_hidden()
        .border_r_1()
        .border_color(rgba(palette::FAINT_DIVIDER))
        .bg(rgb(palette::SIDEBAR))
        .text_size(unit(11.))
        .line_height(unit(13.))
        .children(space.into_iter().flat_map(|space| {
            space.rows().map(move |row| {
                let pitch = space.domain.pitch_at_row(row);
                let octave = pitch % space.domain.degrees == 0;
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(space.y(row) as f32))
                    .h(px(space.row_px as f32))
                    .border_b_1()
                    .border_color(rgba(if octave {
                        palette::PIANO_OCTAVE_EDGE
                    } else {
                        palette::PIANO_DEGREE_EDGE
                    }))
                    .text_color(rgba(if octave {
                        palette::PIANO_OCTAVE_NUMBER
                    } else {
                        palette::PIANO_DEGREE_NUMBER
                    }))
                    .flex()
                    .items_center()
                    .justify_end()
                    .pr(unit(4.))
                    .children(space.domain.label(row))
                    .when(
                        preview_pitch.map_or_else(
                            || selected_pitches.contains(&pitch),
                            |selected| selected == pitch,
                        ),
                        |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top_0()
                                    .h_full()
                                    .w(unit(4.))
                                    .bg(rgb(palette::PIANO_SELECTED_PITCH).opacity(0.7)),
                            )
                        },
                    )
            })
        }))
}

#[derive(Clone, Copy)]
pub(super) enum Overlay<'a> {
    Group(&'a [usize], &'a [PianoNoteProjection]),
    Create(&'a PianoNoteProjection),
    Marquee(Bounds<Pixels>),
}

pub(super) fn paint(
    space: Space,
    roll: &PianoRollProjection,
    selection: &HashSet<usize>,
    overlay: Option<Overlay<'_>>,
    window: &mut Window,
) {
    let (width, height) = space.ends();
    if width <= 0. || height <= 0. {
        return;
    }
    window.with_content_mask(
        Some(ContentMask {
            bounds: space.visible_grid(),
        }),
        |window| {
            let rows = space.rows();
            let bottom = space.y(rows.end);
            for row in rows.clone() {
                let pitch = space.domain.pitch_at_row(row);
                let octave = pitch / space.domain.degrees;
                let top = space.y(row);
                if let Some(bounds) = space.clipped_bounds(0., top, width, top + space.row_px) {
                    window.paint_quad(fill(
                        bounds,
                        rgba(if octave % 2 == 0 {
                            palette::PIANO_OCTAVE_EVEN
                        } else {
                            palette::PIANO_OCTAVE_ODD
                        }),
                    ));
                }
            }
            for row in rows.start..=rows.end {
                let top = space.y(row);
                if let Some(bounds) = space.clipped_bounds(0., top, width, top + 1.) {
                    let octave = (space.domain.rows - row) % space.domain.degrees == 0;
                    window.paint_quad(fill(
                        bounds,
                        rgba(if octave {
                            palette::PIANO_OCTAVE_LINE
                        } else {
                            palette::PIANO_GRID
                        }),
                    ));
                }
            }
            if let Some(step) = space.domain.snap {
                // Sub-pixel grid intervals can be millions of ticks wide. Draw
                // aligned multiples without changing the gesture's actual snap.
                let stride = (4. / (step * space.beat_px)).ceil().max(1.);
                for beat in visible_beats(space, stride * step) {
                    let left = space.x(beat);
                    if let Some(bounds) = space.clipped_bounds(left, 0., left + 1., bottom) {
                        let bar = (beat - (beat / 4.).round() * 4.).abs() < 0.001;
                        window.paint_quad(fill(
                            bounds,
                            rgba(if bar {
                                palette::PIANO_BAR
                            } else {
                                palette::PIANO_GRID
                            }),
                        ));
                    }
                }
            }
            if space.domain.duration > 0.
                && let Some(bounds) =
                    space.clipped_bounds(space.x(space.domain.duration), 0., width, bottom)
            {
                window.paint_quad(fill(bounds, rgb(palette::CANVAS).opacity(0.35)));
            }
            for (_, note, selected) in notes_to_paint(&roll.notes, selection, overlay) {
                paint_note(space, note, selected, window);
            }
            if let Some(Overlay::Marquee(mut bounds)) = overlay {
                bounds.size.width = bounds.size.width.max(px(1.));
                bounds.size.height = bounds.size.height.max(px(1.));
                let focus = rgb(palette::FOCUS);
                window.paint_quad(quad(
                    bounds,
                    px(0.),
                    focus.opacity(0.1),
                    px(1.),
                    focus.opacity(0.6),
                    BorderStyle::Solid,
                ));
            }
        },
    );
}

pub(super) fn notes_to_paint<'a>(
    notes: &'a [PianoNoteProjection],
    selection: &'a HashSet<usize>,
    overlay: Option<Overlay<'a>>,
) -> impl Iterator<Item = (usize, &'a PianoNoteProjection, bool)> {
    let group_moves = matches!(overlay, Some(Overlay::Group(..)));
    let (indices, moved): (&[usize], &[PianoNoteProjection]) = match overlay {
        Some(Overlay::Group(indices, moved)) => (indices, moved),
        _ => (&[], &[]),
    };
    let added = match overlay {
        Some(Overlay::Create(note)) => Some((notes.len(), note, false)),
        _ => None,
    };
    notes
        .iter()
        .enumerate()
        .filter_map(move |(index, note)| {
            let selected = selection.contains(&index);
            (!selected || !group_moves).then_some((index, note, selected))
        })
        .chain(
            indices
                .iter()
                .copied()
                .zip(moved)
                .map(|(index, note)| (index, note, true)),
        )
        .chain(added)
}

fn paint_note(space: Space, note: &PianoNoteProjection, selected: bool, window: &mut Window) {
    if let Some(bounds) = space.visible_note(note) {
        let (color, edge) = if selected {
            (palette::BRIGHT, palette::PIANO_SELECTED_EDGE)
        } else {
            (palette::PIANO_NOTE, palette::PIANO_NOTE_EDGE)
        };
        window.paint_quad(quad(
            bounds,
            px(0.),
            rgb(color),
            px(1.),
            rgb(edge),
            BorderStyle::Solid,
        ));
    }
}

pub(super) fn visible_beats(space: Space, step: f64) -> impl Iterator<Item = f64> {
    let first = (space.scroll.beat / step).floor();
    let (width, _) = space.ends();
    let count = ((width / space.beat_px / step).ceil() as usize)
        .saturating_add(1)
        .min(4096);
    (0..count)
        .map(move |index| (first + index as f64) * step)
        .take_while(move |&beat| space.x(beat) <= width)
}
