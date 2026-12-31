use super::{Content, Editor, Node, ROOT_ID};
use crate::{test_support, workbench::code_repository::open_with};
use blue_host::code_repository::{Profile, Snapshot};
use gpui_kit as gpui;
use gpui_kit::{
    AppContext as _, EmptyView, Entity, EntityInputHandler, Focusable, Modifiers, TestAppContext,
    VisualTestContext,
    component::{Root, WindowExt},
    px, size,
};

const CODE: &str = "\tπ🎵 = p4\n\n";

fn dialog_window(cx: &mut TestAppContext) -> VisualTestContext {
    test_support::init(cx);
    let window = cx.open_window(size(px(1300.), px(920.)), |window, cx| {
        Root::new(cx.new(|_| EmptyView), window, cx)
    });
    let view = VisualTestContext::from_window(window.into(), cx);
    view.run_until_parked();
    view
}

fn dialog_profile(cx: &mut TestAppContext) -> (tempfile::TempDir, Profile, VisualTestContext) {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::at(dir.path(), &dir.path().join("codeRepository.xml")).unwrap();
    (dir, profile, dialog_window(cx))
}

fn fixture(profile: &Profile) -> Snapshot {
    let empty = profile.load().unwrap();
    let mut tree = empty.root.clone();
    tree.children_mut().unwrap().push(Node {
        id: "effects".into(),
        name: "Effects".into(),
        content: Content::Group(vec![
            Node {
                id: "echo".into(),
                name: "Echo".into(),
                content: Content::Group(vec![]),
            },
            Node {
                id: "linen".into(),
                name: "Linen".into(),
                content: Content::Snippet("a1 linen a0, .1, .4, .1".into()),
            },
        ]),
    });
    profile.save(&empty, &tree).unwrap()
}

fn open(view: &mut VisualTestContext, profile: &Profile) -> Entity<Editor> {
    let editor = view.update(|window, cx| {
        open_with(Some(profile.clone()), None, Some(CODE.into()), window, cx).unwrap()
    });
    view.run_until_parked();
    editor
}

fn click(view: &mut VisualTestContext, id: &'static str) {
    let point = view.debug_bounds(id).unwrap().center();
    view.simulate_click(point, Modifiers::default());
    view.run_until_parked();
}

fn choose(editor: &Entity<Editor>, id: &str, view: &mut VisualTestContext) {
    view.update(|window, cx| {
        let group = editor.read(cx).capture.as_ref().unwrap().groups.clone();
        group.update(cx, |group, cx| {
            group.set_selected_value(&id.to_owned(), window, cx);
        });
    });
    view.run_until_parked();
}

#[gpui::test]
fn add_dialog_saves_one_named_snippet_in_the_nested_group(cx: &mut TestAppContext) {
    let (_dir, profile, mut view) = dialog_profile(cx);
    let before = fixture(&profile);
    let probe = crate::style::probe::Probe::start();
    let editor = open(&mut view, &profile);
    probe.assert_label(
        "Code Repository (root)",
        crate::style::TextRole::Body,
        gpui::rgb(crate::style::palette::FOREGROUND).into(),
    );
    drop(probe);
    assert!(view.debug_bounds("code-repository-capture-group").is_some());
    let name = view.update(|window, cx| {
        let capture = editor.read(cx).capture.as_ref().unwrap();
        assert_eq!(capture.destination(cx).as_deref(), Some(ROOT_ID));
        assert!(capture.name.focus_handle(cx).is_focused(window));
        assert!(!editor.read(cx).changed(cx));
        capture.name.clone()
    });
    let probe = crate::style::probe::Probe::start();
    let trigger = view.read(|cx| {
        editor
            .read(cx)
            .capture
            .as_ref()
            .unwrap()
            .groups
            .focus_handle(cx)
    });
    click(&mut view, "code-repository-capture-group");
    view.update(|window, _| assert!(!trigger.is_focused(window)));
    probe.assert_label(
        "\u{00a0}\u{00a0}Effects",
        crate::style::TextRole::Body,
        gpui::rgb(crate::style::palette::FOREGROUND).into(),
    );
    drop(probe);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        assert!(trigger.is_focused(window));
        let capture = editor.read(cx).capture.as_ref().unwrap();
        assert_eq!(capture.destination(cx).as_deref(), Some(ROOT_ID));
    });
    choose(&editor, "linen", &mut view);
    assert!(view.update(|_, cx| {
        editor
            .read(cx)
            .capture
            .as_ref()
            .unwrap()
            .destination(cx)
            .is_none()
    }));
    choose(&editor, "echo", &mut view);
    view.update(|window, cx| {
        name.update(cx, |name, cx| name.set_value("  ", window, cx));
    });
    click(&mut view, "code-repository-capture-add");
    assert_eq!(profile.load().unwrap(), before);
    view.update(|window, cx| {
        assert_eq!(
            editor.read(cx).error.as_deref(),
            Some("Enter a snippet name.")
        );
        name.update(cx, |name, cx| name.set_value("  Held Echo  ", window, cx));
    });
    let probe = crate::style::probe::Probe::start();
    click(&mut view, "code-repository-capture-add");
    probe.assert_label(
        "Added to Code Repository",
        crate::style::TextRole::Body,
        gpui::rgb(crate::style::palette::FOREGROUND).into(),
    );
    assert!(!view.update(|window, cx| window.has_active_dialog(cx)));

    let saved = profile.load().unwrap();
    assert_eq!(saved.revision, before.revision + 1);
    assert_eq!(saved.root.children().len(), 1);
    let [snippet] = saved.root.find("echo").unwrap().children() else {
        panic!("expected exactly one snippet in Echo")
    };
    assert_eq!(&snippet.name, "Held Echo");
    assert_eq!(snippet.content, Content::Snippet(CODE.into()));
    assert_eq!(saved.root.find("linen"), before.root.find("linen"));
}

#[gpui::test]
fn add_dialog_reload_retires_a_destination_even_if_its_id_is_reused(cx: &mut TestAppContext) {
    let (_dir, profile, mut view) = dialog_profile(cx);
    let before = fixture(&profile);
    let editor = open(&mut view, &profile);
    choose(&editor, "echo", &mut view);
    view.update(|window, cx| {
        editor
            .read(cx)
            .capture
            .as_ref()
            .unwrap()
            .name
            .clone()
            .update(cx, |name, cx| name.set_value("Kept draft", window, cx));
    });

    let mut changed = before.root.clone();
    // A different tree can reuse the old group's ID after an XML exchange.
    *changed.find_mut("echo").unwrap() = Node {
        id: "echo".into(),
        name: "Replacement".into(),
        content: Content::Group(vec![]),
    };
    let elsewhere = profile.save(&before, &changed).unwrap();
    click(&mut view, "code-repository-capture-add");
    assert_eq!(profile.load().unwrap(), elsewhere);
    click(&mut view, "code-repository-capture-reload");
    view.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            let capture = editor.capture.as_ref().unwrap();
            assert!(capture.destination(cx).is_none());
            assert_eq!(capture.name.read(cx).value().as_ref(), "Kept draft");
            assert_eq!(
                editor.code.as_ref().unwrap().read(cx).value().as_ref(),
                CODE
            );
            editor.save(window, cx);
            assert!(!editor.pending);
        });
    });
    assert_eq!(profile.load().unwrap(), elsewhere);

    choose(&editor, "effects", &mut view);
    click(&mut view, "code-repository-capture-add");
    let saved = profile.load().unwrap();
    assert_eq!(saved.revision, elsewhere.revision + 1);
    assert!(saved.root.find("echo").unwrap().children().is_empty());
    let [_replacement, _existing, draft] = saved.root.find("effects").unwrap().children() else {
        panic!("expected one addition to Effects")
    };
    assert_eq!(&draft.name, "Kept draft");
    assert_eq!(draft.content, Content::Snippet(CODE.into()));
}

#[gpui::test]
fn add_dialog_ignores_ime_and_duplicate_saves_and_keeps_later_text(cx: &mut TestAppContext) {
    let (_dir, profile, mut view) = dialog_profile(cx);
    let before = profile.load().unwrap();
    let editor = open(&mut view, &profile);
    view.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            let name = editor.capture.as_ref().unwrap().name.clone();
            name.update(cx, |name, cx| {
                name.replace_and_mark_text_in_range(None, "試", None, window, cx);
            });
            editor.save(window, cx);
            editor.dismiss(window, cx);
            assert!(editor.dialog.is_some() && !editor.pending);
            name.update(cx, |name, cx| {
                name.unmark_text(window, cx);
                name.set_value("New voice", window, cx);
            });

            editor.save(window, cx);
            assert!(editor.pending);
            editor.save(window, cx);
            editor.dismiss(window, cx);
            assert!(editor.pending && editor.dialog.is_some());
            editor.code.as_ref().unwrap().update(cx, |code, cx| {
                code.set_value("newer code\n", window, cx);
            });
        });
    });
    view.run_until_parked();
    let first = profile.load().unwrap();
    assert_eq!(first.revision, before.revision + 1);
    assert_eq!(
        first.root.children()[0].content,
        Content::Snippet(CODE.into())
    );

    view.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        assert!(editor.read(cx).changed(cx));
    });
    click(&mut view, "code-repository-capture-add");
    let updated = profile.load().unwrap();
    assert_eq!(updated.revision, first.revision + 1);
    let [snippet] = updated.root.children() else {
        panic!("a later field edit must update the inserted snippet")
    };
    assert_eq!(snippet.id, first.root.children()[0].id);
    assert_eq!(snippet.content, Content::Snippet("newer code\n".into()));
}

#[gpui::test]
fn add_dialog_test_capture_requires_an_injected_profile(cx: &mut TestAppContext) {
    let mut view = dialog_window(cx);
    view.update(|window, cx| {
        assert!(super::super::show_new_snippet(CODE.into(), window, cx).is_none());
        assert!(open_with(None, None, Some(CODE.into()), window, cx).is_none());
        assert!(!window.has_active_dialog(cx));
    });
}

#[gpui::test]
fn add_dialog_cancel_keeps_edited_capture_until_discard(cx: &mut TestAppContext) {
    let (_dir, profile, mut view) = dialog_profile(cx);
    let before = fixture(&profile);
    let editor = open(&mut view, &profile);
    choose(&editor, "echo", &mut view);
    click(&mut view, "code-repository-capture-cancel");
    click(&mut view, "code-repository-keep-editing");
    view.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        assert_eq!(
            editor
                .read(cx)
                .capture
                .as_ref()
                .unwrap()
                .destination(cx)
                .as_deref(),
            Some("echo")
        );
    });
    click(&mut view, "code-repository-capture-cancel");
    click(&mut view, "code-repository-discard");
    assert!(!view.update(|window, cx| window.has_active_dialog(cx)));
    assert_eq!(profile.load().unwrap(), before);
}
