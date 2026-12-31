use super::*;
use blue_data::project::ArrangementEdit;

fn linked(xml: &str) -> String {
    xml.replacen("<channel>", r#"<channel association="1">"#, 1)
        .replacen("<name>1</name>", "<name>Lead</name>", 1)
}

#[test]
fn a_generated_track_writer_cannot_claim_the_same_source_by_display_name() {
    let xml = linked(&launcher(1))
        .replace("<name>Lead</name>", "<name>2</name>")
        .replace(
            r#"<track name="Second" uniqueId="second"/>"#,
            r#"<track name="Second" uniqueId="second">
                <instrument type="blue.orchestra.GenericInstrument" enabled="true">
                  <name>Track voice</name><instrumentText>aTone poscil p5, p4 * 2
blueMixerOut aTone, aTone</instrumentText>
                </instrument></track>"#,
        );
    let doc = load(&xml);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let csd = &score.startup.csd_text;
    assert!(csd.contains("instr 2"));
    assert_eq!(csd.matches("ga_bluemix_0_0 +=").count(), 2);
    assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_err());
    assert!(
        doc.prepare_shared_cold_mixer_routing(&score, &plan)
            .is_err()
    );
}

#[test]
fn associated_source_keeps_both_compiled_taps_across_rename_and_history() {
    let original = paired::reopened(true).project().unwrap().save_xml();
    let xml = linked(&original).replace("<name>Shared sine</name>", "<name>Lead</name>");
    let mut doc = load(&xml);
    let saved = doc.project().unwrap().save_xml();
    let prior = doc.mixer_snapshot().channels[0].clone();
    assert_eq!(prior.name, "Lead");
    assert_eq!(prior.association, "1");
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let startup = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    assert_eq!(startup.cold_delay_layout(), Some((48_000, 64)));
    let keys = doc.dynamic_route_keys();
    let rename = ArrangementEdit::Rename {
        target: doc.instrument_targets()[0].id.clone(),
        name: "Solo".into(),
    };
    let change = doc
        .submit(ProjectOperation::Arrangement(doc.arrangement_patch(rename)))
        .unwrap()
        .unwrap();
    let check = |doc: &ProjectDocument, name: &str| {
        let source = &doc.mixer_snapshot().channels[0];
        assert_eq!(source.id, prior.id);
        assert_eq!(source.name, name);
        assert_eq!(source.association, "1");
        assert_eq!(doc.dynamic_route_keys(), keys);
        assert!(startup.matches_shared_startup_layout(doc));
        assert_eq!(
            doc.live_mixer_routing_update(&startup).unwrap().graph(),
            &startup.graph
        );
        startup.live_state(&plan, doc).unwrap();
        let xml = doc.project().unwrap().save_xml();
        let reopened = load(&xml);
        assert_eq!(reopened.project().unwrap().save_xml(), xml);
        let ordinary = reopened.to_realtime_engine_plan().unwrap();
        assert!(ordinary.playback.csd_text.contains("ga_bluemix_0_0 +="));
        for metered in [false, true] {
            let (score, plan) = reopened.prepare_clips(metered, Default::default()).unwrap();
            assert_eq!(
                ordinary.can_share_mixer_with_launcher(&reopened, &plan),
                !metered
            );
            if metered {
                let meter = &score.startup.meter_binding_map.as_ref().unwrap().entries[0];
                assert_eq!(meter.display_name, name);
                assert_eq!(meter.csd_key, "0");
            }
            let gates = &score.startup.mixer_gate_bindings.as_ref().unwrap().gates;
            assert_eq!(gates[0].locator.channel_identity, "association:1");
            let prefix = score
                .startup
                .csd_text
                .split_once("\tinstr BlueMixer")
                .unwrap()
                .0;
            assert!(prefix.contains("ga_bluemix_0_0 +="));
            for routed in [
                reopened
                    .prepare_shared_mixer_routing(&score, &plan)
                    .unwrap(),
                reopened
                    .prepare_shared_cold_mixer_routing(&score, &plan)
                    .unwrap(),
            ] {
                assert!(routed.csd_text.starts_with(prefix));
                assert_eq!(routed.graph, startup.graph);
                let source = &reopened.mixer_snapshot().channels[0];
                let owners = routed.dynamic_owners().unwrap();
                for (i, entry) in [&source.pre[0], &source.post[0]].into_iter().enumerate() {
                    let owner = &owners.controls()[i];
                    assert_eq!(owner.owner, entry.id);
                    assert_eq!(
                        owner.parameter_id,
                        entry.send.as_ref().unwrap().parameter_id
                    );
                }
            }
        }
    };
    check(&doc, "Solo");
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    check(&doc, "Lead");
    doc.replay(&redo.inverse).unwrap();
    check(&doc, "Solo");
}

#[test]
fn historical_unlinked_name_and_element_associations_survive_reload() {
    let original = launcher(1);
    for xml in [
        original.clone(),
        original.replacen("<channel>", r#"<channel association="null">"#, 1),
        original.replacen("<channel>", r#"<channel association="">"#, 1),
        linked(&original).replace(
            r#"<channel association="1">"#,
            "<channel><association>1</association>",
        ),
    ] {
        let canonical = load(&xml).project().unwrap().save_xml();
        let doc = load(&canonical);
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_ok());
        assert_eq!(doc.project().unwrap().save_xml(), canonical);
    }
}

#[test]
fn display_name_does_not_override_missing_or_competing_source_links() {
    let xml = launcher(1);
    let conflict = xml.replacen("<channel>", r#"<channel association="2">"#, 1);
    // Ordinary generation deliberately keeps its historical name fallback.
    assert!(
        load(&conflict)
            .to_realtime_engine_plan()
            .unwrap()
            .playback
            .csd_text
            .contains("ga_bluemix_0_0 +=")
    );
    for input in [
        conflict,
        xml.replacen("<name>1</name>", "<name>Lead</name>", 1),
        xml.replacen("<channel>", r#"<channel association=" 1 ">"#, 1),
        linked(&xml)
            .replace(r#"uniqueId="first""#, r#"uniqueId="1""#)
            .replace(r#"trackId="first""#, r#"trackId="1""#),
        linked(&xml).replacen("<channel>", r#"<channel association="1">"#, 1),
        xml.replace(
            r#"<channelList list="channels">"#,
            r#"<channelListGroups><channelList listName="Tracks">"#,
        )
        .replace("</channelList>", "</channelList></channelListGroups>"),
    ] {
        let doc = load(&input);
        let before = doc.project().unwrap().save_xml();
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_err());
        assert!(
            doc.prepare_shared_cold_mixer_routing(&score, &plan)
                .is_err()
        );
        assert_eq!(score.startup.csd_text, plan.playback.csd_text);
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
    let mut doc = ProjectDocument::default();
    let malformed = linked(&xml).replace(
        "<name>Lead</name>",
        "<name>Lead</name><association>1</association>",
    );
    assert!(!doc.load_xml(&malformed, "conflict.blue", "conflict").ok);
}
