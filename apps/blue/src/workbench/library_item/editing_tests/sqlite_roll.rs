use super::{Item, Node, click, sqlite_content};
use crate::{test_support, workbench::Workbench};
use blue_data::project::{PianoRollEdit, ProjectDocument};
use blue_host::libraries::{Client, LibraryType, Profile};
use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext};
use std::sync::Arc;

const PROJECT: &str = include_str!("../../../../../../rust/fixtures/resource-piano-roll.blue");

fn phrases(profile: &Profile) -> (Client, [Node; 2]) {
    let mut source = ProjectDocument::default();
    assert!(source.load_xml(PROJECT, "source", "source").ok);
    let (mut client, _) = Client::open(profile, Arc::default()).unwrap();
    let kind = LibraryType::SoundObject;
    let root = client.get_root(kind).unwrap();
    let items = ["one", "two"].map(|id| {
        let xml = source.detached_project_sound_object_xml(id).unwrap();
        client.create_item(kind, &root.id, "Phrase", &xml).unwrap()
    });
    (client, items)
}

fn open_editor(
    cx: &mut TestAppContext,
    profile: &Profile,
) -> (tempfile::TempDir, Entity<Workbench>, VisualTestContext) {
    let (directory, shell, mut view) = test_support::open_score(cx, PROJECT, true);
    view.update(|_, cx| {
        shell
            .read(cx)
            .library_panels()
            .unwrap()
            .user
            .clone()
            .update(cx, |panel, _| panel.use_disposable(profile.clone()));
    });
    (directory, shell, view)
}

fn move_note(
    shell: &Entity<Workbench>,
    view: &mut VisualTestContext,
    client: &mut Client,
    node: &Node,
    start: f64,
) -> Entity<Item> {
    let content = sqlite_content(client, &node.id);
    let item = view.update(|window, cx| {
        window.activate_window();
        shell.update(cx, |owner, cx| {
            owner.present_item(content, window, cx);
            owner.library_panels().unwrap().item.clone()
        })
    });
    view.run_until_parked();
    assert!(view.debug_bounds("library-editor-piano-roll").is_some());
    view.update(|_, cx| {
        item.update(cx, |editor, cx| {
            let draft = editor.draft.as_ref().unwrap().roll.as_ref().unwrap();
            let target = draft.target().to_owned();
            let generation = draft.generation();
            let edit = PianoRollEdit::MoveNote {
                index: 0,
                start,
                octave: 8,
                scale_degree: 2,
            };
            assert!(editor.edit_roll(editor.request, &target, generation, edit, cx));
            assert!(editor.dirty(cx));
        });
    });
    view.run_until_parked();
    item
}

fn stored_start(client: &mut Client, node: &Node) -> f64 {
    let content = sqlite_content(client, &node.id);
    let model = content.model.unwrap();
    assert_eq!(model.node.unwrap().revision, node.revision + 1);
    let draft = model.resource.piano_roll_draft("reread".into()).unwrap();
    let notes = draft.projection().notes;
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].duration, 0.5);
    assert_eq!(notes[0].scale_degree, 2);
    notes[0].start
}

#[gpui::test]
fn explicit_save_and_peer_reload_leave_both_projects_and_the_namesake_alone(
    cx: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, [other, target]) = phrases(&profile);
    let untouched = client.get_item_payload(&other.id).unwrap();
    let original = client.get_item_payload(&target.id).unwrap();
    let before = client.get_snapshot().unwrap();
    let (_a, a, mut first) = open_editor(cx, &profile);
    let (_b, b, mut second) = open_editor(cx, &profile);
    let history = |shell: &Entity<Workbench>, cx: &TestAppContext| {
        cx.read(|cx| {
            let item = &shell.read(cx).library_panels().unwrap().item;
            item.read(cx).project.read(cx).history().unwrap().position()
        })
    };
    let initial = [history(&a, cx), history(&b, cx)];
    let stale = move_note(&b, &mut second, &mut client, &target, 2.5);
    let user = cx.read(|cx| b.read(cx).library_panels().unwrap().user.clone());
    second.update(|window, cx| user.update(cx, |panel, cx| panel.activate(window, cx)));
    second.run_until_parked();
    second.update(|_, cx| user.update(cx, |panel, _| panel.prime_preview_for_test(&target, true)));
    let winner = move_note(&a, &mut first, &mut client, &target, 1.5);
    assert!([history(&a, cx), history(&b, cx)] == initial);
    assert_eq!(client.get_snapshot().unwrap(), before);
    assert_eq!(client.get_item_payload(&target.id).unwrap(), original);
    click(&mut first, "library-save");
    cx.read(|cx| {
        let item = winner.read(cx);
        assert!(!item.busy && !item.dirty(cx), "{:?}", item.notice);
    });
    let (mut reader, saved) = Client::open(&profile, Arc::default()).unwrap();
    assert_eq!(saved.content_revision, before.content_revision + 1);
    assert_eq!(stored_start(&mut reader, &target), 1.5);
    let published = reader.get_item_payload(&target.id).unwrap();

    second.update(|window, _| window.activate_window());
    second.run_until_parked();
    // The peer write retires the old tree receipt immediately, but does
    // not resolve or discard the independent draft in the mounted editor.
    assert!(!cx.read(|cx| user.read(cx).preview_current(&target.id, target.revision)));
    assert!(cx.read(|cx| stale.read(cx).holds(&target.id, cx)));
    click(&mut second, "library-save");
    assert!(!cx.read(|cx| user.read(cx).preview_current(&target.id, target.revision)));
    click(&mut second, "library-item-conflict-cancel");
    let check = |cx: &TestAppContext, pending, start| {
        cx.read(|cx| {
            let item = stale.read(cx);
            assert!(!item.busy);
            assert_eq!(item.has_library_conflict(), pending);
            assert_eq!(item.dirty(cx), pending);
            let roll = item.draft.as_ref().unwrap().roll.as_ref().unwrap();
            assert_eq!(roll.projection().notes[0].start, start);
        });
    };
    check(cx, true, 2.5);
    click(&mut second, "library-resolve-conflict");
    click(&mut second, "library-item-conflict-reload");
    check(cx, false, 1.5);
    assert_eq!(reader.get_snapshot().unwrap(), saved);
    assert_eq!(reader.get_item_payload(&target.id).unwrap(), published);
    assert_eq!(reader.get_node(&other.id).unwrap(), other);
    assert_eq!(reader.get_item_payload(&other.id).unwrap(), untouched);
    assert!([history(&a, cx), history(&b, cx)] == initial);
}

#[gpui::test]
fn save_all_publishes_parked_and_active_notes_to_their_own_rows(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, [first, second]) = phrases(&profile);
    let (_dir, shell, mut view) = open_editor(cx, &profile);
    move_note(&shell, &mut view, &mut client, &first, 1.0);
    move_note(&shell, &mut view, &mut client, &second, 2.0);
    view.dispatch_action(crate::CloseProject);
    view.run_until_parked();
    assert_eq!(
        cx.pending_prompt().unwrap().0,
        "2 Library editors have unsaved changes."
    );
    cx.simulate_prompt_answer("Save All");
    view.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).retired));
    assert_eq!(stored_start(&mut client, &first), 1.0);
    assert_eq!(stored_start(&mut client, &second), 2.0);
}

#[gpui::test]
fn equivalent_duration_keeps_noncanonical_bytes_and_local_redo(cx: &mut TestAppContext) {
    use blue_data::project::ResourceFieldKey::SoundDuration;

    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, [_, node]) = phrases(&profile);
    let canonical = client.get_item_payload(&node.id).unwrap().payload_xml;
    let xml = canonical.replacen("<name>", "\n    <name>", 1);
    assert_ne!(xml, canonical);
    let node = client
        .update_item(&node.id, node.revision, &node.display_name, &xml)
        .unwrap();
    let before = client.get_snapshot().unwrap();
    let (_dir, shell, mut view) = open_editor(cx, &profile);
    let item = move_note(&shell, &mut view, &mut client, &node, 1.5);
    let replay = |view: &mut VisualTestContext, redo| {
        view.update(|_, cx| {
            item.update(cx, |editor, cx| {
                let roll = editor.draft.as_ref().unwrap().roll.as_ref().unwrap();
                let target = roll.target().to_owned();
                let generation = roll.generation();
                assert!(editor.replay_roll(editor.request, &target, generation, redo, cx));
            })
        });
        view.run_until_parked();
    };
    replay(&mut view, false);
    view.update(|window, cx| {
        assert!(!item.read(cx).dirty(cx));
        let draft = item.read(cx).draft.as_ref().unwrap();
        assert_eq!(draft.short_value(SoundDuration, cx).as_deref(), Some("4"));
        let duration = draft
            .short
            .iter()
            .find(|(key, _)| *key == SoundDuration)
            .unwrap()
            .1
            .clone();
        duration.update(cx, |input, cx| input.set_value("4.0", window, cx));
    });
    view.run_until_parked();
    assert!(cx.read(|cx| item.read(cx).dirty(cx)));
    click(&mut view, "library-save");
    cx.read(|cx| {
        let editor = item.read(cx);
        assert!(!editor.busy && !editor.dirty(cx), "{:?}", editor.notice);
        assert_eq!(editor.content.as_ref().unwrap().xml, xml);
        assert_eq!(
            editor
                .draft
                .as_ref()
                .unwrap()
                .short_value(SoundDuration, cx)
                .as_deref(),
            Some("4")
        );
    });
    replay(&mut view, true);
    cx.read(|cx| {
        let editor = item.read(cx);
        assert!(editor.dirty(cx));
        let roll = editor.draft.as_ref().unwrap().roll.as_ref().unwrap();
        assert_eq!(roll.projection().notes[0].start, 1.5);
    });
    assert_eq!(client.get_snapshot().unwrap(), before);
    assert_eq!(client.get_node(&node.id).unwrap(), node);
    assert_eq!(client.get_item_payload(&node.id).unwrap().payload_xml, xml);
}

#[gpui::test]
fn save_all_after_an_unacknowledged_commit_stops_without_writing_again(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, [_, node]) = phrases(&profile);
    let (_dir, shell, mut view) = open_editor(cx, &profile);
    let item = move_note(&shell, &mut view, &mut client, &node, 1.5);
    let xml = cx.read(|cx| {
        let draft = item.read(cx).draft.as_ref().unwrap();
        draft
            .roll
            .as_ref()
            .unwrap()
            .edited_xml(&draft.values(cx))
            .unwrap()
    });
    // Simulate a committed write whose reply never reached this editor.
    let (mut writer, _) = Client::open(&profile, Arc::default()).unwrap();
    let saved = writer
        .update_item(&node.id, node.revision, &node.display_name, &xml)
        .unwrap();
    writer.close().unwrap();
    assert_eq!(saved.revision, node.revision + 1);
    let after_commit = client.get_snapshot().unwrap();
    view.dispatch_action(crate::CloseProject);
    view.run_until_parked();
    assert_eq!(
        cx.pending_prompt().unwrap().0,
        "1 Library editor has unsaved changes."
    );
    cx.simulate_prompt_answer("Save All");
    view.run_until_parked();
    cx.read(|cx| {
        assert!(!shell.read(cx).retired);
        let editor = item.read(cx);
        assert!(!editor.busy && editor.has_library_conflict() && editor.dirty(cx));
        let draft = editor.draft.as_ref().unwrap();
        assert_eq!(
            draft
                .roll
                .as_ref()
                .unwrap()
                .edited_xml(&draft.values(cx))
                .unwrap(),
            xml
        );
    });
    assert_eq!(client.get_snapshot().unwrap(), after_commit);
    assert_eq!(client.get_node(&node.id).unwrap(), saved);
    assert_eq!(client.get_item_payload(&node.id).unwrap().payload_xml, xml);
}

#[gpui::test]
fn independent_score_copy_keeps_the_first_saved_phrase_after_a_second_save(
    cx: &mut TestAppContext,
) {
    use crate::project::Command;
    use blue_data::project::{ProjectOperation, SelectionEdit};

    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, [_, node]) = phrases(&profile);
    let (_dir, shell, mut view) = open_editor(cx, &profile);
    let item = move_note(&shell, &mut view, &mut client, &node, 1.5);
    click(&mut view, "library-save");
    assert_eq!(stored_start(&mut client, &node), 1.5);
    let project = cx.read(|cx| item.read(cx).project.clone());
    // Use the same independent placement command as the Score paste dialog.
    let xml = client.get_item_payload(&node.id).unwrap().payload_xml;
    view.update(|window, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let edit = SelectionEdit::InsertSoundObject {
            xml,
            layer: doc.editable_score_layers()[0].id.clone(),
            start: 8.,
        };
        let operation = ProjectOperation::Selection(doc.selection_patch(edit));
        let command = Command::Operation(Box::new(operation), "Paste Library SoundObject");
        assert!(shell.update(cx, |owner, cx| {
            owner.run_project_command(command, window, cx)
        }));
    });
    view.run_until_parked();
    let snapshot = |cx: &TestAppContext| {
        cx.read(|cx| {
            let history = project.read(cx).history().unwrap();
            let doc = history.document();
            let profiles = [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()];
            for csd in &profiles {
                let event = csd
                    .lines()
                    .filter_map(|line| line.strip_prefix("i1\t"))
                    .find(|fields| {
                        fields
                            .split_whitespace()
                            .next()
                            .and_then(|s| s.parse::<f64>().ok())
                            == Some(9.5)
                    })
                    .expect("independent phrase starts at beat 8 + 1.5");
                let fields = event
                    .split_whitespace()
                    .map(|s| s.parse::<f64>().unwrap())
                    .collect::<Vec<_>>();
                assert_eq!(fields[1], 0.5);
                assert!((fields[2] - 293.66476758).abs() < 1e-6);
                assert_eq!(fields[3..], [0.125, 7.]);
            }
            (
                history.position(),
                doc.project().unwrap().checked_save_xml().unwrap(),
                profiles,
            )
        })
    };
    let (position, xml, profiles) = snapshot(cx);
    let current = client.get_node(&node.id).unwrap();
    move_note(&shell, &mut view, &mut client, &current, 2.5);
    click(&mut view, "library-save");
    assert_eq!(stored_start(&mut client, &current), 2.5);
    let (after, unchanged, generated) = snapshot(cx);
    assert!(after == position);
    assert_eq!(unchanged, xml);
    assert_eq!(generated, profiles);
}

#[gpui::test]
fn restoring_the_old_duration_during_save_stays_pending_until_reload(cx: &mut TestAppContext) {
    use blue_data::project::ResourceFieldKey::SoundDuration;

    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, [node, other]) = phrases(&profile);
    let (_dir, shell, mut view) = open_editor(cx, &profile);
    let item = cx.read(|cx| shell.read(cx).library_panels().unwrap().item.clone());
    let open = |view: &mut VisualTestContext, client: &mut Client, node: &Node| {
        let content = sqlite_content(client, &node.id);
        view.update(|window, cx| {
            window.activate_window();
            assert!(shell.update(cx, |owner, cx| owner.present_item(content, window, cx)));
        });
        view.run_until_parked();
    };
    open(&mut view, &mut client, &node);
    view.update(|window, cx| {
        let duration = item
            .read(cx)
            .draft
            .as_ref()
            .unwrap()
            .short
            .iter()
            .find(|(key, _)| *key == SoundDuration)
            .unwrap()
            .1
            .clone();
        duration.update(cx, |input, cx| input.set_value("6", window, cx));
        item.update(cx, |editor, cx| editor.save(window, cx));
        assert!(item.read(cx).busy);
        // Queue the final field change before the foreground can accept the reply.
        duration.update(cx, |input, cx| input.set_value("4", window, cx));
        // The saved value is changing, even though the buffer matches its old baseline.
        assert!(item.read(cx).holds(&node.id, cx));
    });
    view.run_until_parked();
    let saved = client.get_node(&node.id).unwrap();
    assert_eq!(saved.revision, node.revision + 1);
    let check = |cx: &TestAppContext, pending: bool, expected: &str| {
        cx.read(|cx| {
            let editor = item.read(cx);
            assert!(!editor.busy);
            assert_eq!(editor.has_library_conflict(), pending);
            assert_eq!(editor.dirty(cx), pending);
            assert_eq!(editor.holds(&node.id, cx), pending);
            assert_eq!(shell.read(cx).library_pending(cx), pending);
            let draft = editor.draft.as_ref().unwrap();
            assert_eq!(
                draft.short_value(SoundDuration, cx).as_deref(),
                Some(expected)
            );
        });
    };
    check(cx, true, "4");
    open(&mut view, &mut client, &other);
    assert!(cx.read(|cx| item.read(cx).holds(&node.id, cx)));
    open(&mut view, &mut client, &saved);
    check(cx, true, "4");
    view.dispatch_action(crate::CloseProject);
    view.run_until_parked();
    assert_eq!(
        cx.pending_prompt().unwrap().0,
        "1 Library editor has unsaved changes."
    );
    cx.simulate_prompt_answer("Save All");
    view.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).retired));
    check(cx, true, "4");
    click(&mut view, "library-resolve-conflict");
    click(&mut view, "library-item-conflict-reload");
    check(cx, false, "6");
    assert_eq!(client.get_node(&node.id).unwrap(), saved);
}

// Move the panel after SQLite commits the write but before
// GPUI can deliver its reply. The new mount retains the same resource.
#[gpui::test]
fn floating_while_library_save_completes_keeps_the_same_submission(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, [node, _]) = phrases(&profile);
    let (_dir, shell, mut view) = open_editor(cx, &profile);
    let item = move_note(&shell, &mut view, &mut client, &node, 1.5);
    let panel = cx.read(|cx| shell.read(cx).library_panels().unwrap().item_id);
    let gate = crate::workbench::libraries::ReplyGate::default();
    let request = view.update(|window, cx| {
        item.update(cx, |editor, cx| {
            editor.save_gate = Some(gate.clone());
            editor.save(window, cx);
            editor.request
        })
    });
    gate.verify_ui_progress(cx);
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| owner.float_panels(panel, false, window, cx));
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert!(item.read(cx).busy);
        assert_ne!(item.read(cx).request, request);
    });
    gate.release();
    view.run_until_parked();
    assert_eq!(stored_start(&mut client, &node), 1.5);
    cx.read(|cx| {
        let host = shell.read(cx).frames.host(panel).unwrap().0;
        let editor = item.read(cx);
        assert_eq!(editor.draft.as_ref().unwrap().host, host);
        assert!(
            !editor.busy && !editor.has_library_conflict() && !editor.dirty(cx),
            "{:?}",
            editor.notice
        );
        assert!(!shell.read(cx).library_pending(cx));
    });
}

#[gpui::test]
fn equivalent_library_save_cannot_conflict_with_a_later_scalar_edit(cx: &mut TestAppContext) {
    use blue_data::project::ResourceFieldKey::SoundDuration;

    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, [node, _]) = phrases(&profile);
    let before = client.get_item_payload(&node.id).unwrap();
    let (_dir, shell, mut view) = open_editor(cx, &profile);
    let content = sqlite_content(&mut client, &node.id);
    let item = view.update(|window, cx| {
        window.activate_window();
        assert!(shell.update(cx, |s, cx| s.present_item(content, window, cx)));
        let item = shell.read(cx).library_panels().unwrap().item.clone();
        let duration = item
            .read(cx)
            .draft
            .as_ref()
            .unwrap()
            .short
            .iter()
            .find(|(key, _)| *key == SoundDuration)
            .unwrap()
            .1
            .clone();
        duration.update(cx, |input, cx| input.set_value("4.0", window, cx));
        item.update(cx, |editor, cx| editor.save(window, cx));
        assert!(item.read(cx).busy);
        duration.update(cx, |input, cx| input.set_value("7", window, cx));
        item
    });
    view.run_until_parked();
    assert_eq!(client.get_item_payload(&node.id).unwrap(), before);
    cx.read(|cx| {
        let editor = item.read(cx);
        assert!(
            !editor.busy && !editor.has_library_conflict() && editor.dirty(cx),
            "{:?}",
            editor.notice
        );
        assert_eq!(
            editor
                .draft
                .as_ref()
                .unwrap()
                .short_value(SoundDuration, cx)
                .as_deref(),
            Some("7")
        );
    });
    click(&mut view, "library-save");
    assert_eq!(
        client.get_node(&node.id).unwrap().revision,
        node.revision + 1
    );
}
