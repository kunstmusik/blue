use super::*;

// Use different non-unity gains on the source and Subchannel. A single
// capture window then distinguishes Pre from Post and catches a double fader.
#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn reopened_pre_and_post_sends_keep_their_mix_through_shared_routing() {
    for tap in [MixerTap::Pre, MixerTap::Post] {
        check_saved_mix(tap);
    }
}

fn add_path(doc: &mut ProjectDocument, tap: MixerTap) -> blue_data::project::ProjectChange {
    let channels = doc.mixer_snapshot().channels;
    let room = &channels[channels.len() - 2];
    apply_edit(
        doc,
        MixerEdit::AddSend {
            channel: channels[0].id.clone(),
            tap,
            destination: room.id.clone(),
        },
    )
}

fn saved_mix(tap: MixerTap) -> ProjectDocument {
    let mut doc = study();
    apply_edit(&mut doc, MixerEdit::AddSubchannel {});
    for (strip, level) in doc.mixer_snapshot().channels.into_iter().zip([-3., -6.]) {
        apply_edit(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: strip.id,
                level,
            },
        );
    }
    add_path(&mut doc, tap);
    let source = &doc.mixer_snapshot().channels[0];
    let path = source
        .pre
        .iter()
        .chain(&source.post)
        .next()
        .unwrap()
        .id
        .clone();
    apply_edit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: path,
            amount: 0.375,
        },
    );
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let mut copy = ProjectDocument::default();
    assert!(copy.load_xml(&xml, "restored.blue", "restored").ok);
    assert_eq!(copy.project().unwrap().checked_save_xml().unwrap(), xml);
    copy
}

fn check_saved_mix(tap: MixerTap) {
    let mut doc = saved_mix(tap);
    let metered = tap == MixerTap::Pre;
    let (score, plan) = doc.prepare_clips(metered, Default::default()).unwrap();
    let startup = if metered {
        doc.prepare_shared_mixer_routing(&score, &plan)
    } else {
        doc.prepare_shared_cold_mixer_routing(&score, &plan)
    }
    .unwrap();
    let root = Capture::new();
    let path = "saved.pcm";
    let mut config = root.config(path);
    if metered {
        let map = score.startup.meter_binding_map.as_ref().unwrap();
        let keys = map
            .entries
            .iter()
            .map(|e| e.csd_key.as_str())
            .collect::<Vec<_>>();
        assert_eq!(keys.len(), 3);
        config.shared_meters = Some(format!("1:2:{}", keys.join(",")));
    }
    let mut session =
        EngineSession::prepare_clips_with_routing(config, &score, &plan, &startup, 1, None)
            .unwrap();
    let low = score.clips.iter().find(|c| c.clip_id == "low").unwrap();
    let ticket = session
        .reserve_clips(
            &[ClipLaunch {
                track_key: low.track_key,
                instance_id: low.instance_id,
                entry: ClipEntry::FromStart,
            }],
            ClipGrid::Immediate,
            true,
        )
        .unwrap();
    let initial = applied(&mut session, ticket);
    let first = frame(&initial);
    state_after(&mut session, first + 12_000);
    apply_edit(&mut doc, MixerEdit::AddSubchannel {});
    let extended = adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        1,
    );
    state_after(&mut session, extended + 12_000);
    let original = session.confirmed_dynamic_routes().unwrap();
    let mut sends = original
        .iter()
        .filter(|c| c.target().kind == blue_data::project::DynamicMixerKind::Send);
    let saved = sends.next().unwrap().target();
    assert!(sends.next().is_none());
    assert_eq!(saved.amount, 0.375);
    let parallel = add_path(
        &mut doc,
        if metered {
            MixerTap::Post
        } else {
            MixerTap::Pre
        },
    );
    let added = adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        2,
    );
    let both = session.confirmed_dynamic_routes().unwrap();
    assert!(both.iter().any(|c| c.target() == saved));
    state_after(&mut session, added + 12_000);
    if metered {
        let window = wait(&mut session, |state| state.meters);
        assert_eq!(window.lanes.len(), 6);
        assert!(window.lanes.iter().all(|lane| lane[1] > 0.));
    }
    doc.replay(&parallel.inverse).unwrap();
    let removed = adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        3,
    );
    let mut still = state_after(&mut session, removed + 12_000);
    // The Post variation also has insert support. A newly attached
    // trim must cross the saved tap without replacing that Send.
    let trims = if tap == MixerTap::Post {
        let source = &doc.mixer_snapshot().channels[0];
        let mut publish = |doc: &ProjectDocument, revision| {
            let at = adopt(
                &mut session,
                doc,
                doc.live_mixer_routing_update(&startup).unwrap(),
                revision,
            );
            still = state_after(&mut session, at + 12_000);
            assert!(
                session
                    .confirmed_dynamic_routes()
                    .unwrap()
                    .iter()
                    .any(|c| c.target() == saved)
            );
            at
        };
        apply_edit(&mut doc, insert(&source.id, TRIM));
        let after = publish(&doc, 4);
        let entry = doc.mixer_snapshot().channels[0].post[1].id.clone();
        let moved = apply_edit(
            &mut doc,
            MixerEdit::MoveEntry {
                target: entry,
                tap: MixerTap::Post,
                index: 0,
            },
        );
        let before = publish(&doc, 5);
        doc.replay(&moved.inverse).unwrap();
        let undone = publish(&doc, 6);
        Some((after, before, undone))
    } else {
        None
    };
    assert_eq!(still.run_token, initial.receipt.run_token);
    let track = still
        .tracks
        .iter()
        .find(|t| t.track_key == low.track_key)
        .unwrap();
    assert_eq!(track.source, ClipSource::Clip(low.instance_id));
    let (phase, period) = track.phase_frames.unwrap();
    let elapsed = (still.frame - first) as f64;
    assert!(elapsed < period && (phase - elapsed).abs() <= BLOCK as f64);
    session.stop().unwrap();
    let pcm = mono(&root.0.join(path));
    let db = |volume: f64| 10_f64.powf(volume / 20.);
    let source = db(-3.);
    let (original, other) = if tap == MixerTap::Pre {
        (1., source)
    } else {
        (source, 1.)
    };
    let mixed = source + 0.375 * original * db(-6.);
    let mut windows = vec![
        (first, mixed),
        (extended, mixed),
        (added, mixed + other),
        (removed, mixed),
    ];
    if let Some((after, before, undone)) = trims {
        // TRIM multiplies the captured left signal by 0.5. After the tap
        // only the main signal changes. Before the tap both paths change.
        let after_tap = source * 0.5 + 0.375 * original * db(-6.);
        windows.extend([
            (after, after_tap),
            (before, mixed * 0.5),
            (undone, after_tap),
        ]);
    }
    for (at, gain_factor) in windows {
        let measured = gain(&pcm, at + 4800, 220.) / (0.12 * db(-6.));
        assert!(
            (measured - gain_factor).abs() < 1e-4,
            "{tap:?} at {at}, measured {measured}, expected {gain_factor}"
        );
    }
}
