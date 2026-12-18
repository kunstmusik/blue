//! Beat and second conversion following the MIT-licensed TypeScript tempo map
//! in `packages/blue-data/src/time/tempo-map.ts` at revision `d88265794`.

const DEFAULT_BPM: f64 = 60.0;

/// The conversion curve from a tempo point to the next point.
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Curve {
    /// Holds the starting tempo until the next point.
    Constant,
    /// Interpolates seconds per beat linearly over the segment.
    Linear,
}

/// An authored tempo change at a resolved beat position.
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct TempoPoint {
    /// Position in Csound beats (quarter notes).
    pub beat: f64,
    /// Tempo in beats per minute.
    pub bpm: f64,
    /// Curve toward the next point.
    pub curve: Curve,
}

/// An immutable beat-to-second mapping. The default disabled map uses 60 BPM.
#[derive(Clone, Debug, Default)]
pub struct TempoMap {
    enabled: bool,
    segments: Vec<Segment>,
}

#[derive(Clone, Debug)]
struct Segment {
    point: TempoPoint,
    seconds: f64,
    rate_change: Option<f64>,
}

impl Segment {
    fn seconds_at(&self, beat: f64) -> f64 {
        let beats = beat - self.point.beat;
        let seconds = self.seconds + beats * (DEFAULT_BPM / self.point.bpm);
        match self.rate_change {
            Some(rate_change) => seconds + 0.5 * rate_change * beats * beats,
            None => seconds,
        }
    }

    fn beat_at(&self, seconds: f64) -> f64 {
        let elapsed = seconds - self.seconds;
        let beats = match self.rate_change {
            Some(rate_change) => {
                let start_rate = DEFAULT_BPM / self.point.bpm;
                if rate_change == 0.0 {
                    elapsed / start_rate
                } else {
                    // Solve for beats using the quadratic root that avoids subtraction
                    // between nearly equal values on shallow ramps.
                    let discriminant = start_rate * start_rate + 2.0 * rate_change * elapsed;
                    let root = discriminant.clamp(0.0, f64::INFINITY).sqrt();
                    (2.0 * elapsed) / (root + start_rate)
                }
            }
            None => elapsed * (self.point.bpm / DEFAULT_BPM),
        };
        self.point.beat + beats
    }
}

impl TempoMap {
    // Blue's snap grid interpolates BPM directly. Csound playback instead
    // integrates the changing duration of a beat in Segment::seconds_at.
    pub(crate) fn grid_bpm(&self, beat: f64) -> f64 {
        if !self.enabled {
            return DEFAULT_BPM;
        }
        let index = self
            .segments
            .partition_point(|s| s.point.beat <= beat)
            .saturating_sub(1);
        let point = self.segments[index].point;
        if point.curve == Curve::Linear
            && beat > point.beat
            && let Some(next) = self.segments.get(index + 1)
        {
            let t = (beat - point.beat) / (next.point.beat - point.beat);
            return point.bpm + t * (next.point.bpm - point.bpm);
        }
        point.bpm
    }

    /// Builds a conversion map from resolved tempo points.
    ///
    /// Points are sorted by beat. At coincident beats, the last supplied point takes
    /// effect. An empty map uses a single 60 BPM point at beat zero.
    ///
    /// Returns an error for nonfinite values, negative beats, or nonpositive tempos,
    /// including when the map is disabled.
    pub fn new(enabled: bool, mut points: Vec<TempoPoint>) -> Result<Self, &'static str> {
        for point in &points {
            if !point.beat.is_finite() || point.beat < 0.0 {
                return Err("tempo point beat must be finite and nonnegative");
            }
            if !point.bpm.is_finite() || point.bpm <= 0.0 {
                return Err("tempo point BPM must be finite and positive");
            }
        }
        if points.is_empty() {
            points.push(TempoPoint {
                beat: 0.0,
                bpm: DEFAULT_BPM,
                curve: Curve::Constant,
            });
        }
        points.sort_by(|left, right| left.beat.partial_cmp(&right.beat).expect("validated beats"));

        let mut segments = Vec::with_capacity(points.len());
        let mut seconds = 0.0;
        for (index, &point) in points.iter().enumerate() {
            let next = points.get(index + 1);
            let rate_change = match (point.curve, next) {
                (Curve::Linear, Some(next)) if point.bpm != next.bpm && next.beat > point.beat => {
                    Some(
                        (DEFAULT_BPM / next.bpm - DEFAULT_BPM / point.bpm)
                            / (next.beat - point.beat),
                    )
                }
                _ => None,
            };
            let segment = Segment {
                point,
                seconds,
                rate_change,
            };
            if let Some(next) = next.filter(|next| next.beat > point.beat) {
                seconds = segment.seconds_at(next.beat);
            }
            segments.push(segment);
        }
        Ok(Self { enabled, segments })
    }

    /// Converts Csound beats to seconds. The first tempo point anchors zero seconds.
    ///
    /// An enabled map uses the first curve before the first point and the last tempo
    /// after the final point. A disabled map has one second per beat.
    pub fn beats_to_seconds(&self, beats: f64) -> f64 {
        if !self.enabled {
            return beats;
        }
        let index = self
            .segments
            .partition_point(|segment| segment.point.beat <= beats)
            .saturating_sub(1);
        self.segments[index].seconds_at(beats)
    }

    /// Converts seconds to Csound beats. Zero seconds selects the starting beat.
    ///
    /// An enabled map uses the first curve before the first point and the last tempo
    /// after the final point. A disabled map has one beat per second.
    pub fn seconds_to_beats(&self, seconds: f64) -> f64 {
        if !self.enabled {
            return seconds;
        }
        let index = self
            .segments
            .partition_point(|segment| segment.seconds <= seconds)
            .saturating_sub(1);
        self.segments[index].beat_at(seconds)
    }
}

#[cfg(test)]
mod tests {
    use super::{Curve, TempoMap, TempoPoint};

    fn point(beat: f64, bpm: f64, curve: Curve) -> TempoPoint {
        TempoPoint { beat, bpm, curve }
    }

    fn assert_mapping(map: &TempoMap, cases: &[(f64, f64)]) {
        for &(beats, seconds) in cases {
            let actual_seconds = map.beats_to_seconds(beats);
            assert!(
                (actual_seconds - seconds).abs() < 1e-12,
                "{beats} beats converted to {actual_seconds} seconds, expected {seconds}"
            );
            let actual_beats = map.seconds_to_beats(seconds);
            assert!(
                (actual_beats - beats).abs() < 1e-12,
                "{seconds} seconds converted to {actual_beats} beats, expected {beats}"
            );
        }
    }

    #[test]
    fn defaults_and_disabled_points_use_sixty_bpm() {
        let disabled = TempoMap::new(false, vec![point(0.0, 120.0, Curve::Linear)]).unwrap();
        let empty = TempoMap::new(true, vec![]).unwrap();
        for map in [TempoMap::default(), disabled, empty] {
            assert_mapping(&map, &[(-2.0, -2.0), (0.0, 0.0), (4.5, 4.5)]);
        }
    }

    #[test]
    fn sorted_curves_meet_at_boundaries_and_finish_at_constant_tempo() {
        let map = TempoMap::new(
            true,
            vec![
                point(8.0, 120.0, Curve::Linear),
                point(0.0, 60.0, Curve::Linear),
                point(12.0, 60.0, Curve::Linear),
                point(4.0, 120.0, Curve::Constant),
            ],
        )
        .unwrap();
        assert_mapping(
            &map,
            &[
                (0.0, 0.0),
                (2.0, 1.75),
                (4.0, 3.0),
                (6.0, 4.0),
                (8.0, 5.0),
                (10.0, 6.25),
                (12.0, 8.0),
                (14.0, 10.0),
            ],
        );
    }

    #[test]
    fn first_beat_anchors_zero_seconds_and_extrapolates_its_curve() {
        let ramp = TempoMap::new(
            true,
            vec![
                point(2.0, 60.0, Curve::Linear),
                point(6.0, 120.0, Curve::Constant),
            ],
        )
        .unwrap();
        assert_mapping(&ramp, &[(0.0, -2.25), (2.0, 0.0), (6.0, 3.0)]);
        let single = TempoMap::new(true, vec![point(2.0, 120.0, Curve::Linear)]).unwrap();
        assert_mapping(&single, &[(0.0, -1.0), (2.0, 0.0), (6.5, 2.25)]);
    }

    #[test]
    fn coincident_points_use_the_last_one_at_the_boundary() {
        let map = TempoMap::new(
            true,
            vec![
                point(0.0, 60.0, Curve::Constant),
                point(4.0, 90.0, Curve::Linear),
                point(4.0, 120.0, Curve::Constant),
            ],
        )
        .unwrap();
        assert_mapping(&map, &[(3.0, 3.0), (4.0, 4.0), (6.0, 5.0)]);
    }

    #[test]
    fn flat_and_shallow_linear_curves_are_invertible() {
        for end_bpm in [120.0, 120.000001] {
            let map = TempoMap::new(
                true,
                vec![
                    point(0.0, 120.0, Curve::Linear),
                    point(1000.0, end_bpm, Curve::Constant),
                ],
            )
            .unwrap();
            let seconds = 60.06;
            let beats = map.seconds_to_beats(seconds);
            assert!((map.beats_to_seconds(beats) - seconds).abs() < 1e-12);
        }
    }

    #[test]
    fn rejects_invalid_beats_and_tempos() {
        for invalid in [-1.0, f64::NAN, f64::INFINITY] {
            assert!(TempoMap::new(true, vec![point(invalid, 60.0, Curve::Constant)]).is_err());
            assert!(TempoMap::new(true, vec![point(0.0, invalid, Curve::Constant)]).is_err());
        }
        assert!(TempoMap::new(false, vec![point(0.0, 0.0, Curve::Constant)]).is_err());
    }
}
