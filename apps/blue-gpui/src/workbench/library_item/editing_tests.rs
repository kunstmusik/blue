use super::{Content, Item, Origin, draft::Model};
use crate::test_support;
use blue_data::project::{ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml};
use blue_host::libraries::{LibraryType, Node};
use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext};
use std::sync::Arc;

const XML: &str = "<udo><opcodeName>Audible</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes><codeBody>ain xin\nxout ain</codeBody><comments>original</comments></udo>";

fn content(node: Node) -> Content {
    let resource = read_resource_xml(
        XML,
        &ResourceSource {
            kind: ResourceKind::Udo,
            origin: ResourceOrigin::Library,
            label: node.display_name.clone(),
            id_prefix: "library".into(),
        },
    )
    .value
    .unwrap();
    Content {
        origin: Origin::User {
            id: node.id.clone(),
            revision: node.revision,
        },
        preview: resource.preview(),
        breadcrumb: format!("User Library / {}", node.display_name),
        model: Some(Model {
            node: Some(node),
            resource: Arc::new(resource),
        }),
        xml: XML.into(),
        warning: None,
    }
}

fn comments(item: &Entity<Item>, view: &mut VisualTestContext, text: &'static str) {
    view.update(|window, cx| {
        let draft = item.read(cx).draft.as_ref().unwrap();
        let input = draft
            .long
            .iter()
            .find(|(k, _)| *k == blue_data::project::ResourceFieldKey::Comments)
            .unwrap()
            .1
            .clone();
        input.update(cx, |e, cx| e.set_value(text, window, cx));
    });
    view.run_until_parked();
}

fn click_conflict_control(view: &mut VisualTestContext, selector: &'static str) {
    let center = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
        .center();
    view.simulate_click(center, gpui::Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn library_conflict_cancel_failed_reload_and_stale_callback_preserve_the_draft(
    cx: &mut TestAppContext,
) {
    use blue_host::libraries::{Profile, Runtime};

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path();
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let first = super::tests::user_node();
    let item = view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            let panels = owner.library_panels().unwrap();
            panels.user.update(cx, |user, _| {
                user.use_disposable(
                    Runtime {
                        node: path.join("missing-node"),
                        helper: path.join("missing-helper"),
                    },
                    Profile::at(path, path).unwrap(),
                );
            });
            owner.present_item(content(first.clone()), window, cx);
            panels.item.clone()
        })
    });
    view.run_until_parked();
    comments(&item, &mut view, "keep this unsaved conflict draft");
    let ticket = view.update(|window, cx| {
        item.update(cx, |editor, cx| {
            editor.note_library_conflict(window, cx, true);
            editor.request
        })
    });
    view.run_until_parked();
    assert!(view.debug_bounds("library-item-conflict-dialog").is_some());

    click_conflict_control(&mut view, "library-item-conflict-cancel");
    cx.read(|cx| {
        assert!(item.read(cx).has_library_conflict());
        assert!(item.read(cx).dirty(cx));
    });
    assert!(view.debug_bounds("library-item-conflict-dialog").is_none());

    click_conflict_control(&mut view, "library-resolve-conflict");
    view.update(|window, cx| {
        item.update(cx, |editor, cx| {
            editor.respond_to_conflict(ticket, true, window, cx);
            assert!(!editor.busy);
        });
    });
    assert!(view.debug_bounds("library-item-conflict-dialog").is_some());
    click_conflict_control(&mut view, "library-item-conflict-reload");
    cx.read(|cx| {
        let editor = item.read(cx);
        assert!(!editor.busy);
        assert!(editor.has_library_conflict());
        assert!(editor.reload_failed, "{:?}", editor.notice);
        assert_eq!(editor.content.as_ref().unwrap().xml, XML);
        assert!(
            editor
                .draft
                .as_ref()
                .unwrap()
                .values(cx)
                .iter()
                .any(|(_, value)| value == "keep this unsaved conflict draft")
        );
    });

    click_conflict_control(&mut view, "library-resolve-conflict");
    let dismissed = cx.read(|cx| item.read(cx).request);
    let mut other = first.clone();
    other.id = "another-item".into();
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.present_item(content(other), window, cx);
        });
    });
    view.run_until_parked();
    view.update(|window, cx| {
        item.update(cx, |editor, cx| {
            editor.respond_to_conflict(dismissed, true, window, cx);
            assert!(!editor.busy);
            assert!(!editor.has_library_conflict());
            assert_eq!(
                editor.content.as_ref().unwrap().user_id(),
                Some("another-item")
            );
            assert_eq!(editor.parked.len(), 1);
            assert_eq!(editor.parked[0].content.user_id(), Some(first.id.as_str()));
        });
    });
    assert!(view.debug_bounds("library-item-conflict-dialog").is_none());
}

#[gpui::test]
fn library_retains_dirty_drafts_by_id_and_vetoes_close_until_reverted(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let first = super::tests::user_node();
    let mut other = first.clone();
    other.id = "second".into();
    let item = cx.read(|cx| shell.read(cx).library_panels().unwrap().item.clone());
    let pick = |view: &mut VisualTestContext, node: Node| {
        view.update(|window, cx| {
            shell.update(cx, |owner, cx| {
                owner.present_item(content(node), window, cx)
            })
        });
        view.run_until_parked();
    };
    pick(&mut view, first.clone());
    comments(&item, &mut view, "first draft\tkeeps whitespace\n");
    pick(&mut view, other);
    comments(&item, &mut view, "second draft");
    pick(&mut view, first);
    cx.read(|cx| {
        let editor = item.read(cx);
        assert_eq!(editor.parked.len(), 1);
        assert!(
            editor
                .draft
                .as_ref()
                .unwrap()
                .values(cx)
                .iter()
                .any(|(_, v)| v == "first draft\tkeeps whitespace\n")
        );
    });
    for still_dirty in [true, false] {
        view.update(|window, cx| {
            assert!(!shell.update(cx, |owner, cx| owner.should_close(window, cx)));
            item.update(cx, |editor, cx| editor.revert(window, cx));
            assert_eq!(shell.read(cx).library_pending(cx), still_dirty);
        });
        view.run_until_parked();
    }
    cx.read(|cx| {
        let crate::workbench::Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        assert!(!p.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
#[ignore = "uses the built Node helper on one disposable profile shared by two workbenches"]
fn library_sqlite_two_windows_save_and_reject_stale_draft(cx: &mut TestAppContext) {
    use blue_host::libraries::{Client, Profile, Runtime};
    let dir = tempfile::tempdir().unwrap();
    let runtime = Runtime::discover().unwrap();
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, _) = Client::open(
        &runtime,
        &profile,
        std::time::Duration::from_secs(15),
        Arc::default(),
    )
    .unwrap();
    let root = client.get_root(LibraryType::Udo).unwrap();
    let node = client
        .create_item(LibraryType::Udo, &root.id, "Alias", XML)
        .unwrap();
    let (_d1, a, mut first) = test_support::open_score(cx, test_support::SINE, true);
    let (_d2, b, mut second) = test_support::open_score(cx, test_support::SINE, true);
    let (_d3, c, mut third) = test_support::open_score(cx, test_support::SINE, true);
    for (shell, view, text, stale) in [
        (&a, &mut first, "winner", false),
        (&b, &mut second, "retained", true),
        (&c, &mut third, "edited again", true),
    ] {
        let editor = view.update(|window, cx| {
            shell.update(cx, |owner, cx| {
                let panels = owner.library_panels().unwrap();
                panels.user.update(cx, |u, _| {
                    u.use_disposable(runtime.clone(), profile.clone())
                });
                owner.present_item(content(node.clone()), window, cx);
                panels.item.clone()
            })
        });
        view.run_until_parked();
        comments(&editor, view, text);
        view.update(|window, cx| editor.update(cx, |item, cx| item.save(window, cx)));
        view.run_until_parked();
        cx.read(|cx| {
            let item = editor.read(cx);
            assert!(!item.busy);
            assert_eq!(item.dirty(cx), stale, "{:?}", item.notice);
            if stale {
                assert!(
                    item.notice
                        .as_deref()
                        .unwrap()
                        .to_lowercase()
                        .contains("revision")
                );
                assert!(
                    item.draft
                        .as_ref()
                        .unwrap()
                        .values(cx)
                        .iter()
                        .any(|(_, v)| v == text)
                );
            }
        });
        assert!(
            client
                .get_item_payload(&node.id)
                .unwrap()
                .payload_xml
                .contains("winner")
        );
        let after = client.get_node(&node.id).unwrap();
        assert_eq!(after.display_name, "Alias");
        assert_eq!(after.revision, node.revision + 1);
        if stale {
            assert!(view.debug_bounds("library-item-conflict-dialog").is_some());
            click_conflict_control(view, "library-item-conflict-cancel");
            assert!(cx.read(|cx| editor.read(cx).dirty(cx)));
            assert!(
                client
                    .get_item_payload(&node.id)
                    .unwrap()
                    .payload_xml
                    .contains("winner")
            );
            if text == "edited again" {
                comments(&editor, view, "original");
                assert!(!cx.read(|cx| editor.read(cx).dirty(cx)));
            }
            click_conflict_control(view, "library-resolve-conflict");
            click_conflict_control(view, "library-item-conflict-reload");
            cx.read(|cx| {
                let item = editor.read(cx);
                assert!(!item.dirty(cx), "{:?}", item.notice);
                assert!(item.content.as_ref().unwrap().xml.contains("winner"));
                assert_eq!(
                    item.content
                        .as_ref()
                        .unwrap()
                        .model
                        .as_ref()
                        .unwrap()
                        .node
                        .as_ref()
                        .unwrap()
                        .revision,
                    after.revision
                );
            });
        }
    }
}

#[gpui::test]
fn library_composition_blocks_float_and_revert(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.present_item(content(super::tests::user_node()), window, cx)
        })
    });
    view.run_until_parked();
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            let panels = owner.library_panels().unwrap();
            let id = panels.item_id;
            let item = panels.item.clone();
            let field = item.read(cx).draft.as_ref().unwrap().long[0].1.clone();
            field.update(cx, |editor, cx| {
                editor.focus(window, cx);
                editor.replace_and_mark_text_in_range(None, "五", None, window, cx);
            });
            assert!(owner.library_composing(cx));
            owner.float_panels(id, false, window, cx);
            assert!(!owner.frames.pending());
            item.update(cx, |item, cx| item.revert(window, cx));
            assert!(owner.library_composing(cx));
            field.update(cx, |editor, cx| editor.unmark_text(window, cx));
            assert!(!owner.library_composing(cx));
        })
    });
}

#[gpui::test]
fn library_definition_save_uses_project_history_and_scope(cx: &mut TestAppContext) {
    use crate::workbench::Playback;
    let xml=test_support::SINE.replacen("<score>",r#"<soundObjectLibrary>
    <soundObject type="GenericScore" objRefId="shared"><name>Row</name><score>i1 0 1 440 0.1</score></soundObject>
    </soundObjectLibrary><score>"#,1);
    let (_dir, shell, mut view) = test_support::open_score(cx, &xml, true);
    view.simulate_keystrokes("f4");
    view.run_until_parked();
    let row = view.debug_bounds("project-sound-object-0").unwrap();
    view.simulate_click(row.center(), gpui::Modifiers::default());
    view.run_until_parked();
    let (project, item) = cx.read(|cx| {
        let owner = shell.read(cx);
        let Playback::Project(project) = &owner.playback else {
            panic!()
        };
        (
            project.clone(),
            owner.library_panels().unwrap().item.clone(),
        )
    });
    let edit = |view: &mut VisualTestContext, value: &'static str| {
        view.update(|window, cx| {
            let input = item.read(cx).draft.as_ref().unwrap().long[0].1.clone();
            input.update(cx, |e, cx| e.set_value(value, window, cx));
        });
        view.run_until_parked();
    };
    edit(&mut view, "i1 0 1 660 0.1");
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.present_item(content(super::tests::user_node()), window, cx)
        })
    });
    view.run_until_parked();
    assert_eq!(cx.read(|cx| item.read(cx).parked.len()), 1);
    view.update(|w, cx| item.update(cx, |i, cx| i.next_draft(w, cx)));
    view.run_until_parked();
    view.update(|w, cx| item.update(cx, |i, cx| i.save(w, cx)));
    view.run_until_parked();
    let check = |cx: &TestAppContext, frequency: &str, dirty: bool| {
        cx.read(|cx| {
            let h = project.read(cx).history().unwrap();
            assert_eq!(h.dirty(), dirty);
            assert!(
                h.document()
                    .project_sound_object_xml("shared")
                    .unwrap()
                    .contains(frequency)
            );
            assert!(
                item.read(cx)
                    .content
                    .as_ref()
                    .unwrap()
                    .xml
                    .contains(frequency)
            );
        })
    };
    check(cx, "660", true);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    check(cx, "440", false);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    check(cx, "660", true);
    edit(&mut view, "i1 0 1 880 0.1");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    view.update(|w, cx| item.update(cx, |i, cx| i.save(w, cx)));
    view.run_until_parked();
    assert!(cx.read(|cx| item.read(cx).dirty(cx) && item.read(cx).notice.is_some()));
    view.update(|w, cx| item.update(cx, |i, cx| i.revert(w, cx)));
    view.run_until_parked();
    check(cx, "440", false);
}
