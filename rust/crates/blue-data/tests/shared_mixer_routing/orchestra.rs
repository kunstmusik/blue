use super::*;
use crate::scheduled_score::edit_builder_body;
use blue_data::project::{ArrangementEdit, EnginePlan, LiveMixerRoutingStartup, PreparedClipScore};

mod moves;
mod ownership;

fn reopened(number: u32) -> ProjectDocument {
    let xml = load(&launcher(number)).project().unwrap().save_xml();
    let doc = load(&xml);
    assert_eq!(doc.project().unwrap().save_xml(), xml);
    doc
}

#[test]
fn the_private_bank_preserves_clip_targets_and_moves_only_the_running_mixer() {
    for (number, old_mixer, event, metered) in [
        (1, "BlueMixer", "i\"BlueMixer\"", false),
        (7, "8", "i8", true),
    ] {
        let doc = reopened(number);
        let xml = doc.project().unwrap().save_xml();
        let exports = [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()];
        let (score, engine) = doc.prepare_clips(metered, Default::default()).unwrap();
        assert_eq!(score.startup.meter_binding_map.is_some(), metered);
        let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
        let original = &routing.csd_text;
        let voice = doc
            .prepare_shared_live_orchestra(&score, &engine, &routing)
            .unwrap();
        assert_eq!(voice.target(), number);
        assert_eq!(voice.owner().to_opaque_id(), doc.instrument_targets()[0].id);
        assert!(voice.matches_shared_plan(&score.clone(), &engine.clone(), &routing.clone()));
        let csd = voice.startup_csd();
        // RuntimeScoreHost reads these four adjacent lines in order. Only
        // StockOrchestraRevision translates the public target to address 64.
        assert!(csd.contains(&format!(
            ";@blue-score-host-v1\n;@blue-score-clips-v2\n;@blue-clip-targets {number}\n;@blue-score-shared-v1\n"
        )));
        assert_eq!(score.clips.len(), 3);
        for clip in &score.clips {
            assert_eq!(clip.events[0].pfields[0], f64::from(number));
        }
        assert_eq!(csd.matches(";@blue-live-orchestra-v1\n").count(), 1);
        assert!(csd.contains(&format!(
            ";@blue-live-orchestra-source {number} 64 65 79\n;@blue-live-orchestra-route {number} ga_bluemix_0_0 ga_bluemix_0_1\n;@blue-live-orchestra-mixer 80\n"
        )));
        let prefix = concat!(
            "instr 64\niBlueSharedTarget = p1\niBlueSharedClock = p2\niBlueSharedDuration = p3\n",
            "p1, p2, p3 blueOrchestraVoice iBlueSharedTarget, iBlueSharedClock, iBlueSharedDuration\n"
        );
        let suffix = "p1, p2, p3 blueOrchestraTime iBlueSharedTarget, iBlueSharedClock, iBlueSharedDuration\n";
        let (_, body) = csd.split_once(prefix).unwrap();
        let (source, after) = body.split_once(suffix).unwrap();
        assert_eq!(source.trim(), voice.source().trim());
        assert!(source.contains("aTone poscil p5, p4"));
        let mut writes = source.lines().rev();
        for bus in ["ga_bluemix_0_1", "ga_bluemix_0_0"] {
            assert!(
                writes
                    .next()
                    .unwrap()
                    .split_ascii_whitespace()
                    .eq([bus, "+=", "aTone"])
            );
        }
        let header = format!("instr {old_mixer}\t;Blue Mixer Instrument");
        let (_, old_tail) = original.split_once(&header).unwrap();
        let (_, new_tail) = after
            .split_once("instr 80\t;Blue Mixer Instrument")
            .unwrap();
        let old_event = format!("\n{event}\t0.0\t-1\n");
        let new_event = "\ni80\t0.0\t-1\n";
        assert_eq!(old_tail.matches(&old_event).count(), 1);
        assert_eq!(new_tail, old_tail.replace(&old_event, new_event));
        assert!(!csd.contains(&header) && !csd.contains(&old_event));
        assert_eq!(csd.matches(";Blue Mixer Instrument").count(), 1);
        assert_eq!(csd.matches(new_event).count(), 1);
        assert!(routing.matches_shared_plan(&score, &engine));
        assert_eq!(engine.playback.csd_text, score.startup.csd_text);
        for text in [&exports[0], &exports[1], original, &score.startup.csd_text] {
            assert!(!text.contains(";@blue-live-orchestra-"));
        }
        assert_eq!([doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()], exports);
        assert_eq!(doc.project().unwrap().save_xml(), xml);
    }
}

#[test]
fn a_second_compile_or_altered_schedule_catalog_or_mixer_cannot_claim_the_voice() {
    let doc = reopened(1);
    let (score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
    let voice = doc
        .prepare_shared_live_orchestra(&score, &engine, &routing)
        .unwrap();
    let refuse =
        |schedule: &PreparedClipScore, plan: &EnginePlan, mixer: &LiveMixerRoutingStartup| {
            assert!(!voice.matches_shared_plan(schedule, plan, mixer));
            assert!(
                doc.prepare_shared_live_orchestra(schedule, plan, mixer)
                    .is_err()
            );
        };
    let (other, fresh) = doc.prepare_clips(false, Default::default()).unwrap();
    let graph = doc.prepare_shared_mixer_routing(&other, &fresh).unwrap();
    assert_eq!(graph.csd_text, routing.csd_text);
    refuse(&other, &engine, &routing);
    refuse(&score, &fresh, &routing);
    refuse(&score, &engine, &graph);
    assert!(!voice.matches_shared_plan(&other, &fresh, &graph));
    let unrelated = doc
        .prepare_shared_live_orchestra(&other, &fresh, &graph)
        .unwrap();
    assert!(voice.check_replacement(&unrelated).is_err());
    let mut changed = score.clone();
    changed.clips[0].events[0].pfields[0] = 64.;
    refuse(&changed, &engine, &routing);
    let mut control = engine.clone();
    control.controls[0].owner.push('x');
    refuse(&score, &control, &routing);
    let mut altered = routing.clone();
    altered.csd_text.push_str("\n; different routing image");
    refuse(&score, &engine, &altered);
    assert!(voice.matches_shared_plan(&score, &engine, &routing));
}

#[test]
fn body_revisions_and_history_leave_the_original_launcher_and_project_intact() {
    let mut doc = reopened(1);
    let (score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
    let voice = doc
        .prepare_shared_live_orchestra(&score, &engine, &routing)
        .unwrap();
    let startup = voice.startup_csd();
    let saved = doc.history_state();
    let edit = edit_builder_body(&mut doc, |body| {
        body.text = body.text.replace("p4\n", "p4 + 55\n")
    });
    let changed = doc.history_state();
    let revision = doc.revision();
    let xml = doc.project().unwrap().save_xml();
    assert_ne!(saved, changed);
    let next = voice.clone().prepare_replacement(&doc).unwrap();
    voice.check_replacement(&next).unwrap();
    assert!(voice.matches_shared_plan(&score, &engine, &routing));
    assert!(!next.matches_shared_plan(&score, &engine, &routing));
    assert_eq!(next.revision(), revision);
    assert_eq!(next.history_state(), changed);
    assert_eq!(voice.history_state(), saved);
    assert_eq!(next.owner(), voice.owner());
    assert_eq!(next.target(), voice.target());
    assert!(next.source().contains("p4 + 55"));
    assert!(!voice.source().contains("p4 + 55"));
    assert_eq!(next.startup_csd(), startup);
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), changed);
    assert_eq!(doc.project().unwrap().save_xml(), xml);
    let undo = doc.replay(&edit.inverse).unwrap();
    assert_eq!(doc.history_state(), saved);
    let reverted = next.prepare_replacement(&doc).unwrap();
    next.check_replacement(&reverted).unwrap();
    assert_eq!(reverted.history_state(), saved);
    assert!(reverted.revision() > revision);
    assert_eq!(reverted.source(), voice.source());
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(doc.history_state(), changed);
    assert_eq!(
        reverted.prepare_replacement(&doc).unwrap().source(),
        next.source()
    );
    assert_eq!(voice.startup_csd(), startup);
}

#[test]
fn a_new_assignment_or_incompatible_dependency_cannot_reuse_the_same_writer() {
    let mut doc = reopened(1);
    let (score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
    let voice = doc
        .prepare_shared_live_orchestra(&score, &engine, &routing)
        .unwrap();
    let body = doc.instrument_targets()[0].text.clone().unwrap();
    let target = voice.owner().to_opaque_id();
    let startup = voice.startup_csd();
    // Reloading with the same seed still creates a fresh document ID.
    // Advance beyond startup so the revision check alone cannot refuse it.
    let mut foreign = reopened(1);
    assert_ne!(foreign.instrument_targets()[0].id, target);
    assert!(
        foreign
            .prepare_shared_live_orchestra(&score, &engine, &routing)
            .is_err()
    );
    edit_builder_body(&mut foreign, |edit| {
        edit.text = edit.text.replace("p4", "p4 + 55")
    });
    assert!(foreign.revision() > voice.revision());
    assert!(!voice.matches_assignment(&foreign, &target));
    assert!(!voice.matches_assignment_dependencies(&foreign));
    assert!(voice.prepare_replacement(&foreign).is_err());
    let added = mix(&mut doc, MixerEdit::AddSubchannel {});
    assert!(voice.matches_assignment(&doc, &target));
    assert!(!voice.matches_assignment_dependencies(&doc));
    assert!(voice.prepare_replacement(&doc).is_err());
    doc.replay(&added.inverse).unwrap();
    for change in [
        |edit: &mut blue_data::project::InstrumentEdit| {
            edit.global_orc = Some("giOther init 2".into())
        },
        |edit: &mut blue_data::project::InstrumentEdit| {
            edit.text = edit.text.replace("blueMixerOut", "outs")
        },
    ] {
        let edit = edit_builder_body(&mut doc, change);
        assert!(voice.prepare_replacement(&doc).is_err());
        doc.replay(&edit.inverse).unwrap();
    }
    let patch = doc.arrangement_patch(ArrangementEdit::ReplaceWithGeneric {
        target: target.clone(),
    });
    let replaced = doc
        .submit(ProjectOperation::Arrangement(patch))
        .unwrap()
        .unwrap();
    let restored = edit_builder_body(&mut doc, |edit| edit.text = body);
    assert_eq!(doc.instrument_targets()[0].id, target);
    assert!(!voice.matches_assignment(&doc, &target));
    assert!(!voice.matches_assignment_dependencies(&doc));
    assert!(voice.prepare_replacement(&doc).is_err());
    doc.replay(&restored.inverse).unwrap();
    doc.replay(&replaced.inverse).unwrap();
    assert_eq!(
        voice.prepare_replacement(&doc).unwrap().source(),
        voice.source()
    );
    assert_eq!(voice.startup_csd(), startup);
}

#[test]
fn cold_routing_keeps_the_assignment_visible_while_typing_but_requires_the_same_audio_header() {
    let mut doc = reopened(7);
    let (score, engine) = doc.prepare_clips(true, Default::default()).unwrap();
    let routing = doc
        .prepare_shared_cold_mixer_routing(&score, &engine)
        .unwrap();
    let voice = doc
        .prepare_shared_live_orchestra(&score, &engine, &routing)
        .unwrap();
    let target = doc.instrument_targets()[0].id.clone();
    assert!(voice.matches_shared_plan(&score, &engine, &routing));
    assert!(!voice.matches_assignment(&doc, "another"));
    let draft = edit_builder_body(&mut doc, |edit| edit.text = "aTone poscil".into());
    assert!(voice.matches_assignment(&doc, &target));
    assert!(voice.matches_assignment_dependencies(&doc));
    assert!(voice.prepare_replacement(&doc).is_err());
    doc.replay(&draft.inverse).unwrap();

    let patch = doc.project_properties_patch(blue_data::project::ProjectPropertiesEdit {
        sample_rate: Some("44100".into()),
        ..Default::default()
    });
    let edit = doc
        .submit(ProjectOperation::ProjectProperties(patch))
        .unwrap()
        .unwrap();
    assert!(voice.matches_assignment(&doc, &target));
    assert!(!voice.matches_assignment_dependencies(&doc));
    assert!(voice.prepare_replacement(&doc).is_err());
    doc.replay(&edit.inverse).unwrap();
    assert!(voice.matches_assignment_dependencies(&doc));
    assert!(voice.prepare_replacement(&doc).is_ok());
}

#[test]
fn refreshed_score_and_clip_events_keep_the_original_voice_contract() {
    let mut doc = reopened(7);
    let (mut score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
    let voice = doc
        .prepare_shared_live_orchestra(&score, &engine, &routing)
        .unwrap();
    assert!(voice.accepts_events(&score));
    let edit = edit_builder_body(&mut doc, |edit| edit.text = edit.text.replace("p5", "0.12"));
    let narrower = voice.prepare_replacement(&doc).unwrap();
    doc.replay(&edit.inverse).unwrap();
    assert!(narrower.prepare_replacement(&doc).is_ok());

    let mut event = score.clips[0].events[0].clone();
    event.pfields[0] = 7.125;
    score.events.push(event.clone());
    score.clips.last_mut().unwrap().events.push(event);
    assert!(narrower.accepts_events(&score));
    for score_event in [true, false] {
        for fields in [
            vec![],
            vec![7., 0., 1., 440.],
            vec![7.1, 0., 1., 440., 0.12],
            vec![64., 0., 1., 440., 0.12],
        ] {
            let mut refresh = score.clone();
            let events = if score_event {
                &mut refresh.events
            } else {
                &mut refresh.clips.last_mut().unwrap().events
            };
            events.last_mut().unwrap().pfields = fields;
            assert!(!voice.accepts_events(&refresh));
            assert!(!narrower.accepts_events(&refresh));
        }
    }
}

#[test]
fn extra_fields_in_startup_notes_cannot_widen_the_refresh_contract() {
    let mut doc = load(&launcher(1).replace("p5, p4", "0.12, p4"));
    let (score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
    let voice = doc
        .prepare_shared_live_orchestra(&score, &engine, &routing)
        .unwrap();
    let mut refresh = score.clone();
    for clip in &mut refresh.clips {
        for event in &mut clip.events {
            assert_eq!(event.pfields.len(), 5);
            event.pfields.truncate(4);
        }
    }
    assert!(voice.accepts_events(&refresh));
    edit_builder_body(&mut doc, |edit| edit.text = edit.text.replace("0.12", "p5"));
    assert!(voice.prepare_replacement(&doc).is_err());
    assert!(voice.accepts_events(&refresh));
}

#[test]
fn shared_voice_accepts_only_labels_that_survive_the_private_bank() {
    for (label, accepted) in [("1.125", true), ("1.1", false)] {
        let doc = load(&launcher(1).replace("i1 0 ", &format!("i{label} 0 ")));
        let (mut score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
        let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
        assert_eq!(
            score.clips[0].events[0].pfields[0],
            label.parse::<f64>().unwrap()
        );
        let result = doc.prepare_shared_live_orchestra(&score, &engine, &routing);
        assert_eq!(result.is_ok(), accepted);
        assert!(routing.matches_shared_plan(&score, &engine));
        if let Ok(voice) = result {
            // One ULP at address 79. A max-address test would reject this
            // representable fraction, while half an ULP must be refused.
            let step = 79_f64.next_up() - 79.;
            score.clips[0].events[0].pfields[0] = 1. + step;
            assert!(voice.accepts_events(&score));
            score.clips[0].events[0].pfields[0] = 1. + step / 2.;
            assert!(!voice.accepts_events(&score));
        }
    }
}

#[test]
fn sparse_bank_maps_private_numbers_to_reversed_strips_and_keeps_the_mixer_last() {
    let xml = load(&super::multi::reversed())
        .project()
        .unwrap()
        .save_xml();
    let doc = load(&xml);
    let (score, engine) = doc.prepare_clips(true, Default::default()).unwrap();
    for routing in [
        doc.prepare_shared_mixer_routing(&score, &engine).unwrap(),
        doc.prepare_shared_cold_mixer_routing(&score, &engine)
            .unwrap(),
    ] {
        assert!(
            doc.prepare_shared_live_orchestra(&score, &engine, &routing)
                .is_err()
        );
        let bank = doc
            .prepare_shared_orchestra_bank(&score, &engine, &routing)
            .unwrap();
        assert!(bank.matches_shared_plan(&score, &engine, &routing));
        assert!(bank.accepts_events(&score));
        assert_eq!(
            bank.voices().map(|v| v.target()).collect::<Vec<_>>(),
            [1, 7]
        );
        assert!(bank.voice(2).is_none() && bank.select("not an assignment").is_none());
        let csd = bank.startup_csd();
        assert_eq!(csd.matches(";@blue-live-orchestra-v1").count(), 1);
        assert!(csd.contains(";@blue-clip-targets 1 7\n"));
        for (target, first, last, slot) in [(1, 64, 79, 1), (7, 80, 95, 0)] {
            let selected = bank.voice(target).unwrap();
            assert!(!selected.matches_shared_plan(&score, &engine, &routing));
            assert!(
                selected
                    .bank()
                    .matches_shared_plan(&score, &engine, &routing)
            );
            assert!(csd.contains(&format!(
                ";@blue-live-orchestra-source {target} {first} {} {last}\n",
                first + 1
            )));
            assert!(csd.contains(&format!(
                ";@blue-live-orchestra-route {target} ga_bluemix_{slot}_0 ga_bluemix_{slot}_1\n"
            )));
            let block = csd
                .split_once(&format!("instr {first}\n"))
                .unwrap()
                .1
                .split_once("endin")
                .unwrap()
                .0;
            assert!(block.contains(selected.source()));
            assert!(block.contains(&format!("ga_bluemix_{slot}_0 +=")));
        }
        assert!(csd.contains(";@blue-live-orchestra-mixer 96\n"));
        assert!(csd.contains("instr 96\t;Blue Mixer Instrument"));
        assert!(csd.contains("\ni96\t0.0\t-1\n"));
        assert!(!csd.contains("\ni8\t0.0\t-1\n"));
        assert!(routing.csd_text.contains("\ni8\t0.0\t-1\n"));
        assert_eq!(doc.project().unwrap().save_xml(), xml);
    }
}

fn edit_high(doc: &mut ProjectDocument, text: &str) -> ProjectChange {
    use blue_data::project::{InstrumentEdit, ProjectEdit};
    let high = doc
        .instrument_targets()
        .into_iter()
        .find(|v| v.arrangement_id == "7")
        .unwrap();
    let edit = InstrumentEdit {
        target: high.id,
        text: text.into(),
        always_on: high.always_on,
        global_orc: high.global_orc,
        global_sco: high.global_sco,
        ..Default::default()
    };
    doc.submit(ProjectOperation::Text(doc.patch(
        None,
        ProjectEdit {
            instrument: Some(edit),
            ..Default::default()
        },
    )))
    .unwrap()
    .unwrap()
}

#[test]
fn applying_one_assignment_never_compiles_an_unfinished_peer_or_crosses_owners() {
    let mut doc = load(&super::multi::reversed());
    let (score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
    let bank = doc
        .prepare_shared_orchestra_bank(&score, &engine, &routing)
        .unwrap();
    let low = bank.voice(1).unwrap();
    let high = bank
        .select(&bank.voice(7).unwrap().owner().to_opaque_id())
        .unwrap();
    edit_builder_body(&mut doc, |edit| {
        edit.text = edit.text.replace("p4", "p4 + 55")
    });
    let pending = edit_high(&mut doc, "aHigh poscil");
    let xml = doc.project().unwrap().save_xml();
    let applied = low.prepare_replacement(&doc).unwrap();
    assert!(applied.source().contains("p4 + 55"));
    assert!(high.prepare_replacement(&doc).is_err());
    assert_eq!(doc.project().unwrap().save_xml(), xml);
    doc.replay(&pending.inverse).unwrap();
    let edited = edit_high(&mut doc, &high.authored_body().replace("p4", "p4 + 99"));
    let other = high.prepare_replacement(&doc).unwrap();
    let same = low.prepare_replacement(&doc).unwrap();
    assert_eq!(same.history_state(), other.history_state());
    assert_eq!(same.source(), applied.source());
    assert!(other.source().contains("p4 + 99"));
    high.check_replacement(&other).unwrap();
    assert!(low.check_replacement(&other).is_err());
    assert_eq!(other.startup_csd(), bank.startup_csd());
    let undo = doc.replay(&edited.inverse).unwrap();
    assert_eq!(
        other.prepare_replacement(&doc).unwrap().source(),
        high.source()
    );
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(
        high.prepare_replacement(&doc).unwrap().source(),
        other.source()
    );
    let patch = doc.arrangement_patch(ArrangementEdit::Renumber {
        target: high.owner().to_opaque_id(),
        id: "9".into(),
    });
    let changed = doc
        .submit(ProjectOperation::Arrangement(patch))
        .unwrap()
        .unwrap();
    assert!(!low.matches_assignment_dependencies(&doc));
    assert!(low.prepare_replacement(&doc).is_err());
    doc.replay(&changed.inverse).unwrap();
    assert!(low.prepare_replacement(&doc).is_ok());
}

#[test]
fn refreshed_notes_use_their_own_assignment_field_contract() {
    let mut doc = load(&super::multi::reversed().replace("aHigh poscil p5", "aHigh poscil 0.12"));
    let (mut score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
    let bank = doc
        .prepare_shared_orchestra_bank(&score, &engine, &routing)
        .unwrap();
    let high = bank.voice(7).unwrap();
    edit_high(&mut doc, &high.authored_body().replace("0.12", "p5"));
    assert!(high.prepare_replacement(&doc).is_err());
    score.events[0].pfields.truncate(4);
    for (label, accepted) in [(7.125, true), (1., false), (7.1, false), (99., false)] {
        score.events[0].pfields[0] = label;
        assert_eq!(bank.accepts_events(&score), accepted);
    }
}

#[test]
fn native_scope_excludes_reserved_signal_names_on_startup_and_apply() {
    let mut doc = reopened(1);
    let (score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
    let voice = doc
        .prepare_shared_live_orchestra(&score, &engine, &routing)
        .unwrap();
    for name in [
        "aTSine",
        "aRduinoInput",
        "aCtive",
        "aLwaysOn",
        "aSSert",
        "aSsert_False",
        "aSsert_True",
        "aSsertFalse",
        "aSsertTrue",
        "aBlueTone",
        "aCtiveTone",
        "aSsertive",
    ] {
        let accepted = matches!(name, "aCtiveTone" | "aSsertive");
        let initial = load(&launcher(1).replace("aTone", name));
        let (schedule, pass) = initial.prepare_clips(false, Default::default()).unwrap();
        let layout = initial
            .prepare_shared_mixer_routing(&schedule, &pass)
            .unwrap();
        assert_eq!(
            initial
                .prepare_shared_orchestra_bank(&schedule, &pass, &layout)
                .is_ok(),
            accepted,
            "{name}"
        );
        let edit = edit_builder_body(&mut doc, |body| {
            body.text = body.text.replace("aTone", name)
        });
        assert_eq!(voice.prepare_replacement(&doc).is_ok(), accepted, "{name}");
        doc.replay(&edit.inverse).unwrap();
    }
}

#[test]
fn a_promoted_legacy_link_must_still_identify_only_the_assignment() {
    for collision in [false, true] {
        let xml = if collision {
            launcher(1).replace("first", "1")
        } else {
            launcher(1)
        };
        let mut doc = load(&xml);
        let (score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
        let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
        let voice = doc
            .prepare_shared_live_orchestra(&score, &engine, &routing)
            .unwrap();
        let target = voice.owner().to_opaque_id();
        let toggle = |doc: &mut ProjectDocument, enabled| {
            let patch = doc.arrangement_patch(ArrangementEdit::SetEnabled {
                target: target.clone(),
                enabled,
            });
            doc.submit(ProjectOperation::Arrangement(patch))
                .unwrap()
                .unwrap()
        };
        let disabled = toggle(&mut doc, false);
        let enabled = toggle(&mut doc, true);
        assert!(voice.matches_assignment(&doc, &target));
        assert_eq!(routing.matches_shared_startup_layout(&doc), !collision);
        assert_eq!(voice.matches_assignment_dependencies(&doc), !collision);
        assert_eq!(voice.prepare_replacement(&doc).is_ok(), !collision);
        doc.replay(&enabled.inverse).unwrap();
        assert!(!voice.matches_assignment_dependencies(&doc));
        doc.replay(&disabled.inverse).unwrap();
        assert!(voice.matches_assignment_dependencies(&doc));
        assert!(voice.prepare_replacement(&doc).is_ok());
    }
}

#[test]
fn applying_after_a_clip_edit_checks_the_new_notes_without_publishing_a_graph() {
    use blue_data::project::{ClipsEdit, ClipsSlot};

    let mut doc = load(&super::multi::reversed());
    let (score, engine) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &engine).unwrap();
    let bank = doc
        .prepare_shared_orchestra_bank(&score, &engine, &routing)
        .unwrap();
    let high = bank.voice(7).unwrap();
    let edit_clip = |doc: &mut ProjectDocument, text: &str| {
        let patch = doc.clips_patch(ClipsEdit::SetClipText {
            slot: ClipsSlot {
                scene_id: "loop".into(),
                group_id: "launcher".into(),
                track_id: "second".into(),
            },
            clip_id: "high".into(),
            text: text.into(),
        });
        doc.submit(ProjectOperation::Clips(patch)).unwrap().unwrap()
    };
    edit_clip(&mut doc, "i7 0 3.9 460 0.12");
    edit_high(&mut doc, &high.authored_body().replace("p4", "p4 + 25"));
    let candidate = high.prepare_replacement(&doc).unwrap();
    high.check_replacement(&candidate).unwrap();
    assert!(candidate.source().contains("p4 + 25"));
    assert_eq!(candidate.startup_csd(), bank.startup_csd());
    assert_eq!(candidate.history_state(), doc.history_state());
    let (edited, fresh) = doc.prepare_clips(false, Default::default()).unwrap();
    let graph = doc.prepare_shared_mixer_routing(&edited, &fresh).unwrap();
    assert!(!bank.matches_shared_plan(&edited, &fresh, &graph));
    assert!(bank.matches_shared_plan(&score, &engine, &routing));

    // A refreshed bin cannot lose a required field or switch assignments.
    for text in ["i7 0 3.9 460", "i1 0 3.9 460 0.12"] {
        let edit = edit_clip(&mut doc, text);
        assert!(high.prepare_replacement(&doc).is_err());
        assert!(bank.voice(1).unwrap().prepare_replacement(&doc).is_err());
        doc.replay(&edit.inverse).unwrap();
        assert_eq!(
            high.prepare_replacement(&doc).unwrap().source(),
            candidate.source()
        );
    }
}
