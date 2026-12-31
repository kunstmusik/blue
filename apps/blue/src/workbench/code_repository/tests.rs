mod exchange;

use super::{Content, Node, Profile, ROOT_ID, open, tree::Action};
use crate::test_support;
use gpui_kit as gpui;
use gpui_kit::{
    EntityInputHandler, Modifiers, TestAppContext, VisualTestContext, component::WindowExt,
};

#[gpui::test]
fn only_explicit_save_publishes_the_modal_draft(cx: &mut TestAppContext) {
    let (project, _, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let profile = Profile::at(project.path(), &project.path().join("codeRepository.xml")).unwrap();
    let original = profile.load().unwrap();

    view.update(|window, cx| {
        let editor = open(Some(profile.clone()), window, cx).unwrap();
        editor.update(cx, |editor, cx| {
            assert!(editor.pending);
            editor.dismiss(window, cx);
        });
        assert!(!window.has_active_dialog(cx));
    });
    view.run_until_parked();
    assert_eq!(profile.load().unwrap(), original);
    assert!(!project.path().join("blue_code_repository.sqlite").exists());

    let editor = view.update(|window, cx| open(Some(profile.clone()), window, cx).unwrap());
    view.run_until_parked();
    view.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.action(ROOT_ID, Action::AddSnippet, window, cx);
            editor.code.as_ref().unwrap().update(cx, |code, cx| {
                code.set_value("aL\t= 0.5\n", window, cx);
            });
            editor.save(window, cx);
            assert!(editor.pending);
            editor.dismiss(window, cx);
            assert!(editor.dialog.is_some());
            // A queued buffer update can land before the readonly view renders.
            editor.code.as_ref().unwrap().update(cx, |code, cx| {
                code.set_value("aL\t= 0.75\n", window, cx);
            });
        });
    });
    view.run_until_parked();
    let first = profile.load().unwrap();
    assert_eq!(first.revision, original.revision + 1);
    assert_eq!(
        first.root.children()[0].content,
        Content::Snippet("aL\t= 0.5\n".into())
    );
    view.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        editor.update(cx, |editor, cx| {
            assert!(!editor.pending);
            assert!(editor.changed(cx));
            editor.save(window, cx);
        });
    });
    view.run_until_parked();
    view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    let reopened = profile.load().unwrap();
    assert_eq!(reopened.revision, original.revision + 2);
    assert_eq!(
        reopened.root.children()[0].content,
        Content::Snippet("aL\t= 0.75\n".into())
    );
}

fn click(view: &mut VisualTestContext, id: &'static str) {
    let at = view.debug_bounds(id).unwrap().center();
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
}

fn repository_close(view: &mut VisualTestContext) -> Vec<gpui::Point<gpui::Pixels>> {
    let dialog = view.debug_bounds("dialog-0").unwrap();
    view.update(|window, _| {
        gpui::base::test_support::snapshots(window)
            .into_iter()
            .filter(|node| node.role() == Some(gpui::Role::Button) && node.label() == Some("Close"))
            .map(|node| node.bounds().center())
            .filter(|at| {
                dialog.contains(at) && at.x > dialog.center().x && at.y < dialog.center().y
            })
            .collect::<Vec<_>>()
    })
}

#[gpui::test]
fn publication_prevents_close_and_cancel_until_the_worker_finishes(cx: &mut TestAppContext) {
    use super::Work;
    use gpui::base::test_support::find;

    let (dir, _, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let profile = Profile::at(dir.path(), &dir.path().join("codeRepository.xml")).unwrap();
    let saved = stored_snippet(&profile);
    let editor = view.update(|window, cx| open(Some(profile.clone()), window, cx).unwrap());
    view.run_until_parked();
    click(&mut view, "code-repository-row-frequency");
    let code = view.read(|cx| editor.read(cx).code.clone().unwrap());
    view.update(|window, cx| code.update(cx, |code, cx| code.set_value("unsaved", window, cx)));
    view.run_until_parked();
    assert_eq!(repository_close(&mut view).len(), 1);
    for work in [Work::Save, Work::Import] {
        let ticket = view.update(|window, cx| {
            editor.update(cx, |editor, cx| editor.begin(work, window, cx).unwrap())
        });
        view.run_until_parked();
        assert!(repository_close(&mut view).is_empty());
        view.update(|window, _| {
            let cancel = find(window, &[], &"code-repository-cancel".into()).unwrap();
            assert!(cancel.visible());
            assert_eq!(cancel.disabled(), Some(true));
        });
        test_support::press_key(&mut view, "escape");
        view.run_until_parked();
        view.update(|window, cx| {
            assert!(window.has_active_dialog(cx));
            editor.update(cx, |editor, cx| {
                assert!(editor.owns_ticket(&ticket));
                assert!(editor.discard_prompt.is_none());
                assert_eq!(editor.code.as_ref(), Some(&code));
                assert_eq!(code.read(cx).value().as_ref(), "unsaved");
                editor.clear_job();
                cx.notify();
            });
        });
        view.run_until_parked();
        assert_eq!(repository_close(&mut view).len(), 1);
    }
    assert_eq!(profile.load().unwrap(), saved);
}

#[gpui::test]
fn dismissal_confirms_pending_buffers_and_keeps_edits_until_discarded(cx: &mut TestAppContext) {
    use crate::style::{palette, probe::Probe};
    let probe = Probe::start();
    let (project, _, mut view) = test_support::open_score(cx, test_support::SINE, true);
    view.simulate_accessibility_activation();
    let profile = Profile::at(project.path(), &project.path().join("codeRepository.xml")).unwrap();
    let empty = profile.load().unwrap();
    let mut root = empty.root.clone();
    root.children_mut().unwrap().push(Node {
        id: "snippet".into(),
        name: "Stored".into(),
        content: Content::Snippet("stored text".into()),
    });
    let stored = profile.save(&empty, &root).unwrap();

    let editor = view.update(|window, cx| open(Some(profile.clone()), window, cx).unwrap());
    view.run_until_parked();
    Probe::assert_named_dialog(&mut view, "Code Repository Editor");
    view.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.action("snippet", Action::Rename, window, cx);
            let name = editor.name.as_ref().unwrap();
            name.update(cx, |name, cx| {
                name.set_value("Pending name", window, cx);
                name.replace_and_mark_text_in_range(None, "試", None, window, cx);
            });
            assert!(editor.composing(cx));
            editor.dismiss(window, cx);
            assert!(editor.discard_prompt.is_none());
            editor.name.as_ref().unwrap().update(cx, |name, cx| {
                name.unmark_text(window, cx);
                name.set_value("Pending name", window, cx);
            });
            editor.code.as_ref().unwrap().update(cx, |code, cx| {
                code.set_value("pending code", window, cx);
            });
            assert!(!editor.dirty);
            assert!(editor.changed(cx));
        });
    });
    view.run_until_parked();
    // Use the real top-right Close, including its Cancel dispatch. A dirty
    // editor must still ask before abandoning either draft.
    let close = repository_close(&mut view);
    assert_eq!(close.len(), 1);
    view.simulate_click(close[0], Modifiers::default());
    view.run_until_parked();
    assert!(view.read(|cx| editor.read(cx).discard_prompt.is_some()));
    view.update(|window, _| {
        probe.assert_dialog(
            window,
            "Discard Unsaved Changes?",
            "Discard unsaved changes to the Code Repository?",
        )
    });
    for _ in 0..10 {
        view.dispatch_action(crate::zoom::ZoomIn);
    }
    view.simulate_resize(gpui::size(gpui::px(480.), gpui::px(720.)));
    view.run_until_parked();
    assert_eq!(view.read(crate::zoom::percent), 200);
    use gpui::component::ActiveTheme;
    let danger = view.read(|cx| cx.theme().button_danger_foreground);
    let keep = probe.assert_button_in_dialog(
        &mut view,
        "dialog-1",
        "code-repository-keep-editing",
        "Keep Editing",
        gpui::rgb(palette::BRIGHT).into(),
    );
    let discard = probe.assert_button_in_dialog(
        &mut view,
        "dialog-1",
        "code-repository-discard",
        "Discard Changes",
        danger,
    );
    assert_eq!(keep.focused(), Some(true));
    assert_eq!(discard.focused(), Some(false));
    let (keep, discard) = (keep.bounds(), discard.bounds());
    assert!(keep.bottom() <= discard.origin.y);
    for action in ["enter", "escape", "click"] {
        if action == "click" {
            click(&mut view, "code-repository-keep-editing");
        } else {
            test_support::press_key(&mut view, action);
        }
        view.update(|window, cx| {
            assert!(window.has_active_dialog(cx));
            editor.update(cx, |editor, cx| {
                assert!(editor.discard_prompt.is_none(), "{action}");
                assert!(editor.focus.contains_focused(window, cx), "{action}");
                assert_eq!(
                    editor.name.as_ref().unwrap().read(cx).value().as_ref(),
                    "Pending name"
                );
                assert_eq!(
                    editor.code.as_ref().unwrap().read(cx).value().as_ref(),
                    "pending code"
                );
                editor.dismiss(window, cx);
            });
        });
        view.run_until_parked();
    }
    click(&mut view, "code-repository-discard");
    view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    assert_eq!(profile.load().unwrap(), stored);
}

const SNIPPET: &str = "220\n; café\tinstrument";

fn stored_snippet(profile: &Profile) -> super::Snapshot {
    let empty = profile.load().unwrap();
    let mut root = empty.root.clone();
    root.children_mut().unwrap().push(Node {
        id: "stored-code".into(),
        name: "Filters".into(),
        content: Content::Group(vec![Node {
            id: "frequency".into(),
            name: "Set frequency".into(),
            content: Content::Snippet(SNIPPET.into()),
        }]),
    });
    profile.save(&empty, &root).unwrap()
}

fn orchestra_source(
    view: &mut VisualTestContext,
    shell: &gpui::Entity<super::super::Workbench>,
) -> gpui::Entity<gpui::component::input::EditorState> {
    use super::super::{PanelKey, Playback};
    use gpui_kit::Focusable;

    view.simulate_keystrokes(PanelKey::Orchestra.shortcut().unwrap());
    view.run_until_parked();
    let mut point = view.debug_bounds("instrument-0").unwrap().center();
    point.x = view.debug_bounds("instrument-0").unwrap().left() + gpui::px(4.);
    view.simulate_click(point, Modifiers::default());
    view.run_until_parked();
    let input = view.update(|window, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project");
        };
        let input = project
            .read(cx)
            .instrument_editor(crate::project::InstrumentTab::Body)
            .unwrap()
            .clone();
        input.update(cx, |input, cx| {
            input.set_selected_range(8..10, cx);
            input.focus_handle(cx).focus(window, cx);
        });
        input
    });
    view.run_until_parked();
    input
}

pub(super) struct SnippetProfile(pub(super) Profile);
impl gpui::Global for SnippetProfile {}

fn invoke_picker(
    view: &mut VisualTestContext,
    input: &gpui::Entity<gpui::component::input::EditorState>,
    profile: &Profile,
) {
    view.update(|window, cx| {
        cx.set_global(SnippetProfile(profile.clone()));
        let action = super::InsertSnippet::new(input, window, cx);
        window.dispatch_action(Box::new(action), cx);
    });
    view.run_until_parked();
    view.update(|window, cx| assert!(window.has_active_dialog(cx)));
}

#[gpui::test]
fn selected_orchestra_text_opens_add_dialog_with_exact_slice(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let profile = Profile::at(dir.path(), &dir.path().join("codeRepository.xml")).unwrap();
    let before = profile.load().unwrap();
    let input = orchestra_source(&mut view, &shell);
    let original = view.update(|window, cx| {
        cx.set_global(SnippetProfile(profile.clone()));
        input.update(cx, |e, cx| {
            let prefix = "prefix🎻\n";
            let selected = "π🎵\t p4\n";
            e.set_value(format!("{prefix}{selected}suffix"), window, cx);
            e.set_selected_range(prefix.len()..prefix.len() + selected.len(), cx);
        });
        let mut action = super::InsertSnippet::new(&input, window, cx);
        action.capture = true;
        window.dispatch_action(Box::new(action), cx);
        input.read(cx).value().to_string()
    });
    view.run_until_parked();
    assert_eq!(profile.load().unwrap(), before);
    crate::style::probe::Probe::assert_named_dialog(&mut view, "Add to Code Repository");
    assert!(view.debug_bounds("code-repository-capture").is_some());
    assert!(view.debug_bounds("code-repository-editor").is_none());
    click(&mut view, "code-repository-capture-add");
    let saved = profile.load().unwrap();
    let Content::Root(rows) = saved.root.content else {
        panic!()
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].content, Content::Snippet("π🎵\t p4\n".into()));
    assert_eq!(
        view.update(|_, cx| input.read(cx).value().to_string()),
        original
    );
}

#[gpui::test]
fn global_score_rejects_stale_menu_text_and_inserts_into_the_current_editor(
    cx: &mut TestAppContext,
) {
    use super::super::{PanelKey, Playback};
    use gpui_kit::Focusable;
    let (dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let profile = Profile::at(dir.path(), &dir.path().join("codeRepository.xml")).unwrap();
    let saved = stored_snippet(&profile);
    view.simulate_keystrokes(PanelKey::GlobalScore.shortcut().unwrap());
    view.run_until_parked();
    let input = view.update(|window, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        let input = project
            .read(cx)
            .project_code_editor(blue_data::project::ProjectCodeField::GlobalScore)
            .unwrap()
            .clone();
        input.update(cx, |e, cx| {
            e.set_value("old", window, cx);
            e.set_selected_range(0..3, cx);
            e.focus_handle(cx).focus(window, cx);
        });
        let action = super::InsertSnippet::new(&input, window, cx);
        input.update(cx, |e, cx| {
            e.set_value("new", window, cx);
            e.set_selected_range(0..3, cx);
        });
        assert!(!action.matches(&input, window, cx));
        input
    });
    view.run_until_parked();
    invoke_picker(&mut view, &input, &profile);
    click(&mut view, "code-repository-row-frequency");
    click(&mut view, "code-repository-insert");
    view.update(|_, cx| assert_eq!(input.read(cx).value().as_ref(), SNIPPET));
    assert_eq!(profile.load().unwrap(), saved);
}

#[gpui::test]
fn repository_snippet_inserts_exact_text_as_one_editor_undo(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let profile = Profile::at(dir.path(), &dir.path().join("codeRepository.xml")).unwrap();
    let stored = stored_snippet(&profile);
    let input = orchestra_source(&mut view, &shell);
    let revision = |cx: &gpui::App| {
        let super::super::Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project");
        };
        project.read(cx).history().unwrap().document().revision()
    };
    let committed_revision = view.update(|_, cx| revision(cx));
    let original = view.update(|_, cx| input.read(cx).value().to_string());
    invoke_picker(&mut view, &input, &profile);
    let title = "Insert Code Repository Snippet";
    crate::style::probe::Probe::assert_named_dialog(&mut view, title);
    let dialog = view.debug_bounds("dialog-0").unwrap();
    let body = view.debug_bounds("code-repository-editor").unwrap();
    let (rem, width, initial) = view.update(|window, cx| {
        (
            window.rem_size(),
            crate::style::dialog_title_width(title, window, cx),
            window.viewport_size(),
        )
    });
    let close = repository_close(&mut view);
    assert_eq!(close.len(), 1);
    let unit = |n| crate::style::unit(n).to_pixels(rem);
    assert!((body.top() - dialog.top() - unit(16. + 20. + 8.)).abs() <= gpui::px(2.));
    assert!(dialog.left() + unit(16.) + width <= close[0].x - unit(12.));
    view.simulate_resize(gpui::size(gpui::px(250.), gpui::px(620.)));
    view.run_until_parked();
    assert!(repository_close(&mut view).is_empty());
    crate::style::probe::Probe::assert_named_dialog(&mut view, title);
    view.update(|window, _| {
        let cancel =
            gpui::base::test_support::find(window, &[], &"code-repository-cancel".into()).unwrap();
        assert!(cancel.visible());
        assert_ne!(cancel.disabled(), Some(true));
    });
    view.simulate_resize(initial);
    assert_eq!(&original[8..10], "p4");
    view.run_until_parked();
    click(&mut view, "code-repository-row-frequency");
    click(&mut view, "code-repository-insert");
    view.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        let expected = format!("{}{SNIPPET}{}", &original[..8], &original[10..]);
        assert_eq!(input.read(cx).value().as_ref(), expected);
        assert_eq!(revision(cx), committed_revision);
        window.dispatch_action(Box::new(gpui::base::input::Undo), cx);
    });
    view.run_until_parked();
    view.update(|_, cx| {
        assert_eq!(input.read(cx).value().as_ref(), original);
    });
    assert_eq!(profile.load().unwrap(), stored);
}

#[gpui::test]
fn repository_pick_cancellation_and_stale_selection_cannot_write(cx: &mut TestAppContext) {
    use super::{insert::Insertion, open_in_mode};

    let (dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let profile = Profile::at(dir.path(), &dir.path().join("codeRepository.xml")).unwrap();
    let stored = stored_snippet(&profile);
    let input = orchestra_source(&mut view, &shell);
    let original = view.update(|_, cx| input.read(cx).value().to_string());
    let open = |view: &mut VisualTestContext| {
        view.update(|window, cx| {
            let target = Insertion::new(&input, |_, _| true, window, cx).unwrap();
            open_in_mode(Some(profile.clone()), Some(target), window, cx).unwrap()
        })
    };
    let cancel = open(&mut view);
    view.run_until_parked();
    click(&mut view, "code-repository-row-frequency");
    view.update(|window, cx| cancel.update(cx, |editor, cx| editor.dismiss(window, cx)));
    view.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        assert_eq!(input.read(cx).value().as_ref(), original);
    });

    let stale = open(&mut view);
    view.run_until_parked();
    click(&mut view, "code-repository-row-frequency");
    view.update(|_, cx| {
        input.update(cx, |input, cx| input.set_selected_range(10..10, cx));
    });
    click(&mut view, "code-repository-insert");
    view.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        assert!(
            stale
                .read(cx)
                .error
                .as_deref()
                .unwrap()
                .contains("editor changed")
        );
        assert_eq!(input.read(cx).value().as_ref(), original);
        stale.update(cx, |editor, cx| editor.dismiss(window, cx));
    });
    let composing = open(&mut view);
    view.run_until_parked();
    click(&mut view, "code-repository-row-frequency");
    view.update(|window, cx| {
        input.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "試", None, window, cx);
            assert!(input.is_composing());
        });
        composing.update(cx, |editor, cx| {
            editor.insert_snippet(window, cx);
            assert!(editor.error.is_some());
            editor.dismiss(window, cx);
        });
        assert!(input.read(cx).value().contains("試"));
        assert!(!input.read(cx).value().contains(SNIPPET));
    });
    assert_eq!(profile.load().unwrap(), stored);
}

#[gpui::test]
fn repository_action_rejects_insertion_after_the_orchestra_tab_changes(cx: &mut TestAppContext) {
    use super::super::Playback;
    use crate::project::InstrumentTab;

    let (dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let profile = Profile::at(dir.path(), &dir.path().join("codeRepository.xml")).unwrap();
    let stored = stored_snippet(&profile);
    let input = orchestra_source(&mut view, &shell);
    let original = view.update(|_, cx| input.read(cx).value().to_string());
    invoke_picker(&mut view, &input, &profile);
    click(&mut view, "code-repository-row-frequency");
    let (other, other_original) = view.update(|window, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project");
        };
        let project = project.clone();
        project.update(cx, |project, cx| {
            project.set_instrument_tab(InstrumentTab::GlobalOrc, window, cx);
            assert_eq!(project.instrument_tab(), InstrumentTab::GlobalOrc);
            let other = project
                .instrument_editor(InstrumentTab::GlobalOrc)
                .unwrap()
                .clone();
            let original = other.read(cx).value().to_string();
            (other, original)
        })
    });
    view.run_until_parked();
    click(&mut view, "code-repository-insert");
    view.update(|window, cx| {
        assert!(
            window.has_active_dialog(cx),
            "a rejected insert leaves the chooser open"
        );
        assert_eq!(input.read(cx).selected_range(), 8..10);
        assert_eq!(input.read(cx).value().as_ref(), original);
        assert_eq!(other.read(cx).value().as_ref(), other_original);
    });
    assert_eq!(profile.load().unwrap(), stored);
}

#[gpui::test]
fn repository_live_code_inserts_locally_and_rejects_a_stale_project(cx: &mut TestAppContext) {
    use super::super::{PanelKey, Playback};
    use gpui::Focusable;

    let (dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let profile = Profile::at(dir.path(), &dir.path().join("codeRepository.xml")).unwrap();
    let stored = stored_snippet(&profile);
    let (project, live) = view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.activate_panel(PanelKey::BlueLive, window, cx);
            let Playback::Project(project) = &owner.playback else {
                unreachable!()
            };
            (project.clone(), owner.blue_live.clone().unwrap())
        })
    });
    view.run_until_parked();
    click(&mut view, "blue-live-tab-Live Code");
    let input = cx.read(|cx| live.read(cx).live_code_input_for_test());
    view.update(|window, cx| {
        input.update(cx, |input, cx| input.focus_handle(cx).focus(window, cx))
    });
    let revision = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    invoke_picker(&mut view, &input, &profile);
    click(&mut view, "code-repository-row-frequency");
    click(&mut view, "code-repository-insert");
    cx.read(|cx| {
        assert_eq!(input.read(cx).value().as_ref(), SNIPPET);
        assert_eq!(
            project.read(cx).history().unwrap().document().revision(),
            revision
        );
    });
    view.update(|window, cx| window.dispatch_action(Box::new(gpui::base::input::Undo), cx));
    view.run_until_parked();
    assert!(cx.read(|cx| input.read(cx).value().is_empty()));

    invoke_picker(&mut view, &input, &profile);
    click(&mut view, "code-repository-row-frequency");
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            use blue_data::project::{BlueLiveEdit, ProjectOperation};
            let doc = project.read(cx).history().unwrap().document();
            let command = ProjectOperation::BlueLive(
                doc.blue_live_patch(BlueLiveEdit::SetTempo { tempo: 90 }),
            );
            assert!(owner.apply_project_command(command.into(), window, cx));
        });
    });
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
        revision + 1
    );
    click(&mut view, "code-repository-insert");
    assert!(cx.read(|cx| input.read(cx).value().is_empty()));
    assert_eq!(profile.load().unwrap(), stored);
}

#[gpui::test]
fn without_desktop_frames_the_dialog_stays_below_the_title_bar(cx: &mut TestAppContext) {
    let (project, _, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let profile = Profile::at(project.path(), &project.path().join("codeRepository.xml")).unwrap();
    crate::window_frame::tests::decorate(&mut view, Default::default());
    view.update(|window, cx| open(Some(profile), window, cx).unwrap());
    view.run_until_parked();
    crate::window_frame::tests::assert_dialog_stays_below_the_bar(&mut view);

    // Fit in the requested 94%, but not after Kit's margins and client frame.
    let needed = view.update(|window, cx| {
        crate::style::dialog_title_width("Code Repository Editor", window, cx)
            + crate::style::unit(64.).to_pixels(window.rem_size())
    });
    let width = (needed + gpui::px(2.)) / 0.94;
    view.simulate_resize(gpui::size(width, gpui::px(640.)));
    view.run_until_parked();
    let frame = view.debug_bounds("dialog-0").unwrap();
    assert!(
        width * 0.94 > needed && frame.size.width < needed,
        "{frame:?} vs {needed:?}"
    );
    assert!(repository_close(&mut view).is_empty());
}

/// Choose a Blue menu row, as the native menu does with its action.
fn choose_blue(
    view: &mut VisualTestContext,
    input: &gpui::Entity<gpui::component::input::EditorState>,
    text: &'static str,
) {
    view.update(|window, cx| {
        let mut action = super::InsertSnippet::new(input, window, cx);
        action.insert = Some(text.into());
        window.dispatch_action(Box::new(action), cx);
    });
    view.run_until_parked();
}

fn value(
    view: &mut VisualTestContext,
    input: &gpui::Entity<gpui::component::input::EditorState>,
) -> String {
    view.update(|_, cx| input.read(cx).value().to_string())
}

#[gpui::test]
fn a_blue_menu_row_replaces_the_selection_in_one_undo_step(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let input = orchestra_source(&mut view, &shell);
    let original = value(&mut view, &input);
    choose_blue(&mut view, &input, "<INSTR_ID>");
    view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    assert_eq!(
        value(&mut view, &input),
        format!("{}<INSTR_ID>{}", &original[..8], &original[10..])
    );
    // The caret follows the inserted text.
    let end = 8 + "<INSTR_ID>".len();
    view.update(|_, cx| assert_eq!(input.read(cx).selected_range(), end..end));
    view.update(|window, cx| {
        window.dispatch_action(Box::new(gpui::base::input::Undo), cx);
    });
    view.run_until_parked();
    assert_eq!(value(&mut view, &input), original);
}

#[gpui::test]
fn a_blue_menu_row_reaches_the_global_score_editor(cx: &mut TestAppContext) {
    use super::super::{PanelKey, Playback};
    use gpui_kit::Focusable;
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    view.simulate_keystrokes(PanelKey::GlobalScore.shortcut().unwrap());
    view.run_until_parked();
    let input = view.update(|window, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project");
        };
        let input = project
            .read(cx)
            .project_code_editor(blue_data::project::ProjectCodeField::GlobalScore)
            .unwrap()
            .clone();
        input.update(cx, |input, cx| {
            input.set_value("old", window, cx);
            input.set_selected_range(0..3, cx);
            input.focus_handle(cx).focus(window, cx);
        });
        input
    });
    view.run_until_parked();
    choose_blue(&mut view, &input, "<TOTAL_DUR>");
    assert_eq!(value(&mut view, &input), "<TOTAL_DUR>");
    // A menu that stayed open while the text changed inserts nothing.
    view.update(|window, cx| {
        let mut action = super::InsertSnippet::new(&input, window, cx);
        action.insert = Some("<INSTR_ID>".into());
        input.update(cx, |input, cx| input.set_value("newer", window, cx));
        window.dispatch_action(Box::new(action), cx);
    });
    view.run_until_parked();
    assert_eq!(value(&mut view, &input), "newer");
}

#[gpui::test]
fn a_blue_menu_row_cannot_change_a_read_only_editor(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let input = orchestra_source(&mut view, &shell);
    let original = value(&mut view, &input);
    // No offering editor is read-only, so make this one read-only for the
    // one update that runs the row, before its next frame restores it.
    view.update(|window, cx| {
        input.update(cx, |input, cx| input.set_readonly(true, cx));
        let mut action = super::InsertSnippet::new(&input, window, cx);
        action.insert = Some("<INSTR_ID>".into());
        window.dispatch_action(Box::new(action), cx);
    });
    view.run_until_parked();
    assert_eq!(value(&mut view, &input), original);
}

/// Insert a Blue row at the start of the focused code editor, undo it in one
/// step, then insert it again for the caller to publish.
pub(in crate::workbench) fn blue_row_round_trip(
    view: &mut VisualTestContext,
) -> gpui::Entity<gpui::component::input::EditorState> {
    use gpui_kit::component::{WindowExt as _, input::AnyInputState};
    let input = view.update(|window, cx| {
        let Some(AnyInputState::Editor(input)) = window.focused_input(cx) else {
            panic!("no code editor has focus");
        };
        input.update(cx, |input, cx| input.set_selected_range(0..0, cx));
        input
    });
    let original = value(view, &input);
    let inserted = format!("<INSTR_ID>{original}");
    choose_blue(view, &input, "<INSTR_ID>");
    assert_eq!(value(view, &input), inserted);
    view.update(|window, cx| {
        window.dispatch_action(Box::new(gpui::base::input::Undo), cx);
    });
    view.run_until_parked();
    assert_eq!(value(view, &input), original);
    view.update(|_, cx| input.update(cx, |input, cx| input.set_selected_range(0..0, cx)));
    choose_blue(view, &input, "<INSTR_ID>");
    assert_eq!(value(view, &input), inserted);
    input
}

#[gpui::test]
fn a_blue_menu_row_reaches_the_instrument_global_editors(cx: &mut TestAppContext) {
    use super::super::Playback;
    use crate::project::InstrumentTab;
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    orchestra_source(&mut view, &shell);
    for (tab, selector) in [
        (InstrumentTab::GlobalOrc, "instrument-global-orc"),
        (InstrumentTab::GlobalSco, "instrument-global-sco"),
    ] {
        view.update(|window, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!("expected editable project");
            };
            let project = project.clone();
            project.update(cx, |project, cx| {
                project.set_instrument_tab(tab, window, cx)
            });
        });
        view.run_until_parked();
        let point = view.debug_bounds(selector).unwrap().center();
        view.simulate_click(point, Modifiers::default());
        view.run_until_parked();
        blue_row_round_trip(&mut view);
    }
}

#[test]
fn repository_rows_follow_the_editor_and_leave_dialogs_alone() {
    let rows = |editable, selected| {
        super::insert::repository_rows(editable, selected, false)
            .unwrap()
            .map(|(label, disabled, _)| (label, disabled))
    };
    let add = "Add to Code Repository";
    let insert = "Insert Code Repository Snippet…";
    assert_eq!(rows(true, true), [(add, false), (insert, false)]);
    assert_eq!(rows(true, false), [(add, true), (insert, false)]);
    assert_eq!(rows(false, true), [(add, true), (insert, true)]);
    assert!(super::insert::repository_rows(true, true, true).is_none());
}

#[gpui::test]
fn an_opcode_row_inserts_its_form_and_open_manual_shows_the_page(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let input = orchestra_source(&mut view, &shell);
    let original = value(&mut view, &input);
    choose_blue(&mut view, &input, "a oscili k, k, j, o");
    assert_eq!(
        value(&mut view, &input),
        format!("{}a oscili k, k, j, o{}", &original[..8], &original[10..])
    );
    view.update(|window, cx| {
        window.dispatch_action(Box::new(gpui::base::input::Undo), cx);
    });
    view.run_until_parked();
    assert_eq!(value(&mut view, &input), original);

    // The rows follow the caret and whether the editor accepts text.
    let page = "https://csound.com/manual/opcodes/oscili/";
    view.update(|window, cx| {
        input.update(cx, |input, cx| {
            input.set_value("aout oscili p4, 440\n  ", window, cx);
        });
    });
    let rows = |view: &mut VisualTestContext, caret: usize, readonly: bool| {
        view.update(|_, cx| {
            input.update(cx, |input, cx| {
                input.set_readonly(readonly, cx);
                input.set_selected_range(caret..caret, cx);
                super::insert::insertion_rows(input, "https://csound.com/manual")
            })
        })
    };
    for (caret, readonly, expected) in [
        (8, false, Some(page)),
        (22, false, None),
        (8, true, Some(page)),
    ] {
        assert_eq!(
            rows(&mut view, caret, readonly),
            [
                ("Blue Variables", readonly, None),
                ("Opcodes", readonly, None),
                ("Blue Opcodes", readonly, None),
                ("Open Manual", expected.is_none(), expected.map(Into::into)),
            ]
        );
    }

    // The Linux fallback popup takes focus even in a headless window.
    // Dismiss it before dispatching the next action to the editor.
    use gpui::Focusable;
    view.update(|_, cx| input.update(cx, |input, cx| input.set_readonly(false, cx)));
    let point = view.update(|_, cx| input.read(cx).range_to_bounds(&(0..1)).unwrap().center());
    view.simulate_mouse_down(point, gpui::MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(point, gpui::MouseButton::Right, Modifiers::default());
    view.run_until_parked();

    if !view.update(|window, cx| input.focus_handle(cx).is_focused(window)) {
        view.simulate_keystrokes("escape");
        view.run_until_parked();
    }
    view.update(|window, cx| assert!(input.focus_handle(cx).is_focused(window)));

    // Open Manual works where insertion does not, in a read-only editor.
    let before = value(&mut view, &input);
    view.update(|window, cx| {
        input.update(cx, |input, cx| input.set_readonly(true, cx));
        let mut action = super::InsertSnippet::new(&input, window, cx);
        action.manual = Some(page.into());
        window.dispatch_action(Box::new(action), cx);
    });
    view.run_until_parked();
    assert_eq!(view.opened_url().as_deref(), Some(page));
    assert_eq!(value(&mut view, &input), before);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH and Csound 7, no audio stream"]
fn installed_engine_opcodes_fill_the_menu(cx: &mut TestAppContext) {
    use super::opcodes::menu;
    use std::time::Instant;
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let input = orchestra_source(&mut view, &shell);
    let start = Instant::now();
    let listed =
        crate::engine::runtime::list_opcodes(Default::default(), &Default::default()).unwrap();
    println!("listing {} forms: {:?}", listed.len(), start.elapsed());
    let start = Instant::now();
    let nodes = menu::scanned(&listed);
    println!("grouping: {:?}", start.elapsed());
    view.update(|window, cx| {
        let target = super::InsertSnippet::new(&input, window, cx);
        for _ in 0..2 {
            let start = Instant::now();
            let native = menu::native(&nodes, &target);
            println!("native menu rows: {:?}", start.elapsed());
            assert!(!native.is_empty());
        }
    });
    let text = format!("{nodes:?}");
    assert!(text.contains("\"a oscili k, k, j, o\""));
    let mut pending: Vec<_> = nodes.iter().collect();
    let (mut items, mut longest) = (0, 0);
    while let Some(node) = pending.pop() {
        items += 1;
        match node {
            menu::Node::Group(_, nodes) => pending.extend(nodes),
            menu::Node::Insert(label, _) => longest = longest.max(label.len()),
        }
    }
    println!("{items} menu items, longest label {longest} bytes");
}
