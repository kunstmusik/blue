use super::*;

mod automated;
mod delay;
mod nested;
mod outputs;
mod repeated;
mod restored;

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
    save_mix(study(), tap)
}

fn save_mix(mut doc: ProjectDocument, tap: MixerTap) -> ProjectDocument {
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
    reopen(&doc)
}

fn reopen(doc: &ProjectDocument) -> ProjectDocument {
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let mut copy = ProjectDocument::default();
    assert!(copy.load_xml(&xml, "restored.blue", "restored").ok);
    assert_eq!(copy.project().unwrap().checked_save_xml().unwrap(), xml);
    copy
}

fn check_saved_mix(tap: MixerTap) {
    let mut doc = saved_mix(tap);
    let metered = tap == MixerTap::Pre;
    let root = Capture::new();
    let path = "saved.pcm";
    let (mut session, startup, low, initial) = start_saved(&doc, &root, path, metered.then_some(3));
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
    check_held(&still, &initial, &low);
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

fn start_saved(
    doc: &ProjectDocument,
    root: &Capture,
    path: &str,
    meters: Option<usize>,
) -> (
    EngineSession,
    blue_data::project::LiveMixerRoutingStartup,
    PreparedClip,
    ClipEffect,
) {
    let metered = meters.is_some();
    let (score, plan) = doc.prepare_clips(metered, Default::default()).unwrap();
    let startup = if metered {
        doc.prepare_shared_mixer_routing(&score, &plan)
    } else {
        doc.prepare_shared_cold_mixer_routing(&score, &plan)
    }
    .unwrap();
    let mut config = root.config(path);
    if let Some(strips) = meters {
        let map = score.startup.meter_binding_map.as_ref().unwrap();
        let keys = map
            .entries
            .iter()
            .map(|e| e.csd_key.as_str())
            .collect::<Vec<_>>();
        assert_eq!(keys.len(), strips);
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
    (session, startup, low.clone(), initial)
}

fn check_held(still: &ClipSessionState, initial: &ClipEffect, low: &PreparedClip) {
    let first = frame(initial);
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
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn reopened_pair_preserves_each_tap_and_destination_when_editing_the_second_send() {
    for separate in [false, true] {
        let mut doc = saved_mix(MixerTap::Post);
        if separate {
            apply_edit(&mut doc, MixerEdit::AddSubchannel {});
            let second = doc.mixer_snapshot().channels[2].id.clone();
            apply_edit(
                &mut doc,
                MixerEdit::SetChannelLevel {
                    target: second,
                    level: -12.,
                },
            );
        }
        // Pre feeds the last Subchannel. In the two-destination case the
        // first Send therefore does not feed the first Subchannel.
        add_path(&mut doc, MixerTap::Pre);
        let pre = doc.mixer_snapshot().channels[0].pre[0].id.clone();
        apply_edit(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: pre,
                amount: 0.625,
            },
        );
        let mut doc = reopen(&doc);
        let source = &doc.mixer_snapshot().channels[0];
        let ids = [&source.pre[0].id, &source.post[0].id];
        let root = Capture::new();
        let strips = if separate { 4 } else { 3 };
        let (mut session, startup, low, initial) =
            start_saved(&doc, &root, "pair.pcm", Some(strips));
        let mut points = vec![(frame(&initial), 0.625, 0.375)];
        let still = state_after(&mut session, frame(&initial) + 12_000);
        check_held(&still, &initial, &low);
        let window = wait(&mut session, |state| state.meters);
        assert_eq!(window.lanes.len(), 2 * strips);
        assert!(window.lanes.iter().all(|lane| lane[1] > 0.));
        let owners = startup.dynamic_owners().unwrap();
        let saved = ids.map(|id| owners.controls().iter().find(|t| &t.owner == id).unwrap());
        assert_eq!(saved.map(|t| t.amount), [0.625, 0.375]);
        assert_ne!(saved[0].token, saved[1].token);
        let mut publish = |doc: &ProjectDocument, pre: f64, post: f64| {
            let at = adopt(
                &mut session,
                doc,
                doc.live_mixer_routing_update(&startup).unwrap(),
                points.len() as u64,
            );
            let still = state_after(&mut session, at + 12_000);
            check_held(&still, &initial, &low);
            let routes = session.confirmed_dynamic_routes().unwrap();
            let targets = ids.map(|id| {
                routes
                    .iter()
                    .map(|route| route.target())
                    .find(|target| &target.owner == id)
                    .unwrap()
            });
            assert_eq!(targets.map(|t| t.amount), [pre, post]);
            // The very first publication must retain the startup controls.
            for (target, original) in targets.into_iter().zip(saved) {
                assert_eq!(target.token, original.token);
                assert_eq!(target.incarnation, original.incarnation);
                assert_eq!(target.parameter_id, original.parameter_id);
            }
            points.push((at, pre, post));
        };
        let post = apply_edit(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: ids[1].clone(),
                amount: 0.125,
            },
        );
        publish(&doc, 0.625, 0.125);
        let pre = apply_edit(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: ids[0].clone(),
                amount: 0.25,
            },
        );
        publish(&doc, 0.25, 0.125);
        doc.replay(&pre.inverse).unwrap();
        publish(&doc, 0.625, 0.125);
        doc.replay(&post.inverse).unwrap();
        publish(&doc, 0.625, 0.375);
        session.stop().unwrap();

        let pcm = mono(&root.0.join("pair.pcm"));
        let db = |volume: f64| 10_f64.powf(volume / 20.);
        for (at, pre, post) in points {
            let expected =
                db(-3.) * (1. + post * db(-6.)) + pre * db(if separate { -12. } else { -6. });
            let measured = gain(&pcm, at + 4800, 220.) / (0.12 * db(-6.));
            assert!(
                (expected - measured).abs() < 1e-4,
                "{strips} strips at {at}, measured {measured}, expected {expected}"
            );
        }
    }
}

// Start with a stored manual Send and let its project clock, rather than
// elapsed engine time, cross the two breakpoints. The fixed faders make a
// missing, doubled or wrong-side path distinguishable in the recording.
#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn a_saved_send_uses_the_shared_clock_and_releases_to_its_own_amount() {
    use blue_host::engine::{Curve, CurveKind};

    let doc = saved_mix(MixerTap::Post);
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    assert_eq!(score.tempo[0].bpm, 240.);
    let routing = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let root = Capture::new();
    let path = "parked-saved.pcm";
    let mut session = EngineSession::prepare_clips_with_routing(
        root.config(path),
        &score,
        &plan,
        &routing,
        1,
        None,
    )
    .unwrap();
    let controls = session.confirmed_dynamic_routes().unwrap();
    let send = controls
        .iter()
        .find(|c| c.target().kind == blue_data::project::DynamicMixerKind::Send)
        .unwrap();
    assert_eq!(send.target().amount, 0.375);
    assert!(
        routing
            .graph
            .sends
            .iter()
            .any(|s| s.token == send.target().token && s.incarnation == send.target().incarnation)
    );
    let curve = Curve {
        kind: CurveKind::Step,
        resolution: "-1".into(),
        points: vec![(0., 0.125), (1., 0.75), (2., 0.25)],
    };
    session
        .set_dynamic_mixer_automation(send, Some(curve))
        .unwrap();
    assert!(matches!(
        session.write_dynamic_mixer_control(send, 0.9),
        Err(DeliveryError::Rejected(_))
    ));
    let parked = session.clips_state().unwrap();
    assert_eq!(parked.transport, ScheduledTransport::Parked);
    assert_eq!(state_after(&mut session, parked.frame + 30_000).beat, 0.);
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
    let start = frame(&initial);
    check_held(&state_after(&mut session, start + 36_000), &initial, low);
    session.set_dynamic_mixer_automation(send, None).unwrap();
    let release = session.clips_state().unwrap().frame;
    check_held(&state_after(&mut session, release + 12_000), &initial, low);
    session.write_dynamic_mixer_control(send, 0.625).unwrap();
    let manual = session.clips_state().unwrap().frame;
    check_held(&state_after(&mut session, manual + 12_000), &initial, low);
    session.stop().unwrap();
    let pcm = mono(&root.0.join(path));
    let db = |level: f64| 10_f64.powf(level / 20.);
    for (frame, amount) in [
        (start, 0.125),
        (start + 12_000, 0.75),
        (start + 24_000, 0.25),
        (release, 0.375),
        (manual, 0.625),
    ] {
        let measured = gain(&pcm, frame + 4800, 220.);
        let expected = 0.12 * db(-6.) * db(-3.) * (1. + amount * db(-6.));
        assert!(
            (measured - expected).abs() < 1e-5,
            "at {frame}: measured {measured}, expected {expected}"
        );
    }
}

// The engine retains a token across a manual move, but assignment on
// a saved Send is qualified only at its original attachment.
#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn a_confirmed_manual_move_does_not_transfer_startup_automation_authority() {
    use blue_host::engine::{Curve, CurveKind};
    let mut doc = saved_mix(MixerTap::Post);
    let root = Capture::new();
    let (mut session, startup, low, first) = start_saved(&doc, &root, "moved.pcm", None);
    let handle = |session: &EngineSession| {
        session
            .confirmed_dynamic_routes()
            .unwrap()
            .iter()
            .find(|c| c.target().kind == blue_data::project::DynamicMixerKind::Send)
            .unwrap()
            .clone()
    };
    let original = handle(&session);
    let assignment = || {
        Some(Curve {
            kind: CurveKind::Step,
            resolution: "-1".into(),
            points: vec![(0., 0.125), (1., 0.25)],
        })
    };
    let change = apply_edit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: original.target().owner.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        1,
    );
    let moved = handle(&session);
    assert_eq!(moved.target(), original.target());
    assert!(matches!(
        session.set_dynamic_mixer_automation(&original, assignment()),
        Err(DeliveryError::Fenced)
    ));
    assert!(matches!(
        session.set_dynamic_mixer_automation(&moved, assignment()),
        Err(DeliveryError::Unsupported)
    ));
    session
        .write_dynamic_mixer_control(&moved, moved.target().amount)
        .unwrap();
    doc.replay(&change.inverse).unwrap();
    let at = adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        2,
    );
    let restored = handle(&session);
    session
        .set_dynamic_mixer_automation(&restored, assignment())
        .unwrap();
    check_held(&state_after(&mut session, at + 12_000), &first, &low);
    session.stop().unwrap();
}
