use super::{MARK_LIMIT, compute};
use blue_data::project::{ProjectDocument, Transport};

const DISABLED_TEMPO: &str = r#"<timeContext><tempoMap><enabled>false</enabled>
    <tempoPoint beat="0" tempo="120"/>
</tempoMap></timeContext>"#;
const RAMP: &str = r#"<timeContext><tempoMap><enabled>true</enabled>
    <tempoPoint beat="0" tempo="60" curve="LINEAR"/>
    <tempoPoint beat="4" tempo="120" curve="CONSTANT"/>
    <tempoPoint beat="8" tempo="90" curve="CONSTANT"/>
</tempoMap></timeContext>"#;
const CHANGING: &str = r#"<timeContext><meterMap>
    <measureMeterPair><measureNumber>1</measureNumber>
        <meter><numBeats>3</numBeats><beatLength>8</beatLength></meter>
    </measureMeterPair>
    <measureMeterPair><measureNumber>3</measureNumber>
        <meter><numBeats>5</numBeats><beatLength>4</beatLength></meter>
    </measureMeterPair>
</meterMap></timeContext>"#;

fn transport(timing: &str, rate: u32) -> Transport {
    const PROJECT: &str =
        include_str!("../../../../../../rust/crates/blue-data/tests/targets.blue");
    let xml = PROJECT
        .replacen("<score>", &format!("<score>{timing}"), 1)
        .replacen("<sampleRate>44100", &format!("<sampleRate>{rate}"), 1);
    let mut document = ProjectDocument::default();
    let report = document.load_xml(&xml, "ruler.blue", "ruler");
    assert!(report.ok, "{report:?}");
    document.transport().unwrap()
}

#[test]
fn default_measures_align_with_elapsed_time() {
    let t = transport(DISABLED_TEMPO, 44100);
    let bbt = compute(&t, "BBT", 8., 100.);
    let time = compute(&t, "TIME", 8., 100.);
    assert_eq!(bbt.len(), 9);
    assert_eq!(bbt.len(), time.len());
    for (index, (bar, clock)) in bbt.iter().zip(&time).enumerate() {
        assert_eq!(bar.beat, index as f64);
        assert_eq!(bar.beat, clock.beat);
        assert_eq!(bar.major, index % 4 == 0);
        assert!(clock.major);
        let bar_label = if bar.major {
            format!("{}", index / 4 + 1)
        } else {
            format!("{}|{}", index / 4 + 1, index % 4 + 1)
        };
        assert_eq!(bar.label.as_deref(), Some(bar_label.as_str()));
        assert_eq!(
            clock.label.as_deref(),
            Some(format!("0:{index:02}").as_str())
        );
    }
}

#[test]
fn musical_variants_share_meter_changes_and_group_at_lower_scales() {
    let t = transport(CHANGING, 44100);
    let labeled = compute(&t, "BBST", 9., 100.);
    let unlabeled = compute(&t, "BBF", 9., 50.);
    assert_eq!(labeled.len(), 13);
    assert_eq!(unlabeled.len(), labeled.len());
    assert_eq!(
        labeled
            .iter()
            .filter(|m| m.major)
            .map(|m| m.beat)
            .collect::<Vec<_>>(),
        [0., 1.5, 3., 8.]
    );
    assert_eq!(labeled[6].label.as_deref(), Some("3"));
    assert_eq!(labeled.last().unwrap().label.as_deref(), Some("4|2"));
    for (bright, quiet) in labeled.iter().zip(&unlabeled) {
        assert_eq!((bright.beat, bright.major), (quiet.beat, quiet.major));
        assert_eq!(quiet.label.is_some(), quiet.major);
    }

    let t = transport("", 44100);
    let grouped = compute(&t, "BBT", 32., 10.);
    assert_eq!(
        grouped
            .iter()
            .map(|m| (m.beat, m.label.as_deref()))
            .collect::<Vec<_>>(),
        [
            (0., Some("1")),
            (8., Some("3")),
            (16., Some("5")),
            (24., Some("7")),
            (32., Some("9"))
        ]
    );
    assert!(grouped.iter().all(|m| m.major));
}

#[test]
fn elapsed_and_sample_ticks_follow_the_project_tempo_ramp() {
    let t = transport(RAMP, 48000);
    let decimal = compute(&t, "SECONDS", 8., 100.);
    assert_eq!(decimal.len(), 11);
    assert!((decimal[1].beat - 0.5166852264521172).abs() < 1e-12);
    assert_eq!(decimal[1].label.as_deref(), Some("0.5"));
    assert_eq!(decimal[10].beat, 8.);
    let time = compute(&t, "TIME", 8., 400.);
    assert_eq!(time.len(), 51);
    assert!((time[1].beat - 0.1006329367474004).abs() < 1e-12);
    assert_eq!(time[1].label.as_deref(), Some("0:00.1"));
    let samples = compute(&t, "FRAME", 8., 100.);
    assert_eq!(samples.len(), 5);
    assert_eq!(samples[3].beat, 4.25);
    assert_eq!(samples[3].label.as_deref(), Some("150k"));
}

#[test]
fn fractional_beats_and_rational_smpte_match_reference_labels() {
    let t = transport(
        "<timeState><smpteFrameRate>29.97</smpteFrameRate><smpteDropFrame>true</smpteDropFrame></timeState>",
        44100,
    );
    let beats = compute(&t, "BEATS", 1., 400.);
    assert_eq!(
        beats
            .iter()
            .map(|m| (m.beat, m.label.as_deref()))
            .collect::<Vec<_>>(),
        [
            (0., Some("0")),
            (0.25, Some("0.3")),
            (0.5, Some("0.5")),
            (0.75, Some("0.8")),
            (1., Some("1"))
        ]
    );
    let smpte = compute(&t, "SMPTE", 61., 100.);
    assert_eq!(smpte.len(), 61);
    assert_eq!(smpte[1].beat, 1.001);
    assert_eq!(smpte[60].beat, 60.06);
    assert_eq!(smpte[60].label.as_deref(), Some("00:01:00;02"));
}

#[test]
fn bounds_invalid_geometry_and_dense_or_sparse_meters() {
    let t = transport("", 44100);
    for unit in ["BEATS", "BBT", "TIME", "SECONDS", "FRAME", "SMPTE"] {
        for (total, scale) in [(f64::MAX, f64::MAX), (1e9, 10000.), (5., f64::MIN_POSITIVE)] {
            let marks = compute(&t, unit, total, scale);
            assert!(marks.len() <= MARK_LIMIT, "{unit}");
            assert!(
                marks.iter().all(|m| (0. ..=total).contains(&m.beat)),
                "{unit}"
            );
        }
        for (total, scale) in [(f64::NAN, 100.), (-1., 100.), (1., f64::INFINITY), (1., 0.)] {
            assert!(compute(&t, unit, total, scale).is_empty(), "{unit}");
        }
    }

    let t = transport(
        r#"<timeContext><meterMap>
            <measureMeterPair><measureNumber>1</measureNumber>
                <meter><numBeats>4294967295</numBeats><beatLength>4294967295</beatLength></meter>
            </measureMeterPair>
            <measureMeterPair><measureNumber>4294967295</measureNumber>
                <meter><numBeats>1</numBeats><beatLength>4294967295</beatLength></meter>
            </measureMeterPair>
        </meterMap></timeContext>"#,
        44100,
    );
    let dense = compute(&t, "BBT", 4., 100.);
    assert!(dense.len() > 2 && dense.len() <= MARK_LIMIT);
    assert_eq!(dense.last().unwrap().beat, 4.);
    assert_eq!(dense.last().unwrap().label.as_deref(), Some("2"));
    assert!(dense.iter().all(|m| (0. ..=4.).contains(&m.beat)));
    let sparse = compute(&t, "BBT", 2e10, 100.);
    assert!(sparse.len() <= MARK_LIMIT);
    assert!(
        sparse
            .iter()
            .all(|m| m.major && (0. ..=2e10).contains(&m.beat))
    );
}

#[test]
fn mixed_meter_keeps_all_minor_marks_when_the_complete_grid_fits() {
    let t = transport(
        r#"<timeContext><meterMap>
            <measureMeterPair><measureNumber>1</measureNumber>
                <meter><numBeats>2</numBeats><beatLength>4</beatLength></meter>
            </measureMeterPair>
            <measureMeterPair><measureNumber>301</measureNumber>
                <meter><numBeats>7</numBeats><beatLength>8</beatLength></meter>
            </measureMeterPair>
        </meterMap></timeContext>"#,
        44100,
    );
    let marks = compute(&t, "BBT", 775., 80.);
    assert_eq!(marks.len(), 951);
    assert_eq!(
        marks[600..607]
            .iter()
            .map(|m| (m.beat, m.label.as_deref(), m.major))
            .collect::<Vec<_>>(),
        [
            (600., Some("301"), true),
            (600.5, Some("301|2"), false),
            (601., Some("301|3"), false),
            (601.5, Some("301|4"), false),
            (602., Some("301|5"), false),
            (602.5, Some("301|6"), false),
            (603., Some("301|7"), false),
        ]
    );
    assert_eq!(marks.last().unwrap().beat, 775.);
}

#[test]
fn smpte_includes_end_tick_with_inverse_tempo_roundoff() {
    let t = transport("<timeContext><tempo>124</tempo></timeContext>", 44100);
    let marks = compute(&t, "SMPTE", 31., 100.);
    let last = marks.last().unwrap();
    assert_eq!(last.beat, 31.);
    assert_eq!(last.label.as_deref(), Some("00:00:15:00"));
    let before_end = compute(&t, "SMPTE", 31. - 1e-9, 100.);
    assert_eq!(
        before_end.last().unwrap().label.as_deref(),
        Some("00:00:14:14")
    );
}
