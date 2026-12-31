use blue_data::project::{NoteProcessor, ProjectDocument};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

fn chain(body: &str) -> String {
    format!("<noteProcessorChain>{body}</noteProcessorChain>")
}

fn processor(kind: &str, fields: &str) -> String {
    format!(r#"<noteProcessor type="{kind}Processor">{fields}</noteProcessor>"#)
}

fn project(processors: &str, notes: &str) -> String {
    SINE.replace("i1 0 2 440 0.2", notes)
        .replace(
            "<name>Sine Phrase</name>",
            "<name>Sine Phrase</name><timeBehavior>2</timeBehavior>",
        )
        .replace(
            "</soundLayer>",
            &format!("{}</soundLayer>", chain(processors)),
        )
}

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "mappings.blue", "test");
    assert!(report.ok, "{report:?}");
    doc
}

fn fields(csd: &str) -> Vec<Vec<f64>> {
    csd.lines()
        .filter_map(|line| line.strip_prefix("i1\t"))
        .map(|line| {
            line.split('\t')
                .map(|value| value.parse().unwrap())
                .collect()
        })
        .collect()
}

#[test]
fn seeded_processors_match_java_draw_order_and_reset_each_run() {
    let range = "<min>-1</min><max>1</max><seedUsed>true</seedUsed><seed>\u{feff}+000</seed>";
    let processors = processor("RandomAdd", range) + &processor("RandomMultiply", range);
    let doc = load(&project(
        &processors,
        "i1 0 0.5 3 0.1\ni1 1 0.5 4 0.1\ni1 2 0.5 5 0.1",
    ));
    let authored = doc.project().unwrap().save_xml();
    assert!(authored.contains("<seed>0</seed>"));
    assert_eq!(NoteProcessor::parse_seed("\u{0085}7"), None);
    let csd = doc.to_csd().unwrap();
    let values = fields(&csd);
    assert_eq!(values.len(), 3);
    // java.util.Random(0).nextDouble() first three values.
    for ((note, initial), draw) in values.iter().zip([3., 4., 5.]).zip([
        0.730967787376657,
        0.24053641567148587,
        0.6374174253501083,
    ]) {
        let sample = draw * 2. - 1.;
        assert_eq!(note[2], (initial + sample) * sample);
    }
    assert_eq!(doc.to_csd().unwrap(), csd);
    assert_eq!(load(&authored).to_csd().unwrap(), csd);
}

#[test]
fn line_processors_read_local_beats_hold_the_tail_and_keep_duplicate_order() {
    let line = " 0 1\t1 2  1 7\n2 9 ";
    let processors = processor("LineAdd", &format!("<lineAddString>{line}</lineAddString>"))
        + &processor(
            "LineMultiply",
            "<lineMultiplyString>0 2</lineMultiplyString>",
        );
    let doc = load(&project(
        &processors,
        "i1 0 0.5 1 0.1\ni1 0.5 0.5 1 0.1\ni1 1 0.5 1 0.1\ni1 3 0.5 1 0.1",
    ));
    let csd = doc.to_csd().unwrap();
    let values: Vec<_> = fields(&csd).iter().map(|note| note[2]).collect();
    assert_eq!(values, [4., 5., 16., 20.]);
    let xml = doc.project().unwrap().save_xml();
    assert!(xml.contains(&format!("<lineAddString>{line}</lineAddString>")));
    assert_eq!(load(&xml).to_csd().unwrap(), csd);

    let later = processor("LineAdd", "<lineAddString>1 2 4 5</lineAddString>");
    let error = load(&project(&later, "i1 0 0.5 1 0.1"))
        .to_csd()
        .unwrap_err();
    assert!(error.message.contains("beat out of range"));
}

#[test]
fn time_warp_matches_average_tempo_and_keeps_raw_tied_p3() {
    let warp = processor("TimeWarp", "<timeWarpString>0 60 4 120</timeWarpString>");
    let notes = "i1 0 -1 1 0.1\ni1 3 2 1 0.1\ni1 5 1 1 0.1";
    let warped = fields(&load(&project(&warp, notes)).to_csd().unwrap());
    assert_eq!(warped.len(), 3);
    let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-12, "{a} != {b}");
    close(warped[0][0], 0.);
    assert_eq!(warped[0][1], -0.6666666667);
    close(warped[1][0], 2.);
    assert_eq!(warped[1][1], 1.1666666667);
    close(warped[2][0], 19. / 6.);
    close(warped[2][1], 0.5);

    let after = warp
        + &processor(
            "blue.noteProcessor.Multiply",
            "<pfield>3</pfield><value>1</value>",
        );
    let raw = fields(&load(&project(&after, notes)).to_csd().unwrap());
    assert_eq!(
        raw.iter().map(|note| note[1]).collect::<Vec<_>>(),
        [-1., 2., 1.]
    );
}

#[test]
fn inactive_seed_metadata_round_trips_without_random_execution() {
    let random = processor(
        "RandomMultiply",
        "<seedUsed>false</seedUsed><seed> -9223372036854775808 </seed>",
    );
    let xml = format!(
        r#"<noteProcessorChainMap><npc name="Dormant">{}</npc></noteProcessorChainMap></blueData>"#,
        chain(&random),
    );
    let doc = load(&SINE.replace("</blueData>", &xml));
    let authored = doc.project().unwrap().save_xml();
    assert!(authored.contains("<seedUsed>false</seedUsed>"));
    assert!(authored.contains("<seed>-9223372036854775808</seed>"));
    assert_eq!(load(&authored).project().unwrap().save_xml(), authored);
    assert_eq!(doc.to_csd().unwrap(), load(SINE).to_csd().unwrap());
    let active = load(&project(&random, "i1 0 0.5 1 0.1"));
    assert!(
        active
            .to_csd()
            .unwrap_err()
            .message
            .contains("enabled seed")
    );
    assert!(
        active
            .to_disk_csd()
            .unwrap_err()
            .message
            .contains("enabled seed")
    );

    let wire = serde_json::to_value(NoteProcessor::RandomAdd {
        field: 4,
        min: 0.,
        max: 1.,
        seed: i64::MAX.to_string(),
        seed_used: false,
    })
    .unwrap();
    assert_eq!(wire["seedUsed"], false);
    assert_eq!(wire["seed"], i64::MAX.to_string());
    assert!(wire.get("seed_used").is_none());
}

#[test]
fn invalid_new_processor_fields_are_rejected_during_xml_load() {
    for (kind, settings) in [
        (
            "RandomAdd",
            "<seedUsed>false</seedUsed><seed>9223372036854775808</seed>",
        ),
        ("RandomMultiply", "<min>2</min>"),
        ("RandomMultiply", "<pfield>0</pfield>"),
        ("LineAdd", "<lineAddString>2 3 1 4</lineAddString>"),
        (
            "LineMultiply",
            "<lineMultiplyString>0 1 2</lineMultiplyString>",
        ),
        ("TimeWarp", "<timeWarpString>0 0</timeWarpString>"),
        ("TimeWarp", "<timeWarpString>0 Infinity</timeWarpString>"),
    ] {
        let xml = project(&processor(kind, settings), "i1 0 1 1 0.1");
        let report = ProjectDocument::default().load_xml(&xml, "invalid.blue", "test");
        assert!(!report.ok, "{kind} accepted {settings}");
        assert!(
            report
                .diagnostics
                .last()
                .unwrap()
                .issue
                .path
                .contains("noteProcessor[1]")
        );
    }
}
