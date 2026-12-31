//! The first pasted Master Post writer must read the launcher's project beat.
use super::*;
use blue_data::project::{EnginePlan, LiveMixerRoutingStartup};

fn paste_gain(doc: &mut ProjectDocument) -> blue_data::project::ProjectChange {
    // Retain the study's bound stereo knob, without its private UDO.
    let post = include_str!("../../../../../fixtures/mixer-insert-study.blue")
        .split_once(r#"<effectsChain bin="post">"#)
        .unwrap()
        .1;
    let (body, rest) = post.split_once("<opcodeList>").unwrap();
    let widgets = rest
        .split_once("</opcodeList>")
        .unwrap()
        .1
        .split_once("</effect>")
        .unwrap()
        .0;
    let xml = format!("{body}{widgets}</effect>").replace(
        r#"bdresolution="-1"/>"#,
        r#"bdresolution="-1" automationEnabled="true">
        <line version="2" min="0" max="1">
          <linePoint x="0" y="0.875"/><linePoint x="1.5" y="0.125"/>
          <linePoint x="4" y="0.75"/>
        </line></parameter>"#,
    );
    let effect = doc.detached_effect_transfer(xml.trim()).unwrap();
    let channel = doc.mixer_snapshot().channels.pop().unwrap().id;
    apply_edit(
        doc,
        MixerEdit::PasteEffect {
            channel,
            tap: MixerTap::Post,
            after: None,
            effect,
        },
    )
}

fn prepare_study(
    doc: &ProjectDocument,
    root: &Capture,
) -> (
    EngineSession,
    LiveMixerRoutingStartup,
    EnginePlan,
    ClipLaunch,
) {
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let startup = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    let session = EngineSession::prepare_clips_with_routing(
        root.config("gain.pcm"),
        &score,
        &plan,
        &startup,
        1,
        None,
    )
    .unwrap();
    let low = score.clips.iter().find(|c| c.clip_id == "low").unwrap();
    let launch = ClipLaunch {
        track_key: low.track_key,
        instance_id: low.instance_id,
        entry: ClipEntry::FromStart,
    };
    (session, startup, plan, launch)
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn pasted_master_gain_follows_shared_beats_and_undo_keeps_the_held_clip_in_phase() {
    let mut doc = shared_clock_study();
    let root = Capture::new();
    let (mut session, startup, plan, low) = prepare_study(&doc, &root);
    let owner = session.launch_name().to_owned();
    let launch = |session: &mut EngineSession| {
        let ticket = session
            .reserve_clips(&[low], ClipGrid::Immediate, true)
            .unwrap();
        let initial = applied(session, ticket);
        assert_eq!(initial.receipt.crossing.unwrap().beat, 0.);
        (frame(&initial), initial.receipt.run_token)
    };
    let parked = session.clips_state().unwrap();
    let still = state_after(&mut session, parked.frame + 16_000);
    assert_eq!(still.transport, ScheduledTransport::Parked);
    assert_eq!(still.beat, 0.);
    let (start, run) = launch(&mut session);
    state_after(&mut session, start + 12_000);
    let pasted = paste_gain(&mut doc);
    let proposal = || {
        doc.shared_live_mixer_routing_with_inserted_gain(&startup, &plan)
            .unwrap()
    };
    let install = adopt(&mut session, &doc, proposal(), 1);
    let handle = session.confirmed_inserted_gain().unwrap().clone();
    assert!(handle.lane().uses_project_beats());
    assert!(matches!(
        session.preview_inserted_gain_amount(&handle, Some(0.5)),
        Err(DeliveryError::Unsupported)
    ));
    assert!(matches!(
        session.replace_inserted_gain_curve(&handle, proposal()),
        Err(DeliveryError::Unsupported)
    ));

    // At 120 BPM the 1.5-beat turn is 36,000 frames after launch.
    // Undo on the rising leg, before reaching the final value.
    assert!(install >= start + 12_000 && install + 4_800 < start + 36_000);
    state_after(&mut session, start + 52_800);
    let redo = doc.replay(&pasted.inverse).unwrap();
    let removed = adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        2,
    );
    assert!(session.confirmed_inserted_gain().is_none());
    let held = state_after(&mut session, removed + 9_600);
    assert_eq!(held.run_token, run);
    assert_eq!(session.launch_name(), owner);
    let track = held
        .tracks
        .iter()
        .find(|t| t.track_key == low.track_key)
        .unwrap();
    assert_eq!(track.source, ClipSource::Clip(low.instance_id));
    let (phase, period) = track.phase_frames.unwrap();
    let elapsed = (held.frame - start) as f64;
    assert!(elapsed < period && (phase - elapsed).abs() <= BLOCK as f64);

    // Restore the writer on the same pass. The next launch must rewind
    // through beat zero even while the engine's sample clock keeps running.
    doc.replay(&redo.inverse).unwrap();
    let restored = adopt(
        &mut session,
        &doc,
        doc.shared_live_mixer_routing_with_inserted_gain(&startup, &plan)
            .unwrap(),
        3,
    );
    state_after(&mut session, restored + 8_000);
    let ticket = session.play_shared_score().unwrap();
    assert_eq!(applied(&mut session, ticket).receipt.run_token, run);
    let pause = session.pause_shared_score(run).unwrap();
    let paused = applied(&mut session, pause).receipt.crossing.unwrap();
    let frozen = state_after(&mut session, paused.frame + 8_000);
    assert_eq!(frozen.transport, ScheduledTransport::Paused);
    assert_eq!(frozen.beat, paused.beat);
    let resume = session.resume_shared_score(run).unwrap();
    let resumed = applied(&mut session, resume).receipt.crossing.unwrap();
    assert_eq!(resumed.beat, paused.beat);
    state_after(&mut session, resumed.frame + 8_000);
    // Pause released the original voice. Resume advances the clock but
    // never replays that note. Trigger a fresh note on this same run.
    let ticket = session
        .reserve_clips(&[low], ClipGrid::Immediate, true)
        .unwrap();
    let attack = applied(&mut session, ticket);
    assert_eq!(attack.receipt.run_token, run);
    let attack = attack.receipt.crossing.unwrap();
    assert!(attack.beat > resumed.beat);
    state_after(&mut session, attack.frame + 8_000);
    let park = session.park_shared_score(run).unwrap();
    let stopped = frame(&applied(&mut session, park));
    assert_eq!(
        state_after(&mut session, stopped + 8_000).transport,
        ScheduledTransport::Parked
    );
    let (again, _) = launch(&mut session);
    state_after(&mut session, again + 18_000);
    assert_eq!(session.launch_name(), owner);
    session.stop().unwrap();

    for_each_lane(&root, |pcm, lane| {
        verify(pcm, lane, start, install, removed, restored);
        for first in [paused.frame, resumed.frame, stopped] {
            assert!(
                pcm[first as usize + 4_800..first as usize + 7_200]
                    .iter()
                    .all(|sample| sample.abs() < 1e-6)
            );
        }
        check_running(pcm, lane, attack.frame, attack.beat, 4_800);
        check_running(pcm, lane, again, 0., 4_800);
    });
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn quantized_clip_relaunch_keeps_the_pasted_gain_on_the_running_score_clock() {
    let mut doc = shared_clock_study();
    let root = Capture::new();
    let (mut session, startup, plan, low) = prepare_study(&doc, &root);
    let owner = session.launch_name().to_owned();
    let first = session
        .reserve_clips(&[low], ClipGrid::Immediate, true)
        .unwrap();
    let initial = applied(&mut session, first);
    let start = frame(&initial);
    let run = initial.receipt.run_token;
    assert_eq!(initial.receipt.crossing.unwrap().beat, 0.);
    state_after(&mut session, start + 12_000);
    let _ = paste_gain(&mut doc);
    let proposal = doc
        .shared_live_mixer_routing_with_inserted_gain(&startup, &plan)
        .unwrap();
    let install = adopt(&mut session, &doc, proposal, 1);
    assert!(install + 480 < start + 24_000);
    let handle = session.confirmed_inserted_gain().unwrap().clone();
    assert!(handle.lane().uses_project_beats());
    let join = session.play_shared_score().unwrap();
    assert_eq!(applied(&mut session, join).receipt.run_token, run);
    assert!(state_after(&mut session, start + 29_000).score_participating);

    // Stop on beat two, after the turn. The Score's first event isn't
    // until beat eight, so even a premature Clip attack breaks silence.
    let stop = session.stop_all_clips(ClipGrid::Beat).unwrap();
    let stopped = applied(&mut session, stop);
    assert_eq!(frame(&stopped), start + 48_000);
    assert_eq!(stopped.receipt.run_token, run);
    assert_eq!(stopped.receipt.crossing.unwrap().beat, 2.);
    assert!(stopped.releases > 0);
    let quiet = state_after(&mut session, start + 56_000);
    assert_eq!(quiet.transport, ScheduledTransport::Playing);
    assert!(quiet.score_participating && quiet.beat > 2.);
    assert_eq!(quiet.run_token, run);
    assert!(
        quiet
            .tracks
            .iter()
            .any(|t| t.track_key == low.track_key && t.source == ClipSource::Stopped)
    );
    let same_writer = |session: &EngineSession| {
        assert_eq!(session.launch_name(), owner);
        assert!(std::ptr::eq(
            session.confirmed_inserted_gain().unwrap().lane(),
            handle.lane()
        ));
    };
    same_writer(&session);

    let next = session.reserve_clips(&[low], ClipGrid::Beat, true).unwrap();
    let grid = next.crossing().unwrap();
    assert_eq!(grid.beat, 3.);
    assert_eq!(grid.frame, start + 72_000);
    let attack = applied(&mut session, next);
    assert_eq!(frame(&attack), grid.frame);
    assert_eq!(attack.receipt.crossing, Some(grid));
    assert_eq!(attack.receipt.run_token, run);
    let playing = state_after(&mut session, grid.frame + 20_000);
    assert!(playing.score_participating && playing.beat > grid.beat);
    assert_eq!(playing.run_token, run);
    assert!(
        playing
            .tracks
            .iter()
            .any(|t| t.track_key == low.track_key && t.source == ClipSource::Clip(low.instance_id))
    );
    same_writer(&session);
    session.stop().unwrap();

    for_each_lane(&root, |pcm, lane| {
        check_running(pcm, lane, start, 0., 24_000);
        // The reserved stop must leave the Clip audible up to beat two.
        check_running(pcm, lane, start, 0., 45_600);
        assert!(
            pcm[(frame(&stopped) + 4_800) as usize..grid.frame as usize]
                .iter()
                .all(|sample| sample.abs() < 1e-6)
        );
        // A writer frozen at Stop, restarted on entry or held at the
        // crossing value cannot match both windows on the rising leg.
        for offset in [0, 16_800] {
            check_running(pcm, lane, grid.frame, grid.beat, offset);
        }
    });
}

fn for_each_lane(root: &Capture, mut check: impl FnMut(&[f64], usize)) {
    let bytes = fs::read(root.0.join("gain.pcm")).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), RATE);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    for lane in 0..2 {
        let pcm = bytes[16..]
            .chunks_exact(16)
            .map(|pair| {
                let i = lane * 8;
                f64::from_le_bytes(pair[i..i + 8].try_into().unwrap())
            })
            .collect::<Vec<_>>();
        check(&pcm, lane);
    }
}

fn check_running(pcm: &[f64], lane: usize, first: u64, beat: f64, offset: u64) {
    let dry = [0.12, 0.06][lane] * 10_f64.powf(-6. / 20.);
    // Each attack can start at a different oscillator phase. Recover dry
    // amplitude over eleven periods using the expected block-held gain.
    let normalized: Vec<_> = (offset..offset + 2_400)
        .map(|offset| {
            let elapsed = offset - offset % BLOCK;
            pcm[(first + offset) as usize] / amount(beat + elapsed as f64 / 24_000.)
        })
        .collect();
    let actual = gain(&normalized, 0, 220.) / dry;
    assert!(
        (actual - 1.).abs() < 0.0005,
        "lane {lane} after {first} + {offset}: recovered dry ratio {actual}"
    );
}

fn amount(beat: f64) -> f64 {
    if beat < 1.5 {
        0.875 - 0.5 * beat
    } else {
        0.125 + 0.25 * (beat.min(4.) - 1.5)
    }
}

fn verify(pcm: &[f64], lane: usize, start: u64, install: u64, removed: u64, restored: u64) {
    let dry = start + 4_800;
    let amplitude = [0.12, 0.06][lane] * 10_f64.powf(-6. / 20.);
    assert!((gain(pcm, dry, 220.) - amplitude).abs() < 1e-4);
    assert!(removed > start + 36_000 && removed < start + 96_000);
    assert!(restored > removed + 480);
    // Eleven periods per 50 ms. The same dry reference covers both
    // transitions and Undo without assuming the voice's original phase.
    let fade = |i: u64| (i as f64 / 479.).min(1.);
    for i in dry..restored + 8_000 {
        let block = i - i % BLOCK;
        // Undo withdraws the private writer after the engine receipt, so
        // the retiring processor can hold its last value during the fade.
        // Bound that short interval by the previous and current blocks.
        let earliest = if (removed..restored).contains(&i) {
            removed - BLOCK
        } else {
            block
        };
        let low = amount((earliest - start) as f64 / 24_000.);
        let high = amount((block - start) as f64 / 24_000.);
        let mix = if i < install {
            0.
        } else if i < removed {
            fade(i - install)
        } else if i < restored {
            1. - fade(i - removed)
        } else {
            fade(i - restored)
        };
        let reference = dry + (i - dry) % 2_400;
        let expected = |gain: f64| pcm[reference as usize] * (1. + (gain - 1.) * mix);
        let a = expected(low);
        let b = expected(high);
        let actual = pcm[i as usize];
        assert!(
            (a.min(b) - 1e-6..=a.max(b) + 1e-6).contains(&actual),
            "lane {lane}, frame {i}: {actual} vs {a}..{b}"
        );
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn pasted_gain_wraps_with_the_saved_score_while_the_clip_keeps_its_phase() {
    // A short Score tone inside each pass leaves both boundaries clear.
    let xml = phase_study()
        .replace("t 0 240", "t 0 120")
        .replace(
            r#"<track name="Second" uniqueId="second"/>"#,
            r#"<track name="Second" uniqueId="second">
            <soundObject type="blue.soundObject.GenericScore">
                <startTime>0</startTime><subjectiveDuration>6</subjectiveDuration>
                <timeBehavior>2</timeBehavior><score>i1 2.8 0.4 550 0.12</score>
            </soundObject></track>"#,
        )
        .replace(
            "</blueData>",
            "<renderStartTime>1</renderStartTime><renderEndTime>4</renderEndTime>
             <loopRendering>true</loopRendering></blueData>",
        );
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(&xml, "loop.blue", "saved-clock");
    assert!(loaded.ok, "{loaded:?}");
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let range = score.saved_loop(&doc).unwrap();
    assert_eq!(range, Some((1., 4.)));
    let startup = doc
        .prepare_shared_cold_mixer_routing(&score, &plan)
        .unwrap();
    let root = Capture::new();
    let mut session = EngineSession::prepare_clips_with_routing(
        root.config("gain.pcm"),
        &score,
        &plan,
        &startup,
        1,
        range,
    )
    .unwrap();
    let owner = session.launch_name().to_owned();
    assert_eq!(session.clips_state().unwrap().loop_range, range);
    let clip = score.clips.iter().find(|c| c.clip_id == "low").unwrap();
    let low = ClipLaunch {
        track_key: clip.track_key,
        instance_id: clip.instance_id,
        entry: ClipEntry::FromStart,
    };
    let launch = session
        .reserve_clips(&[low], ClipGrid::Immediate, true)
        .unwrap();
    let attack = applied(&mut session, launch);
    let start = frame(&attack);
    let run = attack.receipt.run_token;
    assert_eq!(attack.receipt.crossing.unwrap().beat, 0.);
    state_after(&mut session, start + 12_000);
    let join = session.play_shared_score().unwrap();
    assert_eq!(applied(&mut session, join).receipt.run_token, run);
    let pasted = paste_gain(&mut doc);
    let proposal = doc
        .shared_live_mixer_routing_with_inserted_gain(&startup, &plan)
        .unwrap();
    let install = adopt(&mut session, &doc, proposal, 1);
    assert!(install + 480 < start + 48_000);

    // Clips start at zero. Only the Score rewinds to beat one after beat four.
    let original = session.confirmed_inserted_gain().unwrap().clone();
    let check_wrap = |session: &mut EngineSession,
                      pass: u64,
                      handle: &blue_host::engine::InsertedGainControl| {
        let wrap = start + 96_000 + (pass - 1) * 72_000;
        for target in [wrap - 7_200, wrap + 7_200] {
            let state = state_after(session, target);
            assert!(state.frame < target + 4_800);
            assert_eq!(state.loop_range, range);
            assert_eq!(state.run_token, run);
            assert!(state.score_participating);
            assert_eq!(state.pass, pass - u64::from(target < wrap));
            let expected =
                if target < wrap { 4. } else { 1. } + (state.frame as f64 - wrap as f64) / 24_000.;
            assert!((state.beat - expected).abs() < 0.0001, "{state:?}");
            let track = state
                .tracks
                .iter()
                .find(|t| t.track_key == low.track_key)
                .unwrap();
            assert_eq!(track.source, ClipSource::Clip(low.instance_id));
            let (phase, period) = track.phase_frames.unwrap();
            let elapsed = (state.frame - start) as f64;
            assert!(elapsed < period && (phase - elapsed).abs() <= BLOCK as f64);
            assert_eq!(session.launch_name(), owner);
            assert!(std::ptr::eq(
                session.confirmed_inserted_gain().unwrap().lane(),
                handle.lane()
            ));
        }
    };
    check_wrap(&mut session, 1, &original);
    check_wrap(&mut session, 2, &original);
    let redo = doc.replay(&pasted.inverse).unwrap();
    let removed = adopt(
        &mut session,
        &doc,
        doc.live_mixer_routing_update(&startup).unwrap(),
        2,
    );
    assert!(session.confirmed_inserted_gain().is_none());
    state_after(&mut session, removed + 9_600);
    doc.replay(&redo.inverse).unwrap();
    let restored = adopt(
        &mut session,
        &doc,
        doc.shared_live_mixer_routing_with_inserted_gain(&startup, &plan)
            .unwrap(),
        3,
    );
    assert!(restored + 480 < start + 232_800);
    let replacement = session.confirmed_inserted_gain().unwrap().clone();
    assert!(!std::ptr::eq(original.lane(), replacement.lane()));
    check_wrap(&mut session, 3, &replacement);
    session.stop().unwrap();

    for_each_lane(&root, |pcm, lane| {
        let dry = [0.12, 0.06][lane] * 10_f64.powf(-6. / 20.);
        let check = phase_check(pcm, lane, start);
        for frame in removed + 4_800..removed + 7_200 {
            check(frame, 1.);
        }
        for wrap in [start + 96_000, start + 168_000, start + 240_000] {
            // The joined Score plays a 550 Hz note around beat three.
            assert!(gain_over(pcm, wrap - 24_000, 550., 4_800) > dry * 0.4);
            check_crossing(&check, wrap, 4., 1.);
        }
    });
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn pasted_gain_seeks_with_the_score_without_restarting_the_held_clip() {
    let mut doc = clock_study_from(phase_study());
    let root = Capture::new();
    let (mut session, startup, plan, low) = prepare_study(&doc, &root);
    let owner = session.launch_name().to_owned();
    let ticket = session
        .reserve_clips(&[low], ClipGrid::Immediate, true)
        .unwrap();
    let attack = applied(&mut session, ticket);
    let start = frame(&attack);
    let run = attack.receipt.run_token;
    assert_eq!(attack.receipt.crossing.unwrap().beat, 0.);
    state_after(&mut session, start + 12_000);
    let join = session.play_shared_score().unwrap();
    let joined = applied(&mut session, join);
    assert_eq!(joined.receipt.run_token, run);
    assert!(frame(&joined) >= start);
    let _ = paste_gain(&mut doc);
    let proposal = doc
        .shared_live_mixer_routing_with_inserted_gain(&startup, &plan)
        .unwrap();
    let installed = adopt(&mut session, &doc, proposal, 1);
    let handle = session.confirmed_inserted_gain().unwrap().clone();
    let mut origin = start;
    let mut beat = 0.;
    let mut crossings = Vec::new();
    assert!(state_after(&mut session, installed + 6_400).score_participating);
    for (target, forward) in [(1.5, true), (0.25, false)] {
        let seek = session.seek_shared_score(target).unwrap();
        let reply = applied(&mut session, seek);
        let at = frame(&reply);
        assert_eq!(reply.receipt.run_token, run);
        let crossing = reply.receipt.crossing.unwrap();
        assert_eq!((crossing.frame, crossing.beat), (at, target));
        let old = beat + (at - origin) as f64 / 24_000.;
        assert_eq!(old < target, forward, "seek from {old} to {target}");
        assert!((amount(old) - amount(target)).abs() > 0.1);
        crossings.push((at, old, target));
        let state = state_after(&mut session, at + 6_400);
        assert!(state.score_participating);
        assert_eq!(state.run_token, run);
        assert!((state.beat - target - (state.frame - at) as f64 / 24_000.).abs() < 0.0001);
        let track = state
            .tracks
            .iter()
            .find(|t| t.track_key == low.track_key)
            .unwrap();
        assert_eq!(track.source, ClipSource::Clip(low.instance_id));
        let (phase, period) = track.phase_frames.unwrap();
        let elapsed = (state.frame - start) as f64;
        assert!(elapsed < period && (phase - elapsed).abs() <= BLOCK as f64);
        assert_eq!(session.launch_name(), owner);
        assert!(std::ptr::eq(
            session.confirmed_inserted_gain().unwrap().lane(),
            handle.lane()
        ));
        origin = at;
        beat = target;
    }
    session.stop().unwrap();
    for_each_lane(&root, |pcm, lane| {
        let check = phase_check(pcm, lane, start);
        for &(at, old, target) in &crossings {
            check_crossing(&check, at, old, target);
        }
    });
}

// Seven cycles in 1,536 frames. The saved loop crossings occur at
// different phases and the Clip keeps playing across Score seeks.
fn phase_study() -> String {
    study_xml().replace("15.9 220 0.12", "15.9 218.75 0.12")
}

fn phase_check(pcm: &[f64], lane: usize, start: u64) -> impl Fn(u64, f64) + '_ {
    const PERIOD: u64 = 1_536;
    let anchor = start + 4_608;
    let dry = [0.12, 0.06][lane] * 10_f64.powf(-6. / 20.);
    assert!((gain_over(pcm, anchor, 218.75, PERIOD as usize) - dry).abs() < 1e-4);
    move |frame, gain| {
        let expected = pcm[(anchor + (frame - anchor) % PERIOD) as usize] * gain;
        let actual = pcm[frame as usize];
        assert!(
            (actual - expected).abs() < 1e-6,
            "lane {lane} frame {frame}: {actual} vs {expected}"
        );
    }
}

fn check_crossing(check: &impl Fn(u64, f64), at: u64, old: f64, target: f64) {
    assert_eq!(at % BLOCK, 0);
    for frame in at - 2_400..at + 6_400 {
        let block = frame - frame % BLOCK;
        let position = if block < at { old } else { target } + (block as f64 - at as f64) / 24_000.;
        check(frame, amount(position));
    }
}
