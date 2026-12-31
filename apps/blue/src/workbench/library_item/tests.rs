use super::{Origin, ProjectEditor};
use crate::{test_support, workbench::Playback};
use blue_host::libraries::{LibraryType, Node, NodeKind};
use gpui_kit::{self as gpui, Modifiers, TestAppContext};

#[gpui::test]
fn library_project_pick_supersedes_user_preview_and_cannot_follow_replacement(
    cx: &mut TestAppContext,
) {
    let xml = test_support::SINE.replacen(
        "<score>",
        r#"<soundObjectLibrary>
           <soundObject type="GenericScore" objRefId="shared"><name>Row</name><score>i1 0 1 440 0.1</score></soundObject>
           </soundObjectLibrary><score>"#, 1,
    );
    let (dir, shell, mut view) = test_support::open_score(cx, &xml, true);
    view.simulate_keystrokes("f4");
    view.run_until_parked();
    let (project, user, item) = cx.read(|cx| {
        let shell = shell.read(cx);
        let Playback::Project(project) = &shell.playback else {
            panic!()
        };
        let panels = shell.library_panels().unwrap();
        (project.clone(), panels.user.clone(), panels.item.clone())
    });
    let node = user_node();
    let revision = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    for published in [false, true] {
        view.update(|_, cx| {
            user.update(cx, |user, _| user.prime_preview_for_test(&node, published))
        });
        let row = view.debug_bounds("project-sound-object-0").unwrap();
        view.simulate_click(row.center(), Modifiers::default());
        view.run_until_parked();
        assert!(view.debug_bounds("library-preview-text").is_some());
        cx.read(|cx| {
            let history = project.read(cx).history().unwrap();
            assert!(!history.dirty());
            assert_eq!(revision, history.document().revision());
            let data = item.read(cx).content.as_ref().unwrap();
            assert!(matches!(&data.origin, Origin::Project { id, .. } if id == "shared"));
            assert!(data.xml.contains("440"));
            assert!(!user.read(cx).preview_current(&node.id, node.revision));
        });
    }
    let replacement = dir.path().join("second.blue");
    std::fs::write(&replacement, xml.replace("440", "880")).unwrap();
    view.update(|_, cx| {
        project.update(cx, |project, cx| {
            *project = ProjectEditor::open(replacement, true);
            cx.notify();
        });
    });
    view.run_until_parked();
    assert!(cx.read(|cx| item.read(cx).content.is_none()));
}

pub(super) fn user_node() -> Node {
    Node {
        id: "shared".into(),
        library_type: LibraryType::Udo,
        node_kind: NodeKind::Item,
        parent_id: Some("root".into()),
        display_name: "Row".into(),
        search_name: "row".into(),
        sort_index: 0,
        revision: 1,
        created_at: String::new(),
        updated_at: String::new(),
        created_by_import_batch_id: None,
    }
}

#[gpui::test]
fn library_floating_selection_presents_in_main_and_refresh_revokes_preview(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    let (user, panel) = cx.read(|cx| {
        let panels = shell.read(cx).library_panels().unwrap();
        (panels.user.clone(), panels.user_id)
    });
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| owner.float_panels(panel, false, window, cx))
    });
    view.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
    let mut floating = gpui::VisualTestContext::from_window(host, cx);
    floating.update(|_, cx| {
        user.update(cx, |user, cx| {
            let node = user_node();
            user.prime_preview_for_test(&node, true);
            cx.emit(preview(node));
        })
    });
    view.run_until_parked();
    assert!(view.debug_bounds("library-preview-text").is_some());
    cx.read(|cx| {
        let data = shell
            .read(cx)
            .library_panels()
            .unwrap()
            .item
            .read(cx)
            .content
            .as_ref()
            .unwrap();
        assert!(
            data.warning
                .as_deref()
                .unwrap()
                .contains("R-UDO-REDUNDANT-INPUT")
        );
    });
    floating.update(|_, cx| user.update(cx, |user, cx| user.refresh(cx)));
    view.run_until_parked();
    assert!(view.debug_bounds("library-preview-text").is_none());
}

fn preview(node: Node) -> super::Preview {
    use blue_host::libraries::{ItemPayload, SupportStatus};
    super::Preview {
        payload: ItemPayload {
            node_id: node.id.clone(),
            embedded_name: None,
            object_type: "UserDefinedOpcode".into(),
            support_status: SupportStatus::Supported,
            support_reason_code: None,
            support_message: None,
            payload_xml:
                "<udo><style>MODERN</style><inputArguments>x:i</inputArguments><inTypes/></udo>"
                    .into(),
            raw_hash: String::new(),
            canonical_content_hash: String::new(),
            serializer_revision: None,
            preview: Default::default(),
            dependencies: Default::default(),
            metadata_revision: 1,
        },
        node,
        breadcrumb: vec!["Row".into()],
    }
}

#[gpui::test]
fn stale_library_reads_keep_mounted_commands_and_cannot_change_the_highlight(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    let (user, item) = cx.read(|cx| {
        let panels = shell.read(cx).library_panels().unwrap();
        (panels.user.clone(), panels.item.clone())
    });
    let first = user_node();
    view.update(|_, cx| {
        user.update(cx, |user, cx| {
            user.prime_preview_for_test(&first, true);
            cx.emit(preview(first.clone()));
        })
    });
    view.run_until_parked();
    let sibling = Node {
        id: "second".into(),
        ..first.clone()
    };
    let rows = [first.clone(), sibling.clone()];
    view.update(|_, cx| {
        user.update(cx, |u, cx| {
            u.search_rows_for_test("r", &rows, cx);
            assert_eq!(u.selected_for_test(), Some(first.id.as_str()));
        });
    });
    for invalidate_read in [true, false] {
        view.update(|w, cx| {
            user.update(cx, |u, cx| u.pick_row_for_test(&sibling, cx));
            let before = item.read(cx).request;
            shell.update(cx, |owner, cx| {
                owner.preview_user(&user, &preview(sibling.clone()), w, cx)
            });
            assert_eq!(item.read(cx).request, before);
            if invalidate_read {
                user.update(cx, |u, cx| {
                    assert_eq!(u.selected_for_test(), Some(sibling.id.as_str()));
                    u.search_rows_for_test("ro", &rows, cx);
                    assert_eq!(u.selected_for_test(), None);
                });
            } else {
                // A newer action in the current item supersedes the read.
                item.update(cx, |i, cx| {
                    i.invalidate();
                    cx.notify()
                });
            }
        });
        view.run_until_parked();
        cx.read(|cx| {
            assert_eq!(
                item.read(cx).content.as_ref().unwrap().user_id(),
                Some(first.id.as_str())
            );
            assert!(!user.read(cx).preview_current(&sibling.id, sibling.revision));
            assert_eq!(
                user.read(cx).selected_for_test(),
                (!invalidate_read).then_some(first.id.as_str())
            );
        });
    }
}
