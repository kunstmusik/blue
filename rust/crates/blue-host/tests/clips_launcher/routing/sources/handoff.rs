//! Reversed Track strips. Separate stereo lanes make a sibling restart
//! distinguishable from a release on the Track being handed back.
use super::*;

const BEAT: u64 = 12_000; // 240 bpm at 48 kHz
const FILE: &str = "handoff.pcm";

fn project(left: &str, right: &str, looping: bool) -> ProjectDocument {
    let track = |notes: &str| {
        format!(
            r#"<soundObject type="blue.soundObject.GenericScore">
          <startTime>0</startTime><subjectiveDuration>16</subjectiveDuration>
          <timeBehavior>2</timeBehavior><score>{notes}</score></soundObject></track>"#
        )
    };
    let mut xml = two_tracks_xml()
        .replacen(
            "blueMixerOut aTone, aTone * 0.5",
            "blueMixerOut aTone, aTone * 0",
            1,
        )
        .replace(
            "blueMixerOut aTone, aTone * 0.5",
            "blueMixerOut aTone * 0, aTone",
        )
        .replacen(
            "</instrument></track>",
            &format!("</instrument>{}", track(left)),
            1,
        )
        .replace(
            "</instrument></track>",
            &format!("</instrument>{}", track(right)),
        );
    if looping {
        xml = xml
            .replace("15.9 220", "3.9 220")
            .replace(
                "<subjectiveDuration>16</subjectiveDuration>\n          <name>Low",
                "<subjectiveDuration>4</subjectiveDuration>\n          <name>Low",
            )
            .replace(
                "</blueData>",
                "<renderStartTime>2</renderStartTime><renderEndTime>6</renderEndTime>
             <loopRendering>true</loopRendering></blueData>",
            );
    }
    let mut doc = load_sources(&xml);
    apply_edit(&mut doc, MixerEdit::AddSubchannel {});
    let [second, first, bus, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    assert_eq!(
        (second.association.as_str(), first.association.as_str()),
        ("second", "first")
    );
    apply_edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: bus.id,
            level: -6.,
        },
    );
    reopen_sources(doc)
}

fn prepare(
    doc: &ProjectDocument,
    root: &Capture,
) -> (
    EngineSession,
    blue_data::project::LiveMixerRoutingStartup,
    ClipLaunch,
) {
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let session = EngineSession::prepare_clips_with_routing(
        root.config(FILE),
        &score,
        &plan,
        &routing,
        1,
        score.saved_loop(doc).unwrap(),
    )
    .unwrap();
    let clip = score.clips.iter().find(|c| c.clip_id == "low").unwrap();
    assert_eq!((clip.track_key, clip.events[0].pfields[0]), (1, 1.));
    (
        session,
        routing,
        ClipLaunch {
            track_key: clip.track_key,
            instance_id: clip.instance_id,
            entry: ClipEntry::FromStart,
        },
    )
}

fn stereo(root: &Capture) -> [Vec<f64>; 2] {
    let data = fs::read(root.0.join(FILE)).unwrap();
    assert_eq!(&data[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(data[8..12].try_into().unwrap()), RATE);
    assert_eq!(u32::from_le_bytes(data[12..16].try_into().unwrap()), 2);
    let (frames, tail) = data[16..].as_chunks::<16>();
    assert!(tail.is_empty());
    std::array::from_fn(|lane| {
        frames
            .iter()
            .map(|frame| f64::from_le_bytes(frame.as_chunks::<8>().0[lane]))
            .collect()
    })
}

fn sine(samples: u64, frequency: f64, level: f64) -> f64 {
    let angle = std::f64::consts::TAU * frequency * samples as f64 / f64::from(RATE);
    0.12 * db(-6.) * db(level) * angle.sin()
}

fn check(pcm: &[f64], range: std::ops::Range<u64>, expected: impl Fn(u64) -> f64) {
    for at in range {
        let actual = pcm[at as usize];
        let wanted = expected(at);
        assert!(
            (actual - wanted).abs() < 1e-5,
            "frame {at}: {actual} vs {wanted}"
        );
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn track_output_adopts_before_a_bar_launch_and_survives_quantized_return() {
    // The 770 Hz attack is covered by the Clip. Return at beat eight
    // must wait for the next authored attack at nine.
    let mut doc = project(
        "i7 0 5.9 330 0.12\ni7 6 2.9 770 0.12\ni7 9 4 440 0.12",
        "i7 0 15.9 551.5 0.12",
        false,
    );
    let root = Capture::new();
    let (mut session, routing, low) = prepare(&doc, &root);
    let owner = session.launch_name().to_owned();
    let play = session.play_shared_score().unwrap();
    let start = frame(&applied(&mut session, play));
    let initial = state_after(&mut session, start + 6000);
    assert!(initial.score_participating);
    let launch = session.reserve_clips(&[low], ClipGrid::Bar, true).unwrap();
    let pending = |session: &mut EngineSession, ticket: ClipTicket| {
        wait(session, |s| {
            s.tracks[0].pending.filter(|p| p.command_id == ticket.id())
        });
    };
    pending(&mut session, launch);
    let publish = |session: &mut EngineSession, doc: &ProjectDocument, revision| {
        adopt(
            session,
            doc,
            doc.live_mixer_routing_update(&routing).unwrap(),
            revision,
        )
    };
    let [_, first, bus, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let route = apply_edit(
        &mut doc,
        MixerEdit::SetOutput {
            target: first.id,
            destination: bus.id,
        },
    );
    let routed = publish(&mut session, &doc, 1);
    let waiting = state_after(&mut session, routed + 6000);
    assert_eq!(waiting.tracks[0].source, ClipSource::Score);
    assert_eq!(waiting.tracks[0].pending.unwrap().command_id, launch.id());
    let started = applied(&mut session, launch);
    let clip = frame(&started);
    assert_eq!(clip, launch.crossing().unwrap().frame);
    assert_eq!(clip, start + 4 * BEAT);
    assert_eq!(started.receipt.run_token, initial.run_token);
    let held = state_after(&mut session, clip + 6000);
    assert_eq!(held.tracks[0].source, ClipSource::Clip(low.instance_id));
    assert_eq!(held.tracks[1].source, ClipSource::Score);
    let back = session.return_tracks(&[1], ClipGrid::Bar).unwrap();
    pending(&mut session, back);
    let redo = doc.replay(&route.inverse).unwrap();
    let direct = publish(&mut session, &doc, 2);
    state_after(&mut session, direct + 6000);
    doc.replay(&redo.inverse).unwrap();
    let restored = publish(&mut session, &doc, 3);
    let returned = applied(&mut session, back);
    let handback = frame(&returned);
    assert!(restored + 6000 < handback);
    assert_eq!(handback, back.crossing().unwrap().frame);
    assert_eq!(handback, start + 8 * BEAT);
    assert_eq!(returned.receipt.members[0].source, ClipSource::Score);
    // Beat nine falls exactly halfway through a k-period. Stock Csound
    // rounds the nominal onset to the next block at this tie.
    let attack = handback + ((BEAT + BLOCK / 2) / BLOCK) * BLOCK;
    let end = attack + 6000;
    let final_state = state_after(&mut session, end);
    assert_eq!(final_state.run_token, initial.run_token);
    assert_eq!(session.launch_name(), owner);
    session.stop().unwrap();

    let [left, right] = stereo(&root);
    // One uninterrupted oscillator throughout, including each graph change.
    // The Master bridge applies to both lanes, even the unchanged sibling.
    let peer = |at: u64| sine(at - start, 551.5, -9.);
    let last = u64::from(RATE) / 100 - 1;
    check(&right, start..routed, peer);
    for (at, until) in [(routed, direct), (direct, restored), (restored, end)] {
        let offset = peer(at - 1) - peer(at);
        check(&right, at..until, |i| {
            peer(i) + offset * last.saturating_sub(i - at) as f64 / last as f64
        });
    }
    // The output bridge decays the final-sample difference over 10 ms.
    check(&left, start..routed, |at| sine(at - start, 330., -3.));
    for (at, until, onset, hz, before, after) in [
        (routed, clip, start, 330., -3., -9.),
        (direct, restored, clip, 220., -9., -3.),
        (restored, handback, clip, 220., -3., -9.),
    ] {
        let offset = sine(at - 1 - onset, hz, before) - sine(at - onset, hz, after);
        check(&left, at..until, |i| {
            sine(i - onset, hz, after) + offset * last.saturating_sub(i - at) as f64 / last as f64
        });
    }
    check(&left, clip + 2 * BLOCK..direct, |at| {
        sine(at - clip, 220., -9.)
    });
    check(&left, handback + 2 * BLOCK..attack, |_| 0.);
    check(&left, attack..end, |at| sine(at - attack, 440., -9.));
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn embedded_tracks_join_pause_wrap_and_replay_without_reusing_a_stale_launch() {
    let doc = project("i7 2 3.9 330 0.12", "i7 2 3.9 550 0.12", true);
    let root = Capture::new();
    let (mut session, _, low) = prepare(&doc, &root);
    let owner = session.launch_name().to_owned();
    let range = Some((2., 6.));
    assert_eq!(session.clips_state().unwrap().loop_range, range);
    let launch = session
        .reserve_clips(&[low], ClipGrid::Immediate, true)
        .unwrap();
    let played = applied(&mut session, launch);
    let start = frame(&played);
    assert_eq!(played.receipt.crossing.unwrap().beat, 0.);
    let solo = state_after(&mut session, start + 6000);
    assert!(!solo.score_participating);
    let join = session.play_shared_score().unwrap();
    let joined = applied(&mut session, join);
    assert_eq!(joined.receipt.run_token, solo.run_token);
    assert_eq!(joined.releases, 0);
    // Pause while both the second Track's first scheduled note and the
    // initial Clip voice are sounding. Neither may reattack on Resume.
    let duet = state_after(&mut session, start + 2 * BEAT + 6000);
    assert!(duet.score_participating);
    let pause = session.pause_shared_score(duet.run_token).unwrap();
    let paused = applied(&mut session, pause);
    assert!(paused.releases >= 2);
    let at = paused.receipt.crossing.unwrap();
    assert!((2.0..3.5).contains(&at.beat));
    let frozen = session.clips_state().unwrap();
    assert_eq!(frozen.transport, ScheduledTransport::Paused);
    let (phase, cycle) = frozen.tracks[0].phase_frames.unwrap();
    assert_eq!(cycle, (4 * BEAT) as f64);
    assert!((phase - (at.frame - start) as f64).abs() <= BLOCK as f64);
    let still = state_after(&mut session, at.frame + 6000);
    assert_eq!(still.beat, at.beat);
    assert_eq!(still.tracks[0].phase_frames, Some((phase, cycle)));
    let resume = session.resume_shared_score(duet.run_token).unwrap();
    let resumed = applied(&mut session, resume).receipt.crossing.unwrap();
    assert_eq!((resumed.beat, resumed.pass), (at.beat, at.pass));
    // The Clip repeats at elapsed beat four, the Score at six. The
    // rewind to two leaves the second Clip cycle half-way through.
    let origin = start + (resumed.frame - at.frame);
    let repeat = origin + 4 * BEAT;
    let wrap = origin + 6 * BEAT;
    let rolled = state_after(&mut session, wrap + 6000);
    assert_eq!(rolled.pass, 1);
    assert_eq!(rolled.loop_range, range);
    assert_eq!(rolled.run_token, duet.run_token);
    assert_eq!(rolled.tracks[0].source, ClipSource::Clip(low.instance_id));
    assert_eq!(rolled.tracks[1].source, ClipSource::Score);
    assert!((rolled.beat - 2. - (rolled.frame - wrap) as f64 / BEAT as f64).abs() < 0.0001);
    let (elapsed, period) = rolled.tracks[0].phase_frames.unwrap();
    assert_eq!(period, cycle);
    assert!((elapsed - (rolled.frame - repeat) as f64).abs() <= BLOCK as f64);

    let pending = session.reserve_clips(&[low], ClipGrid::Bar, false).unwrap();
    wait(&mut session, |state| {
        state.tracks[0]
            .pending
            .filter(|p| p.command_id == pending.id())
    });
    let park = session.park_shared_score(rolled.run_token).unwrap();
    let stopped = applied(&mut session, park);
    assert!(stopped.releases >= 2);
    let quiet = frame(&stopped);
    let parked = state_after(&mut session, quiet + 6000);
    assert_eq!(parked.transport, ScheduledTransport::Parked);
    assert!(
        parked
            .tracks
            .iter()
            .all(|t| t.pending.is_none() && t.source == ClipSource::Score)
    );
    let replay = session.play_shared_score().unwrap();
    let replayed = applied(&mut session, replay);
    let restarted = frame(&replayed);
    assert_eq!(replayed.receipt.run_token, parked.run_token + 1);
    assert_eq!(replayed.receipt.crossing.unwrap().beat, 2.);
    assert!(matches!(
        session.ready_clips(&pending),
        Err(DeliveryError::Fenced)
    ));
    assert!(matches!(
        session.park_shared_score(rolled.run_token),
        Err(DeliveryError::Fenced)
    ));
    state_after(&mut session, restarted + 6000);
    assert_eq!(session.launch_name(), owner);
    session.stop().unwrap();

    let [left, right] = stereo(&root);
    check(&left, start..at.frame, |i| sine(i - start, 220., -3.));
    check(&right, start..start + 2 * BEAT, |_| 0.);
    check(&right, start + 2 * BEAT..at.frame, |i| {
        sine(i - start - 2 * BEAT, 550., -9.)
    });
    check(&left, at.frame + 2 * BLOCK..repeat, |_| 0.);
    check(&right, at.frame + 2 * BLOCK..wrap, |_| 0.);
    check(&left, repeat..quiet, |i| sine(i - repeat, 220., -3.));
    check(&right, wrap..quiet, |i| sine(i - wrap, 550., -9.));
    for lane in [&left, &right] {
        check(lane, quiet + 2 * BLOCK..restarted, |_| 0.);
    }
    check(&left, restarted..restarted + 6000, |i| {
        sine(i - restarted, 330., -3.)
    });
    check(&right, restarted..restarted + 6000, |i| {
        sine(i - restarted, 550., -9.)
    });
}
