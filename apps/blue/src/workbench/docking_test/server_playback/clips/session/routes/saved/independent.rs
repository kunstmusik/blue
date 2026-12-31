//! Two simultaneous Score writers on a shared launcher. The Mixer lists
//! the second writer first, so matching by position swaps both level and gate.
mod handoff;
use super::*;
use crate::engine::MeterObservation;

fn voices(track: bool) -> String {
    let notes = if track {
        "i7 0 60 1500 0.12\n"
    } else {
        "i1 0 60 1500 0.12\ni7 0 60 2250 0.08\n"
    };
    let xml = dry_score_with_clips(notes);
    let (head, rest) = xml.split_once("<arrangement>").unwrap();
    let (first, _) = rest.split_once("</arrangement>").unwrap();
    let (_, tail) = rest.split_once("</mixer>").unwrap();
    let seven = first.replace(r#"arrangementId="1""#, r#"arrangementId="7""#);
    let reed = r#"<outChannel>Master</outChannel><level>-9</level>
          <parameter name="Volume" uniqueId="reed-gain" min="-96" max="12" value="-9" bdresolution="-1"/>"#;
    let (orchestra, strips, lead, score) = if track {
        // Neither the Track note nor its strip names the generated instrument.
        // Only the unowned First Track uses Orchestra assignment 7 directly.
        let score = tail.replace("i1 0 60 220", "i7 0 60 220").replace(
            r#"<track name="Second" uniqueId="second"/>"#,
            r#"<track name="Second" uniqueId="second">
              <instrument type="blue.orchestra.GenericInstrument" enabled="true">
                <name>Reed</name><instrumentText>aTone poscil p5, p4
blueMixerOut aTone, aTone</instrumentText>
              </instrument>
              <soundObject type="blue.soundObject.GenericScore">
                <startTime>0</startTime><subjectiveDuration>64</subjectiveDuration><timeBehavior>2</timeBehavior>
                <score>i1 0 60 2250 0.08</score>
              </soundObject>
            </track>"#,
        );
        let strips = format!(
            r#"<channelListGroups>
          <channelList association="launcher" listName="Launcher">
            <channel association="second"><name/>{reed}</channel>
          </channelList>
        </channelListGroups><channelList list="channels">"#
        );
        (seven, strips, "7", score)
    } else {
        let strips = format!(
            r#"<channelList list="channels">
          <channel association="7"><name>Reed</name>{reed}</channel>"#
        );
        (format!("{first}{seven}"), strips, "1", tail.to_owned())
    };
    format!(r#"{head}<arrangement>{orchestra}</arrangement>
    <mixer panningEnabled="false"><enabled>true</enabled><enableMeters>true</enableMeters>
      {strips}
        <channel association="{lead}"><name>Lead</name><outChannel>Master</outChannel><level>-3</level>
          <parameter name="Volume" uniqueId="lead-gain" min="-96" max="12" value="-3" bdresolution="-1"/>
        </channel>
      </channelList>
      <channel><name>Master</name><outChannel>Master</outChannel><level>-6</level></channel>
    </mixer>{score}"#)
        .replace(
            "blueMixerOut aTone, aTone",
            "aAttack linseg 0.03, 0.02, 0\nblueMixerOut aTone, aTone * 0.5 + aAttack",
        )
}

fn gain(db: f64) -> f64 {
    10_f64.powf(db / 20.)
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing and paced null PCM"]
fn score_first_keeps_two_reversed_sources_on_their_own_faders_and_gates(cx: &mut TestAppContext) {
    exercise_sources(cx, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing and paced null PCM"]
fn score_first_keeps_a_blank_grouped_track_strip_independent_of_the_orchestra(
    cx: &mut TestAppContext,
) {
    exercise_sources(cx, true);
}

fn exercise_sources(cx: &mut TestAppContext, track: bool) {
    let mut xml = voices(track);
    if track {
        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(&xml, "grouped.blue", "before-save");
        assert!(report.ok, "{report:?}");
        xml = doc.project().unwrap().checked_save_xml().unwrap();
    }
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("independent.pcm");
    let player = capture(&shell, cx, &pcm);
    let (project, document, revision, reed, lead, master) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("editable project")
        };
        let doc = project.read(cx).history().unwrap().document();
        let [reed, lead, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        if track {
            assert!(reed.name.is_empty());
            assert_eq!(reed.group_association.as_deref(), Some("launcher"));
            assert_eq!(reed.association, "second");
            assert_eq!(lead.association, "7");
        } else {
            assert_eq!(reed.association, "7");
            assert_eq!(lead.association, "1");
        }
        assert_eq!(
            doc.mixer_control_parameter_id(&reed.id, None),
            Some("reed-gain")
        );
        assert_eq!(
            doc.mixer_control_parameter_id(&lead.id, None),
            Some("lead-gain")
        );
        (
            project.clone(),
            doc.document_id().to_owned(),
            doc.revision(),
            reed.id,
            lead.id,
            master.id,
        )
    });
    click_transport(cx, "blue-play");
    settle(&player, cx, 0);
    let pass = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let p = player.read(cx);
            let status = p.clips_status().expect("shared Score");
            let state = status.state.as_ref().unwrap();
            assert!(state.score_participating && !status.powered && !p.transport_pending());
            assert_eq!(state.transport, ScheduledTransport::Playing);
            (status.run, state.run_token, state.beat)
        })
    };
    let (run, token, mut beat) = pass(cx);
    // The launcher rotates its meter pass when the native Score stint
    // begins. Pin the actual owner after startup, not a fixed ordinal.
    let mut meter_pass = None;
    let mut cursor = 0;
    let mut sequence = 0;
    let mut previous = None;
    let mut measure = |cx: &mut VisualTestContext,
                       label: &str,
                       reed_level: f64,
                       lead_level: f64| {
        // Let queued controls and ramps settle before sampling the two
        // independent clocks (the captured PCM and the meter subscription).
        let size = || fs::metadata(&pcm).map_or(0, |m| m.len());
        let target = size() + (4 * WINDOW * 16) as u64;
        let deadline = Instant::now() + Duration::from_secs(5);
        while size() < target {
            drive(cx);
            cx.update(|_, cx| {
                let p = player.read(cx);
                assert!(
                    p.active() && !p.failed && Instant::now() < deadline,
                    "{label}: {}",
                    p.messages()
                );
            });
        }
        let a = 0.08 * reed_level;
        let b = 0.12 * lead_level;
        let output = gain(-6.);
        let expected = [a, b, output * a.hypot(b)].map(|v| v / 2_f64.sqrt());
        // PCM delivery can lead the advisory meter topic. A retained
        // reading or an intermediate ramp is not the new steady state.
        let mut baseline = None;
        loop {
            let (now, current, next) = pass(cx);
            assert_eq!((now, current), (run, token), "{label}");
            let observation = cx.update(|_, cx| {
                let p = player.read(cx);
                assert!(p.active() && !p.failed, "{label}: {}", p.messages());
                p.consume_meters()
            });
            let (owner, layout) = match &observation {
                MeterObservation::Data(frame) => (frame.pass, &frame.layout),
                MeterObservation::Unavailable { pass, layout } => (*pass, layout),
                _ => panic!("{label}: lost shared meters: {observation:?}"),
            };
            assert_eq!(owner.run, run, "{label}");
            assert_eq!(owner, *meter_pass.get_or_insert(owner), "{label}");
            cx.update(|_, cx| {
                let doc = project.read(cx).history().unwrap().document();
                assert!(
                    player
                        .read(cx)
                        .meter_matches(layout, doc.document_id(), doc.revision()),
                    "{label}"
                );
            });
            assert_eq!(layout.document(), document, "{label}");
            assert_eq!(layout.revision(), revision, "{label}");
            assert_eq!(layout.nchnls(), 2);
            assert_eq!(layout.strips().len(), 3);
            for (strip, id) in layout.strips().iter().zip([&reed, &lead, &master]) {
                assert_eq!(&strip.strip_id, id, "{label}");
            }
            if let MeterObservation::Data(frame) = &observation {
                assert_eq!(frame.lanes.len(), 6);
                assert!(
                    frame.sequence >= sequence,
                    "{label}: meter sequence regressed"
                );
                sequence = frame.sequence;
                if sequence > *baseline.get_or_insert(sequence) {
                    let matches =
                        frame
                            .lanes
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .zip(expected)
                            .all(|(pair, rms)| {
                                (f64::from(pair[0].rms) - rms).abs() < 0.004
                                    && (f64::from(pair[1].rms) - rms * 0.5).abs() < 0.004
                            });
                    if matches {
                        assert!(next > beat, "{label}: beat {beat} to {next}");
                        beat = next;
                        break;
                    }
                }
            }
            assert!(
                Instant::now() < deadline,
                "{label}: waiting for fresh stereo meters, left RMS {expected:?}, last {observation:?}"
            );
            drive(cx);
        }
        let bytes = fs::read(&pcm).unwrap();
        assert_eq!(&bytes[..8], b"BLUEMAST");
        assert_eq!(
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            RATE as u32
        );
        assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
        let frames = bytes[16..].as_chunks::<16>().0;
        // Revisit any partial block on the next read. The attack probe has
        // its own cursor because it may observe a later file length.
        let blocks = frames.as_chunks::<64>().0;
        let levels = [a * output, b * output];
        if let Some((first, prior)) = previous {
            check_transition(blocks, first, prior, levels, label);
        }
        previous = Some((blocks.len(), levels));
        let lanes = [0, 8].map(|offset| {
            frames[frames.len() - WINDOW..]
                .iter()
                .map(|frame| f64::from_le_bytes(frame[offset..offset + 8].try_into().unwrap()))
                .collect()
        });
        check_levels(&lanes, [a * output, 0., b * output, 0., 0., 0.], label);
        // Both oscillators complete whole cycles in a control block.
        // Check phase and each lane against the absolute sample clock.
        for (offset, (&left, &right)) in lanes[0].iter().zip(&lanes[1]).enumerate() {
            let sample = frames.len() - WINDOW + offset;
            let phase = std::f64::consts::TAU * sample as f64 / RATE as f64;
            let expected = output * (a * (2250. * phase).sin() + b * (1500. * phase).sin());
            assert!(
                (left - expected).abs() < 0.0001 && (right - expected * 0.5).abs() < 0.0001,
                "{label}: sample {sample}, expected {expected} and half, got {left} and {right}"
            );
        }
        // Both attacks coincide. Their integrated marker is the sum of
        // the gains, independent of note amplitude. Reject any later attack.
        let attacks = if cursor == 0 { 2 } else { 0 };
        check_attacks(
            &pcm,
            &mut cursor,
            attacks,
            output * (reed_level + lead_level) / 2.,
        );
    };
    let saved = gain(-9.);
    let lead_gain = gain(-3.);
    measure(cx, "saved", saved, lead_gain);
    let target = |db| vec![(reed.clone(), "reed-gain".to_owned(), db)];
    let lease = cx.update(|_, cx| {
        player
            .read(cx)
            .preview(&document, revision, target(-9.))
            .unwrap()
    });
    assert!(lease.update(target(0.)));
    measure(cx, "preview Reed", 1., lead_gain);
    drop(lease);
    measure(cx, "cancel Reed", saved, lead_gain);

    apply(&shell, cx, |doc| {
        assert_eq!(doc.revision(), revision);
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelLevel {
            target: lead.clone(),
            level: -15.,
        }))
        .into()
    });
    measure(cx, "edit Lead", saved, gain(-15.));
    cx.update(|_, cx| {
        assert!(
            player
                .read(cx)
                .preview(&document, revision, target(-9.))
                .is_none()
        )
    });
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelGates {
            target: reed.clone(),
            muted: Some(true),
            solo: None,
        }))
        .into()
    });
    measure(cx, "mute Reed", 0., gain(-15.));
    apply(&shell, cx, |_| Command::Undo);
    measure(cx, "undo mute", saved, gain(-15.));
    apply(&shell, cx, |_| Command::Undo);
    measure(cx, "undo Lead", saved, lead_gain);
    cx.update(|_, cx| {
        let history = project.read(cx).history().unwrap();
        assert!(!history.dirty());
        assert_eq!(history.document().revision(), revision + 4);
    });
    click_transport(cx, "blue-stop");
    let deadline = Instant::now() + Duration::from_secs(8);
    while !cx.update(|_, cx| {
        let p = player.read(cx);
        assert!(!p.active(), "{}", p.messages());
        p.generation.try_lock().is_ok()
    }) {
        assert!(Instant::now() < deadline, "shared Score failed to retire");
        drive(cx);
    }
}

// Faders and gates use control-rate gain. Project each complete block onto
// two orthogonal, phase-aligned sinusoids to recover the signed amplitudes.
// Allow a step or a monotone ramp between endpoints. The unaffected voice has
// identical endpoints and must stay present throughout the transition.
fn check_transition(
    blocks: &[[[u8; 16]; 64]],
    first: usize,
    prior: [f64; 2],
    target: [f64; 2],
    label: &str,
) {
    let tones: [[f64; 2]; 64] = std::array::from_fn(|i| {
        let phase = std::f64::consts::TAU * i as f64 / 64.;
        [(3. * phase).sin(), (2. * phase).sin()]
    });
    let mut frontier = prior;
    for (index, block) in blocks.iter().enumerate().skip(first) {
        let mut levels = [0.; 2];
        for (frame, tone) in block.iter().zip(&tones) {
            let left = f64::from_le_bytes(frame[..8].try_into().unwrap());
            for (level, basis) in levels.iter_mut().zip(tone) {
                *level += left * basis / 32.;
            }
        }
        for (voice, current) in frontier.iter_mut().enumerate() {
            let low = (*current).min(target[voice]);
            let high = (*current).max(target[voice]);
            assert!(
                (low - 0.0001..=high + 0.0001).contains(&levels[voice]),
                "{label}: block {index}, [Reed, Lead] {levels:?}, expected {prior:?} to {target:?}"
            );
            *current = levels[voice].clamp(low, high);
        }
        for (frame, tone) in block.iter().zip(&tones) {
            let left = f64::from_le_bytes(frame[..8].try_into().unwrap());
            let right = f64::from_le_bytes(frame[8..].try_into().unwrap());
            let expected = levels[0] * tone[0] + levels[1] * tone[1];
            assert!(
                (left - expected).abs() < 0.0001 && (right - expected * 0.5).abs() < 0.0001,
                "{label}: block {index}, broken stereo waveform at levels {levels:?}"
            );
        }
    }
}
