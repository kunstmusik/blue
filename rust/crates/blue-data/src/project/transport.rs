mod guides;

use super::{EditError, ProjectDocument, timing::TimeState};
use crate::time::{
    Curve, MeterChange, SnapMode, TempoMap, TempoPoint, TimeContext, TimeInput, TimePosition,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Retained, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderRange {
    pub start: f64,
    /// -1 leaves the end open.
    pub end: f64,
    pub looping: bool,
}

#[derive(Retained, Clone, Debug, PartialEq, Serialize)]
pub struct TransportPatch {
    pub document: String,
    pub revision: u32,
    pub range: RenderRange,
}

use super::operation::{named, named_patch};

named_patch! { TransportPatch {
    #[serde(deserialize_with = "named")]
    range: RenderRange,
} }

#[derive(Clone, Debug, Serialize)]
pub struct Transport {
    pub patch: TransportPatch,
    pub markers: Vec<(String, f64)>,
    #[serde(rename = "scoreEnd")]
    pub score_end: f64,
    #[serde(skip)]
    render_clock: Option<TempoMap>,
    #[serde(skip)]
    track_audio: Option<Arc<TempoMap>>,
    #[serde(skip)]
    relative_tempo: bool,
    #[serde(skip)]
    context: Arc<TimeContext>,
    #[serde(skip)]
    state: TimeState,
    #[serde(skip)]
    display_sample_rate: f64,
    #[serde(skip)]
    piano_roll_sample_rate: f64,
    #[serde(skip)]
    initial_tempo: f64,
    #[serde(skip)]
    minimum_tempo: f64,
}

// The Electron score editor reads the positive base-10 prefix of the
// sample-rate property (xml-policy.ts). Do not change the render clock or
// score toolbar when an old property has a decimal or a suffix.
fn piano_roll_rate(property: &str) -> f64 {
    super::properties::rate_digits(property)
        .parse::<f64>()
        .ok()
        .filter(|rate| rate.is_finite() && *rate > 0.)
        .unwrap_or(44100.)
}

impl Transport {
    /// Standalone SoundObjects use the default clock from Object::read_live_cell.
    /// Only for display and local time conversion. No project owns the patch.
    pub fn standalone() -> Self {
        let context = TimeContext::new(Default::default()).expect("valid default time context");
        Self {
            patch: TransportPatch {
                document: String::new(),
                revision: 0,
                range: RenderRange {
                    start: 0.,
                    end: -1.,
                    looping: false,
                },
            },
            markers: Vec::new(),
            score_end: 0.,
            render_clock: None,
            track_audio: None,
            relative_tempo: false,
            display_sample_rate: context.sample_rate,
            piano_roll_sample_rate: context.sample_rate,
            context: Arc::new(context),
            state: TimeState::default(),
            initial_tempo: 60.,
            minimum_tempo: 60.,
        }
    }

    /// Primary and secondary ruler units in display order.
    pub fn ruler_formats(&self) -> [&'static str; 2] {
        self.state.displays()
    }

    /// Whether the second project ruler is enabled.
    pub fn secondary_ruler_enabled(&self) -> bool {
        self.state.secondary_ruler_enabled()
    }

    /// Authored pixels per beat, bounded to the desktop ruler's zoom limits.
    pub fn ruler_pixels_per_beat(&self) -> f64 {
        self.state.pixels_per_beat().clamp(1., 10000.)
    }

    /// Meter changes ordered by bar, with their start positions in Csound beats.
    pub fn ruler_meters(&self) -> &[(MeterChange, f64)] {
        self.context.meter_starts()
    }

    /// The project's configured SMPTE rate, such as 29.97.
    pub fn smpte_frame_rate(&self) -> f64 {
        self.state.smpte_frame_rate()
    }

    pub fn smpte_drop_frame(&self) -> bool {
        self.state.smpte_drop_frame()
    }

    pub fn sample_rate(&self) -> f64 {
        self.display_sample_rate
    }

    /// The effective sample rate used to resolve authored FRAME coordinates.
    pub fn score_sample_rate(&self) -> f64 {
        self.context.sample_rate
    }

    /// Sample count labels follow the Electron score editor's integer rate.
    pub fn piano_roll_sample_rate(&self) -> f64 {
        self.piano_roll_sample_rate
    }

    pub fn smpte_at(&self, seconds: f64) -> Option<String> {
        crate::time::format_smpte(seconds, &self.state.smpte_rate()).ok()
    }

    /// Format an object position or first-meter duration against the score clock.
    pub fn format_object_time(
        &self,
        beats: f64,
        base: super::ObjectTimeBase,
        duration: bool,
    ) -> Result<String, EditError> {
        super::timing::format_object_time(
            beats,
            base,
            duration,
            &self.context,
            &self.state.smpte_rate(),
        )
    }

    /// Parse an inspector value to local beats without changing the document.
    pub fn parse_object_time(
        &self,
        text: &str,
        base: super::ObjectTimeBase,
        duration: bool,
    ) -> Result<f64, EditError> {
        super::timing::parse_object_time(
            text,
            base,
            duration,
            &self.context,
            &self.state.smpte_rate(),
        )
    }

    /// Text entry uses the same first representable millisecond inside a
    /// typed frame as the inspector. Moving a marker still rounds to nearest.
    pub fn parse_marker_time(
        &self,
        text: &str,
        base: super::ObjectTimeBase,
    ) -> Result<f64, EditError> {
        self.parse_object_time(text, base, false)
    }

    pub fn musical_position(&self, beat: f64) -> Option<crate::time::MusicalPosition> {
        self.context.musical_position(beat).ok()
    }

    /// The initial project tempo in beats per minute for fixed-tempo local rulers.
    pub fn initial_tempo(&self) -> f64 {
        self.initial_tempo
    }

    /// Retain the project ruler context for view preparation without cloning
    /// marker and render-clock state.
    pub fn project_time_context(&self) -> Arc<TimeContext> {
        self.context.clone()
    }

    /// Maps elapsed waveform and fade times for projects with Tracks.
    /// Positions and snapping still use the project ruler.
    pub fn track_audio_clock(&self) -> Option<Arc<TempoMap>> {
        self.track_audio.clone()
    }

    /// Project ruler time excludes Global Score statements and render-only tempo points.
    pub fn project_seconds_at(&self, beat: f64) -> f64 {
        self.context.tempo.beats_to_seconds(beat)
    }

    /// Converts seconds on the project ruler clock to Csound beats.
    pub fn project_beat_at(&self, seconds: f64) -> f64 {
        self.context.tempo.seconds_to_beats(seconds)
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
    /// Project beat and pass-relative seconds for the visible playhead.
    /// The engine can advance beyond a bounded range while releasing notes
    /// or rounding its last report to a whole sample block.
    pub fn bounded_playhead(&self, elapsed: f64) -> (f64, f64) {
        let RenderRange { start, end, .. } = self.patch.range;
        let elapsed = elapsed.max(0.);
        let beat = self.playhead(elapsed).max(start);
        if end > start && beat >= end {
            let limit = if self.relative_tempo {
                self.seconds_at(end - start)
            } else {
                self.seconds_at(end) - self.seconds_at(start)
            };
            (end, elapsed.min(limit))
        } else {
            (beat, elapsed)
        }
    }

    pub fn snap_beat(&self, beat: f64) -> f64 {
        self.snap_beat_at_scale(beat, self.state.pixels_per_beat())
    }

    /// Local timeline pixels per beat before application and display zoom.
    pub fn snap_beat_at_scale(&self, beat: f64, pixels_per_beat: f64) -> f64 {
        self.snap_at_scale(beat, pixels_per_beat, SnapMode::Nearest)
    }

    /// Snaps a new object's start to the preceding grid point at the local timeline scale.
    pub fn snap_creation_beat_at_scale(&self, beat: f64, pixels_per_beat: f64) -> f64 {
        self.snap_at_scale(beat, pixels_per_beat, SnapMode::Floor)
    }

    fn snap_step_at_scale(&self, pixels_per_beat: f64) -> Option<f64> {
        self.state.snap_step(
            self.context.sample_rate,
            60. / self.initial_tempo,
            pixels_per_beat,
        )
    }

    fn snap_at_scale(&self, beat: f64, pixels_per_beat: f64, mode: SnapMode) -> f64 {
        let beat = beat.max(0.);
        if self.state.snap_uses_frames() {
            return crate::time::snap_smpte_frame_seconds(
                self.project_seconds_at(beat),
                self.smpte_frame_rate(),
                mode,
            )
            .map(|seconds| self.project_beat_at(seconds))
            .filter(|beat| beat.is_finite())
            .unwrap_or(beat);
        }
        let Some(step) = self.snap_step_at_scale(pixels_per_beat) else {
            return beat;
        };
        if self.state.snap_uses_meter() && beat.is_finite() {
            return self
                .context
                .snap_to_meter(beat, (step < 4.).then_some(step), mode);
        }
        let coordinate = beat / step;
        let result = match mode {
            SnapMode::Nearest => coordinate.round(),
            SnapMode::Floor => coordinate.floor(),
        } * step;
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
        let track_audio = p.score.has_tracks().then(|| {
            Arc::new(
                p.track_audio_clock()
                    .unwrap_or_else(|| context.tempo.clone()),
            )
        });
        Some(Transport {
            initial_tempo: p.score.timing.initial_tempo(),
            minimum_tempo: if p.score.timing.state.snap_uses_frames() {
                points
                    .iter()
                    .map(|point| point.bpm)
                    .reduce(f64::min)
                    .unwrap_or(60.)
            } else {
                60.
            },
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
            score_end: p.score.end_beat(track_audio.as_deref()),
            track_audio,
            context,
            state: p.score.timing.state.clone(),
            piano_roll_sample_rate: piano_roll_rate(&p.properties.sample_rate),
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

    pub(super) fn swap_transport(
        &mut self,
        range: &mut RenderRange,
        wire: bool,
    ) -> Result<Option<super::ChangeKind>, EditError> {
        if !range.start.is_finite()
            || range.start < 0.
            || !range.end.is_finite()
            || (range.end != -1. && range.end < range.start)
        {
            return Err(EditError::InvalidRenderRange);
        }

        let p = self.current.as_mut().ok_or(EditError::NoProject)?;
        // Raw wire inverses preserve even the sign bit of a zero boundary.
        if !wire
            && range.start == p.render_start
            && range.end == p.render_end
            && range.looping == p.loop_rendering
        {
            return Ok(None);
        }
        std::mem::swap(&mut range.start, &mut p.render_start);
        std::mem::swap(&mut range.end, &mut p.render_end);
        std::mem::swap(&mut range.looping, &mut p.loop_rendering);
        Ok(Some(super::ChangeKind::Transport))
    }
}

#[cfg(test)]
mod tests {
    use super::{ProjectDocument, Transport};

    const MIXED_METER: &str = r#"<timeContext><meterMap>
    <measureMeterPair><measureNumber>1</measureNumber>
        <meter><numBeats>3</numBeats><beatLength>4</beatLength></meter>
    </measureMeterPair>
    <measureMeterPair><measureNumber>3</measureNumber>
        <meter><numBeats>5</numBeats><beatLength>8</beatLength></meter>
    </measureMeterPair>
    <measureMeterPair><measureNumber>6</measureNumber>
        <meter><numBeats>7</numBeats><beatLength>16</beatLength></meter>
    </measureMeterPair>
</meterMap></timeContext>"#;

    #[test]
    fn standalone_sound_object_clock_uses_default_time_settings() {
        let clock = Transport::standalone();
        assert_eq!(clock.initial_tempo(), 60.);
        assert_eq!(clock.piano_roll_sample_rate(), 44100.);
        assert_eq!(clock.score_sample_rate(), clock.piano_roll_sample_rate());
        assert_eq!(clock.ruler_meters().len(), 1);
        let meter = clock.ruler_meters()[0].0;
        assert_eq!((meter.numerator, meter.denominator), (4, 4));
        assert_eq!(clock.context.seconds_at_beat(4.), 4.);
    }

    #[test]
    fn piano_roll_sample_labels_accept_a_positive_integer_prefix() {
        for (property, rate) in [
            ("48000 Hz", 48000.),
            (" +48000.5", 48000.),
            ("-1", 44100.),
            ("", 44100.),
            ("0", 44100.),
        ] {
            assert_eq!(super::piano_roll_rate(property), rate);
        }
    }

    fn transport(timing: &str, before_score: &str) -> Transport {
        let xml = include_str!("../../../../fixtures/targets.blue").replacen(
            "<score>",
            &format!("{before_score}<score>{timing}"),
            1,
        );
        let mut document = ProjectDocument::default();
        let report = document.load_xml(&xml, "ruler.blue", "ruler");
        assert!(report.ok, "{report:?}");
        document.transport().unwrap()
    }

    #[test]
    fn ruler_uses_project_display_settings() {
        let default = transport("", "");
        assert_eq!(default.ruler_formats(), ["BEATS", "TIME"]);
        assert!(!default.secondary_ruler_enabled());
        assert_eq!(default.ruler_pixels_per_beat(), 100.);
        assert_eq!(default.smpte_frame_rate(), 24.);

        let enabled = transport(
            r#"<timeState version="2">
                <timeDisplay>BBT</timeDisplay>
                <secondaryTimeDisplay>SMPTE</secondaryTimeDisplay>
                <secondaryRulerEnabled>true</secondaryRulerEnabled>
                <zoomIterations>32</zoomIterations>
                <smpteFrameRate>29.97</smpteFrameRate>
                <smpteDropFrame>true</smpteDropFrame>
            </timeState>"#,
            "",
        );
        assert_eq!(enabled.ruler_formats(), ["BBT", "SMPTE"]);
        assert!(enabled.secondary_ruler_enabled());
        assert_eq!(enabled.ruler_pixels_per_beat(), 200.);
        assert_eq!(enabled.smpte_frame_rate(), 29.97);
        assert_eq!(enabled.smpte_at(60.06).as_deref(), Some("00:01:00;02"));

        let context_rate = transport(
            "<timeContext><smpteFrameRate>59.94</smpteFrameRate></timeContext>",
            "",
        );
        assert_eq!(context_rate.smpte_frame_rate(), 59.94);
    }

    #[test]
    fn ruler_clamps_authored_zoom() {
        for (iterations, expected) in [(-90_000, 1.), (-32, 50.), (90_000, 10000.)] {
            let view = transport(
                &format!("<timeState><zoomIterations>{iterations}</zoomIterations></timeState>"),
                "",
            );
            assert_eq!(view.ruler_pixels_per_beat(), expected);
        }
    }

    #[test]
    fn ruler_meters_share_the_musical_position_context() {
        let view = transport(MIXED_METER, "");
        let meters = view.ruler_meters();
        let expected = [(1, 3, 4, 0.), (3, 5, 8, 6.), (6, 7, 16, 13.5)];
        assert_eq!(meters.len(), expected.len());
        for (&(meter, start), expected) in meters.iter().zip(expected) {
            assert_eq!(
                (meter.bar, meter.numerator, meter.denominator, start),
                expected
            );
            assert_eq!(view.musical_position(start).unwrap().bbt, (meter.bar, 1, 0));
        }
    }

    fn snap_transport(value: &str) -> Transport {
        transport(
            &format!(
                "<timeState><snapEnabled>true</snapEnabled><snapValue>{value}</snapValue></timeState>{MIXED_METER}"
            ),
            "",
        )
    }

    #[test]
    fn ruler_snap_bar_uses_nearest_measure_boundary() {
        let view = snap_transport("BAR");
        for (beat, expected) in [
            (1.5, 0.),
            (1.5001, 3.),
            (3., 3.),
            (5.91, 6.),
            (7.25, 6.),
            (7.26, 8.5),
            (13.5, 13.5),
        ] {
            assert_eq!(view.snap_beat(beat), expected, "beat {beat}");
        }
    }

    #[test]
    fn ruler_snap_auto_anchors_subdivisions_to_each_measure() {
        let view = snap_transport("AUTO");
        for (scale, cases) in [
            (
                100.,
                &[
                    (13.375, 13.5),
                    (15.25, 15.25),
                    (15.5, 15.25),
                    (15.625, 15.75),
                ][..],
            ),
            (
                20.,
                &[(3.9, 3.), (4., 3.), (4.1, 5.), (5.75, 6.), (10.7, 10.5)],
            ),
            (10., &[(4.5, 3.), (4.85, 6.), (7.25, 6.)]),
        ] {
            for &(beat, expected) in cases {
                assert_eq!(
                    view.snap_beat_at_scale(beat, scale),
                    expected,
                    "beat {beat} at {scale} px/beat"
                );
            }
        }
    }

    #[test]
    fn compound_meter_snap_changes_at_measure_boundaries() {
        let meter = r#"<timeContext><meterMap>
            <measureMeterPair><measureNumber>1</measureNumber><meter><numBeats>6</numBeats><beatLength>8</beatLength></meter></measureMeterPair>
            <measureMeterPair><measureNumber>3</measureNumber><meter><numBeats>7</numBeats><beatLength>8</beatLength></meter></measureMeterPair>
        </meterMap></timeContext>"#;
        let make = |value| {
            transport(
                &format!(
                    "<timeState><snapEnabled>true</snapEnabled><snapValue>{value}</snapValue></timeState>{meter}"
                ),
                "",
            )
        };
        let bars = make("BAR");
        for (beat, nearest, floor) in [(2.9, 3., 0.), (5.9, 6., 3.), (7.6, 6., 6.), (7.8, 9.5, 6.)]
        {
            assert_eq!(bars.snap_beat_at_scale(beat, 100.), nearest);
            assert_eq!(bars.snap_creation_beat_at_scale(beat, 100.), floor);
        }
        let subdivisions = make("AUTO");
        for (beat, nearest, floor) in [(5.76, 6., 5.5), (6.24, 6., 6.), (6.26, 6.5, 6.)] {
            assert_eq!(subdivisions.snap_beat_at_scale(beat, 100.), nearest);
            assert_eq!(subdivisions.snap_creation_beat_at_scale(beat, 100.), floor);
        }
        for (beat, nearest, floor) in [(10.1, 9.5, 9.5), (11.2, 11.5, 9.5)] {
            assert_eq!(subdivisions.snap_beat_at_scale(beat, 20.), nearest);
            assert_eq!(subdivisions.snap_creation_beat_at_scale(beat, 20.), floor);
        }
    }

    #[test]
    fn fixed_snap_distinguishes_moves_and_creation_even_when_guides_are_thinned() {
        for (value, step) in [
            ("HALF", 2.),
            ("BEAT", 1.),
            ("EIGHTH", 0.5),
            ("SIXTEENTH", 0.25),
            ("THIRTY_SECOND", 0.125),
            ("SIXTY_FOURTH", 0.0625),
            ("QUARTER_TRIPLET", 1. / 3.),
            ("EIGHTH_TRIPLET", 1. / 6.),
            ("SIXTEENTH_TRIPLET", 1. / 12.),
            ("ONE_SECOND", 2.),
            ("HUNDRED_MS", 0.2),
            ("TEN_MS", 0.02),
            ("ONE_MS", 0.002),
            ("SAMPLE", 2. / 44100.),
        ] {
            let view = transport(
                &format!(
                    r#"<timeState><snapEnabled>true</snapEnabled><snapValue>{value}</snapValue></timeState>
                    <timeContext><tempoMap><enabled>true</enabled>
                    <tempoPoint beat="0" tempo="120" curve="CONSTANT"/>
                    <tempoPoint beat="1" tempo="60" curve="CONSTANT"/>
                    </tempoMap></timeContext>"#
                ),
                "",
            );
            // Clock steps except FRAME use the opening tempo, even beyond beat one.
            let index = (3_f64 / step).ceil();
            let raw = (index + 0.8) * step;
            for scale in [10., 100., 3200.] {
                let moved = view.snap_beat_at_scale(raw, scale);
                let created = view.snap_creation_beat_at_scale(raw, scale);
                assert!((moved - (index + 1.) * step).abs() < 1e-12, "{value}");
                assert!((created - index * step).abs() < 1e-12, "{value}");
            }
        }
    }

    #[test]
    fn fixed_ties_advance_while_meter_ties_choose_the_earlier_candidate() {
        let fixed = snap_transport("BEAT");
        let auto = snap_transport("AUTO");
        let bars = snap_transport("BAR");
        assert_eq!(fixed.snap_beat_at_scale(0.5, 50.), 1.);
        assert_eq!(auto.snap_beat_at_scale(0.5, 50.), 0.);
        assert_eq!(bars.snap_beat_at_scale(1.5, 50.), 0.);
    }

    #[test]
    fn creation_snap_floors_fixed_grid_when_enabled() {
        let unsnapped = transport(
            "<timeState><snapEnabled>false</snapEnabled><snapValue>BEAT</snapValue></timeState>",
            "",
        );
        assert_eq!(unsnapped.snap_creation_beat_at_scale(2.75, 100.), 2.75);

        let view = snap_transport("BEAT");
        assert_eq!(view.snap_creation_beat_at_scale(-0.25, 100.), 0.);
        assert_eq!(view.snap_creation_beat_at_scale(2.75, 100.), 2.);
        assert_eq!(view.snap_creation_beat_at_scale(3., 100.), 3.);
        assert_eq!(view.snap_beat_at_scale(2.75, 100.), 3.);
    }

    #[test]
    fn creation_snap_floors_the_active_meter_grid() {
        let bars = snap_transport("BAR");
        assert_eq!(bars.snap_creation_beat_at_scale(5.91, 100.), 3.);
        assert_eq!(bars.snap_creation_beat_at_scale(6., 100.), 6.);
        assert_eq!(bars.snap_creation_beat_at_scale(6. - 5e-10, 100.), 6.);
        assert_eq!(bars.snap_creation_beat_at_scale(8.4, 100.), 6.);

        let auto = snap_transport("AUTO");
        assert_eq!(auto.snap_creation_beat_at_scale(5.75, 10.), 3.);
        assert_eq!(auto.snap_creation_beat_at_scale(5.75, 20.), 5.);
        assert_eq!(auto.snap_creation_beat_at_scale(5.75, 100.), 5.5);
        assert_eq!(auto.snap_creation_beat_at_scale(13.375, 100.), 13.);
        assert_eq!(auto.snap_creation_beat_at_scale(14. - 5e-10, 100.), 14.);
    }

    #[test]
    fn creation_snap_floors_smpte_frames_on_the_project_clock() {
        let view = snap_transport_with_tempo(
            r#"<tempoPoint beat="0" tempo="60" curve="LINEAR"/>
               <tempoPoint beat="4" tempo="120"/>"#,
        );
        let beat = view.project_beat_at(1.023);
        assert_eq!(
            view.snap_creation_beat_at_scale(beat, 100.),
            view.project_beat_at(1.)
        );
        assert_eq!(
            view.snap_beat_at_scale(beat, 100.),
            view.project_beat_at(25. / 24.)
        );
        let boundary = view.project_beat_at(25. / 24.);
        assert_eq!(view.snap_creation_beat_at_scale(boundary, 100.), boundary);

        let fractional = transport(
            r#"<timeState version="2">
                <snapEnabled>true</snapEnabled><snapValue>FRAME</snapValue>
                <smpteFrameRate>29.97</smpteFrameRate><smpteDropFrame>true</smpteDropFrame>
            </timeState>"#,
            "",
        );
        assert_eq!(
            fractional.snap_creation_beat_at_scale(1799.6 * 1001. / 30000., 100.),
            1799. * 1001. / 30000.
        );
    }

    #[test]
    fn ruler_snap_frame_rounds_on_the_project_clock() {
        let view = snap_transport_with_tempo(
            r#"<tempoPoint beat="0" tempo="60" curve="LINEAR"/>
               <tempoPoint beat="4" tempo="120"/>"#,
        );
        let one_second_beat = view.project_beat_at(1.);
        assert_eq!(view.snap_beat(one_second_beat), one_second_beat);
        assert_eq!(view.snap_beat(view.project_beat_at(1.019)), one_second_beat);
        assert_eq!(
            view.snap_beat(view.project_beat_at(1.023)),
            view.project_beat_at(25. / 24.)
        );

        for invalid in [f64::MAX, f64::INFINITY] {
            assert_eq!(view.snap_beat(invalid), invalid);
        }
        let late = snap_transport_with_tempo(r#"<tempoPoint beat="2" tempo="120"/>"#);
        assert_eq!(late.snap_beat(0.51), 0.51);
    }

    fn snap_transport_with_tempo(points: &str) -> Transport {
        transport(
            &format!(
                "<timeState><snapEnabled>true</snapEnabled><snapValue>FRAME</snapValue></timeState>\
                 <timeContext><tempoMap><enabled>true</enabled>{points}</tempoMap></timeContext>"
            ),
            "",
        )
    }

    #[test]
    fn ruler_snap_frame_uses_the_fractional_physical_rate() {
        let view = transport(
            r#"<timeState version="2">
                <snapEnabled>true</snapEnabled><snapValue>FRAME</snapValue>
                <smpteFrameRate>29.97</smpteFrameRate><smpteDropFrame>true</smpteDropFrame>
            </timeState>"#,
            "<globalOrcSco><globalSco>t 0 120</globalSco></globalOrcSco>",
        );
        let nearest = 1800. * 1001. / 30000.;
        assert_eq!(view.snap_beat(1799.6 * 1001. / 30000.), nearest);
        assert_eq!(view.smpte_at(nearest).as_deref(), Some("00:01:00;02"));
    }

    #[test]
    fn ruler_inverts_project_tempo_with_a_late_first_point() {
        let view = transport(
            r#"<timeContext><tempoMap><enabled>true</enabled>
                <tempoPoint beat="2" tempo="60" curve="LINEAR"/>
                <tempoPoint beat="6" tempo="120"/>
            </tempoMap></timeContext>"#,
            "",
        );
        assert_eq!(view.beat_at(0.), 0.);
        assert_eq!(view.seconds_at(0.), 0.);
        for (beat, seconds) in [(0., -2.25), (2., 0.), (4., 1.75), (6., 3.), (8., 4.)] {
            assert_eq!(view.project_seconds_at(beat), seconds);
            assert!((view.project_beat_at(seconds) - beat).abs() < 1e-12);
        }
    }

    #[test]
    fn ruler_ignores_global_score_tempo() {
        let view = transport(
            "",
            "<globalOrcSco><globalSco>t 0 120</globalSco></globalOrcSco>",
        );
        assert_eq!(view.seconds_at(4.), 2.);
        assert_eq!(view.beat_at(2.), 4.);
        assert_eq!(view.project_seconds_at(4.), 4.);
        assert_eq!(view.project_beat_at(2.), 2.);
    }

    #[test]
    fn snap_guides_match_visible_electron_subdivisions_and_gesture_destinations() {
        let make = |value: &str| {
            transport(
                &format!(
                    r#"<timeState version="2"><snapEnabled>true</snapEnabled><snapValue>{value}</snapValue><smpteFrameRate>29.97</smpteFrameRate></timeState>
            <timeContext><tempoMap><enabled>true</enabled>
            <tempoPoint beat="0" tempo="120" curve="LINEAR"/><tempoPoint beat="2" tempo="60"/>
            </tempoMap><meterMap>
            <measureMeterPair><measureNumber>1</measureNumber><meter><numBeats>3</numBeats><beatLength>4</beatLength></meter></measureMeterPair>
            <measureMeterPair><measureNumber>2</measureNumber><meter><numBeats>7</numBeats><beatLength>8</beatLength></meter></measureMeterPair>
            </meterMap></timeContext>"#
                ),
                "",
            )
        };
        for (name, scale, count) in [
            ("BAR", 100., 4),
            ("AUTO", 100., 25),
            ("AUTO", 20., 8),
            ("AUTO", 10., 4),
            ("SIXTEENTH", 100., 49),
            ("BEAT", 100., 13),
            ("EIGHTH_TRIPLET", 100., 73),
            ("ONE_MS", 100., 151),
            ("SAMPLE", 100., 151),
            ("FRAME", 100., 115),
        ] {
            let view = make(name);
            let guides = view.snap_guides(scale);
            let full = guides(0., 12.);
            assert_eq!(full.len(), count, "{name} at {scale}");
            assert_eq!(
                guides(3.136, 8.86),
                full.iter()
                    .copied()
                    .filter(|x| (3.136..=8.86).contains(x))
                    .collect::<Vec<_>>()
            );
            for beat in full {
                assert!(
                    (view.snap_beat_at_scale(beat, scale) - beat).abs() < 1e-8,
                    "{name} at {beat}"
                );
            }
        }
        assert_eq!(make("BAR").snap_guides(100.)(0., 12.), [0., 3., 6.5, 10.]);
        assert_eq!(make("AUTO").snap_guides(20.)(0., 7.), [0., 2., 3., 5., 6.5]);
        assert!((make("FRAME").snap_guides(100.)(0., 1.)[1] - 0.1910727965998756).abs() < 1e-9);
        assert_eq!(make("BEAT").snap_guides(100.)(6., 7.), [6., 7.]);
    }

    #[test]
    fn snap_guides_include_frame_zero_with_a_late_decelerating_ramp() {
        let view = snap_transport_with_tempo(
            r#"<tempoPoint beat="2" tempo="120" curve="LINEAR"/><tempoPoint beat="3" tempo="30"/>"#,
        );
        let guides = view.snap_guides(100.);
        let from_zero = guides(0., 8.);
        assert_eq!(from_zero.first(), Some(&2.));
        assert_eq!(from_zero, guides(0.5, 8.));
        assert_eq!(from_zero, guides(2., 8.));
    }

    #[test]
    fn snap_guides_thin_dense_meter_changes_without_hiding_later_bars() {
        use std::fmt::Write;
        let mut score = String::from(
            "<timeState><snapEnabled>true</snapEnabled><snapValue>BAR</snapValue></timeState><timeContext><meterMap>",
        );
        for number in 1..=16_385 {
            let (beats, unit) = if number == 16_385 { (4, 4) } else { (1, 256) };
            write!(score, "<measureMeterPair><measureNumber>{number}</measureNumber><meter><numBeats>{beats}</numBeats><beatLength>{unit}</beatLength></meter></measureMeterPair>").unwrap();
        }
        score.push_str("</meterMap></timeContext>");
        let guides = transport(&score, "").snap_guides(1.);
        let full = guides(0., 800.);
        assert_eq!(
            full,
            (0..=100).map(|n| f64::from(n * 8)).collect::<Vec<_>>()
        );
        assert_eq!(guides(4., 804.), full[1..]);
    }

    #[test]
    fn snap_guides_bound_dense_windows_and_skip_unsafe_coordinates() {
        let disabled = transport(
            "<timeState><snapEnabled>false</snapEnabled><snapValue>FRAME</snapValue></timeState>",
            "",
        );
        assert!(disabled.snap_guides(100.)(0., 4.).is_empty());
        for name in ["SAMPLE", "AUTO", "BAR", "FRAME"] {
            let view = snap_transport(name);
            let guides = view.snap_guides(100.);
            assert!(guides(5., 3.).is_empty());
            assert!(guides(0., f64::INFINITY).is_empty());
            assert!(view.snap_guides(f64::NAN)(0., 1.).is_empty());
            let far = guides(1_000_000., 1_000_010.);
            assert!(!far.is_empty() && far.len() <= 126);
            assert!(far.windows(2).all(|pair| pair[0] < pair[1]));
            assert!(guides(0., f64::MAX).len() <= 16_384);
        }
    }
}
