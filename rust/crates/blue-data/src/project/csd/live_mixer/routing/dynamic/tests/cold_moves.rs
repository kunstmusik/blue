use super::*;
use crate::project::EffectEdit;

const GAIN: &str = "aout1 = ain1 * 0.5\naout2 = ain2 * 0.25";

fn prepare(doc: &ProjectDocument) -> LiveMixerRoutingStartup {
    doc.prepare_cold_mixer_routing(&doc.to_realtime_engine_plan().unwrap())
        .unwrap()
}

fn definition(code: &str) -> EffectEdit {
    EffectEdit::Definition {
        name: "Same name".into(),
        inputs: 2,
        outputs: 2,
        modern: true,
        code: code.into(),
        comments: String::new(),
    }
}

fn insert(doc: &mut ProjectDocument, channel: &str, tap: MixerTap, code: &str) {
    edit(
        doc,
        MixerEdit::AddEffect {
            channel: channel.into(),
            tap,
            edits: vec![definition(code)],
        },
    );
}

#[test]
fn cold_order_is_separate_from_send_tokens_and_uses_physical_slots_only_after_resolution() {
    let mut doc = load(STUDY);
    let ordinary = startup(&doc);
    assert!(
        !ordinary
            .dynamic_owners()
            .unwrap()
            .supports_cold_placements()
    );
    let pass = prepare(&doc);
    let initial = pass.dynamic_owners().unwrap();
    assert!(initial.supports_cold_placements());
    let source = doc.mixer_snapshot().channels[0].id.clone();
    insert(&mut doc, &source, MixerTap::Post, GAIN);
    let first = doc.mixer_snapshot().channels[0].post[1].id.clone();
    assert!(doc.live_mixer_routing_update(&ordinary).is_err());
    edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: first.clone(),
        },
    );
    let copy = doc.mixer_snapshot().channels[0].post[2].id.clone();
    assert_ne!(first, copy);
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: first.clone(),
            enabled: false,
        },
    );
    let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(!candidate.effect().processors[0].enabled);
    let tied = [(first.clone(), 1, 1), (copy.clone(), 1, 1)];
    assert_eq!(candidate.cold_placements(), tied);
    let paired = candidate.resolve_dynamic(&initial, 256, 1024).unwrap();
    assert_eq!(paired.cold_placements(), tied);
    assert_eq!(candidate.graph().chains, pass.graph.chains);
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: copy.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
    );
    let (_, split) = resolve(&doc, &pass, &paired);
    assert_eq!(
        split.cold_placements(),
        [(copy.clone(), 1, 0), (first.clone(), 1, 1)]
    );
    let room = bus(&doc, 0);
    edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: copy.clone(),
            channel: room,
            tap: MixerTap::Post,
            index: 1,
        },
    );
    let (graph, moved) = resolve(&doc, &pass, &split);
    assert!(!graph.sends[1].enabled);
    assert_eq!(
        moved.cold_placements(),
        [(first.clone(), 1, 1), (copy.clone(), 3, 1)]
    );
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let added = bus(&doc, 2);
    edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: copy.clone(),
            channel: added.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
    assert_eq!(candidate.cold_placements()[1], (copy.clone(), 6, 0));
    let installed = candidate.resolve_dynamic(&moved, 256, 1024).unwrap();
    assert_eq!(installed.cold_placements()[1], (copy, 8, 0));
    let removed = edit(&mut doc, MixerEdit::RemoveSubchannel { target: added });
    let mut proposal = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(proposal.resolve_dynamic(&installed, 256, 1024).is_err());
    doc.replay(&removed.inverse).unwrap();
    let (_, restored) = resolve(&doc, &pass, &installed);
    assert_eq!(restored.cold_placements(), installed.cold_placements());
}

const STEREO_FILTER: &str = "aout1 butterlp ain1, 800\naout2 butterlp ain2, 800";

#[test]
fn stereo_filter_keeps_its_owner_across_sends_and_copies_have_private_state() {
    let mut doc = load(STUDY);
    let ordinary = startup(&doc);
    let pass = prepare(&doc);
    let source = doc.mixer_snapshot().channels[0].id.clone();
    insert(&mut doc, &source, MixerTap::Post, STEREO_FILTER);
    assert!(doc.live_mixer_routing_update(&ordinary).is_err());
    assert!(
        doc.prepare_cold_mixer_routing(&doc.to_realtime_engine_plan().unwrap())
            .is_err()
    );
    let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
    let processor = candidate.effect().processors[0].clone();
    assert_eq!(
        processor.cold_definition().unwrap(),
        (
            "blueRustMixerFilter".to_owned(),
            ";@blue-live-mixer-instr-v1\n;@blue-live-mixer-body\ngaBlueMixerColdOut1 butterlp gaBlueMixerColdIn1, 800\ngaBlueMixerColdOut2 butterlp gaBlueMixerColdIn2, 800\n".into(),
        )
    );
    let installed = candidate
        .resolve_dynamic(&pass.dynamic_owners().unwrap(), 256, 1024)
        .unwrap();
    let target = doc.mixer_snapshot().channels[0].post[1].id.clone();
    assert_eq!(installed.cold_placements(), [(target.clone(), 1, 1)]);
    edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: target.clone(),
        },
    );
    let (_, paired) = resolve(&doc, &pass, &installed);
    let other = doc.mixer_snapshot().channels[0].post[2].id.clone();
    let room = bus(&doc, 0);
    edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: target.clone(),
            channel: room,
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    let mut moved = doc.live_mixer_routing_update(&pass).unwrap();
    let processors = &moved.effect().processors;
    assert!(!processor.matches_owner(&processors[0]));
    assert!(processor.matches_owner(&processors[1]));
    let confirmed = moved.resolve_dynamic(&paired, 256, 1024).unwrap();
    assert_eq!(
        confirmed.cold_placements(),
        [(other, 1, 1), (target.clone(), 2, 0)]
    );
    edit(
        &mut doc,
        MixerEdit::EditEffect {
            target,
            edits: vec![definition(
                "aout1 butterlp ain1, 800\naout2 butterlp ain2, 799.5",
            )],
        },
    );
    let mut changed = doc.live_mixer_routing_update(&pass).unwrap();
    let replacement = &changed.effect().processors[1];
    assert!(!processor.matches_owner(replacement));
    assert!(
        replacement
            .cold_definition()
            .unwrap()
            .1
            .ends_with("gaBlueMixerColdOut2 butterlp gaBlueMixerColdIn2, 799.5\n")
    );
    assert!(changed.resolve_dynamic(&confirmed, 256, 1024).is_err());
}

#[test]
fn direct_stereo_filter_requires_two_exact_independent_calls_at_the_running_clock() {
    for bad in [
        STEREO_FILTER.replace("ain1,", "ain2,"),
        STEREO_FILTER.replace("aout2", "aout1"),
        STEREO_FILTER.replace("ain2,", "ain1,"),
        STEREO_FILTER.replace("butterlp", "butterhp"),
        STEREO_FILTER.replace("800", "0"),
        STEREO_FILTER.replace("800", "22050"),
        STEREO_FILTER.replace("800", "800, 1"),
        STEREO_FILTER.replace("800", "$cutoff"),
        STEREO_FILTER.replace("800", "8e2"),
        STEREO_FILTER.replace("800", "800 + 1"),
        format!("{STEREO_FILTER}\naout1 = ain2"),
        "aout1 butterlp ain1, 800".to_owned(),
    ] {
        let mut doc = load(STUDY);
        let pass = prepare(&doc);
        let source = doc.mixer_snapshot().channels[0].id.clone();
        insert(&mut doc, &source, MixerTap::Pre, &bad);
        assert!(doc.live_mixer_routing_update(&pass).is_err(), "{bad}");
    }
}

#[test]
fn cold_delay_copy_has_a_distinct_key_and_restoration_needs_a_new_installation() {
    let xml = include_str!("../../../../../../../../../fixtures/live-delay.blue");
    let doc = load(xml);
    let saved = prepare(&doc);
    let owners = saved.dynamic_owners().unwrap();
    assert!(owners.supports_cold_placements());
    assert_eq!(owners.warm_placement(), None);
    assert_eq!(
        owners.cold_placements().len(),
        saved.initial().processors.len()
    );
    assert_eq!(owners.cold_placements()[0].1, saved.post_site);
    assert!(owners.matches_cold_inserts(&doc.live_mixer_routing_update(&saved).unwrap()));
    let delay = xml
        .split_once("<code>")
        .unwrap()
        .1
        .split_once("</code>")
        .unwrap()
        .0;
    let mut doc = load(STUDY);
    let pass = prepare(&doc);
    let initial = pass.dynamic_owners().unwrap();
    let master = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    insert(&mut doc, &master, MixerTap::Post, delay);
    let owner = doc.mixer_snapshot().channels.last().unwrap().post[0]
        .id
        .clone();
    edit(
        &mut doc,
        MixerEdit::DuplicateEffect {
            target: owner.clone(),
        },
    );
    let copy = doc.mixer_snapshot().channels.last().unwrap().post[1]
        .id
        .clone();
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: copy.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    let mut proposal = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(
        proposal
            .effect()
            .processors
            .iter()
            .all(|p| p.stateful.is_some() && p.binding.is_none())
    );
    let installed = proposal.resolve_dynamic(&initial, 256, 1024).unwrap();
    assert_eq!(
        installed.cold_placements(),
        [(copy.clone(), 6, 0), (owner.clone(), 7, 0)]
    );
    let removal = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: copy.clone(),
        },
    );
    let (_, retired) = resolve(&doc, &pass, &installed);
    assert_eq!(retired.cold_placements(), [(owner, 7, 0)]);
    doc.replay(&removal.inverse).unwrap();
    let (_, restored) = resolve(&doc, &pass, &retired);
    assert_eq!(restored.cold_placements(), installed.cold_placements());
    assert_ne!(restored.revision, installed.revision);
}

#[test]
fn unknown_and_changed_inserts_never_displace_the_confirmed_owner_through_a_gate() {
    let mut doc = load(STUDY);
    let pass = prepare(&doc);
    let initial = pass.dynamic_owners().unwrap();
    let source = doc.mixer_snapshot().channels[0].id.clone();
    insert(&mut doc, &source, MixerTap::Pre, GAIN);
    let key = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    let (_, installed) = resolve(&doc, &pass, &initial);
    for code in [
        "aout1 = ain2\naout2 = ain1",
        "aout1 = tanh(ain1)\naout2 = ain2",
    ] {
        let changed = edit(
            &mut doc,
            MixerEdit::EditEffect {
                target: key.clone(),
                edits: vec![definition(code)],
            },
        );
        assert!(
            doc.live_mixer_routing_update(&pass)
                .and_then(|mut candidate| candidate.resolve_dynamic(&installed, 256, 1024))
                .is_err()
        );
        let mute = edit(
            &mut doc,
            MixerEdit::SetChannelGates {
                target: source.clone(),
                muted: Some(true),
                solo: None,
            },
        );
        let gates = |doc: &ProjectDocument| doc.live_mixer_routing_gates(&pass).unwrap();
        let mut closing = gates(&doc);
        assert!(closing.cold_placements().is_empty());
        let closed = closing.resolve_dynamic(&installed, 256, 1024).unwrap();
        assert_eq!(closed.cold_placements(), installed.cold_placements());
        assert_eq!(closing.graph().strips[0].gate, 0.);
        doc.replay(&mute.inverse).unwrap();
        assert!(gates(&doc).resolve_dynamic(&closed, 256, 1024).is_err());
        doc.replay(&changed.inverse).unwrap();
        assert!(gates(&doc).resolve_dynamic(&closed, 256, 1024).is_ok());
    }
    for _ in 0..3 {
        insert(&mut doc, &source, MixerTap::Post, GAIN);
    }
    let (_, full) = resolve(&doc, &pass, &installed);
    assert_eq!(full.cold_placements().len(), 4);
    let room = bus(&doc, 0);
    insert(&mut doc, &room, MixerTap::Pre, GAIN);
    let (_, expanded) = resolve(&doc, &pass, &full);
    assert_eq!(expanded.cold_placements().len(), 5);
}

#[test]
fn a_stateless_master_program_can_change_in_place_but_cannot_move_in_that_same_projection() {
    let mut doc = load(STUDY);
    let pass = prepare(&doc);
    let initial = pass.dynamic_owners().unwrap();
    let master = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    insert(&mut doc, &master, MixerTap::Post, GAIN);
    let (_, installed) = resolve(&doc, &pass, &initial);
    let key = installed.cold_placements()[0].0.clone();
    edit(
        &mut doc,
        MixerEdit::EditEffect {
            target: key.clone(),
            edits: vec![definition("aout1 = ain2\naout2 = ain1")],
        },
    );
    let mut candidate = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(!installed.matches_cold_inserts(&candidate));
    let replaced = candidate.resolve_dynamic(&installed, 256, 1024).unwrap();
    assert!(replaced.matches_cold_inserts(&candidate));
    edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: key,
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    let mut moved = doc.live_mixer_routing_update(&pass).unwrap();
    assert!(moved.resolve_dynamic(&installed, 256, 1024).is_err());
    assert!(moved.resolve_dynamic(&replaced, 256, 1024).is_ok());
}

mod filter;
mod occupied;
mod pi;
mod private;

#[test]
fn an_installed_step_cannot_change_shape_or_grid_on_a_point_edit() {
    use crate::project::mixer::{Curve, Resolution};
    const INSERT: &str =
        include_str!("../../../../../../../../../fixtures/mixer-insert-study.blue");
    let mut xml = INSERT.replace("<mixer>", r#"<mixer panningEnabled="false">"#);
    let start = xml.rfind("<opcodeList>").unwrap();
    xml.replace_range(
        start..xml.rfind("</opcodeList>").unwrap() + "</opcodeList>".len(),
        "",
    );
    let mut doc = load(&xml);
    let master = doc.mixer_snapshot().channels.pop().unwrap();
    let post =
        &xml[xml.rfind("<effect>").unwrap()..xml.rfind("</effect>").unwrap() + "</effect>".len()];
    let effect = post.replace(
        r#"bdresolution="-1"/>"#,
        r#"bdresolution="-1" automationEnabled="true" curve="STEP">
        <line version="2" min="0" max="1"><linePoint x="0" y="0.75"/>
        <linePoint x="0.25" y="0.25"/></line></parameter>"#,
    );
    let effect = doc.detached_effect_transfer(&effect).unwrap();
    for entry in master.pre.iter().chain(&master.post) {
        edit(
            &mut doc,
            MixerEdit::RemoveEntry {
                target: entry.id.clone(),
            },
        );
    }
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_cold_mixer_routing(&plan).unwrap();
    edit(
        &mut doc,
        MixerEdit::PasteEffect {
            channel: master.id.clone(),
            tap: MixerTap::Post,
            after: None,
            effect,
        },
    );
    let active = doc
        .live_mixer_routing_with_inserted_gain(&startup, &plan)
        .unwrap()
        .resolve_dynamic(&startup.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: master.id,
            level: -3.,
        },
    );
    let candidate =
        |doc: &ProjectDocument| doc.live_mixer_inserted_gain_curve(&startup, &plan).unwrap();
    active
        .with_inserted_gain_curve(candidate(&doc), 16, 16)
        .unwrap();

    // Inject only shape or grid on the same owner and revision. A real
    // replacement would also change the widget identity. The quantized
    // version even projects the same points, but needs a different writer.
    let installed = active.inserted_gain_automation().unwrap();
    assert_eq!(installed.binding.resolution(), "-1");
    for (mut curve, mut resolution) in [
        (Curve::Linear, Resolution::default()),
        (Curve::Step, Resolution::decimal("0.25").unwrap()),
    ] {
        let mut doc = doc.clone();
        let master = &mut doc.current.as_mut().unwrap().mixer.master;
        let Entry::Effect(effect) = &mut master.chains[1][0] else {
            panic!()
        };
        let line = &mut effect.parameters[0].automation;
        line.swap_line_metadata(&mut true, &mut curve, &mut resolution);
        let proposal = candidate(&doc);
        let replacement = proposal.inserted_gain_automation().unwrap();
        assert_eq!(replacement.owner, installed.owner);
        assert_eq!(replacement.automation.points, installed.automation.points);
        assert_eq!(
            replacement.binding.parameter_id(),
            installed.binding.parameter_id()
        );
        assert_eq!(curve, Curve::Step);
        assert_eq!(resolution.text, "-1");
        assert!(active.with_inserted_gain_curve(proposal, 16, 16).is_err());
    }
}
