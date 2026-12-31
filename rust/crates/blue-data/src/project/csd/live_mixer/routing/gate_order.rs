//! Exercise the graph builders below the valid gate producer. Broken gate
//! counts cannot be authored through a project or a public Mixer command.
use super::*;

const STUDY: &str = include_str!("../../../../../../../fixtures/live-two-tap.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(xml, "gates.blue", "order").ok);
    doc
}

#[test]
fn gate_order_rejects_missing_and_extra_values_before_publishing_a_graph() {
    let doc = load(STUDY);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let fixed = doc.prepare_live_mixer_startup(&plan).unwrap();
    let mixer = &doc.project().unwrap().mixer;
    let ordered: Vec<_> = mixer.channels().map(|(_, channel)| channel).collect();
    let values = compute_for_channels(&ordered, &resolve_routes(&ordered)).gates;
    // Two enabled Sends, four outputs. Room's disabled Send owns no gate.
    assert_eq!(values, [1; 6]);
    for dynamic in [false, true] {
        let build = |gates| {
            graph_from_gates(
                mixer.channels().collect(),
                resolve_routes(&ordered),
                dynamic,
                mixer.panning,
                &[],
                gates,
            )
        };
        for count in [0, 1, 2, 3, 4, 5, 7] {
            let failure = build(vec![1; count]).unwrap_err();
            assert_eq!(failure.path, "/blueData/mixer");
            assert_eq!(
                failure.message,
                "Mixer gates do not match the enabled Sends and strip outputs."
            );
            // MixerStartup::try_prepare retains the fixed pass on this class
            // of refusal. A poisoned live-state lock would instead abort.
            assert!(!failure.is_live_state_unavailable());
        }
        let graph = build(values.clone()).unwrap();
        assert_eq!(
            graph,
            project_graph(mixer, true, dynamic, &[], &[], None).unwrap()
        );
    }
    assert_eq!(
        doc.prepare_live_mixer_startup(&plan).unwrap().csd_text,
        fixed.csd_text
    );
}

#[test]
fn gate_order_tracks_distinct_solo_paths_disabled_taps_and_master_mute() {
    // Pre feeds Room and Post feeds Delay. Neither Subchannel feeds the other.
    // Insert a disabled entry before the enabled Send in each chain.
    let xml = STUDY
        .replace("<sendChannel>Room</sendChannel><level>0.25", "<sendChannel>Delay</sendChannel><level>0.25")
        .replace("<outChannel>Room</outChannel>", "<outChannel>Master</outChannel>")
        .replacen(
            "<send><sendChannel>",
            "<send><sendChannel>Master</sendChannel><enabled>false</enabled></send><send><sendChannel>",
            2,
        );
    let doc = load(&xml);
    let mut mixer = doc.project().unwrap().mixer.clone();
    for (solo, mute, sends, outputs) in [
        (Some(0), None, [1., 0.], [0., 1., 0., 1.]),
        (Some(1), None, [0., 1.], [0., 0., 1., 1.]),
        (None, Some(0), [0., 0.], [0., 1., 1., 1.]),
        (None, Some(3), [1., 1.], [1., 1., 1., 0.]),
    ] {
        mixer.subs[0].solo = solo == Some(0);
        mixer.subs[1].solo = solo == Some(1);
        mixer.sources[0].muted = mute == Some(0);
        mixer.master.muted = mute == Some(3);
        for dynamic in [false, true] {
            let graph = project_graph(&mixer, true, dynamic, &[], &[], None).unwrap();
            assert_eq!(graph.chains[0], [SEND_OFFSET, SEND_OFFSET + 1]);
            assert_eq!(graph.chains[1], [SEND_OFFSET + 2, SEND_OFFSET + 3]);
            assert_eq!(
                graph
                    .sends
                    .iter()
                    .map(|s| (s.enabled, s.gate))
                    .collect::<Vec<_>>(),
                [
                    (false, 0.),
                    (true, sends[0]),
                    (false, 0.),
                    (true, sends[1]),
                    (false, 0.)
                ]
            );
            assert_eq!(
                graph.strips.iter().map(|s| s.gate).collect::<Vec<_>>(),
                outputs
            );
        }
    }
}
