use crate::test_support::{init, open};
use crate::{ImportMidiFile, SaveProject, project::ProjectEditor, workbench::Workbench};
use gpui_kit::{self as gpui, TestAppContext, VisualTestContext, component::Root};
use std::fs;

#[gpui::test]
fn import_midi_cancels_or_opens_an_independent_unsaved_project(cx: &mut TestAppContext) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| crate::recents::install_at(dir.path().join("recents"), cx));
    let project = cx.read(ProjectEditor::new_project);
    let (original, mut view) = open(cx, project.into());
    let source = dir.path().join("piece.mid");
    let bytes =
        b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0\x0c\0\x90\x3c\x64\x60\x80\x3c\0\0\xff\x2f\0";
    fs::write(&source, bytes).unwrap();

    view.dispatch_action(ImportMidiFile);
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);

    for label in ["Cancel", "Import"] {
        view.dispatch_action(ImportMidiFile);
        cx.simulate_path_prompt_response(|options| {
            assert!(options.files && !options.directories && !options.multiple);
            Some(vec![source.clone()])
        });
        view.run_until_parked();
        cx.simulate_prompt_answer(label);
        view.run_until_parked();
        assert_eq!(
            cx.read(|cx| cx.windows().len()),
            if label == "Import" { 2 } else { 1 }
        );
    }

    let imported = cx.read(|cx| {
        cx.windows()
            .into_iter()
            .find(|handle| {
                handle
                    .downcast::<Root>()
                    .and_then(|root| root.read(cx).ok())
                    .and_then(|root| crate::window_content(root, cx).downcast::<Workbench>().ok())
                    .is_some_and(|found| found != original)
            })
            .unwrap()
    });
    let mut imported = VisualTestContext::from_window(imported, cx);
    assert!(imported.document_path().is_none());
    imported.update(|window, _| window.activate_window());
    imported.run_until_parked();
    imported.dispatch_action(SaveProject);
    let output = dir.path().join("imported.blue");
    cx.simulate_new_path_selection(|_| Some(output.clone()));
    imported.run_until_parked();

    let reopened = ProjectEditor::open(output.clone(), true);
    let doc = reopened.history().unwrap().document();
    assert_eq!(doc.keyed_score_timeline()[0].layers[0].name, "Track 0 Ch 1");
    assert!(
        fs::read_to_string(output)
            .unwrap()
            .contains("i1 0.0 1.0 60 100")
    );
    assert_eq!(fs::read(source).unwrap(), bytes);
    assert!(view.document_path().is_none());
}
