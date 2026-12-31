//! Linked Track clips. Observe unambiguous, disjoint signals on both outputs
//! rather than inferring a pan law from the existence of a generated opcode.
use super::{Playback, assert_history, audio::render_pcm};
use crate::{history::ProjectHistory, project::Command, test_support};
use blue_data::project::{
    MixerEdit, MixerPanControl as Control, MixerPanMode as Mode, ProjectDocument, ProjectOperation,
};
use gpui_kit::{self as gpui, TestAppContext};
use std::{fs, path::Path};

const TRACKS: &str = include_str!("../../../../../rust/fixtures/mixer-track-audio.blue");
const RATE: u32 = 44100;
const SOURCE: i16 = 4096;

// The mono signal spans a full second. For stereo only the left side plays
// in the first half, then only the right. Use uncompressed 16-bit integer PCM.
fn write_signal(path: &Path, channels: u16) {
    let data_size = RATE * 2 * u32::from(channels);
    let mut bytes = Vec::from(b"RIFF".as_slice());
    bytes.extend((36 + data_size).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    bytes.extend(channels.to_le_bytes());
    bytes.extend(RATE.to_le_bytes());
    bytes.extend(data_size.to_le_bytes());
    bytes.extend((channels * 2).to_le_bytes());
    bytes.extend(b"\x10\0data");
    bytes.extend(data_size.to_le_bytes());
    for frame in 0..RATE {
        let signal = if frame % 100 < 50 { SOURCE } else { -SOURCE };
        for channel in 0..channels {
            let enabled = channels == 1 || channel == u16::from(frame >= RATE / 2);
            bytes.extend((if enabled { signal } else { 0 }).to_le_bytes());
        }
    }
    fs::write(path, bytes).unwrap();
}

pub(in crate::workbench) fn media_study() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("score.blue"), TRACKS).unwrap();
    write_signal(&dir.path().join("mono.wav"), 1);
    write_signal(&dir.path().join("stereo.wav"), 2);
    dir
}

fn load(xml: &str) -> ProjectHistory {
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(xml, "Track audio", "audio");
    assert!(loaded.ok, "{:?}", loaded.diagnostics);
    ProjectHistory::new(doc)
}

fn set(history: &mut ProjectHistory, edit: MixerEdit) {
    let label = edit.label();
    let patch = history.document().mixer_patch(edit);
    assert!(
        history
            .perform(ProjectOperation::Mixer(patch), label, &[], None)
            .unwrap()
            .is_some()
    );
}

fn position(id: &str, control: Control, value: f64) -> MixerEdit {
    MixerEdit::SetPanValue {
        target: id.into(),
        control,
        value,
    }
}

fn expect<const N: usize>(frames: &[[i16; N]], start_ms: usize, expected: [f64; N]) {
    let at = |ms: usize| ms * RATE as usize / 1000;
    let window = &frames[at(start_ms)..at(start_ms + 100)];
    let peaks: [u16; N] = std::array::from_fn(|i| {
        window
            .iter()
            .map(|frame| frame[i].unsigned_abs())
            .max()
            .unwrap()
    });
    eprintln!("Track at {start_ms} ms, PCM peaks {peaks:?}, gains {expected:?}");
    for (i, gain) in expected.iter().enumerate() {
        let actual = f64::from(peaks[i]);
        // Up to one count for input and one count for 16-bit output rounding.
        assert!(
            (actual - gain * f64::from(SOURCE)).abs() <= 2.,
            "at {start_ms} ms, channel {i}, got {actual}, expected gain {gain}"
        );
    }
}

#[test]
#[ignore = "requires the current Blue Engine with Csound 7, temporary WAV files only"]
fn offline_linked_tracks_have_one_pan_stage_and_follow_gates() {
    let dir = media_study();
    let options = blue_host::Options {
        audio_root: Some(dir.path().canonicalize().unwrap()),
        ..Default::default()
    };
    let mut h = load(TRACKS);
    let strips = h.document().mixer_snapshot().channels;
    let mono = &strips[0].id;
    let stereo = &strips[1].id;
    let render = |h: &ProjectHistory| {
        let csd = blue_host::compile(h.document(), true, &options).unwrap();
        render_pcm::<2>(&csd, 3.)
    };
    let center = std::f64::consts::FRAC_1_SQRT_2;
    let normal = render(&h);
    expect(&normal, 200, [center, center]);
    expect(&normal, 1400, [0., 0.]);
    expect(&normal, 2200, [1., 0.]);
    expect(&normal, 2700, [0., 1.]);

    set(&mut h, position(mono, Control::Position, 0.));
    set(
        &mut h,
        MixerEdit::SetPanMode {
            target: stereo.clone(),
            mode: Mode::StereoPan,
        },
    );
    set(&mut h, position(stereo, Control::Width, 0.));
    let collapsed = render(&h);
    expect(&collapsed, 200, [1., 0.]);
    expect(&collapsed, 2200, [center, center]);
    expect(&collapsed, 2700, [center, center]);
    h.travel(false).unwrap().unwrap();
    let restored = render(&h);
    expect(&restored, 2200, [1., 0.]);
    expect(&restored, 2700, [0., 1.]);

    set(&mut h, position(mono, Control::Position, 1.));
    set(
        &mut h,
        MixerEdit::SetPanMode {
            target: stereo.clone(),
            mode: Mode::DualPan,
        },
    );
    set(&mut h, position(stereo, Control::Left, 1.));
    set(&mut h, position(stereo, Control::Right, 0.));
    let swapped = render(&h);
    expect(&swapped, 200, [0., 1.]);
    expect(&swapped, 2200, [0., 1.]);
    expect(&swapped, 2700, [1., 0.]);

    set(&mut h, MixerEdit::SetPanBoost { enabled: true });
    let boosted = render(&h);
    let boost = 10_f64.powf(3. / 20.);
    expect(&boosted, 200, [0., boost]);
    expect(&boosted, 2200, [0., boost]);
    expect(&boosted, 2700, [boost, 0.]);
    let xml = h.document().project().unwrap().save_xml();
    assert_eq!(render(&load(&xml)), boosted);

    set(
        &mut h,
        MixerEdit::SetChannelGates {
            target: mono.clone(),
            muted: Some(true),
            solo: None,
        },
    );
    let muted = render(&h);
    expect(&muted, 200, [0., 0.]);
    expect(&muted, 2200, [0., boost]);

    // A single-output project has no stereo panner, even with the authored
    // crossed sides, right endpoint and boost preserved.
    let single = load(&xml.replace("<diskChannels>2", "<diskChannels>1"));
    let csd = blue_host::compile(single.document(), true, &options).unwrap();
    let one = render_pcm::<1>(&csd, 3.);
    expect(&one, 200, [1.]);
    expect(&one, 2200, [0.5]);
    expect(&one, 2700, [0.5]);
}

fn input(root: &Path, name: &str) -> crate::Input {
    crate::parse_input(
        [
            "--edit-project".into(),
            "--audio-root".into(),
            root.as_os_str().to_owned(),
            root.join(name).into_os_string(),
        ]
        .into_iter(),
    )
    .unwrap()
}

#[gpui::test]
fn metered_play_hands_the_exact_host_result_to_one_current_pass(cx: &mut TestAppContext) {
    test_support::init(cx);
    let dir = media_study();
    let root = dir.path();
    let xml = TRACKS
        .replace(
            "<enabled>true</enabled>",
            "<enabled>true</enabled><enableMeters>true</enableMeters>",
        )
        .replace(
            "</blueData>",
            "<loopRendering>true</loopRendering></blueData>",
        );
    fs::write(root.join("meters.blue"), xml).unwrap();
    let (shell, mut view) = test_support::open(cx, input(root, "meters.blue"));
    let mut starts = 0;
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            let snapshot = project.read(cx).playback_snapshot().unwrap();
            let doc = project.read(cx).history().unwrap().document();
            let ids = doc
                .mixer_snapshot()
                .channels
                .into_iter()
                .map(|c| c.id)
                .collect::<Vec<_>>();
            let request = shell.player.update(cx, |p, _| p.prepare());
            let result = snapshot.compile(request.clone(), Default::default());
            let original = result.result.as_ref().unwrap().clone();
            assert!(original.playback.csd_text.contains("bm_meter_peak_0_0"));
            shell.finish_project_playback(
                &request,
                result,
                window,
                cx,
                |_, plan, scope, meters, _| {
                    starts += 1;
                    assert!(std::sync::Arc::ptr_eq(&plan, &original));
                    assert!(scope.looping());
                    assert_eq!(
                        scope.directory().unwrap().canonicalize().unwrap(),
                        root.canonicalize().unwrap()
                    );
                    let layout = meters.unwrap();
                    assert_eq!(
                        layout
                            .strips()
                            .iter()
                            .map(|s| &s.strip_id)
                            .collect::<Vec<_>>(),
                        ids.iter().collect::<Vec<_>>()
                    );
                    assert_eq!(layout.nchnls(), 2);
                },
            );
            assert_eq!(
                project.read(cx).csd().unwrap().as_ref(),
                original.playback.csd_text.as_str()
            );
            assert!(project.read(cx).mono_track("mono-track"));
            assert!(!shell.player.read(cx).active());
        })
    });
    assert_eq!(starts, 1);
}

#[gpui::test]
fn audio_only_project_reobserves_sources_and_save_as_revokes_the_grant(cx: &mut TestAppContext) {
    test_support::init(cx);
    let dir = media_study();
    let root = dir.path();
    let path = root.join("score.blue");
    let xml = fs::read_to_string(&path).unwrap().replace(
        "<enabled>true</enabled>",
        "<enabled>true</enabled><enableMeters>true</enableMeters>",
    );
    fs::write(&path, xml).unwrap();
    let (shell, mut view) = test_support::open(cx, input(root, "score.blue"));
    let project = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    let (options, doc) = cx.read(|cx| {
        let editor = project.read(cx);
        assert!(shell.read(cx).can_toggle_playback(cx));
        assert!(!editor.java_enabled());
        assert!(editor.mono_track("mono-track"));
        assert!(!editor.mono_track("stereo-track"));
        editor.host_snapshot().unwrap()
    });
    assert!(options.java.is_none() && !options.javascript);
    let snapshot = cx.read(|cx| project.read(cx).playback_snapshot().unwrap());
    let completion = snapshot.compile(Default::default(), Default::default());
    let original = &completion.result.as_ref().unwrap().playback.csd_text;
    assert_eq!(completion.host_channels.as_ref().unwrap()["mono.wav"], 1);
    let layout = completion.meter_layout.as_ref().unwrap();
    assert_eq!(layout.nchnls(), 2);
    assert_eq!(layout.revision(), doc.revision());
    assert!(original.contains("bm_meter_peak_"));
    assert!(original.contains("aUpmix"));
    assert_history(cx, &project, false, None);

    // The same project path opened a second time has no implicit permission.
    let other = crate::project::ProjectEditor::open(root.join("score.blue"), true);
    assert!(!other.host_enabled());
    assert!(other.csd().is_none());
    assert!(!other.mono_track("mono-track"));

    // The authored numChannels field must not override new file contents.
    write_signal(&root.join("mono.wav"), 2);
    let before = cx.read(|cx| project.read(cx).media_revision());
    view.update(|_, cx| project.update(cx, |p, cx| p.refresh_media(cx)));
    view.run_until_parked();
    cx.read(|cx| {
        assert!(!project.read(cx).mono_track("mono-track"));
        assert!(project.read(cx).media_revision() > before);
    });
    let (result, observed) = blue_host::compile_observed(&doc, false, &options);
    assert_eq!(observed["mono.wav"], 2);
    // The portable reader retains the existing diagnostic when a known
    // channel count changes. A stale mono render cannot start in its place.
    assert!(result.unwrap_err().contains("Track channel count changed"));
    let dynamic = load(&TRACKS.replace("<numChannels>1", "<numChannels>0"));
    assert!(
        !blue_host::compile(dynamic.document(), false, &options)
            .unwrap()
            .contains("aUpmix")
    );

    write_signal(&root.join("mono.wav"), 1);
    let new_path = root.join("retargeted.blue");
    view.update(|window, cx| {
        let player = shell.read(cx).player.clone();
        let stale = player.update(cx, |p, _| p.prepare());
        project.update(cx, |p, cx| {
            p.refresh_media(cx);
            assert!(p.command(
                Command::SaveAs(&new_path),
                |cx| player.update(cx, |p, _| p.stop()),
                window,
                cx
            ));
        });
        shell.update(cx, |s, cx| {
            s.finish_project_playback(&stale, completion, window, cx, |_, _, _, _, _| {
                panic!("stale playback")
            });
        });
    });
    view.run_until_parked();
    cx.read(|cx| {
        let editor = project.read(cx);
        assert!(editor.host_snapshot().is_none());
        assert!(!editor.mono_track("mono-track"));
        assert!(editor.csd().is_none());
        assert!(shell.read(cx).can_toggle_playback(cx));
    });
    assert!(
        !fs::read_to_string(new_path)
            .unwrap()
            .contains(root.to_str().unwrap())
    );
    view.update(|window, cx| shell.update(cx, |s, cx| s.toggle_csd(window, cx)));
    view.run_until_parked();
    cx.read(|cx| {
        let player = shell.read(cx).player.read(cx);
        assert!(player.failed);
        assert!(player.messages().contains("Audio access disabled"));
    });
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn outside_root_track_fails_on_play_without_enabling_scripts(cx: &mut TestAppContext) {
    test_support::init(cx);
    let dir = media_study();
    let restricted = dir.path().join("inner");
    fs::create_dir(&restricted).unwrap();
    fs::write(
        restricted.join("outside.blue"),
        TRACKS.replace("mono.wav", "../mono.wav"),
    )
    .unwrap();
    let (shell, mut view) = test_support::open(cx, input(&restricted, "outside.blue"));
    view.update(|w, cx| shell.update(cx, |s, cx| s.toggle_csd(w, cx)));
    view.run_until_parked();
    cx.read(|cx| {
        let shell = shell.read(cx);
        let Playback::Project(project) = &shell.playback else {
            panic!()
        };
        let editor = project.read(cx);
        assert!(!editor.java_enabled());
        assert!(!editor.mono_track("mono-track"));
        assert!(editor.csd().is_none());
        assert!(
            editor
                .diagnostics()
                .iter()
                .any(|d| d.contains("inside the audio root")),
            "{:?}",
            editor.diagnostics()
        );
        assert!(shell.player.read(cx).failed);
    });
}

#[gpui::test]
fn pending_audio_refresh_survives_stop_and_effect_history(cx: &mut TestAppContext) {
    test_support::init(cx);
    let dir = media_study();
    let root = dir.path();
    let effect = r#"<effectsChain bin="pre"><effect><name>Potential stereo</name><enabled>false</enabled><code>aout1 = ain1
aout2 = ain2</code></effect></effectsChain>"#;
    let xml = TRACKS.replacen(r#"<effectsChain bin="pre"/>"#, effect, 1);
    fs::write(root.join("effect.blue"), xml).unwrap();
    let (shell, mut view) = test_support::open(cx, input(root, "effect.blue"));
    let project = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    let mono = || cx.read(|cx| project.read(cx).mono_track("mono-track"));
    assert!(mono());
    write_signal(&root.join("mono.wav"), 2);
    view.update(|window, cx| {
        project.update(cx, |p, cx| p.refresh_media(cx));
        shell.update(cx, |s, cx| {
            s.toggle_csd(window, cx);
            s.toggle_csd(window, cx);
        });
    });
    view.run_until_parked();
    assert!(!mono());
    assert_history(cx, &project, false, None);
    write_signal(&root.join("mono.wav"), 1);
    view.update(|window, cx| {
        project.update(cx, |p, cx| {
            p.refresh_media(cx);
            let doc = p.history().unwrap().document();
            let target = doc.mixer_snapshot().channels[0].pre[0].id.clone();
            let edit = doc.mixer_patch(MixerEdit::SetEntryEnabled {
                target,
                enabled: true,
            });
            assert!(p.command(ProjectOperation::Mixer(edit).into(), |_| {}, window, cx));
        });
    });
    view.run_until_parked();
    assert!(
        !mono(),
        "the fresh mono WAV cannot bypass an enabled effect"
    );
    view.update(|window, cx| {
        project.update(cx, |p, cx| {
            p.refresh_media(cx);
            assert!(p.command(Command::Undo, |_| {}, window, cx));
        })
    });
    view.run_until_parked();
    assert!(mono());
    assert_history(cx, &project, false, None);
    view.update(|window, cx| {
        project.update(cx, |p, cx| {
            p.refresh_media(cx);
            assert!(p.command(Command::Redo, |_| {}, window, cx));
        })
    });
    view.run_until_parked();
    assert!(!mono());
}

#[gpui::test]
fn a_late_layout_reply_cannot_update_a_retired_workbench(cx: &mut TestAppContext) {
    use gpui_kit::{AppContext as _, component::Root};
    test_support::init(cx);
    for replace in [false, true] {
        let dir = media_study();
        let (shell, mut view) = test_support::open(cx, input(dir.path(), "score.blue"));
        let project = cx.read(|cx| {
            let Playback::Project(p) = &shell.read(cx).playback else {
                panic!()
            };
            p.clone()
        });
        assert!(cx.read(|cx| project.read(cx).mono_track("mono-track")));
        write_signal(&dir.path().join("mono.wav"), 2);
        view.update(|window, cx| {
            project.update(cx, |p, cx| p.refresh_media(cx));
            shell
                .read(cx)
                .player
                .clone()
                .update(cx, |player, _| player.watch_edits());
            if replace {
                window.replace_root(cx, |window, cx| {
                    let welcome = cx.new(|cx| crate::welcome::Welcome::new(window, cx));
                    Root::new(welcome, window, cx)
                });
            } else {
                window.remove_window();
            }
        });
        cx.run_until_parked();
        assert!(!cx.read(|cx| shell.read(cx).player.read(cx).active()));
        assert!(cx.read(|cx| project.read(cx).mono_track("mono-track")));
        drop(shell);
    }
}

#[cfg(unix)]
#[test]
fn replacing_the_selected_directory_cannot_retarget_the_audio_grant() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("original");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("score.blue"), TRACKS).unwrap();
    let crate::Input::Project(editor) = input(&root, "score.blue") else {
        panic!()
    };
    let (options, doc) = editor.host_snapshot().unwrap();
    let other = media_study();
    fs::rename(&root, parent.path().join("moved")).unwrap();
    std::os::unix::fs::symlink(other.path(), &root).unwrap();
    let channels = blue_host::observe_audio(&doc.track_audio_paths(), &options);
    assert!(channels.is_empty());
    let (result, channels) = blue_host::compile_observed(&doc, false, &options);
    assert!(result.unwrap_err().contains("inside the audio root"));
    assert!(channels.is_empty());
}
