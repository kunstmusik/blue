//! The scripted peer refuses a real routing prepare. No hardware or slot exhaustion.
pub(super) mod status;
use super::*;
use blue_data::project::{
    EffectEdit, LiveMixerRoutingStartup, MixerEdit, MixerTap, ProjectChange, ProjectDocument,
    ProjectOperation,
};

pub(super) fn edit(doc: &mut ProjectDocument, edit: MixerEdit) -> ProjectChange {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
        .unwrap()
        .unwrap()
}

fn study() -> ProjectDocument {
    let mixer = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/automation-gain.blue"
    ))
    .split_once("<mixer>")
    .unwrap()
    .1
    .split_once("</mixer>")
    .unwrap()
    .0;
    let xml = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/clips-launcher.blue"
    ))
    .replace("outs aTone, aTone", "blueMixerOut aTone, aTone")
    .replace(
        "</arrangement>",
        &format!(r#"</arrangement><mixer panningEnabled="false">{mixer}</mixer>"#),
    )
    .replace("<ksmps>64", "<ksmps>32");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "delay.blue", "host-test").ok);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Post,
            destination: room.id.clone(),
        },
    );
    let target = doc.mixer_snapshot().channels[0].post[0].id.clone();
    edit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target,
            amount: 0.375,
        },
    );
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: room.id,
            tap: MixerTap::Pre,
            edits: vec![EffectEdit::Definition {
                name: "Stereo delay".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 delay ain1 * 0.125, 0.013\naout2 delay ain2 * -0.25, 0.019".into(),
                comments: String::new(),
            }],
        },
    );
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let mut saved = ProjectDocument::default();
    assert!(saved.load_xml(&xml, "delay.blue", "host-test").ok);
    saved
}

fn layout(doc: &ProjectDocument) -> LiveMixerRoutingStartup {
    let (clips, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    doc.prepare_shared_delay_mixer_routing(&clips, &plan)
        .unwrap()
}

pub(super) fn startup_graph() -> LiveMixerRoutingGraph {
    layout(&study()).graph
}

pub(super) fn rows(slot: Option<u16>) -> Vec<u8> {
    // Source Post Send, then optional Subchannel Pre delay.
    let mut rows = vec![0; 1024];
    rows[2] = 1;
    rows.splice(4..4, 1024_u16.to_le_bytes());
    if let Some(slot) = slot {
        rows[6] = 1;
        rows.splice(8..8, slot.to_le_bytes());
    }
    rows
}

pub(super) fn check_request(request: u64, bytes: &[u8]) {
    let slot = match request {
        1 => None,
        2 => Some(1),
        // The refused reservation cannot be recycled.
        3 => Some(2),
        _ => panic!("implicit rack retry {request}"),
    };
    let expected = rows(slot);
    let (actual, definitions) = bytes.split_at(expected.len());
    assert_eq!(actual, expected);
    if let Some(slot) = slot {
        assert_eq!(&definitions[..4], &[1, slot as u8, 0, 1]);
    } else {
        assert!(definitions.is_empty());
    }
}

fn launch(
    private: &Private,
    doc: &ProjectDocument,
) -> (EngineSession, LiveMixerRoutingStartup, PathBuf) {
    launch_for(private, doc, "routing-rack-capacity")
}

fn launch_for(
    private: &Private,
    doc: &ProjectDocument,
    mode: &str,
) -> (EngineSession, LiveMixerRoutingStartup, PathBuf) {
    let (config, trace) = scripted(private, mode);
    let startup = layout(doc);
    let run = start_session(config, doc, &startup);
    (run, startup, trace)
}

pub(super) fn start_session(
    config: EngineConfig,
    doc: &ProjectDocument,
    startup: &LiveMixerRoutingStartup,
) -> EngineSession {
    let preparation = LiveRoutingPreparation::new("host-test", doc.revision(), startup).unwrap();
    let controls = preparation.controls.clone();
    let mut run = EngineSession::start_worker(
        config,
        pass(1),
        program(),
        None,
        Some(Preparation::LiveRouting(preparation)),
    )
    .unwrap();
    run.routing_binding = Some(startup.binding());
    run.dynamic_controls = controls;
    run
}

pub(super) fn publish(
    run: &mut EngineSession,
    doc: &ProjectDocument,
    startup: &LiveMixerRoutingStartup,
) -> Result<Option<MixerApplied>, DeliveryError> {
    run.publish_current_routing_and_effect(
        doc.live_mixer_routing_update(startup).unwrap(),
        Arc::new(AtomicU32::new(doc.revision())),
    )
}

fn requests(trace: &std::path::Path) -> Vec<u8> {
    fs::read(trace)
        .unwrap()
        .into_iter()
        .filter(|b| (0x48..=0x4c).contains(b))
        .collect()
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn capacity_refusal_keeps_the_confirmed_absence_until_a_deliberate_retry() {
    let private = Private::new().unwrap();
    let mut doc = study();
    let (mut run, startup, trace) = launch(&private, &doc);
    let [_, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let target = room.pre[0].id.clone();
    let removal = edit(&mut doc, MixerEdit::RemoveEntry { target });
    assert_eq!(
        publish(&mut run, &doc, &startup)
            .unwrap()
            .unwrap()
            .audible_revision,
        1
    );
    let controls = run.confirmed_dynamic_routes().unwrap();
    assert_eq!(controls.len(), 1);
    let send = controls[0].target();
    assert_eq!(send.amount, 0.375);
    doc.replay(&removal.inverse).unwrap();
    assert!(
        matches!(publish(&mut run, &doc, &startup), Err(DeliveryError::Rejected(detail)) if detail.contains("No processor capacity"))
    );
    assert_eq!(doc.mixer_snapshot().channels[1], room);
    assert_eq!(run.confirmed_dynamic_routes().unwrap()[0].target(), send);
    assert_eq!(requests(&trace), [0x48, 0x49, 0x48]);
    assert!(matches!(
        publish(&mut run, &doc, &startup),
        Err(DeliveryError::InvalidInput(_))
    ));
    let trim = edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: master.id.clone(),
            level: -9.,
        },
    );
    assert!(matches!(
        publish(&mut run, &doc, &startup),
        Err(DeliveryError::Unsupported)
    ));
    doc.replay(&trim.inverse).unwrap();
    assert_eq!(requests(&trace), [0x48, 0x49, 0x48]);
    let mute = edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: master.id,
            muted: Some(true),
            solo: None,
        },
    );
    let switched = publish(&mut run, &doc, &startup);
    // A switch and a new processor cannot be one publication. The desktop
    // sends a separate gate-only update against the confirmed graph.
    assert!(matches!(switched, Err(DeliveryError::InvalidInput(_))));
    assert_eq!(requests(&trace), [0x48, 0x49, 0x48]);
    doc.replay(&mute.inverse).unwrap();
    // The unrelated edit cut the original redo branch. Return explicitly to absence.
    let undo = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: room.pre[0].id.clone(),
        },
    );
    assert!(publish(&mut run, &doc, &startup).unwrap().is_none());
    assert_eq!(requests(&trace), [0x48, 0x49, 0x48]);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(
        publish(&mut run, &doc, &startup)
            .unwrap()
            .unwrap()
            .audible_revision,
        2
    );
    assert_eq!(run.confirmed_dynamic_routes().unwrap()[0].target(), send);
    run.stop().unwrap();
    assert_reaped(&trace);
    assert_eq!(requests(&trace), [0x48, 0x49, 0x48, 0x48, 0x49]);

    let (mut replay, fresh, trace) = launch(&private, &doc);
    let target = doc.mixer_snapshot().channels[1].pre[0].id.clone();
    edit(&mut doc, MixerEdit::RemoveEntry { target });
    // The same new revision is valid against the new pass. Only its
    // binding distinguishes the delayed proposal from a valid one.
    let stale = doc.live_mixer_routing_update(&startup).unwrap();
    assert!(matches!(
        replay.publish_current_routing_and_effect(stale, Arc::new(AtomicU32::new(doc.revision()))),
        Err(DeliveryError::InvalidInput(message)) if message.contains("another playback compilation")
    ));
    assert!(requests(&trace).is_empty());
    assert_eq!(
        publish(&mut replay, &doc, &fresh)
            .unwrap()
            .unwrap()
            .audible_revision,
        1
    );
    replay.stop().unwrap();
    assert_reaped(&trace);
    assert_eq!(requests(&trace), [0x48, 0x49]);
    fs::remove_dir_all(&private.dir).unwrap();
}
