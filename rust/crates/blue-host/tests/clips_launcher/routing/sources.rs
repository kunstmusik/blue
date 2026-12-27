//! Simultaneous Clips must enter distinct strips even when the two orders differ.
use super::*;

fn two_sources() -> ProjectDocument {
    let xml = study_xml();
    let start = xml.find("<instrumentAssignment").unwrap();
    let end = xml.find("</arrangement>").unwrap();
    let second = xml[start..end]
        .replace(r#"arrangementId="1""#, r#"arrangementId="7""#)
        .replace("Shared sine", "High voice");
    let xml = xml
        .replace("</arrangement>", &format!("{second}</arrangement>"))
        .replace("i1 0 3.9 440", "i7 0 15.9 440")
        .replace("<subjectiveDuration>4</subjectiveDuration>\n          <name>High", "<subjectiveDuration>16</subjectiveDuration>\n          <name>High")
        .replace(
            "<channel><name>1</name><outChannel>Master</outChannel><level>0</level>",
            r#"<channel association="7"><name>Reed</name><outChannel>Master</outChannel><level>-9</level>
            <effectsChain bin="pre"/><effectsChain bin="post"/></channel>
            <channel association="1"><name>Lead</name><outChannel>Master</outChannel><level>-3</level>"#,
        );
    save_sources(&xml)
}

fn track_and_orchestra() -> ProjectDocument {
    // Both cells ask for 7. Only the second Track owns an instrument, so
    // its 440 Hz note must use the generated voice and linked strip.
    let xml = study_xml()
        .replace(r#"arrangementId="1""#, r#"arrangementId="7""#)
        .replace("i1 0 ", "i7 0 ")
        .replace("3.9 440", "15.9 440")
        .replace("<subjectiveDuration>4</subjectiveDuration>\n          <name>High", "<subjectiveDuration>16</subjectiveDuration>\n          <name>High")
        .replace(r#"<track name="Second" uniqueId="second"/>"#,
            r#"<track name="Second" uniqueId="second">
            <instrument type="blue.orchestra.GenericInstrument" enabled="true">
              <name>Track voice</name>
              <instrumentText>aTone poscil p5, p4
blueMixerOut aTone, aTone * 0.5</instrumentText>
            </instrument></track>"#)
        .replace(r#"<channelList list="channels">"#,
            r#"<channelListGroups><channelList association="launcher" listName="Launcher">
            <channel association="second"><name/><outChannel>Master</outChannel><level>-9</level>
            <effectsChain bin="pre"/><effectsChain bin="post"/></channel>
            </channelList></channelListGroups><channelList list="channels">"#)
        .replace("<channel><name>1</name><outChannel>Master</outChannel><level>0</level>",
            r#"<channel association="7"><name>Lead</name><outChannel>Master</outChannel><level>-3</level>"#);
    save_sources(&xml)
}

fn save_sources(xml: &str) -> ProjectDocument {
    let xml = xml.replace(
        "blueMixerOut aTone, aTone * 0.5",
        "aAttack linseg 0.03, 0.02, 0\nblueMixerOut aTone, aTone * 0.5 + aAttack",
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "sources.blue", "sources").ok);
    apply_edit(&mut doc, MixerEdit::AddSubchannel {});
    let [high, low, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    apply_edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: room.id.clone(),
            level: -6.,
        },
    );
    for (channel, tap, index, amount) in [
        (high.id, MixerTap::Post, 0, 0.25),
        (low.id, MixerTap::Pre, 1, 0.625),
    ] {
        apply_edit(
            &mut doc,
            MixerEdit::AddSend {
                channel,
                tap,
                destination: room.id.clone(),
            },
        );
        let strip = &doc.mixer_snapshot().channels[index];
        let send = strip.pre.iter().chain(&strip.post).next().unwrap();
        apply_edit(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: send.id.clone(),
                amount,
            },
        );
    }
    let saved = doc.project().unwrap().checked_save_xml().unwrap();
    let mut reopened = ProjectDocument::default();
    assert!(reopened.load_xml(&saved, "sources.blue", "sources").ok);
    assert_eq!(
        reopened.project().unwrap().checked_save_xml().unwrap(),
        saved
    );
    reopened
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn two_held_clips_keep_their_strips_through_reverse_order_sends_and_mute() {
    let doc = two_sources();
    let [high, low, _, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    assert_eq!(
        (high.association.as_str(), low.association.as_str()),
        ("7", "1")
    );
    check_held_sources(doc, [1., 7.], 8);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn a_held_track_voice_follows_its_grouped_send_and_gate_beside_the_orchestra() {
    let doc = track_and_orchestra();
    let [track, orchestra, _, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    assert_eq!(track.association, "second");
    assert_eq!(track.track_group_start, Some(0));
    assert!(track.name.is_empty());
    assert_eq!(orchestra.association, "7");
    assert!(orchestra.track_group_start.is_none());
    check_held_sources(doc, [7., 8.], 9);
}

fn check_held_sources(mut doc: ProjectDocument, targets: [f64; 2], mixer: u32) {
    let [high, low, _, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let header = format!("\tinstr {mixer}\t;Blue Mixer Instrument");
    let (voices, _) = routing.csd_text.split_once(&header).unwrap();
    for target in targets {
        assert!(voices.contains(&format!("instr {target}")));
    }
    let dir = Capture::new();
    let mut session = EngineSession::prepare_clips_with_routing(
        dir.config("sources.pcm"),
        &score,
        &plan,
        &routing,
        1,
        None,
    )
    .unwrap();
    let voices = [("low", targets[0]), ("high", targets[1])].map(|(id, target)| {
        let clip = score.clips.iter().find(|clip| clip.clip_id == id).unwrap();
        assert_eq!(clip.events[0].pfields[0], target);
        ClipLaunch {
            track_key: clip.track_key,
            instance_id: clip.instance_id,
            entry: ClipEntry::FromStart,
        }
    });
    let ticket = session
        .reserve_clips(&voices, ClipGrid::Immediate, true)
        .unwrap();
    let initial = applied(&mut session, ticket);
    let start = frame(&initial);
    let db = |level: f64| 10_f64.powf(level / 20.);
    let gains = |pre, post| [db(-3.) + pre * db(-6.), db(-9.) * (1. + post * db(-6.))];
    let mut windows = vec![];
    let mut measure = |doc: &ProjectDocument, gates: bool, expected: [f64; 2]| {
        let at = if windows.is_empty() {
            start
        } else {
            let candidate = if gates {
                doc.live_mixer_routing_gates(&routing)
            } else {
                doc.live_mixer_routing_update(&routing)
            };
            adopt(&mut session, doc, candidate.unwrap(), windows.len() as u64)
        };
        let state = state_after(&mut session, at + 12_000);
        assert_eq!(state.run_token, initial.receipt.run_token);
        for voice in &voices {
            let track = state
                .tracks
                .iter()
                .find(|t| t.track_key == voice.track_key)
                .unwrap();
            assert_eq!(track.source, ClipSource::Clip(voice.instance_id));
            let (phase, period) = track.phase_frames.unwrap();
            let elapsed = (state.frame - start) as f64;
            assert!(elapsed < period && (phase - elapsed).abs() <= BLOCK as f64);
        }
        windows.push((at, expected));
    };
    measure(&doc, false, gains(0.625, 0.25));
    let edit = apply_edit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: high.post[0].id.clone(),
            amount: 0.75,
        },
    );
    measure(&doc, false, gains(0.625, 0.75));
    let mute = apply_edit(
        &mut doc,
        MixerEdit::SetChannelGates {
            target: high.id,
            muted: Some(true),
            solo: None,
        },
    );
    measure(&doc, true, [gains(0.625, 0.75)[0], 0.]);
    doc.replay(&mute.inverse).unwrap();
    measure(&doc, true, gains(0.625, 0.75));
    doc.replay(&edit.inverse).unwrap();
    measure(&doc, false, gains(0.625, 0.25));
    let edit = apply_edit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: low.pre[0].id.clone(),
            amount: 0.,
        },
    );
    measure(&doc, false, gains(0., 0.25));
    doc.replay(&edit.inverse).unwrap();
    measure(&doc, false, gains(0.625, 0.25));
    session.stop().unwrap();
    let file = dir.0.join("sources.pcm");
    let pcm = mono(&file);
    // Check the waveform on both sides of every published sample frame.
    // A dropout between the settled windows would evade both a magnitude
    // comparison and the stereo attack marker.
    for (index, &(at, expected)) in windows.iter().enumerate() {
        for (hz, level) in [220., 440.].into_iter().zip(expected) {
            let measured = gain(&pcm, at + 4800, hz) / (0.12 * db(-6.));
            assert!(
                (measured - level).abs() < 1e-4,
                "{hz} Hz at {at}: measured {measured}, expected {level}"
            );
        }
        let first = at as usize;
        let end = windows.get(index + 1).map_or(at + 12_000, |next| next.0) as usize;
        assert!(end >= first + 12_000);
        for (i, &sample) in pcm[first..end].iter().enumerate() {
            let elapsed = (first + i - start as usize) as f64 / f64::from(RATE);
            let phase = std::f64::consts::TAU * 220. * elapsed;
            // The Csound gate moves one k-block at a time over 5 ms.
            // The unrelated strip must stay at its previous level throughout.
            let mut high = expected[1];
            if index != 0 {
                let before = windows[index - 1].1[1];
                if before == 0. || high == 0. {
                    let frames = (i as u64 / BLOCK + 1) * BLOCK;
                    let mix = (frames as f64 / (0.005 * f64::from(RATE))).min(1.);
                    high = before + mix * (high - before);
                }
            }
            let level = 0.12 * db(-6.) * (expected[0] * phase.sin() + high * (2. * phase).sin());
            assert!(
                (sample - level).abs() < 1e-4,
                "phase at {} ({at}..{end}): measured {sample}, expected {level}",
                first + i
            );
        }
    }
    // A second attack on either voice leaves a positive residual on the
    // right even when a restarted sine is perfectly phase aligned.
    let data = fs::read(file).unwrap();
    let attacks: Vec<_> = data[16..]
        .chunks_exact(16)
        .zip(&pcm)
        .map(|(frame, left)| {
            (f64::from_le_bytes(frame[8..].try_into().unwrap()) - 0.5 * left).abs()
        })
        .collect();
    let settled = start as usize + 4800;
    let area =
        0.03 * 0.020 * f64::from(RATE) * 0.5 * db(-6.) * gains(0.625, 0.25).iter().sum::<f64>();
    let attack = attacks[..settled].iter().sum::<f64>();
    assert!(
        (attack / area - 1.).abs() < 0.05,
        "attack area {attack}, expected {area}"
    );
    assert!(attacks[settled..].iter().all(|&x| x < 1e-6));
}
