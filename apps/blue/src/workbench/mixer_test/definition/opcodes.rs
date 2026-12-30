//! Work through the actual dialog. The host project changes only on OK.
use super::*;

const UDO: &str = "effect-definition-tab-udo";
const ROW: &str = "opcode-row-0";
const SOURCE: &str = "opcode-code-editor";
const HALF: &str = "kValue, kGain xin\nxout kValue * kGain * 0.5";
const CALLER: &str = "kLevel PreScale 1, <gain>\naout1 = ain1 * kLevel\naout2 = ain2 * kLevel";

#[gpui::test]
fn private_post_gain_reaches_the_rack_only_after_definition_ok(cx: &mut TestAppContext) {
    private_post_gain(cx, false);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn private_post_gain_definition_during_score_playback(cx: &mut TestAppContext) {
    private_post_gain(cx, true);
}

fn private_post_gain(cx: &mut TestAppContext, play: bool) {
    use super::super::live_delay::Performance;
    let xml = include_str!("../../../../../../rust/fixtures/live-private-gain.blue");
    const POST: &str = "mixer-entry-2-post-0";
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, xml, POST);
    let document =
        |cx: &TestAppContext| cx.read(|cx| project.read(cx).history().unwrap().document().clone());
    let before = document(cx);
    let startup = before
        .prepare_live_mixer_startup(&before.to_realtime_engine_plan().unwrap())
        .unwrap();
    let original = &startup.initial().processors[0];
    let gains = |cx: &TestAppContext| {
        let candidate = document(cx).live_mixer_candidate(&startup).unwrap();
        let processor = &candidate.processors[0];
        assert_eq!(processor.key, original.key);
        processor.lanes.map(|lane| lane.gain)
    };
    let playing =
        play.then(|| Performance::start(&shell, &mut view, &dir.path().join("private-gain.pcm")));
    let check = |view: &mut VisualTestContext, step, gain| {
        let revision = before.revision() + step;
        assert_eq!(document(cx).revision(), revision);
        assert_eq!(gains(cx), [gain; 2]);
        if let Some(performance) = &playing {
            if step == 0 {
                performance.assert_unpublished(view);
            } else {
                performance.wait(view, revision, step);
            }
        }
    };
    for confirm in [false, true] {
        open_definition(&mut view, POST);
        click(&mut view, UDO);
        click(&mut view, ROW);
        replace(&mut view, SOURCE, "aValue xin\nxout aValue * 0.25");
        click(&mut view, NAME);
        assert_history(cx, &project, false, None);
        assert_eq!(gains(cx), [0.5; 2]);
        if confirm {
            key(&mut view, "shift-tab enter");
        } else {
            click(&mut view, CANCEL);
            click(&mut view, "draft-discard");
            check(&mut view, 0, 0.5);
            assert_history(cx, &project, false, None);
        }
        assert!(view.debug_bounds(FIELDS).is_none());
    }
    check(&mut view, 1, 0.25);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().live_change(false)),
        Some(blue_data::project::LiveEdit::MixerEffects)
    );
    assert_history(cx, &project, true, Some(EDIT));
    project_key(&mut view, "z");
    check(&mut view, 2, 0.5);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "shift-z");
    check(&mut view, 3, 0.25);
    assert_history(cx, &project, true, Some(EDIT));
    if let Some(performance) = playing {
        performance.finish(&mut view, 6.1);
    }
}

#[gpui::test]
fn effect_completion_stays_in_its_candidate(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    for (selector, prefix, expected) in [
        (PRE_GAIN, "PreS", "PreScale"),
        (POST_GAIN, "PreS", "PreS\n"),
        (POST_GAIN, "Post", "PostScale"),
    ] {
        open_definition(&mut view, selector);
        click(&mut view, "effect-definition-tab-code");
        replace(&mut view, "effect-definition-code", prefix);
        key(&mut view, "ctrl-space");
        key(&mut view, "enter");
        project_key(&mut view, "a");
        project_key(&mut view, "c");
        let text = cx.read(|cx| cx.read_from_clipboard().unwrap().text().unwrap());
        assert_eq!(text, expected);
        click(&mut view, CANCEL);
        click(&mut view, "draft-discard");
        assert_history(cx, &project, false, None);
    }
}

#[gpui::test]
fn effect_opcodes_paste_then_rename_a_fresh_row_across_drafts(cx: &mut TestAppContext) {
    let (_dir, _shell, p, mut v) = setup(cx);
    let mixer = mixer(cx, &p);
    let first = &mixer.channels[2].pre[0].id;
    let second = &mixer.channels[2].post[0].id;
    let original = effect(cx, &p, first);
    let destination = effect(cx, &p, second);
    open_definition(&mut v, PRE_GAIN);
    click(&mut v, UDO);
    click(&mut v, ROW);
    project_key(&mut v, "c");
    click(&mut v, CANCEL);
    open_definition(&mut v, POST_GAIN);
    click(&mut v, UDO);
    click(&mut v, ROW);
    project_key(&mut v, "v");
    assert!(v.debug_bounds("opcode-row-1").is_some());
    replace(&mut v, "opcode-name", "CopiedGain");
    click(&mut v, OK);
    assert!(v.debug_bounds(FIELDS).is_none());
    assert_eq!(effect(cx, &p, first), original);
    let changed = effect(cx, &p, second);
    assert!(changed.udo_code.contains("CopiedGain"));
    assert!(changed.udo_code.contains("PostScale"));
    project_key(&mut v, "z");
    assert_eq!(effect(cx, &p, second), destination);
    project_key(&mut v, "shift-z");
    assert_eq!(effect(cx, &p, second), changed);
}

fn edit_gain(cx: &mut TestAppContext) -> [String; 2] {
    let (dir, _shell, p, mut v) = setup(cx);
    let before = mixer(cx, &p);
    let pre = &before.channels[2].pre[0].id;
    let post = &before.channels[2].post[0].id;
    let first = effect(cx, &p, pre);
    let second = effect(cx, &p, post);
    let original = cx.read(|cx| {
        p.read(cx)
            .history()
            .unwrap()
            .document()
            .to_disk_csd()
            .unwrap()
    });
    open_definition(&mut v, PRE_GAIN);
    click(&mut v, "effect-definition-tab-code");
    replace(&mut v, "effect-definition-code", CALLER);
    click(&mut v, UDO);
    click(&mut v, ROW);
    replace(&mut v, SOURCE, HALF);
    click(&mut v, "opcode-comments-tab");
    replace(&mut v, "opcode-comments-editor", "Gain × one half");
    click(&mut v, "effect-definition-tab-comments");
    replace(&mut v, "effect-definition-comments", "Only the pre effect");
    assert_history(cx, &p, false, None);
    assert_eq!(effect(cx, &p, pre), first);
    click(&mut v, OK);
    assert!(v.debug_bounds(FIELDS).is_none());
    assert_history(cx, &p, true, Some(EDIT));
    let changed = effect(cx, &p, pre);
    assert!(changed.udo_code.contains("* 0.5"));
    assert_eq!(changed.code, CALLER);
    assert_eq!(changed.comments, "Only the pre effect");
    assert_eq!(changed.interface, first.interface);
    assert_eq!(effect(cx, &p, post), second);
    project_key(&mut v, "s");
    assert_history(cx, &p, false, Some(EDIT));
    let saved = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = saved.history().unwrap().document();
    let master = &doc.mixer_snapshot().channels[2];
    let row = &doc.effect_opcode_state(&master.pre[0].id).unwrap().opcodes[0];
    assert_eq!(row.code, HALF);
    assert_eq!(row.comments, "Gain × one half");
    assert_eq!(doc.effect_snapshot(&master.post[0].id).unwrap(), second);
    let csd = doc.to_disk_csd().unwrap();
    assert_eq!(
        cx.read(|cx| p
            .read(cx)
            .history()
            .unwrap()
            .document()
            .to_disk_csd()
            .unwrap()),
        csd
    );
    project_key(&mut v, "z");
    assert_history(cx, &p, true, None);
    assert_eq!(effect(cx, &p, pre), first);
    assert_eq!(effect(cx, &p, post), second);
    project_key(&mut v, "shift-z");
    assert_history(cx, &p, false, Some(EDIT));
    assert_eq!(effect(cx, &p, pre), changed);
    [original, csd]
}

#[gpui::test]
fn effect_opcodes_stage_with_the_caller_and_reopen(cx: &mut TestAppContext) {
    edit_gain(cx);
}

#[gpui::test]
#[ignore = "requires Blue Engine with Csound 7, temporary WAV files only"]
fn offline_effect_opcodes_render_the_staged_gain(cx: &mut TestAppContext) {
    let peaks = edit_gain(cx).map(|csd| {
        crate::workbench::mixer_test::audio::render_pcm::<2>(&csd, 1.0)
            .into_iter()
            .flatten()
            .map(i16::unsigned_abs)
            .max()
            .unwrap()
    });
    eprintln!("Before and after PreScale edit {peaks:?}");
    assert!(peaks[0].abs_diff(983) < 5 && peaks[1].abs_diff(492) < 5);
}

#[gpui::test]
fn effect_opcodes_invalid_draft_and_cancel_leave_project_intact(cx: &mut TestAppContext) {
    let (_dir, _shell, p, mut v) = setup(cx);
    let target = &mixer(cx, &p).channels[2].post[0].id;
    let original = effect(cx, &p, target);
    open_definition(&mut v, POST_GAIN);
    click(&mut v, UDO);
    click(&mut v, ROW);
    replace(&mut v, SOURCE, HALF);
    replace(&mut v, "opcode-name", "bad name");
    click(&mut v, OK);
    assert!(v.debug_bounds(ERROR).is_some());
    assert!(v.debug_bounds(SOURCE).is_some());
    assert_eq!(effect(cx, &p, target), original);
    replace(&mut v, "opcode-name", "PostScale");
    v.dispatch_action(crate::ApplyProject);
    v.run_until_parked();
    click(&mut v, "opcode-add");
    assert!(v.debug_bounds("opcode-row-1").is_some());
    click(&mut v, CANCEL);
    click(&mut v, "draft-discard");
    assert!(v.debug_bounds(FIELDS).is_none());
    assert_eq!(effect(cx, &p, target), original);
    assert_history(cx, &p, false, None);
}

#[gpui::test]
fn effect_opcodes_nested_preview_dismissal_keeps_the_editor_and_original(cx: &mut TestAppContext) {
    let (_dir, _shell, p, mut v) = setup(cx);
    let target = &mixer(cx, &p).channels[2].pre[0].id;
    let original = effect(cx, &p, target);
    open_definition(&mut v, PRE_GAIN);
    click(&mut v, UDO);
    click(&mut v, ROW);
    replace(&mut v, SOURCE, HALF);
    click(&mut v, "opcode-test");
    assert!(v.debug_bounds("opcode-preview").is_some());
    key(&mut v, "escape");
    assert!(v.debug_bounds("opcode-preview").is_none());
    assert!(v.debug_bounds(FIELDS).is_some());
    assert_history(cx, &p, false, None);
    assert_eq!(effect(cx, &p, target), original);
    click(&mut v, OK);
    assert!(v.debug_bounds(FIELDS).is_none());
    assert!(effect(cx, &p, target).udo_code.contains("* 0.5"));
    assert_history(cx, &p, true, Some(EDIT));
}

#[gpui::test]
fn effect_opcodes_can_define_a_signature_in_steps_before_writing_the_caller(
    cx: &mut TestAppContext,
) {
    create_and_call(cx, true);
}

#[gpui::test]
fn effect_opcodes_switch_to_code_stages_signature_before_the_first_caller(cx: &mut TestAppContext) {
    create_and_call(cx, false);
}

fn create_and_call(cx: &mut TestAppContext, commit_fields: bool) {
    let (_dir, _shell, p, mut v) = setup(cx);
    let target = &mixer(cx, &p).channels[2].pre[0].id;
    open_definition(&mut v, PRE_GAIN);
    click(&mut v, UDO);
    click(&mut v, "opcode-add");
    replace(&mut v, "opcode-name", "GainX");
    if commit_fields {
        key(&mut v, "enter");
    }
    replace(&mut v, SOURCE, "xout kValue * 0.5");
    replace(&mut v, "opcode-inputs", "kValue");
    replace(&mut v, "opcode-out-types", "k");
    if commit_fields {
        key(&mut v, "enter");
    }
    assert!(v.debug_bounds(ERROR).is_none());
    click(&mut v, "effect-definition-tab-code");
    let caller = "kLevel GainX <gain>\naout1 = ain1 * kLevel\naout2 = ain2 * kLevel";
    replace(&mut v, "effect-definition-code", caller);
    assert_history(cx, &p, false, None);
    click(&mut v, OK);
    assert!(v.debug_bounds(FIELDS).is_none());
    assert_eq!(effect(cx, &p, target).code, caller);
    assert!(effect(cx, &p, target).udo_code.contains("GainX"));
    assert_history(cx, &p, true, Some(EDIT));
}

#[gpui::test]
fn effect_opcodes_rename_and_update_the_existing_caller_together(cx: &mut TestAppContext) {
    let xml = STUDY.replacen("; Master Pre gain", "kLevel PreScale 1, &lt;gain&gt;", 1);
    let (_dir, _shell, p, mut v) = setup_with_xml(cx, &xml);
    let target = &mixer(cx, &p).channels[2].pre[0].id;
    let original = effect(cx, &p, target);
    assert!(original.code.contains("PreScale"));
    open_definition(&mut v, PRE_GAIN);
    click(&mut v, "effect-definition-tab-code");
    replace(
        &mut v,
        "effect-definition-code",
        &CALLER.replace("PreScale", "StageGain"),
    );
    click(&mut v, UDO);
    click(&mut v, ROW);
    replace(&mut v, "opcode-name", "StageGain");
    click(&mut v, OK);
    assert!(v.debug_bounds(FIELDS).is_none());
    assert!(effect(cx, &p, target).udo_code.contains("StageGain"));
    assert!(effect(cx, &p, target).code.contains("StageGain"));
    assert_history(cx, &p, true, Some(EDIT));
    project_key(&mut v, "z");
    assert_eq!(effect(cx, &p, target), original);
}

#[gpui::test]
fn effect_opcodes_apply_stages_locally_before_escape_cancels_the_dialog(cx: &mut TestAppContext) {
    let (_dir, _shell, p, mut v) = setup(cx);
    let target = &mixer(cx, &p).channels[2].pre[0].id;
    let original = effect(cx, &p, target);
    open_definition(&mut v, PRE_GAIN);
    click(&mut v, UDO);
    click(&mut v, ROW);
    replace(&mut v, "opcode-name", "StageGain");
    v.dispatch_action(crate::ApplyProject);
    v.run_until_parked();
    assert!(v.debug_bounds(ERROR).is_none());
    assert_eq!(effect(cx, &p, target), original);
    key(&mut v, "escape");
    click(&mut v, "draft-discard");
    assert!(v.debug_bounds(FIELDS).is_none());
    assert_history(cx, &p, false, None);
    assert_eq!(effect(cx, &p, target), original);
}

#[gpui::test]
fn effect_opcodes_new_dialog_replays_fresh_row_handles(cx: &mut TestAppContext) {
    let (_dir, _shell, p, mut v) = setup(cx);
    open_new_effect(&mut v, "mixer-chain-1-pre");
    click(&mut v, UDO);
    click(&mut v, "opcode-add");
    replace(&mut v, "opcode-name", "StageOnly");
    replace(&mut v, SOURCE, "; staged in another namespace");
    click(&mut v, OK);
    assert!(v.debug_bounds(FIELDS).is_none());
    let target = mixer(cx, &p).channels[1].pre[0].id.clone();
    let state = |cx: &gpui::App| {
        p.read(cx)
            .history()
            .unwrap()
            .document()
            .effect_opcode_state(&target)
            .unwrap()
            .opcodes
    };
    let rows = cx.read(state);
    assert_eq!(rows[0].name, "StageOnly");
    assert_eq!(rows[0].code, "; staged in another namespace");
    project_key(&mut v, "z");
    assert!(mixer(cx, &p).channels[1].pre.is_empty());
    project_key(&mut v, "shift-z");
    assert_eq!(cx.read(state), rows);
}

#[gpui::test]
fn effect_udo_group_selection_stays_in_the_draft_until_ok(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx);
    let mixer = mixer(cx, &project);
    let target = &mixer.channels[2].pre[0].id;
    let rows = |cx: &gpui::App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .effect_opcode_state(target)
            .unwrap()
            .opcodes
    };
    let original = cx.read(rows);
    let open_udo = |view: &mut VisualTestContext| {
        open_definition(view, PRE_GAIN);
        click(view, UDO);
    };
    let range = |view: &mut VisualTestContext, first, last| {
        click(view, first);
        let point = view.debug_bounds(last).unwrap().center();
        view.simulate_click(
            point,
            Modifiers {
                shift: true,
                ..Modifiers::default()
            },
        );
        view.run_until_parked();
        assert!(view.debug_bounds(SOURCE).is_none());
    };
    let menu = |view: &mut VisualTestContext, row, action| {
        let point = view.debug_bounds(row).unwrap().center();
        view.simulate_mouse_move(point, None, Modifiers::default());
        view.simulate_mouse_down(point, MouseButton::Right, Modifiers::default());
        view.simulate_mouse_up(point, MouseButton::Right, Modifiers::default());
        view.run_until_parked();
        click(view, action);
    };
    open_udo(&mut view);
    click(&mut view, "opcode-add");
    click(&mut view, "opcode-add");
    range(&mut view, "opcode-row-1", "opcode-row-2");
    menu(&mut view, "opcode-row-1", "opcode-move-up");
    click(&mut view, "opcode-add");
    assert_eq!(cx.read(rows), original);
    assert_history(cx, &project, false, None);
    click(&mut view, OK);
    let added = cx.read(rows);
    assert_eq!(added.len(), 4);
    assert_eq!(added[3], original[0]);
    assert!(added[2].name.starts_with("newOpcode"));
    assert!(added[0].name.starts_with("newOpcode"));
    assert!(added[1].name.starts_with("newOpcode"));
    assert_history(cx, &project, true, Some(EDIT));

    open_udo(&mut view);
    range(&mut view, "opcode-row-0", "opcode-row-2");
    menu(&mut view, "opcode-row-0", "opcode-remove");
    cx.simulate_prompt_answer("Remove");
    view.run_until_parked();
    assert!(view.debug_bounds("opcode-row-1").is_none());
    assert_eq!(cx.read(rows), added);
    click(&mut view, CANCEL);
    click(&mut view, "draft-discard");
    assert_eq!(cx.read(rows), added);

    open_udo(&mut view);
    range(&mut view, "opcode-row-0", "opcode-row-2");
    menu(&mut view, "opcode-row-0", "opcode-remove");
    cx.simulate_prompt_answer("Remove");
    view.run_until_parked();
    click(&mut view, OK);
    assert_eq!(cx.read(rows), original);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(rows), added);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(rows), original);
}

#[gpui::test]
fn unsaved_effect_draft_widget_keys_reflect_live_edits_before_ok(cx: &mut TestAppContext) {
    use blue_data::project::{BsbEdit, BsbWidgetType, EffectEdit};
    let (_dir, _shell, p, mut v) = setup(cx);
    let target = mixer(cx, &p).channels[2].pre[0].id.clone();
    open_definition(&mut v, PRE_GAIN);
    click(&mut v, "effect-definition-tab-code");
    let draft = cx
        .read(crate::workbench::effects::definition::test_last_draft)
        .expect("active effect draft");
    let code = cx.read(|cx| draft.read(cx).code_editor_for_test(cx));
    let keys = |v: &mut VisualTestContext| {
        let provider = v.read(|cx| code.read(cx).lsp().completion_provider.clone().unwrap());
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let out = slot.clone();
        v.update(|window, cx| {
            let task = provider.completions(
                &gpui_kit::component::input::Rope::from("k = <"),
                5,
                lsp_types::CompletionContext {
                    trigger_kind: lsp_types::CompletionTriggerKind::INVOKED,
                    trigger_character: None,
                },
                window,
                cx,
            );
            cx.spawn(async move |_| *out.borrow_mut() = Some(task.await))
                .detach();
        });
        v.run_until_parked();
        let lsp_types::CompletionResponse::Array(rows) = slot.borrow_mut().take().unwrap().unwrap()
        else {
            panic!("expected completion array");
        };
        rows.into_iter().map(|r| r.label).collect::<Vec<_>>()
    };

    // Baseline includes the existing <gain> key.
    assert!(keys(&mut v).contains(&"<gain>".to_owned()));

    // Add a knob inside the unsaved draft; Code tab immediately sees <liveKnob>.
    v.update(|window, cx| {
        draft.update(cx, |d, cx| {
            assert!(d.apply_edit_for_test(
                vec![
                    EffectEdit::Widget {
                        edit: BsbEdit::AddWidget {
                            parent: None,
                            widget: "live-w".into(),
                            kind: BsbWidgetType::Knob,
                            x: 0,
                            y: 0,
                        },
                    },
                    EffectEdit::Widget {
                        edit: BsbEdit::RenameWidget {
                            widget: "live-w".into(),
                            name: "liveKnob".into(),
                        },
                    },
                ],
                window,
                cx,
            ));
        });
    });
    assert!(keys(&mut v).contains(&"<liveKnob>".to_owned()));
    // Project document is still untouched before OK.
    assert!(
        cx.read(|cx| {
            p.read(cx)
                .history()
                .unwrap()
                .document()
                .effect_replacement_keys(&target)
                .unwrap()
        })
        .iter()
        .all(|k| k.key != "liveKnob")
    );

    // Rename inside draft -> <renamedKnob> replaces <liveKnob>.
    v.update(|window, cx| {
        draft.update(cx, |d, cx| {
            assert!(d.apply_edit_for_test(
                vec![EffectEdit::Widget {
                    edit: BsbEdit::RenameWidget {
                        widget: "live-w".into(),
                        name: "renamedKnob".into(),
                    },
                }],
                window,
                cx,
            ));
        });
    });
    let after_rename = keys(&mut v);
    assert!(after_rename.contains(&"<renamedKnob>".to_owned()));
    assert!(!after_rename.contains(&"<liveKnob>".to_owned()));

    // Remove inside draft -> <renamedKnob> disappears.
    v.update(|window, cx| {
        draft.update(cx, |d, cx| {
            assert!(d.apply_edit_for_test(
                vec![EffectEdit::Widget {
                    edit: BsbEdit::RemoveWidgets {
                        widgets: vec!["live-w".into()],
                    },
                }],
                window,
                cx,
            ));
        });
    });
    assert!(!keys(&mut v).contains(&"<renamedKnob>".to_owned()));
}
