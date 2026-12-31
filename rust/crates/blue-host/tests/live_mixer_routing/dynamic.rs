//! Measure the same oscillator on either side of a topology receipt. No device
//! is opened. A second performance or a duplicated path changes the samples.
use super::super::*;
use blue_host::engine::MixerRouteControlKind;

const FIXTURE: &str = include_str!("../../../../fixtures/live-terminal-return.blue");

fn held(start_with_send: bool) -> ProjectDocument {
    held_from(FIXTURE, start_with_send)
}

fn held_from(xml: &str, start_with_send: bool) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(xml, "dynamic.blue", "dynamic").ok);
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    if !start_with_send {
        edit(
            &mut doc,
            MixerEdit::RemoveEntry {
                target: source.post[0].id.clone(),
            },
        );
        edit(&mut doc, MixerEdit::RemoveSubchannel { target: room.id });
    }
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: source.id,
            level: -6.,
        },
    );
    doc
}

fn level(db: f64) -> f64 {
    10_f64.powf(db / 20.)
}

struct Capture {
    run: EngineSession,
    pass: u64,
    path: PathBuf,
    ramps: Vec<(usize, f64, f64)>,
    changes: Vec<(&'static str, usize, [f64; 2])>,
    plan: blue_data::project::EnginePlan,
    startup: blue_data::project::LiveMixerRoutingStartup,
    _dir: Scratch,
}

impl Capture {
    fn start(doc: &ProjectDocument, gain: f64, meters: bool) -> Self {
        Self::start_with(doc, gain, meters, false)
    }

    fn start_with(doc: &ProjectDocument, gain: f64, meters: bool, cold: bool) -> Self {
        let (dir, mut config) = two_tap_config();
        let path = config.capture_path.clone().unwrap();
        let plan = blue_host::compile_playback_observed(
            doc,
            &Default::default(),
            CsdOptions {
                emit_metering: meters,
            },
        )
        .0
        .unwrap();
        if let Some(map) = plan.playback.meter_binding_map.as_ref() {
            let keys = map
                .entries
                .iter()
                .map(|e| e.csd_key.as_str())
                .collect::<Vec<_>>();
            config.project = Some(ProjectOutput {
                meter_manifest: Some(format!("1:2:{}", keys.join(","))),
            });
        }
        let startup = if cold {
            doc.prepare_cold_mixer_routing(&plan)
        } else {
            doc.prepare_dynamic_mixer_routing(&plan)
        }
        .unwrap();
        startup.live_state(&plan, doc).unwrap();
        startup.installed_controls(&plan, doc).unwrap();
        plan.running_state(doc).unwrap();
        let mut run = EngineSession::start_live_routing(config, &plan, &startup, 1).unwrap();
        let pass = run.state().unwrap().pass_id.unwrap();
        let first = master_windows(&mut run, 0);
        Self {
            run,
            pass,
            path,
            ramps: Vec::new(),
            changes: vec![("startup", first, [gain; 2])],
            plan,
            startup,
            _dir: dir,
        }
    }

    fn adopt(&mut self, doc: &ProjectDocument, name: &'static str, gain: f64) {
        self.adopt_stereo(doc, name, [gain; 2]);
    }

    fn adopt_stereo(&mut self, doc: &ProjectDocument, name: &'static str, gain: [f64; 2]) {
        let next = doc
            .live_mixer_routing_update(&self.startup)
            .unwrap_or_else(|e| panic!("{name} projection: {e}"));
        let receipt = self
            .run
            .publish_current_routing_and_effect(next, Arc::new(AtomicU32::new(doc.revision())))
            .unwrap_or_else(|e| panic!("{name} publication: {e:?}"))
            .unwrap_or_else(|| panic!("no receipt for {name}"));
        assert_eq!(receipt.revision, doc.revision());
        assert_eq!(receipt.audible_revision, self.changes.len() as u64);
        assert_eq!(receipt.sample_frame % QUANTUM, 0);
        let frame = master_windows(&mut self.run, receipt.sample_frame);
        assert_eq!(self.run.state().unwrap().pass_id, Some(self.pass));
        self.changes.push((name, frame, gain));
    }

    fn check_added_path(&mut self, before: f64, contribution: f64) {
        let (_, window, _) = *self.changes.last().unwrap();
        let receipt = window + RATE / 20 - RATE / 8;
        self.ramps.push((receipt, before, contribution));
    }

    fn verify(self) {
        self.verify_with(|_| {});
    }

    fn verify_with(self, audit: impl FnOnce(&[u8])) {
        self.run.stop().unwrap();
        let pcm = fs::read(self.path).unwrap();
        audit(&pcm);
        assert_eq!(&pcm[..8], b"BLUEMAST");
        assert_eq!(
            u32::from_le_bytes(pcm[8..12].try_into().unwrap()),
            RATE as u32
        );
        assert_eq!(u32::from_le_bytes(pcm[12..16].try_into().unwrap()), 2);
        let sample = |frame: usize, lane: usize| {
            let i = 16 + frame * 16 + lane * 8;
            f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
        };
        let (_, first, dry) = self.changes[0];
        // The first four control blocks cover the 5 ms Send ramp.
        // A second gate or master correction would change this waveform.
        for (receipt, prior, path) in self.ramps {
            for offset in 0..5 * QUANTUM as usize {
                let block = 1 + offset / QUANTUM as usize;
                let gate = ((block as f64 * QUANTUM as f64) / (0.005 * RATE as f64)).min(1.);
                let frame = receipt + offset;
                for lane in 0..2 {
                    let raw = sample(frame - RATE / 20, lane);
                    let expected = raw * (prior + path * gate) / prior;
                    assert!(
                        (sample(frame, lane) - expected).abs() < 1e-5,
                        "ramp at {receipt} frame {frame} lane {lane}: {} vs {expected}",
                        sample(frame, lane)
                    );
                }
            }
        }
        // A 50 ms window is exactly 22 periods at 440 Hz.
        for (name, start, scales) in self.changes {
            let rms = stereo_rms(&pcm, start);
            for (lane, amplitude) in [0.16, 0.08].into_iter().enumerate() {
                let scale = scales[lane];
                let expected = amplitude * scale * level(-6.) / std::f64::consts::SQRT_2;
                assert!(
                    (rms[lane] - expected).abs() < 1e-4,
                    "{name} {lane}: {rms:?}, expected {expected}"
                );
                for frame in start..start + RATE / 20 {
                    let reference = first + (frame - first) % (RATE / 20);
                    let expected = sample(reference, lane) * scale / dry[lane];
                    assert!(
                        (sample(frame, lane) - expected).abs() < 1e-5,
                        "{name} frame {frame} lane {lane}"
                    );
                }
            }
        }
    }
}

fn add_send(
    doc: &mut ProjectDocument,
    channel: &str,
    tap: MixerTap,
    to: &str,
    amount: f64,
) -> String {
    edit(
        doc,
        MixerEdit::AddSend {
            channel: channel.into(),
            tap,
            destination: to.into(),
        },
    );
    let channels = doc.mixer_snapshot().channels;
    let strip = channels.iter().find(|c| c.id == channel).unwrap();
    let send = match tap {
        MixerTap::Pre => strip.pre.last(),
        MixerTap::Post => strip.post.last(),
    }
    .unwrap();
    if send.send.as_ref().unwrap().amount != amount {
        edit(
            doc,
            MixerEdit::SetSendAmount {
                target: send.id.clone(),
                amount,
            },
        );
    }
    send.id.clone()
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn dynamic_return_and_parallel_taps_survive_removal_and_history() {
    let mut doc = held(false);
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let dry = level(-6.);
    let mut audio = Capture::start(&doc, dry, true);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    audio.adopt(&doc, "empty Subchannel", dry);
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: room.clone(),
            level: -9.,
        },
    );
    let wet = level(-9.);
    audio.adopt(&doc, "new level", dry);
    edit(
        &mut doc,
        MixerEdit::SetOutput {
            target: source.id.clone(),
            destination: room.clone(),
        },
    );
    audio.adopt(&doc, "output", dry * wet);
    let pre = add_send(&mut doc, &source.id, MixerTap::Pre, &room, 0.25);
    audio.adopt(&doc, "pre", (dry + 0.25) * wet);
    audio.check_added_path(dry * wet, 0.25 * wet);
    let post = add_send(&mut doc, &source.id, MixerTap::Post, &room, 0.125);
    let both = dry * 1.125 + 0.25;
    audio.adopt(&doc, "both", both * wet);
    assert!(
        audio
            .run
            .write_mixer_routing_control(1024, MixerRouteControlKind::Send, 0.9)
            .is_err()
    );
    let before = doc.mixer_snapshot();
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let remove = edit(&mut doc, MixerEdit::RemoveSubchannel { target: room });
    let gone = doc.mixer_snapshot();
    assert_eq!(gone.channels[0].output_target.as_ref(), Some(&master.id));
    assert_eq!(gone.channels[0].pre[0].id, pre);
    assert_eq!(gone.channels[0].post[0].id, post);
    audio.adopt(&doc, "fallback", both);
    let redo = doc.replay(&remove.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot(), before);
    audio.adopt(&doc, "restore", both * wet);
    doc.replay(&redo.inverse).unwrap();
    audio.adopt(&doc, "remove again", both);
    audio.verify();

    verify_saved_mix(&xml, [both * wet; 2]);
}

// Verify the six-second held stereo study through ordinary disk Csound.
// Each lane's factor is relative to the original oscillator amplitude.
fn verify_saved_mix(xml: &str, scales: [f64; 2]) {
    let mut saved = ProjectDocument::default();
    assert!(saved.load_xml(xml, "saved.blue", "reopened").ok);
    let (dir, config) = two_tap_config();
    let disk = saved.to_disk_csd().unwrap();
    assert!(!disk.contains("blueMixerRoute"));
    fs::write(dir.0.join("saved.csd"), disk).unwrap();
    let result = std::process::Command::new(config.executable)
        .current_dir(&dir.0)
        .env("CSOUND7RC", "")
        .args([
            "--run-csound",
            "--",
            "--format=raw:double",
            "-o",
            "saved.raw",
            "saved.csd",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let bytes = fs::read(dir.0.join("saved.raw")).unwrap();
    assert_eq!(bytes.len(), RATE * 6 * 16);
    for (lane, amp) in [0.16, 0.08].into_iter().enumerate() {
        let rms = bytes[RATE * 16..(RATE + RATE / 20) * 16]
            .chunks_exact(16)
            .map(|frame| {
                f64::from_le_bytes(frame[lane * 8..lane * 8 + 8].try_into().unwrap()).powi(2)
            })
            .sum::<f64>()
            / (RATE / 20) as f64;
        let expected = amp * scales[lane] * level(-6.) / std::f64::consts::SQRT_2;
        assert!(
            (rms.sqrt() - expected).abs() < 1e-4,
            "disk {lane}: {rms} {expected}"
        );
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn dynamic_compiled_and_new_sends_keep_distinct_sites_and_owners() {
    let mut doc = held(true);
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let f = level(-6.);
    let initial = 1.25 * f * f;
    let mut audio = Capture::start(&doc, initial, false);
    let pre = add_send(&mut doc, &source.id, MixerTap::Pre, &master.id, 0.125);
    let stale = doc.live_mixer_routing_update(&audio.startup).unwrap();
    assert!(matches!(
        audio.run.publish_current_routing_and_effect(
            stale,
            Arc::new(AtomicU32::new(doc.revision() + 1))
        ),
        Err(DeliveryError::Fenced)
    ));
    audio.adopt(&doc, "new pre, compiled post", initial + 0.125);
    audio.check_added_path(initial, 0.125);
    edit(
        &mut doc,
        MixerEdit::DuplicateSend {
            target: pre.clone(),
        },
    );
    audio.adopt(&doc, "independent copies", initial + 0.25);
    edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: pre.clone(),
            channel: room.id.clone(),
            tap: MixerTap::Pre,
            index: 0,
        },
    );
    let moved = initial + 0.125 + 1.25 * f * 0.125;
    audio.adopt(&doc, "Subchannel Pre", moved);
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: pre.clone(),
            enabled: false,
        },
    );
    audio.adopt(&doc, "disabled Subchannel tap", initial + 0.125);
    let remove = edit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: source.post[0].id.clone(),
        },
    );
    audio.adopt(&doc, "removed startup writer", f * f + 0.125);
    doc.replay(&remove.inverse).unwrap();
    audio.adopt(&doc, "restored writer", initial + 0.125);
    audio.check_added_path(f * f + 0.125, 0.25 * f * f);
    edit(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: pre,
            enabled: true,
        },
    );
    audio.adopt(&doc, "restored Subchannel tap", moved);
    audio.verify();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn dynamic_return_keeps_the_compiled_master_post_site() {
    let mut doc = held(false);
    let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    edit(
        &mut doc,
        MixerEdit::AddEffect {
            channel: master.id,
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Master gain".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.5".into(),
                comments: String::new(),
            }],
        },
    );
    let gain = 0.5 * level(-6.);
    let mut audio = Capture::start(&doc, gain, false);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let room = doc.mixer_snapshot().channels[1].id.clone();
    add_send(&mut doc, &source.id, MixerTap::Post, &room, 0.25);
    audio.adopt(&doc, "new Subchannel alongside Master Post", 1.25 * gain);
    audio.verify();
}

fn adoption(window: usize) -> usize {
    window + RATE / 20 - RATE / 8
}

fn sample(pcm: &[u8], frame: usize, lane: usize) -> f64 {
    let i = 16 + frame * 16 + lane * 8;
    f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
}

// The dry/wet blend reaches unity on the last sample of the 10 ms fade.
fn ramp(elapsed: usize) -> f64 {
    (elapsed as f64 / (RATE / 100 - 1) as f64).min(1.)
}

mod bound_gain;
mod cold;
mod controls;
mod edges;
mod mono_pan;
mod private_filter;
mod private_gain;
mod sample;
mod selector;
mod stereo_filter;

mod meters;
mod warm;
