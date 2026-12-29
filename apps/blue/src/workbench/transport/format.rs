//! Electron toolbar-formatters.ts with independent playhead display modes.
use super::Readout;
use blue_data::project::{RenderRange, Transport};

#[derive(Clone, Copy)]
pub(in crate::workbench) enum PlayheadClock {
    Idle,
    Elapsed(f64),
    SharedBeat(f64),
    /// A beat and project seconds read on the range and tempo that the pass
    /// was compiled with.
    Sounding(f64, f64),
}

pub(in crate::workbench) fn display_position(
    t: &Transport,
    start: f64,
    clock: PlayheadClock,
) -> (f64, f64) {
    match clock {
        // Engine beats can follow a relative Global Score tempo. Advance the
        // committed project clock directly so it stays continuous.
        PlayheadClock::Elapsed(elapsed) => {
            let (beat, seconds) = t.bounded_playhead(elapsed);
            (beat, t.project_seconds_at(t.patch.range.start) + seconds)
        }
        // Shared playback can seek below the authored start and join at a
        // launcher beat. Read its position on the project ruler clock.
        PlayheadClock::SharedBeat(beat) => (beat, t.project_seconds_at(beat)),
        PlayheadClock::Sounding(beat, seconds) => (beat, seconds),
        PlayheadClock::Idle => (start, t.project_seconds_at(start)),
    }
}

#[cfg(test)]
pub(in crate::workbench) fn playhead(
    t: &Transport,
    start: f64,
    clock: PlayheadClock,
) -> [String; 2] {
    playhead_modes(t, start, clock, Default::default())
}

pub(super) fn playhead_modes(
    t: &Transport,
    start: f64,
    clock: PlayheadClock,
    modes: [Readout; 2],
) -> [String; 2] {
    let (beat, seconds) = display_position(t, start, clock);
    std::array::from_fn(|index| match modes[index] {
        Readout::Off => String::new(),
        Readout::Sync => position(t, beat, seconds, t.ruler_formats()[index]),
        Readout::Format(unit) => position(t, beat, seconds, unit),
    })
}

pub(in crate::workbench) fn selection(t: &Transport, range: RenderRange) -> [String; 3] {
    if range.end <= range.start {
        return std::array::from_fn(|_| "—".into());
    }
    // The toolbar treats the beat span as a position measured from zero.
    [range.start, range.end, range.end - range.start]
        .map(|beat| position(t, beat, t.project_seconds_at(beat), t.ruler_formats()[0]))
}

fn position(t: &Transport, beat: f64, seconds: f64, unit: &str) -> String {
    match unit {
        "TIME" => clock(seconds),
        "SECONDS" => fixed(seconds, 1),
        "FRAME" => {
            // Math.round breaks ties toward positive infinity. String(-0) is "0".
            let samples = seconds * t.sample_rate();
            let rounded = if samples.fract() == -0.5 {
                samples.ceil()
            } else {
                samples.round()
            };
            format!("{:.0}", rounded + 0.)
        }
        "SMPTE" => t.smpte_at(seconds).unwrap_or_else(|| "—".into()),
        "BBT" | "BBST" | "BBF" => {
            let Some(pos) = t.musical_position(beat) else {
                return "—".into();
            };
            let (bar, count, ticks) = pos.bbt;
            // Toolbar BBST keeps full-beat ticks. BBF rounds those ticks at 960 PPQ.
            match unit {
                "BBST" => format!("{bar}.{count}.{}.{ticks}", pos.bbst.2),
                "BBF" => format!("{bar}.{count}.{:02}", ((ticks * 100 + 480) / 960).min(99)),
                _ => format!("{bar}.{count}.{ticks}"),
            }
        }
        _ => fixed(beat, 2),
    }
}

// JS toFixed rounds exact ties away from zero. At one and two decimal
// places the binary-representable ties are odd multiples of 1/4 and 1/8.
pub(in crate::workbench) fn fixed(value: f64, digits: usize) -> String {
    let tie = (value * (2_u32.pow(digits as u32) as f64)).fract().abs() == 0.5;
    let value = if tie {
        value.abs().next_up().copysign(value)
    } else {
        value + 0.
    };
    format!("{value:.digits$}")
}

pub(in crate::workbench) fn clock(seconds: f64) -> String {
    let ms = (seconds.max(0.) * 1000.).round();
    if !seconds.is_finite() || ms >= u64::MAX as f64 {
        return "—".into();
    }
    let ms = ms as u64;
    let minutes = ms / 60000;
    let prefix = if minutes >= 60 {
        format!("{}:{:02}", minutes / 60, minutes % 60)
    } else {
        minutes.to_string()
    };
    format!("{prefix}:{:02}.{:03}", ms / 1000 % 60, ms % 1000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use blue_data::project::ProjectDocument;

    fn transport(settings: &str) -> Transport {
        configured_transport(settings, "", "44100")
    }

    fn configured_transport(settings: &str, global: &str, rate: &str) -> Transport {
        let xml = crate::test_support::SINE
            .replacen(
                "<score>",
                &format!(
                    "<globalOrcSco><globalSco>{global}</globalSco></globalOrcSco><score>{settings}"
                ),
                1,
            )
            .replace(
                "<sampleRate>44100</sampleRate>",
                &format!("<sampleRate>{rate}</sampleRate>"),
            );
        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(&xml, "test", "test");
        assert!(report.ok, "{report:?}");
        doc.transport().unwrap()
    }

    #[test]
    fn default_units_and_cleared_ranges() {
        let mut t = transport("");
        t.patch.range.start = 8.;
        for end in [-1., 4., 8.] {
            t.patch.range.end = end;
            assert_eq!(selection(&t, t.patch.range), ["—"; 3]);
        }
        t.patch.range.end = 12.;
        assert_eq!(selection(&t, t.patch.range), ["8.00", "12.00", "4.00"]);
        t.patch.range.end = -1.;
        assert_eq!(
            playhead(&t, t.patch.range.start, PlayheadClock::Elapsed(3591.9999)),
            ["3600.00", "1:00:00.000"]
        );
        assert_eq!(clock(360061.125), "100:01:01.125");
        assert_eq!(
            position(&t, 0.125, t.project_seconds_at(0.125), "BEATS"),
            "0.13"
        );
        assert_eq!(
            position(&t, 0.25, t.project_seconds_at(0.25), "SECONDS"),
            "0.3"
        );
        assert_eq!(
            position(&t, 100000., t.project_seconds_at(100000.), "FRAME"),
            "4410000000"
        );
    }

    #[test]
    fn synced_formats_follow_tempo_and_toolbar_tick_conventions() {
        let mut t = transport(
            r#"<timeState><timeDisplay>BBST</timeDisplay><secondaryTimeDisplay>TIME</secondaryTimeDisplay></timeState>
            <timeContext><tempoMap><enabled>true</enabled><beatTempoPair beat="0" tempo="120"/></tempoMap></timeContext>"#,
        );
        t.patch.range.start = 4.;
        assert_eq!(
            playhead(&t, t.patch.range.start, PlayheadClock::Idle),
            ["2.1.1.0", "0:02.000"]
        );
        assert_eq!(
            playhead(&t, t.patch.range.start, PlayheadClock::Elapsed(0.25)),
            ["2.1.3.480", "0:02.250"]
        );
        assert_eq!(
            position(&t, 3.999, t.project_seconds_at(3.999), "BBF"),
            "1.4.99"
        );
        assert_eq!(
            position(&t, 3.9999, t.project_seconds_at(3.9999), "BBT"),
            "2.1.0"
        );
    }

    // Expected strings from Electron's buildPlayheadDisplayState and
    // buildSelectionDisplayState with both toolbar modes set to sync.
    #[test]
    fn disabled_secondary_ruler_still_shows_matching_drop_frame_display() {
        let mut t = transport(
            r#"<timeState><timeDisplay>SMPTE</timeDisplay>
            <secondaryTimeDisplay>SMPTE</secondaryTimeDisplay>
            <secondaryRulerEnabled>false</secondaryRulerEnabled>
            <smpteFrameRate>29.97</smpteFrameRate><smpteDropFrame>true</smpteDropFrame></timeState>"#,
        );
        t.patch.range.start = 60.06;
        t.patch.range.end = 600.;
        assert_eq!(
            playhead(&t, t.patch.range.start, PlayheadClock::Idle),
            ["00:01:00;02"; 2]
        );
        assert_eq!(
            selection(&t, t.patch.range),
            ["00:01:00;02", "00:10:00;00", "00:08:59;28"]
        );
    }

    #[test]
    fn explicit_secondary_smpte_uses_the_shared_drop_frame_format() {
        let t = transport(
            r#"<timeState><smpteFrameRate>59.94</smpteFrameRate><smpteDropFrame>true</smpteDropFrame></timeState>"#,
        );
        assert_eq!(
            playhead_modes(
                &t,
                60.06,
                PlayheadClock::Idle,
                [Readout::Sync, Readout::Format("SMPTE")]
            ),
            ["60.06", "00:01:00;04"]
        );
    }

    #[test]
    fn selection_span_and_live_sample_rounding_across_tempo_ramp() {
        let mut t = transport(
            r#"<timeState><timeDisplay>SECONDS</timeDisplay><secondaryTimeDisplay>FRAME</secondaryTimeDisplay></timeState>
            <timeContext><tempoMap><enabled>true</enabled>
            <beatTempoPair beat="0" tempo="60"/><beatTempoPair beat="4" tempo="120"/>
            </tempoMap></timeContext>"#,
        );
        t.patch.range.start = 2.;
        t.patch.range.end = 4.5;
        assert_eq!(selection(&t, t.patch.range), ["1.8", "3.3", "2.1"]);
        // 3.125 seconds gives 137812.5 samples at 44100 Hz.
        assert_eq!(
            playhead(&t, t.patch.range.start, PlayheadClock::Elapsed(1.375)),
            ["3.1", "137813"]
        );
    }

    #[test]
    fn toolbar_rounds_to_ticks_before_hundredths_and_carries_into_next_bar() {
        let mut t = transport(
            "<timeState><timeDisplay>BBF</timeDisplay><secondaryTimeDisplay>BBST</secondaryTimeDisplay></timeState>",
        );
        t.patch.range.start = 0.0049;
        t.patch.range.end = 3.9999;
        assert_eq!(
            playhead(&t, t.patch.range.start, PlayheadClock::Idle),
            ["1.1.01", "1.1.1.5"]
        );
        assert_eq!(selection(&t, t.patch.range), ["1.1.01", "2.1.00", "1.4.99"]);
        assert_eq!(
            position(&t, 3.995, t.project_seconds_at(3.995), "BBT"),
            "1.4.955"
        );
    }

    #[test]
    fn project_time_and_decimal_sample_rate_ignore_global_score_tempo() {
        let mut t = configured_transport(
            "<timeState><timeDisplay>TIME</timeDisplay><secondaryTimeDisplay>FRAME</secondaryTimeDisplay></timeState>",
            "t 0 120",
            "48000.0",
        );
        t.patch.range.start = 2.;
        t.patch.range.end = 4.;
        assert_eq!(t.seconds_at(2.), 1.);
        assert_eq!(
            selection(&t, t.patch.range),
            ["0:02.000", "0:04.000", "0:02.000"]
        );
        assert_eq!(playhead(&t, 2., PlayheadClock::Idle), ["0:02.000", "96000"]);
        assert_eq!(
            playhead(&t, 3., PlayheadClock::Idle),
            ["0:03.000", "144000"]
        );
        assert_eq!(
            display_position(&t, 3., PlayheadClock::Elapsed(1.)),
            (4., 3.)
        );
    }

    #[test]
    fn display_clock_stops_at_the_range_end_on_the_audible_tempo() {
        let mut t = configured_transport("", "t 0 120 2 60", "44100");
        t.patch.range.start = 2.5;
        t.patch.range.end = 4.5;
        let duration = t.seconds_at(2.);
        let block = 64. / 44100.;
        let (beat, seconds) = display_position(&t, 2.5, PlayheadClock::Elapsed(duration - block));
        assert!((2.5..4.5).contains(&beat));
        assert_eq!(seconds, 2.5 + (duration - block));
        assert_eq!(
            display_position(&t, 2.5, PlayheadClock::Elapsed(duration + block)),
            (4.5, 2.5 + duration)
        );
        t.patch.range.end = t.patch.range.start;
        let (_, seconds) = display_position(&t, 2.5, PlayheadClock::Elapsed(duration + block));
        assert_eq!(seconds, 2.5 + (duration + block));
    }

    #[test]
    fn project_time_starts_at_first_authored_tempo_point() {
        let mut t = transport(
            r#"<timeState><timeDisplay>TIME</timeDisplay></timeState>
            <timeContext><tempoMap><enabled>true</enabled><beatTempoPair beat="2" tempo="120"/></tempoMap></timeContext>"#,
        );
        t.patch.range.start = 2.;
        t.patch.range.end = 4.;
        assert_eq!(
            selection(&t, t.patch.range),
            ["0:00.000", "0:01.000", "0:00.000"]
        );
        assert_eq!(playhead(&t, 2., PlayheadClock::Idle)[0], "0:00.000");
        assert_eq!(playhead(&t, 2., PlayheadClock::Elapsed(1.))[0], "0:01.000");
    }

    #[test]
    fn negative_project_time_matches_toolbar_rounding_before_first_tempo_point() {
        for (unit, expected) in [
            ("TIME", ["0:00.000"; 3]),
            ("SECONDS", ["-0.3", "-0.1", "-0.9"]),
            ("FRAME", ["-11025", "-5512", "-38587"]),
        ] {
            let mut t = transport(&format!(
                r#"<timeState><timeDisplay>{unit}</timeDisplay></timeState>
                <timeContext><tempoMap><enabled>true</enabled><beatTempoPair beat="2" tempo="120"/></tempoMap></timeContext>"#
            ));
            t.patch.range.start = 1.5;
            t.patch.range.end = 1.75;
            assert_eq!(selection(&t, t.patch.range), expected);
            assert_eq!(position(&t, 0., -0.5 / t.sample_rate(), "FRAME"), "0");
        }
        assert_eq!(clock(-0.25), "0:00.000");
        assert_eq!(fixed(-0., 1), "0.0");
        assert_eq!(fixed(-0.01, 1), "-0.0");
    }
}
