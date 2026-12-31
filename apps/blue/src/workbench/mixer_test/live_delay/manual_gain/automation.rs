//! Paste a curve into an empty Master Post, then revisit it on the same pass.
use super::*;
use blue_data::project::{AutomationEdit, MixerEdit, ProjectOperation};
use std::ops::Range;

mod handback;

const POST: &str = "mixer-chain-1-post";
const RATE: usize = 48_000;

#[gpui::test]
fn automated_gain_paste_history(cx: &mut TestAppContext) {
    paste_curve(cx, false);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio and temporary capture only"]
fn automated_gain_paste_playback(cx: &mut TestAppContext) {
    paste_curve(cx, true);
}

fn paste_curve(cx: &mut TestAppContext, play: bool) {
    let xml = insertion::empty_study().replace("i1 0 4 0.5 0", "i1 0 4 1 0");
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &xml, POST);
    let dry = mixer(cx, &project);
    assert!(dry.channels[1].post.is_empty());
    let gain = automated_gain();
    let base = seed_gain(&mut view, &project, &gain);
    let path = dir.path().join("automated-gain.pcm");
    let playing = play.then(|| Performance::start(&shell, &mut view, &path));
    let mut frames = [0; 3];
    let mut pasted = None;
    for (index, frame) in frames.iter_mut().enumerate() {
        let step = index as u32 + 1;
        let wet = index != 1;
        match index {
            0 => insertion::command(&mut view, POST, "mixer-paste"),
            1 => project_key(&mut view, "z"),
            _ => project_key(&mut view, "shift-z"),
        }
        assert_history(cx, &project, wet, wet.then_some("Paste Project Effect"));
        let plan = cx.read(|cx| {
            let history = project.read(cx).history().unwrap();
            let pos = history.position();
            assert_eq!(
                (pos.cursor, pos.len, pos.revision),
                (usize::from(wet), 1, base + step)
            );
            history.document().to_realtime_engine_plan().unwrap()
        });
        if let Some(pass) = &playing {
            *frame = occupied::settled_frame(pass, &mut view, base + step, step);
        }
        let snapshot = mixer(cx, &project);
        if wet {
            let [entry] = snapshot.channels[1].post.as_slice() else {
                panic!("expected a single automated effect");
            };
            assert!(entry.enabled);
            let control = plan.controls.iter().find(|c| c.owner == entry.id).unwrap();
            assert_ne!(control.parameter_id, "master-post-gain");
            assert!(control.manual_locked);
            assert_eq!(
                control.automation.as_ref().unwrap().points,
                [(0., 0.75), (4., 0.25)]
            );
            if let Some(original) = &pasted {
                assert_eq!(control, original);
            } else {
                pasted = Some(control.clone());
            }
            if let Some(pass) = &playing {
                view.update(|_, cx| {
                    let target = (entry.id.clone(), control.parameter_id.clone(), 0.5);
                    assert!(
                        pass.player
                            .read(cx)
                            .preview(&plan.document, plan.revision, vec![target])
                            .is_none()
                    );
                });
            }
        } else {
            assert_eq!(snapshot, dry);
        }
    }
    if let Some(pass) = playing {
        pass.finish(&mut view, 6.1);
        verify_curve(
            &path,
            frames
                .into_iter()
                .zip([Some(0.75), None, Some(0.75)])
                .map(|(frame, initial)| adopted_curve(frame, initial)),
        );
    }
}

fn automated_gain() -> String {
    let donor = donor_gain(false);
    let (before, rest) = donor.split_once("<parameterList>").unwrap();
    let (_, after) = rest.split_once("</parameterList>").unwrap();
    format!(
        r#"{before}<parameterList>
           <parameter name="gain" uniqueId="master-post-gain" min="0" max="1" value="0.75"
            bdresolution="-1" automationEnabled="true">
           <line version="2" min="0" max="1">
           <linePoint x="0" y="0.75"/><linePoint x="4" y="0.25"/>
           </line></parameter></parameterList>{after}"#,
    )
}

struct CurveWindow {
    stage: &'static str,
    frames: Range<usize>,
    initial: Option<f64>,
    scale: f64,
}

fn adopted_curve(frame: usize, initial: Option<f64>) -> CurveWindow {
    // Let the admission fade finish before measuring the writer on the Score clock.
    CurveWindow {
        stage: "paste history",
        frames: frame + RATE / 40..frame + RATE / 8,
        initial,
        scale: 1.,
    }
}

fn verify_curve(path: &Path, windows: impl IntoIterator<Item = CurveWindow>) {
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        RATE as u32
    );
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let (pcm, rest) = bytes[16..].as_chunks::<16>();
    assert!(rest.is_empty());
    let mut previous = 0;
    for window in windows {
        let CurveWindow {
            stage,
            frames,
            initial,
            scale,
        } = window;
        assert!(
            frames.start >= previous
                && !frames.is_empty()
                && frames.end < 4 * RATE
                && frames.end <= pcm.len(),
            "{stage}: invalid sample window {frames:?} after {previous}"
        );
        previous = frames.end;
        for n in frames {
            let block = n - n % 64;
            let gain = scale
                * initial.map_or(1., |first| {
                    first + (0.25 - first) * block as f64 / (4 * RATE) as f64
                });
            let pulse = if n.is_multiple_of(64) {
                0.15625
            } else {
                0.03125
            };
            let witness = (n % 1024) as f64 / (1024. * 256.);
            let input = [pulse + witness, pulse * 0.5 - witness];
            for (sample, raw) in pcm[n].as_chunks::<8>().0.iter().zip(input) {
                let actual = f64::from_le_bytes(*sample);
                let expected = raw * gain;
                assert!(
                    (actual - expected).abs() < 1e-6,
                    "{stage} frame {n}: {actual} vs {expected}"
                );
            }
        }
    }
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio and temporary capture only"]
fn automated_gain_point_playback(cx: &mut TestAppContext) {
    point_playback(cx, false);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio and temporary capture only"]
fn automated_gain_point_playback_preserves_mute_and_fader(cx: &mut TestAppContext) {
    point_playback(cx, true);
}

fn point_playback(cx: &mut TestAppContext, independent_controls: bool) {
    const INITIAL: f64 = 0.75;
    const EDITED: f64 = 0.125;
    const LEVEL: f64 = -6.;
    let xml = insertion::empty_study().replace("i1 0 4 0.5 0", "i1 0 4 1 0");
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &xml, POST);
    let base = seed_gain(&mut view, &project, &automated_gain());
    let path = dir.path().join("gain-point.pcm");
    let pass = Performance::start(&shell, &mut view, &path);
    insertion::command(&mut view, POST, "mixer-paste");
    let admitted = occupied::settled_frame(&pass, &mut view, base + 1, 1);
    let mut windows = vec![adopted_curve(admitted, Some(INITIAL))];

    let snapshot = mixer(cx, &project);
    let source = snapshot.channels[0].id.clone();
    let owner = snapshot.channels[1].post[0].id.clone();
    let (layer, id) = cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        let snapshot = doc.automation_snapshot();
        let parameter = snapshot
            .parameters
            .iter()
            .find(|p| p.owner == owner)
            .unwrap();
        (snapshot.layers[0].id.clone(), parameter.id.clone())
    });
    let automation = |view: &mut VisualTestContext, edit| {
        apply_typed(view, &shell, &project, |doc| {
            ProjectOperation::Automation(doc.automation_patch(layer.clone(), edit))
        });
    };
    let channel = |view: &mut VisualTestContext, edit| {
        apply_typed(view, &shell, &project, |doc| {
            ProjectOperation::Mixer(doc.mixer_patch(edit))
        });
    };
    let move_point = |view: &mut VisualTestContext, value| {
        automation(
            view,
            AutomationEdit::MovePoint {
                owner: owner.clone(),
                id: id.clone(),
                index: 0,
                time: 0.,
                value,
            },
        );
    };
    let mute = |view: &mut VisualTestContext, muted| {
        channel(
            view,
            MixerEdit::SetChannelGates {
                target: source.clone(),
                muted: Some(muted),
                solo: None,
            },
        );
    };
    let mut revision = base + 1;
    let mut check = |view: &mut VisualTestContext, stage, initial, muted, level| {
        revision += 1;
        cx.read(|cx| {
            let history = project.read(cx).history().unwrap();
            assert!(history.dirty());
            let doc = history.document();
            assert_eq!(doc.revision(), revision, "{stage}");
            let plan = doc.to_realtime_engine_plan().unwrap();
            let control = plan
                .controls
                .iter()
                .find(|c| c.owner == owner && c.parameter_id == id)
                .unwrap();
            assert!(control.manual_locked);
            assert_eq!(
                control.automation.as_ref().unwrap().points,
                [(0., initial), (4., 0.25)],
                "{stage}"
            );
        });
        let snapshot = mixer(cx, &project);
        assert_eq!(snapshot.channels[0].id, source);
        assert_eq!(snapshot.channels[0].level, level, "{stage}");
        assert_eq!(snapshot.channels[0].muted, muted, "{stage}");

        // Curve writes lack an adoption frame. Observe a settled interval while
        // the same voice is still sounding and use the absolute Score clock.
        let (_, end, _) = sample_window(&pass, view, stage, [initial; 2]);
        let last = windows.last().unwrap();
        let start = if muted && last.scale == 0. {
            // Inspect the entire interval across the point edit while muted.
            last.frames.end
        } else {
            end - RATE / 10
        };
        windows.push(CurveWindow {
            stage,
            frames: start..end,
            initial: Some(initial),
            scale: if muted { 0. } else { 10_f64.powf(level / 20.) },
        });
    };

    automation(
        &mut view,
        AutomationEdit::Assign {
            owner: owner.clone(),
            id: id.clone(),
            enable: true,
        },
    );
    check(&mut view, "assigned", INITIAL, false, 0.);
    if independent_controls {
        mute(&mut view, true);
        check(&mut view, "source muted", INITIAL, true, 0.);
        move_point(&mut view, EDITED);
        check(&mut view, "point edited under mute", EDITED, true, 0.);
        mute(&mut view, false);
        check(&mut view, "source reopened", EDITED, false, 0.);
        channel(
            &mut view,
            MixerEdit::SetChannelLevel {
                target: source.clone(),
                level: LEVEL,
            },
        );
        check(&mut view, "compiled fader changed", EDITED, false, LEVEL);
        move_point(&mut view, 0.5);
        check(&mut view, "point edited after fader", 0.5, false, LEVEL);
        assert_history(cx, &project, true, Some("Move Automation Point"));
        project_key(&mut view, "z");
        assert_history(cx, &project, true, Some("Set Channel Level"));
        check(&mut view, "point undone after fader", EDITED, false, LEVEL);
    } else {
        move_point(&mut view, EDITED);
        check(&mut view, "point edit", EDITED, false, 0.);
        project_key(&mut view, "z");
        check(&mut view, "Undo", INITIAL, false, 0.);
        project_key(&mut view, "shift-z");
        check(&mut view, "Redo", EDITED, false, 0.);
    }
    pass.finish(&mut view, 6.1);
    verify_curve(&path, windows);
}

fn apply_typed(
    view: &mut VisualTestContext,
    shell: &Entity<Workbench>,
    project: &Entity<ProjectEditor>,
    patch: impl FnOnce(&ProjectDocument) -> ProjectOperation,
) {
    view.update(|window, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let op = patch(doc);
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(op.into(), window, cx));
        });
    });
    view.run_until_parked();
}
