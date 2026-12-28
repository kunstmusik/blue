//! Real panel and draft, simulated scheduled pass and worker receipts.
use super::{Playback, ProjectEditor, Workbench, click, edit, show, tabs::edit_page};
use crate::{
    engine::Player, project::InstrumentTab, test_support::open_score, workbench::registry::PanelKey,
};
use gpui_kit::{
    self as gpui, Entity, EntityInputHandler, Modifiers, MouseButton, TestAppContext,
    VisualTestContext,
};

const PIANO: &str = include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue");
const BUILDER: &str = include_str!("../../../../../rust/fixtures/scheduled-parameter-mixer.blue");
const ACTION: &str = "orchestra-apply-audio";
const MODIFIED: &str = "orchestra-apply-modified";
const APPLYING: &str = "orchestra-apply-applying";
const FAILED: &str = "orchestra-apply-failed";
const NEXT: &str = "orchestra-apply-next-play";
const BODY: &str = "aTone poscil 0.02, p4\nouts aTone, aTone";

struct Study {
    dir: tempfile::TempDir,
    shell: Entity<Workbench>,
    project: Entity<ProjectEditor>,
    player: Entity<Player>,
}

fn scheduled(cx: &mut TestAppContext, xml: &str) -> (Study, VisualTestContext) {
    schedule_with_writer(cx, xml, false, true)
}

fn schedule_with_writer(
    cx: &mut TestAppContext,
    xml: &str,
    writable: bool,
    orchestra: bool,
) -> (Study, VisualTestContext) {
    let (dir, shell, mut view) = open_score(cx, xml, true);
    show(&mut view, &shell);
    let (project, player) = cx.read(|cx| {
        let owner = shell.read(cx);
        let Playback::Project(project) = &owner.playback else {
            panic!()
        };
        (project.clone(), owner.player.clone())
    });
    let doc = cx.read(|cx| project.read(cx).document().unwrap().clone());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let state = plan.live_state(&doc).unwrap();
    assert_eq!(state.requires_ordinary_writer(), writable);
    if writable {
        let score = doc.prepare_scheduled_score().unwrap();
        assert!(plan.matches_shared_startup(&score.document, score.revision, &score.startup));
    } else {
        doc.prepare_live_orchestra().unwrap();
    }
    player.update(cx, |player, cx| {
        player.install_test_schedule_of(plan.into(), &doc, orchestra);
        cx.notify();
    });
    view.run_until_parked();
    (
        Study {
            dir,
            shell,
            project,
            player,
        },
        view,
    )
}

fn shortcut(view: &mut VisualTestContext) {
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-shift-enter"
    } else {
        "ctrl-shift-enter"
    });
    view.run_until_parked();
}

fn badge(view: &mut VisualTestContext, expected: Option<&str>) {
    view.run_until_parked();
    assert!(view.debug_bounds(ACTION).is_some());
    for id in [MODIFIED, APPLYING, FAILED, NEXT] {
        assert_eq!(
            view.debug_bounds(id).is_some(),
            expected == Some(id),
            "{id}"
        );
    }
}

#[gpui::test]
fn applying_a_saved_body_is_independent_of_dirty_state_and_undo(cx: &mut TestAppContext) {
    let (study, mut view) = scheduled(cx, PIANO);
    badge(&mut view, None);
    edit(&mut view, &study.project, BODY);
    badge(&mut view, Some(MODIFIED));
    view.dispatch_action(crate::SaveProject);
    badge(&mut view, Some(MODIFIED));
    let saved = cx.read(|cx| {
        let history = study.project.read(cx).history().unwrap();
        assert!(!history.dirty());
        assert_eq!(study.player.read(cx).test_pending_edits(), 0);
        history.document().revision()
    });
    click(&mut view, ACTION);
    badge(&mut view, Some(APPLYING));
    click(&mut view, ACTION);
    cx.read(|cx| {
        assert_eq!(study.player.read(cx).test_pending_edits(), 1);
        assert_eq!(study.project.read(cx).document().unwrap().revision(), saved);
    });
    study.player.update(cx, |player, cx| {
        player.finish_test_assignment(Ok(1));
        cx.notify();
    });
    badge(&mut view, None);
    view.dispatch_action(crate::UndoProject);
    badge(&mut view, Some(MODIFIED));
    view.dispatch_action(crate::RedoProject);
    badge(&mut view, None);
    cx.read(|cx| {
        assert!(!study.project.read(cx).history().unwrap().dirty());
        assert_eq!(study.player.read(cx).test_pending_edits(), 0);
    });
}

#[gpui::test]
fn floating_body_settles_once_and_a_receipt_never_claims_later_typing(cx: &mut TestAppContext) {
    let (study, mut main) = scheduled(cx, PIANO);
    let id = main.update(|window, cx| {
        study.shell.update(cx, |shell, cx| {
            let id = shell
                .pane_for(PanelKey::Orchestra, cx)
                .unwrap()
                .entity_id()
                .into();
            shell.float_panels(id, false, window, cx);
            id
        })
    });
    main.run_until_parked();
    let host = cx.read(|cx| study.shell.read(cx).frames.host(id).unwrap().0);
    let mut frame = VisualTestContext::from_window(host, cx);
    edit(&mut frame, &study.project, BODY);
    shortcut(&mut frame);
    badge(&mut frame, Some(APPLYING));
    let revision = cx.read(|cx| {
        let project = study.project.read(cx);
        assert!(!project.pending(cx));
        assert_eq!(project.instruments()[0].text.as_deref(), Some(BODY));
        project.document().unwrap().revision()
    });
    study.player.update(cx, |player, cx| {
        player.finish_test_assignment(Err("Invalid opcode"));
        cx.notify();
    });
    badge(&mut frame, Some(FAILED));
    click(&mut frame, ACTION);
    badge(&mut frame, Some(APPLYING));
    edit(
        &mut frame,
        &study.project,
        "aTone poscil 0.02, p4 * 2\nouts aTone, aTone",
    );
    badge(&mut frame, Some(MODIFIED));
    shortcut(&mut frame);
    study.player.update(cx, |player, cx| {
        assert_eq!(player.test_pending_edits(), 1);
        player.finish_test_assignment(Ok(1));
        cx.notify();
    });
    badge(&mut frame, Some(MODIFIED));
    cx.read(|cx| {
        let project = study.project.read(cx);
        assert!(project.pending(cx));
        assert_eq!(project.document().unwrap().revision(), revision);
    });
    edit(&mut frame, &study.project, BODY);
    badge(&mut frame, None);
}

#[gpui::test]
fn body_only_scope_keeps_hidden_comments_and_invalid_drafts_recoverable(cx: &mut TestAppContext) {
    let (study, mut view) = scheduled(cx, PIANO);
    edit(&mut view, &study.project, "bad\0text");
    click(&mut view, ACTION);
    assert!(cx.pending_prompt().unwrap().1.contains("XML"));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    edit(&mut view, &study.project, BODY);
    click(&mut view, "orchestra-tab-comments");
    assert!(view.debug_bounds(ACTION).is_none());
    edit_page(
        &mut view,
        &study.project,
        InstrumentTab::Comments,
        "keep pending",
    );
    click(&mut view, "orchestra-tab-editor");
    click(&mut view, ACTION);
    assert!(
        cx.pending_prompt()
            .unwrap()
            .1
            .contains("other pending edits")
    );
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    cx.read(|cx| {
        let p = study.project.read(cx);
        assert!(p.pending_except_orchestra_body(cx));
        assert_eq!(
            p.instrument_editor(InstrumentTab::Body)
                .unwrap()
                .read(cx)
                .text(),
            BODY
        );
        assert!(p.history().unwrap().undo_label().is_none());
        assert_eq!(study.player.read(cx).test_pending_edits(), 0);
    });
}

#[gpui::test]
fn changing_assignment_and_reopening_the_panel_cannot_retarget_a_receipt(cx: &mut TestAppContext) {
    let xml = PIANO.replace(
        "</arrangement>",
        r#"
        <instrumentAssignment arrangementId="2" isEnabled="false">
          <instrument type="blue.orchestra.GenericInstrument" enabled="true">
            <name>Sine</name><instrumentText>outs 0, 0</instrumentText>
          </instrument>
        </instrumentAssignment></arrangement>"#,
    );
    for accepted in [false, true] {
        let (study, mut view) = scheduled(cx, &xml);
        edit(&mut view, &study.project, BODY);
        click(&mut view, ACTION);
        badge(&mut view, Some(APPLYING));
        let revision = cx.read(|cx| study.project.read(cx).document().unwrap().revision());
        click(&mut view, "instrument-1");
        badge(&mut view, Some(NEXT));
        let tab = view.debug_bounds("blue-tab-Orchestra").unwrap();
        view.simulate_mouse_move(tab.center(), None, Modifiers::default());
        view.run_until_parked();
        click(&mut view, "blue-close-tab-Orchestra");
        assert!(view.debug_bounds("orchestra").is_none());
        study.player.update(cx, |player, cx| {
            assert_eq!(player.test_pending_edits(), 1);
            player.finish_test_assignment(if accepted {
                Ok(1)
            } else {
                Err("invalid opcode")
            });
            cx.notify();
        });
        show(&mut view, &study.shell);
        badge(&mut view, Some(NEXT));
        click(&mut view, "instrument-0");
        badge(&mut view, (!accepted).then_some(FAILED));
        cx.read(|cx| {
            let editor = study.project.read(cx);
            assert_eq!(editor.document().unwrap().revision(), revision);
            assert_eq!(editor.instruments()[0].text.as_deref(), Some(BODY));
            assert_eq!(editor.instruments()[1].text.as_deref(), Some("outs 0, 0"));
            assert_eq!(study.player.read(cx).test_pending_edits(), 0);
        });
    }
}

#[gpui::test]
fn a_press_cannot_follow_changed_text_or_a_replayed_pass(cx: &mut TestAppContext) {
    let (study, mut view) = scheduled(cx, PIANO);
    edit(&mut view, &study.project, BODY);
    for replay in [false, true] {
        let point = view.debug_bounds(ACTION).unwrap().center();
        view.simulate_mouse_move(point, None, Modifiers::default());
        view.simulate_mouse_down(point, MouseButton::Left, Modifiers::default());
        if replay {
            let doc = cx.read(|cx| study.project.read(cx).document().unwrap().clone());
            study.player.update(cx, |player, cx| {
                player.install_test_schedule(&doc, true);
                cx.notify();
            });
        } else {
            edit(&mut view, &study.project, "outs 0, 0");
        }
        view.run_until_parked();
        view.simulate_mouse_up(point, MouseButton::Left, Modifiers::default());
        badge(&mut view, Some(MODIFIED));
        cx.read(|cx| {
            assert!(
                study
                    .project
                    .read(cx)
                    .history()
                    .unwrap()
                    .undo_label()
                    .is_none()
            );
            assert_eq!(study.player.read(cx).test_pending_edits(), 0);
        });
    }
    study.player.update(cx, |player, cx| {
        player.stop();
        cx.notify();
    });
    badge(&mut view, None);
    click(&mut view, ACTION);
    shortcut(&mut view);
    assert!(cx.read(|cx| study.project.read(cx).pending(cx)));
}

#[gpui::test]
fn button_activation_belongs_to_the_body_and_pass_at_key_down(cx: &mut TestAppContext) {
    for key in ["space", "enter"] {
        let (study, mut view) = scheduled(cx, PIANO);
        edit(&mut view, &study.project, BODY);
        let focus = cx.read(|cx| {
            study
                .shell
                .read(cx)
                .orchestra
                .as_ref()
                .unwrap()
                .read(cx)
                .apply_focus()
        });
        view.update(|window, cx| focus.focus(window, cx));
        view.run_until_parked();
        let keystroke = gpui::Keystroke::parse(key).unwrap();
        let down = |is_held| gpui::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held,
            prefer_character_input: false,
        };
        let up = || gpui::KeyUpEvent {
            keystroke: keystroke.clone(),
        };
        for replay in [false, true] {
            view.simulate_event(down(false));
            if replay {
                let doc = cx.read(|cx| study.project.read(cx).document().unwrap().clone());
                study.player.update(cx, |player, cx| {
                    player.install_test_schedule(&doc, true);
                    cx.notify();
                });
            } else {
                view.update(|window, cx| {
                    let input = study
                        .project
                        .read(cx)
                        .instrument_editor(InstrumentTab::Body)
                        .unwrap()
                        .clone();
                    input.update(cx, |e, cx| e.set_value("outs 0, 0", window, cx));
                });
            }
            badge(&mut view, Some(MODIFIED));
            view.update(|window, _| assert!(focus.is_focused(window)));
            view.simulate_event(down(true));
            view.simulate_event(up());
            badge(&mut view, Some(MODIFIED));
            cx.read(|cx| {
                assert_eq!(study.player.read(cx).test_pending_edits(), 0);
                assert!(
                    study
                        .project
                        .read(cx)
                        .history()
                        .unwrap()
                        .undo_label()
                        .is_none()
                );
            });
        }
        view.simulate_event(down(false));
        view.simulate_event(up());
        badge(&mut view, Some(APPLYING));
        assert_eq!(cx.read(|cx| study.player.read(cx).test_pending_edits()), 1);
    }
}

#[gpui::test]
fn body_shortcut_respects_completion_and_ime(cx: &mut TestAppContext) {
    let (study, mut view) = scheduled(cx, PIANO);
    edit(&mut view, &study.project, BODY);
    let input = cx.read(|cx| {
        study
            .project
            .read(cx)
            .instrument_editor(InstrumentTab::Body)
            .unwrap()
            .clone()
    });
    input.update(cx, |editor, cx| {
        editor.present_completion_items(
            0,
            "",
            vec![lsp_types::CompletionItem {
                label: "poscil".into(),
                ..Default::default()
            }],
            cx,
        )
    });
    shortcut(&mut view);
    view.update(|window, cx| {
        input.update(cx, |editor, cx| {
            editor.dismiss_completion_overlay(cx);
            editor.replace_and_mark_text_in_range(None, "五", None, window, cx);
        })
    });
    shortcut(&mut view);
    click(&mut view, ACTION);
    view.update(|window, cx| input.update(cx, |editor, cx| editor.unmark_text(window, cx)));
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(study.player.read(cx).test_pending_edits(), 0);
        assert!(
            study
                .project
                .read(cx)
                .history()
                .unwrap()
                .undo_label()
                .is_none()
        );
    });
}

fn direct_builder() -> String {
    BUILDER
        .replace("<enabled>true</enabled>", "<enabled>false</enabled>")
        .replace("blueMixerOut aTone, aTone", "outs aTone, aTone")
}

fn change_gain(study: &Study, view: &mut VisualTestContext) {
    use blue_data::project::{ArrangementEdit, BsbEdit, ProjectOperation};
    view.update(|window, cx| {
        let project = study.project.read(cx);
        let doc = project.document().unwrap();
        let target = project.instruments()[0].id.clone();
        let widget = doc.bsb_interface(&target).unwrap().widgets.remove(0).id;
        let op = ProjectOperation::Arrangement(doc.arrangement_patch(ArrangementEdit::Bsb {
            target,
            edit: BsbEdit::SetValue {
                widget,
                value: 0.25,
            },
        }));
        study
            .shell
            .update(cx, |owner, cx| owner.instrument_operation(&op, window, cx));
    });
    view.run_until_parked();
}

fn literal_builder() -> String {
    direct_builder()
        .replace("<automationAllowed>true</automationAllowed>", "<automationAllowed>false</automationAllowed>")
        .replace(
            r#"<parameterList><parameter name="gain" uniqueId="voice-gain" min="0" max="1" value="0.5" bdresolution="-1"/></parameterList>"#,
            "",
        )
}

#[gpui::test]
fn saved_preset_changes_do_not_mark_the_startup_body_modified(cx: &mut TestAppContext) {
    let xml = direct_builder().replace(
        "</instrument>",
        r#"<presetGroup name="Presets" currentPresetUniqueId="lead" currentPresetModified="true">
            <preset name="Square Lead" uniqueId="lead">
                <setting name="gain">ver2:0.25</setting>
            </preset>
        </presetGroup></instrument>"#,
    );
    let (study, mut view) = schedule_with_writer(cx, &xml, true, true);
    let preset_changed = |cx: &gpui::App| {
        let project = study.project.read(cx);
        project
            .document()
            .unwrap()
            .bsb_interface(&project.instruments()[0].id)
            .unwrap()
            .preset_modified
    };
    assert!(cx.read(preset_changed));
    assert!(!cx.read(|cx| study.project.read(cx).history().unwrap().dirty()));
    let update = view.debug_bounds("bsb-preset-update").unwrap();
    click(&mut view, "orchestra-tab-code");
    badge(&mut view, None);
    edit(&mut view, &study.project, BODY);
    badge(&mut view, Some(MODIFIED));
    click(&mut view, ACTION);
    badge(&mut view, Some(APPLYING));
    study.player.update(cx, |player, cx| {
        player.finish_test_assignment(Ok(1));
        cx.notify();
    });
    badge(&mut view, None);
    assert!(cx.read(preset_changed));
    click(&mut view, "orchestra-tab-interface");
    click(&mut view, "bsb-preset-update");
    assert!(!cx.read(preset_changed));
    // No separate audio-like badge is inserted beside Update for a saved preset.
    assert_eq!(view.debug_bounds("bsb-preset-update").unwrap(), update);
}

#[gpui::test]
fn literal_builder_apply_belongs_to_code_and_a_changed_literal_requires_replay(
    cx: &mut TestAppContext,
) {
    let xml = literal_builder();
    let (study, mut view) = scheduled(cx, &xml);
    assert!(view.debug_bounds(ACTION).is_none());
    click(&mut view, "orchestra-tab-code");
    badge(&mut view, None);
    edit(
        &mut view,
        &study.project,
        "aTone poscil p5 * <gain>, p4\nouts aTone, aTone",
    );
    shortcut(&mut view);
    badge(&mut view, Some(APPLYING));
    study.player.update(cx, |player, cx| {
        player.finish_test_assignment(Ok(1));
        cx.notify();
    });
    badge(&mut view, None);
    change_gain(&study, &mut view);
    badge(&mut view, Some(NEXT));
    click(&mut view, ACTION);
    assert_eq!(cx.read(|cx| study.player.read(cx).test_pending_edits()), 0);
}

#[gpui::test]
fn writable_builder_cannot_resume_an_apply_with_a_changed_binding(cx: &mut TestAppContext) {
    use blue_data::project::{ArrangementEdit, BsbEdit, BsbProperty, ProjectOperation};
    let (study, mut view) = schedule_with_writer(cx, &direct_builder(), true, true);
    click(&mut view, "orchestra-tab-code");
    edit(
        &mut view,
        &study.project,
        "aTone poscil p5 * <gain>, p4 + 550\nouts aTone, aTone",
    );
    click(&mut view, ACTION);
    badge(&mut view, Some(APPLYING));
    assert_eq!(cx.read(|cx| study.player.read(cx).test_pending_edits()), 1);
    // Keep the scheduled worker parked as it would be on Pause. Do not
    // let a request cross a change to the gain channel's meaning.
    view.update(|window, cx| {
        let project = study.project.read(cx);
        let doc = project.document().unwrap();
        let target = project.instruments()[0].id.clone();
        let op = ProjectOperation::Arrangement(doc.arrangement_patch(ArrangementEdit::Bsb {
            target,
            edit: BsbEdit::SetProperty {
                widget: "voice-knob".into(),
                property: BsbProperty::Range {
                    minimum: -1.,
                    maximum: 2.,
                },
            },
        }));
        study
            .shell
            .update(cx, |owner, cx| owner.instrument_operation(&op, window, cx));
    });
    badge(&mut view, Some(NEXT));
    assert_eq!(cx.read(|cx| study.player.read(cx).test_pending_edits()), 0);
    view.dispatch_action(crate::UndoProject);
    badge(&mut view, Some(MODIFIED));
    assert_eq!(cx.read(|cx| study.player.read(cx).test_pending_edits()), 0);
    click(&mut view, ACTION);
    badge(&mut view, Some(APPLYING));
}

#[gpui::test]
fn writable_builder_keeps_gain_and_applied_body_independent(cx: &mut TestAppContext) {
    use gpui_kit::{point, px};
    let (study, mut view) = schedule_with_writer(cx, &direct_builder(), true, true);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let gain = |cx: &TestAppContext, expected: f64| {
        assert_eq!(
            cx.read(|cx| study.player.read(cx).take_committed_values()),
            Some(vec![vec![("voice-gain".to_owned(), expected)]])
        );
    };
    let center = view.debug_bounds("bsb-stop-0").unwrap().center();
    let top = center + point(px(0.), px(-5.));
    let left = center + point(px(-5.), px(-5.));
    let mods = Modifiers::default();
    view.simulate_mouse_down(top, MouseButton::Left, mods);
    view.simulate_mouse_move(left, Some(MouseButton::Left), mods);
    view.run_until_parked();
    cx.read(|cx| {
        let values = study.player.read(cx).preview_values();
        assert_eq!(values.len(), 1);
        assert_eq!(values[0].1, "voice-gain");
        assert!((values[0].2 - 1. / 3.).abs() < 1e-6);
    });
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(left, MouseButton::Left, mods);
    view.run_until_parked();
    cx.read(|cx| {
        assert!(study.player.read(cx).preview_values().is_empty());
        assert!(!study.project.read(cx).history().unwrap().dirty());
    });
    change_gain(&study, &mut view);
    gain(cx, 0.25);
    click(&mut view, "orchestra-tab-code");
    badge(&mut view, None);
    edit(
        &mut view,
        &study.project,
        "aTone poscil p5 * <gain>, p4 + 550\nouts aTone, aTone",
    );
    view.dispatch_action(crate::SaveProject);
    badge(&mut view, Some(MODIFIED));
    assert_eq!(cx.read(|cx| study.player.read(cx).test_pending_edits()), 0);
    click(&mut view, ACTION);
    badge(&mut view, Some(APPLYING));
    click(&mut view, "orchestra-tab-interface");
    view.simulate_click(top, mods);
    view.run_until_parked();
    gain(cx, 0.5);
    click(&mut view, "orchestra-tab-code");
    badge(&mut view, Some(APPLYING));
    let revision = cx.read(|cx| study.project.read(cx).document().unwrap().revision());
    study.player.update(cx, |player, cx| {
        player.finish_test_assignment(Ok(1));
        cx.notify();
    });
    badge(&mut view, None);
    cx.read(|cx| {
        assert_eq!(
            study.project.read(cx).document().unwrap().revision(),
            revision
        );
        assert_eq!(study.player.read(cx).take_committed_values(), Some(vec![]));
    });
    view.dispatch_action(crate::UndoProject);
    badge(&mut view, None);
    gain(cx, 0.25);
    assert!(!cx.read(|cx| study.project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    badge(&mut view, None);
    gain(cx, 0.5);
    assert_eq!(cx.read(|cx| study.player.read(cx).test_pending_edits()), 0);

    // A later initialization failure restores only the sounding body.
    // The same knob keeps its writer and the failed source stays visible.
    study.player.update(cx, |player, cx| {
        player.rollback_test_assignment();
        cx.notify();
    });
    badge(&mut view, Some(FAILED));
    change_gain(&study, &mut view);
    gain(cx, 0.25);
    badge(&mut view, Some(FAILED));
    assert_eq!(cx.read(|cx| study.player.read(cx).test_pending_edits()), 0);
}

#[gpui::test]
fn plain_schedule_fallback_keeps_immediate_controls_but_defers_source(cx: &mut TestAppContext) {
    let xml = direct_builder().replace(
        "aEnv linseg 0, 0.005, 1, p3 - 0.010, 1, 0.005, 0\naTone poscil aEnv * p5 * &lt;gain&gt;, p4",
        "aTone poscil 0.12 * &lt;gain&gt;, 440",
    );
    let (study, mut view) = schedule_with_writer(cx, &xml, true, false);
    change_gain(&study, &mut view);
    assert_eq!(
        cx.read(|cx| study.player.read(cx).take_committed_values()),
        Some(vec![vec![("voice-gain".to_owned(), 0.25)]])
    );
    click(&mut view, "orchestra-tab-code");
    edit(
        &mut view,
        &study.project,
        "aTone poscil 0.12 * <gain>, 660\nouts aTone, aTone",
    );
    badge(&mut view, Some(NEXT));
    shortcut(&mut view);
    click(&mut view, ACTION);
    cx.read(|cx| {
        assert!(study.project.read(cx).pending(cx));
        assert_eq!(study.player.read(cx).test_pending_edits(), 0);
    });
}

#[gpui::test]
fn committing_source_and_applying_from_a_draft_do_not_reveal_output(cx: &mut TestAppContext) {
    let (study, mut view) = scheduled(cx, PIANO);
    let hidden = |cx: &TestAppContext| {
        cx.read(|cx| {
            let owner = study.shell.read(cx);
            assert!(!owner.active_panel(owner.output, cx));
        })
    };
    hidden(cx);
    edit(&mut view, &study.project, BODY);
    view.dispatch_action(crate::ApplyProject);
    badge(&mut view, Some(MODIFIED));
    hidden(cx);
    assert!(!cx.read(|cx| study.project.read(cx).pending(cx)));
    edit(
        &mut view,
        &study.project,
        "aTone poscil 0.02, p4 * 2\nouts aTone, aTone",
    );
    click(&mut view, ACTION);
    badge(&mut view, Some(APPLYING));
    hidden(cx);
    study.player.update(cx, |player, cx| {
        player.finish_test_assignment(Ok(1));
        cx.notify();
    });
    badge(&mut view, None);
    hidden(cx);
}

#[gpui::test]
fn local_undo_and_another_window_cannot_publish_a_sibling_body(cx: &mut TestAppContext) {
    let (study, mut main) = scheduled(cx, PIANO);
    click(&mut main, "instrument-body");
    main.simulate_input(" ");
    badge(&mut main, Some(MODIFIED));
    main.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    });
    badge(&mut main, None);
    edit(&mut main, &study.project, BODY);
    badge(&mut main, Some(MODIFIED));
    let duplicate = ProjectEditor::open(study.dir.path().join("score.blue"), true);
    let (shell, mut sibling) = crate::test_support::open(cx, crate::Input::from(duplicate));
    show(&mut sibling, &shell);
    let other = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        project.clone()
    });
    edit(&mut sibling, &other, BODY);
    shortcut(&mut sibling);
    click(&mut sibling, ACTION);
    badge(&mut sibling, None);
    badge(&mut main, Some(MODIFIED));
    cx.read(|cx| {
        for project in [&other, &study.project] {
            assert!(project.read(cx).pending(cx));
            assert!(project.read(cx).history().unwrap().undo_label().is_none());
        }
        assert_eq!(study.player.read(cx).test_pending_edits(), 0);
    });
}

#[gpui::test]
fn apply_states_keep_builder_code_and_bottom_tabs_reachable_at_maximum_zoom(
    cx: &mut TestAppContext,
) {
    use gpui::{ScrollDelta, ScrollEvent, point, px, size};

    let (study, mut view) = scheduled(cx, &literal_builder());
    click(&mut view, "orchestra-tab-code");
    view.simulate_resize(size(px(900.), px(650.)));
    view.run_until_parked();
    for _ in 0..20 {
        view.dispatch_action(crate::zoom::ZoomIn);
        view.run_until_parked();
    }
    assert_eq!(cx.read(crate::zoom::percent), 300);
    let reveal = |view: &mut VisualTestContext, id: &'static str| {
        let panel = view.debug_bounds("orchestra").unwrap();
        let position = panel.origin + point(px(6.), px(6.));
        view.simulate_mouse_move(position, None, Modifiers::default());
        // A deferred change may reveal Output, shrinking this pane to
        // less than one full tab. Use its current bounds and scroll by pages.
        for _ in 0..20 {
            let center = view.debug_bounds(id).unwrap().center();
            let distance = panel.center().y - center.y;
            if panel.contains(&center) && distance.abs() < px(2.) {
                break;
            }
            let distance = distance.clamp(-panel.size.height, panel.size.height);
            for (touch_phase, delta) in [
                (gpui::TouchPhase::Started, px(0.)),
                (gpui::TouchPhase::Moved, distance),
                (gpui::TouchPhase::Ended, px(0.)),
            ] {
                view.simulate_event(ScrollEvent {
                    position,
                    delta: ScrollDelta::Pixels(point(px(0.), delta)),
                    touch_phase,
                    ..Default::default()
                });
                view.run_until_parked();
            }
            if view.debug_bounds(id).unwrap().center() == center {
                break;
            }
        }
        let actual = view.debug_bounds(id).unwrap();
        assert!(
            panel.contains(&actual.center()),
            "{id} {actual:?} in {panel:?}"
        );
        actual
    };
    let check = |view: &mut VisualTestContext, status| {
        badge(view, Some(status));
        let panel = view.debug_bounds("orchestra").unwrap();
        let body = reveal(view, "instrument-body");
        let line = px(3. * crate::style::TextRole::Body.line_height());
        assert!(body.size.height >= line, "{status} {body:?}");
        assert!(body.top().max(panel.top()) + line <= body.bottom().min(panel.bottom()));
        for id in [
            "orchestra-tab-body",
            "orchestra-tab-always-on",
            "orchestra-tab-global-orc",
            "orchestra-tab-global-sco",
        ] {
            let tab = reveal(view, id);
            let editor = view.debug_bounds("orchestra-editor").unwrap();
            assert!(
                tab.bottom() <= editor.bottom() + px(1.),
                "{status} {tab:?} in {editor:?}"
            );
        }
    };

    edit(
        &mut view,
        &study.project,
        "aTone poscil p5 * <gain>, p4\nouts aTone, aTone",
    );
    check(&mut view, MODIFIED);
    reveal(&mut view, ACTION);
    click(&mut view, ACTION);
    badge(&mut view, Some(APPLYING));
    study.player.update(cx, |player, cx| {
        player.finish_test_assignment(Err("Invalid opcode in the submitted instrument. The previous definition is still playing. Correct the instrument body and apply again."));
        cx.notify();
    });
    check(&mut view, FAILED);
    click(&mut view, "orchestra-tab-global-sco");
    assert_eq!(
        cx.read(|cx| study.project.read(cx).instrument_tab()),
        InstrumentTab::GlobalSco
    );
    reveal(&mut view, "orchestra-tab-body");
    click(&mut view, "orchestra-tab-body");
    change_gain(&study, &mut view);
    check(&mut view, NEXT);
    click(&mut view, "orchestra-tab-global-sco");
    assert_eq!(
        cx.read(|cx| study.project.read(cx).instrument_tab()),
        InstrumentTab::GlobalSco
    );
}
