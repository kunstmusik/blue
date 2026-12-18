use super::{ProjectDocument, timing::TimeState};
use crate::time::{Curve, TempoMap, TempoPoint, TimeContext, TimeInput, TimePosition};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderRange {
    pub start: f64,
    /// -1 leaves the end open.
    pub end: f64,
    pub looping: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TransportPatch {
    pub document: String,
    pub revision: u32,
    pub range: RenderRange,
}

// Serde also accepts positional arrays for derived structs. A transport
// mutation must name every field, including those inside the range.
fn object<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Named<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Named<T> {
        type Value = T;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a transport object with named fields")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(self, map: M) -> Result<T, M::Error> {
            T::deserialize(serde::de::value::MapAccessDeserializer::new(map))
        }
    }
    d.deserialize_map(Named(std::marker::PhantomData))
}

impl<'de> Deserialize<'de> for TransportPatch {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            document: String,
            revision: u32,
            #[serde(deserialize_with = "object")]
            range: RenderRange,
        }
        let Fields {
            document,
            revision,
            range,
        } = object(d)?;
        Ok(Self {
            document,
            revision,
            range,
        })
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Transport {
    pub patch: TransportPatch,
    pub markers: Vec<(String, f64)>,
    #[serde(rename = "scoreEnd")]
    pub score_end: f64,
    #[serde(skip)]
    render_clock: Option<TempoMap>,
    #[serde(skip)]
    relative_tempo: bool,
    #[serde(skip)]
    context: Arc<TimeContext>,
    #[serde(skip)]
    state: TimeState,
    #[serde(skip)]
    display_sample_rate: f64,
}

impl Transport {
    /// Primary and secondary ruler units in display order.
    pub fn ruler_formats(&self) -> [&'static str; 2] {
        self.state.displays()
    }

    pub fn sample_rate(&self) -> f64 {
        self.display_sample_rate
    }

    pub fn smpte_at(&self, seconds: f64) -> Option<String> {
        crate::time::format_smpte(seconds, &self.state.smpte_rate()).ok()
    }

    pub fn musical_position(&self, beat: f64) -> Option<crate::time::MusicalPosition> {
        self.context.musical_position(beat).ok()
    }

    /// Project ruler time excludes Global Score statements and render-only tempo points.
    pub fn project_seconds_at(&self, beat: f64) -> f64 {
        self.context.tempo.beats_to_seconds(beat)
    }

    /// Render clock seconds, including any synthesized initial tempo.
    pub fn seconds_at(&self, beat: f64) -> f64 {
        self.clock().beats_to_seconds(beat)
    }
    pub fn beat_at(&self, seconds: f64) -> f64 {
        self.clock().seconds_to_beats(seconds)
    }
    fn clock(&self) -> &TempoMap {
        self.render_clock.as_ref().unwrap_or(&self.context.tempo)
    }

    /// Authored Global Score tables are emitted unchanged at the start of
    /// the rendered excerpt. A project tempo map is sliced at the start.
    pub fn playhead(&self, elapsed: f64) -> f64 {
        let start = self.patch.range.start;
        if self.relative_tempo {
            start + self.beat_at(elapsed)
        } else {
            self.beat_at(self.seconds_at(start) + elapsed)
        }
    }
    pub fn snap_beat(&self, beat: f64) -> f64 {
        self.snap_beat_at_scale(beat, self.state.pixels_per_beat())
    }

    /// Local timeline pixels per beat before application and display zoom.
    pub fn snap_beat_at_scale(&self, beat: f64, pixels_per_beat: f64) -> f64 {
        let beat = beat.max(0.);
        let Some(step) = self.state.snap_step(
            self.context.sample_rate,
            60. / self.context.tempo.grid_bpm(beat),
            pixels_per_beat,
        ) else {
            return beat;
        };
        let result = (beat / step).round() * step;
        if result.is_finite() && step > 0. {
            result
        } else {
            beat
        }
    }
    pub fn previous_marker(&self) -> Option<f64> {
        self.markers
            .iter()
            .map(|m| m.1)
            .filter(|&b| b >= 0. && b < self.patch.range.start)
            .max_by(f64::total_cmp)
            .or((self.patch.range.start > 0.).then_some(0.))
    }
    pub fn next_marker(&self) -> Option<f64> {
        self.markers
            .iter()
            .map(|m| m.1)
            .filter(|&b| b > self.patch.range.start)
            .min_by(f64::total_cmp)
            .or((self.score_end > self.patch.range.start).then_some(self.score_end))
    }
}

impl ProjectDocument {
    pub fn transport(&self) -> Option<Transport> {
        let p = self.current.as_ref()?;
        let context = p.score.context.clone();
        // Only navigable positions are projected. Preserve all original coordinates in XML.
        let markers = p
            .markers
            .0
            .iter()
            .filter_map(|(name, t)| {
                let time = context
                    .resolve(TimeInput::Position(TimePosition(*t)), None)
                    .ok()?;
                Some((name.clone(), time.beats))
            })
            .collect();
        let points = p.score.timing.active_tempos();
        let render_clock = match points.first() {
            None => super::csd::authored_tempo(&p.global_sco),
            Some(first) if first.beat > 0. => {
                // CSD generation inserts the initial tempo at zero.
                let mut clock = vec![TempoPoint {
                    beat: 0.,
                    bpm: first.bpm,
                    curve: Curve::Constant,
                }];
                clock.extend_from_slice(points);
                TempoMap::new(true, clock).ok()
            }
            _ => None,
        };
        Some(Transport {
            relative_tempo: points.is_empty() && render_clock.is_some(),
            render_clock,
            patch: TransportPatch {
                document: self.document.clone(),
                revision: self.revision,
                range: RenderRange {
                    start: p.render_start,
                    end: p.render_end,
                    looping: p.loop_rendering,
                },
            },
            markers,
            score_end: p.score.end_beat(),
            context,
            state: p.score.timing.state.clone(),
            // The toolbar reads the numeric project property independently of
            // the integral sample rate used for score coordinates.
            display_sample_rate: p
                .properties
                .sample_rate
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|rate| rate.is_finite() && *rate > 0.)
                .unwrap_or(44100.),
        })
    }

    pub fn apply_transport(
        &mut self,
        mut patch: TransportPatch,
    ) -> Result<TransportPatch, &'static str> {
        if patch.document != self.document {
            return Err("Wrong document");
        }
        if patch.revision != self.revision {
            return Err("Stale project revision");
        }
        let range = &mut patch.range;
        if !range.start.is_finite()
            || range.start < 0.
            || !range.end.is_finite()
            || (range.end != -1. && range.end < range.start)
        {
            return Err("Invalid render range");
        }
        patch.revision = self
            .revision
            .checked_add(1)
            .ok_or("Project revision exhausted")?;
        let p = self.current.as_mut().ok_or("No project loaded")?;
        std::mem::swap(&mut range.start, &mut p.render_start);
        std::mem::swap(&mut range.end, &mut p.render_end);
        std::mem::swap(&mut range.looping, &mut p.loop_rendering);
        self.revision = patch.revision;
        Ok(patch)
    }
}
