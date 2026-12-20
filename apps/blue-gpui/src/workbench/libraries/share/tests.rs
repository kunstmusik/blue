mod flow;

use super::{Lane, Listing, Requests, Review, Tab, Uncertain, mount};
use blue_host::libraries::{
    ShareAccount, ShareAccountState, ShareCategoryRef, ShareIdentity, ShareKind, SharePage,
    ShareResource,
};
use gpui_kit::{
    self as gpui, AppContext, Context, IntoElement, Render, TestAppContext, VisualTestContext,
    Window, component::Root, div, px, size,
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
    view.update(|window, cx| {
        let dialog = mount(None, None, window, cx);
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
            this.dismiss(window, cx);
            assert!(this.review.is_none());
            assert!(this.id.is_some());
            assert_eq!(this.owned, Some(key));
            assert!(this.write.is_none());
        });
    });
}

#[gpui::test]
fn closing_the_host_keeps_confirmed_sign_out_behind_a_delayed_read(cx: &mut TestAppContext) {
    use super::{
        Source,
        worker::{Job, Worker},
    };
    use blue_host::libraries::{Profile, Runtime, ShareRequest};

    crate::test_support::init(cx);
    let paths = tempfile::tempdir().unwrap();
    let window = cx.open_window(size(px(960.), px(640.)), |window, cx| {
        let body = cx.new(|_| Empty);
        Root::new(body, window, cx)
    });
    let mut view = VisualTestContext::from_window(window.into(), cx);
    let worker = view.update(|window, cx| {
        let source = Source::Disposable {
            runtime: Runtime {
                node: paths.path().join("node"),
                helper: paths.path().join("library-helper"),
            },
            profile: Profile {
                database: paths.path().join("test.sqlite"),
                legacy: paths.path().join("legacy"),
                state: paths.path().join("state.json"),
            },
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
            this.sign_out(cx);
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
