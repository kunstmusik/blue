use super::{Domain, Scroll, Space};
use blue_data::project::{PianoNoteProjection, PianoRollProjection};
use gpui_kit::{Bounds, Pixels, point, px, size};

fn pitch(octave: i64, scale_degree: i64) -> PianoNoteProjection {
    PianoNoteProjection {
        start: -0.5,
        duration: 4.,
        octave,
        scale_degree,
    }
}

fn projection(note: PianoNoteProjection, midi: bool) -> PianoRollProjection {
    PianoRollProjection {
        id: "roll".into(),
        notes: vec![note],
        degrees: 13,
        midi,
        duration_beats: 4.,
        pixel_second: 64,
        note_height: 15,
        snap_enabled: true,
        snap_value: "BEAT".into(),
        snap_beats: Some(1.),
        template: String::new(),
    }
}

fn space(roll: &PianoRollProjection, rem: Pixels) -> Space {
    let bounds = Bounds::new(point(px(72.), px(20.)), size(px(640.), px(110.)));
    Space::new(
        bounds,
        bounds,
        rem,
        Domain::new(roll),
        Scroll::default(),
        true,
    )
}

#[test]
fn roll_centers_and_clips_signed_time_using_scaled_note_geometry() {
    let note = pitch(8, 0);
    let roll = projection(note.clone(), false);
    let space = space(&roll, px(16.));
    let row = space.domain.row(&note).unwrap();
    assert_eq!(space.domain.label(row).unwrap(), "8.00");
    assert_eq!(space.domain.label(row + 1).unwrap(), "12");
    let bounds = space.note_bounds(&note).unwrap();
    assert_eq!(bounds.left(), px(40.));
    assert_eq!(bounds.size, size(px(255.), px(13.)));
    let shown = space.visible_note(&note).unwrap();
    assert_eq!(shown.left(), space.bounds.left());
    assert!(space.hit_note(shown.center(), &note));
    assert_eq!(space.pitch_at(shown.center().y), 8 * 13);
}

#[test]
fn snap_floors_the_press_and_rounds_the_move_toward_positive_half_ties() {
    let space = space(&projection(pitch(8, 0), false), px(32.));
    let x = space.bounds.left();
    assert_eq!(space.press_beat(x + px(96.)), 0.);
    assert_eq!(space.drag_beat(x + px(96.)), 1.);
    assert_eq!(space.drag_beat(x - px(64.)), 0.);
    assert_eq!(space.drag_beat(x - px(192.)), -1.);
}

#[test]
fn movement_uses_scale_rows_and_preserves_horizontal_historical_pitch() {
    let note = pitch(7, 12);
    let scale = space(&projection(note.clone(), false), px(16.));
    assert_eq!(scale.displaced_pitch(&note, 1), (8, 0));

    let historical = pitch(7, 13);
    assert_eq!(scale.displaced_pitch(&historical, 0), (7, 13));
    assert_eq!(scale.displaced_pitch(&historical, -1), (7, 12));

    let note = pitch(10, 7);
    let midi = space(&projection(note.clone(), true), px(16.));
    assert_eq!(midi.domain.row(&note), Some(0));
    assert_eq!(midi.displaced_pitch(&note, 5), (10, 7));
    assert_eq!(midi.displaced_pitch(&note, -8), (9, 11));
}

#[test]
fn blank_space_below_the_pitch_range_is_outside_the_grid() {
    let mut roll = projection(pitch(0, 0), false);
    roll.degrees = 1;
    roll.note_height = 5;
    let bounds = Bounds::new(point(px(72.), px(20.)), size(px(900.), px(110.)));
    let space = Space::new(
        bounds,
        bounds,
        px(16.),
        Domain::new(&roll),
        Scroll::default(),
        false,
    );
    assert_eq!(space.visible_grid().size, size(px(900.), px(80.)));
    assert!(space.contains_grid(point(px(100.), px(99.))));
    assert!(!space.contains_grid(point(px(100.), px(100.))));
    assert!(!space.contains_grid(point(px(100.), px(105.))));
}

#[test]
fn overflowing_scrollbars_reserve_both_tracks_and_reveal_the_last_pitch() {
    let mut note = pitch(0, 0);
    note.start = 3.;
    let mut roll = projection(note.clone(), false);
    roll.degrees = 1;
    roll.note_height = 5;
    // The pitches would fit without the horizontal scrollbar. With it,
    // they need a vertical track and a small additional scroll range.
    let bounds = Bounds::new(point(px(72.), px(20.)), size(px(640.), px(80.)));
    let space = Space::new(
        bounds,
        bounds,
        px(16.),
        Domain::new(&roll),
        Scroll {
            beat: f64::MAX,
            row: f64::MAX,
        },
        false,
    );
    let grid = space.visible_grid();
    assert_eq!(grid.size, size(px(630.), px(70.)));
    assert_eq!(space.beat_at(grid.right()), 12.5);
    assert_eq!(space.scroll.row, 2.);
    let note_bounds = space.note_bounds(&note).unwrap();
    assert!(space.contains_grid(note_bounds.center()));
    assert!(note_bounds.bottom() < grid.bottom());
    assert!(!space.contains_grid(point(px(100.), grid.bottom())));
    assert!(!space.contains_grid(point(grid.right(), px(50.))));
}

#[test]
fn zooming_reveals_the_selected_pitch_and_time_again() {
    let mut note = pitch(8, 0);
    note.start = 4.;
    note.duration = 1.;
    let roll = projection(note.clone(), false);
    let original = space(&roll, px(16.));
    assert!(original.contains_grid(original.note_bounds(&note).unwrap().center()));
    let shorter = Bounds::new(original.bounds.origin, size(px(640.), px(95.)));
    let zoomed = Space::new(
        shorter,
        shorter,
        px(48.),
        original.domain,
        original.scroll,
        false,
    );
    assert!(zoomed.viewport_changed(original));
    assert!(zoomed.visible_note(&note).is_none());
    let revealed = zoomed.reveal_note(&note);
    let drawn = revealed.visible_note(&note).unwrap();
    assert_eq!(Some(drawn), revealed.note_bounds(&note));
    assert!(revealed.contains_grid(drawn.center()));
}
