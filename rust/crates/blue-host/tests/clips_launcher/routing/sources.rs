//! Simultaneous Clips must enter distinct strips even when the orders differ.
use super::*;

mod handoff;

fn two_sources_xml() -> String {
    let xml = study_xml();
    let start = xml.find("<instrumentAssignment").unwrap();
    let end = xml.find("</arrangement>").unwrap();
    let second = xml[start..end]
        .replace(r#"arrangementId="1""#, r#"arrangementId="7""#)
        .replace("Shared sine", "High voice");
    xml
        .replace("</arrangement>", &format!("{second}</arrangement>"))
        .replace("i1 0 3.9 440", "i7 0 15.9 440")
        .replace("<subjectiveDuration>4</subjectiveDuration>\n          <name>High", "<subjectiveDuration>16</subjectiveDuration>\n          <name>High")
        .replace(
            "<channel><name>1</name><outChannel>Master</outChannel><level>0</level>",
            r#"<channel association="7"><name>Reed</name><outChannel>Master</outChannel><level>-9</level>
            <effectsChain bin="pre"/><effectsChain bin="post"/></channel>
            <channel association="1"><name>Lead</name><outChannel>Master</outChannel><level>-3</level>"#,
        )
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

fn load_sources(xml: &str) -> ProjectDocument {
    let xml = xml.replace(
        "blueMixerOut aTone, aTone * 0.5",
        "aAttack linseg 0.03, 0.02, 0\nblueMixerOut aTone, aTone * 0.5 + aAttack",
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "sources.blue", "sources").ok);
    doc
}

fn save_sources(xml: &str) -> ProjectDocument {
    let mut doc = load_sources(xml);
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
    reopen_sources(doc)
}

fn reopen_sources(doc: ProjectDocument) -> ProjectDocument {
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
    let doc = save_sources(&two_sources_xml());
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

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn a_renamed_track_group_keeps_its_held_voice_and_send_after_reopening() {
    let mut doc = track_and_orchestra();
    let rename = apply_edit(
        &mut doc,
        MixerEdit::RenameGroup {
            association: "launcher".into(),
            name: "Lead".into(),
        },
    );
    let redo = doc.replay(&rename.inverse).unwrap();
    doc.replay(&redo.inverse).unwrap();
    let doc = reopen_sources(doc);
    let [track, orchestra, _, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    assert_eq!(track.group, "Lead");
    assert_eq!(track.group, orchestra.name);
    assert_eq!(track.group_association.as_deref(), Some("launcher"));
    assert_eq!(track.association, "second");
    assert_eq!(orchestra.association, "7");
    check_held_sources(doc, [7., 8.], 9);
}

fn three_sources() -> ProjectDocument {
    let xml = two_sources_xml();
    let start = xml.find("<instrumentAssignment").unwrap();
    let end = xml.find("</instrumentAssignment>").unwrap() + "</instrumentAssignment>".len();
    let third = xml[start..end]
        .replace(r#"arrangementId="1""#, r#"arrangementId="23""#)
        .replace("Shared sine", "Top voice");
    // Move the one-shot to a third Track so all three notes can be held together.
    let xml = xml
        .replace("</arrangement>", &format!("{third}</arrangement>"))
        .replace("</tracks>", r#"<track name="Third" uniqueId="third"/></tracks>"#)
        .replace(r#"trackId="second" mode="oneShot""#, r#"trackId="third" mode="oneShot""#)
        .replace("i1 0 .75 660", "i23 0 15.9 660")
        .replace("<subjectiveDuration>4", "<subjectiveDuration>16")
        .replace("<subjectiveDuration>1</", "<subjectiveDuration>16</")
        .replace(
            r#"<channel association="7">"#,
            r#"<channel association="23"><name>Top</name><outChannel>Master</outChannel><level>-12</level>
              <effectsChain bin="pre"/><effectsChain bin="post"/></channel>
            <channel association="7">"#,
        );
    reopen_sources(load_sources(&xml))
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn three_sparse_orchestra_sources_keep_independent_reversed_strips_after_reload() {
    let mut doc = three_sources();
    let [top, high, low, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let strips = [top, high, low];
    assert_eq!(
        strips.each_ref().map(|s| s.association.as_str()),
        ["23", "7", "1"]
    );
    let voices = [("low", 1.), ("high", 7.), ("short", 23.)];
    check_reversed_gates(
        &mut doc,
        voices,
        "24",
        strips.map(|s| s.id),
        [-3., -9., -12.].map(db),
    );
}

fn two_tracks_xml() -> String {
    let mut xml = study_xml();
    let start = xml.find("<instrument type=").unwrap();
    let end = xml.find("</instrument>").unwrap() + "</instrument>".len();
    let voice = xml[start..end].to_owned();
    xml.replace_range(
        xml.find("<instrumentAssignment").unwrap()..xml.find("</arrangement>").unwrap(),
        "",
    );
    let start = xml.find("<channelList ").unwrap();
    let end = xml.find("</channelList>").unwrap() + "</channelList>".len();
    xml.replace_range(
        start..end,
        r#"<channelListGroups><channelList association="launcher" listName="Launcher">
            <channel association="second"><name/><outChannel>Master</outChannel><level>-9</level></channel>
            <channel association="first"><name/><outChannel>Master</outChannel><level>-3</level></channel>
            </channelList></channelListGroups><channelList list="channels"/>"#);
    xml.replace(
        r#"<track name="First" uniqueId="first"/>"#,
        &format!(r#"<track name="First" uniqueId="first">{voice}</track>"#),
    )
    .replace(
        r#"<track name="Second" uniqueId="second"/>"#,
        &format!(r#"<track name="Second" uniqueId="second">{voice}</track>"#),
    )
    .replace("i1 0 ", "i7 0 ")
    .replace("3.9 440", "15.9 440")
    .replace("<subjectiveDuration>4", "<subjectiveDuration>16")
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound"]
fn two_held_track_voices_keep_independent_reversed_strips_after_reload() {
    // Both notes request 7. With no Orchestra the Track writers are 1 and 2.
    // Blank strip names leave only the saved associations to identify them.
    let xml = two_tracks_xml();
    let mut doc = reopen_sources(load_sources(&xml));
    let [high, low, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    assert_eq!(
        [high.association.as_str(), low.association.as_str()],
        ["second", "first"]
    );
    for strip in [&high, &low] {
        assert_eq!(strip.group_association.as_deref(), Some("launcher"));
        assert!(strip.name.is_empty());
    }
    let voices = [("low", 1.), ("high", 2.)];
    check_reversed_gates(
        &mut doc,
        voices,
        "BlueMixer",
        [high.id, low.id],
        [-3., -9.].map(db),
    );
}

// Levels and launch targets follow Track order. The source strips precede
// Master in the opposite order, so exercise each gate from the bottom up.
fn check_reversed_gates<const N: usize>(
    doc: &mut ProjectDocument,
    voices: [(&str, f64); N],
    mixer: &str,
    strips: [String; N],
    levels: [f64; N],
) {
    check_voices(doc, voices, mixer, |doc, measure| {
        measure(doc, false, levels);
        for (index, target) in strips.into_iter().rev().enumerate() {
            let mute = apply_edit(
                doc,
                MixerEdit::SetChannelGates {
                    target,
                    muted: Some(true),
                    solo: None,
                },
            );
            let mut muted = levels;
            muted[index] = 0.;
            measure(doc, true, muted);
            doc.replay(&mute.inverse).unwrap();
            measure(doc, true, levels);
        }
    });
}

fn db(level: f64) -> f64 {
    10_f64.powf(level / 20.)
}

fn check_held_sources(mut doc: ProjectDocument, targets: [f64; 2], mixer: u32) {
    let [high, low, _, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let gains = |pre, post| [db(-3.) + pre * db(-6.), db(-9.) * (1. + post * db(-6.))];
    let voices = [("low", targets[0]), ("high", targets[1])];
    check_voices(&mut doc, voices, mixer, |doc, measure| {
        measure(doc, false, gains(0.625, 0.25));
        let edit = apply_edit(
            doc,
            MixerEdit::SetSendAmount {
                target: high.post[0].id.clone(),
                amount: 0.75,
            },
        );
        measure(doc, false, gains(0.625, 0.75));
        let mute = apply_edit(
            doc,
            MixerEdit::SetChannelGates {
                target: high.id,
                muted: Some(true),
                solo: None,
            },
        );
        measure(doc, true, [gains(0.625, 0.75)[0], 0.]);
        doc.replay(&mute.inverse).unwrap();
        measure(doc, true, gains(0.625, 0.75));
        doc.replay(&edit.inverse).unwrap();
        measure(doc, false, gains(0.625, 0.25));
        let edit = apply_edit(
            doc,
            MixerEdit::SetSendAmount {
                target: low.pre[0].id.clone(),
                amount: 0.,
            },
        );
        measure(doc, false, gains(0., 0.25));
        doc.replay(&edit.inverse).unwrap();
        measure(doc, false, gains(0.625, 0.25));
    });
}

// Each successive Clip plays the next 220 Hz harmonic. The right lane adds
// one transient per onset so phase-aligned restarts are visible as well.
fn check_voices<const N: usize>(
    doc: &mut ProjectDocument,
    targets: [(&str, f64); N],
    mixer: impl std::fmt::Display,
    exercise: impl FnOnce(&mut ProjectDocument, &mut dyn FnMut(&ProjectDocument, bool, [f64; N])),
) {
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let routing = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    let header = format!("\tinstr {mixer}\t;Blue Mixer Instrument");
    let (writers, _) = routing.csd_text.split_once(&header).unwrap();
    for (_, target) in targets {
        let number = target.to_string();
        assert!(writers.lines().any(|line| {
            line.split_whitespace()
                .take(2)
                .eq(["instr", number.as_str()])
        }));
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
    let voices = targets.map(|(id, target)| {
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
    let mut windows = vec![];
    let mut measure = |doc: &ProjectDocument, gates: bool, expected: [f64; N]| {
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
    exercise(doc, &mut measure);
    session.stop().unwrap();
    let file = dir.0.join("sources.pcm");
    let pcm = mono(&file);
    // Check the waveform on both sides of every published sample frame.
    // A dropout between the settled windows would evade both a magnitude
    // comparison and the stereo attack marker.
    for (index, &(at, expected)) in windows.iter().enumerate() {
        for (voice, level) in expected.into_iter().enumerate() {
            let hz = 220. * (voice + 1) as f64;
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
            let frames = (i as u64 / BLOCK + 1) * BLOCK;
            let mix = (frames as f64 / (0.005 * f64::from(RATE))).min(1.);
            let mut sum = 0.;
            for (voice, mut amplitude) in expected.into_iter().enumerate() {
                if index != 0 {
                    let before = windows[index - 1].1[voice];
                    if before == 0. || amplitude == 0. {
                        amplitude = before + mix * (amplitude - before);
                    }
                }
                sum += amplitude * ((voice + 1) as f64 * phase).sin();
            }
            let level = 0.12 * db(-6.) * sum;
            assert!(
                (sample - level).abs() < 1e-4,
                "phase at {} ({at}..{end}): measured {sample}, expected {level}",
                first + i
            );
        }
    }
    // A second attack on any voice leaves a positive residual on the
    // right even when a restarted sine is perfectly phase aligned.
    let data = fs::read(file).unwrap();
    assert_eq!(data.len(), 16 + 16 * pcm.len());
    let attacks: Vec<_> = data[16..]
        .chunks_exact(16)
        .zip(&pcm)
        .map(|(frame, left)| {
            (f64::from_le_bytes(frame[8..].try_into().unwrap()) - 0.5 * left).abs()
        })
        .collect();
    let settled = start as usize + 4800;
    let area = 0.03 * 0.020 * f64::from(RATE) * 0.5 * db(-6.) * windows[0].1.iter().sum::<f64>();
    let attack = attacks[..settled].iter().sum::<f64>();
    assert!(
        (attack / area - 1.).abs() < 0.05,
        "attack area {attack}, expected {area}"
    );
    assert!(attacks[settled..].iter().all(|&x| x < 1e-6));
}
