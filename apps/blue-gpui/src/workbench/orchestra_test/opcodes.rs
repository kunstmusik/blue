use super::{Playback, ProjectEditor, Workbench, click, show};
use crate::{
    project::Target,
    test_support::open_score,
    workbench::{PanelKey, opcodes::OpcodePanel},
};
use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext, px, size};

const STUDY: &str = include_str!("../../../../../rust/fixtures/instrument-udos.blue");
const GENERIC: &str = "aSignal xin\naOut = aSignal * 0.25\nxout aOut";
const BUILDER: &str = "aOut = aSignal * 2\nxout aOut";

struct Study {
    dir: tempfile::TempDir,
    shell: Entity<Workbench>,
    project: Entity<ProjectEditor>,
    panel: Entity<OpcodePanel>,
}
impl Study {
    fn open(cx: &mut TestAppContext) -> (Self, VisualTestContext) {
        let (dir, shell, mut view) = open_score(cx, STUDY, true);
        show(&mut view, &shell);
        let (project, panel) = cx.read(|cx| {
            let s = shell.read(cx);
            let Playback::Project(p) = &s.playback else {
                panic!()
            };
            (
                p.clone(),
                s.orchestra.as_ref().unwrap().read(cx).opcodes.clone(),
            )
        });
        click(&mut view, "orchestra-tab-udo");
        click(&mut view, "opcode-row-0");
        (
            Self {
                dir,
                shell,
                project,
                panel,
            },
            view,
        )
    }
    fn edit(&self, view: &mut VisualTestContext, text: &'static str) {
        view.update(|w, cx| {
            self.panel.read(cx).editor().unwrap().update(cx, |e, cx| {
                e.set_value(text, w, cx);
                e.focus(w, cx)
            });
        });
        view.run_until_parked();
        view.update(|_, cx| assert!(self.panel.read(cx).dirty(cx)));
    }
    fn csd(&self, cx: &TestAppContext) -> String {
        cx.read(|cx| self.project.read(cx).csd().unwrap().to_string())
    }
}

fn edit_callers(cx: &mut TestAppContext) -> [String; 3] {
    let (study, mut view) = Study::open(cx);
    let original = study.csd(cx);
    study.edit(&mut view, GENERIC);
    click(&mut view, "instrument-1");
    let first = study.csd(cx);
    assert_ne!(first, original);
    cx.read(|cx| {
        let p = study.project.read(cx);
        assert_eq!(
            p.selected_instrument(),
            Some(p.instruments()[1].id.as_str())
        );
        let panel = study.panel.read(cx);
        assert_eq!(panel.instrument_target(), p.selected_instrument());
        assert!(panel.editor().is_none());
        let doc = p.history().unwrap().document();
        assert_eq!(
            doc.instrument_opcode_state(&p.instruments()[0].id)
                .unwrap()
                .opcodes[0]
                .code,
            GENERIC
        );
        assert!(
            doc.project_opcode_state().unwrap().opcodes[0]
                .code
                .contains("0.125")
        );
    });
    click(&mut view, "orchestra-tab-udo");
    click(&mut view, "opcode-row-0");
    study.edit(&mut view, BUILDER);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let after = study.csd(cx);
    assert_ne!(after, first);
    let reopened = ProjectEditor::open(study.dir.path().join("score.blue"), true);
    assert_eq!(&*reopened.csd().unwrap(), after.as_str());
    for expected in [&first, &original] {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert_eq!(&study.csd(cx), expected);
    }
    for expected in [&first, &after] {
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
        assert_eq!(&study.csd(cx), expected);
    }
    cx.read(|cx| assert!(!study.project.read(cx).history().unwrap().dirty()));
    [original, first, after]
}

#[gpui::test]
fn opcodes_switch_owners_replay_and_reopen(cx: &mut TestAppContext) {
    edit_callers(cx);
}

#[gpui::test]
fn instrument_completion_tracks_draft_and_rejects_detached_buffers(cx: &mut TestAppContext) {
    use crate::{project::InstrumentTab, workbench::opcodes::OpcodeField};
    use gpui_kit::component::input::Position;
    let (study, mut view) = Study::open(cx);
    let old_editor = view.update(|window, cx| {
        let panel = study.panel.read(cx);
        let signature = panel.signature_input(OpcodeField::Name).unwrap();
        let editor = panel.editor().unwrap();
        signature.update(cx, |input, cx| input.set_value("DraftGain", window, cx));
        editor
    });
    // Deliver the signature change, which dismisses any earlier completion
    // request, before the user requests completions in the code buffer.
    view.run_until_parked();
    view.update(|window, cx| {
        old_editor.update(cx, |editor, cx| {
            editor.set_cursor_position(Position::new(0, 0), window, cx);
            editor.show_completions(window, cx);
        });
    });
    view.run_until_parked();
    cx.read(|cx| {
        let menu = old_editor.read(cx).completion_menu_state();
        assert!(menu.open);
        assert!(menu.items.iter().any(|item| item.label == "DraftGain"));
        assert!(menu.items.iter().any(|item| {
            item.label == "ToneGain"
                && item
                    .detail
                    .as_deref()
                    .is_some_and(|detail| detail.ends_with("Project UDO"))
        }));
    });
    click(&mut view, "opcode-comments-tab");
    cx.read(|cx| {
        assert!(
            study
                .panel
                .read(cx)
                .editor()
                .unwrap()
                .read(cx)
                .lsp()
                .completion_provider
                .is_none()
        );
    });
    view.update(|window, cx| {
        study
            .panel
            .update(cx, |panel, cx| assert!(panel.cancel(window, cx)));
    });
    click(&mut view, "instrument-1");
    click(&mut view, "orchestra-tab-code");
    let body = view.update(|window, cx| {
        let body = study
            .project
            .read(cx)
            .instrument_editor(InstrumentTab::Body)
            .unwrap()
            .clone();
        body.update(cx, |editor, cx| {
            editor.set_cursor_position(Position::new(0, 0), window, cx);
            editor.show_completions(window, cx);
        });
        body
    });
    view.run_until_parked();
    cx.read(|cx| {
        let menu = body.read(cx).completion_menu_state();
        assert!(menu.open);
        let udos = menu
            .items
            .iter()
            .filter(|item| {
                item.detail
                    .as_deref()
                    .is_some_and(|detail| detail.contains(" UDO"))
            })
            .collect::<Vec<_>>();
        let [item] = udos.as_slice() else {
            panic!("expected one local definition among the completion rows")
        };
        assert_eq!(item.label, "ToneGain");
        assert!(item.detail.as_deref().unwrap().ends_with("Instrument UDO"));
    });
    view.update(|window, cx| {
        old_editor.update(cx, |editor, cx| editor.show_completions(window, cx));
    });
    view.run_until_parked();
    assert!(!cx.read(|cx| old_editor.read(cx).completion_menu_state().open));
}

#[gpui::test]
fn opcodes_dirty_owner_cannot_replace_the_instrument_clipboard(cx: &mut TestAppContext) {
    use super::rows::menu;
    let (study, mut view) = Study::open(cx);
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-copy");
    study.edit(&mut view, GENERIC);
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    study.edit(&mut view, "aSignal xin\nxout aSignal");
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-copy");
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    menu(&mut view, "instrument-1");
    click(&mut view, "orchestra-paste");
    cx.read(|cx| {
        let p = study.project.read(cx);
        assert_eq!(p.instruments().len(), 3);
        let copied = p
            .history()
            .unwrap()
            .document()
            .instrument_opcode_state(&p.instruments()[2].id)
            .unwrap();
        assert!(copied.opcodes[0].code.contains("0.5"));
    });
}

#[gpui::test]
fn opcodes_displaced_draft_keeps_text_until_cancel(cx: &mut TestAppContext) {
    let (study, mut view) = Study::open(cx);
    study.edit(&mut view, GENERIC);
    view.update(|w, cx| {
        let destination = study.project.read(cx).instruments()[1].id.clone();
        study.project.update(cx, |p, cx| {
            p.accept_selection(&Target::Instrument(destination.clone()), w, cx)
        });
        study.panel.update(cx, |v, cx| {
            v.refresh(w, cx);
            assert!(v.prepare_draft(cx).is_err());
            assert_eq!(v.editor().unwrap().read(cx).value().to_string(), GENERIC);
            assert!(v.cancel(w, cx));
            assert_eq!(v.instrument_target(), Some(destination.as_str()));
            assert!(v.editor().is_none());
        });
        assert!(!study.project.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn opcodes_orchestra_floating_save(cx: &mut TestAppContext) {
    let (study, mut main) = Study::open(cx);
    let id = main.update(|w, cx| {
        study.shell.update(cx, |s, cx| {
            let id = s
                .pane_for(PanelKey::Orchestra, cx)
                .unwrap()
                .entity_id()
                .into();
            s.float_panels(id, false, w, cx);
            id
        })
    });
    main.run_until_parked();
    let host = cx.read(|cx| study.shell.read(cx).frames.host(id).unwrap().0);
    let mut frame = VisualTestContext::from_window(host, cx);
    frame.simulate_resize(size(px(940.), px(650.)));
    frame.run_until_parked();
    study.edit(&mut frame, GENERIC);
    frame.dispatch_action(crate::SaveProject);
    frame.run_until_parked();
    let reopened = ProjectEditor::open(study.dir.path().join("score.blue"), true);
    assert!(reopened.csd().unwrap().contains("aSignal * 0.25"));
    cx.read(|cx| assert!(!study.shell.read(cx).opcode_draft(cx)));
}

#[gpui::test]
#[ignore = "requires the current Blue Engine with Csound 7, renders temporary WAV files"]
fn offline_instrument_opcodes_change_only_their_own_tone(cx: &mut TestAppContext) {
    let peaks = edit_callers(cx).map(|csd| {
        let pcm = super::rows::render_pcm(&csd);
        [0, 17640].map(|start| {
            pcm.as_chunks::<4>().0[start..start + 8000]
                .iter()
                .map(|frame| i16::from_le_bytes([frame[0], frame[1]]).unsigned_abs())
                .max()
                .unwrap()
        })
    });
    eprintln!("Generic and BlueSynthBuilder PCM peaks {peaks:?}");
    for (actual, expected) in peaks
        .into_iter()
        .zip([[3277, 4915], [1638, 4915], [1638, 3277]])
    {
        for (peak, target) in actual.into_iter().zip(expected) {
            assert!(peak.abs_diff(target) < 6);
        }
    }
}

#[gpui::test]
fn bsb_opcode_range_selection_settles_the_pending_single_row_body(cx: &mut TestAppContext) {
    let (study, mut view) = Study::open(cx);
    click(&mut view, "instrument-1");
    click(&mut view, "orchestra-tab-udo");
    click(&mut view, "opcode-row-0");
    click(&mut view, "opcode-add");
    let rows = |cx: &gpui::App| study.panel.read(cx).state().unwrap().opcodes.clone();
    let original = cx.read(rows);
    assert_eq!(original.len(), 2);
    const TEXT: &str = "; BSB private draft";
    study.edit(&mut view, TEXT);
    assert_eq!(cx.read(rows), original);
    let first = view.debug_bounds("opcode-row-0").unwrap().center();
    view.simulate_click(
        first,
        gpui::Modifiers {
            shift: true,
            ..gpui::Modifiers::default()
        },
    );
    view.run_until_parked();
    let edited = cx.read(rows);
    assert_eq!(edited[0], original[0]);
    assert_eq!(edited[1].id, original[1].id);
    assert_eq!(edited[1].code, TEXT);
    cx.read(|cx| {
        let panel = study.panel.read(cx);
        assert!(panel.editor().is_none());
        assert!(
            edited
                .iter()
                .all(|row| panel.selected_rows().contains(&row.id))
        );
        assert_eq!(
            study.project.read(cx).history().unwrap().undo_label(),
            Some("Edit Instrument UDO")
        );
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(rows), original);
}

#[gpui::test]
fn bsb_widget_keys_are_scoped_per_instrument_and_include_global_sco(cx: &mut TestAppContext) {
    use crate::project::InstrumentTab;
    use blue_data::project::{ArrangementEdit, BsbEdit, BsbWidgetType, ProjectOperation};
    use std::{cell::RefCell, rc::Rc};
    let (study, mut view) = Study::open(cx);
    let apply = |view: &mut VisualTestContext, op: ProjectOperation| {
        view.update(|window, cx| {
            study.shell.update(cx, |wb, cx| {
                assert!(wb.apply_project_command(op.into(), window, cx));
            });
        });
        view.run_until_parked();
    };
    let add_knob = |view: &mut VisualTestContext, target: &str, widget: &str, name: &str| {
        let add = view.read(|cx| {
            study
                .project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .arrangement_patch(ArrangementEdit::Bsb {
                    target: target.to_owned(),
                    edit: BsbEdit::AddWidget {
                        parent: None,
                        widget: widget.to_owned(),
                        kind: BsbWidgetType::Knob,
                        x: 0,
                        y: 0,
                    },
                })
        });
        apply(view, ProjectOperation::Arrangement(add));
        let rename = view.read(|cx| {
            study
                .project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .arrangement_patch(ArrangementEdit::Bsb {
                    target: target.to_owned(),
                    edit: BsbEdit::RenameWidget {
                        widget: widget.to_owned(),
                        name: name.to_owned(),
                    },
                })
        });
        apply(view, ProjectOperation::Arrangement(rename));
    };

    // Add a second BSB instrument so we can verify cross-instrument isolation.
    let add_bsb = view.read(|cx| {
        study
            .project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .arrangement_patch(ArrangementEdit::AddBsb {})
    });
    apply(&mut view, ProjectOperation::Arrangement(add_bsb));
    let targets = cx.read(|cx| {
        study
            .project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .instrument_targets()
            .into_iter()
            .filter(|t| t.always_on.is_some())
            .map(|t| t.id)
            .collect::<Vec<_>>()
    });
    assert!(targets.len() >= 2, "{targets:?}");
    add_knob(&mut view, &targets[0], "wk-a", "onlyFirst");
    add_knob(&mut view, &targets[1], "wk-b", "onlySecond");

    let rows_for =
        |view: &mut VisualTestContext,
         editor: &gpui_kit::Entity<gpui_kit::component::input::EditorState>| {
            let provider =
                view.read(|cx| editor.read(cx).lsp().completion_provider.clone().unwrap());
            let slot = Rc::new(RefCell::new(None));
            let out = slot.clone();
            view.update(|window, cx| {
                let task = provider.completions(
                    &gpui_kit::component::input::Rope::from("i1 = <only"),
                    10,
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
            view.run_until_parked();
            let lsp_types::CompletionResponse::Array(rows) =
                slot.borrow_mut().take().unwrap().unwrap()
            else {
                panic!("expected completion array");
            };
            rows.into_iter().map(|r| r.label).collect::<Vec<_>>()
        };

    // Select first BSB instrument and check Body and GlobalSco.
    click(&mut view, "instrument-1");
    click(&mut view, "orchestra-tab-code");
    let body = cx.read(|cx| {
        study
            .project
            .read(cx)
            .editor_of(&targets[0], InstrumentTab::Body)
            .unwrap()
            .clone()
    });
    assert_eq!(rows_for(&mut view, &body), vec!["<onlyFirst>"]);

    view.update(|window, cx| {
        study.project.update(cx, |project, cx| {
            project.set_tab_of(&targets[0], InstrumentTab::GlobalSco, window, cx);
        });
    });
    view.run_until_parked();
    let global_sco = cx.read(|cx| {
        study
            .project
            .read(cx)
            .editor_of(&targets[0], InstrumentTab::GlobalSco)
            .unwrap()
            .clone()
    });
    assert_eq!(rows_for(&mut view, &global_sco), vec!["<onlyFirst>"]);
}
