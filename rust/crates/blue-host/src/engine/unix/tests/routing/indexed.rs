//! Independent wire expectations for indexed startup, recovery and later edits.
use super::*;
use blue_data::project::{
    EffectEdit, LiveMixerRoutingStartup, MixerEdit, MixerTap, ProjectDocument, ProjectOperation,
};

fn edit(doc: &mut ProjectDocument, edit: MixerEdit) {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
        .unwrap()
        .unwrap();
}

fn gain(channel: String, tap: MixerTap) -> MixerEdit {
    MixerEdit::AddEffect {
        channel,
        tap,
        edits: vec![EffectEdit::Definition {
            name: "Gain".into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.25".into(),
            comments: String::new(),
        }],
    }
}

pub(super) fn study(room_enabled: bool) -> (ProjectDocument, LiveMixerRoutingStartup) {
    let fixture = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/live-delay.blue"
    ));
    let (start, tail) = fixture.split_once("<effect>").unwrap();
    let (_, end) = tail.split_once("</effectsChain>").unwrap();
    let xml = format!("{start}</effectsChain>{end}")
        .replace("<ksmps>64", "<ksmps>32")
        .replace("<mixer>", r#"<mixer panningEnabled="false">"#);
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "study.blue", "setup").ok);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    edit(&mut doc, gain(source.id.clone(), MixerTap::Post));
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Post,
            destination: room.id.clone(),
        },
    );
    edit(&mut doc, gain(room.id, MixerTap::Pre));
    if !room_enabled {
        let target = doc.mixer_snapshot().channels[1].pre[0].id.clone();
        edit(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target,
                enabled: false,
            },
        );
    }
    edit(&mut doc, gain(master.id, MixerTap::Post));

    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let mut saved = ProjectDocument::default();
    assert!(saved.load_xml(&xml, "saved.blue", "host-test").ok);
    let plan = saved.to_realtime_engine_plan().unwrap();
    let startup = saved.prepare_cold_mixer_routing(&plan).unwrap();
    (saved, startup)
}

pub(super) fn graph() -> LiveMixerRoutingGraph {
    study(false).1.graph
}

fn rows(revision: u64) -> Vec<u8> {
    let mut rows = vec![0_u16; 512];
    // Build backwards so each physical tap still begins at its own offset.
    rows[5] = 1;
    rows.insert(6, 2); // Master Post, past the dormant ordinal.
    if revision >= 2 {
        rows[2] = 1;
        rows.insert(3, 3); // Newly enabled Subchannel Pre.
    }
    rows[1] = 2;
    let source = match revision {
        0 => [0, 1024],
        1 | 2 => [1024, 0],
        3 => [1024, 0x8000],
        _ => panic!("unexpected indexed request {revision}"),
    };
    rows.splice(2..2, source);
    rows.into_iter().flat_map(u16::to_le_bytes).collect()
}

pub(super) fn status_rows(mode: &str, audible: u64) -> Vec<u8> {
    match mode {
        "routing-indexed-bad-start" => rows(1),
        "routing-indexed-stale" => rows(0),
        _ => rows(audible),
    }
}

pub(super) fn check_request(request: u64, bytes: &[u8]) {
    let expected = rows(request);
    let (actual, definitions) = bytes.split_at(expected.len());
    assert_eq!(actual, expected);
    if request == 2 {
        assert_eq!(&definitions[..4], &[1, 3, 0, 1]);
    } else {
        assert!(definitions.is_empty());
    }
}

#[test]
fn indexed_layout_binds_all_ordinals_and_leaves_sends_in_the_graph() {
    let (doc, startup) = study(false);
    let owners = startup.dynamic_owners().unwrap();
    assert!(owners.supports_cold_placements());
    let positions = owners.cold_placements();
    assert_eq!(
        positions
            .iter()
            .map(|(_, site, before)| (*site, *before))
            .collect::<Vec<_>>(),
        [(1, 0), (2, 0), (5, 0)]
    );
    assert_eq!(startup.graph.chains[1], [1024]);
    assert_eq!(startup.graph.chains.iter().map(Vec::len).sum::<usize>(), 1);
    LiveRoutingPreparation::new("host-test", doc.revision(), &startup).unwrap();
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn indexed_rows_authenticate_startup_and_recovery_then_enable_and_bypass() {
    let private = Private::new().unwrap();
    for mode in [
        "routing-indexed-bad-start",
        "routing-indexed-stale",
        "routing-indexed",
    ] {
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup) = study(false);
        let prep = LiveRoutingPreparation::new("host-test", doc.revision(), &startup).unwrap();
        let controls = prep.controls.clone();
        let result = EngineSession::start_worker(
            config,
            pass(1),
            program(),
            None,
            Some(Preparation::LiveRouting(prep)),
        );
        if mode == "routing-indexed-bad-start" {
            assert!(matches!(result, Err(EngineError::Protocol(_))));
            assert_reaped(&trace);
            continue;
        }
        let mut run = result.unwrap();
        run.routing_binding = Some(startup.binding());
        run.dynamic_controls = controls;
        let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
        let target = source.post[0].id.clone();
        let edits = [
            MixerEdit::MoveEntry {
                target: target.clone(),
                tap: MixerTap::Post,
                index: 2,
            },
            MixerEdit::SetEntryEnabled {
                target: room.pre[0].id.clone(),
                enabled: true,
            },
            MixerEdit::SetEntryEnabled {
                target,
                enabled: false,
            },
        ];
        for (index, change) in edits.into_iter().enumerate() {
            edit(&mut doc, change);
            let outcome = run.publish_current_routing_and_effect(
                doc.live_mixer_routing_update(&startup).unwrap(),
                Arc::new(AtomicU32::new(doc.revision())),
            );
            if mode == "routing-indexed-stale" {
                assert!(matches!(
                    outcome,
                    Err(DeliveryError::Unresolved(EngineError::Protocol(_)))
                ));
                break;
            }
            assert_eq!(outcome.unwrap().unwrap().audible_revision, index as u64 + 1);
        }
        if mode == "routing-indexed" {
            run.stop().unwrap();
        }
        assert_reaped(&trace);
    }
}
