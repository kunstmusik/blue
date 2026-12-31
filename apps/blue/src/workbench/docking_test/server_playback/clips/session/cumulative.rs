//! Exercise the same Send on a continuous, silent pass. Each command must
//! produce its own native adoption before history moves again.
mod room;
use super::*;
use crate::{test_support::saved_shared_send, workbench::docking_test::server_playback::STUDY};
use blue_data::project::MixerTap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sources {
    Ordinary,
    Score,
    Clips,
    Joined,
}

// Each voice advances another eighth of a cycle every 64 frames. A
// dropped or doubled block shifts phase even on an otherwise steady pass.
// The right-only attack still exposes a phase-aligned restart.
fn dry_fixture(rate: usize, sources: Sources) -> String {
    let hz = |cycles| rate as f64 * (cycles + 0.125) / 64.;
    let xml = if sources == Sources::Ordinary {
        STUDY
            .replace("44100", &rate.to_string())
            .replace("0.16, 440", &format!("0.12, {}", hz(2.)))
            .replace("aTone * 0.5", "aTone")
            .replace("i1 0 6", "i1 0 32")
            .replace("<csoundBeats>6", "<csoundBeats>32")
    } else {
        dry_score_with_clips(&format!("i1 0 60 {} 0.12", hz(2.)))
            .replace("48000", &rate.to_string())
            .replace("t 0 240", "t 0 120")
            .replace("60 220", &format!("60 {}", hz(1.)))
            .replace("60 880", &format!("60 {}", hz(3.)))
    };
    xml.replacen("<level>0</level>", "<level>-12</level>", 1)
        .replace(
            "blueMixerOut aTone, aTone",
            "aAttack linseg 0.03, 0.02, 0\nblueMixerOut aTone, aTone * 0.5 + aAttack",
        )
}

fn gain(post: bool) -> f64 {
    let master = 10_f64.powf(-6. / 20.);
    let room = master;
    let strip = 10_f64.powf(-12. / 20.);
    master * (strip + room * 0.375 * if post { strip } else { 1. })
}

fn tone(sources: Sources, frame: usize, first: usize, high: usize) -> f64 {
    let sine = |start: usize, cycles: f64| {
        let phase = ((frame - start) % 512) as f64 / 64.;
        (std::f64::consts::TAU * (cycles + 0.125) * phase).sin()
    };
    0.12 * match sources {
        Sources::Ordinary | Sources::Score => sine(first, 2.),
        Sources::Clips => sine(first, 1.) + sine(high, 3.),
        Sources::Joined => sine(first, 2.) + sine(high, 3.),
    }
}

fn matches_stereo(expected: f64, left: f64, right: f64) -> bool {
    (left - expected).abs() < 1e-5 && (right - expected * 0.5).abs() < 1e-5
}

#[derive(Clone, Copy)]
enum Transition {
    Direct,
    OpenSend,
    Smooth,
}

fn verify_capture(
    path: &Path,
    rate: usize,
    sources: Sources,
    start: usize,
    changes: &[usize],
    high: Option<&HeldClip>,
    level: impl Fn(usize) -> (f64, Transition),
) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize,
        rate
    );
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let frames = bytes[16..].as_chunks::<16>().0;
    // A restarted oscillator could re-enter in phase at any block. Prove
    // that the actual initial marker would fail the stereo check on replay.
    let marker = frames[..start]
        .iter()
        .map(|bytes| {
            let left = f64::from_le_bytes(bytes[..8].try_into().unwrap());
            let right = f64::from_le_bytes(bytes[8..].try_into().unwrap());
            (right - left * 0.5).abs()
        })
        .fold(0_f64, f64::max);
    assert!(marker > 0.0001, "missing onset witness");
    // Score starts after variable idle time on powered runs. Anchor it
    // once at the initial attack. Never realign at adoption boundaries.
    // Both Clips in the simultaneous scene share the same native origin.
    let high = high.map_or(0, |held| held.activation.0 as usize);
    let first = if sources == Sources::Clips {
        high
    } else {
        frames[..start]
            .iter()
            .position(|bytes| f64::from_le_bytes(bytes[..8].try_into().unwrap()).abs() > 1e-7)
            .expect("Score attack")
            / 64
            * 64
    };
    let sample = |i| tone(sources, i, first, high);
    let last = rate / 100 - 1;
    let end = changes.last().unwrap() + 2 * last;
    let mut boundaries = changes.iter().copied().peekable();
    let mut step = 0;
    let (mut scale, _) = level(step);
    let mut at = 0;
    let mut correction = 0.;
    let mut opening = 0.;
    // Predict each publication from the authored gesture. Neither the
    // previous sample nor the ramp shape is taken from observed PCM.
    for (i, bytes) in frames[..end].iter().enumerate().skip(start) {
        let source = sample(i);
        if boundaries.next_if_eq(&i).is_some() {
            assert!(i >= at + last);
            at = i;
            step += 1;
            let (next, transition) = level(step);
            correction = if matches!(transition, Transition::Smooth) {
                sample(i - 1) * scale - source * next
            } else {
                0.
            };
            opening = if matches!(transition, Transition::OpenSend) {
                next - scale
            } else {
                0.
            };
            scale = next;
        }
        // MixerRoutingPublication::routeBegin advances a new Send from
        // zero once per 64-frame block, including its first block.
        let age = i - at;
        let gate = (((age / 64 + 1) * 64) as f64 / (rate as f64 * 0.005)).min(1.);
        let expected = source * (scale - opening * (1. - gate))
            + correction * last.saturating_sub(age) as f64 / last as f64;
        let left = f64::from_le_bytes(bytes[..8].try_into().unwrap());
        let right = f64::from_le_bytes(bytes[8..].try_into().unwrap());
        assert!(
            matches_stereo(expected, left, right),
            "{sources:?} {rate}, frame {i}, adoption {at}: {left}/{right}, expected left {expected}"
        );
        if i == at + last {
            assert!(!matches_stereo(expected, left, right + marker));
        }
    }
    assert_eq!(step, changes.len());
    // A dropped control block on a steady plateau must be detectable
    // independently of the attack marker and any route transitions.
    assert!(
        (end - 128..end - 64).any(|i| {
            let shifted = frames[i + 64].as_chunks::<8>().0;
            !matches_stereo(
                sample(i) * scale,
                f64::from_le_bytes(shifted[0]),
                f64::from_le_bytes(shifted[1]),
            )
        }),
        "one-block shift was inaudible to the sample comparison"
    );
}

fn verify_disk(path: &Path, rate: usize, sources: Sources) {
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(&fs::read_to_string(path).unwrap(), "final.blue", "reopen")
            .ok
    );
    let source = &doc.mixer_snapshot().channels[0];
    assert!(source.pre.is_empty());
    assert_eq!(source.post[0].send.as_ref().unwrap().amount, 0.375);
    let (disk_rate, wav) =
        interleaved_pcm16(&Player::render_test_wave(&doc.to_disk_csd().unwrap()));
    assert_eq!(disk_rate as usize, rate);
    // Disk renders Score alone, even if two Tracks just played Clips.
    // No authored silence or Mixer tail. The ordinary 32-beat note is
    // at 60 BPM. The launcher project has a 60-beat note at 120 BPM.
    let frames = wav.as_chunks::<2>().0;
    let expected_frames = rate * if sources == Sources::Ordinary { 32 } else { 30 };
    assert!(
        frames.len().abs_diff(expected_frames) <= 64,
        "{sources:?}: {} frames, expected {expected_frames}",
        frames.len()
    );
    // Check the entire sustained interval, excluding only the startup
    // marker and the final partial control block.
    let scale = gain(true);
    for (i, pair) in frames[..frames.len() - 64]
        .iter()
        .enumerate()
        .skip(rate / 10)
    {
        let expected = tone(Sources::Score, i, 0, 0) * scale;
        for (sample, value) in pair.iter().zip([expected, expected * 0.5]) {
            assert!(
                (f64::from(*sample) / 32768. - value).abs() < 0.0001,
                "disk sample {i}"
            );
        }
    }
}

fn launch_sources(
    shell: &Entity<Workbench>,
    player: &Entity<Player>,
    cx: &mut VisualTestContext,
    sources: Sources,
    powered: bool,
) {
    if sources == Sources::Clips {
        if powered {
            power_and_launch(shell, player, cx);
        } else {
            start(player, shell, cx);
            settle(player, cx, 2);
        }
        return;
    }
    if powered {
        click_transport(cx, "blue-audio");
        let deadline = Instant::now() + Duration::from_secs(12);
        while !cx.update(|_, cx| {
            player
                .read(cx)
                .clips_status()
                .is_some_and(|s| s.state.is_some() && s.input.ready())
        }) {
            assert!(Instant::now() < deadline);
            drive(cx);
        }
    }
    click_transport(cx, "blue-play");
    if sources == Sources::Ordinary {
        return;
    }
    settle(player, cx, 0);
    if sources == Sources::Joined {
        command(
            shell,
            player,
            cx,
            LauncherCommand::Scene {
                changes: vec![LauncherChange::Play {
                    clip_id: "high".into(),
                    entry: ClipEntry::FromStart,
                }],
                grid: ClipGrid::Immediate,
            },
        );
        settle(player, cx, 1);
    }
}

fn exercise(cx: &mut TestAppContext, rate: usize, sources: Sources, powered: bool) {
    let xml = saved_shared_send(&dry_fixture(rate, sources), MixerTap::Pre);
    let (dir, path, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("continuous.pcm");
    let doc = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        project.clone()
    });
    let (channel, target) = cx.update(|_, cx| {
        let strip = &doc
            .read(cx)
            .history()
            .unwrap()
            .document()
            .mixer_snapshot()
            .channels[0];
        (strip.id.clone(), strip.pre[0].id.clone())
    });
    let run = Run {
        rate,
        sources,
        powered,
        shell: &shell,
        pcm: &pcm,
    };
    let (start, changes, high) = run.perform(
        cx,
        101,
        |step, doc| match step {
            101 => Command::Redo,
            n if n % 2 == 0 => Command::Undo,
            _ => ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::MoveEntryTo {
                target: target.clone(),
                channel: channel.clone(),
                tap: MixerTap::Post,
                index: 0,
            }))
            .into(),
        },
        |step, _, dirty, _| assert_eq!(dirty, step % 2 == 1),
    );
    verify_capture(
        &pcm,
        rate,
        sources,
        start,
        &changes,
        high.as_ref(),
        |step| (gain(step % 2 == 1), Transition::Smooth),
    );
    apply(&shell, cx, |_| Command::Save);
    assert!(!cx.update(|_, cx| doc.read(cx).history().unwrap().dirty()));
    verify_disk(&path, rate, sources);
}

struct Run<'a> {
    rate: usize,
    sources: Sources,
    powered: bool,
    shell: &'a Entity<Workbench>,
    pcm: &'a Path,
}

impl Run<'_> {
    fn perform(
        &self,
        cx: &mut VisualTestContext,
        count: u32,
        mut command: impl FnMut(u32, &ProjectDocument) -> Command<'static>,
        mut inspect: impl FnMut(u32, &ProjectDocument, bool, &Player),
    ) -> (usize, Vec<usize>, Option<HeldClip>) {
        let Self {
            rate,
            sources,
            powered,
            shell,
            pcm,
        } = *self;
        let player = capture(shell, cx, pcm);
        let project = cx.update(|_, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!()
            };
            project.clone()
        });
        let base = cx.update(|_, cx| project.read(cx).history().unwrap().document().revision());
        launch_sources(shell, &player, cx, sources, powered);
        let frames = || fs::metadata(pcm).map_or(0, |m| (m.len() as usize).saturating_sub(16) / 16);
        let wait_pcm = |cx: &mut VisualTestContext, until| {
            let deadline = Instant::now() + Duration::from_secs(12);
            while frames() < until {
                drive(cx);
                cx.update(|_, cx| {
                    let p = player.read(cx);
                    assert!(
                        p.active() && !p.failed && Instant::now() < deadline,
                        "waiting for frame {until}: {}",
                        p.messages()
                    );
                });
            }
        };
        let start = frames() + rate / 4;
        wait_pcm(cx, start + rate / 20);
        let identity = |p: &Player| {
            if sources == Sources::Ordinary {
                assert!(p.clips_status().is_none());
                return None;
            }
            let s = p.clips_status().unwrap();
            let state = s.state.as_ref().unwrap();
            assert_eq!(s.powered, powered);
            assert_eq!(state.score_participating, sources != Sources::Clips);
            assert_eq!(state.transport, ScheduledTransport::Playing);
            let clip = (sources != Sources::Score).then(|| HeldClip::observe(s));
            let low = (sources == Sources::Clips).then(|| {
                let binding = s.bindings.iter().find(|b| b.clip_id == "low").unwrap();
                let track = state
                    .tracks
                    .iter()
                    .find(|t| t.track_key == binding.track_key)
                    .unwrap();
                assert_eq!(track.source, ClipSource::Clip(binding.instance_id));
                let activation = s.activations[&track.track_key];
                let high = clip.as_ref().unwrap();
                assert_ne!(track.track_key, high.track);
                assert_eq!(activation.0, high.activation.0);
                let elapsed = state.frame.checked_sub(activation.0).unwrap();
                let (phase, cycle) = track.phase_frames.unwrap();
                assert!((phase - elapsed as f64 % cycle).abs() < 0.00001);
                (track.track_key, binding.instance_id, activation)
            });
            Some((s.run, state.run_token, clip, low))
        };
        let (receipts, initial, score) = cx.update(|_, cx| {
            let p = player.read(cx);
            let history = project.read(cx).history().unwrap();
            inspect(0, history.document(), history.dirty(), p);
            (p.watch_mixer_adoptions(), identity(p), p.score_token())
        });
        if sources == Sources::Ordinary {
            assert!(score.is_some());
        }
        let mut changes = Vec::new();
        for step in 1..=count {
            apply(shell, cx, |doc| command(step, doc));
            let (revision, audible, frame) = receipts
                .recv_timeout(Duration::from_secs(5))
                .unwrap_or_else(|e| {
                    panic!(
                        "adoption {step}: {e}, {}",
                        cx.update(|_, cx| player.read(cx).messages())
                    )
                });
            assert_eq!((revision, audible), (base + step, u64::from(step)));
            let at = usize::try_from(frame).unwrap();
            changes.push(at);
            wait_pcm(cx, at + rate / 50);
            cx.update(|_, cx| {
                let p = player.read(cx);
                assert!(p.active() && !p.failed && score.as_ref().is_none_or(|t| p.runs_score(t)));
                assert_eq!(identity(p), initial);
                let history = project.read(cx).history().unwrap();
                assert_eq!(history.document().revision(), revision);
                inspect(step, history.document(), history.dirty(), p);
            });
        }
        if powered {
            click_transport(cx, "blue-audio");
        } else {
            stop(shell, &player, cx);
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        while !cx.update(|_, cx| {
            let p = player.read(cx);
            !p.active() && p.generation.try_lock().is_ok()
        }) {
            assert!(Instant::now() < deadline);
            drive(cx);
        }
        assert!(receipts.try_recv().is_err());
        (start, changes, initial.and_then(|(_, _, high, _)| high))
    }
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn cumulative_ordinary_44100_false(cx: &mut TestAppContext) {
    exercise(cx, 44100, Sources::Ordinary, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn cumulative_ordinary_48000_false(cx: &mut TestAppContext) {
    exercise(cx, 48000, Sources::Ordinary, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn cumulative_score_44100_false(cx: &mut TestAppContext) {
    exercise(cx, 44100, Sources::Score, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn cumulative_score_48000_false(cx: &mut TestAppContext) {
    exercise(cx, 48000, Sources::Score, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn cumulative_score_44100_true(cx: &mut TestAppContext) {
    exercise(cx, 44100, Sources::Score, true);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn cumulative_score_48000_true(cx: &mut TestAppContext) {
    exercise(cx, 48000, Sources::Score, true);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn cumulative_clips_44100_false(cx: &mut TestAppContext) {
    exercise(cx, 44100, Sources::Clips, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn cumulative_clips_48000_false(cx: &mut TestAppContext) {
    exercise(cx, 48000, Sources::Clips, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn cumulative_clips_44100_true(cx: &mut TestAppContext) {
    exercise(cx, 44100, Sources::Clips, true);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn cumulative_clips_48000_true(cx: &mut TestAppContext) {
    exercise(cx, 48000, Sources::Clips, true);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn cumulative_joined_44100_false(cx: &mut TestAppContext) {
    exercise(cx, 44100, Sources::Joined, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn cumulative_joined_48000_false(cx: &mut TestAppContext) {
    exercise(cx, 48000, Sources::Joined, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn cumulative_joined_44100_true(cx: &mut TestAppContext) {
    exercise(cx, 44100, Sources::Joined, true);
}

#[gpui::test]
#[ignore = "requires Blue Engine live routing and paced null PCM"]
fn cumulative_joined_48000_true(cx: &mut TestAppContext) {
    exercise(cx, 48000, Sources::Joined, true);
}
