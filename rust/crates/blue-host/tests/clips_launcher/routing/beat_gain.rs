//! The first pasted Master Post writer must read the launcher's project beat.
use super::*;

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

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn pasted_master_gain_follows_shared_beats_and_undo_keeps_the_held_clip_in_phase() {
    let mut doc = shared_clock_study();
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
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
        None,
    )
    .unwrap();
    let owner = session.launch_name().to_owned();
    let low = score.clips.iter().find(|c| c.clip_id == "low").unwrap();
    let launch = |session: &mut EngineSession| {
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
        verify(&pcm, lane, start, install, removed, restored);
        let dry = [0.12, 0.06][lane] * 10_f64.powf(-6. / 20.);
        // Resume can start at a different oscillator phase. Recover dry
        // amplitude over eleven periods using the expected block-held gain.
        let check_running = |first: u64, beat: f64| {
            let normalized: Vec<_> = (4_800..7_200u64)
                .map(|offset| {
                    let elapsed = offset - offset % BLOCK;
                    pcm[(first + offset) as usize] / amount(beat + elapsed as f64 / 24_000.)
                })
                .collect();
            let actual = gain(&normalized, 0, 220.) / dry;
            assert!(
                (actual - 1.).abs() < 0.0005,
                "lane {lane} after {first}: recovered dry ratio {actual}"
            );
        };
        for first in [paused.frame, resumed.frame, stopped] {
            assert!(
                pcm[first as usize + 4_800..first as usize + 7_200]
                    .iter()
                    .all(|sample| sample.abs() < 1e-6)
            );
        }
        check_running(attack.frame, attack.beat);
        check_running(again, 0.);
    }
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
