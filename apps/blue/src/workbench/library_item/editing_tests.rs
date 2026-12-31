use super::{Content, Item, Origin, draft::Model};
use crate::test_support;
use blue_data::project::{ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml};
use blue_host::libraries::{LibraryType, Node};
use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext};
use std::sync::Arc;

const XML: &str = "<udo><opcodeName>Audible</opcodeName><outTypes>a</outTypes><inTypes>a</inTypes><codeBody>ain xin\nxout ain</codeBody><comments>original</comments></udo>";

fn content(node: Node) -> Content {
    fixture_content(node, ResourceKind::Udo, XML)
}

fn fixture_content(node: Node, kind: ResourceKind, xml: &str) -> Content {
    let resource = read_resource_xml(
        xml,
        &ResourceSource {
            kind,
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
        xml: xml.into(),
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

fn float_item(
    shell: &Entity<crate::workbench::Workbench>,
    view: &mut VisualTestContext,
    cx: &mut TestAppContext,
) -> VisualTestContext {
    let panel = cx.read(|cx| shell.read(cx).library_panels().unwrap().item_id);
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| owner.float_panels(panel, false, window, cx))
    });
    view.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    child
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let center = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
        .center();
    view.simulate_click(center, gpui::Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn library_udo_style_and_completion_follow_the_detached_draft(cx: &mut TestAppContext) {
    use blue_data::project::{
        ProjectOpcodeStyle::{Classic, Modern},
        ResourceFieldKey as Key,
    };
    use gpui::component::input::Position;

    let project = include_str!("../../../../../rust/fixtures/project-udos.blue");
    let (_dir, shell, mut view) = test_support::open_score(cx, project, true);
    let library_node = super::tests::user_node();
    let item = view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.present_item(content(library_node.clone()), window, cx);
            owner.library_panels().unwrap().item.clone()
        })
    });
    view.run_until_parked();

    view.update(|window, cx| {
        let name = item.read(cx).draft.as_ref().unwrap().short[0].1.clone();
        name.update(cx, |input, cx| input.set_value("AudibleDraft", window, cx));
    });
    comments(&item, &mut view, "pending notes\t\n");
    click(&mut view, "library-udo-style");
    click(&mut view, "library-udo-modern");
    cx.read(|cx| {
        let editor = item.read(cx);
        let draft = editor.draft.as_ref().unwrap();
        assert_eq!(draft.udo_style, Some(Modern));
        assert!(draft.dirty(cx));
        assert!(draft.values(cx).contains(&(Key::Code, "xout ain".into())));
        assert!(draft.values(cx).contains(&(Key::UdoInputs, "ain".into())));
        assert!(
            draft
                .values(cx)
                .contains(&(Key::Comments, "pending notes\t\n".into()))
        );
        assert_eq!(editor.content.as_ref().unwrap().xml, XML);
    });
    let code = cx.read(|cx| item.read(cx).draft.as_ref().unwrap().long[0].1.clone());
    view.update(|window, cx| {
        code.update(cx, |editor, cx| {
            editor.set_value("A", window, cx);
            editor.focus(window, cx);
            editor.set_cursor_position(Position::new(0, 1), window, cx);
        });
    });
    view.simulate_keystrokes("ctrl-space");
    view.run_until_parked();
    cx.read(|cx| {
        let menu = code.read(cx).completion_menu_state();
        assert!(menu.open);
        assert_eq!(menu.items[0].label, "AudibleDraft");
        assert_eq!(menu.items[0].detail.as_deref(), Some("a → a · Code UDO"));
        assert!(
            menu.items
                .iter()
                .skip(1)
                .all(|item| item.label != "AudibleDraft")
        );
    });
    view.simulate_keystrokes("escape");
    view.run_until_parked();

    // A modern UDO with another xin statement cannot be converted safely.
    view.update(|window, cx| {
        code.update(cx, |editor, cx| {
            editor.set_value("ain xin\nxout ain", window, cx)
        });
    });
    view.run_until_parked();
    let pending = cx.read(|cx| item.read(cx).draft.as_ref().unwrap().values(cx));
    click(&mut view, "library-udo-style");
    click(&mut view, "library-udo-classic");
    cx.read(|cx| {
        let editor = item.read(cx);
        let draft = editor.draft.as_ref().unwrap();
        assert_eq!(draft.udo_style, Some(Modern));
        assert_eq!(draft.values(cx), pending);
        assert_eq!(draft.long[0].1, code);
        assert!(editor.notice.as_ref().unwrap().contains("xin"));
    });

    view.update(|window, cx| {
        code.update(cx, |editor, cx| editor.set_value("xout ain", window, cx));
    });
    view.run_until_parked();
    click(&mut view, "library-udo-style");
    click(&mut view, "library-udo-classic");
    cx.read(|cx| {
        assert_eq!(
            item.read(cx).draft.as_ref().unwrap().udo_style,
            Some(Classic)
        )
    });
    click(&mut view, "library-udo-style");
    click(&mut view, "library-udo-modern");

    let mut other = library_node.clone();
    other.id = "second-udo".into();
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.present_item(content(other), window, cx)
        });
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            item.read(cx).draft.as_ref().unwrap().udo_style,
            Some(Classic)
        )
    });
    click(&mut view, "library-next-draft");
    cx.read(|cx| {
        assert_eq!(
            item.read(cx).draft.as_ref().unwrap().udo_style,
            Some(Modern)
        )
    });
    click(&mut view, "library-revert");
    cx.read(|cx| {
        let editor = item.read(cx);
        assert!(!editor.dirty(cx));
        assert_eq!(editor.draft.as_ref().unwrap().udo_style, Some(Classic));
        let crate::workbench::Playback::Project(project) = &shell.read(cx).playback else {
            panic!("missing project");
        };
        let history = project.read(cx).history().unwrap();
        assert!(!history.dirty());
        assert_eq!(history.document().revision(), 0);
    });
}

#[gpui::test]
fn library_conflict_cancel_failed_reload_and_stale_callback_preserve_the_draft(
    cx: &mut TestAppContext,
) {
    use blue_host::libraries::Profile;

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path();
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let first = super::tests::user_node();
    let item = view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            let panels = owner.library_panels().unwrap();
            panels.user.update(cx, |user, _| {
                user.use_disposable(Profile::at(path, path).unwrap());
            });
            owner.present_item(content(first.clone()), window, cx);
            panels.item.clone()
        })
    });
    view.run_until_parked();
    comments(&item, &mut view, "keep this unsaved conflict draft");
    let ticket = view.update(|window, cx| {
        item.update(cx, |editor, cx| {
            editor.note_library_conflict(
                super::publish::ConflictKind::StaleRevision,
                window,
                cx,
                true,
            );
            editor.request
        })
    });
    view.run_until_parked();
    crate::style::probe::Probe::assert_named_dialog(&mut view, "Library item changed");
    let body = view.debug_bounds("library-item-conflict-dialog").unwrap();
    let frame = view.debug_bounds("dialog-0").unwrap();
    assert!(body.top() >= frame.top() + gpui::px(44.));
    click(&mut view, "library-item-conflict-cancel");
    cx.read(|cx| {
        assert!(item.read(cx).has_library_conflict());
        assert!(item.read(cx).dirty(cx));
    });
    assert!(view.debug_bounds("library-item-conflict-dialog").is_none());

    click(&mut view, "library-resolve-conflict");
    view.update(|window, cx| {
        item.update(cx, |editor, cx| {
            editor.respond_to_conflict(ticket, true, window, cx);
            assert!(!editor.busy);
        });
    });
    assert!(view.debug_bounds("library-item-conflict-dialog").is_some());
    click(&mut view, "library-item-conflict-reload");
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

    click(&mut view, "library-resolve-conflict");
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
fn library_retains_dirty_drafts_on_cancel_and_stale_discard(cx: &mut TestAppContext) {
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
    for answer in ["Cancel", "Discard"] {
        view.dispatch_action(crate::CloseWindow);
        view.run_until_parked();
        assert_eq!(
            cx.pending_prompt().unwrap().0,
            "2 Library editors have unsaved changes."
        );
        if answer == "Discard" {
            comments(&item, &mut view, "changed while deciding");
        }
        cx.simulate_prompt_answer(answer);
        view.run_until_parked();
        assert!(cx.read(|cx| shell.read(cx).library_pending(cx)));
        assert_eq!(cx.read(|cx| item.read(cx).parked.len()), 1);
    }
    view.update(|window, cx| {
        item.update(cx, |editor, cx| editor.revert(window, cx));
        item.update(cx, |editor, cx| editor.next_draft(window, cx));
        item.update(cx, |editor, cx| editor.revert(window, cx));
        assert!(!shell.read(cx).library_pending(cx));
    });
    cx.read(|cx| {
        let crate::workbench::Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        assert!(!p.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn library_sqlite_two_windows_save_and_reject_stale_draft(cx: &mut TestAppContext) {
    use blue_host::libraries::{Client, Profile};
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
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
                panels
                    .user
                    .update(cx, |u, _| u.use_disposable(profile.clone()));
                owner.present_item(content(node.clone()), window, cx);
                panels.item.clone()
            })
        });
        view.run_until_parked();
        comments(&editor, view, text);
        if !stale {
            click(view, "library-udo-style");
            click(view, "library-udo-modern");
        }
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
        let xml = client.get_item_payload(&node.id).unwrap().payload_xml;
        assert!(xml.contains("winner"));
        assert!(xml.contains("<style>MODERN</style>"));
        assert!(xml.contains("<inputArguments>ain</inputArguments>"));
        let after = client.get_node(&node.id).unwrap();
        assert_eq!(after.display_name, "Alias");
        assert_eq!(after.revision, node.revision + 1);
        if stale {
            assert!(view.debug_bounds("library-item-conflict-dialog").is_some());
            click(view, "library-item-conflict-cancel");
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
            click(view, "library-resolve-conflict");
            click(view, "library-item-conflict-reload");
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

#[gpui::test]
fn library_script_drafts_keep_identity_content_and_project_state_independent(
    cx: &mut TestAppContext,
) {
    use blue_data::project::ResourceFieldKey as Key;

    const SCRIPT: &str = r#"<soundObject type="blue.soundObject.PythonObject" onLoadProcessable="false">
      <name>Same Name</name><pythonCode>original</pythonCode></soundObject>"#;
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let mut first = super::tests::user_node();
    first.library_type = LibraryType::SoundObject;
    first.display_name = "Same Name".into();
    let mut second = first.clone();
    second.id = "second-script".into();
    let item = cx.read(|cx| shell.read(cx).library_panels().unwrap().item.clone());
    let select = |view: &mut VisualTestContext, node: Node| {
        view.update(|window, cx| {
            shell.update(cx, |owner, cx| {
                owner.present_item(
                    fixture_content(node, ResourceKind::SoundObject, SCRIPT),
                    window,
                    cx,
                )
            });
        });
        view.run_until_parked();
    };
    let type_into =
        |view: &mut VisualTestContext, contents: &str, duration: &str, process_on_load: bool| {
            view.update(|window, cx| {
                let (code, field) = item.update(cx, |item, _| {
                    let draft = item.draft.as_mut().unwrap();
                    draft.process_on_load = Some(process_on_load);
                    (
                        draft
                            .long
                            .iter()
                            .find(|(key, _)| *key == Key::Code)
                            .unwrap()
                            .1
                            .clone(),
                        draft
                            .short
                            .iter()
                            .find(|(key, _)| *key == Key::SoundDuration)
                            .unwrap()
                            .1
                            .clone(),
                    )
                });
                assert_eq!(code.read(cx).language_name().as_ref(), "python");
                code.update(cx, |editor, cx| editor.set_value(contents, window, cx));
                field.update(cx, |editor, cx| editor.set_value(duration, window, cx));
            });
            view.run_until_parked();
        };
    let check = |view: &mut VisualTestContext,
                 node: &Node,
                 contents: &str,
                 duration: &str,
                 process_on_load: bool| {
        view.update(|_, cx| {
            let item = item.read(cx);
            assert_eq!(
                item.content.as_ref().unwrap().user_id(),
                Some(node.id.as_str())
            );
            let draft = item.draft.as_ref().unwrap();
            let values = draft.values(cx);
            assert!(values.contains(&(Key::Code, contents.into())));
            assert!(values.contains(&(Key::SoundDuration, duration.into())));
            assert_eq!(draft.process_on_load, Some(process_on_load));
            item.content
                .as_ref()
                .unwrap()
                .model
                .as_ref()
                .unwrap()
                .resource
                .edited_xml(&values)
        })
    };
    select(&mut view, first.clone());
    // Hidden Repeat Point text cannot invalidate or silently change a Scale save.
    view.update(|window, cx| {
        for value in ["0.5", "invalid"] {
            for (key, text) in [
                (Key::SoundBehavior, "Repeat"),
                (Key::SoundRepeat, value),
                (Key::SoundBehavior, "Scale"),
            ] {
                let input = item
                    .read(cx)
                    .draft
                    .as_ref()
                    .unwrap()
                    .short
                    .iter()
                    .find(|(k, _)| *k == key)
                    .unwrap()
                    .1
                    .clone();
                input.update(cx, |field, cx| field.set_value(text, window, cx));
            }
            let values = item.read(cx).draft.as_ref().unwrap().values(cx);
            assert!(!values.iter().any(|(k, _)| *k == Key::SoundRepeat));
        }
    });
    type_into(&mut view, "first <draft>\n", "2.5", true);
    select(&mut view, second.clone());
    type_into(&mut view, "second draft", "-1", false);
    assert!(check(&mut view, &second, "second draft", "-1", false).is_err());

    select(&mut view, first.clone());
    let first_xml = check(&mut view, &first, "first <draft>\n", "2.5", true).unwrap();
    assert!(first_xml.contains("onLoadProcessable=\"true\""));
    assert!(first_xml.contains("first &lt;draft&gt;\n"));
    assert!(view.debug_bounds("library-editor-duration").is_some());

    select(&mut view, second.clone());
    assert!(check(&mut view, &second, "second draft", "-1", false).is_err());
    view.update(|window, cx| item.update(cx, |item, cx| item.revert(window, cx)));
    view.run_until_parked();
    assert!(check(&mut view, &second, "original", "4", false).is_ok());

    select(&mut view, first.clone());
    assert_eq!(
        check(&mut view, &first, "first <draft>\n", "2.5", true).unwrap(),
        first_xml
    );
    cx.read(|cx| {
        let crate::workbench::Playback::Project(project) = &shell.read(cx).playback else {
            panic!("missing project");
        };
        assert!(!project.read(cx).history().unwrap().dirty());
    });
}

#[gpui::test]
fn blue_x7_library_item_restores_draft_by_identity(cx: &mut TestAppContext) {
    use blue_data::project::{
        ArrangementEdit, ProjectDocument, ProjectOperation, ResourceFieldKey,
    };

    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(test_support::SINE, "voice.blue", "voice").ok);
    let add = doc.arrangement_patch(ArrangementEdit::AddBlueX7 {});
    doc.submit(ProjectOperation::Arrangement(add)).unwrap();
    let voice = doc
        .instrument_targets()
        .into_iter()
        .find(|target| target.kind == "blue.orchestra.BlueX7")
        .unwrap();
    let source = doc.copy_library_instrument(&voice.id).unwrap();
    let xml = source.xml();
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let mut a = super::tests::user_node();
    a.library_type = LibraryType::Instrument;
    a.display_name = "Same voice".into();
    let mut b = a.clone();
    b.id = "another-voice".into();
    let select = |view: &mut VisualTestContext, node: Node| {
        let item = view.update(|window, cx| {
            shell.update(cx, |owner, cx| {
                owner.present_item(
                    fixture_content(node, ResourceKind::Instrument, xml),
                    window,
                    cx,
                );
                owner.library_panels().unwrap().item.clone()
            })
        });
        view.run_until_parked();
        item
    };
    let first = select(&mut view, a.clone());
    comments(&first, &mut view, "Independent voice notes");
    assert!(cx.read(|cx| first.read(cx).dirty(cx)));
    let second = select(&mut view, b);
    assert!(!cx.read(|cx| second.read(cx).dirty(cx)));
    let restored = select(&mut view, a);
    let edited = cx.read(|cx| {
        let item = restored.read(cx);
        assert!(item.dirty(cx));
        let draft = item.draft.as_ref().unwrap();
        let values = draft.values(cx);
        assert!(values.contains(&(ResourceFieldKey::Comments, "Independent voice notes".into())));
        item.content
            .as_ref()
            .unwrap()
            .model
            .as_ref()
            .unwrap()
            .resource
            .edited_xml(&values)
            .unwrap()
    });
    assert_eq!(
        edited,
        xml.replace(
            "<comment></comment>",
            "<comment>Independent voice notes</comment>"
        )
    );
    assert_eq!(doc.copy_library_instrument(&voice.id).unwrap().xml(), xml);
}

mod blue_x7;
mod knobs;
mod private_opcodes;
mod score_test;
mod sqlite_roll;

fn sqlite_content(client: &mut blue_host::libraries::Client, id: &str) -> Content {
    use std::{
        future::Future,
        task::{Context, Poll, Waker},
    };

    let event = super::Preview {
        node: client.get_node(id).unwrap(),
        payload: client.get_item_payload(id).unwrap(),
        breadcrumb: vec![],
    };
    let mut future = std::pin::pin!(super::user_content(&event));
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(content) => content,
        Poll::Pending => panic!("library content unexpectedly yielded"),
    }
}

fn blue_x7_xml() -> String {
    use blue_data::project::{ArrangementEdit, ProjectDocument, ProjectOperation};
    let mut project = ProjectDocument::default();
    assert!(project.load_xml(test_support::SINE, "source", "source").ok);
    let edit =
        ProjectOperation::Arrangement(project.arrangement_patch(ArrangementEdit::AddBlueX7 {}));
    project.submit(edit).unwrap().unwrap();
    let id = project
        .instrument_targets()
        .into_iter()
        .find(|v| v.kind == "blue.orchestra.BlueX7")
        .unwrap()
        .id;
    project
        .copy_library_instrument(&id)
        .unwrap()
        .xml()
        .to_string()
}

#[gpui::test]
fn blue_x7_library_sqlite_save_and_reopen_preserves_other_voice(cx: &mut TestAppContext) {
    use blue_data::project::ResourceFieldKey;
    use blue_host::libraries::{Client, Profile};
    let xml = blue_x7_xml();
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
    let root = client.get_root(LibraryType::Instrument).unwrap();
    let first = client
        .create_item(LibraryType::Instrument, &root.id, "Same", &xml)
        .unwrap();
    let other = client
        .create_item(LibraryType::Instrument, &root.id, "Same", &xml)
        .unwrap();
    let other_before = client.get_item_payload(&other.id).unwrap().payload_xml;
    let original = sqlite_content(&mut client, &first.id);
    assert!(original.model.is_some(), "{:?}", original.warning);
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let item = view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            let panels = owner.library_panels().unwrap();
            panels
                .user
                .update(cx, |user, _| user.use_disposable(profile.clone()));
            owner.present_item(original, window, cx);
            panels.item.clone()
        })
    });
    view.run_until_parked();
    comments(&item, &mut view, "Library voice notes");
    view.update(|window, cx| item.update(cx, |item, cx| item.save(window, cx)));
    view.run_until_parked();
    cx.read(|cx| assert!(!item.read(cx).dirty(cx), "{:?}", item.read(cx).notice));
    let fresh = client.get_node(&first.id).unwrap();
    assert_eq!(fresh.revision, first.revision + 1);
    let reopened = sqlite_content(&mut client, &first.id);
    let fields = reopened.model.unwrap().resource.editor_fields();
    assert!(
        fields
            .iter()
            .any(|f| f.key == ResourceFieldKey::Comments && f.value == "Library voice notes")
    );
    assert_eq!(
        client.get_item_payload(&other.id).unwrap().payload_xml,
        other_before
    );
    assert_eq!(client.get_node(&other.id).unwrap().revision, other.revision);
}

#[gpui::test]
fn library_shutdown_saves_active_and_parked_once_and_stops_on_peer_conflict(
    cx: &mut TestAppContext,
) {
    use blue_host::libraries::{Client, Profile};
    for conflict in [true, false] {
        let directory = tempfile::tempdir().unwrap();
        let profile = Profile::at(directory.path(), directory.path()).unwrap();
        let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
        let root = client.get_root(LibraryType::Udo).unwrap();
        let first = client
            .create_item(LibraryType::Udo, &root.id, "First", XML)
            .unwrap();
        let second = client
            .create_item(LibraryType::Udo, &root.id, "Second", XML)
            .unwrap();
        let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
        let item = cx.read(|cx| shell.read(cx).library_panels().unwrap().item.clone());
        view.update(|_, cx| {
            item.read(cx)
                .user
                .clone()
                .update(cx, |user, _| user.use_disposable(profile));
        });
        for (node, text) in [(&first, "parked"), (&second, "active")] {
            view.update(|window, cx| {
                shell.update(cx, |owner, cx| {
                    owner.present_item(content(node.clone()), window, cx)
                })
            });
            view.run_until_parked();
            comments(&item, &mut view, text);
        }
        let panel = cx.read(|cx| shell.read(cx).library_panels().unwrap().item_id);
        if conflict {
            view.update(|window, cx| {
                shell.update(cx, |owner, cx| owner.float_panels(panel, false, window, cx))
            });
            view.run_until_parked();
            view.update(|window, _| window.activate_window());
            client
                .update_item(
                    &first.id,
                    first.revision,
                    "First",
                    &XML.replace("original", "peer"),
                )
                .unwrap();
        }
        view.dispatch_action(crate::CloseProject);
        view.run_until_parked();
        assert_eq!(
            cx.pending_prompt().unwrap().0,
            "2 Library editors have unsaved changes."
        );
        cx.simulate_prompt_answer("Save All");
        view.run_until_parked();
        assert!(!cx.has_pending_prompt());
        assert_eq!(
            client.get_node(&second.id).unwrap().revision,
            second.revision + 1
        );
        assert!(
            client
                .get_item_payload(&second.id)
                .unwrap()
                .payload_xml
                .contains("active")
        );
        assert_eq!(
            client.get_node(&first.id).unwrap().revision,
            first.revision + 1
        );
        assert!(
            client
                .get_item_payload(&first.id)
                .unwrap()
                .payload_xml
                .contains(if conflict { "peer" } else { "parked" })
        );
        cx.read(|cx| {
            let editor = item.read(cx);
            assert_eq!(shell.read(cx).retired, !conflict);
            assert_eq!(editor.has_library_conflict(), conflict);
            assert_eq!(editor.dirty(cx), conflict);
            assert!(editor.parked.is_empty());
            if conflict {
                assert!(
                    editor
                        .draft
                        .as_ref()
                        .unwrap()
                        .values(cx)
                        .iter()
                        .any(|(_, value)| value == "parked")
                );
            }
        });
        if conflict {
            let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
            assert_eq!(cx.read(|cx| cx.active_window()), Some(host));
            let mut child = VisualTestContext::from_window(host, cx);
            child.run_until_parked();
            click(&mut child, "library-item-conflict-cancel");
            view.update(|window, cx| {
                window.activate_window();
                let crate::workbench::Playback::Project(project) = &shell.read(cx).playback else {
                    panic!()
                };
                let input = project.read(cx).draft.as_ref().unwrap().score.clone();
                input.update(cx, |editor, cx| editor.set_value("i1 0 2 660", window, cx));
            });
            view.run_until_parked();
            view.dispatch_action(crate::CloseProject);
            view.run_until_parked();
            cx.simulate_prompt_answer("Discard");
            view.run_until_parked();
            assert_eq!(
                cx.pending_prompt().unwrap().0,
                "Save changes before proceeding?"
            );
            cx.simulate_prompt_answer("Cancel");
            view.run_until_parked();
            cx.read(|cx| {
                assert!(!shell.read(cx).retired);
                assert!(item.read(cx).content.is_none());
                assert!(item.read(cx).draft.is_none());
            });
            assert_eq!(
                client.get_node(&first.id).unwrap().revision,
                first.revision + 1
            );
        }
    }
}

#[gpui::test]
fn library_shutdown_quit_visits_each_owner_and_stops_on_cancel(cx: &mut TestAppContext) {
    use crate::workbench::Workbench;
    let (_a, first, mut a) = test_support::open_score(cx, test_support::SINE, true);
    let (_b, second, mut b) = test_support::open_score(cx, test_support::SINE, true);
    for (shell, view) in [(&first, &mut a), (&second, &mut b)] {
        let item = view.update(|window, cx| {
            shell.update(cx, |owner, cx| {
                owner.present_item(content(super::tests::user_node()), window, cx);
                owner.library_panels().unwrap().item.clone()
            })
        });
        view.run_until_parked();
        comments(&item, view, "unsaved");
    }
    cx.update(Workbench::quit);
    cx.run_until_parked();
    cx.update(Workbench::quit);
    cx.run_until_parked();
    for action in ["Discard", "Cancel"] {
        assert_eq!(
            cx.pending_prompt().unwrap().0,
            "1 Library editor has unsaved changes."
        );
        cx.simulate_prompt_answer(action);
        cx.run_until_parked();
    }
    assert!(!cx.has_pending_prompt());
    cx.read(|cx| {
        assert_eq!(cx.windows().len(), 1);
        assert_ne!(
            first.read(cx).library_pending(cx),
            second.read(cx).library_pending(cx)
        );
    });
}

#[gpui::test]
fn library_shutdown_replacement_keeps_both_drafts_on_cancel(cx: &mut TestAppContext) {
    use crate::workbench::Playback;
    let (dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let other = dir.path().join("other.blue");
    std::fs::write(&other, test_support::SINE).unwrap();
    let (item, project) = view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            let Playback::Project(project) = &owner.playback else {
                panic!()
            };
            let project = project.clone();
            let input = project.read(cx).draft.as_ref().unwrap().score.clone();
            input.update(cx, |editor, cx| editor.set_value("i1 0 2 660", window, cx));
            owner.present_item(content(super::tests::user_node()), window, cx);
            (owner.library_panels().unwrap().item.clone(), project)
        })
    });
    view.run_until_parked();
    comments(&item, &mut view, "unsaved");
    for discard in [false, true] {
        view.dispatch_action(crate::OpenProject);
        view.run_until_parked();
        cx.simulate_path_prompt_response(|_| Some(vec![other.clone()]));
        view.run_until_parked();
        cx.simulate_prompt_answer("Replace Current Project");
        view.run_until_parked();
        assert_eq!(
            cx.pending_prompt().unwrap().0,
            "1 Library editor has unsaved changes."
        );
        if discard {
            cx.simulate_prompt_answer("Discard");
            view.run_until_parked();
            assert!(cx.pending_prompt().unwrap().0.contains("Save changes"));
        }
        cx.simulate_prompt_answer("Cancel");
        view.run_until_parked();
        cx.read(|cx| {
            assert_eq!(cx.windows().len(), 1);
            assert_eq!(shell.read(cx).library_pending(cx), !discard);
            assert!(project.read(cx).pending(cx));
            assert!(!shell.read(cx).retired);
        });
    }
    assert_eq!(std::fs::read_to_string(other).unwrap(), test_support::SINE);
}

#[gpui::test]
fn library_shutdown_revert_waits_for_library_then_project_confirmation(cx: &mut TestAppContext) {
    use crate::workbench::Playback;
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let item = view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            let Playback::Project(project) = &owner.playback else {
                panic!()
            };
            let input = project.read(cx).draft.as_ref().unwrap().score.clone();
            input.update(cx, |editor, cx| editor.set_value("i1 0 2 660", window, cx));
            owner.present_item(content(super::tests::user_node()), window, cx);
            owner.library_panels().unwrap().item.clone()
        })
    });
    view.run_until_parked();
    comments(&item, &mut view, "unsaved");
    view.update(|window, cx| {
        item.update(cx, |i, _| i.busy = true);
        shell.update(cx, |owner, cx| owner.revert_project(window, cx));
    });
    view.run_until_parked();
    assert!(cx.pending_prompt().unwrap().1.contains("pending library"));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    view.update(|_, cx| item.update(cx, |i, _| i.busy = false));
    view.dispatch_action(crate::RevertProject);
    view.run_until_parked();
    assert_eq!(
        cx.pending_prompt().unwrap().0,
        "1 Library editor has unsaved changes."
    );
    cx.simulate_prompt_answer("Discard");
    view.run_until_parked();
    crate::prompt::answer_revert(&mut view, false);
    cx.read(|cx| {
        assert!(!shell.read(cx).library_pending(cx));
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        assert!(project.read(cx).pending(cx));
    });
}

#[gpui::test]
fn library_shutdown_shared_definitions_need_an_independent_file_decision(cx: &mut TestAppContext) {
    use crate::workbench::Playback;
    let xml = test_support::SINE.replacen("<score>",r#"<soundObjectLibrary>
    <soundObject type="GenericScore" objRefId="first"><name>Row</name><score>i1 0 1 440</score></soundObject>
    <soundObject type="GenericScore" objRefId="second"><name>Row</name><score>i1 0 1 440</score></soundObject>
    </soundObjectLibrary><score>"#,1);
    let (dir, shell, mut view) = test_support::open_score(cx, &xml, true);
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
    view.simulate_keystrokes("f4");
    view.run_until_parked();
    for (row, text) in [
        ("project-sound-object-0", "i1 0 1 660"),
        ("project-sound-object-1", "i1 0 1 880"),
    ] {
        click(&mut view, row);
        view.update(|window, cx| {
            let input = item.read(cx).draft.as_ref().unwrap().long[0].1.clone();
            input.update(cx, |e, cx| e.set_value(text, window, cx));
        });
        view.run_until_parked();
    }
    let input = cx.read(|cx| project.read(cx).draft.as_ref().unwrap().score.clone());
    let original = cx.read(|cx| input.read(cx).text().to_string());
    view.update(|window, cx| input.update(cx, |e, cx| e.set_value("i1 0 1 330", window, cx)));
    view.run_until_parked();
    view.dispatch_action(crate::CloseProject);
    view.run_until_parked();
    cx.simulate_prompt_answer("Save All");
    view.run_until_parked();
    assert!(
        cx.pending_prompt()
            .unwrap()
            .1
            .contains("pending project text")
    );
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    cx.read(|cx| {
        assert!(project.read(cx).pending(cx));
        assert!(!project.read(cx).history().unwrap().dirty());
        assert_eq!(item.read(cx).parked.len(), 1);
        assert!(item.read(cx).dirty(cx));
    });
    view.update(|window, cx| input.update(cx, |e, cx| e.set_value(original, window, cx)));
    view.run_until_parked();
    view.dispatch_action(crate::CloseProject);
    view.run_until_parked();
    assert_eq!(
        cx.pending_prompt().unwrap().0,
        "2 Library editors have unsaved changes."
    );
    cx.simulate_prompt_answer("Save All");
    view.run_until_parked();
    assert_eq!(
        cx.pending_prompt().unwrap().0,
        "Save changes before proceeding?"
    );
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert_eq!(
        std::fs::read_to_string(dir.path().join("score.blue")).unwrap(),
        xml
    );
    cx.read(|cx| {
        assert!(!shell.read(cx).library_pending(cx));
        let history = project.read(cx).history().unwrap();
        assert!(history.dirty());
        for (id, frequency) in [("first", "660"), ("second", "880")] {
            assert!(
                history
                    .document()
                    .project_sound_object_xml(id)
                    .unwrap()
                    .contains(frequency)
            );
        }
    });
    for _ in 0..2 {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn library_shutdown_keeps_invalid_duration_and_marker_rename_before_prompt(
    cx: &mut TestAppContext,
) {
    use gpui::{Modifiers, MouseButton::Left, MouseDownEvent, MouseUpEvent};
    let xml = test_support::TARGETS.replacen(
        "<score>",
        r#"<markersList><marker name="Opening" time="1"/></markersList><score>"#,
        1,
    );
    let (_dir, shell, mut view) = test_support::open_score(cx, &xml, true);
    let item = view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.present_item(content(super::tests::user_node()), window, cx);
            owner.library_panels().unwrap().item.clone()
        })
    });
    view.run_until_parked();
    comments(&item, &mut view, "keep me");
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    click(&mut view, "timeline-block-0-0-1");
    click(&mut view, "score-properties-duration");
    let select_all = if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    };
    view.simulate_keystrokes(select_all);
    view.simulate_input("0");
    view.run_until_parked();
    for marker in [false, true] {
        if marker {
            let position = view.debug_bounds("timeline-marker-0").unwrap().center();
            let modifiers = Modifiers::default();
            view.simulate_click(position, modifiers);
            view.simulate_event(MouseDownEvent {
                button: Left,
                position,
                modifiers,
                click_count: 2,
                first_mouse: false,
            });
            view.simulate_event(MouseUpEvent {
                button: Left,
                position,
                modifiers,
                click_count: 2,
            });
            view.run_until_parked();
            view.simulate_keystrokes(select_all);
            view.simulate_input("Verse");
            view.run_until_parked();
        }
        assert!(cx.read(|cx| shell.read(cx).pending_score_field(cx)));
        view.dispatch_action(crate::CloseProject);
        view.run_until_parked();
        assert!(
            cx.pending_prompt()
                .unwrap()
                .1
                .contains("pending project field")
        );
        cx.simulate_prompt_answer("OK");
        view.run_until_parked();
        cx.read(|cx| {
            let owner = shell.read(cx);
            assert!(item.read(cx).dirty(cx));
            assert!(!owner.frame_prompt_active(cx));
            if marker {
                assert!(owner.timeline_renaming(cx));
            } else {
                assert!(owner.property_draft(cx));
            }
        });
        view.simulate_keystrokes("escape");
        view.run_until_parked();
        assert!(!cx.read(|cx| shell.read(cx).pending_score_field(cx)));
    }
    view.dispatch_action(crate::CloseProject);
    view.run_until_parked();
    assert_eq!(
        cx.pending_prompt().unwrap().0,
        "1 Library editor has unsaved changes."
    );
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert!(cx.read(|cx| item.read(cx).dirty(cx)));
}

#[gpui::test]
fn definition_roll_parks_local_history_and_saves_one_guarded_replacement(cx: &mut TestAppContext) {
    use crate::workbench::Playback;
    use blue_data::project::{PianoRollEdit, ResourceFieldKey as Key};

    let xml = include_str!("../../../../../rust/fixtures/resource-piano-roll.blue");
    let (_dir, shell, mut view) = test_support::open_score(cx, xml, true);
    view.simulate_keystrokes("f4");
    view.run_until_parked();
    click(&mut view, "project-sound-object-1");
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
    let check = |cx: &TestAppContext, saved: bool| {
        cx.read(|cx| {
            let history = project.read(cx).history().unwrap();
            assert_eq!(history.dirty(), saved);
            let doc = history.document();
            let rows = doc.project_sound_objects();
            assert_eq!(rows[0].name, "Phrase");
            assert_eq!(rows[1].name, if saved { "Second" } else { "Phrase" });
            assert_eq!(rows[1].linked_instance_count, 2);
            let notes = doc
                .project_sound_object_resource("two")
                .unwrap()
                .piano_roll_draft("inspect".into())
                .unwrap()
                .projection()
                .notes;
            assert_eq!(notes[0].start, if saved { 1.5 } else { 0.5 });
            let copy = doc.piano_roll(&doc.piano_roll_targets()[0].id).unwrap();
            assert_eq!(copy.notes[0].start, 0.5);
        });
    };
    let (mount, target) = view.update(|_, cx| {
        item.update(cx, |item, cx| {
            let draft = item.draft.as_ref().unwrap();
            let target = draft.roll.as_ref().unwrap().target().to_owned();
            let edit = PianoRollEdit::MoveNote {
                index: 0,
                start: 1.5,
                octave: 8,
                scale_degree: 2,
            };
            assert!(item.edit_roll(item.request, &target, 0, edit, cx));
            assert!(item.dirty(cx));
            (item.request, target)
        })
    });
    check(cx, false);
    click(&mut view, "project-sound-object-0");
    cx.read(|cx| {
        let item = item.read(cx);
        assert_eq!(item.parked.len(), 1);
        assert!(!item.dirty(cx));
        assert_ne!(
            item.draft.as_ref().unwrap().roll.as_ref().unwrap().target(),
            target
        );
    });
    click(&mut view, "library-next-draft");
    view.update(|window, cx| {
        let tree = shell.read(cx).library_panels().unwrap().project.clone();
        assert_eq!(tree.read(cx).selected_id(), Some("two"));
        item.update(cx, |item, cx| {
            assert!(item.roll_focus(window, cx).unwrap().is_focused(window));
            assert!(!item.replay_roll(mount, &target, 1, false, cx));
        });
    });
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    view.simulate_keystrokes(&format!("{modifier}-z"));
    view.run_until_parked();
    assert!(!cx.read(|cx| item.read(cx).dirty(cx)));
    view.simulate_keystrokes(&format!("{modifier}-shift-z"));
    view.run_until_parked();
    assert!(cx.read(|cx| item.read(cx).dirty(cx)));
    check(cx, false);
    let set = |view: &mut VisualTestContext, key: Key, text: &'static str| {
        view.update(|window, cx| {
            let input = item
                .read(cx)
                .draft
                .as_ref()
                .unwrap()
                .short
                .iter()
                .find(|(k, _)| *k == key)
                .unwrap()
                .1
                .clone();
            input.update(cx, |input, cx| input.set_value(text, window, cx));
        });
        view.run_until_parked();
    };
    set(&mut view, Key::Name, "Second");
    set(&mut view, Key::SoundDuration, "NaN");
    view.update(|window, cx| {
        item.update(cx, |item, cx| {
            assert!(item.prepare_definition(false, cx).is_none());
            let request = item.request;
            item.switch(content(super::tests::user_node()), window, cx);
            assert_eq!(item.request, request);
            assert!(item.dirty(cx));
        })
    });
    set(&mut view, Key::SoundDuration, "4");
    view.update(|window, cx| {
        let stale = item.update(cx, |item, cx| {
            let save = item.prepare_definition(false, cx).unwrap();
            // Same values and authored XML, but the note generation has advanced.
            assert!(item.replay_roll(item.request, &target, 3, false, cx));
            assert!(item.replay_roll(item.request, &target, 4, true, cx));
            save
        });
        shell.update(cx, |owner, cx| {
            owner.save_definition(&item, &stale, window, cx)
        });
        assert!(item.read(cx).dirty(cx));
    });
    check(cx, false);
    view.update(|window, cx| item.update(cx, |item, cx| item.save(window, cx)));
    view.run_until_parked();
    assert!(!cx.read(|cx| item.read(cx).dirty(cx)));
    check(cx, true);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    check(cx, false);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    check(cx, true);
}

#[gpui::test]
fn library_shutdown_does_not_discard_a_newer_note_edit(cx: &mut TestAppContext) {
    use crate::workbench::Playback;
    use blue_data::project::PianoRollEdit;

    let xml = include_str!("../../../../../rust/fixtures/resource-piano-roll.blue");
    let (dir, shell, mut view) = test_support::open_score(cx, xml, true);
    view.simulate_keystrokes("f4");
    view.run_until_parked();
    click(&mut view, "project-sound-object-1");
    let item = cx.read(|cx| shell.read(cx).library_panels().unwrap().item.clone());
    let move_note = |view: &mut VisualTestContext, start| {
        view.update(|_, cx| {
            item.update(cx, |item, cx| {
                let roll = item.draft.as_ref().unwrap().roll.as_ref().unwrap();
                let target = roll.target().to_owned();
                let generation = roll.generation();
                let edit = PianoRollEdit::MoveNote {
                    index: 0,
                    start,
                    octave: 8,
                    scale_degree: 0,
                };
                assert!(item.edit_roll(item.request, &target, generation, edit, cx));
            })
        });
        view.run_until_parked();
    };
    move_note(&mut view, 1.0);
    view.dispatch_action(crate::CloseProject);
    view.run_until_parked();
    assert!(cx.pending_prompt().unwrap().0.contains("Library editor"));
    // Simulate a queued completion from a second frame during the prompt.
    move_note(&mut view, 1.5);
    cx.simulate_prompt_answer("Discard");
    view.run_until_parked();
    assert!(cx.read(|cx| item.read(cx).dirty(cx)));
    assert!(cx.pending_prompt().is_none());
    view.dispatch_action(crate::CloseProject);
    view.run_until_parked();
    cx.simulate_prompt_answer("Save All");
    view.run_until_parked();
    assert_eq!(
        cx.pending_prompt().unwrap().0,
        "Save changes before proceeding?"
    );
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert_eq!(
        std::fs::read_to_string(dir.path().join("score.blue")).unwrap(),
        xml
    );
    cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        let history = project.read(cx).history().unwrap();
        assert!(history.dirty());
        assert!(!item.read(cx).dirty(cx));
        let resource = history
            .document()
            .project_sound_object_resource("two")
            .unwrap();
        assert_eq!(
            resource
                .piano_roll_draft("inspect".into())
                .unwrap()
                .projection()
                .notes[0]
                .start,
            1.5
        );
    });
}

#[gpui::test]
fn script_highlighting_tracks_external_syntax_without_replacing_source(cx: &mut TestAppContext) {
    use blue_data::project::ResourceFieldKey as Key;
    const EXTERNAL: &str = r#"<soundObject type="blue.soundObject.External">
        <name>External</name><commandLine>never run</commandLine>
        <syntaxType>unrecognized</syntaxType><text>π = 42</text></soundObject>"#;
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let mut node = super::tests::user_node();
    node.library_type = LibraryType::SoundObject;
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.present_item(
                fixture_content(node, ResourceKind::SoundObject, EXTERNAL),
                window,
                cx,
            )
        });
    });
    view.run_until_parked();
    let (code, syntax) = cx.read(|cx| {
        let item = shell.read(cx).library_panels().unwrap().item.read(cx);
        let draft = item.draft.as_ref().unwrap();
        (
            draft
                .long
                .iter()
                .find(|(k, _)| *k == Key::Code)
                .unwrap()
                .1
                .clone(),
            draft
                .short
                .iter()
                .find(|(k, _)| *k == Key::ExternalSyntax)
                .unwrap()
                .1
                .clone(),
        )
    });
    assert!(cx.read(|cx| code.read(cx).language_name().is_empty()));
    view.update(|_, cx| syntax.update(cx, |state, cx| state.set_selected_range(0..3, cx)));
    view.run_until_parked();
    assert!(cx.read(|cx| code.read(cx).language_name().is_empty()));
    view.update(|_, cx| {
        code.update(cx, |state, cx| {
            state.set_selections(vec![(0..2, false)], cx)
        })
    });
    for (tag, expected) in [
        ("Python", "python"),
        ("unrecognized", ""),
        ("JavaScript", "javascript"),
        ("Csound", "csound"),
        ("unrecognized", ""),
    ] {
        view.update(|window, cx| syntax.update(cx, |state, cx| state.set_value(tag, window, cx)));
        view.run_until_parked();
        cx.read(|cx| {
            let source = code.read(cx);
            assert_eq!(source.language_name().as_ref(), expected);
            assert_eq!(source.text(), "π = 42");
            assert_eq!(source.selected_range(), 0..2);
        });
        assert!(!view.has_pending_prompt());
    }
}
