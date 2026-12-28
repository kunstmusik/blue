//! One ordinary Score voice holds through deletion, Undo and Redo. The new
//! Subchannel feeds an earlier strip, so processing in list order
//! instead of dependency order would lose the outgoing Sends.
use super::*;
use blue_data::project::{EditError, MixerRoutingIssue, ProjectOperation};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Case {
    Main,
    Pre,
    Post,
    Disabled,
    Outgoing,
    Combined,
}

struct Mix {
    removed: f64,
    restored: f64,
    outgoing: f64,
    input: f64,
}

fn connect(doc: &mut ProjectDocument, case: Case) -> Mix {
    edit(doc, MixerEdit::AddSubchannel {});
    let [source, downstream, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    edit(
        doc,
        MixerEdit::SetChannelLevel {
            target: room.id.clone(),
            level: -9.,
        },
    );
    let dry = level(-6.);
    let wet = level(-9.);
    let mut direct = dry;
    let mut input = 0.;
    if matches!(case, Case::Main | Case::Outgoing | Case::Combined) {
        edit(
            doc,
            MixerEdit::SetOutput {
                target: source.id.clone(),
                destination: room.id.clone(),
            },
        );
        input += dry;
        direct = 0.;
    }
    if matches!(case, Case::Pre | Case::Combined) {
        add_send(doc, &source.id, MixerTap::Pre, &room.id, 0.25);
        input += 0.25;
    }
    if matches!(case, Case::Post | Case::Combined) {
        add_send(doc, &source.id, MixerTap::Post, &room.id, 0.125);
        input += dry * 0.125;
    }
    if case == Case::Combined {
        // Keep an unrelated destination between two redirected Post Sends.
        add_send(doc, &source.id, MixerTap::Post, &downstream.id, 0.0625);
        direct += dry * 0.0625 * level(-6.);
        add_send(doc, &source.id, MixerTap::Post, &room.id, 0.1875);
        input += dry * 0.1875;
    }
    if matches!(case, Case::Disabled | Case::Combined) {
        let target = add_send(doc, &source.id, MixerTap::Pre, &room.id, 0.375);
        edit(
            doc,
            MixerEdit::SetEntryEnabled {
                target,
                enabled: false,
            },
        );
    }
    let outgoing = if matches!(case, Case::Outgoing | Case::Combined) {
        add_send(doc, &room.id, MixerTap::Pre, &downstream.id, 0.125);
        add_send(doc, &room.id, MixerTap::Post, &downstream.id, 0.5);
        if case == Case::Combined {
            let target = add_send(doc, &room.id, MixerTap::Post, &downstream.id, 0.25);
            edit(
                doc,
                MixerEdit::SetEntryEnabled {
                    target,
                    enabled: false,
                },
            );
        }
        input * (0.125 + wet * 0.5) * level(-6.)
    } else {
        0.
    };
    Mix {
        removed: direct + input,
        restored: direct + input * wet + outgoing,
        outgoing,
        input,
    }
}

// Compare the last block, the entire correction and the first settled
// blocks with the held oscillator exactly 22 periods earlier. Only restored
// outgoing Sends start a new 5 ms gate. Retargeted Sends already have one.
fn verify_edges(pcm: &[u8], frame: usize, prior: f64, next: f64, added: f64, smooth: bool) {
    verify_stereo_edges(pcm, frame, [prior; 2], [next; 2], added, smooth);
}

pub(super) fn verify_stereo_edges(
    pcm: &[u8],
    frame: usize,
    previous: [f64; 2],
    current: [f64; 2],
    added: f64,
    smooth: bool,
) {
    let sample = |n: usize, lane: usize| {
        let index = 16 + n * 16 + lane * 8;
        f64::from_le_bytes(pcm[index..index + 8].try_into().unwrap())
    };
    let last = RATE / 100 - 1;
    let block = QUANTUM as usize;
    for lane in 0..2 {
        let prior = previous[lane];
        let next = current[lane];
        let raw = |n: usize| sample(n - RATE / 20, lane) / prior;
        let mix = |age: usize| {
            let gate = ((age / block + 1) as f64 * block as f64 / (0.005 * RATE as f64)).min(1.);
            raw(frame + age) * (next - added * (1. - gate))
        };
        let correction = if smooth {
            raw(frame - 1) * prior - mix(0)
        } else {
            0.
        };
        for n in frame - block..frame + last + 2 * block {
            let expected = if n < frame {
                raw(n) * prior
            } else {
                let age = n - frame;
                mix(age) + correction * last.saturating_sub(age) as f64 / last as f64
            };
            let heard = sample(n, lane);
            assert!(
                (heard - expected).abs() < 1e-5,
                "adoption {frame}, frame {n}, lane {lane}: {heard} vs {expected}"
            );
        }
    }
}

fn exercise(mut doc: ProjectDocument, mut audio: Capture, case: Case, mix: &Mix) {
    let original = doc.mixer_snapshot();
    let [_, downstream, room, _] = original.channels.as_slice() else {
        panic!("expected two Subchannels")
    };
    if mix.outgoing > 0. {
        let cycle = doc.mixer_patch(MixerEdit::SetOutput {
            target: downstream.id.clone(),
            destination: room.id.clone(),
        });
        let revision = doc.revision();
        assert!(matches!(
            doc.submit(ProjectOperation::Mixer(cycle)),
            Err(EditError::MixerRouting(MixerRoutingIssue::Feedback))
        ));
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.mixer_snapshot(), original);
    }
    let compiled = audio
        .startup
        .dynamic_route_keys()
        .unwrap()
        .contains(&room.id);
    let mut transitions = Vec::new();
    let mut redo = None;
    for _ in 0..2 {
        let old = audio.run.confirmed_dynamic_routes().unwrap();
        let retired: Vec<_> = old
            .iter()
            .filter(|c| {
                c.target().owner == room.id
                    || room
                        .pre
                        .iter()
                        .chain(&room.post)
                        .any(|e| e.id == c.target().owner)
            })
            .collect();
        // Only a Subchannel added during playback has a dynamic fader.
        assert_eq!(
            retired.len(),
            room.pre.len() + room.post.len() + usize::from(!compiled)
        );
        let removed = match redo.take() {
            None => edit(
                &mut doc,
                MixerEdit::RemoveSubchannel {
                    target: room.id.clone(),
                },
            ),
            Some(inverse) => doc.replay(&inverse).unwrap(),
        };
        // A stale publication cannot retire the current owners or consume
        // an audible revision. The valid removal must still succeed.
        let candidate = doc.live_mixer_routing_update(&audio.startup).unwrap();
        assert!(matches!(
            audio.run.publish_current_routing_and_effect(
                candidate,
                Arc::new(AtomicU32::new(doc.revision() + 1))
            ),
            Err(DeliveryError::Fenced)
        ));
        audio.adopt(&doc, "surviving inputs to Master", mix.removed);
        let adoption = |capture: &Capture| capture.changes.last().unwrap().1 + RATE / 20 - RATE / 8;
        transitions.push((adoption(&audio), false));
        let surviving = audio.run.confirmed_dynamic_routes().unwrap();
        assert_eq!(surviving.len() + retired.len(), old.len());
        for control in surviving.iter() {
            assert!(old.iter().any(|c| c.target() == control.target()));
        }
        for control in &retired {
            assert!(
                !surviving
                    .iter()
                    .any(|c| c.target().owner == control.target().owner)
            );
            assert!(matches!(
                audio.run.write_dynamic_mixer_control(control, 0.),
                Err(DeliveryError::Fenced)
            ));
        }
        let restore = doc.replay(&removed.inverse).unwrap();
        redo = Some(restore.inverse);
        assert_eq!(doc.mixer_snapshot(), original);
        audio.adopt(&doc, "Undo with original taps", mix.restored);
        transitions.push((adoption(&audio), true));
        let current = audio.run.confirmed_dynamic_routes().unwrap();
        for control in retired {
            let target = current
                .iter()
                .find(|c| c.target().owner == control.target().owner)
                .unwrap()
                .target();
            assert_eq!(target.parameter_id, control.target().parameter_id);
            assert_ne!(target.incarnation, control.target().incarnation);
            assert!(matches!(
                audio.run.write_dynamic_mixer_control(control, 0.),
                Err(DeliveryError::Fenced)
            ));
        }
    }
    if matches!(case, Case::Disabled | Case::Combined) {
        let target = original.channels[0].pre.last().unwrap().id.clone();
        edit(
            &mut doc,
            MixerEdit::SetEntryEnabled {
                target,
                enabled: true,
            },
        );
        let contribution = 0.375
            * (level(-9.)
                + if mix.outgoing > 0. {
                    (0.125 + level(-9.) * 0.5) * level(-6.)
                } else {
                    0.
                });
        audio.adopt(
            &doc,
            "restored disabled Pre enabled",
            mix.restored + contribution,
        );
        audio.check_added_path(mix.restored, contribution);
        if case == Case::Combined {
            let target = room.post[1].id.clone();
            edit(
                &mut doc,
                MixerEdit::SetEntryEnabled {
                    target,
                    enabled: true,
                },
            );
            let prior = mix.restored + contribution;
            let added = (mix.input + 0.375) * level(-9.) * 0.25 * level(-6.);
            audio.adopt(&doc, "restored outgoing Post enabled", prior + added);
            audio.check_added_path(prior, added);
        }
    }
    if case == Case::Outgoing {
        let controls = audio.run.confirmed_dynamic_routes().unwrap();
        let restored = controls
            .iter()
            .find(|c| c.target().owner == room.post[0].id)
            .unwrap();
        audio
            .run
            .write_dynamic_mixer_control(restored, 0.25)
            .unwrap();
        let state = audio.run.state().unwrap();
        assert_eq!(state.pass_id, Some(audio.pass));
        let start = master_windows(&mut audio.run, state.sample_frames);
        audio.changes.push((
            "restored Post preview",
            start,
            [mix.restored - level(-6.) * level(-9.) * 0.25 * level(-6.); 2],
        ));
    }
    audio.verify_with(|pcm| {
        for (frame, restoring) in transitions {
            if restoring {
                verify_edges(
                    pcm,
                    frame,
                    mix.removed,
                    mix.restored,
                    mix.outgoing,
                    case != Case::Disabled,
                );
            } else {
                verify_edges(pcm, frame, mix.restored, mix.removed, 0., true);
            }
        }
    });
}

fn study(case: Case) {
    let mut doc = held(false);
    let mut audio = Capture::start_with(&doc, level(-6.), true, true);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    audio.adopt(&doc, "empty downstream Subchannel", level(-6.));
    let target = doc.mixer_snapshot().channels[1].id.clone();
    edit(&mut doc, MixerEdit::SetChannelLevel { target, level: -6. });
    audio.adopt(&doc, "downstream level", level(-6.));
    let mix = connect(&mut doc, case);
    audio.adopt(&doc, "new Subchannel", mix.restored);
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    exercise(doc, audio, case, &mix);

    let mut saved = ProjectDocument::default();
    assert!(saved.load_xml(&xml, "saved.blue", "saved").ok);
    let fresh = Capture::start_with(&saved, mix.restored, true, true);
    exercise(saved, fresh, case, &mix);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn remove_and_restore_main() {
    study(Case::Main);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn remove_and_restore_pre() {
    study(Case::Pre);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn remove_and_restore_post() {
    study(Case::Post);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn remove_and_restore_disabled() {
    study(Case::Disabled);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn remove_and_restore_outgoing() {
    study(Case::Outgoing);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn remove_and_restore_combined() {
    study(Case::Combined);
}
