use super::{click, setup};
use crate::project::{InstrumentTab, ProjectEditor};
use gpui_kit::component::WindowExt;
use gpui_kit::{
    self as gpui, EntityInputHandler, Modifiers, MouseButton, TestAppContext, VisualTestContext,
    point, px,
};

fn create(view: &mut VisualTestContext) {
    click(view, "orchestra-add");
    click(view, "orchestra-add-blue-x7");
    click(view, "instrument-3");
    assert!(view.debug_bounds("blue-x7-editor").is_some());
}

fn fixed(project: &ProjectEditor, key: &str) -> i64 {
    let id = project.selected_instrument().unwrap();
    project
        .history()
        .unwrap()
        .document()
        .blue_x7(id)
        .unwrap()
        .controls
        .into_iter()
        .find(|value| value.key == key)
        .unwrap()
        .value
}

#[gpui::test]
fn blue_x7_authoring_publishes_original_assignment_through_history(cx: &mut TestAppContext) {
    let (dir, _, project, mut view) = setup(cx);
    create(&mut view);
    let id = cx.read(|cx| {
        let project = project.read(cx);
        assert_eq!(fixed(project, "common.algorithm"), 19);
        project.selected_instrument().unwrap().to_owned()
    });
    click(&mut view, "common.feedback");
    view.simulate_keystrokes("3 enter");
    view.run_until_parked();
    cx.read(|cx| assert_eq!(fixed(project.read(cx), "common.feedback"), 3));
    click(&mut view, "blue-x7-undo");
    cx.read(|cx| assert_eq!(fixed(project.read(cx), "common.feedback"), 6));
    click(&mut view, "blue-x7-redo");
    cx.read(|cx| assert_eq!(fixed(project.read(cx), "common.feedback"), 3));
    click(&mut view, "operator.6.enabled");
    cx.read(|cx| assert_eq!(fixed(project.read(cx), "operator.6.enabled"), 0));

    click(&mut view, "tab-csound");
    click(&mut view, "bluex7-post-code");
    crate::workbench::code_repository::tests::blue_row_round_trip(&mut view);
    const CODE: &str = "aout = aout * 0.5\nblueMixerOut aout, aout";
    view.update(|window, cx| {
        for (tab, text) in [
            (InstrumentTab::Body, CODE),
            (InstrumentTab::Comments, "Preserve < & >"),
        ] {
            let input = project.read(cx).instrument_editor(tab).unwrap().clone();
            input.update(cx, |input, cx| input.set_value(text, window, cx));
        }
    });
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.selected_instrument(), Some(id.as_str()));
        assert!(!p.history().unwrap().dirty());
        assert!(p.csd().unwrap().contains("aout = aout * 0.5"));
    });
    let saved = ProjectEditor::open(dir.path().join("voices.blue"), true);
    let row = &saved.instruments()[3];
    assert_eq!(row.text.as_deref(), Some(CODE));
    assert_eq!(row.comment.as_deref(), Some("Preserve < & >"));
    assert_eq!(
        saved
            .history()
            .unwrap()
            .document()
            .blue_x7(&row.id)
            .unwrap()
            .controls
            .into_iter()
            .find(|value| value.key == "operator.6.enabled")
            .unwrap()
            .value,
        0
    );
}

#[gpui::test]
fn envelope_cancel_keeps_redo_and_release_is_one_operation(cx: &mut TestAppContext) {
    let (_, _, project, mut view) = setup(cx);
    create(&mut view);
    click(&mut view, "tab-pitch");
    let hit = view.debug_bounds("envelope-handle-0").unwrap().center();
    let value = cx.read(|cx| fixed(project.read(cx), "pitchEnvelope.1.rate"));
    let mods = Modifiers::none();
    let to = hit + point(px(35.), px(-12.));
    view.simulate_mouse_down(hit, MouseButton::Left, mods);
    view.simulate_mouse_move(to, Some(MouseButton::Left), mods);
    view.simulate_mouse_up(to, MouseButton::Left, mods);
    view.run_until_parked();
    let edited = cx.read(|cx| fixed(project.read(cx), "pitchEnvelope.1.rate"));
    assert_ne!(edited, value);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(fixed(project.read(cx), "pitchEnvelope.1.rate"), value));
    let mut hit = view.debug_bounds("envelope-handle-0").unwrap().center();
    // Flat pitch stages overlap vertically. Hit the first handle directly.
    hit.x -= px(1.);
    view.simulate_mouse_down(hit, MouseButton::Left, mods);
    view.simulate_mouse_move(to, Some(MouseButton::Left), mods);
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(to, MouseButton::Left, mods);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(fixed(project.read(cx), "pitchEnvelope.1.rate"), value));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(fixed(project.read(cx), "pitchEnvelope.1.rate"), edited));
}

#[gpui::test]
fn numeric_draft_stays_visible_during_composition_and_rejection(cx: &mut TestAppContext) {
    let (_, shell, project, mut view) = setup(cx);
    create(&mut view);
    click(&mut view, "common.feedback");
    let input = view.update(|window, cx| {
        window
            .focused_input(cx)
            .unwrap()
            .as_textarea()
            .unwrap()
            .clone()
    });
    view.update(|window, cx| {
        input.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "五", None, window, cx);
        });
    });
    click(&mut view, "tab-operators");
    assert!(view.debug_bounds("common.feedback").is_some());
    cx.read(|cx| {
        assert!(input.read(cx).is_composing());
        assert!(shell.read(cx).arrangement_editing(cx));
        assert_eq!(fixed(project.read(cx), "common.feedback"), 6);
    });
    view.update(|window, cx| input.update(cx, |input, cx| input.unmark_text(window, cx)));
    click(&mut view, "tab-operators");
    assert!(view.debug_bounds("common.feedback").is_some());
    assert!(cx.pending_prompt().unwrap().1.contains("Enter an integer"));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    view.update(|window, cx| {
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_selected_range(0..input.text().len(), cx);
        })
    });
    view.simulate_input("4");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    click(&mut view, "tab-operators");
    assert!(view.debug_bounds("operator.1.frequencyCoarse").is_some());
    cx.read(|cx| assert_eq!(fixed(project.read(cx), "common.feedback"), 4));
}

#[gpui::test]
fn blue_x7_voice_edits_reach_the_playing_performance_as_single_batches(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    create(&mut view);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let id = |key: &str, cx: &gpui::App| {
        let project = project.read(cx);
        project
            .history()
            .unwrap()
            .document()
            .blue_x7(project.selected_instrument().unwrap())
            .unwrap()
            .controls
            .into_iter()
            .find(|c| c.key == key)
            .unwrap()
            .parameter_id
    };
    let sent = |view: &mut VisualTestContext| {
        view.run_until_parked();
        view.update(|_, cx| player.read(cx).take_committed_values())
    };

    // Stopped playback has nothing to write to.
    click(&mut view, "operator.6.enabled");
    assert_eq!(sent(&mut view), None);
    view.dispatch_action(crate::UndoProject);
    assert_eq!(sent(&mut view), None);

    view.update(|_, cx| {
        let document = project.read(cx).history().unwrap().document().clone();
        player.update(cx, |player, _| player.enable_preview_test(&document));
    });
    let feedback = cx.read(|cx| id("common.feedback", cx));
    click(&mut view, "common.feedback");
    view.simulate_keystrokes("3 enter");
    let batch = |value| Some(vec![vec![(feedback.clone(), value)]]);
    assert_eq!(sent(&mut view), batch(3.));
    click(&mut view, "blue-x7-undo");
    assert_eq!(sent(&mut view), batch(6.));
    click(&mut view, "blue-x7-redo");
    assert_eq!(sent(&mut view), batch(3.));

    // A whole-voice reset is one batch of every value it changes.
    view.dispatch_action(crate::UndoProject);
    assert_eq!(sent(&mut view), batch(6.));
    for key in ["operator.5.enabled", "operator.6.enabled"] {
        click(&mut view, key);
        assert_eq!(sent(&mut view).unwrap()[0].len(), 1);
    }
    view.update(|window, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let target = project.read(cx).selected_instrument().unwrap().to_owned();
        let edit = blue_data::project::ArrangementEdit::BlueX7 {
            target,
            edit: blue_data::project::BlueX7Edit::ResetVoice {},
        };
        let op = blue_data::project::ProjectOperation::Arrangement(doc.arrangement_patch(edit));
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(op.into(), window, cx))
        });
    });
    let reset = sent(&mut view).unwrap();
    assert_eq!((reset.len(), reset[0].len()), (1, 2), "{reset:?}");

    // Compiled text waits for the next Play, and the pass plays on.
    click(&mut view, "tab-csound");
    view.update(|window, cx| {
        let input = project
            .read(cx)
            .instrument_editor(InstrumentTab::Body)
            .unwrap()
            .clone();
        input.update(cx, |input, cx| {
            input.set_value("outs aout, aout", window, cx)
        });
    });
    view.dispatch_action(crate::SaveProject);
    assert_eq!(sent(&mut view), Some(vec![]));
}

#[gpui::test]
fn only_the_visible_automated_operator_follows_confirmed_readback(cx: &mut TestAppContext) {
    use blue_data::project::{AutomationEdit, ProjectOperation};
    const KEY: &str = "operator.1.outputLevel";
    const FINE: &str = "operator.1.frequencyFine";
    let (_dir, shell, project, mut view) = setup(cx);
    create(&mut view);
    click(&mut view, "orchestra-add");
    click(&mut view, "orchestra-add-blue-x7");
    click(&mut view, "instrument-3");
    // Assign level last so Undo releases it while fine remains live.
    for key in [FINE, KEY] {
        view.update(|window, cx| {
            let editor = project.read(cx);
            let doc = editor.document().unwrap();
            let snapshot = doc.automation_snapshot();
            let param = snapshot
                .parameters
                .into_iter()
                .find(|p| p.name == key && Some(p.owner.as_str()) == editor.selected_instrument())
                .unwrap();
            let op = doc.automation_patch(
                snapshot.layers[0].id.clone(),
                AutomationEdit::Assign {
                    owner: param.owner,
                    id: param.id,
                    enable: true,
                },
            );
            shell.update(cx, |shell, cx| {
                assert!(shell.apply_project_command(
                    ProjectOperation::Automation(op).into(),
                    window,
                    cx
                ))
            });
        });
        view.run_until_parked();
    }
    click(&mut view, "tab-operators");
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let shown = |cx: &TestAppContext, key: &str| {
        cx.read(|cx| {
            shell
                .read(cx)
                .orchestra
                .as_ref()
                .unwrap()
                .read(cx)
                .blue_x7_display(key)
                .unwrap()
        })
    };
    let display = |cx: &TestAppContext| shown(cx, KEY);
    let history = |cx: &TestAppContext| {
        cx.read(|cx| {
            let h = project.read(cx).history().unwrap();
            (
                h.position(),
                h.dirty(),
                h.document().project().unwrap().save_xml(),
            )
        })
    };
    let rebuilds = |cx: &TestAppContext| {
        cx.read(|cx| {
            shell
                .read(cx)
                .timeline
                .as_ref()
                .unwrap()
                .read(cx)
                .score_rebuild_count()
        })
    };
    let initial_rebuilds = rebuilds(cx);
    let before = history(cx);
    let saved = cx.read(|cx| fixed(project.read(cx), KEY));
    let saved_fine = cx.read(|cx| fixed(project.read(cx), FINE));
    assert_eq!(display(cx), saved);
    let start = |view: &mut VisualTestContext| {
        view.update(|_, cx| {
            let doc = project.read(cx).document().unwrap().clone();
            player.update(cx, |p, cx| {
                p.enable_preview_test(&doc);
                cx.notify();
            });
        });
        view.run_until_parked();
    };
    let tick = |view: &mut VisualTestContext| {
        view.update(|_, cx| player.update(cx, |_, cx| cx.notify()));
        view.run_until_parked();
    };
    // The batch uses the voice parameter order (output level, then fine),
    // independent of the order in which the lanes were assigned.
    let sample = |view: &mut VisualTestContext, values: Option<Vec<Option<f64>>>| {
        let mut called = false;
        view.update(|_, cx| {
            player.update(cx, |p, cx| {
                p.test_automated_read(|channels| {
                    called = true;
                    if let Some(values) = &values {
                        assert_eq!(channels.len(), values.len());
                    }
                    values
                });
                cx.notify();
            })
        });
        view.run_until_parked();
        assert!(called);
    };
    let inactive = |cx: &TestAppContext| {
        cx.read(|cx| {
            player
                .read(cx)
                .test_automated_read(|_| panic!("hidden control was polled"))
        })
    };
    start(&mut view);
    assert_eq!(display(cx), saved);
    sample(&mut view, Some(vec![Some(23.), None]));
    assert_eq!(display(cx), 23);
    click(&mut view, KEY);
    cx.read(|cx| {
        assert!(
            !shell
                .read(cx)
                .orchestra
                .as_ref()
                .unwrap()
                .read(cx)
                .has_blue_x7_field()
        )
    });
    // Missing one channel must clear only that slot, even after it
    // previously reported a value. A failed request clears both.
    sample(&mut view, Some(vec![None, Some(57.)]));
    assert_eq!(display(cx), saved);
    assert_eq!(shown(cx, FINE), 57);
    sample(&mut view, None);
    assert_eq!(shown(cx, FINE), saved_fine);
    assert_eq!(display(cx), saved);
    sample(&mut view, Some(vec![Some(84.), Some(47.)]));
    assert_eq!(display(cx), 84);
    assert!(history(cx) == before);
    assert_eq!(
        cx.read(|cx| player.read(cx).take_committed_values()),
        Some(vec![])
    );
    assert_eq!(rebuilds(cx), initial_rebuilds);
    click(&mut view, "blue-x7-operator-2");
    tick(&mut view);
    inactive(cx);
    assert_eq!(display(cx), saved);
    click(&mut view, "blue-x7-operator-1");
    tick(&mut view);
    sample(&mut view, Some(vec![Some(23.), None]));
    click(&mut view, "instrument-4");
    tick(&mut view);
    inactive(cx);
    assert_eq!(display(cx), cx.read(|cx| fixed(project.read(cx), KEY)));
    click(&mut view, "instrument-3");
    click(&mut view, "tab-operators");
    tick(&mut view);
    sample(&mut view, Some(vec![Some(84.), Some(47.)]));
    // A sample available before hiding must not appear after re-show.
    cx.read(|cx| {
        player
            .read(cx)
            .test_automated_read(|_| Some(vec![Some(55.), Some(33.)]))
    });
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    tick(&mut view);
    inactive(cx);
    assert_eq!(display(cx), saved);
    super::show(&mut view, &shell);
    tick(&mut view);
    assert_eq!(display(cx), saved);
    assert_eq!(shown(cx, FINE), saved_fine);
    sample(&mut view, Some(vec![Some(23.), None]));
    assert_eq!(display(cx), 23);
    assert!(history(cx) == before);

    // Remove and restore automation on the same pass. Simulate delivery of
    // each prioritized control write before the worker samples again.
    let drain = |view: &mut VisualTestContext| {
        view.run_until_parked();
        view.update(|_, cx| {
            player.update(cx, |p, cx| {
                p.take_written();
                cx.notify();
            })
        });
        view.run_until_parked();
    };
    view.dispatch_action(crate::UndoProject);
    drain(&mut view);
    sample(&mut view, Some(vec![Some(48.)]));
    assert_eq!(display(cx), saved);
    assert_eq!(shown(cx, FINE), 48);
    view.dispatch_action(crate::RedoProject);
    drain(&mut view);
    assert_eq!(display(cx), saved);
    // Re-enabling a released lane cannot distinguish a staged fallback
    // from an exported value until a fresh pass proves the binding.
    sample(&mut view, Some(vec![None, Some(61.)]));
    assert_eq!(display(cx), saved);
    assert_eq!(shown(cx, FINE), 61);
    start(&mut view);
    assert_eq!(shown(cx, FINE), saved_fine, "replay drops the old sample");
    sample(&mut view, Some(vec![Some(42.), Some(13.)]));
    assert_eq!(display(cx), 42);
    assert_eq!(shown(cx, FINE), 13);
    let restored = history(cx);
    view.update(|_, cx| {
        player.update(cx, |p, cx| {
            p.stop();
            cx.notify();
        })
    });
    view.run_until_parked();
    assert_eq!(display(cx), saved);
    assert!(history(cx) == restored);
}
