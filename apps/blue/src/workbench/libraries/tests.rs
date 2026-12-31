mod drag;
mod search;

use super::{
    Data, InputEvent, ItemPayload, Job, Libraries, LibraryType, Node, NodeKind, Outcome, Preview,
    StoreReset,
};
use blue_host::libraries::{BrowsePage, ItemCounts, Profile, Snapshot, SupportStatus};
use gpui_kit::{
    self as gpui, AppContext, Entity, TestAppContext, VisualTestContext, component::Root, px, size,
};

fn setup(cx: &mut TestAppContext) -> (Entity<Libraries>, VisualTestContext) {
    crate::test_support::init(cx);
    let mut content = None;
    let window = cx.open_window(size(px(260.), px(440.)), |window, cx| {
        let panel = cx.new(|cx| Libraries::new(window, cx));
        content = Some(panel.clone());
        Root::new(panel, window, cx)
    });
    let view = VisualTestContext::from_window(window.into(), cx);
    view.run_until_parked();
    (content.unwrap(), view)
}

fn node(id: &str, kind: NodeKind, parent: Option<&str>) -> Node {
    Node {
        id: id.into(),
        library_type: LibraryType::Udo,
        node_kind: kind,
        parent_id: parent.map(str::to_owned),
        display_name: id.into(),
        search_name: id.to_lowercase(),
        sort_index: 0,
        revision: 1,
        created_at: String::new(),
        updated_at: String::new(),
        created_by_import_batch_id: None,
    }
}

fn preview(node: Node) -> Data {
    Data::Preview(Box::new(Preview {
        payload: ItemPayload {
            node_id: node.id.clone(),
            embedded_name: None,
            object_type: "UserDefinedOpcode".into(),
            support_status: SupportStatus::Unsupported,
            support_reason_code: None,
            support_message: None,
            payload_xml: "<udo/>".into(),
            raw_hash: String::new(),
            canonical_content_hash: String::new(),
            serializer_revision: None,
            preview: Default::default(),
            dependencies: Default::default(),
            metadata_revision: 1,
        },
        node,
        breadcrumb: vec!["User-Defined Opcodes".into()],
    }))
}

fn snapshot() -> Snapshot {
    Snapshot {
        content_revision: 3,
        item_counts: ItemCounts {
            instrument: 0,
            udo: 2,
            sound_object: 0,
            effect: 0,
        },
        migration_warning: None,
    }
}

#[gpui::test]
fn effects_library_command_reuses_the_project_library_and_updates_filter(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) =
        crate::test_support::open_score(cx, crate::test_support::SINE, true);
    let panel = view.update(|_, cx| shell.read(cx).library_panels().unwrap().user.clone());
    for _ in 0..2 {
        view.dispatch_action(crate::OpenEffectsLibrary);
        view.run_until_parked();
        view.update(|_, cx| {
            assert_eq!(panel, shell.read(cx).library_panels().unwrap().user);
            assert_eq!(
                panel.read(cx).filter,
                Some(blue_host::libraries::LibraryType::Effect)
            );
        });
    }
}

#[gpui::test]
fn library_store_opens_only_on_activation_and_tests_need_explicit_paths(cx: &mut TestAppContext) {
    let (panel, mut view) = setup(cx);
    view.update(|window, cx| {
        panel.update(cx, |this, cx| {
            assert!(this.worker.is_none() && this.failure.is_none());
            this.activate(window, cx);
            assert!(this.worker.is_none());
            assert!(
                this.failure
                    .as_deref()
                    .unwrap()
                    .contains("unavailable in this test")
            );
        });
    });
}

#[gpui::test]
fn library_can_restart_a_disposable_worker_after_removal(cx: &mut TestAppContext) {
    let (panel, mut view) = setup(cx);
    let temporary = tempfile::tempdir().unwrap();
    let directory = temporary.path();
    let blocked = directory.join("blocked-profile");
    std::fs::write(&blocked, b"not a directory").unwrap();
    view.update(|window, cx| {
        panel.update(cx, |this, cx| {
            this.use_disposable(Profile::at(&blocked, directory).unwrap());
            this.activate(window, cx);
        });
    });
    view.run_until_parked();
    view.update(|_, cx| {
        let panel = panel.read(cx);
        assert!(panel.failure.is_some());
        assert!(!panel.running);
    });
    view.update(|window, cx| {
        panel.update(cx, |this, cx| {
            this.retire(cx);
            assert!(this.worker.is_none());
            assert!(this.failure.is_none());
            this.activate(window, cx);
            assert!(this.worker.is_some());
        });
    });
    view.run_until_parked();
    view.update(|_, cx| assert!(panel.read(cx).failure.is_some()));
    assert!(!directory.join("blue_libraries.sqlite").exists());
}

#[gpui::test]
fn library_pages_and_selection_ignore_previous_filter_and_preview_replies(cx: &mut TestAppContext) {
    let (panel, mut view) = setup(cx);
    let first = node("CaptureLevel", NodeKind::Item, Some("UDO root"));
    let second = node("CaptureBias", NodeKind::Item, Some("UDO root"));
    view.update(|_, cx| {
        panel.update(cx, |this, cx| {
            let root = node("UDO root", NodeKind::Root, None);
            let generation = this.generation;
            this.completed(
                generation,
                Job::Roots,
                Outcome::Read {
                    snapshot: snapshot(),
                    data: Data::Roots(vec![root.clone()]),
                },
                cx,
            );
            assert_eq!(this.rows.len(), 1);
            this.open_row(&root.id, cx);
            this.completed(
                generation,
                Job::Children {
                    parent: root.id.clone(),
                    offset: 0,
                },
                Outcome::Read {
                    snapshot: snapshot(),
                    data: Data::Children(BrowsePage {
                        nodes: vec![first.clone()],
                        has_more: true,
                    }),
                },
                cx,
            );
            assert_eq!(this.rows.len(), 3);
            this.completed(
                generation,
                Job::Children {
                    parent: root.id,
                    offset: 1,
                },
                Outcome::Read {
                    snapshot: snapshot(),
                    data: Data::Children(BrowsePage {
                        nodes: vec![second.clone()],
                        has_more: false,
                    }),
                },
                cx,
            );
            assert_eq!(this.rows.len(), 3);

            this.open_row(&first.id, cx);
            let old = this.pending_preview.take().unwrap();
            this.open_row(&second.id, cx);
            let current = this.pending_preview.take().unwrap();
            this.completed(generation, old, Outcome::Failed("Older failure".into()), cx);
            assert!(this.failure.is_none());
            this.completed(
                generation,
                current,
                Outcome::Read {
                    snapshot: snapshot(),
                    data: preview(second.clone()),
                },
                cx,
            );
            assert!(this.preview_current(&second.id, second.revision));
            this.invalidate_preview(cx);
            assert!(!this.preview_current(&second.id, second.revision));

            this.set_filter(Some(LibraryType::Effect), cx);
            assert!(this.rows.is_empty());
            this.completed(
                generation,
                Job::Roots,
                Outcome::Read {
                    snapshot: snapshot(),
                    data: Data::Roots(vec![node("stale", NodeKind::Root, None)]),
                },
                cx,
            );
            assert_eq!(this.roots[0].id, "UDO root");
            this.set_filter(Some(LibraryType::Udo), cx);
            assert_eq!(this.selected.as_deref(), Some(second.id.as_str()));
        });
    });
}

#[gpui::test]
fn rapid_search_and_reopen_discard_a_delayed_result(cx: &mut TestAppContext) {
    use blue_host::libraries::{SearchItem, SearchPage};

    let (panel, mut view) = setup(cx);
    let temporary = tempfile::tempdir().unwrap();
    let blocked = temporary.path().join("blocked");
    std::fs::write(&blocked, b"not a directory").unwrap();
    view.update(|window, cx| {
        panel.update(cx, |this, cx| {
            this.use_disposable(Profile::at(&blocked, &temporary.path().join("legacy")).unwrap());
            this.worker = Some(super::Worker::new(
                cx.background_executor().clone(),
                this.source().unwrap(),
            ));
            this.roots = vec![node("UDO root", NodeKind::Root, None)];
            this.running = true;
            let original = this.generation;
            let old_search = Job::Search {
                query: "old".into(),
                filter: None,
                offset: 0,
            };
            for input in ["f", "fi", "fin", "final"] {
                this.set_query(input.into(), cx);
                assert!(this.running);
            }
            this.set_filter(Some(LibraryType::Udo), cx);
            assert!(matches!(
                this.next_job(),
                Some(Job::Search { query, filter: Some(LibraryType::Udo), offset: 0 })
                    if query == "final"
            ));

            this.retire(cx);
            assert!(this.worker.is_none() && this.running);
            this.activate(window, cx);
            assert!(this.worker.is_some() && this.running);

            let stale = node("stale", NodeKind::Item, Some("UDO root"));
            this.completed(
                original,
                old_search,
                Outcome::Read {
                    snapshot: snapshot(),
                    data: Data::Search(SearchPage {
                        items: vec![SearchItem {
                            node: stale,
                            object_type: "UserDefinedOpcode".into(),
                            support_status: SupportStatus::Supported,
                            breadcrumb: Vec::new(),
                        }],
                        has_more: false,
                        total: 1,
                    }),
                },
                cx,
            );
            assert!(this.results.is_none());
            assert!(this.revision.is_none());
            assert!(this.failure.is_none());
            assert!(
                this.running,
                "the reopened worker should be loading the roots"
            );
            assert_eq!(this.query, "final");
        });
    });
    view.run_until_parked();
    view.update(|_, cx| {
        let panel = panel.read(cx);
        assert!(panel.failure.is_some());
        assert!(!panel.running);
    });
}

#[gpui::test]
fn library_discards_a_successful_pending_preview_after_invalidation_or_filter_change(
    cx: &mut TestAppContext,
) {
    let (panel, mut view) = setup(cx);
    let item = node("CaptureLevel", NodeKind::Item, Some("UDO root"));
    let published = std::rc::Rc::new(std::cell::Cell::new(0));
    view.update(|_, cx| {
        let published = published.clone();
        cx.subscribe(&panel, move |_, _: &Preview, _| {
            published.set(published.get() + 1)
        })
        .detach();
        panel.update(cx, |this, cx| {
            this.prime_preview_for_test(&item, false);
            let pending = this.pending_preview.take().unwrap();
            let generation = this.generation;
            this.invalidate_preview(cx);
            this.completed(
                generation,
                pending,
                Outcome::Read {
                    snapshot: snapshot(),
                    data: preview(item.clone()),
                },
                cx,
            );
            assert_eq!(this.preview_receipt(&item.id, item.revision), None);
            assert_eq!(this.revision, None);

            this.prime_preview_for_test(&item, false);
            let pending = this.pending_preview.take().unwrap();
            this.set_filter(Some(LibraryType::Effect), cx);
            this.set_filter(Some(LibraryType::Udo), cx);
            this.completed(
                generation,
                pending,
                Outcome::Read {
                    snapshot: snapshot(),
                    data: preview(item.clone()),
                },
                cx,
            );
            assert_eq!(this.preview_receipt(&item.id, item.revision), None);
            assert_eq!(this.revision, None);
        });
    });
    view.run_until_parked();
    assert_eq!(published.get(), 0);
}

#[gpui::test]
fn library_same_item_reselection_uses_a_new_hydration_receipt(cx: &mut TestAppContext) {
    let (panel, mut view) = setup(cx);
    let item = node("CaptureLevel", NodeKind::Item, Some("UDO root"));
    let published = std::rc::Rc::new(std::cell::Cell::new(0));
    view.update(|_, cx| {
        let published = published.clone();
        cx.subscribe(&panel, move |_, _: &Preview, _| {
            published.set(published.get() + 1)
        })
        .detach();
        panel.update(cx, |this, cx| {
            let first = this.prime_preview_for_test(&item, false);
            let first_job = this.pending_preview.take().unwrap();
            let generation = this.generation;
            let reply = || Outcome::Read {
                snapshot: snapshot(),
                data: preview(item.clone()),
            };
            this.completed(generation, first_job.clone(), reply(), cx);
            let hydration = this.preview_receipt(&item.id, item.revision);
            assert_eq!(hydration, Some(first));

            let second = this.prime_preview_for_test(&item, false);
            let second_job = this.pending_preview.take().unwrap();
            assert_eq!(this.preview_receipt(&item.id, item.revision), None);
            this.completed(generation, first_job, reply(), cx);
            assert_eq!(this.preview_receipt(&item.id, item.revision), None);

            this.completed(generation, second_job, reply(), cx);
            assert_eq!(this.preview_receipt(&item.id, item.revision), Some(second));
            assert_ne!(this.preview_receipt(&item.id, item.revision), hydration);
        });
    });
    view.run_until_parked();
    assert_eq!(published.get(), 2);
}

#[gpui::test]
fn library_search_remount_preserves_text_and_ignores_old_window_changes(cx: &mut TestAppContext) {
    let (panel, mut first) = setup(cx);
    let input = first.update(|window, cx| {
        let input = panel.read(cx).search.state.clone();
        input.update(cx, |input, cx| input.replace_all("  Capture  ", window, cx));
        input
    });
    first.run_until_parked();
    first.update(|_, cx| assert_eq!(panel.read(cx).query, "Capture"));
    let other = cx.open_window(size(px(260.), px(440.)), |window, cx| {
        panel.update(cx, |this, cx| this.activate(window, cx));
        Root::new(panel.clone(), window, cx)
    });
    let mut other = VisualTestContext::from_window(other.into(), cx);
    other.run_until_parked();
    other.update(|window, cx| {
        let current = panel.read(cx);
        assert_ne!(current.search.state.entity_id(), input.entity_id());
        assert_eq!(current.search.host, window.window_handle());
        assert_eq!(
            current.search.state.read(cx).value().as_ref(),
            "  Capture  "
        );
        assert_eq!(current.query, "Capture");
    });
    first.update(|window, cx| {
        input.update(cx, |input, cx| {
            input.replace_all("Late old-host input", window, cx)
        });
        panel.update(cx, |this, cx| {
            this.search_event(&input, &InputEvent::Change, window, cx);
            assert_eq!(this.query, "Capture");
        });
    });
    other.update(|window, cx| {
        let current = panel.read(cx).search.state.clone();
        current.update(cx, |input, cx| input.replace_all("Bias", window, cx));
    });
    other.run_until_parked();
    other.update(|_, cx| assert_eq!(panel.read(cx).query, "Bias"));
}

#[gpui::test]
fn library_explicit_and_external_refresh_revoke_preview_and_emit_store_reset(
    cx: &mut TestAppContext,
) {
    let (panel, mut view) = setup(cx);
    let item = node("CaptureLevel", NodeKind::Item, Some("UDO root"));
    let resets = std::rc::Rc::new(std::cell::Cell::new(0));
    view.update(|_, cx| {
        let resets = resets.clone();
        cx.subscribe(&panel, move |_, _: &StoreReset, _| {
            resets.set(resets.get() + 1)
        })
        .detach();
        panel.update(cx, |this, cx| {
            this.prime_preview_for_test(&item, true);
            this.refresh(cx);
            assert_eq!(this.preview_receipt(&item.id, item.revision), None);
            this.prime_preview_for_test(&item, true);
            this.completed(this.generation, Job::Roots, Outcome::Changed, cx);
            assert_eq!(this.preview_receipt(&item.id, item.revision), None);
            this.retire(cx);
            assert!(this.worker.is_none());
        });
    });
    view.run_until_parked();
    assert_eq!(resets.get(), 2);
}

fn organization_fixture(
    cx: &mut TestAppContext,
) -> (
    Entity<Libraries>,
    VisualTestContext,
    std::rc::Rc<std::cell::RefCell<Vec<super::organization::MutationRequest>>>,
) {
    use super::{Page, organization::MutationRequest};
    let (panel, mut view) = setup(cx);
    let requests = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    view.update(|_, cx| {
        let requests = requests.clone();
        cx.subscribe(&panel, move |_, request: &MutationRequest, _| {
            requests.borrow_mut().push(request.clone());
        })
        .detach();
        panel.update(cx, |this, cx| {
            this.roots = vec![node("root", NodeKind::Root, None)];
            this.expanded.insert("root".into());
            this.folders.insert(
                "root".into(),
                Page {
                    entries: vec![node("Studies", NodeKind::Folder, Some("root"))],
                    has_more: false,
                },
            );
            this.revision = Some(3);
            this.rebuild_rows();
            cx.notify();
        });
    });
    view.run_until_parked();
    (panel, view, requests)
}

fn click_organization(view: &mut VisualTestContext, selector: &'static str) {
    let point = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
        .center();
    view.simulate_click(point, gpui::Modifiers::default());
    view.run_until_parked();
}

fn context_organization(view: &mut VisualTestContext, row: &'static str, action: &'static str) {
    let point = view
        .debug_bounds(row)
        .unwrap_or_else(|| panic!("missing {row}"))
        .center();
    view.simulate_mouse_down(point, gpui::MouseButton::Right, gpui::Modifiers::default());
    view.simulate_mouse_up(point, gpui::MouseButton::Right, gpui::Modifiers::default());
    view.run_until_parked();
    click_organization(view, action);
}

#[gpui::test]
fn folder_create_rejects_invalid_names_and_cancel_sends_no_write(cx: &mut TestAppContext) {
    use super::organization::Mutation;
    let (_, mut view, requests) = organization_fixture(cx);
    context_organization(&mut view, "library-row-root", "library-create-folder");
    crate::style::probe::Probe::assert_named_dialog(&mut view, "Create Folder");
    view.simulate_input("A/B");
    click_organization(&mut view, "library-organization-apply");
    assert!(view.debug_bounds("library-organization-error").is_some());
    assert!(requests.borrow().is_empty());
    click_organization(&mut view, "library-organization-cancel");
    assert!(requests.borrow().is_empty());

    context_organization(&mut view, "library-row-root", "library-create-folder");
    view.simulate_input("  Sketches  ");
    click_organization(&mut view, "library-organization-apply");
    let requests = requests.borrow();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].store_revision, 3);
    assert!(matches!(
        &requests[0].mutation,
        Mutation::CreateFolder { kind: LibraryType::Udo, parent, name }
        if parent == "root" && name == "Sketches"
    ));
}

#[gpui::test]
fn folder_delete_writes_only_the_confirmed_descendant_set(cx: &mut TestAppContext) {
    use super::organization::{Mutation, MutationResult};
    let (panel, mut view, requests) = organization_fixture(cx);
    let expected = vec!["CaptureLevel".to_owned(), "Studies".to_owned()];
    for button in ["library-organization-cancel", "library-organization-apply"] {
        context_organization(&mut view, "library-row-Studies", "library-delete");
        let ticket = {
            let requests = requests.borrow();
            let prepare = requests.last().unwrap();
            assert!(!prepare.mutation.is_write());
            assert!(
                matches!(&prepare.mutation, Mutation::PrepareDelete { id, revision: 1 } if id == "Studies")
            );
            prepare.ticket
        };
        view.update(|window, cx| {
            panel.update(cx, |this, cx| {
                this.organization_completed(
                    ticket,
                    Ok(MutationResult::PreparedDelete(expected.clone())),
                    window,
                    cx,
                );
            });
        });
        view.run_until_parked();
        crate::style::probe::Probe::assert_named_dialog(&mut view, "Delete from Library?");
        assert_eq!(
            crate::style::probe::named_nodes(
                &mut view,
                gpui::Role::Label,
                "Delete “Studies”? This removes 2 library nodes and cannot be undone.",
            )
            .len(),
            1,
        );
        click_organization(&mut view, button);
        if button == "library-organization-cancel" {
            assert_eq!(requests.borrow().len(), 1);
        }
    }
    let requests = requests.borrow();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[2].store_revision, 3);
    assert!(requests[2].mutation.conflicts_with_draft("CaptureLevel"));
    assert!(!requests[2].mutation.conflicts_with_draft("Independent"));
    assert!(matches!(
        &requests[2].mutation,
        Mutation::Delete { id, revision: 1, expected_ids }
        if id == "Studies" && expected_ids == &expected
    ));
}

#[gpui::test]
fn keyboard_inline_rename_cancels_without_writing_and_uses_node_revision(cx: &mut TestAppContext) {
    use super::organization::Mutation;
    let (panel, mut view, requests) = organization_fixture(cx);
    view.update(|window, cx| {
        panel.update(cx, |this, cx| {
            let index = this
                .rows
                .iter()
                .position(|row| row.id() == "Studies")
                .unwrap();
            this.select(index);
            window.focus(&this.focus, cx);
            cx.notify();
        });
    });
    view.run_until_parked();
    view.simulate_keystrokes("f2");
    view.run_until_parked();
    assert!(view.debug_bounds("library-inline-rename").is_some());
    view.simulate_input("Discard");
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds("library-inline-rename").is_none());
    assert!(requests.borrow().is_empty());

    view.simulate_keystrokes("f2");
    view.run_until_parked();
    view.simulate_input("Renamed");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    let requests = requests.borrow();
    assert_eq!(requests.len(), 1);
    assert!(matches!(
        &requests[0].mutation,
        Mutation::Rename { id, revision: 1, name }
        if id == "Studies" && name == "Renamed"
    ));
}

#[gpui::test]
fn library_paste_publishes_once_at_the_recorded_revision(cx: &mut TestAppContext) {
    use super::organization::Mutation;
    use crate::workbench::library_transfer::{self, Transfer};
    let (_panel, mut view, requests) = organization_fixture(cx);
    view.update(|_, cx| {
        library_transfer::copy(
            Transfer::detached(LibraryType::Udo, "Study".into(), "<udo/>".into()),
            cx,
        )
    });
    context_organization(&mut view, "library-row-Studies", "library-paste");
    let requests = requests.borrow();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].store_revision, 3);
    assert!(
        matches!(&requests[0].mutation,Mutation::Insert{kind:LibraryType::Udo,parent,name,xml} if parent=="Studies"&&name=="Study"&&xml=="<udo/>")
    );
}

#[gpui::test]
fn library_pending_copy_and_unresolved_dependencies_never_expose_old_xml(cx: &mut TestAppContext) {
    use crate::workbench::library_transfer::{self, Transfer};
    let (panel, mut view, requests) = organization_fixture(cx);
    view.update(|_, cx| {
        library_transfer::copy(
            Transfer::detached(LibraryType::Udo, "Earlier".into(), "<udo/>".into()),
            cx,
        );
        library_transfer::reserve(cx);
        assert!(library_transfer::current(cx).is_none());
        assert!(!library_transfer::allows_score_clipboard("score", cx));
        let Data::Preview(mut incoming) = preview(node("New", NodeKind::Item, Some("root"))) else {
            panic!()
        };
        incoming.payload.support_status = SupportStatus::Supported;
        panel.update(cx, |p, _| {
            p.organization.preview(&incoming);
            assert!(p.organization.cached(&incoming.node).is_some());
            for key in ["unresolved", "unresolvedExternal"] {
                incoming
                    .payload
                    .dependencies
                    .insert(key.into(), serde_json::json!(["track"]));
                p.organization.preview(&incoming);
                assert!(p.organization.cached(&incoming.node).is_none());
                incoming.payload.dependencies.clear();
            }
        });
    });
    assert!(requests.borrow().is_empty());
}

#[gpui::test]
fn delayed_copy_cannot_publish_into_a_reopened_store_with_the_same_revision(
    cx: &mut TestAppContext,
) {
    use crate::workbench::library_transfer;
    let (panel, mut view) = setup(cx);
    let temporary = tempfile::tempdir().unwrap();
    view.update(|_, cx| {
        panel.update(cx, |this, cx| {
            this.use_disposable(
                Profile::at(temporary.path(), &temporary.path().join("legacy")).unwrap(),
            );
            this.worker = Some(super::Worker::new(
                cx.background_executor().clone(),
                this.source().unwrap(),
            ));
            this.revision = Some(3);
            let original = this.store_identity.clone();
            let reservation = library_transfer::reserve(cx);
            let item = node("New", NodeKind::Item, Some("root"));
            let result = || {
                let Data::Preview(mut incoming) = preview(item.clone()) else {
                    panic!()
                };
                incoming.payload.support_status = SupportStatus::Supported;
                Outcome::Read {
                    snapshot: snapshot(),
                    data: Data::Preview(incoming),
                }
            };
            this.retire(cx);
            this.worker = Some(super::Worker::new(
                cx.background_executor().clone(),
                this.source().unwrap(),
            ));
            this.revision = Some(3);
            this.organization.copying = Some(reservation);
            this.complete_transfer(
                original,
                Some(3),
                &item.id,
                super::organization::TransferRead::Copy(reservation),
                result(),
                cx,
            );
            assert!(library_transfer::current(cx).is_none());
            assert!(this.organization.cached(&item).is_none());

            // Navigating in the same store does not invalidate a pending copy.
            let current = this.store_identity.clone();
            this.running = true;
            this.set_query("elsewhere".into(), cx);
            this.complete_transfer(
                current,
                Some(3),
                &item.id,
                super::organization::TransferRead::Copy(reservation),
                result(),
                cx,
            );
            assert_eq!(library_transfer::current(cx).unwrap().xml, "<udo/>");
        });
    });
}

#[gpui::test]
fn library_current_export_respects_filter_and_visible_selection(cx: &mut TestAppContext) {
    let (panel, mut view, _) = organization_fixture(cx);
    view.update(|_, cx| {
        panel.update(cx, |this, _| {
            this.selected = Some("root".into());
            assert_eq!(this.current_library(), Some(LibraryType::Udo));
            this.filter = Some(LibraryType::Effect);
            assert_eq!(this.current_library(), Some(LibraryType::Effect));
            this.filter = None;
            this.rows.clear();
            assert_eq!(this.current_library(), None);
        })
    });
}

#[gpui::test]
fn native_source_opens_and_reads_library_without_node_helper(cx: &mut TestAppContext) {
    let temporary = tempfile::tempdir().unwrap();
    let legacy = temporary.path().join("legacy");
    std::fs::create_dir_all(&legacy).unwrap();
    let profile = Profile::at(temporary.path(), &legacy).unwrap();
    let (mut client, _) =
        blue_host::libraries::Client::open(&profile, std::sync::Arc::default()).unwrap();
    let root = client.get_root(LibraryType::Instrument).unwrap();
    let folder = client
        .create_folder(LibraryType::Instrument, &root.id, "Pads")
        .unwrap();
    let item = client
        .create_item(
            LibraryType::Instrument,
            &folder.id,
            "Warm Pad",
            r#"<instrument type="blue.orchestra.GenericInstrument"><name>Warm Pad</name><instrumentText>out 0</instrumentText></instrument>"#,
        )
        .unwrap();
    client.close().unwrap();

    let (panel, mut view) = setup(cx);
    view.update(|window, cx| {
        panel.update(cx, |this, cx| {
            this.use_disposable(profile.clone());
            this.activate(window, cx);
        });
    });
    view.run_until_parked();
    view.update(|_, cx| {
        let panel = panel.read(cx);
        assert!(panel.failure.is_none(), "failure: {:?}", panel.failure);
        assert!(!panel.running);
        assert_eq!(panel.roots.len(), 4);
    });
    view.update(|_, cx| {
        panel.update(cx, |this, cx| {
            this.set_query("warm".into(), cx);
        });
    });
    view.run_until_parked();
    view.update(|_, cx| {
        let panel = panel.read(cx);
        assert!(panel.failure.is_none(), "failure: {:?}", panel.failure);
        assert_eq!(panel.rows.len(), 1);
        match &panel.rows[0] {
            super::Row::Node { node, .. } => {
                assert_eq!(node.id, item.id);
                assert_eq!(node.display_name, "Warm Pad");
            }
            super::Row::More { .. } => panic!("expected item row"),
        }
    });
    let _ = (root, folder);
}

#[gpui::test]
fn retired_search_drains_once_and_releases_its_native_client(cx: &mut TestAppContext) {
    use std::sync::atomic::Ordering;
    let data = tempfile::tempdir().unwrap();
    let legacy = tempfile::tempdir().unwrap();
    let profile = Profile::at(data.path(), legacy.path()).unwrap();
    let (mut client, _) =
        blue_host::libraries::Client::open(&profile, std::sync::Arc::default()).unwrap();
    let root = client.get_root(LibraryType::Instrument).unwrap();
    for name in ["obsolete", "intermediate", "strings", "brass"] {
        client.create_item(
            LibraryType::Instrument, &root.id, name,
            &format!(r#"<instrument type="blue.orchestra.GenericInstrument"><name>{name}</name><instrumentText>out 0</instrumentText></instrument>"#),
        ).unwrap();
    }
    client.close().unwrap();
    let (panel, mut view) = setup(cx);
    view.update(|window, cx| {
        panel.update(cx, |this, cx| {
            this.use_disposable(profile.clone());
            this.activate(window, cx);
        })
    });
    view.run_until_parked();
    for query in ["strings", "brass"] {
        let gate = super::ReplyGate::default();
        let (old, cancelled) = view.update(|_, cx| {
            panel.update(cx, |this, cx| {
                let worker = this.worker.as_mut().unwrap();
                worker.gate = Some(gate.clone());
                let observer = worker.observe();
                this.set_query("obsolete".into(), cx);
                observer
            })
        });
        view.run_until_parked();
        assert!(old.upgrade().unwrap().lock().unwrap().is_some());
        gate.verify_ui_progress(cx);
        super::check_recovery_lease(&profile, true);
        let (new, _) = view.update(|window, cx| {
            panel.update(cx, |this, cx| {
                this.set_query("intermediate".into(), cx);
                this.set_query(query.into(), cx);
                this.retire(cx);
                this.activate(window, cx);
                this.worker.as_ref().unwrap().observe()
            })
        });
        view.run_until_parked();
        assert!(cancelled.load(Ordering::Acquire));
        assert_eq!(old.strong_count(), 0);
        assert!(new.upgrade().unwrap().lock().unwrap().is_none());
        view.update(|_, cx| {
            let this = panel.read(cx);
            assert!(this.running && this.results.is_none());
            assert_eq!(this.query, query);
        });
        gate.release();
        view.run_until_parked();
        assert_eq!(std::rc::Rc::strong_count(&gate.0), 1);
        assert!(new.upgrade().unwrap().lock().unwrap().is_some());
        view.update(|_, cx| {
            let this = panel.read(cx);
            assert!(!this.running && this.failure.is_none());
            assert_eq!(this.roots.len(), 4);
            assert_eq!(this.query, query);
            let [super::Row::Node { node, .. }] = this.rows.as_slice() else {
                panic!("expected a single search result for {query}");
            };
            assert_eq!(node.display_name, query);
        });
    }
    let (last, cancelled) = view.update(|window, cx| {
        let observer = panel.read(cx).worker.as_ref().unwrap().observe();
        window.remove_window();
        observer
    });
    let owner = panel.downgrade();
    // Flush deferred entity destruction after dropping the last handle.
    cx.update(|_| drop(panel));
    cx.run_until_parked();
    assert!(owner.upgrade().is_none());
    assert!(cancelled.load(Ordering::Acquire));
    assert_eq!(last.strong_count(), 0);
    super::check_recovery_lease(&profile, false);
}

#[gpui::test]
fn removed_window_retires_the_library_even_with_retained_panel_and_shell(cx: &mut TestAppContext) {
    let data = tempfile::tempdir().unwrap();
    let legacy = tempfile::tempdir().unwrap();
    let profile = Profile::at(data.path(), legacy.path()).unwrap();
    let (_dir, shell, mut view) =
        crate::test_support::open_score(cx, crate::test_support::SINE, true);
    let panel = view.update(|window, cx| {
        let panel = shell.read(cx).library_panels().unwrap().user.clone();
        panel.update(cx, |this, cx| {
            this.use_disposable(profile.clone());
            this.activate(window, cx);
        });
        panel
    });
    view.run_until_parked();
    super::check_recovery_lease(&profile, true);
    let (worker, cancelled) = view.update(|window, cx| {
        let observer = panel.read(cx).worker.as_ref().unwrap().observe();
        window.remove_window();
        observer
    });
    cx.run_until_parked();
    assert!(cancelled.load(std::sync::atomic::Ordering::Acquire));
    assert_eq!(worker.strong_count(), 0);
    assert!(cx.read(|cx| shell.read(cx).retired && panel.read(cx).worker.is_none()));
    super::check_recovery_lease(&profile, false);
}
