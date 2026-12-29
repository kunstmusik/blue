mod apply;
mod blue_x7;
mod bsb;
mod bsb_fields;
mod controls;
mod creation;
mod designer;
mod fields;
mod opcodes;
mod performance;
mod presets;
mod replace_cut;
mod rows;
mod script_instruments;
mod tabs;

use super::{Playback, ProjectEditor, Workbench};
use crate::test_support::{init, open};
use crate::{Input, zoom};
use gpui_kit::component::dock::DockPlacement;
use gpui_kit::{
    self as gpui, Entity, Focusable, Modifiers, TestAppContext, VisualTestContext, px, size,
};
use std::{fs, sync::atomic::Ordering};

use crate::test_support::UNTITLED as XML;
const VOICES: &str = r#"<instrumentAssignment arrangementId="2" isEnabled="true">
    <instrument type="blue.orchestra.GenericInstrument"><name>Soft Sine</name>
      <instrumentText>aTone poscil 0.02, 220
out aTone, aTone</instrumentText>
    </instrument>
  </instrumentAssignment>
  <instrumentAssignment arrangementId="3" isEnabled="false">
    <instrument type="blue.orchestra.PythonInstrument"><name>Script</name>
      <instrumentText># retained</instrumentText>
    </instrument>
  </instrumentAssignment></arrangement>"#;
const BODY: &str = "aTone poscil 0.02, 330\nout aTone, aTone\n; <&>";

fn setup(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("voices.blue");
    fs::write(&path, XML.replace("</arrangement>", VOICES)).unwrap();
    let (shell, mut view) = open(cx, Input::from(ProjectEditor::open(path, true)));
    view.simulate_resize(size(px(1300.), px(920.)));
    view.run_until_parked();
    let p = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        assert!(p.read(cx).csd().is_some(), "{:?}", p.read(cx).diagnostics());
        p.clone()
    });
    show(&mut view, &shell);
    (dir, shell, p, view)
}

fn show(view: &mut VisualTestContext, shell: &Entity<Workbench>) {
    view.update(|window, cx| {
        let tab = shell.read(cx).groups[0].1[1].clone();
        assert_eq!(tab.read(cx).title, "Orchestra");
        shell.update(cx, |s, cx| s.show_panel(tab.entity_id().into(), window, cx));
    });
    view.run_until_parked();
    assert!(view.debug_bounds("orchestra").is_some());
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let bounds = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    // Electron inputs edit their own row without selecting the instrument.
    let mut point = bounds.center();
    if selector
        .strip_prefix("instrument-")
        .is_some_and(|s| s.parse::<usize>().is_ok())
    {
        point.x = bounds.left() + px(4.);
    }
    view.simulate_click(point, Modifiers::default());
    view.run_until_parked();
}

fn edit(view: &mut VisualTestContext, project: &Entity<ProjectEditor>, text: &'static str) {
    view.update(|window, cx| {
        let editor = project
            .read(cx)
            .draft
            .as_ref()
            .unwrap()
            .body
            .clone()
            .unwrap();
        editor.update(cx, |e, cx| {
            e.set_value(text, window, cx);
            e.focus(window, cx);
        });
    });
    view.run_until_parked();
}

#[gpui::test]
fn second_instrument_and_score_share_one_undo_and_savepoint(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    let (instruments, scores) = cx.read(|cx| {
        let h = project.read(cx).history().unwrap();
        (
            h.document().instrument_targets(),
            h.document().score_targets(),
        )
    });
    assert_eq!(instruments[0].name, instruments[1].name);
    click(&mut view, "instrument-1");
    let token = view.update(|window, cx| {
        let p = project.read(cx);
        assert_eq!(p.selected_instrument(), Some(instruments[1].id.as_str()));
        let draft = p.draft.as_ref().unwrap();
        assert_eq!(
            draft.body.as_ref().unwrap().read(cx).line_height(),
            Some(px(16.))
        );
        assert!(
            draft
                .body
                .as_ref()
                .unwrap()
                .focus_handle(cx)
                .is_focused(window)
        );
        draft
            .score
            .clone()
            .update(cx, |s, cx| s.set_value("i2 0 2 330", window, cx));
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |s, _| s.watch_edits())
    });
    edit(&mut view, &project, BODY);
    assert!(!token.load(Ordering::Acquire));
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    assert!(token.load(Ordering::Acquire));
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(!p.pending(cx));
        let history = p.history().unwrap();
        assert!(history.dirty());
        assert_eq!(history.undo_label(), Some("Edit score and instrument"));
        let after = history.document().instrument_targets();
        assert_eq!(after[0], instruments[0]);
        assert_eq!(after[1].id, instruments[1].id);
        assert_eq!(after[1].text.as_deref(), Some(BODY));
        assert_eq!(after[2], instruments[2]);
        assert!(p.csd().unwrap().contains("poscil 0.02, 330"));
    });
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-s"
    } else {
        "ctrl-s"
    });
    view.run_until_parked();
    let file = dir.path().join("voices.blue");
    let saved = ProjectEditor::open(file.clone(), true);
    let doc = saved.history().unwrap().document();
    assert_eq!(doc.instrument_targets()[1].text.as_deref(), Some(BODY));
    assert_eq!(doc.score_targets()[0].text, "i2 0 2 330");
    assert!(fs::read_to_string(file).unwrap().contains("# retained"));
    view.dispatch_action(crate::UndoProject);
    cx.read(|cx| {
        let p = project.read(cx);
        let h = p.history().unwrap();
        assert_eq!(h.document().instrument_targets(), instruments);
        assert_eq!(h.document().score_targets(), scores);
        assert!(h.dirty());
        assert!(!p.pending(cx));
        assert_eq!(p.selected_instrument(), Some(instruments[1].id.as_str()));
    });
    view.dispatch_action(crate::RedoProject);
    cx.read(|cx| {
        let p = project.read(cx);
        let h = p.history().unwrap();
        assert!(!h.dirty());
        assert_eq!(
            h.document().project().unwrap().save_xml(),
            doc.project().unwrap().save_xml()
        );
        assert_eq!(p.csd(), saved.csd());
    });
}

#[gpui::test]
fn switch_answers_are_bound_to_the_current_body_and_protect_scripts(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx);
    let original = cx.read(|cx| p.read(cx).draft.as_ref().unwrap().body.clone().unwrap());
    edit(&mut view, &p, "; first");
    view.dispatch_action(zoom::ZoomIn);
    view.dispatch_action(crate::ResetLayout);
    view.run_until_parked();
    show(&mut view, &shell);
    click(&mut view, "instrument-1");
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| p.read(cx).draft.as_ref().unwrap().body.clone().unwrap()),
        original
    );
    click(&mut view, "instrument-1");
    edit(&mut view, &p, BODY);
    cx.simulate_prompt_answer("Discard");
    view.run_until_parked();
    cx.read(|cx| {
        let preview = p.read(cx);
        assert_eq!(
            preview.selected_instrument(),
            Some(preview.instruments()[0].id.as_str())
        );
        assert_eq!(original.read(cx).value().as_ref(), BODY);
        assert!(preview.pending(cx));
        assert!(!preview.history().unwrap().dirty());
    });
    click(&mut view, "instrument-1");
    cx.simulate_prompt_answer("Apply");
    view.run_until_parked();
    edit(&mut view, &p, "; discarded");
    click(&mut view, "instrument-2");
    cx.simulate_prompt_answer("Discard");
    view.run_until_parked();
    assert!(view.debug_bounds("instrument-body").is_none());
    assert!(view.debug_bounds("python-instrument-source").is_some());
    cx.read(|cx| {
        let preview = p.read(cx);
        assert_eq!(
            preview.selected_instrument(),
            Some(preview.instruments()[2].id.as_str())
        );
        assert_eq!(
            preview
                .draft
                .as_ref()
                .unwrap()
                .body
                .as_ref()
                .unwrap()
                .read(cx)
                .text(),
            "# retained"
        );
        assert_eq!(preview.instruments()[0].text.as_deref(), Some(BODY));
        assert!(
            preview.instruments()[1]
                .text
                .as_ref()
                .unwrap()
                .contains("220")
        );
        assert_eq!(
            preview.history().unwrap().undo_label(),
            Some("Edit GenericInstrument body")
        );
    });
}

#[gpui::test]
fn invalid_body_blocks_switch_without_touching_the_run_or_file(cx: &mut TestAppContext) {
    let (dir, shell, p, mut view) = setup(cx);
    let file = dir.path().join("voices.blue");
    let original = fs::read_to_string(&file).unwrap();
    let token = view.update(|_, cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |s, _| s.watch_edits())
    });
    let area = cx.read(|cx| shell.read(cx).area.clone());
    view.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.toggle_dock(DockPlacement::Right, window, cx)
        })
    });
    view.run_until_parked();
    assert!(!cx.read(|cx| area.read(cx).is_dock_open(DockPlacement::Right)));
    edit(&mut view, &p, "bad\0text");
    click(&mut view, "instrument-1");
    cx.simulate_prompt_answer("Apply");
    view.run_until_parked();
    assert!(!token.load(Ordering::Acquire));
    assert!(cx.pending_prompt().unwrap().1.contains("XML"));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    cx.read(|cx| {
        let p = p.read(cx);
        assert!(p.pending(cx));
        assert_eq!(
            p.selected_instrument(),
            Some(p.instruments()[0].id.as_str())
        );
        assert!(p.history().unwrap().undo_label().is_none());
    });
    assert_eq!(fs::read_to_string(file).unwrap(), original);
}

#[gpui::test]
fn late_picker_and_close_cannot_lose_a_new_instrument_edit(cx: &mut TestAppContext) {
    let (dir, _shell, p, mut view) = setup(cx);
    edit(&mut view, &p, BODY);
    view.dispatch_action(crate::SaveAsProject);
    view.run_until_parked();
    edit(&mut view, &p, "; second");
    let file = dir.path().join("late.blue");
    cx.simulate_new_path_selection(|_| Some(file.clone()));
    view.run_until_parked();
    assert!(!file.exists());
    assert!(cx.pending_prompt().unwrap().1.contains("changed"));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    edit(&mut view, &p, "; third");
    cx.simulate_prompt_answer("Don't Save");
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(cx.windows().len(), 1);
        let p = p.read(cx);
        assert!(p.pending(cx));
        assert_eq!(
            p.draft
                .as_ref()
                .unwrap()
                .body
                .as_ref()
                .unwrap()
                .read(cx)
                .value()
                .as_ref(),
            "; third"
        );
    });
}

#[gpui::test]
fn applying_and_saving_keep_the_instrument_selection(cx: &mut TestAppContext) {
    let (_dir, _shell, p, mut view) = setup(cx);
    let editor = cx.read(|cx| p.read(cx).draft.as_ref().unwrap().body.clone().unwrap());
    for (save, text) in [(false, BODY), (true, "; different text\nouts 0, 0")] {
        edit(&mut view, &p, text);
        view.update(|_, cx| {
            editor.update(cx, |editor, cx| {
                editor.set_selections(vec![(5..10, false)], cx)
            });
        });
        if save {
            view.dispatch_action(crate::SaveProject);
        } else {
            view.dispatch_action(crate::ApplyProject);
        }
        view.run_until_parked();
        cx.read(|cx| {
            let p = p.read(cx);
            assert!(!p.pending(cx));
            assert_eq!(p.history().unwrap().dirty(), !save);
            let body = p.draft.as_ref().unwrap().body.as_ref().unwrap();
            assert_eq!(body, &editor);
            assert_eq!(body.read(cx).selections(), vec![(5..10, false)]);
        });
    }
}

#[gpui::test]
fn project_without_assignments_shows_orchestra_guidance(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("none.blue");
    let mut xml = XML.to_owned();
    xml.replace_range(
        xml.find("<arrangement>").unwrap()
            ..xml.find("</arrangement>").unwrap() + "</arrangement>".len(),
        "<arrangement/>",
    );
    fs::write(&file, xml).unwrap();
    let (shell, mut view) = open(cx, Input::from(ProjectEditor::open(file, true)));
    show(&mut view, &shell);
    assert!(view.debug_bounds("instrument-info").is_some());
    assert!(view.debug_bounds("instrument-body").is_none());
    assert!(view.debug_bounds("instrument-0").is_none());
}
