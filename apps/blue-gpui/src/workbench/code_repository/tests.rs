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

#[gpui::test]
fn dismissal_confirms_pending_buffers_and_keeps_edits_until_discarded(cx: &mut TestAppContext) {
    let (project, _, mut view) = test_support::open_score(cx, test_support::SINE, true);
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
            editor.dismiss(window, cx);
            assert!(editor.discard_prompt.is_some());
        });
    });
    view.run_until_parked();
    click(&mut view, "code-repository-keep-editing");
    view.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        editor.update(cx, |editor, cx| {
            assert!(editor.discard_prompt.is_none());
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
    click(&mut view, "code-repository-discard");
    view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    assert_eq!(profile.load().unwrap(), stored);
}
