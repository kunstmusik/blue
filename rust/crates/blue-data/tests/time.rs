use blue_data::time::{TimeInput::*, TimeValue::*, *};

#[test]
fn documented_position_and_duration() {
    let ctx = TimeContext::new(TimeSettings {
        enabled: true,
        sample_rate: 48000,
        points: vec![TempoPoint {
            beat: 0.,
            bpm: 120.,
            curve: Curve::Constant,
        }],
        ..Default::default()
    })
    .unwrap();
    let pos = TimePosition(Bbt(2, 1, 480));
    assert_eq!(
        ctx.resolve(Position(pos), None).unwrap(),
        ResolvedTime {
            beats: 4.5,
            seconds: 2.25,
            frames: 108000,
            smpte: None
        }
    );
    assert_eq!(
        ctx.resolve(Duration(TimeDuration(Beats(4.))), None)
            .unwrap()
            .seconds,
        2.
    );
}

#[test]
fn same_fields_count_different_units() {
    let ctx = TimeContext::new(TimeSettings {
        meters: vec![MeterChange {
            bar: 2,
            numerator: 6,
            denominator: 8,
        }],
        ..Default::default()
    })
    .unwrap();
    let value = Bbt(2, 1, 480);
    assert_eq!(
        ctx.resolve(Position(TimePosition(value)), None)
            .unwrap()
            .beats,
        4.25
    );
    assert_eq!(
        ctx.resolve(Duration(TimeDuration(value)), None)
            .unwrap()
            .beats,
        9.5
    );
}

#[test]
fn rejects_bad_coordinates_and_contexts() {
    let ctx = TimeContext::new(TimeSettings::default()).unwrap();
    for bad in [
        Beats(f64::NAN),
        Seconds(f64::INFINITY),
        Bbt(0, 1, 0),
        Bbt(1, 5, 0),
        Bbst(1, 1, 0, 0),
        Bbf(1, 1, 100),
        Time(0, 60, 0, 0),
        Frame(1 << 53),
        Seconds(1e18),
    ] {
        assert!(
            ctx.resolve(Position(TimePosition(bad)), None).is_err(),
            "{bad:?}"
        );
    }
    assert!(
        TimeContext::new(TimeSettings {
            sample_rate: 0,
            ..Default::default()
        })
        .is_err()
    );
    assert!(
        TimeContext::new(TimeSettings {
            meters: vec![MeterChange {
                bar: 1,
                numerator: 4,
                denominator: 0
            }],
            ..Default::default()
        })
        .is_err()
    );
}

#[test]
fn carries_rounding_to_a_new_meter() {
    let ctx = TimeContext::new(TimeSettings {
        meters: vec![MeterChange {
            bar: 2,
            numerator: 6,
            denominator: 8,
        }],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(ctx.musical_position(3.9999).unwrap().bbt, (2, 1, 0));
    assert_eq!(ctx.musical_position(4.25).unwrap().bbst, (2, 1, 3, 0));
    assert_eq!(ctx.musical_position(4.499).unwrap().bbf, (2, 2, 0));
    for invalid in [-1., f64::INFINITY, 1e20] {
        assert!(ctx.musical_position(invalid).is_err());
    }
}
