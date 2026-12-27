//! Exercise the user store with two identically named effects. The project
//! remains open throughout and never supplies an opcode or receives a write.
use super::{
    LibraryType, NOTES, ResourceFieldKey, Studio, TestAppContext, click, gpui, replace, shortcut,
    sqlite_content,
};

const ORIGINAL: &str = "kIn xin\nxout kIn";
const EDITED: &str = "kIn xin\nxout kIn * 0.5";
const CODE: &str = "kLevel LocalGain 1\naout1 = ain1 * kLevel\naout2 = ain2 * kLevel";

fn effects(cx: &mut TestAppContext) -> Studio {
    let udo = format!(
        "<udo><opcodeName>LocalGain</opcodeName><inTypes>k</inTypes><outTypes>k</outTypes><codeBody>{ORIGINAL}</codeBody><comments>Keep this local</comments></udo>"
    );
    let xml = format!(
        "<effect><name>Private Gain</name><comments>Original notes</comments><opcodeList>{udo}{udo}</opcodeList></effect>"
    );
    Studio::pair(cx, LibraryType::Effect, "Private Gain", &xml)
}

#[gpui::test]
fn private_effect_fields_save_with_root_code_and_comments_only_on_the_selected_item(
    cx: &mut TestAppContext,
) {
    let mut s = effects(cx);
    let [target, other] = s.nodes.clone();
    let before = s.client.get_snapshot().unwrap();
    let untouched = s.client.get_item_payload(&other.id).unwrap();
    let [code, udo, comments] = [
        "library-item-tab-code",
        "library-item-tab-udo",
        "library-item-tab-comments",
    ]
    .map(|id| s.view.debug_bounds(id).unwrap().center().x);
    assert!(code < udo && udo < comments);
    s.check_draft(0, false, false);
    click(&mut s.view, "library-private-row-1");
    replace(&mut s.view, "library-private-code", EDITED);
    shortcut(&mut s.view, "z");
    s.check_draft(1, false, false);
    shortcut(&mut s.view, "shift-z");
    s.check_draft(1, false, true);
    let retired = s.code(1);
    click(&mut s.view, "library-private-tab-comments");
    replace(&mut s.view, "library-private-comments", NOTES);
    s.show(1);
    s.check_draft(0, false, false);
    s.view.update(|window, cx| {
        assert!(
            s.item
                .read(cx)
                .udo_completion_scope(retired.entity_id(), window, cx)
                .is_none()
        );
        retired.update(cx, |editor, cx| editor.set_value("stale", window, cx));
    });
    s.check_draft(0, false, false);
    click(&mut s.view, "library-next-draft");
    s.check_draft(1, true, true);
    click(&mut s.view, "library-item-tab-code");
    replace(&mut s.view, "library-editor-code", CODE);
    click(&mut s.view, "library-item-tab-comments");
    replace(&mut s.view, "library-editor-comments", "Root notes");
    assert_eq!(s.client.get_snapshot().unwrap(), before);
    click(&mut s.view, "library-save");
    assert_eq!(
        s.client.get_snapshot().unwrap().content_revision,
        before.content_revision + 1
    );
    assert_eq!(
        s.client.get_node(&target.id).unwrap().revision,
        target.revision + 1
    );
    assert_eq!(s.client.get_item_payload(&other.id).unwrap(), untouched);
    let saved = sqlite_content(&mut s.client, &target.id)
        .model
        .unwrap()
        .resource;
    let fields = saved.editor_fields();
    for (key, text) in [
        (ResourceFieldKey::Code, CODE),
        (ResourceFieldKey::Comments, "Root notes"),
    ] {
        assert!(fields.iter().any(|f| f.key == key && f.value == text));
    }
    let rows = saved.bsb_opcodes().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].definition().code, ORIGINAL);
    assert_eq!(rows[0].definition().comments, "Keep this local");
    assert_eq!(rows[1].definition().code, EDITED);
    assert_eq!(rows[1].definition().comments, NOTES);
    s.show(1);
    s.show(0);
    s.check_draft(0, false, false);
    click(&mut s.view, "library-private-row-1");
    let code = s.code(1);
    cx.read(|cx| assert_eq!(code.read(cx).text(), EDITED));
}

#[gpui::test]
fn effect_completion_follows_the_visible_field_and_clears_on_empty_reload(cx: &mut TestAppContext) {
    let mut s = effects(cx);
    let private = s.code(0);
    click(&mut s.view, "library-item-tab-code");
    let root = s.view.update(|window, cx| {
        let item = s.item.read(cx);
        assert!(
            item.udo_completion_scope(private.entity_id(), window, cx)
                .is_none()
        );
        let draft = item.draft.as_ref().unwrap();
        let (key, editor) = &draft.long[draft.source_index().unwrap()];
        assert_eq!(*key, ResourceFieldKey::Code);
        editor.clone()
    });
    for (editor, selector) in [
        (&root, "library-editor-code"),
        (&private, "library-private-code"),
    ] {
        if editor == &private {
            click(&mut s.view, "library-item-tab-udo");
            s.view.update(|window, cx| {
                assert!(
                    s.item
                        .read(cx)
                        .udo_completion_scope(root.entity_id(), window, cx)
                        .is_none()
                );
            });
        }
        replace(&mut s.view, selector, "Local");
        s.view.simulate_keystrokes("ctrl-space");
        s.view.run_until_parked();
        cx.read(|cx| {
            let menu = editor.read(cx).completion_menu_state();
            assert!(menu.open);
            let row = menu
                .items
                .iter()
                .find(|item| item.label == "LocalGain")
                .unwrap();
            assert_eq!(row.detail.as_deref(), Some("k → k · Effect UDO"));
        });
        s.view.simulate_keystrokes("escape");
        s.view.run_until_parked();
    }
    let other = &s.nodes[1];
    s.client
        .update_item(
            &other.id,
            other.revision,
            &other.display_name,
            "<effect><name>Private Gain</name></effect>",
        )
        .unwrap();
    s.show(1);
    assert!(s.view.debug_bounds("library-private-empty").is_some());
    assert!(s.view.debug_bounds("library-private-code").is_none());
    assert!(s.view.debug_bounds("library-private-row-0").is_none());
}

#[gpui::test]
fn effect_conflict_and_discard_never_overwrite_a_peer_or_lose_the_pending_edit(
    cx: &mut TestAppContext,
) {
    let mut s = effects(cx);
    let target = s.nodes[0].clone();
    let xml = s.client.get_item_payload(&target.id).unwrap().payload_xml;
    replace(&mut s.view, "library-private-code", EDITED);
    s.client
        .update_item(
            &target.id,
            target.revision,
            &target.display_name,
            &xml.replace(ORIGINAL, "kIn xin\nxout kIn * 2"),
        )
        .unwrap();
    let peer = s.client.get_item_payload(&target.id).unwrap();
    let after = s.client.get_snapshot().unwrap();
    click(&mut s.view, "library-save");
    click(&mut s.view, "library-item-conflict-cancel");
    s.check_draft(0, false, true);
    let code = s.code(0);
    cx.read(|cx| assert_eq!(code.read(cx).text(), EDITED));
    click(&mut s.view, "library-resolve-conflict");
    click(&mut s.view, "library-item-conflict-reload");
    s.check_draft(0, false, false);
    let current = s.code(0);
    cx.read(|cx| assert_eq!(current.read(cx).text(), "kIn xin\nxout kIn * 2"));
    click(&mut s.view, "library-private-tab-comments");
    replace(&mut s.view, "library-private-comments", NOTES);
    let prompt = "1 Library editor has unsaved changes.";
    s.close(cx, prompt, "Cancel");
    s.check_draft(0, true, true);
    s.close(cx, prompt, "Discard");
    assert!(cx.read(|cx| s.shell.read(cx).retired));
    assert_eq!(s.client.get_snapshot().unwrap(), after);
    assert_eq!(s.client.get_item_payload(&target.id).unwrap(), peer);
}

#[gpui::test]
fn effect_save_from_parent_text_preserves_local_typing_and_undo(cx: &mut TestAppContext) {
    use gpui_kit::Focusable;
    let mut s = effects(cx);
    replace(&mut s.view, "library-private-code", EDITED);
    for (tab, field, text) in [
        ("library-item-tab-code", "library-editor-code", CODE),
        (
            "library-item-tab-comments",
            "library-editor-comments",
            "Root notes",
        ),
    ] {
        click(&mut s.view, tab);
        replace(&mut s.view, field, text);
        shortcut(&mut s.view, "s");
        let editor = s.view.update(|window, cx| {
            let item = s.item.read(cx);
            assert!(!item.dirty(cx));
            let editor = item.draft.as_ref().unwrap().visible_text().unwrap().clone();
            assert!(editor.focus_handle(cx).is_focused(window));
            assert_eq!(editor.read(cx).cursor(), text.len());
            editor
        });
        s.view.simulate_input(" ; after");
        s.view.run_until_parked();
        assert_eq!(
            cx.read(|cx| editor.read(cx).text().to_string()),
            format!("{text} ; after")
        );
        shortcut(&mut s.view, "z");
        cx.read(|cx| {
            assert_eq!(editor.read(cx).text().to_string(), text);
            let item = s.item.read(cx);
            assert!(!item.dirty(cx));
            assert_eq!(
                item.project
                    .read(cx)
                    .history()
                    .unwrap()
                    .document()
                    .revision(),
                0
            );
        });
    }
    assert_eq!(
        s.view.read(|cx| s
            .item
            .read(cx)
            .draft
            .as_ref()
            .unwrap()
            .private
            .as_ref()
            .unwrap()
            .rows[0]
            .code
            .read(cx)
            .text()
            .to_string()),
        EDITED
    );
}

#[gpui::test]
fn equivalent_ports_preserve_the_parent_caret_and_the_stored_revision(cx: &mut TestAppContext) {
    use gpui_kit::Focusable;
    let mut s = effects(cx);
    let before = s.client.get_snapshot().unwrap();
    let original = s.client.get_item_payload(&s.nodes[0].id).unwrap();
    replace(&mut s.view, "library-editor-effect-inputs", "02");
    s.check_draft(0, false, true);
    click(&mut s.view, "library-item-tab-code");
    click(&mut s.view, "library-editor-code");
    shortcut(&mut s.view, "s");
    let editor = s.view.update(|window, cx| {
        let item = s.item.read(cx);
        assert!(!item.dirty(cx), "{:?}", item.notice);
        let editor = item.draft.as_ref().unwrap().visible_text().unwrap().clone();
        assert!(editor.focus_handle(cx).is_focused(window));
        editor
    });
    s.view.simulate_input("local");
    s.view.run_until_parked();
    assert_eq!(cx.read(|cx| editor.read(cx).text().to_string()), "local");
    shortcut(&mut s.view, "z");
    assert!(!cx.read(|cx| s.item.read(cx).dirty(cx)));
    assert_eq!(s.client.get_item_payload(&s.nodes[0].id).unwrap(), original);
    assert_eq!(s.client.get_snapshot().unwrap(), before);
}
