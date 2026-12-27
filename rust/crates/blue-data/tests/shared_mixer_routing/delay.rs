use super::*;
use blue_data::project::EffectEdit;

const CODE: &str = "aout1 delay ain1 * 0.125, 0.013\naout2 delay ain2 * -0.25, 0.019";

fn definition(code: &str) -> Vec<EffectEdit> {
    vec![EffectEdit::Definition {
        name: "Stereo delay".into(),
        inputs: 2,
        outputs: 2,
        modern: true,
        code: code.into(),
        comments: String::new(),
    }]
}

fn add(doc: &mut ProjectDocument, code: &str) -> ProjectChange {
    let channels = doc.mixer_snapshot().channels;
    mix(
        doc,
        MixerEdit::AddEffect {
            channel: channels[channels.len() - 2].id.clone(),
            tap: MixerTap::Pre,
            edits: definition(code),
        },
    )
}

fn saved(paired: bool) -> ProjectDocument {
    let mut doc = if paired {
        let mut doc = load(&multi::reversed());
        mix(&mut doc, MixerEdit::AddSubchannel {});
        let channels = doc.mixer_snapshot().channels;
        mix(
            &mut doc,
            MixerEdit::AddSend {
                channel: channels[1].id.clone(),
                tap: MixerTap::Post,
                destination: channels[2].id.clone(),
            },
        );
        doc
    } else {
        saved_send(MixerTap::Post)
    };
    add(&mut doc, CODE);
    load(&doc.project().unwrap().checked_save_xml().unwrap())
}

#[test]
fn reopened_delay_is_bound_once_at_subchannel_pre_and_never_at_master_post() {
    for paired in [false, true] {
        let doc = saved(paired);
        let xml = doc.project().unwrap().save_xml();
        let strips = doc.mixer_snapshot().channels;
        let sub = strips.len() - 2;
        let site = sub * 2;
        let owner = &strips[sub].pre[0].id;
        for meters in [false, true] {
            let (score, plan) = doc.prepare_clips(meters, Default::default()).unwrap();
            let stock = &score.startup.csd_text;
            assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_err());
            assert!(
                doc.prepare_shared_cold_mixer_routing(&score, &plan)
                    .is_err()
            );
            let layout = doc
                .prepare_shared_delay_mixer_routing(&score, &plan)
                .unwrap();
            assert!(layout.matches_shared_plan(&score, &plan));
            assert!(layout.matches_shared_startup_layout(&doc));
            assert_eq!(layout.cold_delay_layout(), Some((48000, 64)));
            assert_eq!(layout.post_site, site + 3);
            assert_eq!(layout.graph.strips.last().unwrap().role, 2);
            assert_eq!(layout.graph.sends.len(), 1);
            let [delay] = layout.initial().processors.as_slice() else {
                panic!("single delay")
            };
            assert!(delay.enabled && delay.stateful.is_some() && delay.binding.is_none());
            assert_eq!(&delay.key, owner);
            let owners = layout.dynamic_owners().unwrap();
            assert_eq!(owners.warm_placement(), Some((site, 0)));
            let [send] = owners.controls() else {
                panic!("single Post Send")
            };
            assert_eq!(send.owner, strips[sub - 1].post[0].id);
            let state = layout.live_state(&plan, &doc).unwrap();
            assert!(state.dynamic_preview(&send.owner, &send.parameter_id, 0.75));
            let source = &layout.csd_text;
            let sites: Vec<_> = source
                .lines()
                .filter_map(|line| line.strip_prefix(";@blue-live-mixer-site"))
                .collect();
            assert_eq!(sites.len(), site + 4);
            assert_eq!(sites[site], " 0");
            assert_eq!(sites[site - 1], " 1024");
            assert!(sites[layout.post_site].is_empty());
            assert_eq!(source.matches("blueWarm0:Opcode = create(").count(), 1);
            assert_eq!(source.matches("init blueWarm0,").count(), 1);
            assert!(stock.contains("aBlueWet0_0, aBlueWet0_1 = blueEffect0("));
            assert!(!source.contains("aBlueWet0_0, aBlueWet0_1 = blueEffect0("));
            assert_eq!(
                source.split_once("<CsScore>").unwrap().1,
                stock.split_once("<CsScore>").unwrap().1
            );
            assert_eq!(score.startup.csd_text, plan.playback.csd_text);
            assert_eq!(score.startup.meter_binding_map.is_some(), meters);
            let (other, foreign) = doc.prepare_clips(meters, Default::default()).unwrap();
            assert!(
                doc.prepare_shared_delay_mixer_routing(&other, &plan)
                    .is_err()
            );
            assert!(!layout.matches_shared_plan(&score, &foreign));
            let mut changed = plan.clone();
            changed.playback.csd_text.push(' ');
            assert!(
                doc.prepare_shared_delay_mixer_routing(&score, &changed)
                    .is_err()
            );
        }
        assert_eq!(doc.project().unwrap().save_xml(), xml);
    }
}

#[test]
fn retarget_and_bypass_retain_the_confirmed_delay_through_history() {
    let mut doc = saved(false);
    let (score, plan) = doc.prepare_clips(true, Default::default()).unwrap();
    let layout = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    let mut owners = layout.dynamic_owners().unwrap();
    let [source, sub, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let send = source.post[0].id.clone();
    let effect = sub.pre[0].id.clone();
    let mut check = |doc: &ProjectDocument, destination, enabled, wet| {
        let mut candidate = doc.live_mixer_routing_update(&layout).unwrap();
        assert!(owners.matches_warm_placement(&candidate));
        owners = candidate.resolve_dynamic(&owners, 8, 8).unwrap();
        assert_eq!(owners.warm_placement(), Some((2, 0)));
        let route = &candidate.graph().sends[0];
        assert_eq!(
            (route.destination, route.enabled, route.amount),
            (destination, enabled, 0.375)
        );
        let mut expected = layout.initial().processors[0].clone();
        expected.enabled = wet;
        assert_eq!(candidate.effect().processors, [expected]);
        layout.live_state(&plan, doc).unwrap();
    };
    check(&doc, 1, true, true);
    let retarget = mix(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: send.clone(),
            destination: master.id,
        },
    );
    check(&doc, 2, true, true);
    assert!(!layout.matches_shared_startup_layout(&doc));
    assert!(
        doc.prepare_shared_delay_mixer_routing(&score, &plan)
            .is_err()
    );
    let redo = doc.replay(&retarget.inverse).unwrap();
    check(&doc, 1, true, true);
    assert!(layout.matches_shared_startup_layout(&doc));
    let undo = doc.replay(&redo.inverse).unwrap();
    check(&doc, 2, true, true);
    doc.replay(&undo.inverse).unwrap();
    for (target, enabled, wet) in [(effect, true, false), (send, false, true)] {
        let bypass = mix(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target,
                enabled: false,
            },
        );
        assert!(!layout.matches_shared_startup_layout(&doc));
        check(&doc, 1, enabled, wet);
        doc.replay(&bypass.inverse).unwrap();
        assert!(layout.matches_shared_startup_layout(&doc));
        check(&doc, 1, true, true);
    }
}

#[test]
fn changed_delay_owner_code_site_and_other_topology_require_replay() {
    let mut doc = saved(false);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let layout = doc
        .prepare_shared_delay_mixer_routing(&score, &plan)
        .unwrap();
    let channels = doc.mixer_snapshot().channels;
    let target = channels[1].pre[0].id.clone();
    for edit in [
        MixerEdit::EditEffect {
            target: target.clone(),
            edits: definition(&CODE.replace("0.013", "0.014")),
        },
        MixerEdit::MoveEntry {
            target: target.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
        MixerEdit::AddSubchannel {},
        MixerEdit::DuplicateSend {
            target: channels[0].post[0].id.clone(),
        },
        MixerEdit::MoveEntry {
            target: channels[0].post[0].id.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
    ] {
        let op = mix(&mut doc, edit);
        assert!(doc.live_mixer_routing_update(&layout).is_err());
        assert!(!layout.matches_shared_startup_layout(&doc));
        doc.replay(&op.inverse).unwrap();
        doc.live_mixer_routing_update(&layout).unwrap();
    }
    let remove = mix(&mut doc, MixerEdit::RemoveEntry { target });
    assert!(doc.live_mixer_routing_update(&layout).is_err());
    let replace = add(&mut doc, CODE);
    assert!(doc.live_mixer_routing_update(&layout).is_err());
    doc.replay(&replace.inverse).unwrap();
    doc.replay(&remove.inverse).unwrap();
    doc.live_mixer_routing_update(&layout).unwrap();
    for code in [
        CODE.replace("0.013", "0.0001"),
        CODE.replace("0.019", "1.001"),
        CODE.replace("-0.25", "-1.01"),
        CODE.replace("0.125", "0.5 * 0.25"),
        CODE.replace("0.125", "1e309"),
        CODE.replace("ain1", "ain2"),
        format!("{CODE}\naout1 = ain2"),
    ] {
        let mut rejected = saved_send(MixerTap::Post);
        add(&mut rejected, &code);
        let (score, plan) = rejected.prepare_clips(false, Default::default()).unwrap();
        assert!(
            rejected
                .prepare_shared_delay_mixer_routing(&score, &plan)
                .is_err()
        );
    }
}
