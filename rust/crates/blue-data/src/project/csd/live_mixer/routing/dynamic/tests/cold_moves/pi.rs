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
