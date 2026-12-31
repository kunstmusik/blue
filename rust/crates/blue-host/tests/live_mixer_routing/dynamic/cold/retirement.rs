//! Ordinary Score counterpart to Electron's two 0.5 Post Sends into FX1.
//! The second run adds a surviving asymmetric delay upstream of one Send.
use super::*;

type Stereo = [f64; 2];

fn open(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "ordered.blue", "ordered");
    assert!(report.ok, "{report:?}");
    doc
}

fn insert(doc: &mut ProjectDocument, channel: &str, name: &str, code: &str) {
    edit(
        doc,
        MixerEdit::AddEffect {
            channel: channel.into(),
            tap: MixerTap::Pre,
            edits: vec![EffectEdit::Definition {
                name: name.into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: code.into(),
                comments: String::new(),
            }],
        },
    );
}

fn study(survivor: bool) -> ProjectDocument {
    let mut xml = FIXTURE
        .replace("<diskKsmps>1", "<diskKsmps>64")
        .replace("poscil 0.16, 440", "oscili 0.05, p4")
        .replace("i1 0 6", "i1 0 6 220\ni2 0 6 330")
        .replace("<outChannel>Room", "<outChannel>Master")
        .replace("Room", "FX1")
        .replace("<level>-6", "<level>0")
        .replace("<level>0.25", "<level>0.5");
    let start = xml.find("<instrumentAssignment ").unwrap();
    let end = xml.find("</arrangement>").unwrap();
    xml.insert_str(end, &xml[start..end].replace("Id=\"1\"", "Id=\"2\""));
    let start = xml.find("<channel><name>1").unwrap();
    let end = xml.find("</channelList>").unwrap();
    xml.insert_str(end, &xml[start..end].replace("<name>1", "<name>2"));
    let mut doc = open(&xml);
    let [one, two, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: one.id,
            level: -6.,
        },
    );
    if survivor {
        insert(
            &mut doc,
            &two.id,
            "Survivor",
            "aout1 delay ain1 * 1, .03\naout2 delay ain2 * 1, .04",
        );
    }
    insert(
        &mut doc,
        &room.id,
        "FX1 gain",
        "aout1 = ain1 * 0.25\naout2 = ain2 * 0.25",
    );
    open(&doc.project().unwrap().checked_save_xml().unwrap())
}

fn stereo(pcm: &[u8]) -> Vec<Stereo> {
    assert!(pcm.len().is_multiple_of(16));
    pcm.chunks_exact(16)
        .map(|pair| [0, 8].map(|i| f64::from_le_bytes(pair[i..i + 8].try_into().unwrap())))
        .collect()
}

fn stock(doc: &ProjectDocument) -> Vec<Stereo> {
    let (dir, config) = two_tap_config();
    let csd = dir.0.join("reference.csd");
    let raw = dir.0.join("reference.raw");
    fs::write(&csd, doc.to_disk_csd().unwrap()).unwrap();
    let result = std::process::Command::new(config.executable)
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
    stereo(&fs::read(raw).unwrap())
}

fn captured(path: PathBuf) -> Vec<Stereo> {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        RATE as u32
    );
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    stereo(&bytes[16..])
}

// The stock trace is the timing oracle. Independently establish that
// both voices actually sound, including the one behind the surviving delay.
fn verify_voices(dry: &[Stereo]) {
    let window = &dry[RATE / 10..RATE / 5];
    for (lane, scale) in [1., 0.5].into_iter().enumerate() {
        for (hz, level) in [(220., 10_f64.powf(-6. / 20.)), (330., 1.)] {
            let (mut re, mut im) = (0., 0.);
            for (n, pair) in window.iter().enumerate() {
                let phase = std::f64::consts::TAU * hz * n as f64 / RATE as f64;
                re += pair[lane] * phase.cos();
                im += pair[lane] * phase.sin();
            }
            let measured = re.hypot(im) * 2. / window.len() as f64;
            let expected = scale * level * 0.05;
            assert!(
                (measured - expected).abs() < 1e-5,
                "lane {lane}, {hz} Hz: {measured} vs {expected}"
            );
        }
    }
}

// At 44.1 kHz the literal .005 gives 220.5 samples. Require exactly one
// neighboring integer to reproduce stock Csound on both lanes.
fn calibrate(dry: &[Stereo], delayed: &[Stereo]) -> usize {
    let matches = [RATE / 200, RATE.div_ceil(200)]
        .into_iter()
        .filter(|&lag| {
            (RATE / 10..RATE).all(|n| {
                (0..2).all(|lane| {
                    (dry[n][lane] + 0.125 * dry[n - lag][lane] - delayed[n][lane]).abs() < 1e-7
                })
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(matches.len(), 1, "stock delay candidates {matches:?}");
    matches[0]
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Insert,
    Bypass,
    Remove,
    Restore,
    Enable,
}

fn verify(pcm: &[Stereo], dry: &[Stereo], lag: usize, changes: &[(usize, Action)]) {
    let ramp = |age: usize| (age as f64 / (RATE / 100 - 1) as f64).min(1.);
    for lane in 0..2 {
        let mut delayed = vec![0.; lag];
        let mut changes = changes.iter().copied().peekable();
        let mut change = None;
        let mut correction = 0.;
        let mut previous = 0.;
        for (n, pair) in pcm.iter().enumerate() {
            if let Some(next) = changes.next_if(|&(frame, _)| frame == n) {
                change = Some(next);
                if next.1 == Action::Restore {
                    delayed.fill(0.);
                }
            }
            let (start, action) = change.unzip();
            let age = n - start.unwrap_or_default();
            let dry = dry[n][lane];
            // Both dry signals are sent Post at half level. The gain
            // fades BEFORE the delay, so a gain edit cannot change its
            // already queued samples. Only insertion and Undo fade it in.
            let send = 0.5 * dry;
            let wet = match action {
                None => send * 0.25,
                Some(Action::Remove) => send,
                Some(action) => {
                    let gain = match action {
                        Action::Insert => 0.25,
                        Action::Bypass => 0.25 + 0.75 * ramp(age),
                        Action::Enable => 1. - 0.75 * ramp(age),
                        Action::Restore => 1.,
                        Action::Remove => unreachable!(),
                    };
                    let input = send * gain;
                    let echo = std::mem::replace(&mut delayed[n % lag], input);
                    if matches!(action, Action::Insert | Action::Restore) {
                        input + ramp(age) * (echo - input)
                    } else {
                        echo
                    }
                }
            };
            let mut expected = dry + wet;
            // One Master correction at each change of Send destination.
            if matches!(action, Some(Action::Remove | Action::Restore)) {
                if age == 0 {
                    correction = previous - expected;
                }
                expected += correction * (1. - ramp(age));
            }
            assert!(
                (pair[lane] - expected).abs() < 1e-6,
                "{change:?} frame {n}, lane {lane}: {} vs {expected}",
                pair[lane]
            );
            previous = expected;
        }
        assert!(changes.next().is_none());
        assert!(pcm.len() >= change.unwrap().0 + RATE / 20);
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn ordered_subchannel_retirement_restores_a_fresh_delay_before_enabling_its_gain() {
    for survivor in [false, true] {
        let mut doc = study(survivor);
        // Before insertion the stock output is dry plus two quarter-gain
        // Post contributions. This also records the survivor from frame 0.
        let dry = stock(&doc)
            .into_iter()
            .map(|pair| pair.map(|x| x / 1.125))
            .collect::<Vec<_>>();
        verify_voices(&dry);
        let [_, _, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
        let gain = room.pre[0].id.clone();
        let mut audio = Capture::start_with(&doc, 1.125, false, true);
        let mut changes = Vec::new();
        let mut apply = |doc: &ProjectDocument, action| {
            let update = doc
                .live_mixer_routing_update(&audio.startup)
                .unwrap_or_else(|e| panic!("{action:?} projection: {e}"));
            let ack = audio
                .run
                .publish_current_routing_and_effect(
                    update,
                    Arc::new(AtomicU32::new(doc.revision())),
                )
                .unwrap_or_else(|e| panic!("{action:?} publication: {e:?}"))
                .expect("one adoption");
            assert_eq!(ack.revision, doc.revision());
            assert_eq!(ack.audible_revision, changes.len() as u64 + 1);
            assert_eq!(ack.sample_frame % QUANTUM, 0);
            master_windows(&mut audio.run, ack.sample_frame);
            assert_eq!(audio.run.state().unwrap().pass_id, Some(audio.pass));
            changes.push((ack.sample_frame as usize, action));
        };
        insert(
            &mut doc,
            &room.id,
            "FX1 delay",
            "aout1 delay ain1, .005\naout2 delay ain2, .005",
        );
        apply(&doc, Action::Insert);
        edit(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target: gain.clone(),
                enabled: false,
            },
        );
        apply(&doc, Action::Bypass);
        let before = doc.mixer_snapshot();
        let removal = edit(&mut doc, MixerEdit::RemoveSubchannel { target: room.id });
        let removed = doc.mixer_snapshot();
        apply(&doc, Action::Remove);
        let redo_remove = doc.replay(&removal.inverse).unwrap();
        assert_eq!(doc.mixer_snapshot(), before);
        apply(&doc, Action::Restore);
        // The unmodified two-source run follows Electron's five actions.
        // Repeat retirement on the run with the stateful survivor.
        if survivor {
            let again = doc.replay(&redo_remove.inverse).unwrap();
            assert_eq!(doc.mixer_snapshot(), removed);
            apply(&doc, Action::Remove);
            doc.replay(&again.inverse).unwrap();
            assert_eq!(doc.mixer_snapshot(), before);
            apply(&doc, Action::Restore);
        }
        let enable = edit(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target: gain,
                enabled: true,
            },
        );
        apply(&doc, Action::Enable);

        if survivor {
            let redo_enable = doc.replay(&enable.inverse).unwrap();
            apply(&doc, Action::Bypass);
            doc.replay(&redo_enable.inverse).unwrap();
            apply(&doc, Action::Enable);
        }
        audio.run.stop().unwrap();
        let pcm = captured(audio.path);
        let saved = open(&doc.project().unwrap().checked_save_xml().unwrap());
        let reference = stock(&saved);
        let lag = calibrate(&dry, &reference);
        eprintln!("survivor={survivor}, delay={lag}, adoptions={changes:?}");
        verify(&pcm, &dry, lag, &changes);
        let replay = Capture::start_with(&saved, 1., false, true);
        replay.run.stop().unwrap();
        let fresh = captured(replay.path);
        assert!(fresh.len() >= RATE / 10);
        for (n, pair) in fresh.iter().enumerate() {
            for lane in 0..2 {
                assert!(
                    (pair[lane] - reference[n][lane]).abs() < 1e-6,
                    "replay {n}:{lane}"
                );
            }
        }
    }
}
