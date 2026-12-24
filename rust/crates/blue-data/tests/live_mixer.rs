use blue_data::project::{
    CsdOptions, EffectEdit, LiveEdit, LiveMixerCandidate, LiveMixerProcessor, MixerChannelKind,
    MixerEdit, MixerTap, ProjectChange, ProjectDocument, ProjectOperation,
};
use std::collections::HashMap;

const PROJECT: &str = include_str!("../../../fixtures/automation-gain.blue");
const GAIN: &str = "aout1 = ain1 * 0.123456789012345\naout2 = 0.5 * ain2 ; right";

fn load(input: &str, id: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(input, "test.blue", id);
    assert!(report.ok, "{report:?}");
    document
}

fn edit(document: &mut ProjectDocument, edit: MixerEdit) -> ProjectChange {
    document
        .submit(ProjectOperation::Mixer(document.mixer_patch(edit)))
        .unwrap()
        .unwrap()
}

fn add(document: &mut ProjectDocument, tap: MixerTap, code: &str) -> ProjectChange {
    let channel = document
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    edit(
        document,
        MixerEdit::AddEffect {
            channel,
            tap,
            edits: vec![EffectEdit::Definition {
                name: "Stereo attenuation".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: code.into(),
                comments: String::new(),
            }],
        },
    )
}

fn gain(projected: LiveMixerCandidate) -> LiveMixerProcessor {
    assert_eq!(projected.processors.len(), 1);
    projected.processors.into_iter().next().unwrap()
}

#[test]
fn startup_preserves_stock_score_and_controls_and_dispatches_at_master_post() {
    let document = load(PROJECT, "mixer");
    let mut host = |_| panic!("the fixture does not need a score host");
    let plan = document
        .compile_playback_with_host(
            false,
            &HashMap::new(),
            CsdOptions {
                emit_metering: true,
            },
            &mut host,
        )
        .unwrap();
    let original = plan.playback.csd_text.clone();
    assert!(plan.playback.meter_binding_map.is_some());
    let before = document.project().unwrap().save_xml();
    let startup = document.prepare_live_mixer_startup(&plan).unwrap();
    assert!(startup.matches_plan(&plan.clone()));
    assert!(!startup.matches_plan(&document.to_realtime_engine_plan().unwrap()));
    let stock_score = original.split_once("<CsScore>").unwrap().1;
    let live_score = startup.csd_text.split_once("<CsScore>").unwrap().1;
    assert_eq!(stock_score, live_score);
    assert_eq!(plan.playback.csd_text, original);
    assert_eq!(document.project().unwrap().save_xml(), before);
    assert!(!original.contains(";@blue-live-mixer-"));
    assert!(
        !document
            .to_disk_csd()
            .unwrap()
            .contains(";@blue-live-mixer-")
    );
    assert_eq!((startup.site_count, startup.post_site), (4, 3));
    assert_eq!(
        startup.csd_text.matches(";@blue-live-mixer-site\n").count(),
        startup.site_count
    );
    let body = startup.csd_text.split_once("instr BlueMixer").unwrap().1;
    let index = |text| body.find(text).unwrap_or_else(|| panic!("missing {text}"));
    assert!(index("blueMixerBind") < index("kMixGateStep init"));
    assert!(index("ga_bluesub_Master_1 *= ktempdb") < index("kMixCount blueMixerCount 3"));
    assert!(
        index("kMixCount blueMixerCount 3")
            < index("ga_bluesub_Master_0 = ga_bluesub_Master_0 * kMixGateState_1")
    );
    assert!(index("outc ga_bluesub_Master_0") < index("blueMixerEnd"));
    assert_eq!(
        document.live_mixer_candidate(&startup).unwrap(),
        LiveMixerCandidate::default()
    );
}

#[test]
fn insert_bypass_remove_and_history_preserve_the_gain_owner() {
    let mut document = load(PROJECT, "mixer");
    let plan = document.to_realtime_engine_plan().unwrap();
    let startup = document.prepare_live_mixer_startup(&plan).unwrap();
    let added = add(&mut document, MixerTap::Post, GAIN);
    assert_eq!(added.inverse.live_edit(), Some(LiveEdit::MixerEffects));
    let original = gain(document.live_mixer_candidate(&startup).unwrap());
    assert_eq!(
        original.lanes.map(|lane| lane.gain),
        [0.123456789012345, 0.5]
    );
    assert!(original.enabled);
    let (_, source) = original.cold_definition();
    assert!(source.contains("gaBlueMixerColdOut1 = gaBlueMixerColdIn1 * 0.123456789012345"));
    assert!(source.contains("gaBlueMixerColdOut2 = gaBlueMixerColdIn2 * 0.5"));
    assert!(
        document
            .to_disk_csd()
            .unwrap()
            .contains("opcode blueEffect0")
    );
    assert!(document.prepare_live_mixer_startup(&plan).is_err());

    let bypassed = edit(
        &mut document,
        MixerEdit::SetEntryEnabled {
            target: original.key.clone(),
            enabled: false,
        },
    );
    assert_eq!(bypassed.inverse.live_edit(), Some(LiveEdit::Bypass));
    let bypass = gain(document.live_mixer_candidate(&startup).unwrap());
    assert!(!bypass.enabled);
    assert_eq!((&bypass.key, bypass.lanes), (&original.key, original.lanes));

    let removed = edit(
        &mut document,
        MixerEdit::RemoveEntry {
            target: original.key.clone(),
        },
    );
    assert_eq!(removed.inverse.live_edit(), Some(LiveEdit::MixerEffects));
    assert_eq!(
        document.live_mixer_candidate(&startup).unwrap(),
        LiveMixerCandidate::default()
    );
    let removal_redo = document.replay(&removed.inverse).unwrap();
    assert_eq!(
        gain(document.live_mixer_candidate(&startup).unwrap()),
        bypass
    );
    document.replay(&bypassed.inverse).unwrap();
    assert_eq!(
        gain(document.live_mixer_candidate(&startup).unwrap()),
        original
    );

    let mut branch = load(PROJECT, "another");
    assert!(branch.live_mixer_candidate(&startup).is_err());
    assert!(branch.prepare_live_mixer_startup(&plan).is_err());
    branch.load_xml("<bad/>", "bad.blue", "mixer");
    assert!(branch.live_mixer_candidate(&startup).is_err());
    assert_eq!(
        removal_redo.inverse.live_edit(),
        Some(LiveEdit::MixerEffects)
    );
}

#[test]
fn applying_code_after_adding_an_empty_effect_can_be_adopted_and_undone() {
    let mut document = load(PROJECT, "mixer");
    let plan = document.to_realtime_engine_plan().unwrap();
    let startup = document.prepare_live_mixer_startup(&plan).unwrap();
    add(&mut document, MixerTap::Post, "");
    assert!(document.live_mixer_candidate(&startup).is_err());
    let key = document.mixer_snapshot().channels[1].post[0].id.clone();
    let change = edit(
        &mut document,
        MixerEdit::EditEffect {
            target: key.clone(),
            edits: vec![EffectEdit::Definition {
                name: "Modified gain".into(),
                inputs: 2,
                outputs: 2,
                modern: false,
                code: GAIN.into(),
                comments: String::new(),
            }],
        },
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::MixerEffects));
    assert_eq!(
        gain(document.live_mixer_candidate(&startup).unwrap()).key,
        key
    );
    let redo = document.replay(&change.inverse).unwrap();
    assert_eq!(redo.inverse.live_edit(), Some(LiveEdit::MixerEffects));
    assert!(document.live_mixer_candidate(&startup).is_err());
    let undo = document.replay(&redo.inverse).unwrap();
    assert_eq!(undo.inverse.live_edit(), Some(LiveEdit::MixerEffects));
    assert_eq!(
        gain(document.live_mixer_candidate(&startup).unwrap()).key,
        key
    );
}

#[test]
fn stereo_sum_and_difference_have_the_same_startup_and_cold_lanes() {
    use blue_data::project::LiveMixerInput;
    let mut doc = load(PROJECT, "stereo");
    add(
        &mut doc,
        MixerTap::Post,
        "aout1 = (ain1 + ain2) * 0.5\naout2 = 0.5 * (ain1-ain2)",
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    let processor = gain(doc.live_mixer_candidate(&startup).unwrap());
    assert_eq!(
        processor.lanes.map(|lane| lane.input),
        [LiveMixerInput::Sum, LiveMixerInput::LeftMinusRight]
    );
    assert!(
        startup
            .csd_text
            .contains("(ga_bluesub_Master_0 + ga_bluesub_Master_1) * 0.5")
    );
    assert!(
        processor
            .cold_definition()
            .1
            .contains("(gaBlueMixerColdIn1 - gaBlueMixerColdIn2) * 0.5")
    );
}

#[test]
fn unsupported_shapes_and_unrelated_dependencies_remain_deferred() {
    for code in [
        "aout1 = ain1 + ain2 * 0.5\naout2 = ain2",
        "aout1 = ain1 - (ain2 * 0.5)\naout2 = ain2",
        "aout1 = (ain1 - ain2) * gkAmount\naout2 = ain2",
        "aout1 = (ain1 + ain2 + ain2) * 0.5\naout2 = ain2",
        "aout1 = ain1 * gkVolume\naout2 = ain2",
        "aout1 = ain1\naout1 = ain2",
        "aout1 = ain1\naout2 = ain2 * 1e999",
        "aout1 = ain1\naout2 = ain2\nprint 1",
    ] {
        let mut document = load(PROJECT, "mixer");
        let plan = document.to_realtime_engine_plan().unwrap();
        let startup = document.prepare_live_mixer_startup(&plan).unwrap();
        add(&mut document, MixerTap::Post, code);
        assert!(
            document
                .live_mixer_candidate(&startup)
                .unwrap_err()
                .message
                .contains("lane format")
        );
    }

    // Effects added elsewhere wait for the next Play. Master Post stays live.
    let mut document = load(PROJECT, "mixer");
    let plan = document.to_realtime_engine_plan().unwrap();
    let startup = document.prepare_live_mixer_startup(&plan).unwrap();
    let unrelated = add(&mut document, MixerTap::Pre, GAIN);
    add(&mut document, MixerTap::Post, GAIN);
    assert_eq!(
        document
            .live_mixer_candidate(&startup)
            .unwrap()
            .processors
            .len(),
        1
    );
    let nonempty = document.to_realtime_engine_plan().unwrap();
    assert!(document.prepare_live_mixer_startup(&nonempty).is_err());
    assert_eq!(unrelated.inverse.live_edit(), Some(LiveEdit::Compiled));

    let panning = PROJECT.replace("<mixer>", "<mixer panningEnabled=\"true\">");
    let document = load(&panning, "mixer");
    let plan = document.to_realtime_engine_plan().unwrap();
    assert!(document.prepare_live_mixer_startup(&plan).is_err());
}

#[test]
fn controls_do_not_block_removal_and_unqualified_rates_stay_ordinary() {
    for rate in ["999", "44100.5", "1000001"] {
        let mut xml = PROJECT.to_owned();
        xml = xml.replacen("44100", rate, 1);
        let doc = load(&xml, "rate");
        let plan = doc.to_realtime_engine_plan().unwrap();
        assert!(doc.prepare_live_mixer_startup(&plan).is_err());
    }
    let mut doc = load(PROJECT, "fader");
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    add(&mut doc, MixerTap::Post, GAIN);
    let target = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: target.clone(),
            level: -12.,
        },
    );
    edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target,
            muted: Some(true),
            solo: None,
        },
    );
    let key = gain(doc.live_mixer_candidate(&startup).unwrap()).key;
    edit(&mut doc, MixerEdit::RemoveEntry { target: key });
    assert_eq!(
        doc.live_mixer_candidate(&startup).unwrap(),
        LiveMixerCandidate::default()
    );
}

#[test]
fn qualified_initial_chain_is_emitted_in_authored_order_with_only_enabled_owners() {
    let mut doc = load(PROJECT, "existing-post");
    add(&mut doc, MixerTap::Post, GAIN);
    add(&mut doc, MixerTap::Post, "aout1 = ain2\naout2 = ain1");
    let master = doc
        .mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap();
    let snapshot = doc.mixer_snapshot();
    let post = &snapshot
        .channels
        .iter()
        .find(|strip| strip.id == master)
        .unwrap()
        .post;
    let [gain, swap] = post.as_slice() else {
        panic!("expected two inserts")
    };
    let change = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: gain.id.clone(),
            enabled: false,
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
    assert_eq!(
        startup.initial(),
        &doc.live_mixer_candidate(&startup).unwrap()
    );
    let [gain, processor] = startup.initial().processors.as_slice() else {
        panic!("expected both entries")
    };
    assert!(!gain.enabled);
    assert_eq!(processor.key, swap.id);
    assert!(startup.csd_text.contains(";@blue-live-mixer-site 1\n"));
    let stock = plan
        .playback
        .csd_text
        .split_once("instr BlueMixer")
        .unwrap()
        .1;
    let live = startup.csd_text.split_once("instr BlueMixer").unwrap().1;
    // The mixer block only: the unused probe of the stock text stays behind.
    let live = live.split_once("endin").unwrap().0;
    assert!(stock.contains("blueEffect0("));
    assert!(!live.contains("blueEffect0("));
    assert!(live.contains("aMixWet1 = ga_bluesub_Master_1 * 1"));
    assert!(live.contains("aMixWet2 = ga_bluesub_Master_0 * 1"));
    doc.replay(&change.inverse).unwrap();
    assert!(doc.live_mixer_candidate(&startup).unwrap().processors[0].enabled);
    assert!(doc.prepare_live_mixer_startup(&plan).is_err());

    for _ in 0..3 {
        add(&mut doc, MixerTap::Post, GAIN);
    }
    assert!(
        doc.live_mixer_candidate(&startup)
            .unwrap_err()
            .message
            .contains("up to 4")
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert!(doc.prepare_live_mixer_startup(&plan).is_err());
    assert!(plan.playback.csd_text.contains("blueEffect4("));
}
