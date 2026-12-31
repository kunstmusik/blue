//! A whole project in the launcher on a running engine: two instruments, an
//! effect and a Send, with controls moved on the sounding loop. Measured in PCM.
mod session;
use super::{blue_x7, capture, click_transport, control_edits, drive, editable, open_input};
use crate::{
    engine::{
        LauncherChange, LauncherCommand, Player,
        input::{MidiTarget, routing::FocusedTarget},
    },
    workbench::{Command, Playback, Workbench},
};
use blue_data::project::{
    ArrangementEdit, BlueX7Edit, BsbEdit, ClipMode, ClipsEdit, ClipsSlot, MixerEdit,
    ProjectDocument, ProjectOperation,
};
use blue_host::engine::{ClipEntry, ClipGrid, ClipResultCode, ClipSource, ScheduledTransport};
use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

const FIXTURE: &str =
    include_str!("../../../../../../rust/crates/blue-host/tests/fixtures/clips-launcher.blue");

/// Instrument 1 has a knob and sounds 220 Hz on the First Track, over a long
/// line of 440 Hz Score notes. The Second Track has its own instrument at 880 Hz, dry
/// and through a Send to a bus whose effect halves it.
fn study(score_notes: usize) -> String {
    let score: String = (0..score_notes)
        .map(|beat| format!("i1 {beat} 1 440 0.12\n"))
        .collect();
    let start = FIXTURE.find("<arrangement>").unwrap();
    let end = FIXTURE.find("<score>").unwrap();
    let graph = r#"<arrangement><instrumentAssignment arrangementId="1" isEnabled="true">
      <instrument type="blue.orchestra.BlueSynthBuilder" editEnabled="false"><name>Knob</name>
        <instrumentText>aTone poscil p5 * &lt;gain&gt;, p4
blueMixerOut aTone, aTone</instrumentText>
        <graphicInterface editEnabled="false">
          <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" uniqueId="gain-control" version="2">
              <objectName>gain</objectName><x>10</x><y>10</y><minimum>0</minimum><maximum>1</maximum>
              <value>1</value><automationAllowed>true</automationAllowed>
            </bsbObject>
          </bsbObject>
        </graphicInterface>
        <parameterList><parameter name="gain" uniqueId="gain" min="0" max="1" value="1" bdresolution="-1"/></parameterList>
      </instrument>
    </instrumentAssignment></arrangement>
  <mixer><enabled>true</enabled><extraRenderTime>0</extraRenderTime>
    <channelList list="channels">
      <channel><name>1</name><outChannel>Master</outChannel><level>0</level></channel>
      <channel association="second"><name>Second</name><outChannel>Master</outChannel><level>0</level>
        <effectsChain bin="post"><send><sendChannel>Room</sendChannel><level>1</level><enabled>true</enabled></send></effectsChain>
      </channel>
    </channelList>
    <channelList list="subChannels">
      <channel><name>Room</name><outChannel>Master</outChannel><level>0</level>
        <effectsChain bin="pre"><effect><name>Half</name><enabled>true</enabled><numIns>2</numIns><numOuts>2</numOuts>
          <code>aout1 = ain1 * 0.5
aout2 = ain2 * 0.5</code></effect></effectsChain>
      </channel>
    </channelList>
    <channel><name>Master</name><outChannel>Master</outChannel><level>0</level></channel>
  </mixer>
  "#;
    let xml = format!("{}{graph}{}", &FIXTURE[..start], &FIXTURE[end..]).replace(
        r#"<track name="Second" uniqueId="second"/>"#,
        r#"<track name="Second" uniqueId="second"><instrument type="blue.orchestra.GenericInstrument" enabled="true">
          <name>Track voice</name><instrumentText>aTone poscil p5, p4 * 2
blueMixerOut aTone, aTone</instrumentText></instrument></track>"#,
    );
    if score.is_empty() {
        // An empty layer to hold the curve.
        return xml.replace(
            "<score>\n    <trackLayerGroup",
            r#"<score><soundObject type="blue.soundObject.PolyObject"><startTime>0</startTime>
              <subjectiveDuration>8</subjectiveDuration><timeBehavior>2</timeBehavior>
              <soundLayer name="Curves"/></soundObject><trackLayerGroup"#,
        );
    }
    xml.replace(
        r#"<track name="First" uniqueId="first"/>"#,
        &format!(
            r#"<track name="First" uniqueId="first"><soundObject type="blue.soundObject.GenericScore">
          <startTime>0</startTime><subjectiveDuration>64</subjectiveDuration><timeBehavior>2</timeBehavior>
          <score>{score}</score></soundObject></track>"#
        ),
    )
}

fn apply(
    shell: &Entity<Workbench>,
    cx: &mut VisualTestContext,
    step: impl FnOnce(&ProjectDocument) -> Command<'static>,
) {
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!("expected editable project")
            };
            let project = project.clone();
            let command = step(project.read(cx).history().unwrap().document());
            assert!(shell.apply_project_command(command, window, cx));
        })
    });
    cx.run_until_parked();
}

fn command(
    shell: &Entity<Workbench>,
    player: &Entity<Player>,
    cx: &mut VisualTestContext,
    command: LauncherCommand,
) {
    cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project")
        };
        let document = project.read(cx).history().unwrap().document().clone();
        player.update(cx, |player, _| {
            let run = player.clips_status().unwrap().run;
            player.command_clips_for(&document, run, command).unwrap();
        })
    });
}

fn launch() -> LauncherCommand {
    LauncherCommand::Scene {
        changes: ["low", "high"]
            .map(|clip| LauncherChange::Play {
                clip_id: clip.into(),
                entry: ClipEntry::FromStart,
            })
            .into(),
        grid: ClipGrid::Immediate,
    }
}

/// Drive until both Tracks report `clips` sounding bins, then let it settle.
pub(in crate::workbench) fn settle(
    player: &Entity<Player>,
    cx: &mut VisualTestContext,
    clips: usize,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        drive(cx);
        let ready = cx.update(|_, cx| {
            let player = player.read(cx);
            assert!(player.active() && !player.failed, "{}", player.messages());
            player.clips_status().is_some_and(|status| {
                !player.transport_pending()
                    && status.state.as_ref().is_some_and(|state| {
                        state.transport == ScheduledTransport::Playing
                            && state
                                .tracks
                                .iter()
                                .filter(|t| matches!(t.source, ClipSource::Clip(_)))
                                .count()
                                == clips
                    })
            })
        });
        if ready {
            break;
        }
        assert!(Instant::now() < deadline, "waiting for {clips} clips");
    }
}

/// Levels of 220 and 880 Hz in a quarter second of what sounds now, and its peak.
fn levels(cx: &mut VisualTestContext, path: &Path) -> [f64; 3] {
    let wait = |cx: &mut VisualTestContext, millis| {
        let stop = Instant::now() + Duration::from_millis(millis);
        while Instant::now() < stop {
            drive(cx);
        }
    };
    wait(cx, 300);
    let first = fs::metadata(path).unwrap().len() as usize;
    wait(cx, 600);
    let data = fs::read(path).unwrap();
    let rate = f64::from(u32::from_le_bytes(data[8..12].try_into().unwrap()));
    let first = (first - 16) / 16;
    let window: Vec<_> = data[16..].as_chunks::<16>().0[first..first + (rate / 4.) as usize]
        .iter()
        .map(|frame| f64::from_le_bytes(frame[..8].try_into().unwrap()))
        .collect();
    let [low, high] = [220., 880.].map(|hz| {
        let (s, c) = window.iter().enumerate().fold((0., 0.), |(s, c), (i, v)| {
            let phase = std::f64::consts::TAU * hz * i as f64 / rate;
            (s + v * phase.sin(), c + v * phase.cos())
        });
        2. * f64::hypot(s, c) / window.len() as f64
    });
    let peak = window.iter().fold(0f64, |peak, v| peak.max(v.abs()));
    [low, high, peak]
}

fn near(measured: f64, expected: f64, what: &str) {
    assert!(
        (measured - expected).abs() < 0.006,
        "{what}: expected {expected}, got {measured}"
    );
}

fn dry_score_and_clips() -> String {
    let notes: String = (0..64)
        .map(|beat| format!("i1 {beat} 1 440 0.12\n"))
        .collect();
    dry_score_with_clips(&notes)
}

pub(in crate::workbench) fn dry_score_with_clips(notes: &str) -> String {
    // One 15-second note per Track, with no repeat during the measurements.
    let mixer = include_str!("../../../../../../rust/fixtures/automation-gain.blue")
        .split_once("<mixer>")
        .unwrap()
        .1
        .split_once("</mixer>")
        .unwrap()
        .0;
    let xml = FIXTURE
        .replace("outs aTone, aTone", "blueMixerOut aTone, aTone")
        .replace(
            "</arrangement>",
            &format!(r#"</arrangement><mixer panningEnabled="false">{mixer}</mixer>"#),
        )
        .replace(
            "<subjectiveDuration>4</subjectiveDuration>",
            "<subjectiveDuration>64</subjectiveDuration>",
        )
        .replace("i1 0 3.9", "i1 0 60")
        .replace("60 440", "60 880");
    xml.replace(
        r#"<track name="First" uniqueId="first"/>"#,
        &format!(r#"<track name="First" uniqueId="first"><soundObject type="blue.soundObject.GenericScore">
          <startTime>0</startTime><subjectiveDuration>64</subjectiveDuration><timeBehavior>2</timeBehavior>
          <score>{notes}</score></soundObject></track>"#),
    )
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing and paced null PCM"]
fn score_first_joins_a_clip_after_a_send_and_returns_without_restarting(cx: &mut TestAppContext) {
    use blue_data::project::MixerTap;
    let (dir, _, input) = editable(&dry_score_and_clips());
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("score-first.pcm");
    let player = capture(&shell, cx, &pcm);
    click_transport(cx, "blue-play");
    settle(&player, cx, 0);
    let pass = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let player = player.read(cx);
            let status = player.clips_status().expect("shared Score");
            let state = status.state.as_ref().unwrap();
            assert!(state.score_participating && !status.powered);
            (status.run, state.run_token, state.beat)
        })
    };
    let (run, token, mut beat) = pass(cx);
    let mut check = |cx: &mut VisualTestContext, gain: f64, joined: bool| {
        let [low, high, _] = levels(cx, &pcm);
        let expected = gain * 0.12 * 10_f64.powf(-6. / 20.);
        near(low, 0., "unlaunched Clip");
        near(
            high,
            if joined { expected } else { 0. },
            "Second Track Clip",
        );
        let (rate, samples) = captured(&pcm);
        let mut tones = samples
            .rchunks_exact((rate / 20.) as usize)
            .take(6)
            .map(|w| amplitude(w, rate, 440.))
            .collect::<Vec<_>>();
        tones.sort_by(f64::total_cmp);
        near(tones[3], expected, "continuing First Track Score");
        let (now, current, next) = pass(cx);
        assert_eq!((now, current), (run, token));
        assert!(next > beat, "Score clock {beat} to {next}");
        beat = next;
    };
    check(cx, 1., false);
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSubchannel {})).into()
    });
    apply(&shell, cx, |doc| {
        let strips = doc.mixer_snapshot().channels;
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSend {
            channel: strips[0].id.clone(),
            tap: MixerTap::Post,
            destination: strips[1].id.clone(),
        }))
        .into()
    });
    check(cx, 2., false);
    let track = cx.update(|_, cx| {
        player
            .read(cx)
            .clips_status()
            .unwrap()
            .bindings
            .iter()
            .find(|b| b.clip_id == "high")
            .unwrap()
            .track_key
    });
    command(
        &shell,
        &player,
        cx,
        LauncherCommand::Scene {
            changes: vec![LauncherChange::Play {
                clip_id: "high".into(),
                entry: ClipEntry::FromStart,
            }],
            grid: ClipGrid::Immediate,
        },
    );
    settle(&player, cx, 1);
    check(cx, 2., true);
    apply(&shell, cx, |_| Command::Undo);
    check(cx, 1., true);
    apply(&shell, cx, |_| Command::Redo);
    check(cx, 2., true);
    command(
        &shell,
        &player,
        cx,
        LauncherCommand::Return(vec![track], ClipGrid::Immediate),
    );
    settle(&player, cx, 0);
    check(cx, 2., false);
    stop(&shell, &player, cx);
    cx.update(|_, cx| assert!(!player.read(cx).active()));
}

#[gpui::test]
#[ignore = "requires Blue Engine and paced null PCM"]
fn score_first_refused_graph_keeps_the_prepared_score_and_fader(cx: &mut TestAppContext) {
    check_prepared_score_fallback(cx, &dry_score_and_clips(), true);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing and paced null PCM"]
fn score_first_over_track_limit_keeps_the_prepared_score_and_fader(cx: &mut TestAppContext) {
    // Keep the original two sounding Tracks and the dry source and Master.
    // Silent Tracks count toward the negotiated limit without adding voices.
    let extra: String = (3..=129)
        .map(|n| format!(r#"<track name="Extra {n}" uniqueId="extra-{n}"/>"#))
        .collect();
    let xml = dry_score_and_clips().replacen("</tracks>", &format!("{extra}</tracks>"), 1);
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(&xml, "capacity.blue", "capacity");
    assert!(loaded.ok, "{loaded:?}");
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    assert_eq!(score.tracks.len(), 129);
    assert!(!score.events.is_empty());
    let ordinary = doc.to_realtime_engine_plan().unwrap();
    assert!(ordinary.can_share_mixer_with_launcher(&doc, &plan));
    let layout = doc.prepare_shared_mixer_routing(&score, &plan).unwrap();
    assert!(layout.matches_shared_plan(&score, &plan));
    check_prepared_score_fallback(cx, &xml, false);
}

fn check_prepared_score_fallback(cx: &mut TestAppContext, xml: &str, add_subchannel: bool) {
    let (dir, _, input) = editable(xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("ordinary-score.pcm");
    let player = capture(&shell, cx, &pcm);
    if add_subchannel {
        // An authored Subchannel lies outside the shared startup profile.
        apply(&shell, cx, |doc| {
            ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSubchannel {})).into()
        });
    }
    click_transport(cx, "blue-play");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        drive(cx);
        if cx.update(|_, cx| {
            let p = player.read(cx);
            assert!(
                p.active() && !p.failed && Instant::now() < deadline,
                "{}",
                p.messages()
            );
            p.elapsed().is_some_and(|at| at > 0.1)
        }) {
            break;
        }
    }
    let check = |cx: &mut VisualTestContext, db: f64| {
        let [low, high, peak] = levels(cx, &pcm);
        near(low, 0., "no Clip on First Track");
        near(high, 0., "no Clip on Second Track");
        near(peak, 0.12 * 10_f64.powf(db / 20.), "ordinary Master");
        cx.update(|_, cx| {
            let p = player.read(cx);
            assert!(p.clips_status().is_none());
            if !add_subchannel {
                assert!(
                    p.messages()
                        .contains("The compiled launcher exceeds negotiated engine limits"),
                    "{}",
                    p.messages()
                );
            }
            assert_eq!(
                p.messages().matches("Playing the prepared Score").count(),
                1,
                "{}",
                p.messages()
            );
            p.elapsed().unwrap()
        })
    };
    let at = check(cx, -6.);
    apply(&shell, cx, |doc| {
        let target = doc.mixer_snapshot().channels.last().unwrap().id.clone();
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelLevel { target, level: 0. }))
            .into()
    });
    assert!(check(cx, 0.) > at);
    stop(&shell, &player, cx);
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn powered_clips_keep_held_notes_through_a_parallel_send_and_history(cx: &mut TestAppContext) {
    use blue_data::project::MixerTap;

    let xml = dry_score_and_clips();
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("shared-routing.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let pass = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let p = player.read(cx);
            assert!(p.active() && !p.failed, "{}", p.messages());
            let status = p.clips_status().unwrap();
            assert!(status.powered && status.input.ready());
            (
                status.run,
                status.state.as_ref().unwrap().run_token,
                status.activations.clone(),
            )
        })
    };
    let initial = pass(cx);
    let check = |cx: &mut VisualTestContext, gain: f64| {
        let [low, high, _] = levels(cx, &pcm);
        let expected = gain * 0.12 * 10_f64.powf(-6. / 20.);
        near(low, expected, "First Track");
        near(high, expected, "Second Track");
        assert_eq!(pass(cx), initial);
    };
    check(cx, 1.);
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSubchannel {})).into()
    });
    check(cx, 1.);
    apply(&shell, cx, |doc| {
        let strips = doc.mixer_snapshot().channels;
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSend {
            channel: strips[0].id.clone(),
            tap: MixerTap::Post,
            destination: strips[1].id.clone(),
        }))
        .into()
    });
    check(cx, 2.);
    apply(&shell, cx, |_| Command::Undo);
    check(cx, 1.);
    apply(&shell, cx, |_| Command::Redo);
    check(cx, 2.);

    // Join Score on this same powered session. Returning both Tracks
    // leaves just the Score's 440 Hz attacks through the confirmed Send.
    command(&shell, &player, cx, LauncherCommand::PlayScore);
    settle(&player, cx, 2);
    let tracks = cx.update(|_, cx| {
        player
            .read(cx)
            .clips_status()
            .unwrap()
            .bindings
            .iter()
            .map(|binding| binding.track_key)
            .collect::<std::collections::BTreeSet<_>>()
    });
    command(
        &shell,
        &player,
        cx,
        LauncherCommand::Return(tracks.into_iter().collect(), ClipGrid::Immediate),
    );
    settle(&player, cx, 0);
    let score_level = |cx: &mut VisualTestContext, gain: f64| {
        let [low, high, peak] = levels(cx, &pcm);
        near(low, 0., "First Clip after return");
        near(high, 0., "Second Clip after return");
        let expected = gain * 0.12 * 10_f64.powf(-6. / 20.);
        near(peak, expected, "Score level");
        // Each Score attack restarts phase. At least four of six 50 ms
        // windows are wholly inside one 250 ms note.
        let (rate, samples) = captured(&pcm);
        let mut tones = samples
            .rchunks_exact((rate / 20.) as usize)
            .take(6)
            .map(|window| amplitude(window, rate, 440.))
            .collect::<Vec<_>>();
        tones.sort_by(f64::total_cmp);
        near(tones[3], expected, "440 Hz Score through the Send");
        assert_eq!(pass(cx).0, initial.0);
    };
    score_level(cx, 2.);
    apply(&shell, cx, |_| Command::Undo);
    score_level(cx, 1.);
    apply(&shell, cx, |_| Command::Redo);
    score_level(cx, 2.);

    command(&shell, &player, cx, LauncherCommand::Park);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !cx.update(|_, cx| {
        let player = player.read(cx);
        !player.transport_pending()
            && player.clips_status().is_some_and(|s| {
                s.state
                    .as_ref()
                    .is_some_and(|state| state.transport == ScheduledTransport::Parked)
            })
    }) {
        assert!(
            Instant::now() < deadline,
            "waiting for powered Score to park"
        );
        drive(cx);
    }
    assert_eq!(pass(cx).0, initial.0);
    command(&shell, &player, cx, launch());
    settle(&player, cx, 2);
    let [low, high, _] = levels(cx, &pcm);
    for level in [low, high] {
        near(
            level,
            2. * 0.12 * 10_f64.powf(-6. / 20.),
            "relaunched Clip through the Send",
        );
    }
    assert_eq!(pass(cx).0, initial.0);
    stop(&shell, &player, cx);
    cx.update(|_, cx| assert!(!player.read(cx).active()));
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn clips_keep_their_controls_through_launches_and_the_return_to_score(cx: &mut TestAppContext) {
    // 0.12 is each clip note. The Send adds half of the second voice.
    const NOTE: f64 = 0.12;
    let (dir, _, input) = editable(&study(64));
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("clips.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let [low, high, _] = levels(cx, &pcm);
    near(low, NOTE, "instrument 1");
    near(high, NOTE * 1.5, "Track instrument, Send and effect");

    let knob = |doc: &ProjectDocument| -> Command<'static> {
        let target = doc.instrument_targets()[0].id.clone();
        let edit = BsbEdit::SetValue {
            widget: "gain-control".into(),
            value: 0.5,
        };
        ProjectOperation::Arrangement(doc.arrangement_patch(ArrangementEdit::Bsb { target, edit }))
            .into()
    };
    apply(&shell, cx, knob);
    let [low, high, _] = levels(cx, &pcm);
    near(low, NOTE * 0.5, "knob on the sounding loop");
    near(high, NOTE * 1.5, "other Track");

    let channel = |doc: &ProjectDocument, name: &str| {
        let channels = doc.mixer_snapshot().channels;
        channels.into_iter().find(|c| c.name == name).unwrap()
    };
    apply(&shell, cx, |doc| {
        let target = channel(doc, "Second").id;
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelLevel {
            target,
            level: -6.0206,
        }))
        .into()
    });
    near(
        levels(cx, &pcm)[1],
        NOTE * 0.75,
        "fader on the sounding loop",
    );
    apply(&shell, cx, |_| Command::Undo);
    near(levels(cx, &pcm)[1], NOTE * 1.5, "fader undone");

    apply(&shell, cx, |doc| {
        let target = channel(doc, "Second").post[0].id.clone();
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetEntryEnabled {
            target,
            enabled: false,
        }))
        .into()
    });
    near(levels(cx, &pcm)[1], NOTE, "Send off");
    apply(&shell, cx, |_| Command::Undo);
    apply(&shell, cx, |doc| {
        let target = channel(doc, "Room").pre[0].id.clone();
        let patch = doc.mixer_patch(MixerEdit::SetEntryEnabled {
            target,
            enabled: false,
        });
        ProjectOperation::Mixer(patch).into()
    });
    // Under load the change can be slower to arrive than one reading waits.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut bypassed = levels(cx, &pcm)[1];
    loop {
        let next = levels(cx, &pcm)[1];
        let steady = (next - bypassed).abs() < 0.002;
        bypassed = next;
        if steady && (bypassed - NOTE * 2.).abs() < 0.006 || Instant::now() > deadline {
            break;
        }
    }
    near(bypassed, NOTE * 2., "effect bypassed");
    apply(&shell, cx, |_| Command::Undo);

    // The knob holds over the next launch, loop repeats and a Score pass.
    command(
        &shell,
        &player,
        cx,
        LauncherCommand::StopAll(ClipGrid::Immediate),
    );
    settle(&player, cx, 0);
    let [low, high, _] = levels(cx, &pcm);
    near(low, 0., "stopped");
    near(high, 0., "stopped");
    command(&shell, &player, cx, launch());
    settle(&player, cx, 2);
    near(levels(cx, &pcm)[0], NOTE * 0.5, "next launch");
    command(&shell, &player, cx, LauncherCommand::PlayScore);
    settle(&player, cx, 2);
    let tracks = cx.update(|_, cx| {
        let status = player.read(cx).clips_status().unwrap().clone();
        status
            .bindings
            .iter()
            .map(|b| b.track_key)
            .collect::<std::collections::BTreeSet<_>>()
    });
    command(
        &shell,
        &player,
        cx,
        LauncherCommand::Return(tracks.into_iter().collect(), ClipGrid::Immediate),
    );
    settle(&player, cx, 0);
    // Only the Score's 440 Hz notes remain. Their phase restarts each note, so
    // the peak gives their level.
    let [low, high, score] = levels(cx, &pcm);
    near(low, 0., "returned clip");
    near(high, 0., "returned clip");
    near(score, NOTE * 0.5, "Score after the return");
    apply(&shell, cx, |_| Command::Undo);
    apply(&shell, cx, |_| Command::Undo);
    apply(&shell, cx, |_| Command::Undo);
    cx.update(|_, cx| {
        let player = player.read(cx);
        assert!(player.active() && !player.failed, "{}", player.messages());
        assert!(
            !player.messages().contains("next Play"),
            "{}",
            player.messages()
        );
    });
    click_transport(cx, "blue-stop");
    cx.update(|_, cx| {
        shell.update(cx, |shell, cx| shell.stop_playback(cx));
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert!(!player.read(cx).active()));
}

/// Wait for Project Audio, then launch both clips.
fn power_and_launch(
    shell: &Entity<Workbench>,
    player: &Entity<Player>,
    cx: &mut VisualTestContext,
) {
    click_transport(cx, "blue-audio");
    let deadline = Instant::now() + Duration::from_secs(12);
    while !cx.update(|_, cx| {
        let player = player.read(cx);
        assert!(player.active(), "{}", player.messages());
        player
            .clips_status()
            .is_some_and(|s| s.state.is_some() && s.input.ready())
    }) {
        assert!(Instant::now() < deadline, "Project Audio not ready");
        drive(cx);
    }
    command(shell, player, cx, launch());
    settle(player, cx, 2);
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn removing_automation_frees_a_clip_knob_at_once(cx: &mut TestAppContext) {
    // A curve cannot play on the launcher clock, so the knob holds the value
    // at beat zero until the curve is removed.
    let xml = control_edits::automated(&study(0), |id| id == "gain", 0.25);
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("automated.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    near(levels(cx, &pcm)[0], 0.12 * 0.25, "curve at beat zero");
    apply(&shell, cx, control_edits::remove_lane);
    near(levels(cx, &pcm)[0], 0.12, "knob after removal");
    apply(&shell, cx, |_| Command::Undo);
    near(levels(cx, &pcm)[0], 0.12 * 0.25, "curve restored");
    cx.update(|_, cx| {
        let player = player.read(cx);
        assert!(player.active() && !player.failed, "{}", player.messages());
    });
    cx.update(|_, cx| shell.update(cx, |shell, cx| shell.stop_playback(cx)));
    cx.run_until_parked();
}

/// The captured rate and left channel.
fn captured(path: &Path) -> (f64, Vec<f64>) {
    let data = fs::read(path).unwrap_or_default();
    if data.len() < 16 {
        return (48_000., vec![]);
    }
    let rate = f64::from(u32::from_le_bytes(data[8..12].try_into().unwrap()));
    let left = data[16..].as_chunks::<16>().0.iter();
    let left = left.map(|frame| f64::from_le_bytes(frame[..8].try_into().unwrap()));
    (rate, left.collect())
}

fn amplitude(window: &[f64], rate: f64, hz: f64) -> f64 {
    let (s, c) = window.iter().enumerate().fold((0., 0.), |(s, c), (i, v)| {
        let phase = std::f64::consts::TAU * hz * i as f64 / rate;
        (s + v * phase.sin(), c + v * phase.cos())
    });
    2. * f64::hypot(s, c) / window.len() as f64
}

fn listen(cx: &mut VisualTestContext, millis: u64) {
    let stop = Instant::now() + Duration::from_millis(millis);
    while Instant::now() < stop {
        drive(cx);
    }
}

fn start(player: &Entity<Player>, shell: &Entity<Workbench>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project")
        };
        let document = project.read(cx).history().unwrap().document().clone();
        player.update(cx, |player, cx| {
            player
                .start_clips(document, None, Default::default(), None, launch(), cx)
                .unwrap();
        });
    });
}

fn stop(shell: &Entity<Workbench>, player: &Entity<Player>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let player = player.read(cx);
        assert!(player.active() && !player.failed, "{}", player.messages());
    });
    cx.update(|_, cx| shell.update(cx, |shell, cx| shell.stop_playback(cx)));
    cx.run_until_parked();
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn a_knob_turned_while_clips_start_is_heard_on_their_first_note(cx: &mut TestAppContext) {
    // The knob is read only when a note starts.
    let xml = study(0).replace("p5 * &lt;gain&gt;", "p5 * i(&lt;gain&gt;)");
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("first.pcm");
    let player = capture(&shell, cx, &pcm);
    start(&player, &shell, cx);
    apply(&shell, cx, |doc| {
        let target = doc.instrument_targets()[0].id.clone();
        let edit = BsbEdit::SetValue {
            widget: "gain-control".into(),
            value: 0.25,
        };
        ProjectOperation::Arrangement(doc.arrangement_patch(ArrangementEdit::Bsb { target, edit }))
            .into()
    });
    settle(&player, cx, 2);
    listen(cx, 800);
    let (rate, samples) = captured(&pcm);
    let onset = samples.iter().position(|v| v.abs() > 1e-4).expect("sound");
    let first = &samples[onset..onset + (rate * 0.2) as usize];
    near(amplitude(first, rate, 220.), 0.12 * 0.25, "first note");
    stop(&shell, &player, cx);
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn keys_reach_each_instrument_of_a_powered_clips_project(cx: &mut TestAppContext) {
    let (dir, _, input) = editable(&study(0));
    let (shell, cx) = open_input(cx, input);
    let player = capture(&shell, cx, &dir.path().join("keys.pcm"));
    power_and_launch(&shell, &player, cx);
    cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project")
        };
        let project = project.read(cx);
        let doc = project.history().unwrap().document();
        let port = player.read(cx).clips_status().unwrap().input.clone();
        let routing = &project.midi_routing;
        let target = doc.instrument_targets()[0].id.clone();
        routing.focus(FocusedTarget::Orchestra(
            doc.assignment_key(&target).unwrap(),
        ));
        assert_eq!(
            routing.resolve_active(doc, &port, 1),
            Ok(MidiTarget::Number(1))
        );
        let track = doc
            .keyed_score_timeline()
            .into_iter()
            .flat_map(|group| group.layers)
            .find(|layer| layer.name == "Second")
            .unwrap();
        routing.focus(FocusedTarget::Track(track.key));
        assert_eq!(
            routing.resolve_active(doc, &port, 1),
            Ok(MidiTarget::Number(2))
        );
    });
    stop(&shell, &player, cx);
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn a_blue_x7_edit_is_heard_on_a_looping_clip(cx: &mut TestAppContext) {
    let mut doc = ProjectDocument::default();
    let xml = FIXTURE
        .replace("i1 0 3.9 220 0.12", "i2 0 3.9 220 100")
        .replace("i1 0 3.9 440 0.12", "i2 0 3.9 440 100")
        .replace("i1 0 .75 660 0.12", "i2 0 .75 660 100");
    assert!(doc.load_xml(&xml, "voice.blue", "voice").ok);
    blue_x7::single_operator(&mut doc);
    let (dir, _, input) = editable(&doc.project().unwrap().checked_save_xml().unwrap());
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("voice.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let loud = levels(cx, &pcm)[0];
    assert!(loud > 0.01, "{loud}");
    apply(&shell, cx, |doc| {
        let target = doc.instrument_targets()[0].id.clone();
        let edit = BlueX7Edit::SetControl {
            key: "operator.1.outputLevel".into(),
            value: 78,
        };
        ProjectOperation::Arrangement(
            doc.arrangement_patch(ArrangementEdit::BlueX7 { target, edit }),
        )
        .into()
    });
    listen(cx, 1000);
    // Level 90 over level 78, as measured by the BlueX7 voice test.
    let ratio = levels(cx, &pcm)[0] / loud;
    assert!((ratio - 0.354).abs() < 0.04, "{ratio}");
    apply(&shell, cx, |_| Command::Undo);
    listen(cx, 1000);
    let ratio = levels(cx, &pcm)[0] / loud;
    assert!((ratio - 1.).abs() < 0.08, "{ratio}");
    stop(&shell, &player, cx);
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn fractional_instrument_numbers_end_their_notes_on_every_repeat(cx: &mut TestAppContext) {
    // Two instances of one instrument, then a quarter second of rest in a
    // one second loop.
    // A Score note with a fraction is published beside them.
    let notes: String = (0..64)
        .map(|beat| format!("i1.5 {beat} 1 660 0.12\n"))
        .collect();
    let xml = FIXTURE
        .replace("i1 0 3.9 220 0.12", "i1.5 0 2 220 0.12\ni1.25 1 2 440 0.12")
        .replace(
            r#"<track name="First" uniqueId="first"/>"#,
            &format!(
                r#"<track name="First" uniqueId="first"><soundObject type="blue.soundObject.GenericScore">
          <startTime>0</startTime><subjectiveDuration>64</subjectiveDuration><timeBehavior>2</timeBehavior>
          <score>{notes}</score></soundObject></track>"#
            ),
        );
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("fraction.pcm");
    let player = capture(&shell, cx, &pcm);
    click_transport(cx, "blue-audio");
    let deadline = Instant::now() + Duration::from_secs(12);
    while !cx.update(|_, cx| {
        let status = player.read(cx).clips_status();
        status.is_some_and(|s| s.state.is_some() && s.input.ready())
    }) {
        assert!(Instant::now() < deadline, "Project Audio not ready");
        drive(cx);
    }
    command(
        &shell,
        &player,
        cx,
        LauncherCommand::Scene {
            changes: vec![LauncherChange::Play {
                clip_id: "low".into(),
                entry: ClipEntry::FromStart,
            }],
            grid: ClipGrid::Immediate,
        },
    );
    settle(&player, cx, 1);
    listen(cx, 3500);
    let (rate, samples) = captured(&pcm);
    let onset = samples.iter().position(|v| v.abs() > 1e-4).expect("sound");
    let beat = (rate / 4.) as usize;
    for pass in 0..3 {
        let at = onset + pass * 4 * beat;
        // The middle of each beat: one voice, both, the second, neither.
        for (index, expected) in [[0.12, 0.], [0.12, 0.12], [0., 0.12], [0., 0.]]
            .into_iter()
            .enumerate()
        {
            let from = at + index * beat + beat / 5;
            let window = &samples[from..from + beat * 3 / 5];
            for (hz, expected) in [220., 440.].into_iter().zip(expected) {
                let what = format!("pass {pass}, beat {index}, {hz} Hz");
                near(amplitude(window, rate, hz), expected, &what);
            }
        }
    }
    command(
        &shell,
        &player,
        cx,
        LauncherCommand::StopAll(ClipGrid::Immediate),
    );
    settle(&player, cx, 0);
    let [_, _, peak] = levels(cx, &pcm);
    near(peak, 0., "stopped");
    command(&shell, &player, cx, LauncherCommand::PlayScore);
    settle(&player, cx, 0);
    let tracks = cx.update(|_, cx| {
        let status = player.read(cx).clips_status().unwrap();
        let state = status.state.as_ref().unwrap();
        state.tracks.iter().map(|t| t.track_key).collect()
    });
    command(
        &shell,
        &player,
        cx,
        LauncherCommand::Return(tracks, ClipGrid::Immediate),
    );
    listen(cx, 300);
    let (rate, samples) = captured(&pcm);
    listen(cx, 300);
    let (_, later) = captured(&pcm);
    // Each short note restarts its phase, so the peak gives the level.
    let window = &later[samples.len()..samples.len() + (rate * 0.2) as usize];
    let peak = window.iter().fold(0f64, |peak, v| peak.max(v.abs()));
    near(peak, 0.12, "Score note");
    stop(&shell, &player, cx);
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn a_knob_reaches_a_score_that_joined_project_audio(cx: &mut TestAppContext) {
    // No clips: Project Audio and one Piano Roll share a launcher session.
    let study = study(0);
    let knob = study.find("<instrument type").unwrap();
    let knob_end = study.find("</instrument>").unwrap() + "</instrument>".len();
    let score = include_str!("../../../../../../rust/fixtures/scheduled-piano-roll.blue");
    let start = score.find("<instrument type").unwrap();
    let end = score.find("</instrument>").unwrap() + "</instrument>".len();
    let xml = format!(
        "{}{}{}",
        &score[..start],
        &study[knob..knob_end],
        &score[end..]
    )
    .replace("blueMixerOut aTone, aTone", "outs aTone, aTone");
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("score.pcm");
    let player = capture(&shell, cx, &pcm);
    click_transport(cx, "blue-audio");
    let deadline = Instant::now() + Duration::from_secs(12);
    while !cx.update(|_, cx| {
        let status = player.read(cx).clips_status();
        status.is_some_and(|s| s.state.is_some() && s.input.ready())
    }) {
        assert!(Instant::now() < deadline, "Project Audio not ready");
        drive(cx);
    }
    command(&shell, &player, cx, LauncherCommand::PlayScore);
    listen(cx, 1000);
    near(levels(cx, &pcm)[2], 0.12, "Score");
    apply(&shell, cx, |doc| {
        let target = doc.instrument_targets()[0].id.clone();
        let edit = BsbEdit::SetValue {
            widget: "gain-control".into(),
            value: 0.5,
        };
        ProjectOperation::Arrangement(doc.arrangement_patch(ArrangementEdit::Bsb { target, edit }))
            .into()
    });
    listen(cx, 300);
    near(levels(cx, &pcm)[2], 0.06, "knob on the joined Score");
    stop(&shell, &player, cx);
}

const AUDIO_BIN: &str =
    include_str!("../../../../../../rust/crates/blue-host/tests/fixtures/audio-bin.blue");

fn play_take() -> LauncherCommand {
    LauncherCommand::Scene {
        changes: vec![LauncherChange::Play {
            clip_id: "take".into(),
            entry: ClipEntry::FromStart,
        }],
        grid: ClipGrid::Immediate,
    }
}

#[gpui::test]
#[ignore = "requires Blue Engine prepared audio and paced null PCM"]
fn audio_bin_uses_granted_media_and_retires_before_replay(cx: &mut TestAppContext) {
    check_audio_bin_replay(cx, false);
}

#[gpui::test]
#[ignore = "requires Blue Engine prepared audio and paced null PCM"]
fn looping_audio_bin_keeps_captured_bytes_until_stop_and_replays(cx: &mut TestAppContext) {
    check_audio_bin_replay(cx, true);
}

// A queued launch uses the snapshot it was accepted against. This pass
// cannot install a new audio graph, so the mode edit waits for global Stop.
fn queue_then_edit_take(
    shell: &Entity<Workbench>,
    player: &Entity<Player>,
    cx: &mut VisualTestContext,
    doc: &ProjectDocument,
    owner: u64,
) {
    let queued = cx.update(|_, cx| {
        player.update(cx, |player, _| {
            let mut play = play_take();
            let LauncherCommand::Scene { grid, .. } = &mut play else {
                unreachable!()
            };
            *grid = ClipGrid::Beat;
            player.command_clips_for(doc, owner, play).unwrap()
        })
    });
    apply(shell, cx, |current| {
        ProjectOperation::Clips(current.clips_patch(ClipsEdit::UpdateClip {
            slot: ClipsSlot {
                scene_id: "hit".into(),
                group_id: "launcher".into(),
                track_id: "first".into(),
            },
            clip_id: "take".into(),
            name: None,
            color: None,
            mode: Some(ClipMode::OneShot),
        }))
        .into()
    });
    cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        let latest = project.read(cx).history().unwrap().document().clone();
        assert!(latest.revision() > doc.revision());
        player.update(cx, |player, _| {
            assert!(player.command_clips_for(doc, owner, play_take()).is_err());
            assert!(
                player
                    .command_clips_for(&latest, owner, play_take())
                    .unwrap_err()
                    .contains("audio bin changed")
            );
        });
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        drive(cx);
        let applied = cx.update(|_, cx| {
            let status = player.read(cx).clips_status().unwrap();
            assert_eq!(status.run, owner);
            status
                .results
                .iter()
                .any(|r| r.request == queued && r.code == ClipResultCode::Applied)
        });
        if applied {
            break;
        }
        assert!(Instant::now() < deadline, "queued launch did not apply");
    }
}

fn check_audio_bin_replay(cx: &mut TestAppContext, looping: bool) {
    let dir = tempfile::tempdir().unwrap();
    let project_path = dir.path().join("study.blue");
    let mode = if looping { "loop" } else { "oneShot" };
    fs::write(&project_path, AUDIO_BIN.replace("oneShot", mode)).unwrap();
    let take = dir.path().join("take.wav");
    let root = fs::canonicalize(dir.path()).unwrap();
    let input =
        crate::project::ProjectEditor::with_runtime(project_path, true, None, Some(root)).into();
    let (shell, cx) = open_input(cx, input);
    for round in [0, 1] {
        let gain = if round == 0 { 4096 } else { 8192 };
        crate::test_support::write_track_wave(&take, gain, -gain);
        let path = dir.path().join(format!("take{round}.pcm"));
        let player = capture(&shell, cx, &path);
        let (doc, host) = cx.update(|_, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!()
            };
            let editor = project.read(cx);
            (
                editor.document().unwrap().clone(),
                editor.host_options().unwrap(),
            )
        });
        cx.update(|_, cx| {
            player.update(cx, |p, cx| {
                p.start_clips(
                    doc.clone(),
                    Some(dir.path()),
                    host.clone(),
                    None,
                    play_take(),
                    cx,
                )
                .unwrap()
            })
        });
        settle(&player, cx, 1);
        if round == 0 {
            cx.update(|_, cx| {
                let shell = shell.read(cx);
                assert!(shell.runtime_pause_control(cx).is_none());
                assert!(shell.joinable_run(cx).is_none());
            });
            // The stable Play button must stay inert, not send a refused Pause.
            click_transport(cx, "blue-play");
            assert!(!cx.has_pending_prompt());
        }
        let owner = cx.update(|_, cx| {
            player.update(cx, |p, cx| {
                let status = p.clips_status().unwrap();
                let run = status.run;
                assert!(!status.supports_shared_audition);
                assert!(
                    p.command_clips_for(&doc, run, LauncherCommand::PlayScore)
                        .is_err()
                );
                assert!(
                    p.restart_clips(
                        doc.clone(),
                        Some(dir.path()),
                        host,
                        None,
                        (play_take(), None),
                        cx
                    )
                    .is_err()
                );
                assert_eq!(p.clips_status().unwrap().run, run);
                run
            })
        });
        if round == 1 {
            let saved = dir.path().join("retargeted.blue");
            cx.update(|window, cx| {
                let Playback::Project(project) = &shell.read(cx).playback else {
                    panic!()
                };
                let project = project.clone();
                shell.update(cx, |s, cx| {
                    assert!(s.apply_project_command(
                        crate::project::Command::SaveAs(&saved),
                        window,
                        cx
                    ));
                });
                assert_eq!(
                    project.read(cx).document().unwrap().revision(),
                    doc.revision()
                );
                player.update(cx, |p, _| {
                    assert_eq!(p.clips_status().unwrap().run, owner);
                    assert!(
                        p.command_clips_for(&doc, owner, play_take())
                            .unwrap_err()
                            .contains("withdrawn")
                    );
                });
            });
        }
        // The second launch after a global Stop must honor the edited One Shot mode.
        let repeats = looping && round == 0;
        if repeats {
            queue_then_edit_take(&shell, &player, cx, &doc, owner);
        }
        // Disk changes after admission cannot change the active reader.
        crate::test_support::write_track_wave(&take, 1024, 1024);
        if repeats {
            let current_frame = |cx: &mut VisualTestContext| {
                cx.update(|_, cx| {
                    let status = player.read(cx).clips_status().unwrap();
                    assert_eq!(status.run, owner);
                    let state = status.state.as_ref().unwrap();
                    assert_eq!(state.tracks[0].source, ClipSource::Clip(1));
                    state.frame
                })
            };
            let through = current_frame(cx) + 26000;
            let deadline = Instant::now() + Duration::from_secs(10);
            while current_frame(cx) < through {
                assert!(Instant::now() < deadline, "waiting for the audio loop");
                drive(cx);
            }
        } else {
            listen(cx, 650);
        }
        if repeats {
            command(
                &shell,
                &player,
                cx,
                LauncherCommand::StopClip("take".into()),
            );
            settle(&player, cx, 0);
            cx.update(|_, cx| assert_eq!(player.read(cx).clips_status().unwrap().run, owner));
        }
        if cx.update(|_, cx| player.read(cx).active()) {
            stop(&shell, &player, cx);
        }
        cx.update(|_, cx| {
            player.update(cx, |p, _| {
                p.stop();
                assert!(p.command_clips_for(&doc, owner, play_take()).is_err());
            })
        });
        let bytes = fs::read(path).unwrap();
        assert_eq!(&bytes[..8], b"BLUEMAST");
        let mut sounding = 0;
        let (frames, trailing) = bytes[16..].as_chunks::<16>();
        assert!(trailing.is_empty());
        for frame in frames {
            let left = f64::from_le_bytes(frame[..8].try_into().unwrap());
            let right = f64::from_le_bytes(frame[8..].try_into().unwrap());
            if left != 0. || right != 0. {
                assert_eq!(left, f64::from(gain) / 32768.);
                assert_eq!(right, -left);
                sounding += 1;
            }
        }
        if repeats {
            assert!(
                sounding > 24000,
                "expected a second pass, got {sounding} frames"
            );
        } else {
            assert_eq!(sounding, 24000);
        }
    }
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn project_audio_mode_keeps_a_clip_launch_until_released(cx: &mut TestAppContext) {
    check_clip_mode(cx, true);
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn project_audio_mode_adopts_an_active_clip_launch(cx: &mut TestAppContext) {
    check_clip_mode(cx, false);
}

fn check_clip_mode(cx: &mut TestAppContext, cold: bool) {
    use crate::settings::{self, AudioMode::*};
    let (dir, _, input) = editable(&study(0));
    cx.update(|cx| {
        settings::install_at(dir.path().join("settings.json"), cx);
        if cold {
            settings::save_audio_mode(AlwaysOn, cx).unwrap();
        }
    });
    let (shell, cx) = open_input(cx, input);
    let player = capture(&shell, cx, &dir.path().join("mode-clips.pcm"));
    start(&player, &shell, cx);
    settle(&player, cx, 2);
    let run = cx.update(|_, cx| player.read(cx).clips_status().unwrap().run);
    if !cold {
        cx.update(|_, cx| settings::save_audio_mode(AlwaysOn, cx).unwrap());
    }
    click_transport(cx, "blue-stop");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !cx.update(|_, cx| {
        let p = player.read(cx);
        assert!(
            p.active() && !p.failed && Instant::now() < deadline,
            "{}",
            p.messages()
        );
        let s = p.clips_status().unwrap();
        assert_eq!(s.run, run);
        s.powered
            && !p.transport_pending()
            && s.state
                .as_ref()
                .is_some_and(|t| t.transport == ScheduledTransport::Parked)
    }) {
        drive(cx);
    }
    cx.update(|_, cx| settings::save_audio_mode(RenderOnPlay, cx).unwrap());
    while cx.update(|_, cx| {
        let p = player.read(cx);
        assert!(!p.failed && Instant::now() < deadline, "{}", p.messages());
        p.active()
    }) {
        drive(cx);
    }
}

#[gpui::test]
#[ignore = "requires Blue Engine shared transport and paced null PCM"]
fn project_audio_mode_parks_play_after_reopen_and_releases_after_stop(cx: &mut TestAppContext) {
    use crate::settings::{self, AudioMode::*};
    use blue_host::engine::ScheduledTransport::{Parked, Playing};
    let (dir, _, input) = editable(&dry_score_and_clips());
    cx.update(|cx| {
        settings::install_at(dir.path().join("settings.json"), cx);
        settings::save_audio_mode(AlwaysOn, cx).unwrap();
    });
    let (shell, cx) = open_input(cx, input);
    let player = capture(&shell, cx, &dir.path().join("mode.pcm"));
    cx.run_until_parked();
    assert!(!cx.update(|_, cx| player.read(cx).active()));
    let wait = |cx: &mut VisualTestContext,
                expected: Option<blue_host::engine::ScheduledTransport>| {
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            drive(cx);
            if let Some(run) = cx.update(|_, cx| {
                let p = player.read(cx);
                assert!(
                    !p.failed && Instant::now() < deadline,
                    "wanted {expected:?}, {}",
                    p.messages()
                );
                if !p.active() && expected.is_none() {
                    return Some(0);
                }
                let s = p.clips_status()?;
                let t = s.state.as_ref()?;
                (s.powered
                    && s.input.ready()
                    && !p.transport_pending()
                    && Some(t.transport) == expected)
                    .then_some(s.run)
            }) {
                return run;
            }
        }
    };
    click_transport(cx, "blue-play");
    let run = wait(cx, Some(Playing));
    click_transport(cx, "blue-stop");
    assert_eq!(wait(cx, Some(Parked)), run);
    click_transport(cx, "blue-play");
    assert_eq!(wait(cx, Some(Playing)), run);
    cx.update(|_, cx| settings::save_audio_mode(RenderOnPlay, cx).unwrap());
    assert_eq!(wait(cx, Some(Playing)), run);
    click_transport(cx, "blue-stop");
    wait(cx, None);
    click_transport(cx, "blue-audio");
    let manual = wait(cx, Some(Parked));
    cx.update(|_, cx| settings::save_audio_mode(AlwaysOn, cx).unwrap());
    cx.run_until_parked();
    cx.update(|_, cx| settings::save_audio_mode(RenderOnPlay, cx).unwrap());
    assert_eq!(wait(cx, Some(Parked)), manual);
    click_transport(cx, "blue-audio");
    wait(cx, None);
}
