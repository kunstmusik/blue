//! Paste a curve into an empty Master Post, then revisit it on the same pass.
use super::*;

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
    const POST: &str = "mixer-chain-1-post";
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
            frames.into_iter().zip([Some(0.75), None, Some(0.75)]),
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

fn verify_curve(path: &Path, frames: impl Iterator<Item = (usize, Option<f64>)>) {
    const RATE: usize = 48_000;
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
    for (start, initial) in frames {
        assert!(start >= previous);
        previous = start + RATE / 8;
        // Skip the admission fade. Both active windows must follow absolute
        // Score blocks, even though Redo installs the curve much later.
        let end = start + RATE / 8;
        assert!(end < 4 * RATE && end <= pcm.len());
        for (n, frame) in pcm.iter().enumerate().take(end).skip(start + RATE / 40) {
            let block = n - n % 64;
            let gain = if let Some(initial) = initial {
                initial + (0.25 - initial) * block as f64 / (4 * RATE) as f64
            } else {
                1.
            };
            let pulse = if n.is_multiple_of(64) {
                0.15625
            } else {
                0.03125
            };
            let witness = (n % 1024) as f64 / (1024. * 256.);
            let input = [pulse + witness, pulse * 0.5 - witness];
            for (sample, raw) in frame.as_chunks::<8>().0.iter().zip(input) {
                let actual = f64::from_le_bytes(*sample);
                let expected = raw * gain;
                assert!(
                    (actual - expected).abs() < 1e-6,
                    "adoption {start} frame {n}: {actual} vs {expected}"
                );
            }
        }
    }
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio and temporary capture only"]
fn automated_gain_point_playback(cx: &mut TestAppContext) {
    use blue_data::project::{AutomationEdit, ProjectOperation};
    const POST: &str = "mixer-chain-1-post";
    let xml = insertion::empty_study().replace("i1 0 4 0.5 0", "i1 0 4 1 0");
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &xml, POST);
    let base = seed_gain(&mut view, &project, &automated_gain());
    let path = dir.path().join("gain-point.pcm");
    let pass = Performance::start(&shell, &mut view, &path);
    insertion::command(&mut view, POST, "mixer-paste");
    let admitted = occupied::settled_frame(&pass, &mut view, base + 1, 1);
    let mut samples = vec![(admitted, Some(0.75))];
    let owner = mixer(cx, &project).channels[1].post[0].id.clone();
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
    let command = |view: &mut VisualTestContext, edit| {
        view.update(|window, cx| {
            let doc = project.read(cx).history().unwrap().document();
            let op = ProjectOperation::Automation(doc.automation_patch(layer.clone(), edit));
            shell.update(cx, |shell, cx| {
                assert!(shell.apply_project_command(op.into(), window, cx));
            });
        });
        view.run_until_parked();
    };
    command(
        &mut view,
        AutomationEdit::Assign {
            owner: owner.clone(),
            id: id.clone(),
            enable: true,
        },
    );
    for (index, initial) in [0.75, 0.125, 0.75, 0.125].into_iter().enumerate() {
        match index {
            0 => {}
            1 => command(
                &mut view,
                AutomationEdit::MovePoint {
                    owner: owner.clone(),
                    id: id.clone(),
                    index: 0,
                    time: 0.,
                    value: initial,
                },
            ),
            2 => project_key(&mut view, "z"),
            _ => project_key(&mut view, "shift-z"),
        }
        cx.read(|cx| {
            let doc = project.read(cx).history().unwrap().document();
            assert_eq!(doc.revision(), base + 2 + index as u32);
            let plan = doc.to_realtime_engine_plan().unwrap();
            let control = plan
                .controls
                .iter()
                .find(|c| c.owner == owner && c.parameter_id == id)
                .unwrap();
            assert!(control.manual_locked);
            assert_eq!(
                control.automation.as_ref().unwrap().points,
                [(0., initial), (4., 0.25)]
            );
        });
        // Curve ACKs do not identify an adoption block. Measure a settled
        // interval well after the edit, while the same voice still sounds.
        let (_, end, _) = sample_window(&pass, &mut view, "point edit", [initial; 2]);
        samples.push((end - 6000, Some(initial)));
    }
    pass.finish(&mut view, 6.1);
    verify_curve(&path, samples.into_iter());
}
