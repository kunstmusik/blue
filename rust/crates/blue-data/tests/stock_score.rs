use blue_data::project::ProjectDocument;
const SINE: &str = include_str!("../../../fixtures/sine.blue");
fn project(extra: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let xml = SINE.replace("</blueData>", &format!("{extra}</blueData>"));
    let report = doc.load_xml(&xml, "test.blue", "same-namespace");
    assert!(report.ok, "{report:?}");
    doc
}

#[test]
fn stock_score_preserves_ordinary_score_and_never_rebinds_a_foreign_plan() {
    let doc = project("");
    let fallback = doc.to_realtime_engine_plan().unwrap();
    let original = fallback.playback.csd_text.clone();
    let stock = doc.clone().prepare_stock_score(&fallback).unwrap();
    let declaration = ";@blue-score-host-v1\n;@blue-score-clips-v2\n;@blue-clip-targets\n;@blue-score-shared-v1\n;@blue-score-shared-stock-v1\n";
    assert!(
        stock
            .plan
            .playback
            .csd_text
            .contains(&format!("<CsInstruments>\n{declaration}"))
    );
    assert_eq!(
        stock.plan.playback.csd_text.replacen(declaration, "", 1),
        original
    );
    assert_eq!(fallback.playback.csd_text, original);
    assert_eq!(stock.end_beat, 0.);
    assert_eq!(stock.tempo[0].bpm, 60.);
    assert!(doc.prepare_stock_score(&stock.plan).is_err());
    assert!(project("").prepare_stock_score(&fallback).is_err());
    let mut stale = fallback.clone();
    stale.revision += 1;
    assert!(doc.prepare_stock_score(&stale).is_err());
}

#[test]
fn stock_score_offsets_pass_clock_and_declines_looping_or_empty_boundaries() {
    let doc = project("<renderStartTime>0.5</renderStartTime><renderEndTime>1.5</renderEndTime>");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let stock = doc.prepare_stock_score(&plan).unwrap();
    assert_eq!(stock.end_beat, 1.5);
    assert_eq!(
        stock.tempo.iter().map(|p| p.beat).collect::<Vec<_>>(),
        [0., 0.5]
    );
    for extra in [
        "<loopRendering>true</loopRendering>",
        "<renderStartTime>1</renderStartTime><renderEndTime>1</renderEndTime>",
    ] {
        let doc = project(extra);
        let plan = doc.to_realtime_engine_plan().unwrap();
        assert!(doc.prepare_stock_score(&plan).is_err());
    }
}

#[test]
fn stock_score_position_uses_compiled_tempo_and_declines_duplicate_beats() {
    let timed = project("<globalOrcSco><globalSco>t 0 120 2 60</globalSco></globalOrcSco>");
    let plan = timed.to_realtime_engine_plan().unwrap();
    let pass = timed.prepare_stock_score(&plan).unwrap();
    assert_eq!(
        pass.tempo
            .iter()
            .map(|p| (p.beat, p.bpm))
            .collect::<Vec<_>>(),
        [(0., 120.), (2., 60.)]
    );
    assert_eq!(pass.plan.playhead(1.5), 2.);
    let stepped = project("<globalOrcSco><globalSco>t 0 120 1 120 1 60</globalSco></globalOrcSco>");
    let plan = stepped.to_realtime_engine_plan().unwrap();
    assert!(stepped.prepare_stock_score(&plan).is_err());
}
