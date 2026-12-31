use super::{Element, Result, TimeValue, Writer};
use crate::project::xml::number;

/// How a bounded source passage traverses project time.
#[derive(Retained, Clone, Copy, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AudioClipSpeedMode {
    Original,
    Sync,
    Repitch,
}

impl AudioClipSpeedMode {
    fn as_xml(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Sync => "sync",
            Self::Repitch => "repitch",
        }
    }

    fn read_xml(value: &str) -> Option<Self> {
        match value {
            "original" => Some(Self::Original),
            "sync" => Some(Self::Sync),
            "repitch" => Some(Self::Repitch),
            _ => None,
        }
    }
}

pub(super) enum Calibration {
    Retain,
    Beats(f64),
    Bpm(f64),
}

#[derive(Retained, Clone, Debug, PartialEq)]
pub(super) struct Excerpt {
    mode: AudioClipSpeedMode,
    end: f64,
    bpm: Option<f64>,
}

impl Excerpt {
    pub(super) fn original(end: f64) -> Self {
        Self {
            mode: AudioClipSpeedMode::Original,
            end,
            bpm: None,
        }
    }

    pub(super) fn source_delta(&self, beats: f64, seconds: f64) -> f64 {
        if self.synchronized() {
            beats * (60. / self.bpm.expect("validated source tempo"))
        } else {
            seconds
        }
    }

    pub(super) fn set_source_end(&mut self, start: f64, end: f64) -> TimeValue {
        self.end = end;
        let length = end - start;
        if self.synchronized() {
            TimeValue::Beats(length * (self.bpm.expect("validated source tempo") / 60.))
        } else {
            TimeValue::Seconds(length)
        }
    }

    pub(super) fn read(
        node: &Element,
        start: f64,
        duration: &mut TimeValue,
        fades: f64,
    ) -> Result<Self> {
        node.shape(&["version", "mode", "endSeconds", "sourceBpm"], &[], &[])?;
        let fail = |member, msg| {
            node.issue(
                "value",
                Some(member),
                None,
                msg,
                "Correct the AudioClip excerpt settings before reopening the resource.",
            )
        };
        if node.attr("version") != Some("1") {
            return Err(fail(
                "@version",
                "Unsupported or missing AudioClip timing version.",
            ));
        }
        let Some(mode) = node.attr("mode").and_then(AudioClipSpeedMode::read_xml) else {
            return Err(fail(
                "@mode",
                "AudioClip mode must be original, sync, or repitch.",
            ));
        };
        let end = node.parse_number(node.attr("endSeconds").unwrap_or(""), "@endSeconds")?;
        let bpm = node
            .attr("sourceBpm")
            .map(|_| node.attr_number("sourceBpm"))
            .transpose()?;
        if bpm.map_or(mode != AudioClipSpeedMode::Original, |b| b <= 0.0) {
            return Err(fail(
                "@sourceBpm",
                "Source BPM must be positive and is required for Sync and Re-Pitch.",
            ));
        }
        let seconds = end - start;
        if seconds <= 0.0 {
            return Err(fail(
                "@endSeconds",
                "Source end must be later than fileStart.",
            ));
        }
        let excerpt = Self { mode, end, bpm };
        let Some(derived) = excerpt.match_duration(start, *duration) else {
            return Err(fail(
                "subjectiveDuration",
                "Subjective duration must match the derived excerpt duration and unit.",
            ));
        };
        if let TimeValue::Seconds(value) = derived
            && fades > value + duration_tolerance(value)
        {
            return Err(fail(
                "subjectiveDuration",
                "The fades must be nonnegative and fit within the AudioClip pass.",
            ));
        }
        *duration = derived;
        Ok(excerpt)
    }

    pub(super) fn match_duration(&self, start: f64, proposed: TimeValue) -> Option<TimeValue> {
        let seconds = self.end - start;
        let (value, actual, derived) = match proposed {
            TimeValue::Seconds(actual) if self.mode == AudioClipSpeedMode::Original => {
                (seconds, actual, TimeValue::Seconds(seconds))
            }
            TimeValue::Beats(actual) if self.mode != AudioClipSpeedMode::Original => {
                let beats = seconds * (self.bpm? / 60.);
                (beats, actual, TimeValue::Beats(beats))
            }
            _ => return None,
        };
        (value.is_finite() && value > 0. && (actual - value).abs() <= duration_tolerance(value))
            .then_some(derived)
    }

    pub(super) fn bpm(&self) -> Option<f64> {
        self.bpm
    }

    pub(super) fn mode(&self) -> AudioClipSpeedMode {
        self.mode
    }

    pub(super) fn set_mode(
        &mut self,
        start: f64,
        mode: AudioClipSpeedMode,
        calibration: Calibration,
    ) -> Option<TimeValue> {
        let length = self.end - start;
        if !length.is_finite() || length <= 0. {
            return None;
        }
        let bpm = match calibration {
            Calibration::Retain => self.bpm,
            Calibration::Bpm(bpm) => Some(bpm),
            Calibration::Beats(beats) => {
                if !beats.is_finite() || beats <= 0. {
                    return None;
                }
                // Reapplying the displayed duration must preserve the calibration.
                Some(
                    self.bpm
                        .filter(|bpm| {
                            let calibrated = length * (bpm / 60.);
                            calibrated.is_finite()
                                && calibrated > 0.
                                && calibrated.to_bits().abs_diff(beats.to_bits()) <= 4
                        })
                        .unwrap_or_else(|| (beats / length) * 60.),
                )
            }
        };
        if bpm.is_some_and(|bpm| !bpm.is_finite() || bpm <= 0.) {
            return None;
        }
        let duration = if mode == AudioClipSpeedMode::Original {
            TimeValue::Seconds(length)
        } else {
            let calibrated = length * (bpm? / 60.);
            if !calibrated.is_finite() || calibrated <= 0. {
                return None;
            }
            TimeValue::Beats(calibrated)
        };
        self.mode = mode;
        self.bpm = bpm;
        Some(duration)
    }

    pub(super) fn source_end_seconds(&self) -> f64 {
        self.end
    }

    pub(super) fn synchronized(&self) -> bool {
        self.mode != AudioClipSpeedMode::Original
    }

    pub(super) fn original_length(&self, start: f64) -> Option<f64> {
        (self.mode == AudioClipSpeedMode::Original).then_some(self.end - start)
    }

    pub(super) fn cut_prefix(
        &mut self,
        start: f64,
        beats: f64,
        elapsed_seconds: f64,
        reverse: bool,
    ) -> Option<(f64, TimeValue)> {
        let seconds = match self.bpm {
            Some(bpm) if self.mode != AudioClipSpeedMode::Original => beats * (60. / bpm),
            _ => elapsed_seconds,
        };
        let (from, through) = if reverse {
            (self.end - seconds, self.end)
        } else {
            (start, start + seconds)
        };
        if !from.is_finite()
            || !through.is_finite()
            || from < start
            || through > self.end
            || through <= from
        {
            return None;
        }
        let length = through - from;
        let duration = if self.mode == AudioClipSpeedMode::Original {
            TimeValue::Seconds(length)
        } else {
            let beats_for_source = length * (self.bpm? / 60.);
            if (beats_for_source - beats).abs() > beats * f64::EPSILON.sqrt() {
                return None;
            }
            TimeValue::Beats(beats_for_source)
        };
        self.end = through;
        Some((from, duration))
    }

    pub(super) fn write(&self, w: &mut Writer) {
        let end = number(self.end);
        let mut attrs = vec![
            ("version", "1"),
            ("mode", self.mode.as_xml()),
            ("endSeconds", &end),
        ];
        let bpm = self.bpm.map(number);
        if let Some(b) = &bpm {
            attrs.push(("sourceBpm", b))
        }
        w.empty("audioTiming", &attrs);
    }
}

pub(super) fn duration_tolerance(value: f64) -> f64 {
    1e-9_f64.max(8.0 * f64::EPSILON * value)
}

#[derive(Retained, Clone, Debug, Default, PartialEq)]
pub(super) struct Processing {
    gain: f64,
    transpose: f64,
    detune: f64,
    reverse: bool,
    invert: bool,
    mode: Option<String>,
}
impl Processing {
    pub(super) fn reverse(&self) -> bool {
        self.reverse
    }

    pub(super) fn read(node: &Element) -> Result<Self> {
        node.shape(
            &[
                "version",
                "gainDb",
                "transpose",
                "detune",
                "reverse",
                "invertPolarity",
                "channelMode",
            ],
            &[],
            &[],
        )?;
        let fail = |member: &str, value: Option<&str>, msg: &str| {
            node.issue(
                "value",
                Some(member),
                value,
                msg,
                "Correct the AudioClip processing settings before reopening the resource.",
            )
        };
        if node.attr("version") != Some("1") {
            return Err(fail(
                "@version",
                node.attr("version"),
                "Unsupported or missing AudioClip processing version.",
            ));
        }
        let flag = |attr| match node.attr(attr) {
            None | Some("false") => Ok(false),
            Some("true") => Ok(true),
            value => Err(fail(
                &format!("@{attr}"),
                value,
                &format!("AudioClip {attr} must be true or false."),
            )),
        };
        let amount = |attr| {
            node.attr(attr)
                .map(|_| node.attr_number(attr))
                .transpose()
                .map(Option::unwrap_or_default)
        };
        let gain = amount("gainDb")?;
        let transpose = amount("transpose")?;
        let detune = amount("detune")?;
        if !(-48.0..=24.0).contains(&gain) {
            return Err(fail(
                "audioProcessing",
                None,
                "Gain must be between -48 and 24 dB.",
            ));
        }
        if !(-48.0..=48.0).contains(&transpose) || transpose.fract() != 0.0 {
            return Err(fail(
                "audioProcessing",
                None,
                "Transpose must be an integer between -48 and 48 semitones.",
            ));
        }
        if !(-100.0..=100.0).contains(&detune) {
            return Err(fail(
                "audioProcessing",
                None,
                "Detune must be between -100 and 100 cents.",
            ));
        }
        let mode = match node.attr("channelMode") {
            None | Some("stereo") => None,
            Some(value @ ("mono" | "left" | "right" | "swap")) => Some(value.to_owned()),
            value => {
                return Err(fail(
                    "@channelMode",
                    value,
                    "Unsupported AudioClip channel mode.",
                ));
            }
        };
        Ok(Self {
            gain,
            transpose,
            detune,
            reverse: flag("reverse")?,
            invert: flag("invertPolarity")?,
            mode,
        })
    }
    pub(super) fn write(&self, w: &mut Writer) {
        let values = [
            ("gainDb", self.gain),
            ("transpose", self.transpose),
            ("detune", self.detune),
        ]
        .map(|(k, v)| (k, number(v)));
        let mut attrs = vec![("version", "1")];
        for (key, v) in &values {
            if v != "0" {
                attrs.push((*key, v));
            }
        }
        if self.reverse {
            attrs.push(("reverse", "true"))
        }
        if self.invert {
            attrs.push(("invertPolarity", "true"))
        }
        if let Some(mode) = &self.mode {
            attrs.push(("channelMode", mode))
        }
        if attrs.len() > 1 {
            w.empty("audioProcessing", &attrs)
        }
    }
}
