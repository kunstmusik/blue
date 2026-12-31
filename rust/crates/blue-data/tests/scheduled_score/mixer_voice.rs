use super::*;
use blue_data::project::ArrangementEdit;

fn dry() -> String {
    let (_, mixer) = PARAMETER_MIXER.split_once("<mixer ").unwrap();
    let (mixer, _) = mixer.split_once("</mixer>").unwrap();
    let mixer = mixer.replace("panningEnabled=\"true\"", "panningEnabled=\"false\"");
    SCORE
        .replace("outs aTone, aTone", "blueMixerOut aTone, aTone")
        .replace(
            "</arrangement>",
            &format!("</arrangement><mixer {mixer}</mixer>"),
        )
}

fn change(doc: &mut ProjectDocument, edit: MixerEdit) -> ProjectChange {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
        .unwrap()
        .unwrap()
}

#[test]
fn mixer_voice_updates_keep_the_strip_writer_and_original_startup() {
    let mut doc = load(&dry(), "dry");
    let engine = doc.to_realtime_engine_plan().unwrap();
    let plan = doc.prepare_writable_live_orchestra(&engine, false).unwrap();
    assert!(plan.has_mixer_writer() && plan.has_live_writer());
    assert!(plan.matches_live_writer(&engine));
    assert!(doc.prepare_live_orchestra().is_err());
    let csd = plan.startup_csd();
    assert!(csd.contains(";@blue-live-orchestra-source 1 64 65 79\n;@blue-live-orchestra-route 1 ga_bluemix_0_0 ga_bluemix_0_1\n;@blue-live-orchestra-mixer 80\ninstr 64\n"));
    assert!(csd.contains("instr 80\t;Blue Mixer Instrument"));
    assert!(csd.contains("i80\t0.0\t-1"));
    assert!(!csd.contains("instr BlueMixer"));
    assert!(!csd.contains("i\"BlueMixer\""));
    assert!(plan.score().startup.csd_text.contains("i\"BlueMixer\""));
    assert_eq!(plan.source().matches("ga_bluemix_").count(), 2);
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    for target in [source.id, master.id] {
        change(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: target.clone(),
                level: -1. / 3.,
            },
        );
        change(
            &mut doc,
            MixerEdit::SetChannelGates {
                target,
                muted: Some(true),
                solo: None,
            },
        );
    }
    assert!(plan.matches_assignment_dependencies(&doc));
    let next = plan.prepare_replacement(&doc, false).unwrap();
    assert_eq!(next.startup_csd(), csd);
    assert!(!next.matches_live_writer(&engine));
    plan.check_replacement(&next, plan.score()).unwrap();
    edit_builder_body(&mut doc, |voice| {
        voice.text = voice.text.replace("p4\n", "p4 + 55\n")
    });
    let next = plan.prepare_replacement(&doc, false).unwrap();
    assert_ne!(plan.source(), next.source());
    plan.check_replacement(&next, plan.score()).unwrap();
    move_note(&mut doc, 1, 11.);
    let xml = doc.project().unwrap().save_xml();
    let next = plan.prepare_replacement(&doc, false).unwrap();
    let moved = plan.note_move_score(&doc).unwrap();
    assert_eq!(
        moved.note_move_from(plan.score()).unwrap().new_start_beat,
        11.
    );
    assert!(plan.check_replacement(&next, plan.score()).is_err());
    plan.check_replacement(&next, &moved).unwrap();
    assert!(next.matches_note_move_body(&moved));
    assert_eq!(doc.project().unwrap().save_xml(), xml);
}

#[test]
fn mixer_voice_requires_the_same_dry_owner_and_unmodified_catalog() {
    let mut doc = load(&dry(), "owner");
    let engine = doc.to_realtime_engine_plan().unwrap();
    let plan = doc.prepare_writable_live_orchestra(&engine, false).unwrap();
    assert!(!plan.matches_live_writer(&doc.to_realtime_engine_plan().unwrap()));
    assert!(doc.prepare_writable_live_orchestra(&engine, true).is_err());
    for i in 0..6 {
        let mut altered = engine.clone();
        match i {
            0 => altered.controls[0].owner.push('x'),
            1 => altered.controls[1].value = -1.,
            2 => altered.controls[0].parameter_id.push('x'),
            3 => altered.controls[0].channel.push('x'),
            4 => altered.playback.mixer_gate_bindings = None,
            _ => {
                let gate = &mut altered.playback.mixer_gate_bindings.as_mut().unwrap().gates[0];
                gate.locator.route = "effect";
                gate.locator.channel_ordinal = usize::MAX;
            }
        }
        assert!(!plan.matches_live_writer(&altered));
        assert!(
            doc.prepare_writable_live_orchestra(&altered, false)
                .is_err()
        );
    }
    let added = change(&mut doc, MixerEdit::AddSubchannel {});
    assert!(!plan.matches_assignment_dependencies(&doc));
    assert!(plan.prepare_replacement(&doc, false).is_err());
    assert!(plan.note_move_score(&doc).is_err());
    doc.replay(&added.inverse).unwrap();
    plan.prepare_replacement(&doc, false).unwrap();
    let target = plan.owner().to_opaque_id();
    let patch = doc.arrangement_patch(ArrangementEdit::ReplaceWithGeneric {
        target: target.clone(),
    });
    let replaced = doc
        .submit(ProjectOperation::Arrangement(patch))
        .unwrap()
        .unwrap();
    assert!(!plan.matches_assignment(&doc, &target));
    let body = edit_builder_body(&mut doc, |voice| {
        voice.text = plan.authored_body().to_owned()
    });
    assert!(plan.prepare_replacement(&doc, false).is_err());
    assert!(plan.note_move_score(&doc).is_err());
    doc.replay(&body.inverse).unwrap();
    doc.replay(&replaced.inverse).unwrap();
    assert!(plan.matches_assignment(&doc, &target));
    edit_builder_body(&mut doc, |voice| {
        voice.text = voice.text.replace("blueMixerOut", "outs")
    });
    assert!(plan.prepare_replacement(&doc, false).is_err());
}

#[test]
fn sparse_mixer_runs_after_the_entire_private_bank() {
    let xml = dry()
        .replace("arrangementId=\"1\"", "arrangementId=\"2\"")
        .replace("<name>1</name>", "<name>2</name>")
        .replace(
            "<instrumentId>1</instrumentId>",
            "<instrumentId>2</instrumentId>",
        );
    let doc = load(&xml, "sparse");
    let engine = doc.to_realtime_engine_plan().unwrap();
    let plan = doc.prepare_writable_live_orchestra(&engine, false).unwrap();
    let csd = plan.startup_csd();
    assert!(csd.contains(";@blue-live-orchestra-source 2 64 65 79\n"));
    let ordinary = &plan.score().startup.csd_text;
    assert!(ordinary.contains("\tinstr 3\t;Blue Mixer Instrument\n"));
    assert!(ordinary.contains("\ni3\t0.0\t-1\n"));
    assert!(csd.contains(";@blue-live-orchestra-mixer 80\n"));
    assert!(csd.contains("\ninstr 80\t;Blue Mixer Instrument\n"));
    assert!(csd.contains("\ni80\t0.0\t-1\n"));
    assert!(!csd.contains("\tinstr 3\t;Blue Mixer Instrument\n"));
    assert!(!csd.contains("\ni3\t0.0\t-1\n"));
}

#[test]
fn refuse_metered_writers_even_when_the_startup_request_is_unmetered() {
    let doc = load(&dry(), "metered");
    let metered = doc
        .compile_playback_with_host(
            true,
            &Default::default(),
            blue_data::project::CsdOptions {
                emit_metering: true,
            },
            &mut |_| panic!("unexpected host call"),
        )
        .unwrap();
    assert!(metered.playback.meter_binding_map.is_some());
    assert!(
        doc.prepare_writable_live_orchestra(&metered, false)
            .is_err()
    );
    let mut engine = doc.to_realtime_engine_plan().unwrap();
    let plan = doc.prepare_writable_live_orchestra(&engine, false).unwrap();
    engine.playback.meter_binding_map = metered.playback.meter_binding_map;
    assert!(!plan.matches_live_writer(&engine));
}

#[test]
fn mixer_rejects_forged_live_markers_and_disabled_reservations() {
    let forged = dry().replace("aEnv linseg", ";@blue-live-orchestra-mixer 1\naEnv linseg");
    let reserved = dry().replace(
        "</arrangement>",
        r#"<instrumentAssignment arrangementId="2" isEnabled="false">
        <instrument type="blue.orchestra.GenericInstrument" enabled="true">
        <name>Reserved</name><instrumentText>outs 0, 0</instrumentText>
        </instrument></instrumentAssignment></arrangement>"#,
    );
    for xml in [forged, reserved] {
        let doc = load(&xml, "unsupported");
        let engine = doc.to_realtime_engine_plan().unwrap();
        assert!(doc.prepare_writable_live_orchestra(&engine, false).is_err());
    }
}
