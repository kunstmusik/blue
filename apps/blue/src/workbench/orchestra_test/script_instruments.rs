use super::{click, rows::menu, setup};
use crate::project::{InstrumentTab, ProjectEditor};
use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext};

fn draft(
    view: &mut VisualTestContext,
    project: &Entity<ProjectEditor>,
    tab: InstrumentTab,
    text: &str,
) {
    view.update(|window, cx| {
        let input = project.read(cx).instrument_editor(tab).unwrap().clone();
        input.update(cx, |input, cx| input.set_value(text, window, cx));
    });
    view.run_until_parked();
}

#[gpui::test]
fn script_sources_and_embedded_udos_author_save_and_replay_without_runtime(
    cx: &mut TestAppContext,
) {
    let (dir, _, project, mut view) = setup(cx);
    for (selector, row, kind, source, panel, undo, test) in [
        (
            "orchestra-add-python",
            "instrument-3",
            "blue.orchestra.PythonInstrument",
            "def f():\n    return 'aout = 0'\ninstrument = f()\n",
            "python-instrument-source",
            "Edit Python instrument source",
            true,
        ),
        (
            "orchestra-add-javascript",
            "instrument-4",
            "blue.orchestra.JavaScriptInstrument",
            "function f() {\n\treturn 'aout = 0';\n}\ninstrument = f();\n",
            "javascript-instrument-source",
            "Edit JavaScript instrument source",
            false,
        ),
    ] {
        click(&mut view, "orchestra-add");
        click(&mut view, selector);
        click(&mut view, row);
        click(&mut view, "orchestra-tab-body");
        assert!(view.debug_bounds(panel).is_some());
        assert_eq!(view.debug_bounds("python-test").is_some(), test);
        let initial = cx.read(|cx| {
            let p = project.read(cx);
            assert!(!p.java_enabled());
            let language = |tab| p.instrument_editor(tab).unwrap().read(cx).language_name();
            assert_eq!(
                language(InstrumentTab::Body).as_ref(),
                if test { "python" } else { "javascript" }
            );
            assert_eq!(language(InstrumentTab::GlobalOrc).as_ref(), "csound");
            assert_ne!(
                language(InstrumentTab::Comments),
                language(InstrumentTab::Body)
            );
            p.instruments().last().unwrap().clone()
        });
        assert_eq!(initial.kind, kind);
        draft(&mut view, &project, InstrumentTab::Body, source);
        view.dispatch_action(crate::ApplyProject);
        view.run_until_parked();
        cx.read(|cx| {
            let p = project.read(cx);
            assert_eq!(p.history().unwrap().undo_label(), Some(undo));
            assert_eq!(
                p.instruments().last().unwrap().text.as_deref(),
                Some(source)
            );
        });
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        cx.read(|cx| assert_eq!(project.read(cx).instruments().last(), Some(&initial)));
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
        click(&mut view, "orchestra-tab-global-orc");
        draft(
            &mut view,
            &project,
            InstrumentTab::GlobalOrc,
            "giTest init 1",
        );
        click(&mut view, "orchestra-tab-global-sco");
        draft(
            &mut view,
            &project,
            InstrumentTab::GlobalSco,
            "f 7 0 16 10 1",
        );
        click(&mut view, "orchestra-tab-comments");
        draft(
            &mut view,
            &project,
            InstrumentTab::Comments,
            "Markup & <tabs>\n\tcontent",
        );
        view.dispatch_action(crate::ApplyProject);
        view.run_until_parked();
        click(&mut view, "orchestra-tab-editor");
        click(&mut view, "orchestra-tab-udo");
        click(&mut view, "opcode-add");
        view.dispatch_action(crate::SaveProject);
        view.run_until_parked();
        let reloaded = ProjectEditor::open(dir.path().join("voices.blue"), true);
        let saved = reloaded.instruments().last().unwrap();
        assert_eq!(saved.kind, kind);
        assert_eq!(saved.text.as_deref(), Some(source));
        assert_eq!(saved.comment.as_deref(), Some("Markup & <tabs>\n\tcontent"));
        assert_eq!(saved.global_orc.as_deref(), Some("giTest init 1"));
        assert_eq!(saved.global_sco.as_deref(), Some("f 7 0 16 10 1"));
        assert_eq!(
            reloaded
                .history()
                .unwrap()
                .document()
                .instrument_opcode_state(&saved.id)
                .unwrap()
                .opcodes
                .len(),
            1
        );
    }
}

#[gpui::test]
fn copy_script_assignment_creates_an_independent_owner(cx: &mut TestAppContext) {
    let (_dir, _, project, mut view) = setup(cx);
    menu(&mut view, "instrument-2");
    click(&mut view, "orchestra-copy");
    menu(&mut view, "instrument-2");
    click(&mut view, "orchestra-paste");
    let (original, duplicate) = cx.read(|cx| {
        let p = project.read(cx);
        let original = p.instruments()[2].clone();
        let duplicate = p.instruments()[3].clone();
        assert_eq!(original.kind, duplicate.kind);
        assert_eq!(original.text, duplicate.text);
        (original, duplicate)
    });
    assert_ne!(original.id, duplicate.id);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(project.read(cx).instruments().len(), 3));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(project.read(cx).instruments()[3], duplicate));
}
