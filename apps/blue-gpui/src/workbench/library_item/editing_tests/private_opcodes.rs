//! Real detached editors and a disposable user store. Both library rows
//! have the same name, and both private declarations are exactly identical.
use super::{Item, click, sqlite_content};
use crate::{test_support, workbench::Workbench};
use blue_data::project::{ProjectDocument, ResourceFieldKey};
use blue_host::libraries::{Client, LibraryType, Node, Profile};
use gpui_kit::{
    self as gpui, Entity, EntityInputHandler as _, TestAppContext, VisualTestContext,
    component::input::EditorState,
};
use std::sync::Arc;

mod effects;

const ORIGINAL: &str = "Local voice oscillator";
const EDIT: &str = "kFreq, iMult, kAmp xin\naSig poscil kAmp, kFreq * iMult * 3\nxout aSig";
const NOTES: &str = "Second only\nkeep this line";

struct Studio {
    view: VisualTestContext,
    shell: Entity<Workbench>,
    item: Entity<Item>,
    client: Client,
    nodes: [Node; 2],
    _dir: tempfile::TempDir,
}

impl Studio {
    fn open(cx: &mut TestAppContext) -> Self {
        let mut source = ProjectDocument::default();
        let study =
            include_str!("../../../../../../rust/fixtures/structured-bsb-two-copy-rust.blue");
        assert!(source.load_xml(study, "source", "source").ok);
        let synth = source
            .instrument_targets()
            .into_iter()
            .find(|v| v.kind == "blue.orchestra.BlueSynthBuilder")
            .unwrap();
        let voice = source.copy_library_instrument(&synth.id).unwrap();
        let (start, rest) = voice.xml().split_once("<opcodeList>").unwrap();
        let (definition, end) = rest.split_once("</opcodeList>").unwrap();
        let xml = format!("{start}<opcodeList>{definition}{definition}</opcodeList>{end}");
        Self::pair(cx, LibraryType::Instrument, "Nested Synth", &xml)
    }

    fn pair(cx: &mut TestAppContext, kind: LibraryType, name: &str, xml: &str) -> Self {
        let project = include_str!("../../../../../../rust/fixtures/project-udos.blue")
            .replace("AdjustLevel", "VoiceProject");
        let (dir, shell, mut view) = test_support::open_score(cx, &project, true);
        let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
        let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
        let root = client.get_root(kind).unwrap();
        let nodes = std::array::from_fn(|_| client.create_item(kind, &root.id, name, xml).unwrap());
        let item = view.update(|_, cx| {
            let panels = shell.read(cx).library_panels().unwrap();
            let item = panels.item.clone();
            panels
                .user
                .clone()
                .update(cx, |user, _| user.use_disposable(profile));
            item
        });
        let mut studio = Self {
            view,
            shell,
            item,
            client,
            nodes,
            _dir: dir,
        };
        studio.present(0);
        studio.view.read(|cx| {
            let item = studio.item.read(cx);
            let draft = item.draft.as_ref().unwrap();
            assert_eq!(draft.index, 0);
            if draft.knobs.is_none() {
                assert_eq!(draft.long[0].0, ResourceFieldKey::Code);
                assert_eq!(draft.source_index(), Some(0));
            } else {
                assert_eq!(draft.source_index(), None);
            }
        });
        click(&mut studio.view, "library-item-tab-udo");
        studio
    }

    fn present(&mut self, index: usize) {
        let content = sqlite_content(&mut self.client, &self.nodes[index].id);
        assert!(content.model.is_some(), "{:?}", content.warning);
        self.view.update(|window, cx| {
            window.activate_window();
            self.shell.update(cx, |owner, cx| {
                assert!(owner.present_item(content, window, cx))
            });
        });
        self.view.run_until_parked();
    }
    fn show(&mut self, index: usize) {
        self.present(index);
        click(&mut self.view, "library-item-tab-udo");
    }

    fn code(&self, index: usize) -> Entity<EditorState> {
        self.view.read(|cx| {
            self.item
                .read(cx)
                .draft
                .as_ref()
                .unwrap()
                .private
                .as_ref()
                .unwrap()
                .rows[index]
                .code
                .clone()
        })
    }

    fn check_draft(&self, selected: usize, comments: bool, dirty: bool) {
        self.view.read(|cx| {
            let item = self.item.read(cx);
            assert!(!item.busy);
            assert_eq!(item.dirty(cx), dirty, "{:?}", item.notice);
            let draft = item.draft.as_ref().unwrap();
            assert_eq!(draft.source_index(), Some(draft.long.len()));
            let private = draft.private.as_ref().unwrap();
            assert_eq!((private.selected, private.comments), (selected, comments));
            let history = item.project.read(cx).history().unwrap();
            assert!(!history.dirty());
            assert_eq!(history.document().revision(), 0);
        });
    }

    fn close(&mut self, cx: &mut TestAppContext, prompt: &str, answer: &str) {
        self.view.dispatch_action(crate::CloseProject);
        self.view.run_until_parked();
        assert_eq!(cx.pending_prompt().unwrap().0, prompt);
        cx.simulate_prompt_answer(answer);
        self.view.run_until_parked();
    }
}

fn shortcut(view: &mut VisualTestContext, key: &str) {
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    view.simulate_keystrokes(&format!("{modifier}-{key}"));
    view.run_until_parked();
}

fn replace(view: &mut VisualTestContext, selector: &'static str, text: &str) {
    click(view, selector);
    shortcut(view, "a");
    // Kit groups ordinary typing by line. Paste is one multiline undo action.
    view.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.into())));
    shortcut(view, "v");
}

#[gpui::test]
fn duplicate_occurrences_survive_parking_and_save_with_root_in_one_revision(
    cx: &mut TestAppContext,
) {
    let mut s = Studio::open(cx);
    let [target, other] = s.nodes.clone();
    let before = s.client.get_snapshot().unwrap();
    let untouched = s.client.get_item_payload(&other.id).unwrap();
    s.check_draft(0, false, false);
    let original = s.code(0);
    let old = cx.read(|cx| original.read(cx).text().to_string());
    replace(&mut s.view, "library-private-code", EDIT);
    s.check_draft(0, false, true);
    shortcut(&mut s.view, "z");
    let editor = s.code(0);
    assert_eq!(
        cx.read(|cx| editor.read(cx).text().to_string()),
        old,
        "lone local undo"
    );
    s.check_draft(0, false, false);
    shortcut(&mut s.view, "shift-z");
    click(&mut s.view, "library-private-row-1");
    click(&mut s.view, "library-private-tab-comments");
    replace(&mut s.view, "library-private-comments", NOTES);
    s.show(1);
    s.check_draft(0, false, false);
    click(&mut s.view, "library-next-draft");
    s.check_draft(1, true, true);
    s.view.read(|cx| {
        let draft = s.item.read(cx).draft.as_ref().unwrap();
        let rows = &draft.private.as_ref().unwrap().rows;
        assert_eq!(rows[0].code.read(cx).text(), EDIT);
        assert_eq!(rows[1].comments.read(cx).text(), NOTES);
    });
    assert_eq!(s.client.get_snapshot().unwrap(), before);
    click(&mut s.view, "library-item-tab-comments");
    replace(&mut s.view, "library-editor-comments", "Root only");
    click(&mut s.view, "library-save");
    s.view
        .read(|cx| assert!(!s.item.read(cx).dirty(cx), "{:?}", s.item.read(cx).notice));
    assert_eq!(
        s.client.get_snapshot().unwrap().content_revision,
        before.content_revision + 1
    );
    assert_eq!(
        s.client.get_node(&target.id).unwrap().revision,
        target.revision + 1
    );
    let saved = sqlite_content(&mut s.client, &target.id)
        .model
        .unwrap()
        .resource;
    assert!(
        saved
            .editor_fields()
            .iter()
            .any(|f| f.key == ResourceFieldKey::Comments && f.value == "Root only")
    );
    let rows = saved.bsb_opcodes().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].definition().code, EDIT);
    assert_eq!(rows[0].definition().comments, ORIGINAL);
    assert_eq!(
        rows[1].definition().code,
        sqlite_content(&mut s.client, &other.id)
            .model
            .unwrap()
            .resource
            .bsb_opcodes()
            .unwrap()[1]
            .definition()
            .code
    );
    assert_eq!(rows[1].definition().comments, NOTES);
    assert_eq!(s.client.get_item_payload(&other.id).unwrap(), untouched);
    s.show(0);
    click(&mut s.view, "library-private-row-1");
    replace(&mut s.view, "library-private-code", EDIT);
    click(&mut s.view, "library-revert");
    assert!(cx.read(|cx| !s.item.read(cx).dirty(cx)));
    let reverted = s.code(1);
    assert_eq!(
        cx.read(|cx| reverted.read(cx).text().to_string()),
        rows[1].definition().code
    );
}

#[gpui::test]
fn private_completion_excludes_project_and_empty_list_has_no_editor(cx: &mut TestAppContext) {
    let mut s = Studio::open(cx);
    let code = s.code(0);
    replace(&mut s.view, "library-private-code", "Voice");
    s.view.simulate_keystrokes("ctrl-space");
    s.view.run_until_parked();
    cx.read(|cx| {
        let menu = code.read(cx).completion_menu_state();
        assert!(menu.open);
        assert!(menu.items.iter().any(|item| item.label == "VoiceTone"));
        assert!(!menu.items.iter().any(|item| item.label == "VoiceProject"));
    });
    s.view.simulate_keystrokes("escape");
    s.view.run_until_parked();
    click(&mut s.view, "library-private-row-1");
    s.view.update(|window, cx| {
        assert!(
            s.item
                .read(cx)
                .udo_completion_scope(code.entity_id(), window, cx)
                .is_none()
        )
    });
    let other = &s.nodes[1];
    let xml = s.client.get_item_payload(&other.id).unwrap().payload_xml;
    let (prefix, rest) = xml.split_once("<opcodeList>").unwrap();
    let (_, suffix) = rest.split_once("</opcodeList>").unwrap();
    s.client
        .update_item(
            &other.id,
            other.revision,
            &other.display_name,
            &format!("{prefix}<opcodeList/>{suffix}"),
        )
        .unwrap();
    s.show(1);
    assert!(s.view.debug_bounds("library-private-empty").is_some());
    for selector in [
        "library-private-row-0",
        "library-private-code",
        "library-private-comments",
    ] {
        assert!(s.view.debug_bounds(selector).is_none());
    }
}

#[gpui::test]
fn composing_blocks_transition_then_float_and_dock_retire_old_inputs(cx: &mut TestAppContext) {
    let mut s = Studio::open(cx);
    click(&mut s.view, "library-private-row-0");
    s.view.simulate_keystrokes("down");
    s.view.run_until_parked();
    s.check_draft(1, false, false);
    s.view.simulate_keystrokes("enter");
    s.view.run_until_parked();
    shortcut(&mut s.view, "a");
    s.view.simulate_input(EDIT);
    s.view.run_until_parked();
    let old = s.code(1);
    assert_eq!(cx.read(|cx| old.read(cx).value().to_string()), EDIT);
    let panel = cx.read(|cx| s.shell.read(cx).library_panels().unwrap().item_id);
    let other = sqlite_content(&mut s.client, &s.nodes[1].id);
    s.view.update(|window, cx| {
        old.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "五", None, window, cx)
        });
        s.shell.update(cx, |owner, cx| {
            assert!(owner.library_composing(cx));
            assert!(!owner.present_item(other, window, cx));
            owner.float_panels(panel, false, window, cx);
            assert!(!owner.frames.pending());
        });
        s.item.update(cx, |item, cx| {
            item.revert(window, cx);
            item.select_tab(1, window, cx);
            assert!(item.start_publish(false, window, cx).is_none());
        });
        old.update(cx, |input, cx| {
            input.unmark_text(window, cx);
            input.set_value(EDIT, window, cx);
        });
    });
    s.check_draft(1, false, true);
    s.view.update(|window, cx| {
        s.shell
            .update(cx, |owner, cx| owner.float_panels(panel, false, window, cx))
    });
    s.view.run_until_parked();
    let host = cx.read(|cx| s.shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.run_until_parked();
    let floated = s.code(1);
    assert_ne!(old, floated);
    s.check_draft(1, false, true);
    s.view.update(|window, cx| {
        assert!(
            s.item
                .read(cx)
                .udo_completion_scope(old.entity_id(), window, cx)
                .is_none()
        );
        old.update(cx, |input, cx| input.set_value("stale", window, cx));
    });
    click(&mut child, "library-private-tab-comments");
    replace(&mut child, "library-private-comments", NOTES);
    s.view.update(|window, cx| {
        s.shell.update(cx, |owner, cx| {
            owner.dock_floating(panel, false, window, cx)
        })
    });
    s.view.run_until_parked();
    s.check_draft(1, true, true);
    click(&mut s.view, "library-private-tab-code");
    let docked = s.code(1);
    assert_ne!(floated, docked);
    s.view.update(|window, cx| {
        let item = s.item.read(cx);
        assert!(
            item.udo_completion_scope(floated.entity_id(), window, cx)
                .is_none()
        );
        assert!(
            item.udo_completion_scope(docked.entity_id(), window, cx)
                .is_some()
        );
        assert_eq!(docked.read(cx).text(), EDIT);
    });
    click(&mut s.view, "library-save");
    let node = &s.nodes[0];
    assert_eq!(
        s.client.get_node(&node.id).unwrap().revision,
        node.revision + 1
    );
    let saved = sqlite_content(&mut s.client, &node.id)
        .model
        .unwrap()
        .resource
        .bsb_opcodes()
        .unwrap();
    assert_eq!(saved[1].definition().comments, NOTES);
    assert_eq!(saved[1].definition().code, EDIT);
    assert_eq!(saved[0].definition().comments, ORIGINAL);
}

#[gpui::test]
fn parked_private_only_save_all_and_cancel_leave_no_cross_item_edits(cx: &mut TestAppContext) {
    let mut s = Studio::open(cx);
    let before = s.client.get_snapshot().unwrap();
    replace(&mut s.view, "library-private-code", EDIT);
    s.show(1);
    click(&mut s.view, "library-private-row-1");
    click(&mut s.view, "library-private-tab-comments");
    replace(&mut s.view, "library-private-comments", NOTES);
    let prompt = "2 Library editors have unsaved changes.";
    s.close(cx, prompt, "Cancel");
    s.check_draft(1, true, true);
    assert_eq!(s.client.get_snapshot().unwrap(), before);
    s.close(cx, prompt, "Save All");
    assert!(cx.read(|cx| s.shell.read(cx).retired));
    assert_eq!(
        s.client.get_snapshot().unwrap().content_revision,
        before.content_revision + 2
    );
    for (i, node) in s.nodes.iter().enumerate() {
        assert_eq!(
            s.client.get_node(&node.id).unwrap().revision,
            node.revision + 1
        );
        let rows = sqlite_content(&mut s.client, &node.id)
            .model
            .unwrap()
            .resource
            .bsb_opcodes()
            .unwrap();
        assert_eq!(rows[0].definition().code == EDIT, i == 0);
        assert_eq!(rows[0].definition().comments, ORIGINAL);
        assert_eq!(
            rows[1].definition().comments,
            if i == 0 { ORIGINAL } else { NOTES }
        );
        assert_ne!(rows[1].definition().code, EDIT);
    }
}

#[gpui::test]
fn stale_discard_preserves_newer_private_text_until_confirmed_while_parked(
    cx: &mut TestAppContext,
) {
    let mut s = Studio::open(cx);
    let before = s.client.get_snapshot().unwrap();
    replace(&mut s.view, "library-private-code", EDIT);
    s.view.dispatch_action(crate::CloseProject);
    s.view.run_until_parked();
    let prompt = "1 Library editor has unsaved changes.";
    assert_eq!(cx.pending_prompt().unwrap().0, prompt);
    let code = s.code(0);
    s.view.update(|window, cx| {
        code.update(cx, |input, cx| input.set_value("newer text", window, cx))
    });
    cx.simulate_prompt_answer("Discard");
    s.view.run_until_parked();
    s.check_draft(0, false, true);
    assert_eq!(
        cx.read(|cx| code.read(cx).value().to_string()),
        "newer text"
    );
    assert!(!cx.read(|cx| s.shell.read(cx).retired));
    s.show(1);
    s.close(cx, prompt, "Discard");
    assert!(cx.read(|cx| s.shell.read(cx).retired));
    assert_eq!(s.client.get_snapshot().unwrap(), before);
}

#[gpui::test]
fn competing_save_cancel_and_deleted_reload_protect_private_text(cx: &mut TestAppContext) {
    let mut s = Studio::open(cx);
    let node = &s.nodes[0];
    replace(&mut s.view, "library-private-code", EDIT);
    let xml = s.client.get_item_payload(&node.id).unwrap().payload_xml;
    let peer = s
        .client
        .update_item(
            &node.id,
            node.revision,
            &node.display_name,
            &xml.replace(ORIGINAL, "peer"),
        )
        .unwrap();
    let after = s.client.get_snapshot().unwrap();
    click(&mut s.view, "library-save");
    let ticket = cx.read(|cx| s.item.read(cx).request);
    click(&mut s.view, "library-item-conflict-cancel");
    s.check_draft(0, false, true);
    assert_eq!(s.client.get_snapshot().unwrap(), after);
    click(&mut s.view, "library-resolve-conflict");
    s.view.update(|window, cx| {
        s.item.update(cx, |item, cx| {
            item.respond_to_conflict(ticket, true, window, cx);
            assert!(!item.busy);
        })
    });
    s.client
        .delete_node(
            &node.id,
            peer.revision,
            std::slice::from_ref(&node.id),
            after.content_revision,
        )
        .unwrap();
    let deleted = s.client.get_snapshot().unwrap();
    click(&mut s.view, "library-item-conflict-reload");
    s.check_draft(0, false, true);
    let code = s.code(0);
    cx.read(|cx| {
        let item = s.item.read(cx);
        assert!(
            item.has_library_conflict() && item.reload_failed,
            "{:?}",
            item.notice
        );
        assert_eq!(code.read(cx).text(), EDIT);
    });
    assert_eq!(s.client.get_snapshot().unwrap(), deleted);
}

#[gpui::test]
fn late_save_acknowledgement_cannot_clear_or_republish_newer_private_input(
    cx: &mut TestAppContext,
) {
    let mut s = Studio::open(cx);
    replace(&mut s.view, "library-private-code", EDIT);
    let code = s.code(0);
    s.view.update(|window, cx| {
        s.item.update(cx, |item, cx| item.save(window, cx));
        assert!(s.item.read(cx).busy);
        // A field event already queued as the worker starts.
        code.update(cx, |input, cx| input.set_value("later edit", window, cx));
    });
    s.view.run_until_parked();
    s.check_draft(0, false, true);
    let current = s.code(0);
    assert_eq!(
        cx.read(|cx| current.read(cx).value().to_string()),
        "later edit"
    );
    let node = &s.nodes[0];
    assert_eq!(
        s.client.get_node(&node.id).unwrap().revision,
        node.revision + 1
    );
    let saved = sqlite_content(&mut s.client, &node.id)
        .model
        .unwrap()
        .resource
        .bsb_opcodes()
        .unwrap();
    assert_eq!(saved[0].definition().code, EDIT);
    let before = s.client.get_snapshot().unwrap();
    s.close(cx, "1 Library editor has unsaved changes.", "Save All");
    assert!(!cx.read(|cx| s.shell.read(cx).retired));
    assert_eq!(s.client.get_snapshot().unwrap(), before);
}

#[gpui::test]
fn invalid_hidden_body_rejects_the_whole_instrument_without_losing_root_edits(
    cx: &mut TestAppContext,
) {
    let mut s = Studio::open(cx);
    let before = s.client.get_snapshot().unwrap();
    let node = &s.nodes[0];
    let original = s.client.get_item_payload(&node.id).unwrap();
    let code = s.code(0);
    s.view
        .update(|window, cx| code.update(cx, |input, cx| input.set_value("bad\0body", window, cx)));
    s.view.run_until_parked();
    click(&mut s.view, "library-item-tab-comments");
    replace(&mut s.view, "library-editor-comments", "Keep these notes");
    click(&mut s.view, "library-save");
    cx.read(|cx| {
        let item = s.item.read(cx);
        assert!(item.notice.is_some() && !item.busy && item.dirty(cx));
        let draft = item.draft.as_ref().unwrap();
        assert!(
            draft
                .values(cx)
                .contains(&(ResourceFieldKey::Comments, "Keep these notes".into()))
        );
        assert_eq!(
            draft.private.as_ref().unwrap().rows[0].code.read(cx).text(),
            "bad\0body"
        );
    });
    assert_eq!(s.client.get_item_payload(&node.id).unwrap(), original);
    assert_eq!(s.client.get_snapshot().unwrap(), before);
}

#[gpui::test]
fn unsupported_legacy_signature_locks_only_its_own_body_and_comments(cx: &mut TestAppContext) {
    let mut s = Studio::open(cx);
    let other = s.nodes[1].clone();
    let xml = s.client.get_item_payload(&other.id).unwrap().payload_xml;
    let legacy = xml.replacen("<inTypes>kik</inTypes>", "<inTypes>?</inTypes>", 1);
    assert_ne!(legacy, xml);
    let imported = s
        .client
        .update_item(&other.id, other.revision, &other.display_name, &legacy)
        .unwrap();
    s.show(1);
    let original = s.code(0);
    let body = cx.read(|cx| original.read(cx).value().to_string());
    assert!(s.view.debug_bounds("library-private-readonly").is_some());
    cx.read(|cx| {
        let draft = s.item.read(cx).draft.as_ref().unwrap();
        let rows = &draft.private.as_ref().unwrap().rows;
        assert!(rows[0].readonly.as_ref().is_some_and(|why| !why.is_empty()));
        assert!(rows[1].readonly.is_none());
    });
    // Try real input in both protected fields.
    for (tab, field) in [
        ("library-private-tab-code", "library-private-code"),
        ("library-private-tab-comments", "library-private-comments"),
    ] {
        click(&mut s.view, tab);
        click(&mut s.view, field);
        shortcut(&mut s.view, "a");
        s.view.simulate_keystrokes("backspace x");
        s.view.run_until_parked();
        cx.read(|cx| {
            let item = s.item.read(cx);
            let draft = item.draft.as_ref().unwrap();
            let protected = &draft.private.as_ref().unwrap().rows[0];
            assert_eq!(protected.code.read(cx).text(), body.as_str());
            assert_eq!(protected.comments.read(cx).text(), ORIGINAL);
            assert!(!item.dirty(cx));
        });
    }
    click(&mut s.view, "library-private-row-1");
    assert!(s.view.debug_bounds("library-private-readonly").is_none());
    click(&mut s.view, "library-private-tab-code");
    replace(&mut s.view, "library-private-code", EDIT);
    click(&mut s.view, "library-item-tab-comments");
    replace(&mut s.view, "library-editor-comments", "Root notes");
    click(&mut s.view, "library-save");
    assert_eq!(
        s.client.get_node(&other.id).unwrap().revision,
        imported.revision + 1
    );
    let saved = sqlite_content(&mut s.client, &other.id)
        .model
        .unwrap()
        .resource;
    assert!(
        saved
            .editor_fields()
            .iter()
            .any(|f| f.key == ResourceFieldKey::Comments && f.value == "Root notes")
    );
    let rows = saved.bsb_opcodes().unwrap();
    assert_eq!(rows[0].definition().inputs, "?");
    assert_eq!(rows[0].definition().code, body);
    assert_eq!(rows[0].definition().comments, ORIGINAL);
    assert_eq!(rows[1].definition().code, EDIT);
}

#[gpui::test]
fn empty_private_editor_and_table_history_never_replay_project_commands(cx: &mut TestAppContext) {
    use crate::project::Command;
    use blue_data::project::{ArrangementEdit, ProjectOperation};
    use gpui::Focusable as _;

    let mut s = Studio::open(cx);
    let project = cx.read(|cx| s.item.read(cx).project.clone());
    s.view.update(|window, cx| {
        s.shell.update(cx, |owner, cx| {
            for _ in 0..2 {
                let patch = project
                    .read(cx)
                    .history()
                    .unwrap()
                    .document()
                    .arrangement_patch(ArrangementEdit::AddBlueX7 {});
                assert!(owner.run_project_command(
                    ProjectOperation::Arrangement(patch).into(),
                    window,
                    cx
                ));
            }
            assert!(owner.run_project_command(Command::Undo, window, cx));
        });
    });
    s.view.run_until_parked();
    let position = || {
        cx.read(|cx| {
            let history = project.read(cx).history().unwrap();
            assert!(history.undo_label().is_some() && history.redo_label().is_some());
            history.position()
        })
    };
    let before = position();
    let exercise = |view: &mut VisualTestContext| {
        click(view, "library-private-row-0");
        for editor in [false, true] {
            if editor {
                view.simulate_keystrokes("enter");
                view.run_until_parked();
            }
            view.update(|window, cx| {
                let item = s.item.read(cx);
                let focus = if editor {
                    item.draft.as_ref().unwrap().private.as_ref().unwrap().rows[0]
                        .code
                        .focus_handle(cx)
                } else {
                    item.focus.clone()
                };
                assert!(focus.is_focused(window));
            });
            for key in ["z", "shift-z"] {
                shortcut(view, key);
                assert!(position() == before);
            }
            view.dispatch_action(crate::UndoProject);
            view.run_until_parked();
            assert!(position() == before);
            view.dispatch_action(crate::RedoProject);
            view.run_until_parked();
            assert!(position() == before);
        }
    };
    exercise(&mut s.view);
    let panel = cx.read(|cx| s.shell.read(cx).library_panels().unwrap().item_id);
    s.view.update(|window, cx| {
        s.shell
            .update(cx, |owner, cx| owner.float_panels(panel, false, window, cx))
    });
    s.view.run_until_parked();
    let host = cx.read(|cx| s.shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    exercise(&mut child);
}

#[gpui::test]
fn original_text_restored_before_save_receipt_stays_pending_across_parking(
    cx: &mut TestAppContext,
) {
    let mut s = Studio::open(cx);
    let code = s.code(0);
    let original = cx.read(|cx| code.read(cx).value().to_string());
    replace(&mut s.view, "library-private-code", EDIT);
    s.view.update(|window, cx| {
        s.item.update(cx, |item, cx| item.save(window, cx));
        assert!(s.item.read(cx).busy);
        code.update(cx, |input, cx| {
            input.set_value(original.clone(), window, cx)
        });
    });
    s.view.run_until_parked();
    let assert_pending = |s: &Studio| {
        s.check_draft(0, false, true);
        let current = s.code(0);
        s.view.read(|cx| {
            let item = s.item.read(cx);
            assert!(item.has_library_conflict());
            assert!(!item.draft.as_ref().unwrap().dirty(cx));
            assert_eq!(current.read(cx).text(), original.as_str());
            assert!(s.shell.read(cx).library_pending(cx));
        });
    };
    assert_pending(&s);
    let node = &s.nodes[0];
    assert_eq!(
        s.client.get_node(&node.id).unwrap().revision,
        node.revision + 1
    );
    let saved = sqlite_content(&mut s.client, &node.id)
        .model
        .unwrap()
        .resource
        .bsb_opcodes()
        .unwrap();
    assert_eq!(saved[0].definition().code, EDIT);
    let before = s.client.get_snapshot().unwrap();
    s.show(1);
    assert_eq!(cx.read(|cx| s.item.read(cx).parked.len()), 1);
    click(&mut s.view, "library-next-draft");
    assert_pending(&s);
    s.close(cx, "1 Library editor has unsaved changes.", "Cancel");
    assert_pending(&s);
    assert_eq!(s.client.get_snapshot().unwrap(), before);
}

#[gpui::test]
fn save_shortcut_keeps_the_private_caret_and_undo_owner(cx: &mut TestAppContext) {
    use gpui_kit::Focusable;
    let mut s = Studio::open(cx);
    replace(&mut s.view, "library-private-code", EDIT);
    let before = s.code(0);
    s.view.update(|w, cx| {
        let input = before.read(cx);
        assert!(input.focus_handle(cx).is_focused(w));
        assert_eq!(input.cursor(), EDIT.len());
    });
    shortcut(&mut s.view, "s");
    s.check_draft(0, false, false);
    let after = s.code(0);
    s.view.update(|w, cx| {
        let input = after.read(cx);
        assert!(input.focus_handle(cx).is_focused(w));
        assert_eq!(input.cursor(), EDIT.len());
    });
    s.view.simulate_input(" ; after");
    s.view.run_until_parked();
    assert_eq!(
        cx.read(|cx| after.read(cx).text().to_string()),
        format!("{EDIT} ; after")
    );
    shortcut(&mut s.view, "z");
    assert_eq!(cx.read(|cx| after.read(cx).text().to_string()), EDIT);
    s.check_draft(0, false, false);
}

#[gpui::test]
fn high_zoom_can_scroll_to_private_declarations_and_code(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, ScrollDelta, ScrollEvent, TouchPhase, point, px, size};
    let mut s = Studio::open(cx);
    s.view.simulate_resize(size(px(900.), px(650.)));
    for _ in 0..20 {
        s.view.dispatch_action(crate::zoom::ZoomIn);
    }
    s.view.run_until_parked();
    assert_eq!(cx.read(crate::zoom::percent), 300);
    let port = s.view.debug_bounds("library-editor-viewport").unwrap();
    for selector in ["library-private-row-1", "library-private-code"] {
        for vertical in [true, false] {
            let target = s.view.debug_bounds(selector).unwrap().center();
            let offset = port.center() - target;
            let delta = if vertical {
                point(px(0.), offset.y)
            } else {
                point(offset.x, px(0.))
            };
            s.view
                .simulate_mouse_move(port.center(), None, Modifiers::default());
            s.view.simulate_event(ScrollEvent {
                position: port.center(),
                delta: ScrollDelta::Pixels(delta),
                touch_phase: TouchPhase::Started,
                ..Default::default()
            });
            s.view.run_until_parked();
        }
        let bounds = s.view.debug_bounds(selector).unwrap();
        assert!(
            port.contains(&bounds.center()),
            "{selector}: {bounds:?} outside {port:?}"
        );
        assert!(bounds.size.height >= px(75.), "{selector}: {bounds:?}");
        click(&mut s.view, selector);
    }
    shortcut(&mut s.view, "a");
    s.view.simulate_input("changed");
    s.view.run_until_parked();
    s.check_draft(1, false, true);
    let second = s.code(1);
    assert_eq!(cx.read(|cx| second.read(cx).text().to_string()), "changed");
}
