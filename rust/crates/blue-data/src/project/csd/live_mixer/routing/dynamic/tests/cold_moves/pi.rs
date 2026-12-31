use super::*;

const PI: &str = "aout1 = ain1 * $M_PI\naout2 = ain2";

fn master(doc: &ProjectDocument) -> String {
    doc.mixer_channel_id_at(MixerChannelKind::Master, None)
        .unwrap()
}

fn add(doc: &mut ProjectDocument) -> ProjectChange {
    let channel = master(doc);
    edit(
        doc,
        MixerEdit::AddEffect {
            channel,
            tap: MixerTap::Pre,
            edits: vec![definition(PI)],
        },
    )
}

#[test]
fn only_the_verified_stock_token_reaches_the_cold_descriptor() {
    let mut doc = load(STUDY);
    let pass = prepare(&doc);
    let initial = pass.dynamic_owners().unwrap();
    add(&mut doc);
    let mut proposal = doc.live_mixer_routing_update(&pass).unwrap();
    let processor = &proposal.effect().processors[0];
    let (name, body) = processor.cold_definition().unwrap();
    assert_eq!(name, "blueRustMixerPi");
    assert_eq!(
        body,
        ";@blue-live-mixer-instr-v1\n;@blue-live-mixer-body\n\
         gaBlueMixerColdOut1 = gaBlueMixerColdIn1 * $M_PI\n\
         gaBlueMixerColdOut2 = gaBlueMixerColdIn2\n"
    );
    let installed = proposal.resolve_dynamic(&initial, 256, 1024).unwrap();
    let target = installed.cold_placements()[0].0.clone();
    let bypass = edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: target.clone(),
            enabled: false,
        },
    );
    let (_, disabled) = resolve(&doc, &pass, &installed);
    doc.replay(&bypass.inverse).unwrap();
    let (_, enabled) = resolve(&doc, &pass, &disabled);
    let removed = edit(&mut doc, MixerEdit::RemoveEntry { target });
    let (_, empty) = resolve(&doc, &pass, &enabled);
    assert!(empty.cold_placements().is_empty());
    doc.replay(&removed.inverse).unwrap();
    let (_, restored) = resolve(&doc, &pass, &empty);
    assert_eq!(installed.cold_placements(), restored.cold_placements());
}

#[test]
fn stock_pi_never_authorizes_other_macros_or_compound_programs() {
    let mut doc = load(STUDY);
    let pass = prepare(&doc);
    add(&mut doc);
    let target = doc.mixer_snapshot().channels.last().unwrap().pre[0]
        .id
        .clone();
    for code in [
        PI.replace("$M_PI", "$M_PI_2"),
        PI.replace("$M_PI", "$BLUE_UNPROVEN"),
        PI.replace("$M_PI", "$M_PI + 1"),
        PI.replace("ain2", "ain2 * $M_PI"),
        format!("#define M_PI #2#\n{PI}"),
        format!("{PI}\n; trailing source"),
    ] {
        let change = edit(
            &mut doc,
            MixerEdit::EditEffect {
                target: target.clone(),
                edits: vec![definition(&code)],
            },
        );
        assert!(doc.live_mixer_routing_update(&pass).is_err(), "{code}");
        doc.replay(&change.inverse).unwrap();
    }
    resolve(&doc, &pass, &pass.dynamic_owners().unwrap());
}

#[test]
fn stock_pi_requires_a_single_master_pre_owner_on_an_empty_score_start() {
    let mut doc = load(STUDY);
    let pass = prepare(&doc);
    let channel = master(&doc);
    for (site, tap) in [
        (channel.clone(), MixerTap::Post),
        (doc.mixer_snapshot().channels[0].id.clone(), MixerTap::Pre),
        (bus(&doc, 0), MixerTap::Pre),
    ] {
        let mut wrong = doc.clone();
        insert(&mut wrong, &site, tap, PI);
        assert!(wrong.live_mixer_routing_update(&pass).is_err());
    }
    insert(&mut doc, &channel, MixerTap::Post, GAIN);
    let target = doc.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone();
    let occupied = prepare(&doc);
    edit(&mut doc, MixerEdit::RemoveEntry { target });
    add(&mut doc);
    assert!(doc.live_mixer_routing_update(&occupied).is_err());
    let (_, installed) = resolve(&doc, &pass, &pass.dynamic_owners().unwrap());
    let target = installed.cold_placements()[0].0.clone();
    let mut second = doc.clone();
    insert(&mut second, &channel, MixerTap::Post, GAIN);
    assert!(second.live_mixer_routing_update(&pass).is_err());
    let duplicate = edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: target.clone(),
        },
    );
    assert!(doc.live_mixer_routing_update(&pass).is_err());
    doc.replay(&duplicate.inverse).unwrap();
    edit(
        &mut doc,
        MixerEdit::EditEffect {
            target,
            edits: vec![definition(GAIN)],
        },
    );
    let mut replacement = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(replacement.resolve_dynamic(&installed, 256, 1024).is_err());
}

#[test]
fn the_running_and_current_orchestras_must_both_be_independent() {
    let mut doc = load(STUDY);
    let pass = prepare(&doc);
    let voice = doc.instrument_targets().remove(0);
    let patch = doc.patch(
        None,
        ProjectEdit {
            instrument: Some(InstrumentEdit {
                target: voice.id,
                text: voice.text.unwrap(),
                global_orc: Some("#define M_PI #2#".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    let shadow = doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
    let plan = doc.to_realtime_engine_plan().unwrap();
    assert!(doc.prepare_cold_mixer_routing(&plan).is_err());
    let added = add(&mut doc);
    assert!(doc.live_mixer_routing_update(&pass).is_err());
    doc.replay(&added.inverse).unwrap();
    doc.replay(&shadow.inverse).unwrap();
    add(&mut doc);
    resolve(&doc, &pass, &pass.dynamic_owners().unwrap());
}

fn global(doc: &mut ProjectDocument, source: &str) -> ProjectChange {
    let patch = doc.project_code_patch(
        crate::project::ProjectCodeField::GlobalOrchestra,
        source.into(),
    );
    doc.submit(ProjectOperation::ProjectCode(patch))
        .unwrap()
        .unwrap()
}

const TWO: &str = "#define M_PI #2#";

#[test]
fn the_ordered_score_captures_the_exact_definition_without_granting_a_delay_layout() {
    for source in [TWO, "#define M_PI #2.5#\n"] {
        let mut doc = load(STUDY);
        global(&mut doc, source);
        let plan = doc.to_realtime_engine_plan().unwrap();
        assert!(doc.prepare_dynamic_mixer_routing(&plan).is_err());
        let pass = doc.prepare_cold_mixer_routing(&plan).unwrap();
        assert!(pass.matches_plan(&plan));
        assert!(pass.csd_text.contains(source));
        assert_eq!(pass.cold_delay_layout(), Some((44100, 64)));
        assert!(pass.strips.delay_layout.is_none());
        let initial = pass.dynamic_owners().unwrap();
        let mut altered = plan.clone();
        altered.playback.csd_text = altered.playback.csd_text.replace(source, "");
        assert!(doc.prepare_cold_mixer_routing(&altered).is_err());

        let removed = global(&mut doc, "");
        assert!(doc.live_mixer_routing_update(&pass).is_err());
        doc.replay(&removed.inverse).unwrap();
        assert!(
            doc.live_mixer_routing_update(&pass)
                .unwrap()
                .effect()
                .processors
                .is_empty()
        );
        let addition = add(&mut doc);
        let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
        let (_, body) = candidate.effect().processors[0].cold_definition().unwrap();
        assert!(body.contains(" * $M_PI\n"));
        assert!(!body.contains("#define"));
        let mut changed = pass.clone();
        changed.csd_text = changed.csd_text.replace(source, "");
        assert!(doc.live_mixer_routing_update(&changed).is_err());
        let mut stale = candidate.clone();
        let installed = candidate.resolve_dynamic(&initial, 256, 1024).unwrap();
        for other in [
            "",
            "#define M_PI #2.0#",
            "#define M_PI #3#",
            "#define M_PI #2# ",
        ] {
            let change = global(&mut doc, other);
            assert!(doc.live_mixer_routing_update(&pass).is_err());
            doc.replay(&change.inverse).unwrap();
            assert!(installed.matches_cold_inserts(&doc.live_mixer_routing_update(&pass).unwrap()));
        }
        let removal = doc.replay(&addition.inverse).unwrap();
        let (_, empty) = resolve(&doc, &pass, &installed);
        assert!(stale.resolve_dynamic(&empty, 256, 1024).is_err());
        doc.replay(&removal.inverse).unwrap();
        let (_, restored) = resolve(&doc, &pass, &empty);
        assert_eq!(installed.cold_placements(), restored.cold_placements());
    }
}

#[test]
fn conflicting_or_nonliteral_global_sources_never_grant_an_ordered_pass() {
    for bad in [
        "#define M_PI #0#",
        "#define M_PI #-2#",
        "#define M_PI #2e0#",
        "#define M_PI #2.#",
        "#define M_PI #.5#",
        "#define M_PI #2.5.3#",
        "#define M_PI #(1+1)#",
        "#define M_PI #2#\n#define M_PI #2#",
        "#define M_PI #2#\n#undef M_PI",
        "#define M_PI_2 #2#",
        "#define M_PI #2#\ngiOther init 1",
        "#define M_PI #2# ; trailing",
        &format!("#define M_PI #{}#", "1".repeat(129)),
    ] {
        let mut doc = load(STUDY);
        global(&mut doc, bad);
        let plan = doc.to_realtime_engine_plan().unwrap();
        assert!(doc.prepare_cold_mixer_routing(&plan).is_err(), "{bad}");
    }
}

#[test]
fn a_source_override_cannot_authorize_a_different_program_or_automation() {
    let mut doc = load(STUDY);
    global(&mut doc, TWO);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let pass = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let channel = master(&doc);
    for (tap, code) in [
        (MixerTap::Pre, GAIN),
        (MixerTap::Post, GAIN),
        (MixerTap::Post, PI),
    ] {
        let mut other = doc.clone();
        insert(&mut other, &channel, tap, code);
        assert!(other.live_mixer_routing_update(&pass).is_err());
        assert!(
            other
                .live_mixer_routing_with_inserted_gain(&pass, &plan)
                .is_err()
        );
        assert!(
            other
                .live_mixer_gates_with_inserted_gain(&pass, &plan)
                .is_err()
        );
    }
    let mut occupied = doc.clone();
    insert(&mut occupied, &channel, MixerTap::Post, GAIN);
    assert!(
        occupied
            .prepare_cold_mixer_routing(&occupied.to_realtime_engine_plan().unwrap())
            .is_err()
    );
    let patch = doc.automation_patch(
        doc.automation_snapshot().layers[0].id.clone(),
        crate::project::AutomationEdit::Assign {
            owner: channel,
            id: "study-gain".into(),
            enable: true,
        },
    );
    let change = doc
        .submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    assert!(doc.live_mixer_routing_update(&pass).is_err());
    assert!(
        doc.live_mixer_routing_with_automation(&pass, &plan)
            .is_err()
    );
    assert!(
        doc.prepare_cold_mixer_routing(&doc.to_realtime_engine_plan().unwrap())
            .is_err()
    );
    doc.replay(&change.inverse).unwrap();
    add(&mut doc);
    resolve(&doc, &pass, &pass.dynamic_owners().unwrap());
}

#[test]
fn a_changed_source_allows_only_safety_mutes_even_with_no_processor() {
    for occupied in [false, true] {
        let mut doc = load(STUDY);
        global(&mut doc, TWO);
        let pass = prepare(&doc);
        let mut owners = pass.dynamic_owners().unwrap();
        if occupied {
            add(&mut doc);
            owners = resolve(&doc, &pass, &owners).1;
        }
        let source = doc.mixer_snapshot().channels[0].id.clone();
        let mute = |doc: &mut ProjectDocument, muted| {
            edit(
                doc,
                MixerEdit::SetChannelGates {
                    target: source.clone(),
                    muted: Some(muted),
                    solo: None,
                },
            );
        };
        global(&mut doc, "#define M_PI #3#");
        mute(&mut doc, true);
        let mut gates = doc.live_mixer_routing_gates(&pass).unwrap();
        let closed = gates.resolve_dynamic(&owners, 256, 1024).unwrap();
        assert_eq!(gates.graph().strips[0].gate, 0.);
        assert_eq!(closed.cold_placements(), owners.cold_placements());
        mute(&mut doc, false);
        assert!(
            doc.live_mixer_routing_gates(&pass)
                .unwrap()
                .resolve_dynamic(&closed, 256, 1024)
                .is_err()
        );
        global(&mut doc, TWO);
        let mut open = doc.live_mixer_routing_gates(&pass).unwrap();
        open.resolve_dynamic(&closed, 256, 1024).unwrap();
        assert_eq!(open.graph().strips[0].gate, 1.);
    }
}
