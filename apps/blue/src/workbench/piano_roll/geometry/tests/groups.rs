use super::*;

#[test]
fn marquee_includes_touching_spans_in_authored_order_and_clips_to_the_grid() {
    let mut notes = vec![
        timed_note(2., 1.),
        timed_note(0., 1.),
        timed_note(1.25, 0.),
        timed_note(-2., 1.),
        pitch(20, 0),
        timed_note(12., 1.),
    ];
    let roll = projection(notes[0].clone(), false);
    for rem in [px(8.), px(16.), px(17.6), px(48.)] {
        let sp = space(&roll, rem);
        let row = sp.domain.row(&notes[0]).unwrap();
        let start = point(sp.absolute_x(sp.x(1.)), sp.row_boundary(row));
        let end = point(sp.absolute_x(sp.x(2.)), sp.row_boundary(row + 1));
        assert_eq!(sp.notes_in_rect(&notes, end, start), [0, 1, 2]);
        assert_eq!(sp.notes_in_rect(&notes, start, end), [0, 1, 2]);
        let beyond = point(sp.absolute_x(sp.x(1.25)) + px(1.), start.y);
        assert!(sp.notes_in_rect(&notes, beyond, beyond).is_empty());
    }
    let sp = space(&roll, px(16.));
    notes.push(pitch(7, 0));
    assert_eq!(
        sp.notes_in_rect(
            &notes,
            point(px(-500.), px(-500.)),
            point(px(2000.), px(2000.))
        ),
        [0, 1, 2]
    );
}

#[test]
fn chord_movement_preserves_order_and_intervals_at_both_pitch_limits() {
    for (midi, high, max) in [
        (true, pitch(10, 6), pitch(10, 7)),
        (false, pitch(15, 11), pitch(15, 12)),
    ] {
        let notes = [pitch(0, 2), pitch(8, 0), high];
        let sp = space(&projection(notes[1].clone(), midi), px(16.));
        let moved = sp.move_group(&notes, &[2, 0], 0., i64::MAX).unwrap();
        assert_eq!(moved, [max, pitch(0, 3)]);
        let down = sp.move_group(&notes, &[1, 0], -3., i64::MIN).unwrap();
        assert_eq!(down[1].start, -3.5);
        assert_eq!(down[1].scale_degree, 0);
        assert_eq!(
            (down[0].octave, down[0].scale_degree),
            (7, sp.domain.degrees - 2)
        );
        assert!(sp.move_group(&notes, &[0, 3], 1., 1).is_none());
    }
    let notes = [pitch(7, 13), pitch(i64::MAX, 0)];
    let sp = space(&projection(notes[0].clone(), false), px(16.));
    assert_eq!(sp.move_group(&notes, &[0, 1], 0., 0).unwrap(), notes);
    assert_eq!(
        sp.move_group(&notes, &[1, 0], 2., 0).unwrap()[0].octave,
        i64::MAX
    );
    assert!(sp.move_group(&notes, &[0, 1], 2., 1).is_none());
}

#[test]
fn group_pitch_calculation_can_return_an_imported_midi_pitch_to_range() {
    let notes = [pitch(5, 0), pitch(10, 8)];
    let sp = space(&projection(notes[0].clone(), true), px(16.));
    let moved = sp.move_group(&notes, &[0, 1], 1., -1).unwrap();
    assert_eq!(
        moved,
        [
            PianoNoteProjection {
                start: 0.5,
                ..pitch(4, 11)
            },
            PianoNoteProjection {
                start: 0.5,
                ..pitch(10, 7)
            }
        ]
    );
    let limited = sp.move_group(&notes, &[0, 1], 1., 1).unwrap();
    assert_eq!(limited, sp.move_group(&notes, &[0, 1], 1., 0).unwrap());
    let outside = [pitch(5, 0), pitch(10, 10)];
    assert!(sp.move_group(&outside, &[0, 1], 1., -1).is_none());
    assert!(sp.move_group(&outside, &[0, 1], 1., -3).is_some());
}

#[test]
fn snapped_motion_recovers_exact_half_steps_at_fractional_zoom() {
    let (_, sp) = resize_fixture(0., 4., 64, Some(1.), px(17.6));
    assert_eq!(sp.drag_beat(px(599.99)), 7.);
    assert_eq!(sp.drag_beat(px(600.)), 8.);
    assert_eq!(sp.drag_beat(px(600.01)), 8.);
}

#[test]
fn earliest_and_shortest_members_constrain_both_edges_after_snap() {
    let (grabbed, sp) = resize_fixture(1.25, 2., 64, Some(1.), px(16.));
    let notes = [timed_note(0.125, 3.), grabbed, timed_note(4., 0.5)];
    let trim = |edge, x| {
        sp.resize_group(&notes, &[2, 1, 0], 1, edge, px(200.), px(x))
            .unwrap()
    };
    // The nearest snap would push the first note below zero.
    assert_eq!(
        trim(ResizeEdge::Left, 100.),
        [
            timed_note(3.875, 0.625),
            timed_note(1.125, 2.125),
            timed_note(0., 3.125)
        ]
    );
    // The shortest note rules out the next whole beat.
    assert_eq!(
        trim(ResizeEdge::Right, 0.),
        [
            timed_note(4., 0.25),
            timed_note(1.25, 1.75),
            timed_note(0.125, 2.75)
        ]
    );
    let unsnapped = Space {
        domain: Domain {
            snap: None,
            ..sp.domain
        },
        ..sp
    };
    for edge in [ResizeEdge::Left, ResizeEdge::Right] {
        let x = if edge == ResizeEdge::Left { 600. } else { 0. };
        let result = unsnapped
            .resize_group(&notes, &[0, 1, 2], 1, edge, px(200.), px(x))
            .unwrap();
        assert_eq!(result[2].duration, 5. / 64.);
        assert_eq!(result[0].duration, 2.5 + 5. / 64.);
        for (before, after) in notes.iter().zip(&result) {
            if edge == ResizeEdge::Left {
                assert_eq!(before.start + before.duration, after.start + after.duration);
            } else {
                assert_eq!(before.start, after.start);
            }
        }
    }
}

#[test]
fn trim_uses_the_grabbed_off_grid_edge_at_zoom_and_preserves_infeasible_spans() {
    for factor in [0.5, 1., 1.1, 1.25, 2., 3.] {
        let (grabbed, sp) = resize_fixture(0.25, 3.5, 64, Some(1.), px(16. * factor));
        let notes = [timed_note(1., 1.), grabbed];
        let result = sp
            .resize_group(
                &notes,
                &[0, 1],
                1,
                ResizeEdge::Left,
                px(100.),
                px(100. + 16. * factor),
            )
            .unwrap();
        assert_eq!(result, [timed_note(1.75, 0.25), timed_note(1., 2.75)]);
        let result = sp
            .resize_group(
                &notes,
                &[0, 1],
                1,
                ResizeEdge::Right,
                px(100.),
                px(100. + 16. * factor),
            )
            .unwrap();
        assert_eq!(result, [timed_note(1., 1.25), timed_note(0.25, 3.75)]);
        let infeasible = [timed_note(2., 0.01), timed_note(0., 1.)];
        for edge in [ResizeEdge::Left, ResizeEdge::Right] {
            assert_eq!(
                sp.resize_group(&infeasible, &[0, 1], 0, edge, px(150.), px(150.))
                    .unwrap(),
                infeasible
            );
        }
        assert_eq!(
            sp.resize_group(
                &infeasible,
                &[0, 1],
                0,
                ResizeEdge::Left,
                px(150.),
                px(175.)
            )
            .unwrap(),
            infeasible
        );
        assert!(
            sp.resize_group(&notes, &[0, 2], 0, ResizeEdge::Left, px(150.), px(175.))
                .is_none()
        );
    }
}
