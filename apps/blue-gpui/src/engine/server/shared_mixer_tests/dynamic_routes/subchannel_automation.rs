//! Two controls on one new Subchannel, alongside a new Pre Send.
use super::*;
use blue_data::project::{AutomationEdit, MixerPanControl};

#[derive(Clone, Copy)]
enum Lane {
    Level,
    Balance,
    Amount,
}

impl Lane {
    fn target(self, doc: &ProjectDocument) -> (String, String) {
        let channels = doc.mixer_snapshot().channels;
        let pan = match self {
            Self::Amount => {
                let entry = &channels[0].pre[0];
                return (
                    entry.id.clone(),
                    entry.send.as_ref().unwrap().parameter_id.clone(),
                );
            }
            Self::Level => None,
            Self::Balance => Some(MixerPanControl::Position),
        };
        let room = &channels[1].id;
        (
            room.clone(),
            doc.mixer_control_parameter_id(room, pan)
                .unwrap()
                .to_owned(),
        )
    }

    fn manual(self) -> f64 {
        match self {
            Self::Level => -9.,
            Self::Balance => 0.5,
            Self::Amount => 0.25,
        }
    }

    fn targets(self, doc: &ProjectDocument, value: f64) -> Vec<(String, String, f64)> {
        let (owner, id) = self.target(doc);
        vec![(owner, id, value)]
    }
}

#[derive(Clone, Copy)]
enum Action {
    Setup(usize),
    Drag(Lane, f64),
    Select(Lane),
    Assign(Lane),
    Ramp(Lane, f64, f64),
    Move(Lane, f64),
    Release(Lane),
    Mute(bool),
    AddSubchannel,
    ParallelLevel(f64),
    AddPost,
    PostAmount(f64),
    Undo,
    Redo,
}

use Action::*;
use Lane::*;

fn commit(history: &mut ProjectHistory, action: Action) {
    let doc = history.document();
    let (op, label) = match action {
        Setup(index) => return step(history, index),
        Drag(..) => unreachable!(),
        Undo | Redo => {
            history.travel(matches!(action, Redo)).unwrap().unwrap();
            return;
        }
        AddSubchannel | ParallelLevel(_) | AddPost | PostAmount(_) => {
            let channels = doc.mixer_snapshot().channels;
            let edit = match action {
                AddSubchannel => MixerEdit::AddSubchannel {},
                ParallelLevel(level) => MixerEdit::SetChannelLevel {
                    target: channels[2].id.clone(),
                    level,
                },
                AddPost => MixerEdit::AddSend {
                    channel: channels[0].id.clone(),
                    tap: MixerTap::Post,
                    destination: channels[2].id.clone(),
                },
                PostAmount(amount) => MixerEdit::SetSendAmount {
                    target: channels[0].post[0].id.clone(),
                    amount,
                },
                _ => unreachable!(),
            };
            let label = edit.label();
            (ProjectOperation::Mixer(doc.mixer_patch(edit)), label)
        }
        Mute(muted) => {
            let edit = MixerEdit::SetChannelGates {
                target: doc.mixer_snapshot().channels[1].id.clone(),
                muted: Some(muted),
                solo: None,
            };
            let label = edit.label();
            (ProjectOperation::Mixer(doc.mixer_patch(edit)), label)
        }
        Select(lane) | Assign(lane) | Ramp(lane, _, _) | Move(lane, _) | Release(lane) => {
            let (owner, id) = lane.target(doc);
            // These times are relative to the pass, even for a point
            // added after the playhead has already moved beyond it.
            let edit = match action {
                Select(_) => AutomationEdit::Select { owner, id },
                Assign(_) => AutomationEdit::Assign {
                    owner,
                    id,
                    enable: true,
                },
                Ramp(_, time, value) => AutomationEdit::InsertPoint {
                    owner,
                    id,
                    index: 1,
                    time,
                    value,
                },
                Move(_, value) => AutomationEdit::MovePoint {
                    owner,
                    id,
                    index: 1,
                    time: 2.,
                    value,
                },
                Release(_) => AutomationEdit::Remove { owner, id },
                _ => unreachable!(),
            };
            let label = edit.label();
            let patch = doc.automation_patch(doc.automation_snapshot().layers[0].id.clone(), edit);
            (ProjectOperation::Automation(patch), label)
        }
    };
    history.perform(op, label, &[], None).unwrap().unwrap();
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn held_score_follows_subchannel_level_balance_and_send_automation() {
    let source = gain(-6.);
    // Both the source and its Pre Send feed the Subchannel. Balance
    // attenuates one side linearly, without mixing the two input tones.
    let mix = |db, position: f64, amount| {
        let total = (source + amount) * gain(db);
        [
            total * (2. * (1. - position)).min(1.),
            total * (2. * position).min(1.),
        ]
    };
    let manual = mix(-9., 0.5, 0.25);
    let held = mix(-3., 0.75, 0.625);
    let actions = [
        (Setup(0), [source; 2]),
        (Setup(1), [source; 2]),
        (Setup(2), [source; 2]),
        (Setup(3), mix(-9., 0.5, 0.)),
        (Setup(4), mix(-9., 0.5, 1.)),
        (Setup(5), manual),
        (Drag(Level, -15.), mix(-15., 0.5, 0.25)),
        (Assign(Level), manual),
        (Ramp(Level, 2., -12.), mix(-12., 0.5, 0.25)),
        (Drag(Balance, 0.875), mix(-12., 0.875, 0.25)),
        (Assign(Balance), mix(-12., 0.5, 0.25)),
        (Ramp(Balance, 2., 0.25), mix(-12., 0.25, 0.25)),
        (Assign(Amount), mix(-12., 0.25, 0.25)),
        (Ramp(Amount, 2., 0.625), mix(-12., 0.25, 0.625)),
        (Select(Level), mix(-12., 0.25, 0.625)),
        (Move(Level, -3.), mix(-3., 0.25, 0.625)),
        (Undo, mix(-12., 0.25, 0.625)),
        (Redo, mix(-3., 0.25, 0.625)),
        (Select(Balance), mix(-3., 0.25, 0.625)),
        (Move(Balance, 0.75), held),
        (Undo, mix(-3., 0.25, 0.625)),
        (Redo, held),
        (Mute(true), [0.; 2]),
        (Mute(false), held),
        (Release(Level), mix(-9., 0.75, 0.625)),
        (Undo, held),
        (Redo, mix(-9., 0.75, 0.625)),
        (Drag(Level, -6.), mix(-6., 0.75, 0.625)),
        (Release(Balance), mix(-9., 0.5, 0.625)),
        (Undo, mix(-9., 0.75, 0.625)),
        (Redo, mix(-9., 0.5, 0.625)),
        (Drag(Balance, 0.125), mix(-9., 0.125, 0.625)),
        (Release(Amount), manual),
    ];
    verify_held_automation(actions);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn held_score_keeps_completed_lanes_while_editing_a_parallel_send() {
    let source = gain(-6.);
    // The original input and Pre Send go through one automated Subchannel.
    // Only the new Post Send traverses the second, unpanned Subchannel.
    let main = |db, pre| (source + pre) * gain(db);
    let old = main(-9., 0.25);
    let amount = main(-9., 0.625);
    let automated = main(-12., 0.625);
    let alongside = |main, extra| [main + extra, 0.5 * main + extra];
    let post = |db, amount| source * gain(db) * amount;
    let quiet = post(-12., 0.75);
    let dry = alongside(automated, 0.);
    let wet = alongside(automated, post(-12., 1.));
    let revised = alongside(automated, quiet);
    verify_held_automation([
        (Setup(0), [source; 2]),
        (Setup(1), [source; 2]),
        (Setup(2), [source; 2]),
        (Setup(3), [main(-9., 0.); 2]),
        (Setup(4), [main(-9., 1.); 2]),
        (Setup(5), [old; 2]),
        (Assign(Amount), [old; 2]),
        (Ramp(Amount, 2., 0.625), [amount; 2]),
        (Assign(Level), [amount; 2]),
        (Ramp(Level, 2., -12.), [automated; 2]),
        (Assign(Balance), [automated; 2]),
        (Ramp(Balance, 2., 0.25), dry),
        (AddSubchannel, dry),
        (ParallelLevel(-12.), dry),
        (AddPost, wet),
        (Undo, dry),
        (Redo, wet),
        (PostAmount(0.75), revised),
        (ParallelLevel(-3.), alongside(automated, post(-3., 0.75))),
        (Undo, revised),
        (Redo, alongside(automated, post(-3., 0.75))),
        (ParallelLevel(-12.), revised),
        (Mute(true), [quiet; 2]),
        (Mute(false), revised),
        (Select(Amount), revised),
        (Move(Amount, 0.125), alongside(main(-12., 0.125), quiet)),
        (Release(Amount), alongside(main(-12., 0.25), quiet)),
        (Release(Level), alongside(old, quiet)),
        (Release(Balance), [old + quiet; 2]),
    ]);
}

const STEP: f64 = 0.5;

fn capture_automation(actions: &[Action]) -> [Vec<f64>; 2] {
    let dir = tempfile::tempdir().unwrap();
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("subchannel-automation.pcm"));
    let mut history = ProjectHistory::new(held_score(
        (actions.len() as f64 * STEP).ceil() as u32 + 1,
        r#"<mixer panningEnabled="true" panLawDb="-3">"#,
    ));
    let doc = history.document();
    let request = play_as_workbench(
        &mut player,
        doc,
        PlaybackSnapshot::for_test(doc.clone(), false),
    );
    assert_dynamic(&request);
    let mut run = None;
    let mut index = 0;
    let mut gesture: Option<(Lane, crate::engine::Preview)> = None;
    let stereo = perform_stereo(&mut player, request, |player, elapsed| {
        if index == actions.len() || elapsed < STEP * (index + 1) as f64 {
            return;
        }
        let server = player.server.as_ref().unwrap();
        let token = server.token();
        let (first, epoch) = run.get_or_insert_with(|| (token.clone(), server.latest.epoch));
        assert!(Arc::ptr_eq(first, &token));
        assert_eq!(*epoch, server.latest.epoch);
        let action = actions[index];
        if let Drag(lane, value) = action {
            let doc = history.document();
            let lease = player
                .preview(
                    doc.document_id(),
                    doc.revision(),
                    lane.targets(doc, lane.manual()),
                )
                .unwrap_or_else(|| panic!("no lease at {index}: {}", player.messages()));
            assert!(lease.update(lane.targets(doc, value)));
            gesture = Some((lane, lease));
        } else {
            commit(&mut history, action);
            let kind = history.live_change(matches!(action, Undo)).unwrap();
            let doc = history.document();
            let notice = player.reconcile(Some((doc, kind)));
            assert_eq!(notice, None, "stage {index}: {}", player.messages());
            if let Some((lane, stale)) = gesture.take() {
                assert!(!stale.update(lane.targets(doc, lane.manual())));
            }
            if let Assign(lane) = action {
                assert!(
                    player
                        .preview(
                            doc.document_id(),
                            doc.revision(),
                            lane.targets(doc, lane.manual())
                        )
                        .is_none()
                );
            }
        }
        index += 1;
    });
    assert_eq!(index, actions.len());
    let messages = player.messages().to_lowercase();
    assert!(
        !messages.contains("next play") && !messages.contains("deferred"),
        "{messages}"
    );

    stereo
}

fn verify_held_automation<const N: usize>(actions: [(Action, [f64; 2]); N]) {
    let stereo = capture_automation(&actions.map(|(action, _)| action));
    let mut left = vec![1.];
    let mut right = vec![1.];
    for (_, [l, r]) in actions {
        left.push(l);
        right.push(r);
    }
    verify_stereo_windows(&stereo, [&left, &right], STEP, 0.3125);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn held_score_follows_a_moving_send_curve_across_parallel_route_adoption() {
    // The newly assigned Pre amount rises from 0.25 at beat zero to
    // 0.875 at 6.5. The parallel Post is present in windows 11 and 13.
    let stereo = capture_automation(&[
        Setup(0),
        Setup(1),
        Setup(2),
        Setup(3),
        Setup(4),
        Setup(5),
        Assign(Amount),
        Ramp(Amount, 6.5, 0.875),
        AddSubchannel,
        ParallelLevel(-12.),
        AddPost,
        Undo,
        Redo,
        Release(Amount),
    ]);
    let source = gain(-6.);
    for signal in &stereo {
        let dry = window(signal, 0.3125, 0.125);
        for i in 8..=14 {
            let start = i as f64 * STEP + 0.3125;
            let post = if matches!(i, 11 | 13 | 14) {
                source * gain(-12.)
            } else {
                0.
            };
            let error = window(signal, start, 0.125)
                .iter()
                .zip(dry)
                .enumerate()
                .map(|(n, (sample, reference))| {
                    let t = start + n as f64 / RATE as f64;
                    let pre = if i == 14 {
                        0.25
                    } else {
                        0.25 + 0.625 * (t / 6.5).min(1.)
                    };
                    let scale = (source + pre) * gain(-9.) + post;
                    (sample - reference * scale).abs()
                })
                .fold(0., f64::max);
            // Allow for a 64-frame control block and alignment to the first
            // nonzero sample. Resetting or freezing the ramp fails this bound.
            println!("moving Send window {i} peak error {error}");
            assert!(error < 1e-5, "moving Send window {i}: {error}");
        }
    }
}
