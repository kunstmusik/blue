//! Audio references and processing settings. Loading is independent of audio I/O.
mod editing;
mod preview;
mod settings;
use super::{
    coordinate,
    xml::{Element, Result, Writer, double},
};
use crate::time::TimeValue;
pub(super) use editing::AudioClipAction;
pub use editing::{AudioClipEdit, AudioClipPatch};
pub use settings::AudioClipSpeedMode;
use settings::{Excerpt, Processing};

/// Authored source geometry for a placed audio recording.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioClipMediaView {
    pub path: String,
    pub source_start_seconds: f64,
    pub source_end_seconds: Option<f64>,
    pub synchronized: bool,
    pub speed_mode: AudioClipSpeedMode,
    pub source_bpm: Option<f64>,
    pub reverse: bool,
    pub looping: bool,
    pub fade_in_seconds: f64,
    pub fade_out_seconds: f64,
}

#[derive(Retained, Clone, Debug, PartialEq)]
pub(super) struct AudioClip {
    name: String,
    file: String,
    channels: i64,
    audio_duration: f64,
    file_start: f64,
    start: TimeValue,
    duration: TimeValue,
    excerpt: Option<Excerpt>,
    processing: Processing,
    fade_in: f64,
    fade_out: f64,
    in_type: &'static str,
    out_type: &'static str,
    looping: bool,
    color: i32,
}

fn nonnegative(node: &Element) -> Result<f64> {
    let value = node.number()?;
    if value < 0.0 {
        return Err(node.issue(
            "value",
            None,
            Some(node.text()?),
            "Audio durations and fades must be nonnegative.",
            "Supply a nonnegative value.",
        ));
    }
    Ok(value)
}

fn placement(node: &Element, duration: bool) -> Result<TimeValue> {
    let (new, old, label) = if duration {
        ("subjectiveDuration", "duration", "duration")
    } else {
        ("startTime", "start", "start")
    };
    let scalar = |n: &Element| if duration { nonnegative(n) } else { n.number() };
    let current = match node.one(new) {
        Some(n) if n.attr("type") == Some("beats") => {
            n.validate(&["type"], &[], &[], true)?;
            let beats = n.parse_number(&n.content, "#text")?;
            if duration && beats < 0.0 {
                return Err(n.issue(
                    "value",
                    None,
                    Some(&n.content),
                    "Audio duration must be nonnegative.",
                    "Supply a nonnegative duration.",
                ));
            }
            Some(TimeValue::Beats(beats))
        }
        Some(n) if n.attr("type").is_some() => Some(coordinate::read(n, duration)?),
        Some(n) => Some(TimeValue::Beats(scalar(n)?)),
        None => None,
    };
    if let Some(n) = node.one(old) {
        let value = TimeValue::Beats(scalar(n)?);
        if current.is_some_and(|v| v != value) {
            return Err(n.issue(
                "conflict",
                None,
                None,
                &format!("Audio {label} aliases disagree."),
                &format!("Make both {label} forms agree."),
            ));
        }
        return Ok(value);
    }
    Ok(current.unwrap_or(TimeValue::Beats(0.0)))
}

fn envelope(node: Option<&Element>) -> Result<&'static str> {
    let Some(node) = node else {
        return Ok("Linear");
    };
    Ok(match node.text()? {
        "Linear" | "LINEAR" => "Linear",
        "Constant Power" | "CONSTANT_POWER" => "Constant Power",
        "Symmetric" | "S-Curve" | "S_CURVE" => "S-Curve",
        "Fast" | "FAST" => "Fast",
        "Slow" | "SLOW" => "Slow",
        raw => {
            return Err(node.issue(
                "value",
                None,
                Some(raw),
                "Unknown audio fade type.",
                "Choose a supported fade envelope.",
            ));
        }
    })
}

impl AudioClip {
    pub(super) fn read(node: &Element) -> Result<Self> {
        node.shape(
            &[],
            &[
                "name",
                "audioFile",
                "numChannels",
                "audioDuration",
                "fileStart",
                "startTime",
                "start",
                "subjectiveDuration",
                "duration",
                "fadeIn",
                "fadeInType",
                "fadeOut",
                "fadeOutType",
                "looping",
                "backgroundColor",
                "audioTiming",
                "audioProcessing",
            ],
            &[],
        )?;
        let amount = |name| {
            node.one(name)
                .map(nonnegative)
                .transpose()
                .map(Option::unwrap_or_default)
        };
        let file_start = amount("fileStart")?;
        let mut duration = placement(node, true)?;
        let fade_in = amount("fadeIn")?;
        let fade_out = amount("fadeOut")?;
        let excerpt = node
            .one("audioTiming")
            .map(|t| Excerpt::read(t, file_start, &mut duration, fade_in + fade_out))
            .transpose()?;
        Ok(Self {
            name: node.string_or("name", "")?,
            file: node.string_or("audioFile", "")?,
            channels: node
                .one("numChannels")
                .map(|n| n.integer(0, i32::MAX.into()))
                .transpose()?
                .unwrap_or_default(),
            audio_duration: amount("audioDuration")?,
            file_start,
            start: placement(node, false)?,
            duration,
            excerpt,
            processing: node
                .one("audioProcessing")
                .map(Processing::read)
                .transpose()?
                .unwrap_or_default(),
            fade_in,
            fade_out,
            in_type: envelope(node.one("fadeInType"))?,
            out_type: envelope(node.one("fadeOutType"))?,
            looping: node.bool_or("looping", true)?,
            color: node
                .one("backgroundColor")
                .map(|n| n.integer(i32::MIN.into(), u32::MAX.into()))
                .transpose()?
                .unwrap_or(0x404040) as i32,
        })
    }
    pub(super) fn name(&self) -> &str {
        &self.name
    }
    pub(super) fn color(&self) -> i32 {
        self.color
    }
    pub(super) fn swap_clip_name(&mut self, value: String) -> String {
        std::mem::replace(&mut self.name, value)
    }
    pub(super) fn swap_clip_color(&mut self, value: i32) -> i32 {
        std::mem::replace(&mut self.color, value)
    }
    pub(super) fn file(&self) -> &str {
        &self.file
    }
    pub(super) fn recording_duration_seconds(&self) -> Option<f64> {
        (self.audio_duration > 0.).then_some(self.audio_duration)
    }

    pub(super) fn media_view(&self) -> AudioClipMediaView {
        AudioClipMediaView {
            path: self.file.clone(),
            source_start_seconds: self.file_start,
            source_end_seconds: self.excerpt.as_ref().map(Excerpt::source_end_seconds),
            synchronized: self.excerpt.as_ref().is_some_and(Excerpt::synchronized),
            speed_mode: self.speed_mode(),
            source_bpm: self.excerpt.as_ref().and_then(Excerpt::bpm),
            reverse: self.processing.reverse(),
            looping: self.looping,
            fade_in_seconds: self.fade_in,
            fade_out_seconds: self.fade_out,
        }
    }

    pub(super) fn bounds(
        &self,
        context: &crate::time::TimeContext,
    ) -> std::result::Result<(f64, f64), &'static str> {
        self.track_bounds(context, None)
    }

    pub(super) fn track_bounds(
        &self,
        context: &crate::time::TimeContext,
        playback: Option<&crate::time::TempoMap>,
    ) -> std::result::Result<(f64, f64), &'static str> {
        use crate::time::{TimeDuration, TimeInput, TimePosition};
        let start = context.resolve(TimeInput::Position(TimePosition(self.start)), None)?;
        if let Some(seconds) = self.original_excerpt_seconds() {
            if let Some(map) = playback {
                let end = map.seconds_to_beats(map.beats_to_seconds(start.beats) + seconds);
                if !end.is_finite() || end <= start.beats {
                    return Err("Invalid audio playback span");
                }
                return Ok((start.beats, end - start.beats));
            }
            let end = context.resolve(
                TimeInput::Position(TimePosition(TimeValue::Seconds(start.seconds + seconds))),
                None,
            )?;
            return Ok((start.beats, end.beats - start.beats));
        }
        let length = context.resolve(TimeInput::Duration(TimeDuration(self.duration)), None)?;
        Ok((start.beats, length.beats))
    }
    pub(super) fn authored_placement(&self) -> (TimeValue, TimeValue) {
        (self.start, self.duration)
    }

    pub(super) fn set_clip_start(&mut self, beat: f64) {
        self.start = TimeValue::Beats(beat);
    }

    pub(super) fn original_excerpt_seconds(&self) -> Option<f64> {
        self.excerpt.as_ref()?.original_length(self.file_start)
    }

    pub(super) fn cut_clip_prefix(&mut self, beats: f64, elapsed_seconds: f64) -> bool {
        if self.fade_in != 0.
            || self.fade_out != 0.
            || self.file_start < 0.
            || self.audio_duration < 0.
        {
            return false;
        }
        if let Some(excerpt) = &mut self.excerpt {
            let Some((start, duration)) = excerpt.cut_prefix(
                self.file_start,
                beats,
                elapsed_seconds,
                self.processing.reverse(),
            ) else {
                return false;
            };
            self.file_start = start;
            self.duration = duration;
        } else {
            self.duration = TimeValue::Beats(beats);
        }
        true
    }

    pub(super) fn set_placement(&mut self, start: TimeValue, duration: TimeValue) {
        self.start = start;
        self.duration = duration;
    }

    pub(super) fn normalize_placement_duration(&self, duration: TimeValue) -> Option<TimeValue> {
        match &self.excerpt {
            Some(excerpt) => excerpt.match_duration(self.file_start, duration),
            None => Some(duration),
        }
    }

    pub(super) fn write(&self, w: &mut Writer) {
        w.open("audioClip", &[]);
        w.leaf("name", &self.name);
        w.leaf("audioFile", &self.file);
        w.leaf("numChannels", self.channels);
        w.leaf("audioDuration", double(self.audio_duration));
        w.leaf("fileStart", double(self.file_start));
        coordinate::write(w, "startTime", self.start, false);
        coordinate::write(w, "subjectiveDuration", self.duration, true);
        if let Some(t) = &self.excerpt {
            t.write(w)
        }
        self.processing.write(w);
        w.leaf("fadeIn", double(self.fade_in));
        w.leaf("fadeInType", self.in_type);
        w.leaf("fadeOut", double(self.fade_out));
        w.leaf("fadeOutType", self.out_type);
        w.leaf("looping", self.looping);
        w.leaf("backgroundColor", self.color);
        w.close("audioClip");
    }
}

/// Source settings supported by the ordinary Track streaming reader.
pub(super) struct SimpleTrackAudio<'a> {
    pub name: &'a str,
    pub channels: i64,
    pub offset: f64,
    pub looping: bool,
}

#[derive(Clone, Copy)]
pub(super) struct TrackFades {
    pub fade_in: f64,
    pub fade_out: f64,
    pub in_type: &'static str,
    pub out_type: &'static str,
}

pub(super) struct BoundedTrackAudio<'a> {
    pub source: SimpleTrackAudio<'a>,
    pub source_end: Option<f64>,
    pub fades: TrackFades,
}

impl AudioClip {
    pub(super) fn speed_mode(&self) -> AudioClipSpeedMode {
        self.excerpt
            .as_ref()
            .map_or(AudioClipSpeedMode::Original, Excerpt::mode)
    }

    pub(super) fn bounded_source(&self) -> Option<BoundedTrackAudio<'_>> {
        if self.processing != Processing::default() {
            return None;
        }
        Some(BoundedTrackAudio {
            source: SimpleTrackAudio {
                name: &self.name,
                channels: self.channels,
                offset: self.file_start,
                looping: self.excerpt.is_none() && self.looping,
            },
            source_end: self.excerpt.as_ref().map(Excerpt::source_end_seconds),
            fades: TrackFades {
                fade_in: self.fade_in,
                fade_out: self.fade_out,
                in_type: self.in_type,
                out_type: self.out_type,
            },
        })
    }
}
