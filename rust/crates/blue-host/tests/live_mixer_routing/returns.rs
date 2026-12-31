//! Contrast authored bus lifetime with a running graph's fixed strip identities.
//! The fixture's single 440 Hz note stays held throughout the first performance.
use super::super::*;
use blue_data::project::{EditError, MixerChannel, MixerRoutingIssue, ProjectOperation};

fn check_level(pcm: &[u8], window: usize, scale: f64, label: &str) {
    assert_eq!(&pcm[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(pcm[8..12].try_into().unwrap()),
        RATE as u32
    );
    assert_eq!(u32::from_le_bytes(pcm[12..16].try_into().unwrap()), 2);
    let measured = stereo_rms(pcm, window);
    for (lane, amplitude) in [0.16, 0.08].into_iter().enumerate() {
        let expected = amplitude * scale * 10_f64.powf(-6. / 20.) / std::f64::consts::SQRT_2;
        assert!(
            (measured[lane] - expected).abs() < 0.0001,
            "{label}, frame {window}, lane {lane}: {measured:?}, expected {expected}"
        );
    }
}

const NEW_HALL_DB: f64 = -9.;

// Compare the reloaded graph using its own runtime keys. A missing Send on
// a silent strip cannot be distinguished from a preserved one by PCM alone.
fn check_strip(
    strip: &MixerChannel,
    output: &MixerChannel,
    post: Option<(&MixerChannel, bool, f64)>,
) {
    assert_eq!(strip.output, output.name);
    assert_eq!(strip.output_target.as_ref(), Some(&output.id));
    assert!(strip.pre.is_empty());
    if let Some((bus, enabled, amount)) = post {
        assert_eq!(strip.post.len(), 1);
        let entry = &strip.post[0];
        assert_eq!(entry.name, bus.name);
        assert_eq!(entry.enabled, enabled);
        let send = entry.send.as_ref().unwrap();
        assert_eq!(send.destination.as_ref(), Some(&bus.id));
        assert_eq!(send.amount, amount);
        assert!(send.issue.is_none());
    } else {
        assert!(strip.post.is_empty());
    }
}

fn replay(xml: &str, scale: f64, label: &str, check: impl FnOnce(Vec<MixerChannel>)) {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(xml, "saved.blue", label).ok);
    let channels = doc.mixer_snapshot().channels;
    assert_eq!(channels[0].name, "1");
    let master = channels.last().unwrap();
    assert_eq!(master.name, "Master");
    assert!(master.pre.is_empty() && master.post.is_empty());
    check(channels);
    let (_dir, config) = two_tap_config();
    let capture = config.capture_path.clone().unwrap();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let window = master_windows(&mut run, 0);
    run.stop().unwrap();
    check_level(&fs::read(capture).unwrap(), window, scale, label);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn return_rename_retarget_and_replay_distinguish_retained_and_new_strips() {
    let mut doc = ProjectDocument::default();
    let fixture = include_str!("../../../../fixtures/live-send-study.blue");
    assert!(doc.load_xml(fixture, "returns.blue", "returns").ok);
    let [source, room, delay, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let send = &source.post[0];
    let bus = 10_f64.powf(-6. / 20.);
    let second = 10_f64.powf(-12. / 20.);
    // Distinguish the two paths from each other and from Master fallback.
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: room.id.clone(),
            level: -6.,
        },
    );
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let token = startup.send_token(&send.id).unwrap();
    let (_dir, config) = two_tap_config();
    let capture = config.capture_path.clone().unwrap();
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id.unwrap();
    let first = master_windows(&mut run, 0);
    let initial = 1. + 0.25 * bus;
    let mut observations = vec![("startup", first, initial)];
    let mut audible = 0;
    let mut publish = |doc: &ProjectDocument, label: &'static str, changed: bool, scale: f64| {
        let update = doc.live_mixer_routing_update(&startup).unwrap();
        assert_eq!(update.graph().sends[0].token, token);
        let receipt = run
            .publish_current_routing_and_effect(update, Arc::new(AtomicU32::new(doc.revision())))
            .unwrap();
        assert_eq!(receipt.is_some(), changed, "{label}");
        let state = run.state().unwrap();
        assert_eq!(state.pass_id, Some(pass), "{label}");
        let start = if let Some(receipt) = receipt {
            audible += 1;
            assert_eq!(receipt.revision, doc.revision(), "{label}");
            assert_eq!(receipt.audible_revision, audible, "{label}");
            assert_eq!(receipt.sample_frame % QUANTUM, 0);
            receipt.sample_frame
        } else {
            // Even a no-op needs a new observation after the attempted edit.
            state.sample_frames
        };
        observations.push((label, master_windows(&mut run, start), scale));
    };
    let output = |from: &str, to: &str| MixerEdit::SetOutput {
        target: from.into(),
        destination: to.into(),
    };
    let target = |to: &str| MixerEdit::SetSendDestination {
        target: send.id.clone(),
        destination: to.into(),
    };
    let rename = |id: &str| MixerEdit::RenameSubchannel {
        target: id.into(),
        name: "Hall".into(),
    };

    edit(&mut doc, rename(&room.id));
    let renamed = doc.mixer_snapshot();
    assert_eq!(renamed.channels[1].id, room.id);
    assert_eq!(renamed.channels[2].output, "Hall");
    assert_eq!(renamed.channels[2].output_target.as_ref(), Some(&room.id));
    assert_eq!(renamed.channels[0].post[0].name, "Hall");
    assert_eq!(renamed.channels[0].post[0].id, send.id);
    assert_eq!(renamed.channels[0].post[0].send, send.send);
    let revision = doc.revision();
    // Delay already feeds Hall. A reverse edge by output or Send is unsafe.
    for (attempt, error) in [
        (rename(&delay.id), EditError::DuplicateMixerSubchannelName),
        (
            output(&room.id, &delay.id),
            EditError::MixerRouting(MixerRoutingIssue::Feedback),
        ),
        (
            MixerEdit::SetSendDestination {
                target: room.post[0].id.clone(),
                destination: delay.id.clone(),
            },
            EditError::MixerRouting(MixerRoutingIssue::Feedback),
        ),
    ] {
        let patch = doc.mixer_patch(attempt);
        assert_eq!(
            doc.submit(ProjectOperation::Mixer(patch)).unwrap_err(),
            error
        );
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.mixer_snapshot(), renamed);
    }
    publish(&doc, "rename and rejected edits", false, initial);
    edit(&mut doc, target(&delay.id));
    publish(
        &doc,
        "Send via Delay and Hall",
        true,
        1. + 0.25 * second * bus,
    );
    edit(&mut doc, output(&source.id, &room.id));
    publish(
        &doc,
        "both paths via Hall",
        true,
        bus * (1. + 0.25 * second),
    );
    edit(&mut doc, output(&delay.id, &master.id));
    publish(&doc, "independent Subchannels", true, bus + 0.25 * second);
    edit(&mut doc, target(&room.id));
    let combined = 1.25 * bus;
    publish(&doc, "output and Send to Hall", true, combined);

    // The cross-strip move is authored now but cannot migrate the compiled
    // writer. The new owner has no input, so its Send will be silent on replay.
    let before = doc.mixer_snapshot();
    let moved = edit(
        &mut doc,
        MixerEdit::MoveSend {
            target: send.id.clone(),
            channel: delay.id.clone(),
            tap: MixerTap::Post,
        },
    );
    assert_eq!(doc.mixer_snapshot().channels[2].post[0].id, send.id);
    publish(&doc, "cross-strip move pending", false, combined);
    let moved_xml = doc.project().unwrap().checked_save_xml().unwrap();
    doc.replay(&moved.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot(), before);
    publish(&doc, "Undo move", false, combined);

    let removal = edit(
        &mut doc,
        MixerEdit::RemoveSubchannel {
            target: room.id.clone(),
        },
    );
    let removed = doc.mixer_snapshot();
    assert_eq!(removed.channels[0].output_target.as_ref(), Some(&master.id));
    assert_eq!(
        removed.channels[0].post[0]
            .send
            .as_ref()
            .unwrap()
            .destination
            .as_ref(),
        Some(&master.id)
    );
    assert_eq!(removed.channels[1].id, delay.id);
    let fallback_xml = doc.project().unwrap().checked_save_xml().unwrap();
    publish(&doc, "removed Hall retained", false, combined);
    let redo = doc.replay(&removal.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot(), before);
    publish(&doc, "Undo removal", false, combined);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot(), removed);
    publish(&doc, "Redo removal", false, combined);

    // Reusing a name cannot make a new return own the old strip.
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let added = doc.mixer_snapshot().channels[2].id.clone();
    assert_ne!(added, room.id);
    publish(&doc, "new Subchannel", false, combined);
    edit(&mut doc, rename(&added));
    publish(&doc, "new Hall", false, combined);
    // The new return must be audible on replay even if a direct Send to
    // Delay would otherwise have exactly the same amplitude.
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: added.clone(),
            level: NEW_HALL_DB,
        },
    );
    publish(&doc, "new Hall gain", false, combined);
    edit(&mut doc, output(&added, &delay.id));
    publish(&doc, "new Hall output", false, combined);
    edit(&mut doc, target(&added));
    publish(&doc, "new Hall Send", false, combined);
    let replacement_xml = doc.project().unwrap().checked_save_xml().unwrap();
    run.stop().unwrap();

    let pcm = fs::read(capture).unwrap();
    let sample = |frame: usize, lane: usize| {
        let offset = 16 + frame * 16 + lane * 8;
        f64::from_le_bytes(pcm[offset..offset + 8].try_into().unwrap())
    };
    for (label, frame, scale) in observations {
        check_level(&pcm, frame, scale, label);
        // Every settled sample should be the same held oscillator scaled
        // by the new path. The 50 ms reference spans exactly 22 periods.
        for lane in 0..2 {
            for i in frame..frame + RATE / 20 {
                let reference = first + (i - first) % (RATE / 20);
                let wanted = sample(reference, lane) * scale / initial;
                assert!(
                    (sample(i, lane) - wanted).abs() < 0.00001,
                    "{label} frame {i}, lane {lane}"
                );
            }
        }
    }
    replay(&moved_xml, bus, "moved", |channels| {
        let [source, hall, delay, master] = channels.try_into().unwrap();
        assert_eq!(hall.name, "Hall");
        assert_eq!(delay.name, "Delay");
        check_strip(&source, &hall, None);
        check_strip(&delay, &master, Some((&hall, true, 0.25)));
        check_strip(&hall, &master, Some((&master, false, 0.125)));
    });
    replay(&fallback_xml, 1.25, "fallback", |channels| {
        let [source, delay, master] = channels.try_into().unwrap();
        assert_eq!(delay.name, "Delay");
        check_strip(&source, &master, Some((&master, true, 0.25)));
        check_strip(&delay, &master, None);
    });
    let new_gain = 10_f64.powf(NEW_HALL_DB / 20.);
    replay(
        &replacement_xml,
        1. + 0.25 * new_gain * second,
        "replacement",
        |channels| {
            let [source, delay, hall, master] = channels.try_into().unwrap();
            assert_eq!(delay.name, "Delay");
            assert_eq!(hall.name, "Hall");
            assert_eq!(hall.level, NEW_HALL_DB);
            check_strip(&source, &master, Some((&hall, true, 0.25)));
            check_strip(&hall, &delay, None);
            check_strip(&delay, &master, None);
        },
    );
}

// A terminal, empty Room differs from the populated return retained above.
// Its main path and its parallel Send must change in the same transaction.
#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn remove_last_empty_return_adopts_both_master_paths_in_one_ramp() {
    let fixture = include_str!("../../../../fixtures/live-terminal-return.blue");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(fixture, "room.blue", "room").ok);
    let initial = doc.mixer_snapshot();
    let [source, room, master] = initial.channels.as_slice() else {
        panic!("expected only Room")
    };
    check_strip(source, room, Some((room, true, 0.25)));
    check_strip(room, master, None);
    assert!(!room.muted && !room.solo);
    assert_eq!(room.level, -6.);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_live_mixer_routing(&plan).unwrap();
    let (dir, config) = two_tap_config();
    let capture = config.capture_path.clone().unwrap();
    let engine = config.executable.clone();
    let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
    let pass = run.state().unwrap().pass_id.unwrap();
    let first = master_windows(&mut run, 0);
    let mut adopt = |doc: &ProjectDocument, step| {
        let receipt = run
            .publish_current_routing_and_effect(
                doc.live_mixer_routing_update(&startup).unwrap(),
                Arc::new(AtomicU32::new(doc.revision())),
            )
            .unwrap()
            .expect("both main output and Send must switch live");
        assert_eq!(receipt.revision, doc.revision());
        assert_eq!(receipt.audible_revision, step);
        assert_eq!(receipt.sample_frame % QUANTUM, 0);
        let window = master_windows(&mut run, receipt.sample_frame);
        assert_eq!(run.state().unwrap().pass_id, Some(pass));
        (receipt.sample_frame as usize, window)
    };
    let removal = edit(
        &mut doc,
        MixerEdit::RemoveSubchannel {
            target: room.id.clone(),
        },
    );
    let removed = doc.mixer_snapshot();
    assert_eq!(removed.channels.len(), 2);
    let direct = &removed.channels[0];
    check_strip(direct, master, Some((master, true, 0.25)));
    assert_eq!(direct.id, source.id);
    assert_eq!(direct.post[0].id, source.post[0].id);
    let a = adopt(&doc, 1);
    let redo = doc.replay(&removal.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot(), initial);
    let b = adopt(&doc, 2);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot(), removed);
    let c = adopt(&doc, 3);
    run.stop().unwrap();

    // With no surviving bus the saved project uses ordinary Csound. Its
    // fresh Master-only mix is the full-gain reference at the same sample.
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let mut saved = ProjectDocument::default();
    assert!(saved.load_xml(&xml, "fallback.blue", "fallback").ok);
    let [source, master] = saved.mixer_snapshot().channels.try_into().unwrap();
    assert_eq!(master.name, "Master");
    check_strip(&source, &master, Some((&master, true, 0.25)));
    let csd = dir.0.join("fallback.csd");
    let raw = dir.0.join("fallback.raw");
    fs::write(&csd, saved.to_disk_csd().unwrap()).unwrap();
    let result = std::process::Command::new(engine)
        .current_dir(&dir.0)
        .env("CSOUND7RC", "")
        .args(["--run-csound", "--", "--format=raw:double", "-o"])
        .arg(&raw)
        .arg(&csd)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let disk = fs::read(raw).unwrap();
    let pcm = fs::read(capture).unwrap();
    let bus = 10_f64.powf(-6. / 20.);
    check_level(&pcm, first, 1.25 * bus, "Room");
    let sample = |bytes: &[u8], frame: usize, lane: usize| {
        let offset = frame * 16 + lane * 8;
        f64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap())
    };
    let mut start = first;
    let mut previous = bus;
    for ((frame, window), gain, label) in [(a, 1., "remove"), (b, bus, "Undo"), (c, 1., "Redo")] {
        assert!(frame >= start && window >= frame + RATE / 100);
        check_level(&pcm, window, 1.25 * gain, label);
        for lane in 0..2 {
            let reference = |n| sample(&disk, n, lane);
            let correction = previous * reference(frame - 1) - gain * reference(frame);
            let last = RATE / 100 - 1;
            // Check every sample up to the end of the settled window. Only
            // one 10 ms correction may follow each acknowledged boundary.
            for n in start..window + RATE / 20 {
                let expected = if n < frame {
                    previous * reference(n)
                } else {
                    gain * reference(n)
                        + correction * last.saturating_sub(n - frame) as f64 / last as f64
                };
                let heard = sample(&pcm[16..], n, lane);
                assert!(
                    (heard - expected).abs() < 0.00001,
                    "{label}, adoption {frame}, frame {n}, lane {lane}: {heard} vs {expected}"
                );
            }
        }
        previous = gain;
        start = window + RATE / 20;
    }
}
