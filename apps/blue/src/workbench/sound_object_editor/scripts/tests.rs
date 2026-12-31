use super::{Request, ScoreScriptLanguage, SoundObjectContent};
use crate::{
    project::{ProjectEditor, SoundObjectBinding},
    test_support::{SINE, open_score},
    workbench::Playback,
};
use gpui_kit::{
    self as gpui, App, Entity, EntityInputHandler, Modifiers, TestAppContext, VisualTestContext,
    component::WindowExt,
};
use std::sync::atomic::Ordering;

fn fixture() -> String {
    let mut xml = SINE.to_owned();
    let start = xml
        .find("<soundObject type=\"blue.soundObject.GenericScore\">")
        .unwrap();
    let stop = start + xml[start..].find("</soundObject>").unwrap() + "</soundObject>".len();
    let mut placements = String::new();
    for (index, kind, field) in [
        (0, "blue.soundObject.PythonObject", "pythonCode"),
        (1, "blue.soundObject.JavaScriptObject", "javaScriptCode"),
        (2, "blue.clojure.soundObject.ClojureObject", "clojureCode"),
    ] {
        placements.push_str(&format!(
            r#"<soundObject type="{kind}" onLoadProcessable="false">
                <name>Same name</name>
                <startTime type="BEATS"><csoundBeats>{index}</csoundBeats></startTime>
                <subjectiveDuration type="BEATS"><csoundBeats>1</csoundBeats></subjectiveDuration>
                <{field}>; initial {index}</{field}>
              </soundObject>"#
        ));
    }
    xml.replace_range(start..stop, &placements);
    xml
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let target = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    view.simulate_click(target.center(), Modifiers::default());
    view.run_until_parked();
}

fn selected(project: &Entity<ProjectEditor>, cx: &App) -> SoundObjectBinding {
    project
        .read(cx)
        .inspected_sound_object()
        .unwrap()
        .as_ref()
        .clone()
}

fn replace_script(view: &mut VisualTestContext, source: &str) {
    click(view, "sound-object-script");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input(source);
    view.run_until_parked();
}

#[gpui::test]
fn script_draft_and_on_load_flag_apply_together_without_retargeting(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = open_score(cx, &fixture(), true);
    let (project, editor) = cx.read(|cx| {
        let shell = shell.read(cx);
        let Playback::Project(project) = &shell.playback else {
            panic!("expected editable project");
        };
        (
            project.clone(),
            shell.score_panel().unwrap().sound_object.clone(),
        )
    });
    view.update(|window, _| window.activate_window());
    click(&mut view, "timeline-block-0-0-0");
    let python = cx.read(|cx| selected(&project, cx));
    assert!(matches!(
        python.content,
        SoundObjectContent::Script {
            language: ScoreScriptLanguage::Python,
            ..
        }
    ));
    let text = "score = \"i1 0 1\"\n";
    replace_script(&mut view, text);
    click(&mut view, "score-script-process-on-load");
    assert_eq!(cx.read(|cx| selected(&project, cx)), python);
    assert!(cx.read(|cx| editor.read(cx).has_draft(cx)));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let committed = cx.read(|cx| selected(&project, cx));
    let expected = SoundObjectContent::Script {
        language: ScoreScriptLanguage::Python,
        text: text.into(),
        on_load_processable: true,
    };
    assert_eq!(committed.target, python.target);
    assert_eq!(committed.revision, python.revision + 1);
    assert_eq!(committed.content, expected);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let key = doc.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    assert_eq!(doc.sound_object_content(&key).unwrap(), expected);

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| selected(&project, cx)).content, python.content);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| selected(&project, cx)).content, expected);

    replace_script(&mut view, "score = \"i1 0 2\"");
    let cancelled = view.update(|window, cx| editor.read(cx).scope(window, cx).unwrap());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!cx.read(|cx| editor.read(cx).has_draft(cx)));

    replace_script(&mut view, "score = \"i1 0 3\"");
    view.update(|_, cx| editor.update(cx, |_, cx| cx.emit(Request::Apply(cancelled))));
    view.run_until_parked();
    assert!(cx.read(|cx| editor.read(cx).has_draft(cx)));
    assert_eq!(cx.read(|cx| selected(&project, cx)).content, expected);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!cx.read(|cx| editor.read(cx).has_draft(cx)));

    let stale = view.update(|window, cx| editor.read(cx).scope(window, cx).unwrap());
    click(&mut view, "timeline-block-0-0-1");
    let javascript = cx.read(|cx| selected(&project, cx));
    assert!(matches!(
        javascript.content,
        SoundObjectContent::Script {
            language: ScoreScriptLanguage::JavaScript,
            ..
        }
    ));
    replace_script(&mut view, "score = \"i1 0 2\";");
    view.update(|_, cx| editor.update(cx, |_, cx| cx.emit(Request::Apply(stale))));
    view.run_until_parked();
    assert_eq!(cx.read(|cx| selected(&project, cx)), javascript);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!cx.read(|cx| editor.read(cx).has_draft(cx)));

    click(&mut view, "timeline-block-0-0-2");
    assert!(matches!(
        cx.read(|cx| selected(&project, cx)).content,
        SoundObjectContent::Script {
            language: ScoreScriptLanguage::Clojure,
            ..
        }
    ));
}

#[gpui::test]
fn script_test_leaves_marked_text_uncommitted(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, &fixture(), true);
    view.update(|window, _| window.activate_window());
    click(&mut view, "timeline-block-0-0-2");
    click(&mut view, "sound-object-script");
    let editor = cx.read(|cx| shell.read(cx).score_panel().unwrap().sound_object.clone());
    let input = cx.read(|cx| editor.read(cx).draft.as_ref().unwrap().code.clone());
    view.update(|window, cx| {
        input.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "五", None, window, cx);
        });
    });
    view.run_until_parked();
    click(&mut view, "score-script-test");
    view.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        assert!(gpui_kit::Focusable::focus_handle(&input, cx).is_focused(window));
        assert!(input.read(cx).is_composing());
        assert!(
            editor
                .read(cx)
                .prepare(cx)
                .unwrap_err()
                .contains("Finish composing")
        );
        assert!(!editor.read(cx).score_test.object_running());
    });
    assert!(view.debug_bounds("score-composition-warning").is_some());
}

#[gpui::test]
fn script_test_keeps_authored_and_pending_content_and_never_starts_playback(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, mut view) = open_score(cx, &fixture(), true);
    view.update(|window, _| window.activate_window());
    click(&mut view, "timeline-block-0-0-2");
    let (project, run) = view.update(|_, cx| {
        let shell = shell.read(cx);
        let Playback::Project(project) = &shell.playback else {
            panic!("expected editable project");
        };
        (
            project.clone(),
            shell
                .player
                .clone()
                .update(cx, |player, _| player.watch_edits()),
        )
    });
    let before = cx.read(|cx| selected(&project, cx));
    replace_script(&mut view, "(def score \"i1 0 1\")");
    click(&mut view, "score-script-process-on-load");
    click(&mut view, "score-script-test");
    view.update(|window, cx| assert!(window.has_active_dialog(cx)));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    assert_eq!(cx.read(|cx| selected(&project, cx)), before);
    assert!(cx.read(|cx| shell.read(cx).score_editor_draft(cx)));
    assert!(!run.load(Ordering::Acquire));
}

#[gpui::test]
fn script_highlighting_survives_detaching_without_grants_or_project_edits(cx: &mut TestAppContext) {
    let xml = SINE
        .replace(
            "blue.soundObject.GenericScore",
            "blue.soundObject.JavaScriptObject",
        )
        .replace(
            "<score>i1 0 2 440 0.2</score>",
            "<javaScriptCode>const π = 3</javaScriptCode>",
        );
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    let (panel, editor) = cx.read(|cx| {
        let panel = shell.read(cx).score_panel().unwrap();
        (panel.id, panel.sound_object.clone())
    });
    let snapshot = |cx: &gpui::App| {
        let project = editor.read(cx).project.read(cx);
        assert!(!project.history().unwrap().dirty());
        let doc = project.document().unwrap();
        (doc.revision(), doc.project().unwrap().save_xml())
    };
    let initial = cx.read(snapshot);
    let bounds = view.debug_bounds("timeline-block-0-0-0").unwrap();
    view.simulate_click(bounds.center(), Modifiers::none());
    view.run_until_parked();
    let check = |cx: &gpui::App| {
        let input = editor.read(cx).draft.as_ref().unwrap().code.read(cx);
        assert_eq!(input.language_name().as_ref(), "javascript");
        assert_eq!(input.text(), "const π = 3");
        assert_eq!(snapshot(cx), initial);
    };
    cx.read(check);
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| owner.float_panels(panel, false, window, cx))
    });
    view.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).frames.host(panel).is_some()));
    assert!(!view.has_pending_prompt());
    cx.read(check);
}
