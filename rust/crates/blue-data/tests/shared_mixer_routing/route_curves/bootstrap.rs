use super::attached::reopened;
use super::*;

fn curve(tap: MixerTap) -> ProjectDocument {
    let mut doc = reopened(tap);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let shared = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let owners = shared.dynamic_owners().unwrap();
    let send = &owners.controls()[0];
    assign(&mut doc, send);
    edit(
        &mut doc,
        AutomationEdit::InsertPoint {
            owner: send.owner.clone(),
            id: send.parameter_id.clone(),
            index: 1,
            time: 4.,
            value: 0.75,
        },
    );
    load(&doc.project().unwrap().save_xml())
}

#[test]
fn reopened_curve_requires_the_sealed_launch_and_the_original_project_clock() {
    for tap in [MixerTap::Pre, MixerTap::Post] {
        let mut doc = curve(tap);
        let saved = doc.project().unwrap().save_xml();
        let revision = doc.revision();
        assert!(doc.has_automated_send());
        assert!(doc.prepare_clips(false, Default::default()).is_err());
        let prepared = doc
            .prepare_automated_launcher(true, Default::default())
            .unwrap();
        assert!(prepared.matches(&doc));
        assert!(!prepared.matches(&load(&saved)));
        let score = prepared.score();
        let plan = prepared.plan();
        let routing = prepared.routing();
        let target = prepared.target();
        assert!(score.requires_send_automation());
        assert!(score.startup.requires_send_automation());
        assert!(plan.requires_send_automation());
        assert!(routing.requires_send_automation());
        assert!(routing.matches_shared_plan(score, plan));
        assert!(routing.matches_shared_startup_layout(&doc));
        assert!(!score.events.is_empty());
        assert!(score.clips.iter().any(|clip| !clip.events.is_empty()));
        assert_eq!((score.start_beat, score.end_beat), (1., 3.));
        assert_eq!(score.revision, revision);
        assert_eq!(doc.revision(), revision);
        assert_eq!(saved, doc.project().unwrap().save_xml());
        assert_eq!(prepared.curve().points, [(0., 0.375), (4., 0.75)]);
        assert_eq!(
            prepared.state().enabled_dynamic_automation(target).unwrap(),
            *prepared.curve()
        );
        assert!(
            !prepared
                .state()
                .dynamic_preview(&target.owner, &target.parameter_id, 0.5)
        );
        assert_eq!(
            routing.dynamic_owners().unwrap().controls(),
            std::slice::from_ref(target)
        );
        assert_eq!(target.amount, 0.375);
        assert!(doc.bind_launcher_plan(&score.startup).is_err());
        assert!(doc.bind_launcher_plan(&plan.playback).is_err());
        assert!(doc.prepare_shared_mixer_routing(score, plan).is_err());
        assert!(!plan.matches_shared_startup(&score.document, revision, &score.startup));
        let replay = doc
            .prepare_automated_launcher(true, Default::default())
            .unwrap();
        let binding = score.automated_launch().unwrap();
        assert_ne!(Some(binding.clone()), replay.score().automated_launch());
        let mut refreshed = score.clone();
        refreshed.compiled_graph = None;
        assert_eq!(refreshed.automated_launch(), Some(binding));
        refreshed.compiled_graph = replay.score().compiled_graph.clone();
        assert!(refreshed.requires_send_automation());
        assert!(refreshed.automated_launch().is_none());
        assert!(!routing.matches_shared_plan(replay.score(), replay.plan()));
        assert!(!routing.matches_shared_plan(score, replay.plan()));
        let mut changed = score.clone();
        changed.events.clear();
        assert!(!routing.matches_shared_plan(&changed, plan));

        let release = edit(
            &mut doc,
            AutomationEdit::Remove {
                owner: target.owner.clone(),
                id: target.parameter_id.clone(),
            },
        );
        assert!(!prepared.matches(&doc));
        assert!(!doc.has_automated_send());
        assert!(routing.matches_shared_startup_layout(&doc));
        let manual = routing.installed_controls(plan, &doc).unwrap();
        assert_eq!(
            prepared
                .state()
                .dynamic_automation_to(&manual, target)
                .unwrap(),
            None
        );
        assert!(manual.dynamic_preview(&target.owner, &target.parameter_id, 0.5));
        assert!(
            doc.prepare_automated_launcher(false, Default::default())
                .is_err()
        );
        let (plain, controls) = doc.prepare_clips(false, Default::default()).unwrap();
        assert!(!plain.requires_send_automation());
        assert!(!controls.requires_send_automation());
        assert!(!routing.matches_shared_plan(&plain, &controls));
        let mut stripped = score.clone();
        stripped.startup = plain.startup.clone();
        assert!(stripped.requires_send_automation());
        assert!(!routing.matches_shared_plan(&stripped, plan));
        stripped.compiled_graph = plain.compiled_graph;
        assert!(stripped.requires_send_automation());
        assert!(stripped.automated_launch().is_none());
        assert!(!routing.matches_shared_plan(&stripped, &controls));
        doc.replay(&release.inverse).unwrap();
        assert!(!prepared.matches(&doc));
        assert_eq!(
            doc.prepare_automated_launcher(true, Default::default())
                .unwrap()
                .curve(),
            prepared.curve()
        );
    }
}

#[test]
fn automated_launch_rejects_disabled_attachments_extra_routes_and_non_send_lanes() {
    let doc = curve(MixerTap::Post);
    let [source, sub, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let send = source.post[0].id.clone();
    for change in [
        MixerEdit::AddSubchannel {},
        MixerEdit::SetOutput {
            target: source.id,
            destination: sub.id,
        },
        MixerEdit::SetEntryEnabled {
            target: send.clone(),
            enabled: false,
        },
    ] {
        let mut altered = doc.clone();
        mix(&mut altered, change);
        assert!(
            altered
                .prepare_automated_launcher(false, Default::default())
                .is_err()
        );
    }
    let mut duplicated = doc.clone();
    for count in [2, 3] {
        mix(
            &mut duplicated,
            MixerEdit::DuplicateSend {
                target: send.clone(),
            },
        );
        let prepared = duplicated.prepare_automated_launcher(false, Default::default());
        assert_eq!(prepared.is_ok(), count == 2);
    }
    let mut extra = doc.clone();
    let master = extra.mixer_snapshot().channels.last().unwrap().id.clone();
    let id = extra
        .mixer_control_parameter_id(&master, None)
        .unwrap()
        .to_owned();
    edit(
        &mut extra,
        AutomationEdit::Assign {
            owner: master,
            id,
            enable: true,
        },
    );
    assert!(
        extra
            .prepare_automated_launcher(false, Default::default())
            .is_err()
    );
}

#[test]
fn saved_curve_needs_an_assignment_and_a_point_at_project_zero() {
    let doc = curve(MixerTap::Pre);
    let saved = doc.project().unwrap().save_xml();
    let parameter = doc
        .automation_snapshot()
        .parameters
        .into_iter()
        .find(|p| p.enabled)
        .unwrap();
    let absent = saved.replace(&format!("<parameterId>{}</parameterId>", parameter.id), "");
    assert_ne!(saved, absent);
    let mut late = saved.clone();
    let start = late
        .find(&format!(r#"uniqueId="{}""#, parameter.id))
        .unwrap();
    let first = start + late[start..].find("<linePoint x=\"").unwrap() + "<linePoint x=\"".len();
    let end = first + late[first..].find('"').unwrap();
    late.replace_range(first..end, "1.0");
    for xml in [absent, late] {
        let invalid = load(&xml);
        assert!(invalid.has_automated_send());
        assert!(
            invalid
                .prepare_automated_launcher(false, Default::default())
                .is_err()
        );
    }
}

#[test]
fn nested_automation_cannot_borrow_the_source_launch_profile() {
    let mut doc = study();
    mix(&mut doc, MixerEdit::AddSubchannel {});
    mix(&mut doc, MixerEdit::AddSubchannel {});
    let [_, first, second, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    mix(
        &mut doc,
        MixerEdit::AddSend {
            channel: first.id,
            tap: MixerTap::Pre,
            destination: second.id,
        },
    );
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let owners = routing.dynamic_owners().unwrap();
    assign(&mut doc, &owners.controls()[0]);
    assert!(!routing.matches_shared_startup_layout(&doc));
    let saved = load(&doc.project().unwrap().save_xml());
    assert!(
        saved
            .prepare_automated_launcher(false, Default::default())
            .is_err()
    );
    if let Ok((score, plan)) = saved.prepare_clips(false, Default::default()) {
        assert!(saved.prepare_shared_mixer_routing(&score, &plan).is_err());
        assert!(
            saved
                .prepare_shared_cold_mixer_routing(&score, &plan)
                .is_err()
        );
    }
}

fn paired_document() -> ProjectDocument {
    let mut doc = reopened(MixerTap::Post);
    let [source, sub, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    mix(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Pre,
            destination: sub.id,
        },
    );
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let owners = routing.dynamic_owners().unwrap();
    assert_eq!(owners.controls().len(), 2);
    for (target, value) in owners.controls().iter().zip([0.125, 0.75]) {
        assign(&mut doc, target);
        edit(
            &mut doc,
            AutomationEdit::MovePoint {
                owner: target.owner.clone(),
                id: target.parameter_id.clone(),
                index: 0,
                time: 0.,
                value,
            },
        );
    }
    doc
}

#[test]
fn paired_saved_sends_retain_distinct_sites_through_release_and_undo() {
    let doc = paired_document();
    let saved = doc.project().unwrap().checked_save_xml().unwrap();
    let mut doc = load(&saved);
    let launch = doc
        .prepare_automated_launcher(true, Default::default())
        .unwrap();
    assert!(launch.matches(&doc));
    assert_eq!(saved, doc.project().unwrap().checked_save_xml().unwrap());
    let [(pre, first), (post, second)] = launch.curves() else {
        panic!("expected both Sends")
    };
    assert_ne!(pre.token, post.token);
    assert_ne!(pre.owner, post.owner);
    assert_ne!(pre.parameter_id, post.parameter_id);
    assert_eq!(first.points, [(0., 0.125), (1., 0.125)]);
    assert_eq!(second.points, [(0., 0.75), (1., 0.75)]);
    for target in [pre, post] {
        let missing = saved.replace(
            &format!("<parameterId>{}</parameterId>", target.parameter_id),
            "",
        );
        assert_ne!(missing, saved);
        assert!(
            load(&missing)
                .prepare_automated_launcher(false, Default::default())
                .is_err()
        );
    }
    let release = edit(
        &mut doc,
        AutomationEdit::Remove {
            owner: pre.owner.clone(),
            id: pre.parameter_id.clone(),
        },
    );
    assert!(!launch.matches(&doc));
    let mixed = doc
        .prepare_automated_launcher(false, Default::default())
        .unwrap();
    assert_eq!(mixed.targets(), launch.targets());
    assert_eq!(mixed.curves(), &launch.curves()[1..]);
    let after = launch
        .routing()
        .installed_controls(launch.plan(), &doc)
        .unwrap();
    assert_eq!(
        launch.state().dynamic_automation_to(&after, pre).unwrap(),
        None
    );
    assert_eq!(after.enabled_dynamic_automation(post).unwrap(), *second);
    doc.replay(&release.inverse).unwrap();
    let restored = doc
        .prepare_automated_launcher(false, Default::default())
        .unwrap();
    assert_eq!(restored.curves(), launch.curves());
    assert_ne!(
        launch.score().automated_launch(),
        restored.score().automated_launch()
    );
}

#[test]
fn mixed_saved_sends_preserve_the_manual_tap_and_the_surviving_curve_in_either_order() {
    for manual in [0, 1] {
        let mut doc = paired_document();
        let both = doc
            .prepare_automated_launcher(false, Default::default())
            .unwrap();
        let target = &both.targets()[manual];
        let release = edit(
            &mut doc,
            AutomationEdit::Remove {
                owner: target.owner.clone(),
                id: target.parameter_id.clone(),
            },
        );
        let xml = doc.project().unwrap().checked_save_xml().unwrap();
        let reopened = load(&xml);
        let prepared = reopened
            .prepare_automated_launcher(true, Default::default())
            .unwrap();
        assert!(prepared.matches(&reopened));
        assert_eq!(xml, reopened.project().unwrap().checked_save_xml().unwrap());
        assert_eq!(prepared.targets().len(), 2);
        let survivor = 1 - manual;
        assert_eq!(prepared.curves().len(), 1);
        assert_eq!(prepared.target(), &prepared.targets()[survivor]);
        assert_eq!(prepared.curve().points, both.curves()[survivor].1.points);
        for (index, send) in prepared.targets().iter().enumerate() {
            assert_eq!(send.parameter_id, both.targets()[index].parameter_id);
            assert_eq!(send.amount, both.targets()[index].amount);
            assert_eq!(
                prepared
                    .state()
                    .dynamic_preview(&send.owner, &send.parameter_id, 0.5),
                index == manual
            );
        }
        assert!(reopened.prepare_clips(false, Default::default()).is_err());
        doc.replay(&release.inverse).unwrap();
        let restored = doc
            .prepare_automated_launcher(false, Default::default())
            .unwrap();
        assert_eq!(restored.curves(), both.curves());
    }
}

#[test]
fn compiled_subchannel_curve_is_sealed_separately_from_both_send_owners() {
    let mut doc = paired_document();
    let owner = doc.mixer_snapshot().channels[1].id.clone();
    let id = doc
        .mixer_control_parameter_id(&owner, None)
        .unwrap()
        .to_owned();
    edit(
        &mut doc,
        AutomationEdit::Assign {
            owner: owner.clone(),
            id: id.clone(),
            enable: true,
        },
    );
    edit(
        &mut doc,
        AutomationEdit::MovePoint {
            owner: owner.clone(),
            id: id.clone(),
            index: 0,
            time: 0.,
            value: -3.,
        },
    );
    edit(
        &mut doc,
        AutomationEdit::InsertPoint {
            owner,
            id: id.clone(),
            index: 1,
            time: 4.,
            value: -12.,
        },
    );
    let saved = doc.project().unwrap().checked_save_xml().unwrap();
    let mut doc = load(&saved);
    let launch = doc
        .prepare_automated_launcher(true, Default::default())
        .unwrap();
    assert!(launch.matches(&doc));
    assert_eq!(saved, doc.project().unwrap().checked_save_xml().unwrap());
    assert_eq!(launch.curves().len(), 2);
    let c = launch.score().saved_subchannel_level().unwrap();
    assert_eq!(Some(c), launch.plan().saved_subchannel_level());
    assert_eq!(c.parameter_id, id);
    assert!(c.manual_locked);
    assert_eq!(
        c.automation.as_ref().unwrap().points,
        [(0., -3.), (4., -12.)]
    );
    let missing = saved.replace(&format!("<parameterId>{id}</parameterId>"), "");
    assert_ne!(missing, saved);
    assert!(
        load(&missing)
            .prepare_automated_launcher(false, Default::default())
            .is_err()
    );
    let mut refresh = launch.score().clone();
    refresh.compiled_graph = None;
    assert_eq!(refresh.saved_subchannel_level(), Some(c));
    let foreign = doc
        .prepare_automated_launcher(true, Default::default())
        .unwrap();
    refresh.startup = foreign.score().startup.clone();
    assert!(refresh.saved_subchannel_level().is_none());
    assert!(refresh.automated_launch().is_none());
    let release = edit(
        &mut doc,
        AutomationEdit::Remove {
            owner: c.owner.clone(),
            id: id.clone(),
        },
    );
    let after = launch
        .routing()
        .installed_controls(launch.plan(), &doc)
        .unwrap();
    assert!(launch.state().automation_updates_to(&after).is_err());
    assert!(after.manual_preview(&c.owner, &id, -4.).is_err());
    let next = doc
        .prepare_automated_launcher(false, Default::default())
        .unwrap();
    assert!(next.score().saved_subchannel_level().is_none());
    doc.replay(&release.inverse).unwrap();
    let restored = doc
        .prepare_automated_launcher(false, Default::default())
        .unwrap();
    assert_eq!(restored.score().saved_subchannel_level(), Some(c));
}
