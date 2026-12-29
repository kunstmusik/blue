use super::{Domain, NoteHit, NotePart, ResizeEdge, Scroll, Space};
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

fn timed_note(start: f64, duration: f64) -> PianoNoteProjection {
    PianoNoteProjection {
        start,
        duration,
        ..pitch(8, 0)
    }
}

fn projection(note: PianoNoteProjection, midi: bool) -> PianoRollProjection {
    PianoRollProjection {
        field_definitions: Vec::new(),
        note_details: vec![blue_data::project::PianoNoteDetails {
            field_values: vec![],
            note_template: None,
        }],
        owner: blue_data::project::PianoRollOwner::Placement,
        id: "roll".into(),
        notes: vec![note],
        degrees: 13,
        midi,
        duration_beats: 4.,
        pixel_second: 64,
        note_height: 15,
        use_global_ruler: false,
        primary_time_display: "BEATS".into(),
        secondary_ruler_enabled: false,
        secondary_time_display: "TIME".into(),
        effective_primary_time_display: "BEATS".into(),
        effective_secondary_time_display: None,
        snap_enabled: true,
        snap_value: "BEAT".into(),
        snap_beats: Some(1.),
        template: String::new(),
        instrument_id: "1".into(),
        scale_name: "Test tuning".into(),
        base_frequency: 261.62558,
        pch_generation_method: if midi { 2 } else { 0 },
        transposition: 0,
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
    assert_eq!(
        space.hit_note_at(shown.center(), &roll.notes),
        Some(NoteHit {
            index: 0,
            part: NotePart::Body,
        })
    );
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
    assert_eq!(
        space.hit_note_at(point(px(100.), px(100.)), &roll.notes),
        None
    );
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

fn assert_note_parts(sp: Space, note: &PianoNoteProjection, cases: &[(Pixels, NotePart)]) {
    let y = sp.note_hit_bounds(note).unwrap().center().y;
    for &(x, part) in cases {
        assert_eq!(
            sp.hit_note_at(point(x, y), std::slice::from_ref(note)),
            Some(NoteHit { index: 0, part }),
            "at x={x:?} for time ({}, {})",
            note.start,
            note.duration
        );
    }
}

#[test]
fn short_note_handles_use_a_strict_one_third_threshold() {
    let note = timed_note(1., 12. / 64.);
    let sp = space(&projection(note.clone(), false), px(16.));
    let left = sp.note_hit_bounds(&note).unwrap().left();
    assert_note_parts(
        sp,
        &note,
        &[
            (left + px(3.99), NotePart::Left),
            (left + px(4.), NotePart::Body),
            (left + px(8.), NotePart::Body),
            (left + px(8.01), NotePart::Right),
        ],
    );
}

#[test]
fn zero_and_subpixel_notes_have_handles_and_a_movable_middle() {
    for duration in [0., 0.01] {
        let note = timed_note(2., duration);
        let sp = space(&projection(note.clone(), false), px(16.));
        let hit = sp.note_hit_bounds(&note).unwrap();
        assert_eq!(hit.size.width, px(4.));
        assert_note_parts(
            sp,
            &note,
            &[
                (hit.left() + px(1.), NotePart::Left),
                (hit.left() + px(2.), NotePart::Body),
                (hit.left() + px(3.), NotePart::Right),
            ],
        );
    }
}

#[test]
fn last_authored_note_wins_overlapping_hits() {
    let upper = timed_note(1., 2.);
    let mut roll = projection(timed_note(0., 4.), false);
    roll.notes.push(upper.clone());
    let sp = space(&roll, px(16.));
    let hit = sp.note_hit_bounds(&upper).unwrap();
    assert_eq!(
        sp.hit_note_at(point(hit.left() + px(1.), hit.center().y), &roll.notes),
        Some(NoteHit {
            index: 1,
            part: NotePart::Left,
        })
    );
}

#[test]
fn clipping_the_left_edge_only_keeps_the_visible_part_of_the_handle() {
    let deep = timed_note(-0.5, 4.);
    let sp = space(&projection(deep.clone(), false), px(16.));
    let left = sp.visible_grid().left();
    assert_note_parts(sp, &deep, &[(left, NotePart::Body)]);

    let shallow = timed_note(-2. / 64., 4.);
    let sp = space(&projection(shallow.clone(), false), px(16.));
    assert_note_parts(
        sp,
        &shallow,
        &[(left, NotePart::Left), (left + px(3.), NotePart::Body)],
    );
}

#[test]
fn clipping_the_right_edge_only_keeps_the_visible_part_of_the_handle() {
    // The 640 px viewport reserves 10 px for the vertical scrollbar.
    let right_beat = 630. / 64.;
    let deep = timed_note(right_beat - 3.5, 4.);
    let sp = space(&projection(deep.clone(), false), px(16.));
    let right = sp.visible_grid().right();
    assert_note_parts(sp, &deep, &[(right - px(1.), NotePart::Body)]);

    let shallow = timed_note(right_beat - 4. + 2. / 64., 4.);
    let sp = space(&projection(shallow.clone(), false), px(16.));
    assert_note_parts(
        sp,
        &shallow,
        &[
            (right - px(1.), NotePart::Right),
            (right - px(3.), NotePart::Body),
        ],
    );
}

#[test]
fn adjacent_pitch_rows_use_half_open_hit_intervals() {
    let bottom = timed_note(1., 2.);
    let top = PianoNoteProjection {
        scale_degree: 1,
        ..bottom.clone()
    };
    let mut roll = projection(top.clone(), false);
    roll.notes.push(bottom);
    let sp = space(&roll, px(16.));
    let hit = sp.note_hit_bounds(&top).unwrap();
    for (y, index) in [(hit.bottom() - px(0.01), 0), (hit.bottom(), 1)] {
        assert_eq!(
            sp.hit_note_at(point(hit.center().x, y), &roll.notes),
            Some(NoteHit {
                index,
                part: NotePart::Body,
            })
        );
    }
}

#[test]
fn scrollbar_tracks_block_hits_even_when_a_note_edge_is_underneath() {
    // Both 10 px tracks clip the note. Its final two pixels are under
    // the vertical track, and its last five are under the horizontal one.
    let roll = projection(timed_note(0., 632. / 64.), false);
    let note = &roll.notes[0];
    let mut sp = space(&roll, px(16.));
    sp.scroll.row = sp.domain.row(note).unwrap() as f64 - 6.;
    let grid = sp.visible_grid();
    for (point, part) in [
        (point(grid.left() + px(2.), grid.bottom()), NotePart::Left),
        (point(grid.right(), grid.bottom() - px(1.)), NotePart::Right),
    ] {
        assert_eq!(sp.hit_note_part(point, note), Some(part));
        assert_eq!(sp.hit_note_at(point, &roll.notes), None);
    }
}

#[test]
fn a_pane_mask_hides_only_the_covered_part_of_each_handle() {
    let roll = projection(timed_note(1., 4.), false);
    let mut sp = space(&roll, px(16.));
    let note = &roll.notes[0];
    let hit = sp.note_hit_bounds(note).unwrap();
    let y = hit.center().y;
    let left = hit.left();
    let right = hit.right();
    sp.visible = Bounds::new(
        point(left + px(2.), hit.top()),
        size(hit.size.width - px(4.), hit.size.height),
    );
    for x in [left + px(1.), right - px(1.)] {
        assert!(sp.hit_note_part(point(x, y), note).is_some());
        assert_eq!(sp.hit_note_at(point(x, y), &roll.notes), None);
    }
    assert_note_parts(
        sp,
        note,
        &[
            (left + px(2.), NotePart::Left),
            (right - px(3.), NotePart::Right),
        ],
    );
}

#[test]
fn a_fractionally_scrolled_pitch_boundary_hits_only_the_row_below() {
    let mut bottom = pitch(8, 0);
    bottom.start = 0.;
    let mut top = bottom.clone();
    top.scale_degree = 1;
    // Reverse hit order makes the upper note win if it also claims the boundary.
    let mut roll = projection(bottom.clone(), false);
    roll.notes.push(top);
    let bounds = Bounds::new(point(px(72.), px(20.)), size(px(640.), px(120.)));
    let sp = Space::new(
        bounds,
        bounds,
        px(16.),
        Domain::new(&roll),
        Scroll::default(),
        true,
    );
    let below = sp.note_hit_bounds(&bottom).unwrap();
    let boundary = below.top();
    let x = below.center().x;
    assert_eq!(boundary, px(75.));
    assert_eq!(sp.pitch_at(boundary), 8 * 13);
    assert_eq!(
        sp.hit_note_at(point(x, boundary - px(0.01)), &roll.notes),
        Some(NoteHit {
            index: 1,
            part: NotePart::Body,
        })
    );
    assert_eq!(
        sp.hit_note_at(point(x, boundary), &roll.notes),
        Some(NoteHit {
            index: 0,
            part: NotePart::Body,
        })
    );
}

#[test]
fn app_zoom_preserves_resize_thresholds_and_snap_ties() {
    use crate::{style::BASE_REM, zoom::preferences::Level};

    let mut note = pitch(8, 0);
    note.start = 0.;
    let mut roll = projection(note.clone(), false);
    // This beat width gives an exact quarter-pixel half-beat displacement
    // even at 110%, where the rem itself is rounded by GPUI.
    roll.pixel_second = 75;
    for percent in (50_u16..=300).step_by(10) {
        let rem = px(BASE_REM) * Level::new(percent).unwrap().factor();
        let beat_px = 75. * f32::from(percent) / 100.;
        let edge = 5. * f32::from(percent) / 100.;
        let bounds = Bounds::new(point(px(72.125), px(20.25)), size(px(1200.), px(240.)));
        let sp = Space::new(
            bounds,
            bounds,
            rem,
            Domain::new(&roll),
            Scroll::default(),
            true,
        );
        let hit = sp.note_hit_bounds(&note).unwrap();
        let y = hit.center().y;
        assert_eq!(sp.beat_px, f64::from(beat_px), "{percent}%");
        for (x, part) in [
            (hit.left() + px(edge - 0.01), NotePart::Left),
            (hit.left() + px(edge), NotePart::Body),
            (hit.right() - px(edge), NotePart::Body),
            (hit.right() - px(edge - 0.01), NotePart::Right),
        ] {
            assert_eq!(
                sp.hit_note_at(point(x, y), &roll.notes),
                Some(NoteHit { index: 0, part }),
                "{percent}% at {x:?}"
            );
        }
        let right_press = hit.right() - px(1.125);
        assert_eq!(
            sp.resize_note(
                &note,
                ResizeEdge::Right,
                right_press,
                right_press - px(beat_px)
            ),
            Some((0., 3.)),
            "{percent}%"
        );
        let left_press = hit.left() + px(1.125);
        assert_eq!(
            sp.resize_note(
                &note,
                ResizeEdge::Left,
                left_press,
                left_press + px(beat_px / 2.),
            ),
            Some((1., 3.)),
            "{percent}%"
        );
    }
}

fn resize_fixture(
    start: f64,
    duration: f64,
    pixel_second: i64,
    snap_beats: Option<f64>,
    rem: Pixels,
) -> (PianoNoteProjection, Space) {
    let note = timed_note(start, duration);
    let mut roll = projection(note.clone(), false);
    roll.pixel_second = pixel_second;
    roll.snap_enabled = snap_beats.is_some();
    roll.snap_beats = snap_beats;
    let bounds = Bounds::new(point(px(72.), px(20.)), size(px(900.), px(200.)));
    let sp = Space::new(
        bounds,
        bounds,
        rem,
        Domain::new(&roll),
        Scroll::default(),
        false,
    );
    (note, sp)
}

#[test]
fn anchored_resize_follows_electron_snap_rounding() {
    // Electron reference table and spec beat-snap trims (with off-grid grab offset).
    let (n, sp) = resize_fixture(0., 4., 64, Some(1.), px(16.));
    assert_eq!(
        sp.resize_note(&n, ResizeEdge::Right, px(325.), px(277.)),
        Some((0., 4.))
    );
    assert_eq!(
        sp.resize_note(&n, ResizeEdge::Right, px(325.), px(261.)),
        Some((0., 3.))
    );
    let (trimmed, sp) = resize_fixture(0., 3., 64, Some(1.), px(16.));
    assert_eq!(
        sp.resize_note(&trimmed, ResizeEdge::Left, px(74.), px(106.)),
        Some((1., 2.))
    );
    assert_eq!(
        sp.resize_note(&trimmed, ResizeEdge::Left, px(74.), px(138.)),
        Some((1., 2.))
    );
    assert_eq!(
        sp.resize_note(&trimmed, ResizeEdge::Left, px(74.), px(260.)),
        Some((2., 1.))
    );

    // Exact decimal rounding on the right retains Electron's operation order.
    for (rem, displacement) in [(px(16.), px(10.)), (px(17.6), px(11.))] {
        let (dec, sp_dec) = resize_fixture(0., 0.4, 100, Some(0.1), rem);
        assert_eq!(
            sp_dec.resize_note(&dec, ResizeEdge::Right, px(110.), px(110.) + displacement),
            Some((0., 0.6))
        );
    }
}

#[test]
fn resize_resolves_fractional_screen_coordinates_at_110_percent() {
    // The 110% beat and half-beat displacements are fractional screen coordinates.
    let (scaled, sp_scaled) = resize_fixture(0., 4., 64, Some(1.), px(17.6));
    assert_eq!(
        sp_scaled.resize_note(&scaled, ResizeEdge::Right, px(300.), px(229.6)),
        Some((0., 3.))
    );
    assert_eq!(
        sp_scaled.resize_note(&scaled, ResizeEdge::Right, px(300.), px(229.61)),
        Some((0., 4.))
    );
    assert_eq!(
        sp_scaled.resize_note(&scaled, ResizeEdge::Left, px(75.), px(110.2)),
        Some((1., 3.))
    );
    assert_eq!(
        sp_scaled.resize_note(&scaled, ResizeEdge::Left, px(75.), px(110.19)),
        Some((0., 4.))
    );
}

#[test]
fn resize_resolves_off_grid_edges_at_fractional_zoom() {
    // Exact snap boundaries are relative to the original edge, even off the grid.
    for (rem, right_press, right_release, left_press, left_release) in [
        (px(16.), px(309.), px(325.), px(90.), px(106.)),
        (px(17.6), px(333.), px(350.6), px(92.), px(109.6)),
    ] {
        let (off_grid_end, sp_end) = resize_fixture(0., 3.75, 64, Some(1.), rem);
        assert_eq!(
            sp_end.resize_note(&off_grid_end, ResizeEdge::Right, right_press, right_release),
            Some((0., 4.))
        );
        assert_eq!(
            sp_end.resize_note(
                &off_grid_end,
                ResizeEdge::Right,
                right_press,
                right_release + px(0.01),
            ),
            Some((0., 5.))
        );
        let (off_grid_start, sp_start) = resize_fixture(0.25, 3., 64, Some(1.), rem);
        assert_eq!(
            sp_start.resize_note(&off_grid_start, ResizeEdge::Left, left_press, left_release),
            Some((1., 2.25))
        );
        assert_eq!(
            sp_start.resize_note(
                &off_grid_start,
                ResizeEdge::Left,
                left_press,
                left_release - px(0.01),
            ),
            Some((0., 3.25))
        );
    }

    // A whole-pixel delta can map to an exact off-grid boundary at zoom.
    let (integer_delta, sp_integer) = resize_fixture(0., 4.9375, 64, Some(1.), px(17.6));
    assert_eq!(
        sp_integer.resize_note(&integer_delta, ResizeEdge::Right, px(417.), px(351.)),
        Some((0., 4.))
    );
}

#[test]
fn resize_rounds_fractional_snap_ties_toward_positive_infinity() {
    // Fractional snap and half tie toward positive infinity.
    let (frac, sp_frac) = resize_fixture(0.25, 1., 64, Some(0.25), px(16.));
    assert_eq!(
        sp_frac.resize_note(&frac, ResizeEdge::Right, px(150.), px(158.)),
        Some((0.25, 1.25))
    );
    assert_eq!(
        sp_frac.resize_note(&frac, ResizeEdge::Left, px(90.), px(98.)),
        Some((0.5, 0.75))
    );
}

#[test]
fn left_resize_preserves_zero_bound_and_unchanged_duration() {
    // One-pixel safeguard at beat zero: prevents Electron's step back below zero.
    for snap in [Some(1.), None] {
        let (near_zero, sp_zero) = resize_fixture(0.005, 0.073125, 64, snap, px(16.));
        assert_eq!(
            sp_zero.resize_note(&near_zero, ResizeEdge::Left, px(73.), px(74.)),
            Some((0., 0.078125))
        );
    }

    // One-pixel safeguard at unchanged start: preserves exact stored pair without drift.
    let (drift, sp_drift) = resize_fixture(1., 0.4, 64, Some(1.), px(16.));
    assert_eq!(
        sp_drift.resize_note(&drift, ResizeEdge::Left, px(136.), px(137.)),
        Some((1., 0.4))
    );
}

#[test]
fn unsnapped_resize_enforces_time_bounds_and_keeps_zero_displacement() {
    // Unsnapped resize, minimum duration, signed start on right, infeasible left end, and zero-dx.
    let (free, sp_free) = resize_fixture(0.123, 0.456, 64, None, px(16.));
    assert_eq!(
        sp_free.resize_note(&free, ResizeEdge::Left, px(80.), px(80.)),
        Some((0.123, 0.456))
    );
    assert_eq!(
        sp_free.resize_note(&free, ResizeEdge::Right, px(108.), px(108.)),
        Some((0.123, 0.456))
    );
    assert_eq!(
        sp_free.resize_note(&free, ResizeEdge::Right, px(108.), px(0.)),
        Some((0.123, 5. / 64.))
    );
    let (short, sp_short) = resize_fixture(0.01, 0.02, 64, None, px(16.));
    assert_eq!(
        sp_short.resize_note(&short, ResizeEdge::Left, px(73.), px(90.)),
        Some((0.01, 0.02))
    );
    let (signed, sp_signed) = resize_fixture(-0.25, 0.01, 64, None, px(16.));
    assert_eq!(
        sp_signed.resize_note(&signed, ResizeEdge::Left, px(56.), px(80.)),
        Some((-0.25, 0.01))
    );
    assert_eq!(
        sp_signed.resize_note(&signed, ResizeEdge::Right, px(60.), px(76.)),
        Some((-0.25, 0.26))
    );
}

#[test]
fn resize_rejects_overflowing_time() {
    // Nonfinite/overflowing result is rejected without returning a bad pair.
    let (huge, sp_huge) = resize_fixture(1e308, 1e308, 64, None, px(16.));
    assert_eq!(
        sp_huge.resize_note(&huge, ResizeEdge::Right, px(100.), px(120.)),
        None
    );
}

#[test]
fn equivalent_zoomed_displacements_preserve_resize_timing() {
    // 50%, 100%, and 300% app zoom produce identical beat timings for equivalent displacements.
    for (rem, factor) in [(px(8.), 0.5_f32), (px(16.), 1.0_f32), (px(48.), 3.0_f32)] {
        let (n, sp_zoom) = resize_fixture(0., 4., 64, Some(1.), rem);
        assert_eq!(
            sp_zoom.resize_note(&n, ResizeEdge::Right, px(300.), px(300. - 64. * factor)),
            Some((0., 3.))
        );
        let (t, sp_zoom_t) = resize_fixture(0., 3., 64, Some(1.), rem);
        assert_eq!(
            sp_zoom_t.resize_note(&t, ResizeEdge::Left, px(74.), px(74. + 64. * factor)),
            Some((1., 2.))
        );
        let (u, sp_free_zoom) = resize_fixture(0.5, 2., 64, None, rem);
        assert_eq!(
            sp_free_zoom.resize_note(&u, ResizeEdge::Right, px(200.), px(200. + 16. * factor)),
            Some((0.5, 2.25))
        );
    }
}

#[test]
fn creation_uses_local_snap_pitch_and_unzoomed_minimum() {
    let mut roll = projection(pitch(8, 0), false);
    let grid = space(&roll, px(32.));
    let hit = grid.note_bounds(&roll.notes[0]).unwrap();
    let press = point(grid.bounds.left() + px(196.), hit.center().y);
    let note = grid.new_note_at(press);
    assert_eq!(
        (note.start, note.duration, note.octave, note.scale_degree),
        (1., 1., 8, 0)
    );
    for (offset, expected) in [(-128., 1.), (0., 1.), (1., 2.), (128., 2.), (129., 3.)] {
        assert_eq!(
            grid.creation_duration(&note, press.x, press.x + px(offset)),
            Some(expected)
        );
    }

    roll.snap_enabled = false;
    roll.snap_beats = None;
    let grid = space(&roll, px(32.));
    let note = grid.new_note_at(press);
    assert_eq!((note.start, note.duration), (196. / 128., 5. / 64.));
    assert_eq!(
        grid.creation_duration(&note, press.x, press.x + px(22.)),
        Some(16. / 64.)
    );
    assert_eq!(
        grid.creation_duration(&note, press.x, press.x - px(22.)),
        Some(5. / 64.)
    );
}

#[test]
fn creation_floors_at_the_projected_snap_boundary_with_zoom_and_scroll() {
    let bounds = Bounds::new(point(px(72.), px(20.)), size(px(640.), px(160.)));
    for (width, step, beat, offset) in [(64, 0.25, 3.75, 264.), (32, 1., 15., 528.)] {
        let mut roll = projection(pitch(8, 0), false);
        roll.duration_beats = 32.;
        roll.pixel_second = width;
        roll.snap_beats = Some(step);
        for scroll in [0., 1.37] {
            let grid = Space::new(
                bounds,
                bounds,
                px(17.6),
                Domain::new(&roll),
                Scroll {
                    beat: scroll,
                    row: 0.,
                },
                false,
            );
            let boundary = grid.absolute_x(grid.x(beat));
            if scroll == 0. {
                assert_eq!(boundary, bounds.left() + px(offset));
            }
            for (dx, expected) in [(-0.001, beat - step), (0., beat), (0.001, beat)] {
                let pos = point(boundary + px(dx), bounds.top() + px(10.));
                assert!(grid.contains_grid(pos));
                assert_eq!(grid.new_note_at(pos).start, expected);
            }
        }
    }
}

#[test]
fn creation_and_note_hits_agree_at_the_projected_pitch_boundary() {
    let bounds = Bounds::new(point(px(72.), px(20.)), size(px(640.), px(160.)));
    let existing = PianoNoteProjection {
        start: 0.,
        ..pitch(14, 11)
    };
    let mut roll = projection(existing, false);
    roll.note_height = 8;
    let grid = Space::new(
        bounds,
        bounds,
        px(17.6),
        Domain::new(&roll),
        Scroll::default(),
        false,
    );
    assert_eq!(grid.domain.row(&roll.notes[0]), Some(14));
    let boundary = grid.row_boundary(15);
    assert_eq!(boundary, bounds.top() + px(132.));
    let pos = point(bounds.left() + px(24.), boundary);
    assert!(grid.contains_grid(pos));
    assert_eq!(grid.hit_note_at(pos, &roll.notes), None);
    assert_eq!(grid.domain.row(&grid.new_note_at(pos)), Some(15));

    let above = point(pos.x, boundary - px(0.001));
    assert!(grid.hit_note_at(above, &roll.notes).is_some());
    assert_eq!(grid.domain.row(&grid.new_note_at(above)), Some(14));
}

mod groups;
