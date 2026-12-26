//! Csound beats, musical time and elapsed time. One beat is one quarter note.
//! Position indices start at one. Durations count from zero in the first meter.
mod meter;
pub(crate) mod smpte;
mod tempo;

pub(crate) use meter::MeterMap;
pub use meter::{MeterChange, MusicalPosition};
use serde::{Deserialize, Serialize};
pub use smpte::format_smpte;
pub(crate) use smpte::{parse_smpte, snap_smpte_frame_seconds};
pub use tempo::{Curve, TempoMap, TempoPoint};

const MAX_FRAME: i64 = (1_i64 << 53) - 1;
const PPQ: f64 = 960.0;

pub(crate) enum SnapMode {
    Nearest,
    Floor,
}

/// Inputs to an immutable conversion context. Defaults to 44.1 kHz, 4/4 and
/// disabled tempo (one beat per second). Later changes at the same bar win.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct TimeSettings {
    pub sample_rate: u32,
    pub enabled: bool,
    pub points: Vec<TempoPoint>,
    pub meters: Vec<MeterChange>,
}

impl Default for TimeSettings {
    fn default() -> Self {
        Self {
            sample_rate: 44100,
            enabled: false,
            points: vec![],
            meters: vec![],
        }
    }
}

/// A coordinate in the authored time base. Musical tuples are (bar, beat,
/// ticks), (bar, beat, sixteenth, ticks) or (bar, beat, hundredths).
/// Time uses (hours, minutes, seconds, milliseconds). Frame counts audio samples.
#[derive(Retained, Clone, Copy, Debug, Deserialize, PartialEq)]
pub enum TimeValue {
    Beats(f64),
    Bbt(u32, u32, u32),
    Bbst(u32, u32, u32, u32),
    Bbf(u32, u32, u32),
    Time(u32, u32, u32, u32),
    Seconds(f64),
    Frame(u64),
}

/// A timeline coordinate. Signed beat offsets are supported.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct TimePosition(pub TimeValue);

/// A nonnegative span measured from the start of the timeline.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct TimeDuration(pub TimeValue);

/// Tagged input for callers that handle both positions and durations.
#[derive(Clone, Copy, Debug, Deserialize)]
pub enum TimeInput {
    Position(TimePosition),
    Duration(TimeDuration),
}

impl TimeInput {
    fn value(self) -> TimeValue {
        match self {
            Self::Position(TimePosition(value)) | Self::Duration(TimeDuration(value)) => value,
        }
    }
}

#[derive(Debug, Serialize, PartialEq)]
pub struct ResolvedTime {
    pub beats: f64,
    pub seconds: f64,
    /// Nearest audio frame. Half frames round toward positive infinity.
    pub frames: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub smpte: Option<String>,
}

/// Validated, reusable timing maps. No host state is consulted during conversion.
#[derive(Retained, Debug)]
pub struct TimeContext {
    pub(crate) sample_rate: f64,
    meters: meter::MeterMap,
    pub(crate) tempo: TempoMap,
}

impl TimeContext {
    /// Rejects zero sample rates, invalid meters and invalid tempo coordinates.
    pub fn new(settings: TimeSettings) -> Result<Self, &'static str> {
        if settings.sample_rate == 0 {
            return Err("sample rate must be positive");
        }
        Ok(Self {
            sample_rate: f64::from(settings.sample_rate),
            meters: meter::MeterMap::new(settings.meters)?,
            tempo: TempoMap::new(settings.enabled, settings.points)?,
        })
    }

    /// This context's meters and sample rate on one constant tempo.
    pub(crate) fn with_constant_tempo(&self, bpm: f64) -> Result<Self, &'static str> {
        Ok(Self {
            sample_rate: self.sample_rate,
            meters: self.meters.clone(),
            tempo: TempoMap::new(
                true,
                vec![TempoPoint {
                    beat: 0.,
                    bpm,
                    curve: Curve::Constant,
                }],
            )?,
        })
    }

    /// Elapsed seconds on this context's authored project tempo map.
    pub fn seconds_at_beat(&self, beat: f64) -> f64 {
        self.tempo.beats_to_seconds(beat)
    }

    pub(crate) fn meter_starts(&self) -> &[(MeterChange, f64)] {
        self.meters.entries()
    }

    pub(crate) fn snap_to_meter(&self, beat: f64, subdivision: Option<f64>, mode: SnapMode) -> f64 {
        self.meters.snap(beat, subdivision, mode)
    }

    /// Formats a nonnegative beat position in the active meter. Rounding
    /// carries across beats and measures. Bars must fit into u32.
    pub fn musical_position(&self, beats: f64) -> Result<MusicalPosition, &'static str> {
        self.meters.at_beat(beats)
    }

    /// Resolves all three coordinates and optionally a label (see [format_smpte]).
    /// Rejects invalid subdivisions, nonfinite coordinates and audio frames
    /// outside JavaScript's safe integer range, even on native targets.
    pub fn resolve(
        &self,
        input: TimeInput,
        rate: Option<&str>,
    ) -> Result<ResolvedTime, &'static str> {
        let from_beats = |beats| (beats, self.tempo.beats_to_seconds(beats));
        let from_seconds = |seconds| (self.tempo.seconds_to_beats(seconds), seconds);
        let (beats, seconds) = match input.value() {
            TimeValue::Beats(n) => {
                if matches!(input, TimeInput::Duration(_)) && n < 0.0 {
                    return Err("negative duration");
                }
                from_beats(n)
            }
            TimeValue::Bbt(..) | TimeValue::Bbst(..) | TimeValue::Bbf(..) => {
                from_beats(self.meters.musical_beats(input)?)
            }
            TimeValue::Time(h, m, s, ms) => {
                if m >= 60 || s >= 60 || ms >= 1000 {
                    return Err("invalid clock fields");
                }
                from_seconds(f64::from(h) * 3600.0 + f64::from(m * 60 + s) + f64::from(ms) / 1000.0)
            }
            TimeValue::Seconds(n) => {
                if n < 0.0 {
                    return Err("negative seconds");
                }
                from_seconds(n)
            }
            TimeValue::Frame(n) => {
                if n > MAX_FRAME as u64 {
                    return Err("unsafe frame index");
                }
                from_seconds(n as f64 / self.sample_rate)
            }
        };
        if !beats.is_finite() || !seconds.is_finite() {
            return Err("non-finite time");
        }
        let frames = seconds * self.sample_rate;
        if frames.abs() > MAX_FRAME as f64 {
            return Err("unsafe frame index");
        }
        // JS Math.round differs from f64::round for negative ties. Adding 0.5
        // before flooring also misrounds the float immediately below a tie.
        let frames = if frames.fract() == -0.5 {
            frames.ceil()
        } else {
            frames.round()
        };
        let smpte = rate.map(|r| format_smpte(seconds, r)).transpose()?;
        Ok(ResolvedTime {
            beats,
            seconds,
            frames: frames as i64,
            smpte,
        })
    }
}

impl MeterMap {
    /// Resolve a musical coordinate without requiring tempo, sample rate or a safe frame index.
    pub(crate) fn musical_beats(&self, input: TimeInput) -> Result<f64, &'static str> {
        let musical = |bar, beat, fraction| match input {
            TimeInput::Position(_) => self.position(bar, beat, fraction),
            TimeInput::Duration(_) => Ok(self.duration(bar, beat, fraction)),
        };
        match input.value() {
            TimeValue::Bbt(bar, beat, ticks) => musical(bar, beat, f64::from(ticks) / PPQ),
            TimeValue::Bbst(bar, beat, sixteenth, ticks) => {
                let first = u32::from(matches!(input, TimeInput::Position(_)));
                if !(first..first + 4).contains(&sixteenth) {
                    return Err("invalid sixteenth");
                }
                let total = f64::from(sixteenth - first) * (PPQ / 4.0) + f64::from(ticks);
                musical(bar, beat, total / PPQ)
            }
            TimeValue::Bbf(bar, beat, fraction) => {
                if fraction >= 100 {
                    return Err("hundredths must be below 100");
                }
                musical(bar, beat, f64::from(fraction) / 100.0)
            }
            _ => Err("expected a musical coordinate"),
        }
    }
}
