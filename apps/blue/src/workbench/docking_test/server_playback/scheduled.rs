//! Opt-in integration of Workbench history and the paced shared Score engine.
use super::{capture, click_transport, drive, editable, open_input};
use crate::{engine::Player, project::Command, workbench::Playback};
use blue_data::project::{
    ArrangementEdit, PianoRollEdit, ProjectDocument, ProjectOperation, StructureEdit,
};
use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext};
use std::{
    fs,
    time::{Duration, Instant},
};

const FIXTURE: &str = include_str!("../../../../../../rust/fixtures/scheduled-piano-roll.blue");
const OLD_ONSET: f64 = 9.;
const NEW_ONSET: f64 = 11.;
const APPLIED: &str = "Scheduled Score applied revision ";

fn applied_revisions(log: &str) -> Vec<u32> {
    log.lines()
        .filter_map(|line| {
            let (_, revision) = line.split_once(APPLIED)?;
            Some(revision.split_whitespace().next().unwrap().parse().unwrap())
        })
        .collect()
}

fn wait_for_revision(
    player: &Entity<Player>,
    cx: &mut VisualTestContext,
    expected: u32,
    previous: &mut Option<f64>,
    minimum: f64,
) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let (active, elapsed, status, log) = cx.update(|_, cx| {
            let player = player.read(cx);
            (
                player.active(),
                player.elapsed(),
                player.status(),
                player.messages(),
            )
        });
        assert!(active, "revision {expected} stopped at {status}: {log}");
        if let Some(elapsed) = elapsed {
            assert!(
                (previous.unwrap_or_default()..OLD_ONSET).contains(&elapsed),
                "elapsed regressed or passed the changed onset: {previous:?} → {elapsed}: {log}"
            );
            *previous = Some(elapsed);
        } else {
            assert!(previous.is_none(), "an active update lost its clock: {log}");
        }
        let revisions = applied_revisions(&log);
        assert!(
            revisions.iter().all(|&revision| revision <= expected),
            "unexpected applied revisions {revisions:?}, wanted {expected}: {log}"
        );
        if revisions.contains(&expected) && elapsed.is_some_and(|value| value >= minimum) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for applied revision {expected} at {status}: {log}"
        );
        drive(cx);
    }
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7 shared Score support; paced null audio only"]
fn scheduled_note_move_undo_and_redo_keep_playing_then_replay_the_saved_revision(
    cx: &mut TestAppContext,
) {
    let (dir, path, input) = editable(FIXTURE);
    let (shell, cx) = open_input(cx, input);
    let project = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected an editable project");
        };
        project.clone()
    });
    let player = capture(&shell, cx, &dir.path().join("first.pcm"));
    let (move_note, target, initial) = cx.update(|_, cx| {
        let history = project.read(cx).history().unwrap();
        let doc = history.document();
        let target = doc.piano_roll_targets()[0].id.clone();
        let roll = doc.piano_roll(&target).unwrap();
        let note = &roll.notes[1];
        assert_eq!(note.start, OLD_ONSET);
        assert!(!history.dirty());
        let operation = ProjectOperation::PianoRoll(doc.piano_roll_patch(
            target.clone(),
            PianoRollEdit::MoveNote {
                index: 1,
                start: NEW_ONSET,
                octave: note.octave,
                scale_degree: note.scale_degree,
            },
        ));
        (operation, target, doc.revision())
    });
    let command = |cx: &mut VisualTestContext, command: Command<'_>| {
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.apply_project_command(command, window, cx)
            })
        })
    };
    let authored = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let history = project.read(cx).history().unwrap();
            let doc = history.document();
            (
                doc.revision(),
                doc.piano_roll(&target).unwrap().notes[1].start,
                history.dirty(),
            )
        })
    };

    click_transport(cx, "blue-play");
    let mut observed = None;
    let mut applied_revision = initial;
    wait_for_revision(&player, cx, applied_revision, &mut observed, 0.25);

    for (command_to_apply, onset, dirty) in [
        (move_note.clone().into(), NEW_ONSET, true),
        (Command::Undo, OLD_ONSET, false),
        (Command::Redo, NEW_ONSET, true),
    ] {
        let minimum = observed.unwrap() + 0.1;
        assert!(command(cx, command_to_apply));
        let (revision, start, is_dirty) = authored(cx);
        assert_eq!(revision, applied_revision + 1);
        assert_eq!((start, is_dirty), (onset, dirty));
        wait_for_revision(&player, cx, revision, &mut observed, minimum);
        applied_revision = revision;
    }

    // This gesture still carries the original revision. Its rejection must
    // not change history or send another schedule to the sounding worker.
    assert!(!command(cx, move_note.into()));
    cx.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    cx.run_until_parked();
    let saved_revision = applied_revision;
    assert_eq!(authored(cx), (saved_revision, NEW_ONSET, true));
    assert_eq!(fs::read_to_string(&path).unwrap(), FIXTURE);

    let minimum = observed.unwrap() + 0.1;
    assert!(command(cx, Command::Save));
    assert_eq!(authored(cx), (saved_revision, NEW_ONSET, false));
    wait_for_revision(&player, cx, saved_revision, &mut observed, minimum);
    let mut reopened = ProjectDocument::default();
    let saved = fs::read_to_string(&path).unwrap();
    assert!(
        reopened
            .load_xml(&saved, "reopened.blue", "scheduled-reopened")
            .ok
    );
    let prepared = reopened.prepare_scheduled_score().unwrap();
    assert_eq!(
        prepared
            .events
            .iter()
            .map(|event| event.start_beat)
            .collect::<Vec<_>>(),
        [0., NEW_ONSET, 16., 16.],
    );

    click_transport(cx, "blue-stop");
    let teardown = cx.update(|_, cx| {
        let player = player.read(cx);
        assert!(!player.active());
        assert_eq!(player.elapsed(), None);
        assert_eq!(player.status(), "Stopped");
        player.generation.clone()
    });
    drop(teardown.lock().unwrap());

    capture(&shell, cx, &dir.path().join("replay.pcm"));
    click_transport(cx, "blue-play");
    let mut replay_elapsed = None;
    wait_for_revision(&player, cx, saved_revision, &mut replay_elapsed, 0.25);
    assert_eq!(authored(cx), (saved_revision, NEW_ONSET, false));

    // Edits the pass cannot take are saved, and it plays on: a resized note,
    // an edited object and an edited instrument.
    let edits: [fn(&ProjectDocument) -> ProjectOperation; 3] = [
        |doc| {
            let target = doc.piano_roll_targets()[0].id.clone();
            let edit = PianoRollEdit::ResizeNote {
                index: 1,
                start: NEW_ONSET,
                duration: 0.75,
            };
            ProjectOperation::PianoRoll(doc.piano_roll_patch(target, edit))
        },
        |doc| {
            let mut groups = doc.keyed_score_timeline().into_iter();
            let group = groups.find(|g| !g.layers.is_empty()).unwrap();
            let layer = group.layers[0].key.to_opaque_id();
            let edit = StructureEdit::Create { layer, start: 20. };
            ProjectOperation::Structure(doc.structure_patch(edit))
        },
        |doc| {
            let edit = ArrangementEdit::SetEnabled {
                target: doc.instrument_targets()[0].id.clone(),
                enabled: false,
            };
            ProjectOperation::Arrangement(doc.arrangement_patch(edit))
        },
    ];
    for make in edits {
        let minimum = replay_elapsed.unwrap() + 0.1;
        let operation = cx.update(|_, cx| make(project.read(cx).history().unwrap().document()));
        assert!(command(cx, operation.into()));
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let (elapsed, log) = cx.update(|_, cx| {
                let player = player.read(cx);
                assert!(player.active(), "{} {}", player.status(), player.messages());
                (player.elapsed().unwrap(), player.messages())
            });
            if elapsed >= minimum && log.contains("heard on the next Play") {
                replay_elapsed = Some(elapsed);
                break;
            }
            assert!(Instant::now() < deadline, "after an edit: {log}");
            drive(cx);
        }
    }
    click_transport(cx, "blue-stop");
    drop(teardown.lock().unwrap());
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null backend"]
fn apply_orchestra_draft_and_travel_without_restarting(cx: &mut TestAppContext) {
    apply_and_travel(cx, FIXTURE, Voice::Direct);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared stock Score support and paced null PCM"]
fn project_audio_mode_retires_stock_after_stop_and_completion(cx: &mut TestAppContext) {
    use crate::settings::{self, AudioMode::*};
    let (dir, _, input) = editable(include_str!("../../../../../../rust/fixtures/sine.blue"));
    cx.update(|cx| {
        settings::install_at(dir.path().join("settings.json"), cx);
        settings::save_audio_mode(AlwaysOn, cx).unwrap();
    });
    let (shell, cx) = open_input(cx, input);
    let path = dir.path().join("stock.pcm");
    let player = capture(&shell, cx, &path);
    let wait = |cx: &mut VisualTestContext, ready: fn(&Player) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            drive(cx);
            if let Some(epoch) = cx.update(|_, cx| {
                let p = player.read(cx);
                assert!(
                    !p.failed && Instant::now() < deadline,
                    "{} {}",
                    p.status(),
                    p.messages()
                );
                ready(p).then(|| p.transport_epoch())
            }) {
                return epoch;
            }
        }
    };
    let playing =
        |p: &Player| p.ordinary_pause_status().is_some() && p.elapsed().is_some_and(|t| t > 0.1);
    click_transport(cx, "blue-play");
    let first = wait(cx, playing);
    click_transport(cx, "blue-stop");
    // Stock performers are single use. Stop must not initialize another
    // copy of authored Global Orchestra code as a side effect.
    wait(cx, |p| !p.active());
    cx.update(|_, cx| assert!(player.read(cx).elapsed().is_none()));
    click_transport(cx, "blue-play");
    let replay = wait(cx, playing);
    assert_ne!(first, replay);
    wait(cx, |p| !p.active());
    let bytes = fs::read(&path).unwrap();
    assert!(
        bytes[16..]
            .as_chunks::<8>()
            .0
            .iter()
            .any(|s| f64::from_le_bytes(*s).abs() > 0.1)
    );
    cx.update(|_, cx| assert_eq!(player.read(cx).transport_epoch(), replay));
}

#[gpui::test]
#[ignore = "requires Blue Engine scheduled Orchestra and paced null PCM"]
fn project_audio_mode_preserves_scheduled_orchestra_apply(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        crate::settings::install_at(dir.path().join("settings.json"), cx);
        crate::settings::save_audio_mode(crate::settings::AudioMode::AlwaysOn, cx).unwrap();
    });
    apply_and_travel(cx, FIXTURE, Voice::Direct);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null backend"]
fn writable_builder_knob_and_apply_share_the_sounding_pass(cx: &mut TestAppContext) {
    // Let G4 sustain while the same knob changes both old and new voices.
    let xml = include_str!("../../../../../../rust/fixtures/scheduled-parameter-mixer.blue")
        .replace("<enabled>true</enabled>", "<enabled>false</enabled>")
        .replace("blueMixerOut aTone, aTone", "outs aTone, aTone")
        .replace(
            "<start>16</start><duration>0.5</duration>",
            "<start>16</start><duration>4</duration>",
        );
    apply_and_travel(cx, &xml, Voice::Builder);
}

fn dry_mixer_score() -> String {
    // Start both strips at unity for the same baseline as the direct voice.
    let (_, mixer) = include_str!("../../../../../../rust/fixtures/scheduled-parameter-mixer.blue")
        .split_once("<mixer ")
        .unwrap();
    let (mixer, _) = mixer.split_once("</mixer>").unwrap();
    let mixer = mixer
        .replace("panningEnabled=\"true\"", "panningEnabled=\"false\"")
        .replace("<level>-3</level>", "<level>0</level>")
        .replace("<level>-6</level>", "<level>0</level>")
        .replace("value=\"-3\"", "value=\"0\"")
        .replace("value=\"-6\"", "value=\"0\"");
    FIXTURE
        .replace("outs aTone, aTone", "blueMixerOut aTone, aTone")
        .replace(
            "</arrangement>",
            &format!("</arrangement><mixer {mixer}</mixer>"),
        )
        .replace(
            "<start>16</start><duration>0.5</duration>",
            "<start>16</start><duration>9</duration>",
        )
        .replace(
            "<start>16</start><duration>0.75</duration>",
            "<start>24</start><duration>0.75</duration>",
        )
}

#[test]
fn scheduled_mixer_admits_only_a_dry_unmetered_assignment_for_apply() {
    use crate::project::{PlaybackSnapshot, SharedScore, metering_requested};

    let dry = dry_mixer_score();
    let metered = dry.replace(
        "<extraRenderTime>",
        "<enableMeters>true</enableMeters><extraRenderTime>",
    );
    let panned = dry.replace("panningEnabled=\"false\"", "panningEnabled=\"true\"");
    for (xml, meters, admitted) in [
        (&dry, false, true),
        (&metered, true, false),
        (&panned, false, false),
    ] {
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(xml, "dry.blue", "scheduled-mixer").ok);
        assert_eq!(metering_requested(&doc), meters);
        let result =
            PlaybackSnapshot::for_test(doc, meters).compile(Default::default(), Default::default());
        let plan = result.result.unwrap();
        assert_eq!(result.meter_layout.is_some(), meters);
        assert!(result.live.unwrap().requires_ordinary_writer());
        let Some(SharedScore::Scheduled(score, orchestra)) = result.shared_score else {
            panic!("Expected scheduled playback with meters={meters}, admitted={admitted}");
        };
        assert!(plan.matches_shared_startup(&score.document, score.revision, &score.startup));
        assert_eq!(orchestra.is_some(), admitted);
        if let Some(startup) = orchestra {
            assert!(startup.has_mixer_writer() && startup.matches_live_writer(&plan));
        }
    }
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null backend"]
fn scheduled_mixer_fader_mute_and_apply_share_the_sounding_pass(cx: &mut TestAppContext) {
    apply_and_travel(cx, &dry_mixer_score(), Voice::Mixer);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null backend"]
fn scheduled_mixer_use_and_undo_preserve_the_held_voice_and_skip_the_retired_attack(
    cx: &mut TestAppContext,
) {
    scheduled_retirement(cx, false);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null backend"]
fn scheduled_mixer_remove_and_undo_restore_the_same_instrument_and_strip(cx: &mut TestAppContext) {
    scheduled_retirement(cx, true);
}

fn scheduled_retirement(cx: &mut TestAppContext, remove: bool) {
    // C4 spans both acknowledgements. E4 would still be held at Undo, so
    // reissuing that missed attack is audible even if it keeps its old end.
    let xml = dry_mixer_score()
        .replace("<duration>30</duration>", "<duration>7</duration>")
        .replace(
            "<start>9</start><duration>0.5</duration>",
            "<start>3</start><duration>6</duration>",
        )
        .replace("<start>16</start>", "<start>8</start>");
    let (dir, path, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("use.pcm");
    let player = capture(&shell, cx, &pcm);
    let (project, initial, owner, strip) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected an editable project");
        };
        let history = project.read(cx).history().unwrap();
        let doc = history.document();
        assert!(!history.dirty());
        let row = doc.instrument_targets().remove(0);
        assert!(row.enabled);
        (
            project.clone(),
            doc.revision(),
            row.id,
            doc.mixer_snapshot().channels[0].id.clone(),
        )
    });
    cx.run_until_parked();
    cx.dispatch_action(crate::ShowOrchestra);
    click_transport(cx, "blue-play");
    let mut elapsed = None;
    wait_for_revision(&player, cx, initial, &mut elapsed, 0.5);
    let run = cx.update(|_, cx| player.read(cx).orchestra_apply_run().unwrap());

    let mut wait = |cx: &mut VisualTestContext, receipt: &str, minimum: f64, before: f64| {
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            drive(cx);
            let (position, messages) = cx.update(|_, cx| {
                let p = player.read(cx);
                assert!(
                    p.active()
                        && p.orchestra_apply_run()
                            .is_some_and(|token| std::sync::Arc::ptr_eq(&token, &run)),
                    "{}",
                    p.messages()
                );
                (p.elapsed().unwrap(), p.messages())
            });
            assert!(
                Some(position) >= elapsed && position < before && Instant::now() < deadline,
                "waiting for {receipt} at {position}: {messages}"
            );
            elapsed = Some(position);
            if messages.contains(receipt) && position >= minimum {
                break;
            }
        }
    };
    for (revision, enabled, action) in [
        (initial + 1, false, "retired"),
        (initial + 2, true, "restored"),
    ] {
        if enabled {
            cx.dispatch_action(crate::UndoProject);
            cx.run_until_parked();
        } else if remove {
            use gpui_kit::{Modifiers, MouseButton, point, px};
            let row = cx.debug_bounds("instrument-0").unwrap();
            let at = point(row.left() + px(4.), row.center().y);
            cx.simulate_mouse_move(at, None, Modifiers::default());
            cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
            cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
            cx.run_until_parked();
            click_transport(cx, "orchestra-remove");
        } else {
            click_transport(cx, "instrument-use-0");
        }
        cx.update(|_, cx| {
            let history = project.read(cx).history().unwrap();
            let doc = history.document();
            let strips = doc.mixer_snapshot().channels;
            if remove && !enabled {
                assert!(doc.instrument_targets().is_empty());
                assert_eq!(strips.len(), 1);
                assert_ne!(strips[0].id, strip);
            } else {
                let row = doc.instrument_targets().remove(0);
                assert_eq!(row.id, owner);
                assert_eq!(row.enabled, enabled);
                assert_eq!(strips[0].id, strip);
            }
            assert_eq!(doc.revision(), revision);
            assert_eq!(history.dirty(), !enabled);
        });
        let receipt = format!("Orchestra project revision {revision} · assignment {action}");
        if enabled {
            wait(cx, &receipt, 5., 6.5);
        } else {
            wait(cx, &receipt, 0., 3.);
            wait(cx, &receipt, 4., 5.);
        }
    }
    wait(cx, "", 9., 11.);
    click_transport(cx, "blue-stop");
    let teardown = cx.update(|_, cx| {
        let p = player.read(cx);
        assert!(!p.active());
        assert!(p.orchestra_apply_run().is_none());
        p.generation.clone()
    });
    drop(teardown.lock().unwrap());
    assert_eq!(fs::read_to_string(path).unwrap(), xml);

    let (held, skipped, restored) = (261.625565, 329.627557, 391.995436);
    check_orchestra_pcm(
        &pcm,
        &[
            (0.1, held, skipped, 0.12),
            (2.5, held, skipped, 0.12),
            (3.2, held, skipped, 0.12),
            (6.6, held, skipped, 0.12),
            (7.3, held, skipped, 0.),
            (8.2, restored, skipped, 0.12),
            (8.2, held, skipped, 0.),
        ],
    );
    // At 48 kHz, 46 samples are a quarter period of C4 to within 0.4%.
    // Bound the envelope throughout withdrawal and restoration, including
    // the actual acknowledgement boundaries between the pitch checks.
    let bytes = fs::read(&pcm).unwrap();
    let frames = bytes[16..].as_chunks::<16>().0;
    for channel in [0, 8] {
        let sample = |f: &[u8; 16]| f64::from_le_bytes(f[channel..channel + 8].try_into().unwrap());
        let origin = frames.iter().position(|f| sample(f).abs() > 1e-6).unwrap();
        let frames = &frames[origin..];
        for i in (4800..6 * 48_000 + 43_200).step_by(32) {
            let magnitude = sample(&frames[i]).hypot(sample(&frames[i + 46]));
            assert!(
                (magnitude - 0.12).abs() < 0.003,
                "held voice changed at frame {i}: {magnitude}"
            );
        }
    }
}

enum Voice {
    Direct,
    Builder,
    Mixer,
}

fn apply_and_travel(cx: &mut TestAppContext, fixture: &str, voice: Voice) {
    let builder = matches!(voice, Voice::Builder);
    let mixer = matches!(voice, Voice::Mixer);
    use gpui_kit::{Modifiers, point, px};
    // Leave room for a refusal and correction before E4, then apply
    // between attacks. C4 spans the entire edit and both attacks.
    let xml = fixture
        .replace("<start>9</start>", "<start>4</start>")
        .replace("<start>16</start>", "<start>7</start>");
    let (dir, path, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("body.pcm");
    let player = capture(&shell, cx, &pcm);
    let (project, initial, original) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        let doc = project.read(cx).document().unwrap();
        (
            project.clone(),
            doc.revision(),
            doc.instrument_targets().remove(0).text.unwrap(),
        )
    });
    let replacement = original.replace("p4\n", "p4 + 550\n");
    let invalid = original.replace("aTone poscil", "aBad linseg 0, aEnv, 1\naTone poscil");
    let edit = |cx: &mut VisualTestContext, text: &str| {
        cx.update(|window, cx| {
            let body = project
                .read(cx)
                .draft
                .as_ref()
                .unwrap()
                .body
                .clone()
                .unwrap();
            body.update(cx, |e, cx| e.set_value(text.to_owned(), window, cx));
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("orchestra-apply-modified").is_some());
    };
    let command = |cx: &mut VisualTestContext, command: Command<'_>| {
        cx.update(|window, cx| {
            shell.update(cx, |s, cx| {
                assert!(s.apply_project_command(command, window, cx))
            })
        });
        cx.run_until_parked();
    };
    let control_revision = u32::from(builder);
    let check = |cx: &mut VisualTestContext, revision: u32, text: &str, dirty: bool| {
        cx.update(|_, cx| {
            let history = project.read(cx).history().unwrap();
            let doc = history.document();
            assert_eq!(doc.revision(), initial + control_revision + revision);
            assert_eq!(history.dirty(), dirty);
            assert_eq!(doc.instrument_targets()[0].text.as_deref(), Some(text));
            assert!(!player.read(cx).orchestra_apply_busy());
        });
    };

    cx.run_until_parked();
    cx.dispatch_action(crate::ShowOrchestra);
    click_transport(cx, "blue-play");
    let mut at = None;
    wait_for_revision(&player, cx, initial, &mut at, 0.25);
    let run = cx.update(|_, cx| player.read(cx).orchestra_apply_run().unwrap());
    let mut wait = |cx: &mut VisualTestContext, marker: &str, minimum: f64, before: f64| {
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            drive(cx);
            let (active, elapsed, log) = cx.update(|_, cx| {
                let p = player.read(cx);
                let same_run = p
                    .orchestra_apply_run()
                    .is_some_and(|current| std::sync::Arc::ptr_eq(&current, &run));
                (p.active() && same_run, p.elapsed(), p.messages())
            });
            assert!(
                active
                    && elapsed >= at
                    && elapsed.is_some_and(|t| t < before)
                    && Instant::now() < deadline,
                "waiting for {marker} at {elapsed:?}: {log}"
            );
            at = elapsed;
            if log.contains(marker) && elapsed.unwrap() >= minimum {
                break;
            }
        }
    };

    if builder {
        wait(cx, "", 0.5, 4.);
        let center = cx.debug_bounds("bsb-stop-0").unwrap().center();
        // Bottom-right at the end of the dial, from half gain to full.
        cx.simulate_click(center + point(px(5.), px(5.)), Modifiers::default());
        cx.run_until_parked();
        check(cx, 0, &original, true);
        click_transport(cx, "orchestra-tab-code");
        assert!(cx.debug_bounds("orchestra-apply-modified").is_none());
    }
    edit(cx, &replacement);
    for (i, action) in [Command::Apply, Command::Undo, Command::Redo]
        .into_iter()
        .enumerate()
    {
        command(cx, action);
        let changed = i != 1;
        check(
            cx,
            i as u32 + 1,
            if changed { &replacement } else { &original },
            changed || builder,
        );
        assert_eq!(
            cx.debug_bounds("orchestra-apply-modified").is_some(),
            changed
        );
        let log = cx.update(|_, cx| player.read(cx).messages());
        assert!(
            !log.contains("Orchestra requested project revision"),
            "{log}"
        );
        assert!(!log.contains("applied definition"), "{log}");
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), xml);

    // Explicitly settle a broken draft. Csound rejects it, but the project
    // keeps the edit and the first attack must still use the original.
    edit(cx, &invalid);
    click_transport(cx, "orchestra-apply-audio");
    let refused = format!(
        "Orchestra project revision {} could not apply",
        initial + control_revision + 4
    );
    wait(cx, &refused, 0., 4.);
    check(cx, 4, &invalid, true);
    assert!(cx.debug_bounds("orchestra-apply-failed").is_some());
    command(cx, Command::Undo);
    check(cx, 5, &replacement, true);
    command(cx, Command::Save);
    check(cx, 5, &replacement, false);
    assert!(fs::read_to_string(&path).unwrap().contains("p4 + 550"));
    assert!(cx.debug_bounds("orchestra-apply-modified").is_some());
    wait(cx, "", 4.6, 7.);
    check(cx, 5, &replacement, false);
    assert!(cx.debug_bounds("orchestra-apply-modified").is_some());

    click_transport(cx, "orchestra-apply-audio");
    let applied = format!(
        "Orchestra project revision {} · applied definition 1",
        initial + control_revision + 5
    );
    wait(cx, &applied, 0., 7.);
    check(cx, 5, &replacement, false);
    assert!(cx.debug_bounds("orchestra-apply-audio").is_none());
    for state in [
        "orchestra-apply-modified",
        "orchestra-apply-applying",
        "orchestra-apply-failed",
        "orchestra-apply-next-play",
    ] {
        assert!(cx.debug_bounds(state).is_none(), "{state}");
    }
    // The replaceable status line may change after the receipt.
    wait(cx, "", 7.6, 30.);
    if builder {
        click_transport(cx, "orchestra-tab-interface");
        let center = cx.debug_bounds("bsb-stop-0").unwrap().center();
        cx.simulate_click(center + point(px(-5.), px(-5.)), Modifiers::default());
        cx.run_until_parked();
        check(cx, 6, &replacement, true);
        wait(cx, "", 9.1, 11.);
        command(cx, Command::Undo);
        check(cx, 7, &replacement, false);
        wait(cx, "", 10.5, 11.);
    }
    if mixer {
        use blue_data::project::MixerEdit;
        let source = cx.update(|_, cx| {
            project
                .read(cx)
                .document()
                .unwrap()
                .mixer_snapshot()
                .channels
                .remove(0)
                .id
        });
        let change = |cx: &mut VisualTestContext, edit| {
            let patch = cx.update(|_, cx| project.read(cx).document().unwrap().mixer_patch(edit));
            command(
                cx,
                Command::Operation(Box::new(ProjectOperation::Mixer(patch)), "Mixer edit"),
            );
            assert!(cx.debug_bounds("orchestra-apply-next-play").is_none());
            assert!(cx.debug_bounds("orchestra-apply-modified").is_none());
        };
        change(
            cx,
            MixerEdit::SetChannelLevel {
                target: source.clone(),
                level: -6.,
            },
        );
        check(cx, 6, &replacement, true);
        wait(cx, "", 9.5, 10.);
        change(
            cx,
            MixerEdit::SetChannelGates {
                target: source,
                muted: Some(true),
                solo: None,
            },
        );
        check(cx, 7, &replacement, true);
        wait(cx, "", 11., 11.5);
        command(cx, Command::Undo);
        check(cx, 8, &replacement, true);
        wait(cx, "", 12.5, 13.);
        command(cx, Command::Undo);
        check(cx, 9, &replacement, false);
        wait(cx, "", 14., 15.);
    }
    let stop = |cx: &mut VisualTestContext| {
        click_transport(cx, "blue-stop");
        let teardown = cx.update(|_, cx| {
            let p = player.read(cx);
            assert!(!p.active());
            assert!(p.orchestra_apply_run().is_none());
            p.generation.clone()
        });
        drop(teardown.lock().unwrap());
    };
    stop(cx);
    let held = 261.625565;
    let first = 329.627557;
    let second = 391.995436;
    check_orchestra_pcm(
        &pcm,
        &[
            (0.1, held, held + 550., if builder { 0.06 } else { 0.12 }),
            (4.1, held, held + 550., 0.12),
            (4.1, first, first + 550., 0.12),
            (7.1, held, held + 550., 0.12),
            (7.1, second + 550., second, 0.12),
        ],
    );

    if builder {
        check_orchestra_pcm(
            &pcm,
            &[
                (8.6, held, held + 550., 0.04),
                (8.6, second + 550., second, 0.04),
                (10., held, held + 550., 0.12),
                (10., second + 550., second, 0.12),
            ],
        );
    }
    if mixer {
        for (at, amplitude) in [(8.8, 0.06), (10.5, 0.), (12., 0.06), (13.5, 0.12)] {
            check_orchestra_pcm(
                &pcm,
                &[
                    (at, held, held + 550., amplitude),
                    (at, second + 550., second, amplitude),
                ],
            );
        }
    }
    let replay = dir.path().join("replay.pcm");
    capture(&shell, cx, &replay);
    click_transport(cx, "blue-play");
    let replay_revision = match voice {
        Voice::Builder => 7,
        Voice::Mixer => 9,
        Voice::Direct => 5,
    };
    wait_for_revision(
        &player,
        cx,
        initial + control_revision + replay_revision,
        &mut None,
        0.6,
    );
    check(cx, replay_revision, &replacement, false);
    assert!(cx.update(|_, cx| {
        player
            .read(cx)
            .orchestra_apply_run()
            .is_some_and(|current| !std::sync::Arc::ptr_eq(&current, &run))
    }));
    stop(cx);
    check_orchestra_pcm(&replay, &[(0.1, held + 550., held, 0.12)]);
}

fn check_orchestra_pcm(path: &std::path::Path, checks: &[(f64, f64, f64, f64)]) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    let rate = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    assert_eq!(rate, 48_000);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let frames = bytes[16..].as_chunks::<16>().0;
    for channel in [0, 8] {
        let sample =
            |frame: &[u8; 16]| f64::from_le_bytes(frame[channel..channel + 8].try_into().unwrap());
        // The managed server can capture silent blocks before Score starts.
        let origin = frames.iter().position(|f| sample(f).abs() > 1e-6).unwrap();
        for &(at, present, absent, expected) in checks {
            let start = origin + (at * rate as f64).round() as usize;
            let window = &frames[start..start + rate * 3 / 10];
            let amplitude = |hz: f64| {
                let (mut sin, mut cos) = (0_f64, 0_f64);
                for (i, frame) in window.iter().enumerate() {
                    let phase = std::f64::consts::TAU * hz * i as f64 / rate as f64;
                    let (s, c) = phase.sin_cos();
                    sin += sample(frame) * s;
                    cos += sample(frame) * c;
                }
                2. * sin.hypot(cos) / window.len() as f64
            };
            let (wanted, other) = (amplitude(present), amplitude(absent));
            assert!(
                (wanted - expected).abs() < 0.01 && other < 0.01,
                "{at}s: {present} Hz measured {wanted}, {absent} Hz measured {other}"
            );
        }
    }
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn project_audio_parks_score_and_plays_only_virtual_keys(cx: &mut TestAppContext) {
    check_gated_input(cx, FIXTURE, Some(0));
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn audition_pitch_header_sounds_and_releases_over_parked_score(cx: &mut TestAppContext) {
    check_gated_input(cx, FIXTURE, None);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared Score and paced null PCM"]
fn play_after_an_edit_that_ends_sharing_turns_project_audio_off(cx: &mut TestAppContext) {
    use blue_host::engine::ScheduledTransport::Parked;
    let (dir, _, input) = editable(FIXTURE);
    let (shell, cx) = open_input(cx, input);
    let player = capture(&shell, cx, &dir.path().join("shared.pcm"));
    cx.run_until_parked();
    click_transport(cx, "blue-audio");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !cx.update(|_, cx| {
        let status = player.read(cx).clips_status();
        status.is_some_and(|s| {
            s.input.ready() && s.state.as_ref().is_some_and(|t| t.transport == Parked)
        })
    }) {
        assert!(
            Instant::now() < deadline,
            "Project Audio did not become ready"
        );
        drive(cx);
    }
    // A second instrument on the same number is one a shared Score can't take.
    cx.update(|window, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project");
        };
        let document = project.read(cx).history().unwrap().document();
        let patch = document.arrangement_patch(blue_data::project::ArrangementEdit::Add {});
        let operation = blue_data::project::ProjectOperation::Arrangement(patch);
        shell.update(cx, |shell, cx| {
            assert!(shell.script_edit(operation, window, cx));
        });
    });
    click_transport(cx, "blue-play");
    let deadline = Instant::now() + Duration::from_secs(20);
    while !cx.update(|_, cx| {
        let player = player.read(cx);
        assert!(!player.failed, "{}", player.messages());
        player.clips_status().is_none() && player.elapsed().is_some()
    }) {
        let log = cx.update(|_, cx| player.read(cx).messages().to_string());
        assert!(Instant::now() < deadline, "no ordinary pass: {log}");
        drive(cx);
    }
    cx.update(|_, cx| {
        let log = player.read(cx).messages().to_string();
        assert!(log.contains("Project Audio was turned off"), "{log}");
    });
}

#[gpui::test]
#[ignore = "requires Blue Engine shared transport and paced null PCM"]
fn toolbar_pauses_parks_and_replays_the_same_powered_owner(cx: &mut TestAppContext) {
    use blue_host::engine::ScheduledTransport::{Parked, Paused, Playing};
    let (dir, _, input) = editable(FIXTURE);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("shared.pcm");
    let player = capture(&shell, cx, &pcm);
    cx.run_until_parked();
    let wait =
        |cx: &mut VisualTestContext, expected| {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                drive(cx);
                if let Some(observation) = cx.update(|_, cx| {
                    let p = player.read(cx);
                    assert!(
                        p.active() && Instant::now() < deadline,
                        "wanted {expected:?}, {}",
                        p.messages()
                    );
                    let s = p.clips_status()?;
                    let t = s.state.as_ref()?;
                    (s.input.ready() && !p.transport_pending() && t.transport == expected)
                        .then_some((s.run, t.run_token, t.beat))
                }) {
                    return observation;
                }
            }
        };
    click_transport(cx, "blue-audio");
    let (owner, _, _) = wait(cx, Parked);
    click_transport(cx, "blue-play");
    let (first, token, _) = wait(cx, Playing);
    assert_eq!(first, owner);
    for _ in 0..10 {
        drive(cx);
    }
    click_transport(cx, "blue-play");
    let paused = wait(cx, Paused);
    for _ in 0..15 {
        drive(cx);
    }
    assert_eq!(wait(cx, Paused), paused);
    click_transport(cx, "blue-play");
    assert_eq!(wait(cx, Playing).1, token);
    click_transport(cx, "blue-stop");
    assert_eq!(wait(cx, Parked).0, owner);
    click_transport(cx, "blue-play");
    let replay = wait(cx, Playing);
    assert_eq!(replay.0, owner);
    assert_ne!(replay.1, token);
    click_transport(cx, "blue-play");
    assert_eq!(wait(cx, Paused).1, replay.1);
    cx.simulate_keystrokes("f9");
    assert_eq!(wait(cx, Playing).1, replay.1);
    cx.simulate_keystrokes("f9");
    assert_eq!(wait(cx, Parked).0, owner);
    cx.simulate_keystrokes("f9");
    let via_f9 = wait(cx, Playing);
    assert_eq!(via_f9.0, owner);
    assert_ne!(via_f9.1, replay.1);
    click_transport(cx, "blue-stop");
    assert_eq!(wait(cx, Parked).0, owner);
    // Play after an edit compiles the project again and leaves Project Audio on.
    cx.update(|window, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project");
        };
        let document = project.read(cx).history().unwrap().document();
        let points = vec![blue_data::time::TempoPoint {
            beat: 0.,
            bpm: 90.,
            curve: blue_data::time::Curve::Constant,
        }];
        let edit = blue_data::project::ScoreTimingEdit::ReplaceTempo { points };
        let patch = document.score_timing_patch(edit);
        let operation = blue_data::project::ProjectOperation::ScoreTiming(patch);
        shell.update(cx, |shell, cx| {
            assert!(shell.script_edit(operation, window, cx));
        });
    });
    click_transport(cx, "blue-play");
    let (again, _, _) = wait(cx, Playing);
    assert_ne!(again, owner);
    cx.update(|_, cx| {
        let status = player.read(cx).clips_status().unwrap();
        assert!(status.powered && status.state.as_ref().unwrap().score_participating);
    });
    click_transport(cx, "blue-audio");
    assert_eq!(&fs::read(pcm).unwrap()[..8], b"BLUEMAST");
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn project_audio_keyboard_plays_overlapping_notes_after_the_mixer_tail(cx: &mut TestAppContext) {
    use gpui_kit::{KeyDownEvent, KeyUpEvent, Keystroke, Modifiers};

    let mixer = include_str!("../../../../../../rust/fixtures/automation-gain.blue")
        .split_once("<mixer>")
        .unwrap()
        .1
        .split_once("</mixer>")
        .unwrap()
        .0
        .replace("<name>1</name>", "<name>2</name>")
        .replace(
            "<extraRenderTime>0</extraRenderTime>",
            "<extraRenderTime>1.125</extraRenderTime>",
        );
    let xml = FIXTURE
        .replace(
            "</arrangement>",
            r#"<instrumentAssignment arrangementId="2" isEnabled="true">
              <instrument type="blue.orchestra.GenericInstrument">
                <name>Second voice</name>
                <instrumentText>#ifdef BLUE_LIVE
aTone poscil p5, p4
#else
aTone = 0
#endif
blueMixerOut aTone, aTone</instrumentText>
              </instrument>
            </instrumentAssignment></arrangement>"#,
        )
        .replace("<score>", &format!("<mixer>{mixer}</mixer><score>"))
        .replace("</blueData>", "<midiInputProcessor><keyMapping>TUNING_CPS</keyMapping><velMapping>CONSTANT</velMapping><ampConstant>0.12</ampConstant></midiInputProcessor></blueData>");
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("live-keyboard.pcm");
    let player = capture(&shell, cx, &pcm);
    cx.update(|window, cx| {
        window.activate_window();
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project");
        };
        let project = project.clone();
        let id = project.read(cx).instruments()[1].id.clone();
        project.update(cx, |project, cx| {
            project.accept_selection(&crate::project::Target::Instrument(id), window, cx);
        });
    });
    cx.dispatch_action(crate::ShowVirtualKeyboard);
    cx.run_until_parked();
    click_transport(cx, "blue-audio");

    let deadline = Instant::now() + Duration::from_secs(12);
    while !cx.update(|_, cx| {
        let player = player.read(cx);
        assert!(player.active(), "{}", player.messages());
        player.clips_status().is_some_and(|s| s.input.ready())
    }) {
        assert!(
            Instant::now() < deadline,
            "Project Audio did not become ready"
        );
        drive(cx);
    }

    let wait_and_measure = |cx: &mut VisualTestContext| {
        let deadline = Instant::now() + Duration::from_millis(330);
        while Instant::now() < deadline {
            drive(cx);
        }
        let bytes = fs::read(&pcm).unwrap();
        let frames = bytes[16..].as_chunks::<16>().0;
        let samples = &frames[frames.len() - 8192..];
        [261.625565, 293.664768].map(|hz| {
            let (sine, cosine) = samples.iter().enumerate().fold((0., 0.), |(s, c), (i, f)| {
                let value = f64::from_le_bytes(f[..8].try_into().unwrap());
                let phase = std::f64::consts::TAU * hz * i as f64 / 48_000.;
                (s + value * phase.sin(), c + value * phase.cos())
            });
            2. * sine.hypot(cosine) / samples.len() as f64
        })
    };
    let key = |name: &str| Keystroke {
        key: name.into(),
        ..Default::default()
    };
    // Focus the piano with a click. Idle for longer than the old .125 s
    // helper lifetime before starting the measured computer-key presses.
    let piano = cx.debug_bounds("virtual-keyboard-piano").unwrap();
    cx.simulate_click(piano.center(), Modifiers::default());
    assert!(wait_and_measure(cx).iter().all(|&level| level < 0.005));
    let press = |cx: &mut VisualTestContext, name| {
        cx.simulate_event(KeyDownEvent {
            keystroke: key(name),
            is_held: false,
            prefer_character_input: false,
        })
    };
    let release = |cx: &mut VisualTestContext, name| {
        cx.simulate_event(KeyUpEvent {
            keystroke: key(name),
        });
    };
    press(cx, "z");
    let first = wait_and_measure(cx);
    press(cx, "x");
    let both = wait_and_measure(cx);
    release(cx, "z");
    let second = wait_and_measure(cx);
    release(cx, "x");
    let released = wait_and_measure(cx);
    click_transport(cx, "blue-audio");

    assert!(first[0] > 0.04 && first[1] < 0.005, "{first:?}");
    assert!(both.iter().all(|&level| level > 0.04), "{both:?}");
    assert!(second[0] < 0.005 && second[1] > 0.04, "{second:?}");
    assert!(released.iter().all(|&level| level < 0.005), "{released:?}");
}

fn check_gated_input(cx: &mut TestAppContext, fixture: &str, focus: Option<usize>) {
    let audition = focus.is_none();
    use gpui_kit::{Modifiers, MouseButton};
    let xml=fixture.replace("aEnv linseg 0, 0.005, 1, p3 - 0.010, 1, 0.005, 0\naTone poscil aEnv * p5, p4","aTone poscil p5, p4").replace("</blueData>","<midiInputProcessor><keyMapping>TUNING_CPS</keyMapping><velMapping>CONSTANT</velMapping><ampConstant>0.12</ampConstant></midiInputProcessor></blueData>");
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("input.pcm");
    let player = capture(&shell, cx, &pcm);
    if audition {
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        let bounds = cx.debug_bounds("timeline-block-0-0-0").unwrap();
        cx.simulate_click(
            gpui::point(bounds.left() + gpui::px(24.), bounds.center().y),
            Modifiers::default(),
        );
        cx.run_until_parked();
        cx.update(|_, cx| assert!(shell.read(cx).can_audition(cx)));
        cx.dispatch_action(crate::ShowScoreEditor);
    } else {
        cx.update(|window, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!("expected editable project");
            };
            let project = project.clone();
            let id = project.read(cx).instruments()[focus.unwrap()].id.clone();
            project.update(cx, |project, cx| {
                project.accept_selection(&crate::project::Target::Instrument(id), window, cx);
            });
        });
        cx.dispatch_action(crate::ShowVirtualKeyboard);
    }
    cx.run_until_parked();
    click_transport(cx, "blue-audio");
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        drive(cx);
        let ready = cx.update(|_, cx| {
            let player = player.read(cx);
            assert!(player.active(), "{}", player.messages());
            player.clips_status().is_some_and(|s| s.input.ready())
        });
        if ready {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Project Audio did not become ready."
        );
    }
    let bounds = cx
        .debug_bounds(if audition {
            "piano-roll-pitch-header"
        } else {
            "virtual-keyboard-piano"
        })
        .unwrap();
    let point = bounds.center();
    let wait = |cx: &mut VisualTestContext| {
        let stop = Instant::now() + Duration::from_millis(300);
        while Instant::now() < stop {
            drive(cx);
        }
    };
    wait(cx);
    cx.simulate_mouse_down(point, MouseButton::Left, Modifiers::default());
    wait(cx);
    cx.simulate_mouse_up(point, MouseButton::Left, Modifiers::default());
    wait(cx);
    cx.update(|_, cx| assert!(player.read(cx).active(), "{}", player.read(cx).messages()));
    click_transport(cx, "blue-audio");
    let data = fs::read(pcm).unwrap();
    let samples = data[16..]
        .as_chunks::<16>()
        .0
        .iter()
        .map(|s| f64::from_le_bytes(s[..8].try_into().unwrap()).abs())
        .collect::<Vec<_>>();
    assert!(samples.len() > 30000);
    assert!(samples[..7000].iter().all(|v| *v < 1e-6));
    assert!(samples.iter().filter(|v| **v > 0.05).count() > 3000);
    assert!(samples[samples.len() - 6000..].iter().all(|v| *v < 1e-6));
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn project_audio_plays_an_enabled_live_cell_and_panics_repeat(cx: &mut TestAppContext) {
    let live = r#"<liveData><commandLineEnabled>false</commandLineEnabled><commandLineOverride>false</commandLineOverride><tempo>120</tempo><repeat>1</repeat><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="tone"><enabled>true</enabled><soundObject type="blue.soundObject.GenericScore"><name>Tone</name><startTime type="BEATS"><csoundBeats>0</csoundBeats></startTime><subjectiveDuration type="BEATS"><csoundBeats>1</csoundBeats></subjectiveDuration><timeBehavior>0</timeBehavior><score>i1 0 0.3 440 0.15</score></soundObject></liveObject></bin></liveObjectBins></liveData></blueData>"#;
    let (dir, _, input) = editable(&FIXTURE.replace("</blueData>", live));
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("live.pcm");
    let player = capture(&shell, cx, &pcm);
    cx.dispatch_action(crate::ShowBlueLive);
    cx.run_until_parked();
    click_transport(cx, "blue-audio");
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        drive(cx);
        if cx.update(|_, cx| {
            let player = player.read(cx);
            assert!(player.active(), "{}", player.messages());
            player.clips_status().is_some_and(|s| s.input.ready())
        }) {
            break;
        }
        assert!(Instant::now() < deadline);
    }
    let wait = |cx: &mut VisualTestContext, millis| {
        let stop = Instant::now() + Duration::from_millis(millis);
        while Instant::now() < stop {
            drive(cx);
        }
    };
    wait(cx, 200);
    click_transport(cx, "blue-live-trigger");
    wait(cx, 350);
    // The project has no saved preference, so this first click both saves it
    // on the powered run and arms.
    let repeating = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let live = shell.read(cx).blue_live.as_ref().expect("Blue Live");
            live.read(cx).repeat_active()
        })
    };
    assert!(!repeating(cx));
    click_transport(cx, "blue-live-repeat");
    wait(cx, 1400);
    assert!(repeating(cx));
    click_transport(cx, "blue-notes-off");
    wait(cx, 850);
    let owner = cx.update(|_, cx| player.read(cx).clips_status().unwrap().run);
    click_transport(cx, "blue-play");
    wait(cx, 500);
    click_transport(cx, "blue-notes-off");
    wait(cx, 350);
    cx.update(|_, cx| {
        let player = player.read(cx);
        let s = player.clips_status().expect("Power survives Score join");
        assert_eq!(s.run, owner);
        assert!(s.input.ready());
        assert!(
            s.state.as_ref().unwrap().score_participating,
            "{}",
            player.messages()
        );
    });
    click_transport(cx, "blue-audio");
    let data = fs::read(pcm).unwrap();
    let samples = data[16..]
        .as_chunks::<16>()
        .0
        .iter()
        .map(|s| f64::from_le_bytes(s[..8].try_into().unwrap()).abs())
        .collect::<Vec<_>>();
    assert!(samples.len() > 80000);
    assert!(samples[..4000].iter().all(|v| *v < 1e-6));
    assert!(samples.iter().filter(|v| **v > 0.05).count() > 7500);
    // Short Live notes, apart from the long Score note: the manual trigger and
    // at least two repeat beats.
    let mut onsets = 0;
    let mut silent = usize::MAX;
    for sample in &samples {
        if *sample > 0.05 {
            onsets += usize::from(silent > 4000);
            silent = 0;
        } else {
            silent = silent.saturating_add(1);
        }
    }
    assert!(onsets >= 4, "{onsets} onsets");
    // Repeat releases into silence, then the long Score note survives
    // the second input panic in the same captured process.
    let first = samples.iter().position(|v| *v > 0.05).unwrap();
    assert!(
        samples[first..]
            .split(|v| *v >= 1e-6)
            .any(|gap| gap.len() >= 18000)
    );
    assert!(samples[samples.len() - 7000..].iter().any(|v| *v > 0.01));
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn project_audio_applies_live_bsb_and_mixer_edits_while_powered(cx: &mut TestAppContext) {
    use blue_data::project::{ArrangementEdit, BsbEdit, MixerEdit, ProjectOperation};
    use gpui_kit::{KeyDownEvent, KeyUpEvent, Keystroke, Modifiers};

    let xml = include_str!("../../../../../../rust/fixtures/scheduled-parameter-mixer.blue")
        .replace(
            "aEnv linseg 0, 0.005, 1, p3 - 0.010, 1, 0.005, 0\naTone poscil aEnv * p5 * &lt;gain&gt;, p4",
            "aTone poscil p5 * &lt;gain&gt;, p4",
        )
        .replace(
            "</score>",
            r#"<trackLayerGroup name="Tracks" uniqueId="tg">
                <tracks><track name="Track Voice" uniqueId="t1">
                    <instrument type="blue.orchestra.GenericInstrument" enabled="true">
                        <instrumentText>aZero init 0
blueMixerOut aZero, aZero</instrumentText>
                    </instrument>
                </track></tracks>
            </trackLayerGroup></score>"#,
        )
        .replace(
            "</blueData>",
            "<midiInputProcessor><keyMapping>TUNING_CPS</keyMapping><velMapping>CONSTANT</velMapping><ampConstant>0.2</ampConstant></midiInputProcessor></blueData>",
        );
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("live-controls.pcm");
    let player = capture(&shell, cx, &pcm);
    let (project, owner, source_channel) = cx.update(|window, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project");
        };
        let project = project.clone();
        let owner = project.read(cx).instruments()[0].id.clone();
        let source_channel = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .mixer_snapshot()
            .channels
            .into_iter()
            .find(|c| c.name == "1")
            .unwrap()
            .id;
        project.update(cx, |project, cx| {
            project.accept_selection(
                &crate::project::Target::Instrument(owner.clone()),
                window,
                cx,
            );
        });
        (project, owner, source_channel)
    });
    cx.dispatch_action(crate::ShowVirtualKeyboard);
    cx.run_until_parked();
    click_transport(cx, "blue-audio");

    let deadline = Instant::now() + Duration::from_secs(12);
    while !cx.update(|_, cx| {
        let player = player.read(cx);
        assert!(player.active(), "{}", player.messages());
        player.clips_status().is_some_and(|s| s.input.ready())
    }) {
        assert!(
            Instant::now() < deadline,
            "Project Audio did not become ready"
        );
        drive(cx);
    }
    let run = cx.update(|_, cx| player.read(cx).clips_status().unwrap().run);

    let wait_and_measure = |cx: &mut VisualTestContext| {
        let deadline = Instant::now() + Duration::from_millis(330);
        while Instant::now() < deadline {
            drive(cx);
        }
        let bytes = fs::read(&pcm).unwrap();
        let frames = bytes[16..].as_chunks::<16>().0;
        let samples = &frames[frames.len() - 8192..];
        let hz = 261.625565;
        let (sine, cosine) = samples.iter().enumerate().fold((0., 0.), |(s, c), (i, f)| {
            let value = f64::from_le_bytes(f[..8].try_into().unwrap());
            let phase = std::f64::consts::TAU * hz * i as f64 / 48_000.;
            (s + value * phase.sin(), c + value * phase.cos())
        });
        2. * sine.hypot(cosine) / samples.len() as f64
    };
    let apply = |cx: &mut VisualTestContext, op: ProjectOperation| {
        let ok = cx.update(|window, cx| {
            shell.update(cx, |s, cx| {
                s.apply_project_command(Command::Operation(Box::new(op), "live edit"), window, cx)
            })
        });
        assert!(ok);
        drive(cx);
    };
    let piano = cx.debug_bounds("virtual-keyboard-piano").unwrap();
    cx.simulate_click(piano.center(), Modifiers::default());
    assert!(wait_and_measure(cx) < 0.005);

    cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke {
            key: "z".into(),
            ..Default::default()
        },
        is_held: false,
        prefer_character_input: false,
    });
    let initial = wait_and_measure(cx);
    assert!(initial > 0.02, "initial={initial}");

    let bsb_op = cx.update(|_, cx| {
        let doc = project.read(cx).history().unwrap().document();
        ProjectOperation::Arrangement(doc.arrangement_patch(ArrangementEdit::Bsb {
            target: owner,
            edit: BsbEdit::SetValue {
                widget: "voice-knob".into(),
                value: 0.15,
            },
        }))
    });
    apply(cx, bsb_op);
    let after_bsb = wait_and_measure(cx);
    assert!(
        after_bsb > 0.003 && after_bsb < initial * 0.5,
        "initial={initial} after_bsb={after_bsb}"
    );

    let fader_op = cx.update(|_, cx| {
        let doc = project.read(cx).history().unwrap().document();
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelLevel {
            target: source_channel.clone(),
            level: -15.0,
        }))
    });
    apply(cx, fader_op);
    let after_fader = wait_and_measure(cx);
    assert!(
        after_fader > 0.0005 && after_fader < after_bsb * 0.5,
        "after_bsb={after_bsb} after_fader={after_fader}"
    );

    let mute_op = cx.update(|_, cx| {
        let doc = project.read(cx).history().unwrap().document();
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelGates {
            target: source_channel.clone(),
            muted: Some(true),
            solo: Some(false),
        }))
    });
    apply(cx, mute_op);
    let after_mute = wait_and_measure(cx);
    assert!(after_mute < 0.0005, "after_mute={after_mute}");

    let unmute_op = cx.update(|_, cx| {
        let doc = project.read(cx).history().unwrap().document();
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelGates {
            target: source_channel,
            muted: Some(false),
            solo: Some(false),
        }))
    });
    apply(cx, unmute_op);
    let after_unmute = wait_and_measure(cx);
    assert!(after_unmute > 0.0005, "after_unmute={after_unmute}");

    cx.update(|_, cx| {
        let player = player.read(cx);
        let status = player.clips_status().expect("Project Audio stays active");
        assert_eq!(status.run, run);
        assert!(status.input.ready());
        let _ = project.read(cx);
    });

    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke {
            key: "z".into(),
            ..Default::default()
        },
    });
    let released = wait_and_measure(cx);
    assert!(released < 0.0005, "released={released}");
    click_transport(cx, "blue-audio");
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn project_audio_plays_focused_named_orchestra_and_track_instruments_when_powered(
    cx: &mut TestAppContext,
) {
    use gpui_kit::{KeyDownEvent, KeyUpEvent, Keystroke, Modifiers};

    let xml = FIXTURE
        .replace(
            "aEnv linseg 0, 0.005, 1, p3 - 0.010, 1, 0.005, 0\naTone poscil aEnv * p5, p4",
            "aTone poscil p5, p4",
        )
        .replace(
            "</arrangement>",
            r#"<instrumentAssignment arrangementId="Lead" isEnabled="true">
                <instrument type="blue.orchestra.GenericInstrument">
                    <name>Lead</name>
                    <instrumentText>aTone poscil p5, p4
outs aTone, aTone</instrumentText>
                </instrument>
            </instrumentAssignment></arrangement>"#,
        )
        .replace(
            "</score>",
            r#"<trackLayerGroup name="Tracks" uniqueId="tg">
                <tracks><track name="T1" uniqueId="t1">
                    <instrument type="blue.orchestra.GenericInstrument" enabled="true">
                        <instrumentText>aTone poscil p5, p4
outs aTone, aTone</instrumentText>
                    </instrument>
                </track></tracks>
            </trackLayerGroup></score>"#,
        )
        .replace(
            "</blueData>",
            "<midiInputProcessor><keyMapping>TUNING_CPS</keyMapping><velMapping>CONSTANT</velMapping><ampConstant>0.12</ampConstant></midiInputProcessor></blueData>",
        );
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("named-and-track.pcm");
    let player = capture(&shell, cx, &pcm);
    let (project, lead_id, track_key) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project");
        };
        let project = project.clone();
        let lead_id = project
            .read(cx)
            .instruments()
            .iter()
            .find(|row| row.arrangement_id == "Lead")
            .unwrap()
            .id
            .clone();
        let track_key = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
            .into_iter()
            .flat_map(|group| group.layers)
            .find(|layer| layer.name == "T1")
            .unwrap()
            .key;
        (project, lead_id, track_key)
    });
    cx.dispatch_action(crate::ShowVirtualKeyboard);
    cx.run_until_parked();
    click_transport(cx, "blue-audio");

    let deadline = Instant::now() + Duration::from_secs(12);
    while !cx.update(|_, cx| {
        let player = player.read(cx);
        assert!(player.active(), "{}", player.messages());
        player.clips_status().is_some_and(|s| s.input.ready())
    }) {
        assert!(
            Instant::now() < deadline,
            "Project Audio did not become ready"
        );
        drive(cx);
    }
    let run = cx.update(|_, cx| player.read(cx).clips_status().unwrap().run);

    let wait_and_measure = |cx: &mut VisualTestContext| {
        let deadline = Instant::now() + Duration::from_millis(330);
        while Instant::now() < deadline {
            drive(cx);
        }
        let bytes = fs::read(&pcm).unwrap();
        let frames = bytes[16..].as_chunks::<16>().0;
        let samples = &frames[frames.len() - 8192..];
        let hz = 261.625565;
        let (sine, cosine) = samples.iter().enumerate().fold((0., 0.), |(s, c), (i, f)| {
            let value = f64::from_le_bytes(f[..8].try_into().unwrap());
            let phase = std::f64::consts::TAU * hz * i as f64 / 48_000.;
            (s + value * phase.sin(), c + value * phase.cos())
        });
        2. * sine.hypot(cosine) / samples.len() as f64
    };
    let piano = cx.debug_bounds("virtual-keyboard-piano").unwrap();
    for (label, is_track) in [("Lead", false), ("T1", true)] {
        cx.update(|window, cx| {
            project.update(cx, |project, cx| {
                if is_track {
                    project.midi_routing.focus(
                        crate::engine::input::routing::FocusedTarget::Track(track_key.clone()),
                    );
                    cx.notify();
                } else {
                    project.accept_selection(
                        &crate::project::Target::Instrument(lead_id.clone()),
                        window,
                        cx,
                    );
                }
            });
        });
        cx.simulate_click(piano.center(), Modifiers::default());
        assert!(wait_and_measure(cx) < 0.005);
        cx.simulate_event(KeyDownEvent {
            keystroke: Keystroke {
                key: "z".into(),
                ..Default::default()
            },
            is_held: false,
            prefer_character_input: false,
        });
        let active = wait_and_measure(cx);
        assert!(active > 0.04, "target={label} active={active}");
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke {
                key: "z".into(),
                ..Default::default()
            },
        });
        let released = wait_and_measure(cx);
        assert!(released < 0.005, "target={label} released={released}");
    }
    cx.update(|_, cx| {
        assert_eq!(player.read(cx).clips_status().unwrap().run, run);
    });
    click_transport(cx, "blue-audio");
}
