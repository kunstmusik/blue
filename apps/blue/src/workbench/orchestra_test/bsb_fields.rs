use super::{Playback, ProjectEditor, Workbench, click, show};
use crate::{test_support::open_score, workbench::registry::PanelKey};
use blue_data::project::{BsbKind, BsbWidget};
use gpui_kit::{
    self as gpui, ClipboardItem, Entity, Modifiers, TestAppContext, VisualTestContext,
    component::input::Paste, point, px, size,
};
use std::fs;

const STUDY: &str = include_str!("../../../../../rust/fixtures/bsb-controls.blue");
const FIELD: &str = "bsb-inline-field";
const LABEL: &str = "Change BlueSynthBuilder control";

type Study = (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
);

fn setup(cx: &mut TestAppContext) -> Study {
    setup_xml(cx, STUDY)
}
fn setup_xml(cx: &mut TestAppContext, source: &str) -> Study {
    let (dir, shell, mut view) = open_score(cx, source, true);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    show(&mut view, &shell);
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected a project")
        };
        project.clone()
    });
    (dir, shell, project, view)
}

fn widget(project: &ProjectEditor, name: &str) -> BsbWidget {
    project
        .history()
        .unwrap()
        .document()
        .bsb_interface(&project.instruments()[0].id)
        .unwrap()
        .widgets
        .into_iter()
        .find(|widget| widget.name == name)
        .unwrap()
}

fn text(project: &ProjectEditor) -> String {
    let BsbKind::TextField { value, .. } = widget(project, "desc").kind else {
        panic!("expected the study's text field")
    };
    value
}

fn file(project: &ProjectEditor) -> String {
    let BsbKind::FileSelector { path, .. } = widget(project, "sample").kind else {
        panic!("expected the study's file selector")
    };
    path
}

fn click_surface(view: &mut VisualTestContext, x: f32, y: f32) {
    let area = view.debug_bounds("bsb-performance").unwrap();
    view.simulate_click(area.origin + point(px(x), px(y)), Modifiers::default());
    view.run_until_parked();
}

fn open_text(view: &mut VisualTestContext) {
    click_surface(view, 50., 215.);
    assert!(view.debug_bounds(FIELD).is_some());
}

fn browse(view: &mut VisualTestContext) {
    // The 102 px path field starts at x=123, followed by a 30 px browse button.
    click_surface(view, 240., 215.);
    assert!(view.debug_bounds(FIELD).is_none());
}

#[gpui::test]
fn text_field_escape_and_multiline_paste_round_trip_through_history(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    let before = cx.read(|cx| widget(project.read(cx), "desc"));
    let initial = cx.read(|cx| text(project.read(cx)));
    assert_eq!(initial, "Example");

    open_text(&mut view);
    view.simulate_input("Cancelled");
    assert!(cx.read(|cx| shell.read(cx).arrangement_dirty(cx)));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds(FIELD).is_none());
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(widget(p, "desc"), before);
        assert!(!shell.read(cx).arrangement_editing(cx));
        assert!(p.history().unwrap().undo_label().is_none());
    });

    open_text(&mut view);
    let pasted = "gain\t440\n; trailing space ";
    view.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(pasted.into())));
    view.dispatch_action(Paste);
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(text(project.read(cx)), initial);
        assert!(shell.read(cx).arrangement_dirty(cx));
    });

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(view.debug_bounds(FIELD).is_none());
    let after = cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(text(p), pasted);
        assert_eq!(p.history().unwrap().undo_label(), Some(LABEL));
        assert!(!p.history().unwrap().dirty());
        let after = widget(p, "desc");
        assert_eq!(after.id, before.id);
        after
    });
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(text(&reopened), pasted);
    assert_eq!(widget(&reopened, "desc").kind, after.kind);

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(widget(p, "desc"), before);
        assert!(p.history().unwrap().dirty());
        assert!(p.history().unwrap().undo_label().is_none());
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(widget(p, "desc"), after);
        assert!(!p.history().unwrap().dirty());
    });
}

#[gpui::test]
fn bank_value_entry_keeps_invalid_text_and_accepts_a_correction(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    let position = view.debug_bounds("bsb-performance").unwrap().origin + point(px(399.), px(174.));
    view.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position,
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    });
    view.simulate_event(gpui::MouseUpEvent {
        button: gpui::MouseButton::Left,
        position,
        modifiers: Modifiers::default(),
        click_count: 2,
    });
    view.run_until_parked();
    assert!(view.debug_bounds(FIELD).is_some());
    view.simulate_input("0.48oops");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("finite number"));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert!(view.debug_bounds(FIELD).is_some());
    cx.read(|cx| assert!(project.read(cx).history().unwrap().undo_label().is_none()));
    view.simulate_keystrokes("backspace backspace backspace backspace enter");
    view.run_until_parked();
    assert!(view.debug_bounds(FIELD).is_none());
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(p.csd().unwrap().contains("; other controls 0.5 0.75 "));
        assert_eq!(p.history().unwrap().undo_label(), Some(LABEL));
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn submitting_a_field_with_pending_score_text_leaves_both_edits_recoverable(
    cx: &mut TestAppContext,
) {
    let (dir, shell, project, mut view) = setup(cx);
    let path = dir.path().join("score.blue");
    let original = fs::read(&path).unwrap();
    open_text(&mut view);
    view.simulate_input("Control draft");
    let score = view.update(|window, cx| {
        let score = project.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |editor, cx| editor.set_value("i1 0 1", window, cx));
        score
    });
    view.run_until_parked();
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    let (_, message) = cx.pending_prompt().unwrap();
    assert!(
        message.contains("Press Escape in the instrument field"),
        "{message}"
    );
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();

    cx.read(|cx| {
        let p = project.read(cx);
        assert!(p.pending(cx));
        assert_eq!(score.read(cx).value().as_ref(), "i1 0 1");
        assert!(shell.read(cx).arrangement_dirty(cx));
        assert!(!p.history().unwrap().dirty());
        assert_eq!(text(p), "Example");
    });
    assert_eq!(fs::read(&path).unwrap(), original);

    view.dispatch_action(crate::DiscardProject);
    view.run_until_parked();
    cx.read(|cx| {
        assert!(!project.read(cx).pending(cx));
        assert!(shell.read(cx).arrangement_dirty(cx));
    });
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(path, true);
    assert_eq!(text(&reopened), "Control draft");
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.history().unwrap().undo_label(), Some(LABEL));
        assert!(!p.history().unwrap().dirty());
    });
}

#[gpui::test]
fn text_field_captures_its_revision_after_the_pending_instrument_rename(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let target = cx.read(|cx| project.read(cx).instruments()[0].id.clone());
    click(&mut view, "instrument-name-0");
    view.simulate_input("Renamed Signal");
    assert!(cx.read(|cx| shell.read(cx).arrangement_dirty(cx)));

    open_text(&mut view);
    view.simulate_input("Independent control edit");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(!cx.has_pending_prompt());
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments()[0].name, "Renamed Signal");
        assert_eq!(p.selected_instrument(), Some(target.as_str()));
        assert_eq!(text(p), "Independent control edit");
        assert_eq!(p.history().unwrap().undo_label(), Some(LABEL));
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(text(p), "Example");
        assert_eq!(p.instruments()[0].name, "Renamed Signal");
        assert_eq!(p.history().unwrap().undo_label(), Some("Rename Instrument"));
    });
}

#[gpui::test]
fn deactivating_and_hiding_orchestra_keeps_the_draft_for_save(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    open_text(&mut view);
    view.simulate_input("Preserved");
    view.deactivate_window();
    view.run_until_parked();
    cx.read(|cx| assert!(shell.read(cx).arrangement_dirty(cx)));
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    assert!(view.debug_bounds("bsb-performance").is_none());
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(text(&reopened), "Preserved");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(text(project.read(cx)), "Example");
        assert!(project.read(cx).history().unwrap().undo_label().is_none());
    });
}

#[gpui::test]
fn a_rejected_replacement_leaves_the_input_available_for_correction(cx: &mut TestAppContext) {
    let source=STUDY.replace(r#"arrangementId="1""#,r#"arrangementId="Lead""#)
        .replace("<value>Example</value>", "<value/>")
        .replace("</instrument>", "<alwaysOnInstrumentText>&lt;desc&gt;</alwaysOnInstrumentText></instrument>")
        .replace("</arrangement>",r#"<instrumentAssignment arrangementId="Lead_alwaysOn" isEnabled="true"><instrument type="blue.orchestra.GenericInstrument"><instrumentText>kOne init 2</instrumentText></instrument></instrumentAssignment></arrangement>"#);
    let (_dir, shell, project, mut view) = setup_xml(cx, &source);
    open_text(&mut view);
    view.simulate_input("kOne init 1");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert!(view.debug_bounds(FIELD).is_some());
    cx.read(|cx| {
        assert!(shell.read(cx).arrangement_dirty(cx));
        assert!(project.read(cx).history().unwrap().undo_label().is_none());
        assert_eq!(text(project.read(cx)), "");
    });
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds(FIELD).is_none());
}

#[gpui::test]
fn score_properties_and_floating_instrument_cannot_overwrite_each_other(cx: &mut TestAppContext) {
    let (header, _) = STUDY.split_once("<score>").unwrap();
    let (_, score) = crate::test_support::TARGETS.split_once("<score>").unwrap();
    let (dir, shell, project, mut main) = setup_xml(cx, &format!("{header}<score>{score}"));
    let panel = main.update(|window, cx| {
        shell.update(cx, |w, cx| {
            let id = w
                .pane_for(PanelKey::Orchestra, cx)
                .unwrap()
                .entity_id()
                .into();
            w.float_panels(id, false, window, cx);
            id
        })
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut frame = VisualTestContext::from_window(host, cx);
    frame.simulate_resize(size(px(1300.), px(920.)));
    frame.run_until_parked();
    main.dispatch_action(crate::ShowScore);
    main.run_until_parked();
    click(&mut main, "timeline-block-0-0-1");
    main.dispatch_action(crate::ShowProperties);
    main.run_until_parked();
    assert!(main.debug_bounds("score-properties-name").is_some());
    frame.update(|w, _| w.activate_window());
    frame.run_until_parked();
    open_text(&mut frame);
    frame.simulate_input("Held across two windows");
    main.update(|w, _| w.activate_window());
    main.run_until_parked();
    click(&mut main, "score-properties-name");
    main.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    main.simulate_input("Competing property");
    main.run_until_parked();
    for score_first in [true, false] {
        if score_first {
            main.simulate_keystrokes("enter");
        } else {
            main.dispatch_action(crate::SaveProject);
        }
        main.run_until_parked();
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("OK");
        main.run_until_parked();
        cx.read(|cx| {
            assert!(shell.read(cx).arrangement_dirty(cx));
            assert!(shell.read(cx).property_draft(cx));
            assert!(project.read(cx).history().unwrap().undo_label().is_none());
        });
    }
    main.simulate_keystrokes("escape");
    main.run_until_parked();
    main.dispatch_action(crate::SaveProject);
    main.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(text(&reopened), "Held across two windows");
    assert!(
        !fs::read_to_string(dir.path().join("score.blue"))
            .unwrap()
            .contains("Competing property")
    );
}

#[gpui::test]
fn floating_orchestra_commits_a_field_on_save_in_its_own_frame(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    let panel = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let panel = shell
                .pane_for(PanelKey::Orchestra, cx)
                .unwrap()
                .entity_id()
                .into();
            shell.float_panels(panel, false, window, cx);
            panel
        })
    });
    view.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut frame = VisualTestContext::from_window(host, cx);
    frame.simulate_resize(size(px(1300.), px(920.)));
    frame.run_until_parked();
    open_text(&mut frame);
    frame.simulate_input("Saved in the frame");
    frame.dispatch_action(crate::SaveProject);
    frame.run_until_parked();
    assert!(frame.debug_bounds(FIELD).is_none());
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(text(&reopened), "Saved in the frame");
    frame.dispatch_action(crate::UndoProject);
    frame.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(text(p), "Example");
        assert!(p.history().unwrap().dirty());
        assert!(p.history().unwrap().undo_label().is_none());
    });
}

#[gpui::test]
fn file_picker_discards_a_hidden_session_and_accepts_a_fresh_relative_file(
    cx: &mut TestAppContext,
) {
    let (dir, _shell, project, mut view) = setup(cx);
    let before = cx.read(|cx| widget(project.read(cx), "sample"));
    let media = dir.path().join("media");
    fs::create_dir(&media).unwrap();
    let stale = media.join("stale.wav");
    let chosen = media.join("selected tone.wav");
    fs::write(&stale, []).unwrap();
    fs::write(&chosen, []).unwrap();

    browse(&mut view);
    assert!(cx.did_prompt_for_paths());
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    assert!(view.debug_bounds("bsb-performance").is_none());
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    assert!(view.debug_bounds("bsb-performance").is_some());
    cx.simulate_path_prompt_response(|_| Some(vec![stale]));
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(widget(p, "sample"), before);
        assert!(p.history().unwrap().undo_label().is_none());
    });

    browse(&mut view);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && !options.multiple);
        Some(vec![chosen])
    });
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(file(p), "media/selected tone.wav");
        assert_eq!(widget(p, "sample").id, before.id);
        assert_eq!(p.history().unwrap().undo_label(), Some(LABEL));
        assert!(p.history().unwrap().dirty());
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(widget(p, "sample"), before);
        assert!(!p.history().unwrap().dirty());
    });
}
