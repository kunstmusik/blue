//! An inserted Master Post writer joins the running Score clock on adoption.
mod sites;
use super::*;
use blue_data::project::ProjectChange;

fn paste(doc: &mut ProjectDocument, from: f64, to: f64) -> ProjectChange {
    paste_ramp(doc, from, to, 4.)
}

fn paste_ramp(doc: &mut ProjectDocument, from: f64, to: f64, seconds: f64) -> ProjectChange {
    paste_parameter(
        doc,
        &format!(
            r#"bdresolution="-1" automationEnabled="true">
           <line version="2" min="0" max="1">
           <linePoint x="0" y="{from}"/><linePoint x="{seconds}" y="{to}"/>
           </line></parameter>"#
        ),
    )
}

fn paste_parameter(doc: &mut ProjectDocument, parameter: &str) -> ProjectChange {
    let study = study_with(&INSERT.replace(r#"bdresolution="-1"/>"#, parameter));
    let master = study.mixer_snapshot().channels.pop().unwrap();
    let effect = study.copy_effect(&master.post[0].id).unwrap();
    let channel = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    edit(
        doc,
        MixerEdit::PasteEffect {
            channel,
            tap: MixerTap::Post,
            after: None,
            effect: doc.detached_effect_transfer(&effect.xml()).unwrap(),
        },
    )
}

fn adopt(doc: &ProjectDocument, audio: &mut Capture, revision: u64, inserted: bool) -> usize {
    let next = if inserted {
        doc.live_mixer_routing_with_inserted_gain(&audio.startup, &audio.plan)
    } else {
        doc.live_mixer_routing_update(&audio.startup)
    }
    .unwrap();
    let receipt = audio
        .run
        .publish_current_routing_and_effect(next, Arc::new(AtomicU32::new(doc.revision())))
        .unwrap()
        .unwrap();
    assert_eq!(receipt.revision, doc.revision());
    assert_eq!(receipt.audible_revision, revision);
    assert_eq!(receipt.sample_frame % QUANTUM, 0);
    assert!(audio.run.confirmed_manual_gains().is_empty());
    let window = master_windows(&mut audio.run, receipt.sample_frame);
    if !inserted {
        let startup = audio.changes[0].2;
        audio.changes.push(("undo", window, startup));
    }
    assert_eq!(audio.run.state().unwrap().pass_id, Some(audio.pass));
    receipt.sample_frame as usize
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn inserted_automated_gain_adopts_score_time_and_retires_its_writer_in_one_pass() {
    let mut doc = held(false);
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    let first = audio.changes[0].1;
    let paste_gain = paste(&mut doc, 0.75, 0.25);
    let install = adopt(&doc, &mut audio, 1, true);
    let redo = doc.replay(&paste_gain.inverse).unwrap();
    let removal = adopt(&doc, &mut audio, 2, false);
    let undo = doc.replay(&redo.inverse).unwrap();
    let restore = adopt(&doc, &mut audio, 3, true);
    doc.replay(&undo.inverse).unwrap();
    let retire = adopt(&doc, &mut audio, 4, false);

    // A new owner with an opposite slope exposes a leaked earlier writer
    // even when Redo itself restored the exact same parameter and curve.
    paste(&mut doc, 0.25, 0.75);
    let replacement = adopt(&doc, &mut audio, 5, true);
    let end = replacement + RATE / 8;
    assert!(end < 4 * RATE);
    audio.verify_with(|pcm| {
        let sample = |frame: usize, lane: usize| {
            let i = 16 + frame * 16 + lane * 8;
            f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
        };
        for (start, until, initial, slope) in [
            (install, removal, 0.75, -0.125),
            (restore, retire, 0.75, -0.125),
            (replacement, end, 0.25, 0.125),
        ] {
            // One value per k-block, mixed in with the native 10 ms
            // admission envelope. The held voice repeats every 50 ms.
            for frame in start..until {
                let block = frame - frame % QUANTUM as usize;
                let gain = initial + slope * block as f64 / RATE as f64;
                let wet = ((frame - start) as f64 / (RATE / 100 - 1) as f64).min(1.);
                let reference = first + (frame - first) % (RATE / 20);
                for lane in 0..2 {
                    let expected = sample(reference, lane) * (1. + (gain - 1.) * wet);
                    let actual = sample(frame, lane);
                    assert!(
                        (actual - expected).abs() < 1e-6,
                        "insert {start} lane {lane} frame {frame}: {actual} vs {expected}"
                    );
                }
            }
        }
    });
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn inserted_gain_curve_edit_and_undo_switch_both_lanes_on_one_score_block_each() {
    check_curve_edit(4., 0);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn inserted_gain_curve_edit_and_undo_replace_an_already_completed_writer() {
    // adopt waits 125 ms. The original line already holds its final value.
    check_curve_edit(0.1, 1);
}

fn replace_curve(doc: &ProjectDocument, audio: &mut Capture) -> (usize, usize) {
    let handle = audio.run.confirmed_inserted_gain().unwrap().clone();
    let candidate = doc
        .live_mixer_routing_with_inserted_gain(&audio.startup, &audio.plan)
        .unwrap();
    let before = audio.run.state().unwrap().sample_frames;
    audio
        .run
        .replace_inserted_gain_curve(&handle, candidate)
        .unwrap();
    let after = audio.run.state().unwrap();
    assert_eq!(after.pass_id, Some(audio.pass));
    assert!(audio.run.confirmed_manual_gains().is_empty());
    master_windows(&mut audio.run, after.sample_frames);
    (before as usize, after.sample_frames as usize)
}

fn check_curve_edit(seconds: f64, index: usize) {
    use blue_data::project::{AutomationEdit, ProjectOperation};

    let mut doc = held(false);
    let mut audio = Capture::start_with(&doc, level(-6.), false, true);
    let first = audio.changes[0].1;
    let pasted = paste_ramp(&mut doc, 0.875, 0.625, seconds);
    let install = adopt(&doc, &mut audio, 1, true);
    let lane = audio.run.confirmed_inserted_gain().unwrap().lane().clone();
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let change = |doc: &mut ProjectDocument, edit| {
        let patch = doc.automation_patch(layer.clone(), edit);
        doc.submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap()
    };
    let assigned = change(
        &mut doc,
        AutomationEdit::Assign {
            owner: lane.owner.clone(),
            id: lane.binding.parameter_id().to_owned(),
            enable: true,
        },
    );
    let moved = change(
        &mut doc,
        AutomationEdit::MovePoint {
            owner: lane.owner.clone(),
            id: lane.binding.parameter_id().to_owned(),
            index,
            time: if index == 0 { 0. } else { seconds },
            value: 0.125,
        },
    );

    let edit_window = replace_curve(&doc, &mut audio);
    assert_ne!(audio.run.confirmed_inserted_gain().unwrap().lane(), &lane);
    doc.replay(&moved.inverse).unwrap();
    let undo_window = replace_curve(&doc, &mut audio);
    assert_eq!(audio.run.confirmed_inserted_gain().unwrap().lane(), &lane);

    // Retirement must still be the second graph change in this pass.
    doc.replay(&assigned.inverse).unwrap();
    doc.replay(&pasted.inverse).unwrap();
    let retired = adopt(&doc, &mut audio, 2, false);
    audio.verify_with(|pcm| {
        let sample = |frame: usize, lane: usize| {
            let i = 16 + frame * 16 + lane * 8;
            f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
        };
        // An acknowledgement does not identify the adoption block. Classify
        // every complete block after the admission fade against both curves.
        let block = QUANTUM as usize;
        let start = (install + RATE / 100).next_multiple_of(block);
        assert!(start < edit_window.0 && edit_window.1 < undo_window.0);
        assert!(undo_window.1 + block < retired && retired < 3 * RATE);
        let mut switches = Vec::new();
        let mut edited = false;
        for frame in (start..retired).step_by(block) {
            let fraction = (frame as f64 / (RATE as f64 * seconds)).min(1.);
            let matches = |initial: f64, last: f64| {
                let gain = initial + (last - initial) * fraction;
                (frame..frame + block).all(|i| {
                    let reference = first + (i - first) % (RATE / 20);
                    (0..2)
                        .all(|lane| (sample(i, lane) - sample(reference, lane) * gain).abs() < 1e-6)
                })
            };
            let old = matches(0.875, 0.625);
            let new = if index == 0 {
                matches(0.125, 0.625)
            } else {
                matches(0.875, 0.125)
            };
            assert_ne!(old, new, "ambiguous or invalid stereo block at {frame}");
            if edited != new {
                switches.push(frame);
                edited = new;
            }
        }
        assert_eq!(switches.len(), 2, "{switches:?}");
        for (frame, (before, after)) in switches.into_iter().zip([edit_window, undo_window]) {
            assert!(
                (before..=after + block).contains(&frame),
                "{frame} outside {before}..{after} plus one block"
            );
        }
    });
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn inserted_gain_mode_release_and_undo_follow_the_elapsed_score_in_stereo() {
    check_released_gain(Release::ModeOnly);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn released_gain_knob_edit_undo_and_redo_ramp_on_the_same_stereo_voice_before_reassignment() {
    check_released_gain(Release::Commit);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn released_gain_preview_cancel_and_commit_preserve_stereo_until_undo_restores_the_curve() {
    check_released_gain(Release::Preview);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn inserted_stepped_gain_holds_edits_and_resumes_the_elapsed_plateau_after_preview() {
    check_released_gain(Release::SteppedPreview);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn inserted_decimal_gain_follows_both_slopes_and_resumes_after_off_grid_preview() {
    check_released_gain(Release::DecimalPreview);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn inserted_decimal_gain_joins_a_cut_score_and_undo_resumes_at_the_elapsed_beat() {
    check_released_gain(Release::CutPreview);
}

// Independently count tenths in thousandths of a unit, scaled by the
// segment length. Falling segments add 99 thousandths before flooring.
// A 33075-frame leg puts every interior threshold between 64-frame blocks.
fn decimal_gain(k: usize) -> f64 {
    const LEG: usize = 3 * RATE / 4;
    let offset = k % LEG;
    let scaled = match k / LEG {
        0 | 2 => 200 * LEG + 500 * offset,
        1 | 3 => (700 + 99) * LEG - 500 * offset,
        _ => 200 * LEG,
    };
    (scaled / (100 * LEG)) as f64 / 10.
}

#[derive(PartialEq)]
enum Release {
    CutPreview,
    DecimalPreview,
    SteppedPreview,
    ModeOnly,
    Commit,
    Preview,
}

fn check_released_gain(action: Release) {
    use blue_data::project::{AutomationEdit, ProjectOperation};

    let cut = action == Release::CutPreview;
    let mut doc = if cut {
        // A note starting before the cut is skipped. Start the same dry
        // oscillator at the cut, leaving the authored gain in Score beats.
        let xml = FIXTURE.replace("i1 0 6", "i1 0.25 5.75").replace(
            "</blueData>",
            "<renderStartTime>0.25</renderStartTime></blueData>",
        );
        held_from(&xml, false)
    } else {
        held(false)
    };
    let mut audio = Capture::start_with(&doc, level(-6.), false, true);
    let first = audio.changes[0].1;
    let origin = if cut { RATE / 4 } else { 0 };
    assert_eq!(audio.plan.render_start, origin as f64 / RATE as f64);
    // Even the highest point on this curve is below the authored knob.
    // At 44.1 kHz, 3.2 seconds is an exact block boundary. Allow
    // scheduling headroom for the preview and history round trips.
    const LAST_STEP: usize = 16 * RATE / 5;
    let stepped = action == Release::SteppedPreview;
    let decimal = cut || action == Release::DecimalPreview;
    let preview = matches!(
        action,
        Release::Preview | Release::SteppedPreview | Release::DecimalPreview | Release::CutPreview
    );
    let pasted = if decimal {
        paste_parameter(
            &mut doc,
            r#"bdresolution="0.10" automationEnabled="true" curve="LINEAR">
               <line version="2" min="0" max="1" bdresolution="0.10">
               <linePoint x="0" y="0.2"/><linePoint x="0.75" y="0.7"/>
               <linePoint x="1.5" y="0.2"/><linePoint x="2.25" y="0.7"/>
               <linePoint x="3" y="0.2"/>
               </line></parameter>"#,
        )
    } else if stepped {
        paste_parameter(
            &mut doc,
            r#"bdresolution="-1" automationEnabled="true" curve="STEP">
               <line version="2" min="0" max="1">
               <linePoint x="0" y="0.375"/><linePoint x="0.0625" y="0.25"/>
               <linePoint x="0.5" y="0.125"/><linePoint x="1" y="0.3125"/>
               <linePoint x="3.2" y="0.1875"/>
               </line></parameter>"#,
        )
    } else {
        paste(&mut doc, 0.375, 0.125)
    };
    let install = adopt(&doc, &mut audio, 1, true);
    let lane = audio.run.confirmed_inserted_gain().unwrap().lane().clone();
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let change = |doc: &mut ProjectDocument, edit| {
        let patch = doc.automation_patch(layer.clone(), edit);
        doc.submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap()
    };
    let id = lane.binding.parameter_id().to_owned();
    let assigned = change(
        &mut doc,
        AutomationEdit::Assign {
            owner: lane.owner.clone(),
            id: id.clone(),
            enable: true,
        },
    );
    // Wait on the engine clock so the second plateau boundary is heard
    // before editing its point. Undo the edit before releasing ownership.
    let point_windows = if stepped {
        assert!(install >= RATE / 16 && install + RATE / 100 < RATE / 2);
        master_windows(&mut audio.run, RATE as u64 / 2);
        let moved = change(
            &mut doc,
            AutomationEdit::MovePoint {
                owner: lane.owner.clone(),
                id: id.clone(),
                index: 2,
                time: 0.5,
                value: 0.5,
            },
        );
        let edited = replace_curve(&doc, &mut audio);
        doc.replay(&moved.inverse).unwrap();
        let undone = replace_curve(&doc, &mut audio);
        assert_eq!(audio.run.confirmed_inserted_gain().unwrap().lane(), &lane);
        Some((edited, undone))
    } else {
        None
    };
    if decimal {
        // The first turn lands at 0.5 s after the cut (0.75 s uncut).
        // Hear both directions before handing the knob to manual control.
        assert!(install + RATE / 100 < RATE / 2);
        master_windows(&mut audio.run, RATE as u64);
    }
    let removed = change(
        &mut doc,
        AutomationEdit::Remove {
            owner: lane.owner.clone(),
            id,
        },
    );
    let publish = |doc: &ProjectDocument, audio: &mut Capture, manual, amount_only| {
        let handle = audio.run.confirmed_inserted_gain().unwrap().clone();
        let before = audio.run.state().unwrap().sample_frames;
        if amount_only {
            let candidate = doc
                .live_mixer_inserted_gain_amount(&audio.startup, &audio.plan)
                .unwrap();
            audio
                .run
                .replace_inserted_gain_amount(&handle, candidate)
                .unwrap();
        } else {
            let candidate = doc
                .live_mixer_inserted_gain_mode(&audio.startup, &audio.plan)
                .unwrap();
            audio
                .run
                .replace_inserted_gain_mode(&handle, candidate)
                .unwrap();
        }
        let after = audio.run.state().unwrap();
        assert_eq!(after.pass_id, Some(audio.pass));
        assert!(audio.run.confirmed_manual_gains().is_empty());
        let current = audio.run.confirmed_inserted_gain().unwrap().lane();
        assert_eq!(current.manual_value, manual);
        assert_eq!(current.owner, lane.owner);
        master_windows(&mut audio.run, after.sample_frames);
        (before as usize, after.sample_frames as usize)
    };
    let fixed = 0.75;
    let release_window = publish(&doc, &mut audio, Some(fixed), false);
    let mut changes = vec![(release_window, fixed)];
    let released = audio.run.confirmed_inserted_gain().unwrap().clone();
    let value = 0.5;
    if preview {
        let revision = doc.revision();
        for amount in [Some(0.25), None, Some(0.625), Some(value)] {
            let before = audio.run.state().unwrap().sample_frames;
            audio
                .run
                .preview_inserted_gain_amount(&released, amount)
                .unwrap();
            let after = audio.run.state().unwrap();
            assert_eq!(after.pass_id, Some(audio.pass));
            assert_eq!(
                audio.run.confirmed_inserted_gain().unwrap().lane(),
                released.lane()
            );
            assert_eq!(doc.revision(), revision);
            master_windows(&mut audio.run, after.sample_frames);
            changes.push((
                (before as usize, after.sample_frames as usize),
                amount.unwrap_or(fixed),
            ));
        }
    }
    if action != Release::ModeOnly {
        let target = doc.mixer_snapshot().channels.pop().unwrap().post[0]
            .id
            .clone();
        let widget = doc.effect_snapshot(&target).unwrap().interface.widgets[1]
            .id
            .clone();
        let mut change = edit(
            &mut doc,
            MixerEdit::EditEffect {
                target,
                edits: vec![EffectEdit::Widget {
                    edit: BsbEdit::SetValue { widget, value },
                }],
            },
        );
        // A final Undo returns history to the point where removing the
        // assignment can itself be undone.
        for (step, target) in [value, fixed, value, fixed].into_iter().enumerate() {
            if step > 0 {
                change = doc.replay(&change.inverse).unwrap();
            }
            let window = publish(&doc, &mut audio, Some(target), true);
            // A matching commit must stay at the preview level throughout
            // delivery. Any brief return to the fixed amount fails the PCM scan.
            if !preview || step != 0 {
                changes.push((window, target));
            }
        }
    }
    if stepped {
        master_windows(&mut audio.run, RATE as u64);
    }
    doc.replay(&removed.inverse).unwrap();
    let restore_window = publish(&doc, &mut audio, None, false);
    assert_eq!(audio.run.confirmed_inserted_gain().unwrap().lane(), &lane);
    if preview {
        for amount in [Some(0.875), None] {
            assert!(matches!(
                audio.run.preview_inserted_gain_amount(&released, amount),
                Err(DeliveryError::InvalidInput(_))
            ));
        }
        let state = audio.run.state().unwrap();
        assert_eq!(state.pass_id, Some(audio.pass));
        master_windows(&mut audio.run, state.sample_frames);
    }
    if stepped || decimal {
        master_windows(&mut audio.run, LAST_STEP as u64);
    }
    doc.replay(&assigned.inverse).unwrap();
    doc.replay(&pasted.inverse).unwrap();
    let retired = adopt(&doc, &mut audio, 2, false);

    audio.verify_with(|pcm| {
        let block = QUANTUM as usize;
        let ramp = RATE / 100;
        let authored = |frame: usize| {
            let k = frame - frame % block;
            if decimal {
                // Floor the pass frame before adding the Score origin.
                // The cut is 11025 frames, deliberately off the k-grid.
                decimal_gain(k + origin)
            } else if !stepped {
                0.375 - 0.25 * k as f64 / (4 * RATE) as f64
            } else if k < RATE / 2 {
                0.25
            } else if k < RATE {
                0.125
            } else if k < LAST_STEP {
                0.3125
            } else {
                0.1875
            }
        };
        let sample = |frame: usize, lane: usize| {
            let i = 16 + frame * 16 + lane * 8;
            f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
        };
        let matches = |frame: usize, gain: f64| {
            let reference = first + (frame - first) % (RATE / 20);
            (0..2).all(|lane| (sample(frame, lane) - sample(reference, lane) * gain).abs() < 1e-6)
        };
        // Replies bracket the switch but do not report its frame. Locate
        // the first changed block, then check both lanes including its onset.
        let locate = |(before, after): (usize, usize), prior: &dyn Fn(usize) -> f64| {
            (before.next_multiple_of(block)..=after + block)
                .step_by(block)
                .find(|&start| !(start..start + block).all(|i| matches(i, prior(i))))
                .unwrap_or_else(|| panic!("missing gain change near {before}..{after}"))
        };
        assert!(install + ramp < release_window.0);
        assert!(
            restore_window.1 + block < retired
                && retired < if stepped || decimal { 4 } else { 3 } * RATE
        );
        // 0.5 s falls inside a block. The old plateau must last until
        // the first block at or beyond that point, with no interpolation.
        let edited_range = point_windows.map(|(edited, undone)| {
            let start = locate(edited, &authored);
            let end = locate(undone, &|_| 0.5);
            assert!((RATE / 2).next_multiple_of(block) < start && start < end);
            assert!(end + block < release_window.0 && restore_window.0 > RATE);
            start..end
        });
        let curve = |frame: usize| {
            if edited_range
                .as_ref()
                .is_some_and(|range| range.contains(&frame))
            {
                0.5
            } else {
                authored(frame)
            }
        };
        let mut transitions = Vec::new();
        let mut prior = None;
        for (window, target) in changes {
            let start = locate(window, &|i| prior.unwrap_or_else(|| curve(i)));
            let from = prior.unwrap_or_else(|| curve(start - block));
            transitions.push((start, from, target));
            prior = Some(target);
        }
        let restore = locate(restore_window, &|_| fixed);
        let release = transitions[0].0;
        if decimal {
            let last = 3 * RATE - origin;
            assert!(release > RATE && restore + block < last && retired > last);
            assert!(
                (restore..retired)
                    .step_by(block)
                    .any(|frame| curve(frame) != curve(restore)),
                "restored line must advance before retirement"
            );
        }
        if stepped {
            assert!(restore + block < LAST_STEP && LAST_STEP + block < retired);
        }
        for (i, &(start, _, _)) in transitions.iter().enumerate() {
            let end = transitions.get(i + 1).map_or(restore, |change| change.0);
            assert!(start + ramp < end, "{transitions:?}, restore at {restore}");
        }
        for frame in install..retired {
            let gain = if frame < release {
                let wet = ((frame - install) as f64 / (ramp - 1) as f64).min(1.);
                1. + (curve(frame) - 1.) * wet
            } else if frame < restore {
                let &(start, from, to) = transitions
                    .iter()
                    .rev()
                    .find(|change| change.0 <= frame)
                    .unwrap();
                let weight = ((frame - start) as f64 / (ramp - 1) as f64).min(1.);
                from + (to - from) * weight
            } else {
                curve(frame)
            };
            assert!(
                matches(frame, gain),
                "stereo mismatch at {frame}, gain {gain}, release {release}, restore {restore}"
            );
        }
    });
}
