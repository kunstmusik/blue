mod flow;

use super::{Lane, Listing, Requests, Review, Tab, Uncertain, mount, worker::Worker};
use blue_host::libraries::{
    ShareAccount, ShareAccountState, ShareCategoryRef, ShareIdentity, ShareKind, SharePage,
    ShareRequest, ShareResource,
};
use gpui_kit::{
    self as gpui, App, AppContext, Context, Entity, IntoElement, Render, TestAppContext,
    VisualTestContext, Window, component::Root, div, px, size,
};

#[test]
fn a_superseded_detail_never_replaces_the_selected_resource() {
    let mut requests = Requests::default();
    let categories = requests.begin(Lane::Categories);
    let first = requests.begin(Lane::Detail);
    let second = requests.begin(Lane::Detail);
    assert!(!requests.accepts(Lane::Detail, first));
    assert!(requests.accepts(Lane::Detail, second));
    assert!(requests.accepts(Lane::Categories, categories));

    requests.cancel(&[Lane::Detail, Lane::Categories]);
    assert!(!requests.accepts(Lane::Detail, second));
    assert!(!requests.accepts(Lane::Categories, categories));
}

fn resource(id: u32) -> ShareResource {
    ShareResource {
        kind: ShareKind::Instrument,
        id,
        name: "A published instrument".into(),
        description: None,
        blue_type: None,
        created_at: None,
        category: ShareCategoryRef {
            id: 1,
            name: "Sources".into(),
        },
        author: ShareIdentity {
            id: "17".into(),
            name: "Author".into(),
            username: "author".into(),
        },
    }
}

#[test]
fn listing_appends_a_continuation_and_replaces_on_refresh() {
    let mut listing = Listing::default();
    for continuation in [false, true] {
        listing.append(
            SharePage {
                items: vec![resource(if continuation { 1 } else { 2 })],
                next_before_id: (!continuation).then_some(2),
            },
            continuation,
        );
    }
    assert_eq!(
        listing.items.iter().map(|item| item.id).collect::<Vec<_>>(),
        [2, 1]
    );
    assert_eq!(listing.cursor, None);

    listing.append(
        SharePage {
            items: vec![resource(3)],
            next_before_id: Some(3),
        },
        false,
    );
    assert_eq!(
        listing.items.iter().map(|item| item.id).collect::<Vec<_>>(),
        [3]
    );
    assert_eq!(listing.cursor, Some(3));
}

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[gpui::test]
fn cancelling_remove_review_preserves_selection_and_waits_for_same_kind_reconciliation(
    cx: &mut TestAppContext,
) {
    crate::test_support::init(cx);
    let window = cx.open_window(size(px(960.), px(640.)), |window, cx| {
        let body = cx.new(|_| Empty);
        Root::new(body, window, cx)
    });
    let mut view = VisualTestContext::from_window(window.into(), cx);
    let dialog = view.update(|window, cx| mount(None, None, window, cx));
    view.run_until_parked();
    crate::style::probe::Probe::assert_named_dialog(&mut view, "Blue Share");
    let frame = view.debug_bounds("dialog-0").unwrap();
    let body = view.debug_bounds("blue-share-dialog").unwrap();
    assert!((body.top() - frame.top() - px(40.)).abs() <= px(2.));
    assert!(body.left() >= frame.left() && body.right() <= frame.right());
    let close = |view: &mut VisualTestContext| {
        view.update(|window, _| {
            gpui::base::test_support::find(window, &[], &"share-close".into()).unwrap()
        })
    };
    let button = close(&mut view);
    assert_eq!(button.label(), Some("Close Blue Share"));
    assert!(button.visible() && body.contains(&button.bounds().bottom_right()));
    assert_ne!(button.disabled(), Some(true));
    view.update(|window, cx| {
        dialog.update(cx, |this, cx| {
            let item = resource(18);
            let key = item.key();
            this.tab = Tab::Manage;
            this.account = Some(ShareAccount {
                state: ShareAccountState::SignedIn,
                account_epoch: 1,
                user: Some(item.author.clone()),
                expires_at: None,
            });
            this.owned = Some(key);
            this.mine.items.push(item);
            this.uncertain = Some(Uncertain::Remove(key));

            this.review_remove(window, cx);
            assert!(this.review.is_none());
            this.mine_complete = true;
            this.kind = ShareKind::Effect;
            this.review_remove(window, cx);
            assert!(this.review.is_none());

            this.kind = ShareKind::Instrument;
            this.review_remove(window, cx);
            assert!(
                matches!(this.review, Some(Review::Remove { key: target, .. }) if key == target)
            );
        });
    });
    view.run_until_parked();
    crate::style::probe::Probe::assert_named_dialog(&mut view, "Remove Submission");
    let review = view.debug_bounds("share-confirmation").unwrap();
    let frame = view.debug_bounds("dialog-1").unwrap();
    assert!(review.top() >= frame.top() + px(44.));
    view.update(|window, cx| {
        dialog.update(cx, |this, cx| {
            this.dismiss(window, cx);
            assert!(this.review.is_none());
            assert!(this.id.is_some());
            assert_eq!(this.owned, Some(resource(18).key()));
            assert!(this.write.is_none());
            this.write = Some(super::Write::Remove);
            cx.notify();
        });
    });
    view.run_until_parked();
    assert_eq!(close(&mut view).disabled(), Some(true));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    crate::style::probe::Probe::assert_named_dialog(&mut view, "Blue Share");
}

#[gpui::test]
fn closing_the_host_keeps_confirmed_sign_out_behind_a_delayed_read(cx: &mut TestAppContext) {
    use super::{
        Source,
        worker::{Job, Worker},
    };
    use blue_host::libraries::{Profile, ShareRequest};

    crate::test_support::init(cx);
    let paths = tempfile::tempdir().unwrap();
    let window = cx.open_window(size(px(960.), px(640.)), |window, cx| {
        let body = cx.new(|_| Empty);
        Root::new(body, window, cx)
    });
    let mut view = VisualTestContext::from_window(window.into(), cx);
    let worker = view.update(|window, cx| {
        let source = Source::Disposable {
            profile: Profile {
                database: paths.path().join("test.sqlite"),
                legacy: paths.path().join("legacy"),
                state: paths.path().join("state.json"),
            },
            share_origin: None,
        };
        let background = cx.background_executor().clone();
        let worker = cx.new(|_| Worker::new(source, background));
        worker.update(cx, |worker, _| worker.hold_for_test());
        let dialog = mount(Some(worker.clone()), None, window, cx);
        dialog.update(cx, |this, cx| {
            this.ready = true;
            this.account = Some(ShareAccount {
                state: ShareAccountState::SignedIn,
                account_epoch: 1,
                user: Some(resource(1).author),
                expires_at: None,
            });
            this.categories(cx);
            this.sign_out(window, cx);
        });
        window.remove_window();
        worker
    });
    view.run_until_parked();
    view.cx.update(|cx| {
        let jobs = worker.update(cx, |worker, cx| worker.take_ready_for_test(cx));
        assert!(matches!(
            jobs.as_slice(),
            [
                Job::Share(ShareRequest::SignOut),
                Job::Share(ShareRequest::Close)
            ]
        ));
    });
}

#[gpui::test]
fn switching_kinds_drops_active_publication_state_and_preserves_unconfirmed_draft(
    cx: &mut TestAppContext,
) {
    use super::UncertainDraft;
    use blue_host::libraries::{ShareCategory, ShareSource};

    crate::test_support::init(cx);
    let window = cx.open_window(size(px(960.), px(640.)), |window, cx| {
        let body = cx.new(|_| Empty);
        Root::new(body, window, cx)
    });
    let mut view = VisualTestContext::from_window(window.into(), cx);
    view.update(|window, cx| {
        mount(None, None, window, cx).update(cx, |this, cx| {
            this.ready = true;
            this.tab = Tab::Export;
            this.categories.push(ShareCategory {
                id: 1,
                kind: ShareKind::Instrument,
                parent_id: None,
                name: "Sources".into(),
                description: None,
            });
            this.export.source = Some(ShareSource {
                source_token: "old".into(),
                kind: ShareKind::Instrument,
                name: "Fixture".into(),
                blue_type: None,
                description_seed: String::new(),
                byte_length: 20,
            });
            this.export.destination = Some(1);
            this.uncertain = Some(Uncertain::Publish(ShareKind::Instrument));
            this.uncertain_draft = Some(UncertainDraft {
                kind: ShareKind::Instrument,
                destination: Some(1),
                revision: 2,
                node_id: "original".into(),
                description: "Original reviewed description".into(),
            });

            this.select_kind(ShareKind::Effect, window, cx);
            assert!(this.export.source.is_none());
            assert!(this.export.destination.is_none());
            assert!(matches!(
                this.uncertain,
                Some(Uncertain::Publish(ShareKind::Instrument))
            ));
            assert_eq!(
                this.uncertain_draft.as_ref().unwrap().description,
                "Original reviewed description"
            );
            assert!(!this.can_publish(cx));
            this.mine.cursor = Some(13);
            let stale = this.requests.begin(Lane::Mine);
            this.invalidate_mine();
            assert!(!this.requests.accepts(Lane::Mine, stale));
            assert_eq!(this.mine.cursor, None);
            this.finish_mine(cx);
            assert!(!this.mutation_available());
            this.kind = ShareKind::Instrument;
            this.finish_mine(cx);
            this.kind = ShareKind::Effect;
            this.mine_complete = false;
            assert!(this.mutation_available());
            assert!(this.uncertain_draft.is_some());
        });
    });
}

fn held_worker(path: &std::path::Path, cx: &mut App) -> Entity<Worker> {
    use super::Source;
    use blue_host::libraries::Profile;

    let background = cx.background_executor().clone();
    let worker = cx.new(|_| {
        Worker::new(
            Source::Disposable {
                profile: Profile {
                    database: path.join("fixture.sqlite"),
                    state: path.join("state.json"),
                    legacy: path.join("legacy"),
                },
                share_origin: None,
            },
            background,
        )
    });
    worker.update(cx, |worker, _| worker.hold_for_test());
    worker
}

fn signed_in_account(id: &str, epoch: u64) -> ShareAccount {
    ShareAccount {
        state: ShareAccountState::SignedIn,
        user: Some(ShareIdentity {
            id: id.into(),
            name: format!("Fixture {id}"),
            username: id.into(),
        }),
        expires_at: None,
        account_epoch: epoch,
    }
}

#[gpui::test]
fn dismissing_a_queued_login_discards_the_credentials_and_leaves_the_helper_warm(
    cx: &mut TestAppContext,
) {
    use super::worker::Job;

    crate::test_support::init(cx);
    let folder = tempfile::tempdir().unwrap();
    let window = cx.open_window(size(px(960.), px(640.)), |window, cx| {
        let body = cx.new(|_| Empty);
        Root::new(body, window, cx)
    });
    let mut view = VisualTestContext::from_window(window.into(), cx);
    view.update(|window, cx| {
        let worker = held_worker(folder.path(), cx);
        let dialog = mount(Some(worker.clone()), None, window, cx);
        dialog.update(cx, |this, cx| {
            this.ready = true;
            this.tab = Tab::Manage;
            this.email.update(cx, |input, cx| {
                input.set_value("fixture@example.test", window, cx)
            });
            this.password
                .update(cx, |input, cx| input.set_value("fixture-only", window, cx));
            this.sign_in(window, cx);
            assert!(matches!(this.write, Some(super::Write::SignIn)));
            assert!(this.password.read(cx).value().is_empty());
            this.dismiss(window, cx);
            assert!(this.id.is_none());
        });
        let jobs = worker.update(cx, |worker, cx| worker.take_ready_for_test(cx));
        assert!(matches!(jobs.as_slice(), [Job::Share(ShareRequest::Close)]));
    });
}

#[gpui::test]
fn dismissing_dispatched_login_retires_client_before_reopen_and_keeps_uncertainty(
    cx: &mut TestAppContext,
) {
    use super::worker::Job;

    crate::test_support::init(cx);
    let folder = tempfile::tempdir().unwrap();
    let window = cx.open_window(size(px(960.), px(640.)), |window, cx| {
        let body = cx.new(|_| Empty);
        Root::new(body, window, cx)
    });
    let mut view = VisualTestContext::from_window(window.into(), cx);
    view.update(|window, cx| {
        let worker = held_worker(folder.path(), cx);
        let dialog = mount(Some(worker.clone()), None, window, cx);
        let key = resource(18).key();
        worker.update(cx, |worker, _| {
            worker
                .uncertain
                .insert("previous-owner".into(), Uncertain::Remove(key));
        });
        dialog.update(cx, |this, cx| {
            this.requests.pending.clear();
            this.write = Some(super::Write::SignIn);
            this.request(
                Lane::Write,
                Job::SignIn {
                    owner: cx.entity_id(),
                    email: "fixture@example.test".into(),
                    password: "fixture-only".into(),
                },
                |_, _, _, _| panic!("A retired login reply reached its former dialog"),
                cx,
            );
        });
        let (job, finish) = worker
            .update(cx, |worker, cx| worker.take_dispatched_for_test(cx))
            .unwrap();
        assert!(matches!(job, Job::SignIn { owner, .. } if owner == dialog.entity_id()));
        worker.update(cx, |worker, _| {
            worker.hold_sign_in_for_test(dialog.entity_id())
        });
        dialog.update(cx, |this, cx| this.dismiss(window, cx));

        let replacement = mount(Some(worker.clone()), None, window, cx);
        replacement.update(cx, |this, cx| this.connect(cx));
        finish(
            Ok(super::Reply::Share(
                blue_host::libraries::ShareResponse::Account(signed_in_account("retired-owner", 1)),
            )),
            cx,
        );
        assert!(!replacement.read(cx).signed_in());
        let jobs = worker.update(cx, |worker, cx| worker.take_ready_for_test(cx));
        assert!(matches!(
            jobs.as_slice(),
            [
                Job::RetireLogin,
                Job::Share(ShareRequest::Close),
                Job::Share(ShareRequest::Open)
            ]
        ));
        assert!(matches!(
            worker.read(cx).uncertain.get("previous-owner").copied(),
            Some(Uncertain::Remove(target)) if target == key
        ));
    });
}

#[gpui::test]
fn replacing_an_account_clears_only_private_state_and_fences_old_replies(cx: &mut TestAppContext) {
    use super::{Reply, worker::Job};
    use blue_host::libraries::{ShareOutcome, ShareResponse};

    crate::test_support::init(cx);
    let folder = tempfile::tempdir().unwrap();
    let window = cx.open_window(size(px(960.), px(640.)), |window, cx| {
        let body = cx.new(|_| Empty);
        Root::new(body, window, cx)
    });
    let mut view = VisualTestContext::from_window(window.into(), cx);
    let (dialog, old_mine, old_mutation, key) = view.update(|window, cx| {
        let worker = held_worker(folder.path(), cx);
        let dialog = mount(Some(worker.clone()), None, window, cx);
        let key = resource(7).key();
        dialog.update(cx, |this, cx| {
            this.ready = true;
            this.set_account(signed_in_account("A", 1), window, cx);
            this.tab = Tab::Manage;
            this.selected = Some(key);
            this.public.items.push(resource(7));
            this.mine.items.push(resource(7));
            this.owned = Some(key);
            this.review_remove(window, cx);
            assert!(this.review_account.is_some());
            this.request(
                Lane::Mine,
                Job::Share(ShareRequest::Mine {
                    kind: key.kind,
                    before_id: None,
                }),
                |_, _, _, _| panic!("An old private reply reached the replacement account"),
                cx,
            );
        });
        let (_, old_mine) = worker
            .update(cx, |worker, cx| worker.take_dispatched_for_test(cx))
            .unwrap();
        dialog.update(cx, |this, cx| {
            // Refreshing display metadata in the same epoch keeps valid private state.
            let mut renamed = signed_in_account("A", 1);
            renamed.user.as_mut().unwrap().name = "Updated display name".into();
            this.set_account(renamed, window, cx);
            assert!(this.review.is_some());
            assert_eq!(this.mine.items.len(), 1);

            // Reauthenticating as the same identity retires owner-only views.
            this.set_account(signed_in_account("A", 2), window, cx);
            assert!(this.mine.items.is_empty());
            assert!(this.owned.is_none());
            assert!(this.review.is_none());
            assert!(this.review_account.is_none());
            assert_eq!(this.public.items.len(), 1);
            assert_eq!(this.selected, Some(key));
            this.write = Some(super::Write::Remove);
            this.request(
                Lane::Write,
                Job::Share(ShareRequest::Remove { key }),
                |_, _, _, _| panic!("An old mutation reply reached the replacement account"),
                cx,
            );
        });
        let (_, old_mutation) = worker
            .update(cx, |worker, cx| worker.take_dispatched_for_test(cx))
            .unwrap();

        dialog.update(cx, |this, cx| {
            this.set_account(signed_in_account("A", 3), window, cx);
            this.mine_complete = true;
            this.mine.cursor = Some(5);
        });
        (dialog, old_mine, old_mutation, key)
    });
    view.cx.update(|cx| {
        old_mine(
            Ok(Reply::Share(ShareResponse::Page(SharePage {
                items: vec![resource(7)],
                next_before_id: None,
            }))),
            cx,
        );
        old_mutation(
            Err(super::worker::Failure::Remote(
                blue_host::libraries::ShareError {
                    code: "unconfirmed".into(),
                    message: "Fixture operation unconfirmed".into(),
                    outcome: Some(ShareOutcome::Unknown),
                    status: None,
                    retry_after_seconds: None,
                },
            )),
            cx,
        );
    });
    view.update(|window, cx| {
        dialog.update(cx, |this, cx| {
            assert!(!this.mutation_available());
            assert!(!this.mine_complete);
            assert!(this.mine.cursor.is_none());
            assert!(matches!(this.uncertain, Some(Uncertain::Remove(target)) if target == key));
            this.set_account(signed_in_account("B", 4), window, cx);
            assert_eq!(this.account_scope().unwrap().owner, "B");
            assert!(this.mine.items.is_empty());
            assert!(this.uncertain.is_none());
            assert!(this.write.is_none());
            assert_eq!(this.public.items.len(), 1);
            this.set_account(signed_in_account("A", 5), window, cx);
            assert!(matches!(this.uncertain, Some(Uncertain::Remove(target)) if target == key));
        });
    });
}

#[gpui::test]
fn sign_out_timeout_keeps_remote_warning_until_explicit_retry(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let folder = tempfile::tempdir().unwrap();
    let window = cx.open_window(size(px(960.), px(640.)), |window, cx| {
        let body = cx.new(|_| Empty);
        Root::new(body, window, cx)
    });
    let mut view = VisualTestContext::from_window(window.into(), cx);
    let (worker, dialog, complete) = view.update(|window, cx| {
        let worker = held_worker(folder.path(), cx);
        let dialog = mount(Some(worker.clone()), None, window, cx);
        dialog.update(cx, |this, cx| {
            this.ready = true;
            this.set_account(signed_in_account("A", 1), window, cx);
            this.tab = Tab::Manage;
            this.sign_out(window, cx);
        });
        let (job, complete) = worker
            .update(cx, |worker, cx| worker.take_dispatched_for_test(cx))
            .unwrap();
        assert!(matches!(
            job,
            super::worker::Job::Share(ShareRequest::SignOut)
        ));
        (worker, dialog, complete)
    });
    view.cx.update(|cx| {
        complete(
            Err(super::worker::Failure::Host(
                blue_host::libraries::Error::Io(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "timed out",
                )),
            )),
            cx,
        );
        let state = dialog.read(cx);
        assert!(!state.ready && !state.signed_in());
        assert!(state.open_error.is_some());
        assert!(
            state
                .account_notice
                .as_ref()
                .unwrap()
                .contains("Remote revocation")
        );
        assert!(!state.busy(Lane::Open));
        assert!(
            worker
                .update(cx, |worker, cx| worker.take_ready_for_test(cx))
                .is_empty()
        );
    });
}

#[gpui::test]
fn without_desktop_frames_the_dialog_stays_below_the_title_bar(cx: &mut TestAppContext) {
    let (_dir, _, mut view) = crate::test_support::open_score(cx, crate::test_support::SINE, true);
    crate::window_frame::tests::decorate(&mut view, Default::default());
    view.update(|window, cx| {
        mount(None, None, window, cx);
    });
    view.run_until_parked();
    crate::window_frame::tests::assert_dialog_stays_below_the_bar(&mut view);
}

#[gpui::test]
fn share_segments_at_maximum_zoom_stay_clear_of_close(cx: &mut TestAppContext) {
    use gpui::base::test_support::find;
    let (_dir, _, mut view) = crate::test_support::open_score(cx, crate::test_support::SINE, true);
    view.simulate_resize(size(px(900.), px(650.)));
    for _ in 0..20 {
        view.dispatch_action(crate::zoom::ZoomIn);
    }
    view.run_until_parked();
    assert_eq!(view.read(crate::zoom::percent), 300);
    view.update(|window, cx| {
        mount(None, None, window, cx).update(cx, |this, cx| {
            this.ready = true;
            cx.notify();
        });
    });
    view.run_until_parked();
    crate::style::probe::Probe::assert_named_dialog(&mut view, "Blue Share");
    let frame = view.debug_bounds("dialog-0").unwrap();
    let close = view.update(|window, _| {
        let controls = [
            "share-close",
            "share-instruments",
            "share-effects",
            "share-sounds",
            "share-import",
            "share-export",
            "share-manage",
        ]
        .map(|id| find(window, &[], &id.into()).expect(id));
        let bounds = controls.each_ref().map(|control| control.bounds());
        for (index, control) in controls.iter().enumerate() {
            let b = bounds[index];
            assert!(
                control.visible()
                    && !b.is_empty()
                    && frame.contains(&b.origin)
                    && frame.contains(&b.bottom_right()),
                "{index}: {bounds:?} in {frame:?}"
            );
            assert!(
                bounds[..index].iter().all(|other| !b.intersects(other)),
                "{index}: overlapping controls {bounds:?}"
            );
        }
        bounds[0].center()
    });
    view.simulate_click(close, gpui::Modifiers::default());
    view.run_until_parked();
    assert!(view.debug_bounds("blue-share-dialog").is_none());
}
