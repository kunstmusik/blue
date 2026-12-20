//! Calibration from Electron's mixer meter profiles (spec 105).

pub(super) struct MajorTick {
    pub db: f32,
    pub label: &'static str,
}

pub(super) struct ColorStop {
    pub fraction: f32,
    pub rgb: u32,
}

pub(super) struct MeterProfile {
    pub key: &'static str,
    pub label: &'static str,
    floor_db: f32,
    ceiling_db: f32,
    pub zero_db: f32,
    pub major_ticks: &'static [MajorTick],
    pub minor_ticks: &'static [f32],
    pub color_stops: &'static [ColorStop],
}

impl MeterProfile {
    pub fn description(&self) -> String {
        if self.key == MIXING.key {
            "RMS bar and sample peak from −70 to +6 dBFS, with extra space above −20 dBFS.".into()
        } else if self.key == LINEAR.key {
            "RMS bar and sample peak on a linear scale from −60 to +6 dBFS.".into()
        } else {
            format!(
                "Zero marks {} dBFS RMS. Sample peaks stay in dBFS. This visual reference does not calibrate monitors, room gain or listening level.",
                self.zero_db
            )
        }
    }

    pub fn db_to_fraction(&self, db: f32) -> f32 {
        if db.is_nan() || db <= self.floor_db {
            return 0.;
        }
        if db >= self.ceiling_db {
            return 1.;
        }
        if self.key == MIXING.key {
            // The mixing scale expands travel above -20 dBFS. Interpolate the
            // calibrated breakpoints so the ruler and signal share a mapping.
            for (&(low_db, low), &(high_db, high)) in MIXING_SCALE.iter().zip(&MIXING_SCALE[1..]) {
                if db <= high_db {
                    let relative = (db - low_db) / (high_db - low_db);
                    return (low + (high - low) * relative) / 115.;
                }
            }
        }
        (db - self.floor_db) / (self.ceiling_db - self.floor_db)
    }
}

const MIXING_SCALE: [(f32, f32); 7] = [
    (-70., 0.),
    (-60., 2.5),
    (-50., 7.5),
    (-40., 15.),
    (-30., 30.),
    (-20., 50.),
    (6., 115.),
];

const GREEN: u32 = 0x22c55e;
const YELLOW: u32 = 0xeab308;
const ORANGE: u32 = 0xf97316;
const RED: u32 = 0xef4444;

const fn tick(db: f32, label: &'static str) -> MajorTick {
    MajorTick { db, label }
}

const fn color(fraction: f32, rgb: u32) -> ColorStop {
    ColorStop { fraction, rgb }
}

const MIXING: MeterProfile = MeterProfile {
    key: "peak-rms-mixing-plus-6",
    label: "Peak/RMS (+6 dBFS)",
    floor_db: -70.,
    ceiling_db: 6.,
    zero_db: 0.,
    major_ticks: &[
        tick(6., "+6"),
        tick(3., "+3"),
        tick(0., "0"),
        tick(-3., "-3"),
        tick(-6., "-6"),
        tick(-10., "-10"),
        tick(-14., "-14"),
        tick(-18., "-18"),
        tick(-20., "-20"),
        tick(-30., "-30"),
        tick(-40., "-40"),
        tick(-50., "-50"),
        tick(-60., "-60"),
        tick(-70., "-70"),
    ],
    minor_ticks: &[
        5., 4., 2., 1., -1., -2., -4., -5., -7., -8., -9., -12., -16.,
    ],
    color_stops: &[
        color(0., GREEN),
        color(55. / 115., GREEN),
        color(92.5 / 115., YELLOW),
        color(100. / 115., ORANGE),
        color(1., RED),
    ],
};

const LINEAR: MeterProfile = MeterProfile {
    key: "peak-rms-linear-plus-6",
    label: "Peak/RMS Linear (+6 dBFS)",
    floor_db: -60.,
    ceiling_db: 6.,
    zero_db: 0.,
    major_ticks: &[
        tick(6., "+6"),
        tick(0., "0"),
        tick(-6., "-6"),
        tick(-12., "-12"),
        tick(-18., "-18"),
        tick(-24., "-24"),
        tick(-30., "-30"),
        tick(-40., "-40"),
        tick(-50., "-50"),
        tick(-60., "-60"),
    ],
    minor_ticks: &[3., -3., -9., -15., -21., -36., -45.],
    color_stops: &[
        color(0., GREEN),
        color(48. / 66., GREEN),
        color(57. / 66., YELLOW),
        color(60. / 66., ORANGE),
        color(1., RED),
    ],
};

const K20: MeterProfile = MeterProfile {
    key: "k20-rms-peak",
    label: "K20 (RMS + Peak)",
    floor_db: -60.,
    ceiling_db: 0.,
    zero_db: -20.,
    major_ticks: &[
        tick(0., "+20"),
        tick(-16., "+4"),
        tick(-20., "0"),
        tick(-24., "-4"),
        tick(-30., "-10"),
        tick(-40., "-20"),
        tick(-50., "-30"),
        tick(-60., "-40"),
    ],
    minor_ticks: &[-4., -8., -12., -18., -22.],
    color_stops: &[
        color(0., GREEN),
        color(40. / 60., GREEN),
        color(44. / 60., YELLOW),
        color(1., RED),
    ],
};

const K14: MeterProfile = MeterProfile {
    key: "k14-rms-peak",
    label: "K14 (RMS + Peak)",
    floor_db: -60.,
    ceiling_db: 0.,
    zero_db: -14.,
    major_ticks: &[
        tick(0., "+14"),
        tick(-10., "+4"),
        tick(-14., "0"),
        tick(-18., "-4"),
        tick(-24., "-10"),
        tick(-34., "-20"),
        tick(-44., "-30"),
        tick(-60., "-46"),
    ],
    minor_ticks: &[-2., -6., -12., -16.],
    color_stops: &[
        color(0., GREEN),
        color(46. / 60., GREEN),
        color(50. / 60., YELLOW),
        color(1., RED),
    ],
};

const K12: MeterProfile = MeterProfile {
    key: "k12-rms-peak",
    label: "K12 (RMS + Peak)",
    floor_db: -60.,
    ceiling_db: 0.,
    zero_db: -12.,
    major_ticks: &[
        tick(0., "+12"),
        tick(-8., "+4"),
        tick(-12., "0"),
        tick(-16., "-4"),
        tick(-22., "-10"),
        tick(-32., "-20"),
        tick(-42., "-30"),
        tick(-60., "-48"),
    ],
    minor_ticks: &[-2., -4., -6., -10., -14.],
    color_stops: &[
        color(0., GREEN),
        color(48. / 60., GREEN),
        color(52. / 60., YELLOW),
        color(1., RED),
    ],
};

pub(super) const PROFILES: [&MeterProfile; 5] = [&MIXING, &LINEAR, &K20, &K14, &K12];

pub(super) fn get_profile(key: &str) -> &'static MeterProfile {
    PROFILES
        .into_iter()
        .find(|profile| profile.key == key)
        .unwrap_or(&LINEAR)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Reference {
        key: &'static str,
        zero_db: i32,
        zero_fraction: f32,
        major_db: &'static [i32],
        minor_db: &'static [f32],
        interior_colors: &'static [(f32, u32)],
    }

    // Ordered ruler and gradient data from Electron's meter-profiles.ts.
    const REFERENCES: [Reference; 5] = [
        Reference {
            key: "peak-rms-mixing-plus-6",
            zero_db: 0,
            zero_fraction: 100. / 115.,
            major_db: &[6, 3, 0, -3, -6, -10, -14, -18, -20, -30, -40, -50, -60, -70],
            minor_db: &[
                5., 4., 2., 1., -1., -2., -4., -5., -7., -8., -9., -12., -16.,
            ],
            interior_colors: &[
                (55. / 115., 0x22c55e),
                (92.5 / 115., 0xeab308),
                (100. / 115., 0xf97316),
            ],
        },
        Reference {
            key: "peak-rms-linear-plus-6",
            zero_db: 0,
            zero_fraction: 60. / 66.,
            major_db: &[6, 0, -6, -12, -18, -24, -30, -40, -50, -60],
            minor_db: &[3., -3., -9., -15., -21., -36., -45.],
            interior_colors: &[
                (48. / 66., 0x22c55e),
                (57. / 66., 0xeab308),
                (60. / 66., 0xf97316),
            ],
        },
        Reference {
            key: "k20-rms-peak",
            zero_db: -20,
            zero_fraction: 40. / 60.,
            major_db: &[0, -16, -20, -24, -30, -40, -50, -60],
            minor_db: &[-4., -8., -12., -18., -22.],
            interior_colors: &[(40. / 60., 0x22c55e), (44. / 60., 0xeab308)],
        },
        Reference {
            key: "k14-rms-peak",
            zero_db: -14,
            zero_fraction: 46. / 60.,
            major_db: &[0, -10, -14, -18, -24, -34, -44, -60],
            minor_db: &[-2., -6., -12., -16.],
            interior_colors: &[(46. / 60., 0x22c55e), (50. / 60., 0xeab308)],
        },
        Reference {
            key: "k12-rms-peak",
            zero_db: -12,
            zero_fraction: 48. / 60.,
            major_db: &[0, -8, -12, -16, -22, -32, -42, -60],
            minor_db: &[-2., -4., -6., -10., -14.],
            interior_colors: &[(48. / 60., 0x22c55e), (52. / 60., 0xeab308)],
        },
    ];

    #[test]
    fn profiles_match_electron_calibration() {
        assert_eq!(
            PROFILES.map(|profile| profile.key),
            REFERENCES.map(|reference| reference.key)
        );
        for reference in REFERENCES {
            let key = reference.key;
            let profile = get_profile(key);
            let floor_db = *reference.major_db.last().unwrap() as f32;
            let ceiling_db = reference.major_db[0] as f32;
            assert_eq!(profile.floor_db, floor_db, "{key} floor");
            assert_eq!(profile.ceiling_db, ceiling_db, "{key} ceiling");
            assert_eq!(profile.zero_db, reference.zero_db as f32, "{key} reference");
            assert_eq!(
                profile.db_to_fraction(f32::NEG_INFINITY),
                0.,
                "{key} silence"
            );
            assert_eq!(profile.db_to_fraction(floor_db), 0., "{key} bottom");
            assert_eq!(profile.db_to_fraction(ceiling_db), 1., "{key} top");
            assert_eq!(profile.db_to_fraction(f32::NAN), 0., "{key} NaN");
            assert!(
                (profile.db_to_fraction(profile.zero_db) - reference.zero_fraction).abs() < 1e-6,
                "{key} reference position"
            );

            assert_eq!(
                profile.major_ticks.len(),
                reference.major_db.len(),
                "{key} major ticks"
            );
            for (tick, &db) in profile.major_ticks.iter().zip(reference.major_db) {
                let relative_db = db - reference.zero_db;
                let label = if relative_db > 0 {
                    format!("+{relative_db}")
                } else {
                    relative_db.to_string()
                };
                assert_eq!(
                    (tick.db, tick.label),
                    (db as f32, label.as_str()),
                    "{key} major tick at {db} dBFS"
                );
            }
            assert_eq!(profile.minor_ticks, reference.minor_db, "{key} minor ticks");
            assert!(
                profile.minor_ticks.iter().all(|&db| {
                    let fraction = profile.db_to_fraction(db);
                    fraction > 0. && fraction < 1.
                }),
                "{key} minor tick positions"
            );

            let expected_colors: Vec<_> = [(0., 0x22c55e)]
                .into_iter()
                .chain(reference.interior_colors.iter().copied())
                .chain([(1., 0xef4444)])
                .collect();
            let colors: Vec<_> = profile
                .color_stops
                .iter()
                .map(|stop| (stop.fraction, stop.rgb))
                .collect();
            assert_eq!(colors, expected_colors, "{key} color stops");
        }
        assert_eq!(get_profile("unknown").key, "peak-rms-linear-plus-6");
    }

    #[test]
    fn mixing_scale_expands_the_upper_levels() {
        for (db, units) in [
            (-65., 1.25),
            (-55., 5.),
            (-45., 11.25),
            (-35., 22.5),
            (-25., 40.),
            (-10., 75.),
            (3., 107.5),
        ] {
            assert!((MIXING.db_to_fraction(db) - units / 115.).abs() < 1e-6);
        }
    }
}
