use blue_data::project::{
    CsoundScoreImport, ProjectCodeField, ProjectDocument, import_csd, import_orc_sco,
};

const ORC: &str = r#"
sr = 48000
kr = 1000
nchnls = 2
0dbfs = 1
nchnls_i = 1
/* instr fake
endin */
instr 1, 2 ; Sine
aSound oscili 0.1, p4
out aSound, aSound
endin
"#;

#[test]
fn preprocessor_conditions_do_not_become_active_during_extraction() {
    let mode = CsoundScoreImport::Global;
    for orc in [
        "#ifdef NEVER\ninstr 1\nout 0.9\nendin\n#endif",
        "  #ifdef UNUSED\nsr = 12000\n#endif",
    ] {
        assert!(
            import_orc_sco(orc, SCO, "guard", mode)
                .unwrap_err()
                .contains("preprocessor")
        );
    }
    assert!(
        import_orc_sco(ORC, " #ifdef NEVER\nt 0 160\n#endif", "guard", mode)
            .unwrap_err()
            .contains("preprocessor")
    );
    let comments = format!("; #ifdef test\n/* #include */\nSmsg = \"#endif\"\n{ORC}");
    assert!(import_orc_sco(&comments, SCO, "comments", mode).is_ok());
}

const SCO: &str = r#"
f 1 0 4096 10 1
i1 0 0.5 220
i2 2 1 330
i1 3 1 440
e
"#;

fn loaded(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "import.blue", "import");
    assert!(report.ok, "{:?}", report.diagnostics);
    document
}

#[test]
fn csd_and_paired_imports_preserve_settings_and_reopen() {
    let csd = format!(
        "<CsoundSynthesizer>\n<CsOptions>-odac -m0</CsOptions>\n<CsInstruments>{ORC}</CsInstruments>\n<CsScore>{SCO}</CsScore>\n</CsoundSynthesizer>",
    );
    let imported = import_csd(&csd, "Source & '<name>'", CsoundScoreImport::Global).unwrap();
    assert!(imported.has_options);
    assert_eq!(
        import_orc_sco(ORC, SCO, "Source & '<name>'", CsoundScoreImport::Global).unwrap(),
        imported.xml
    );
    let document = loaded(&imported.xml);
    let project = document.project().unwrap();
    assert_eq!(project.view().title, "Source & '<name>'");
    let canonical = project.checked_save_xml().unwrap();
    for xml in [&imported.xml, &canonical] {
        assert!(xml.starts_with(r#"<blueData version="2.10.1">"#));
    }
    let reopened = loaded(&canonical);
    assert_eq!(reopened.project().unwrap().save_xml(), canonical);
    let code = |field| reopened.project_code(field).unwrap();
    assert!(code(ProjectCodeField::GlobalOrchestra).contains("nchnls_i = 1"));
    assert_eq!(code(ProjectCodeField::Tables), "f 1 0 4096 10 1\n");
    assert!(code(ProjectCodeField::GlobalScore).contains("i2 2 1 330"));
    let realtime = reopened.project().unwrap().to_csd().unwrap();
    let disk = reopened.project().unwrap().to_disk_csd().unwrap();
    for csd in [realtime, disk] {
        assert!(csd.contains("sr=48000"), "{}", csd);
        assert!(csd.contains("ksmps=48"), "{}", csd);
        assert!(csd.contains("0dbfs=1"), "{}", csd);
        assert!(csd.contains("instr 1") && csd.contains("instr 2"));
        assert!(csd.contains("i2 2 1 330"));
        assert!(!csd.contains("-odac"));
    }
}

#[test]
fn score_object_modes_have_equivalent_notes_with_independent_placements() {
    let import = |mode| {
        let xml = import_orc_sco(ORC, SCO, "Score", mode).unwrap();
        loaded(&xml)
    };
    let single = import(CsoundScoreImport::SingleObject);
    let per_instrument = import(CsoundScoreImport::PerInstrument);
    assert_eq!(single.score_targets().len(), 1);
    let targets = per_instrument.score_targets();
    assert_eq!(targets.len(), 2);
    assert!(targets[0].text.contains("i1 3 1 440"));
    assert!(targets[1].text.contains("i2 0 1 330"));
    let generate = |document: &ProjectDocument| document.project().unwrap().to_csd().unwrap();
    let events = |text: String| {
        let mut events: Vec<_> = text
            .lines()
            .filter(|line| line.starts_with("i1\t") || line.starts_with("i2\t"))
            .map(str::to_owned)
            .collect();
        events.sort();
        assert_eq!(events.len(), 3);
        events
    };
    assert_eq!(events(generate(&single)), events(generate(&per_instrument)));
}

#[test]
fn malformed_envelopes_and_unsafe_loss_are_reported() {
    let broken = "<CsoundSynthesizer><CsInstruments>instr 1</CsInstruments></CsoundSynthesizer>";
    assert!(
        import_csd(broken, "Broken", CsoundScoreImport::Global)
            .err()
            .unwrap()
            .contains("CsScore")
    );
    assert!(
        import_orc_sco("instr 1", SCO, "Broken", CsoundScoreImport::Global)
            .unwrap_err()
            .contains("endin")
    );
    assert!(
        import_orc_sco(
            "instr 1, 01\nendin",
            SCO,
            "Broken",
            CsoundScoreImport::Global
        )
        .unwrap_err()
        .contains("Duplicate")
    );
    assert!(
        import_orc_sco(
            ORC,
            "i1 0 1\ns\ni2 1 1",
            "Sections",
            CsoundScoreImport::SingleObject
        )
        .unwrap_err()
        .contains("Global Score")
    );
    let global = import_orc_sco(
        ORC,
        "i1 0 1\ns\ni2 1 1",
        "Sections",
        CsoundScoreImport::Global,
    )
    .unwrap();
    assert!(global.contains("i1 0 1\ns\ni2 1 1"));
}

#[test]
fn structural_keywords_inside_comments_and_strings_do_not_terminate_sections() {
    let csd = r#"<CsoundSynthesizer>
<CsInstruments>
instr 1
SName = "</CsInstruments>"
/* endin */
prints "endin"
endin
</CsInstruments>
<CsScore>
i1 0 1 ; </CsScore>
</CsScore>
</CsoundSynthesizer>"#;
    let result = import_csd(csd, "Quoted", CsoundScoreImport::Global).unwrap();
    let document = loaded(&result.xml);
    assert!(
        document
            .project()
            .unwrap()
            .view()
            .instrument_text
            .unwrap()
            .contains("\"</CsInstruments>\"")
    );
}

#[test]
fn compact_tempo_import_preserves_steps_and_rejects_incomplete_tables() {
    let import = |score| import_orc_sco(ORC, score, "Tempo import", CsoundScoreImport::Global);
    let compact = import("t0 160 4 160 4 120\ni1 0 5 220").unwrap();
    let spaced = import("t 0 160 4 160 4 120\ni1 0 5 220").unwrap();
    assert_eq!(
        loaded(&compact).to_csd().unwrap(),
        loaded(&spaced).to_csd().unwrap()
    );
    assert!(import("t0 160 4").is_err());
}

#[test]
fn generated_blue_csd_with_tempo_reopens_and_builds_an_engine_plan_in_each_mode() {
    let source = import_orc_sco(
        ORC,
        "f 1 0 4096 10 1\nt 0 160 4 160 4 120 ; step to 120\ni1 0 5 220\ni2 1 2 330\ne\n",
        "Tempo import",
        CsoundScoreImport::Global,
    )
    .unwrap();
    let authored = loaded(&source);
    let engine = authored.to_realtime_engine_plan().unwrap();
    assert!(
        engine
            .playback
            .csd_text
            .contains("t 0 160.0 4.0 160.0 4.0 120.0")
    );
    let exported = authored.to_csd().unwrap();
    assert!(exported.starts_with(";\n; \"Tempo import\""));
    let commented = exported.replace("120.0\n", "120.0 ; authored comment\n");
    for mode in [
        CsoundScoreImport::Global,
        CsoundScoreImport::SingleObject,
        CsoundScoreImport::PerInstrument,
    ] {
        let imported = import_csd(&commented, "Reimport", mode).unwrap();
        let loaded_project = loaded(&imported.xml);
        let saved = loaded_project
            .project()
            .unwrap()
            .checked_save_xml()
            .unwrap();
        assert!(
            !loaded_project
                .project_code(ProjectCodeField::GlobalScore)
                .unwrap()
                .lines()
                .any(|line| line.starts_with('t'))
        );
        let reopened = loaded(&saved);
        let engine = reopened.to_realtime_engine_plan().unwrap();
        assert!(
            engine
                .playback
                .csd_text
                .contains("t 0 160.0 4.0 160.0 4.0 120.0")
        );
        assert!(
            reopened
                .to_disk_csd()
                .unwrap()
                .contains("t 0 160.0 4.0 160.0 4.0 120.0")
        );
    }
}

#[test]
fn multiline_comments_cannot_cross_moved_orchestra_or_score_boundaries() {
    for orc in [
        "instr 1 /*\n out 0.9\n*/ endin",
        "sr = 48000 /*\n out 0.9\n*/ nchnls = 2\ninstr 1\nendin",
        "instr 1\nout 0\n/* comment\n*/ endin",
        "instr 1\nout 0\nendin /* comment\n*/",
    ] {
        let error = import_orc_sco(orc, SCO, "Comment", CsoundScoreImport::Global).unwrap_err();
        assert!(error.contains("multiline"), "{error}");
    }
    for score in [
        "f 1 0 4096 10 1 /*\ni2 1 1 330\n*/\ni1 1 1 220",
        "t 0 160 /*\n h 3 7\n*/\ni1 1 1 220",
        "i1 0 1 220 /*\n h 3 7\n*/\ni2 1 1 330",
    ] {
        let error =
            import_orc_sco(ORC, score, "Comment", CsoundScoreImport::SingleObject).unwrap_err();
        assert!(error.contains("multiline"), "{error}");
    }
}

#[test]
fn duplicate_instrument_bodies_and_score_text_are_bounded_before_xml_write() {
    let ids = (1..=65)
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let many_aliases = format!("instr {ids}\nendin");
    let error =
        import_orc_sco(&many_aliases, SCO, "Alias bound", CsoundScoreImport::Global).unwrap_err();
    assert!(error.contains("alias or arrangement"), "{error}");

    let ids = (1..=64)
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let expanded = format!("instr {ids}\nprints \"{}\"\nendin", "&".repeat(60_000));
    let error =
        import_orc_sco(&expanded, SCO, "Expanded bodies", CsoundScoreImport::Global).unwrap_err();
    assert!(error.contains("XML limit"), "{error}");

    let oversized_score = format!("; {}\ni1 0 1 220", "&".repeat(3_400_000));
    let error = import_orc_sco(
        ORC,
        &oversized_score,
        "Expanded score",
        CsoundScoreImport::Global,
    )
    .unwrap_err();
    assert!(error.contains("XML limit"), "{error}");
}
