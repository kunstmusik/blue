//! Blue Share has one transient modal and one host-side account session per
//! profile. The dialog owns its selection, drafts and request receipts.
mod actions;
mod view;
mod worker;

#[cfg(test)]
mod tests;

use super::{Libraries, worker::Source};
use crate::style::{palette, unit};
use blue_host::libraries::{
    ShareAccount, ShareAccountState, ShareCategory, ShareKey, ShareKind, SharePage, ShareRequest,
    ShareResource, ShareSource,
};
use gpui_kit::{
    component::{
        WindowExt as _,
        dialog::DialogId,
        input::{InputEvent, InputState, TextareaState},
    },
    *,
};
use std::collections::{HashMap, HashSet};
use worker::{Job, Reply, Worker};

struct Session {
    source: Source,
    worker: Entity<Worker>,
    dialog: WeakEntity<ShareDialog>,
}

impl Global for Session {}

pub(in crate::workbench) fn open(
    source: Source,
    library: Option<Entity<Libraries>>,
    window: &mut Window,
    cx: &mut App,
) {
    let existing = cx.try_global::<Session>();
    if let Some(dialog) = existing.and_then(|session| session.dialog.upgrade())
        && dialog.read(cx).id.is_some()
    {
        if !existing.is_some_and(|session| worker::same_profile(&session.source, &source)) {
            return;
        }
        let host = dialog.read(cx).host;
        if host == window.window_handle() {
            return;
        }
        if host
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            return;
        }
        dialog.update(cx, |dialog, cx| dialog.close_session(cx.entity_id(), cx));
    }
    let worker = cx
        .try_global::<Session>()
        .filter(|session| worker::same_profile(&session.source, &source))
        .map(|session| session.worker.clone())
        .unwrap_or_else(|| {
            let background = cx.background_executor().clone();
            cx.new(|_| Worker::new(source.clone(), background))
        });
    let dialog = mount(Some(worker.clone()), library, window, cx);
    cx.set_global(Session {
        source,
        worker,
        dialog: dialog.downgrade(),
    });
    dialog.update(cx, |dialog, cx| dialog.connect(cx));
}

fn mount(
    worker: Option<Entity<Worker>>,
    library: Option<Entity<Libraries>>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ShareDialog> {
    let dialog = cx.new(|cx| ShareDialog::new(worker, library, window, cx));
    let body = dialog.clone();
    let id = window.open_dialog(cx, move |dialog, window, _| {
        let cancel = body.downgrade();
        let rem = window.rem_size();
        let width = (window.viewport_size().width * 0.9).min(unit(1152.).to_pixels(rem));
        crate::style::dialog(dialog)
            .centered()
            .title("Blue Share")
            .w(width)
            .h(crate::window_frame::dialog_height(
                window.viewport_size().height * 0.85,
                px(2.),
                window,
            ))
            .pt(unit(12.))
            .pb_0()
            .overflow_hidden()
            .close_button(false)
            .on_ok(|_, _, _| false)
            .on_cancel(move |_, window, cx| {
                _ = cancel.update(cx, |body, cx| body.dismiss(window, cx));
                false
            })
            .content({
                let body = body.clone();
                move |content, _, _| content.min_h_0().p_0().child(body.clone())
            })
    });
    dialog.update(cx, |body, _| body.id = Some(id));
    dialog
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Import,
    Export,
    Manage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Lane {
    Open,
    Categories,
    Public,
    Detail,
    Library,
    Prepare,
    Mine,
    Write,
}

#[derive(Default)]
struct Requests {
    latest: u64,
    pending: HashMap<Lane, u64>,
}

impl Requests {
    fn begin(&mut self, lane: Lane) -> u64 {
        self.latest += 1;
        self.pending.insert(lane, self.latest);
        self.latest
    }

    fn accepts(&self, lane: Lane, ticket: u64) -> bool {
        self.pending.get(&lane) == Some(&ticket)
    }

    fn cancel(&mut self, lanes: &[Lane]) {
        for lane in lanes {
            self.pending.remove(lane);
        }
    }
}

#[derive(Default)]
struct Listing {
    items: Vec<ShareResource>,
    cursor: Option<u32>,
    problem: Option<String>,
}

impl Listing {
    fn append(&mut self, page: SharePage, continuation: bool) {
        if !continuation {
            self.items.clear();
        }
        self.items.extend(page.items);
        self.cursor = page.next_before_id;
        self.problem = None;
    }
}

#[derive(Clone, PartialEq, Eq)]
struct AccountScope {
    owner: String,
    epoch: u64,
}

impl AccountScope {
    fn from_snapshot(account: &ShareAccount) -> Option<Self> {
        if account.state != ShareAccountState::SignedIn {
            return None;
        }
        let owner = &account.user.as_ref()?.id;
        (!owner.trim().is_empty()).then(|| Self {
            owner: owner.clone(),
            epoch: account.account_epoch,
        })
    }
}

#[derive(Clone)]
enum Review {
    Publish {
        name: String,
        token: String,
        category: u32,
        description: String,
    },
    Remove {
        name: String,
        key: ShareKey,
    },
}

#[derive(Clone, Copy)]
enum Write {
    SignIn,
    SignOut,
    Import,
    Publish,
    Remove,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Uncertain {
    Publish(ShareKind),
    Remove(ShareKey),
}

impl Uncertain {
    fn kind(self) -> ShareKind {
        match self {
            Self::Publish(kind) => kind,
            Self::Remove(key) => key.kind,
        }
    }
}

#[derive(Default)]
struct Export {
    library_root: Option<blue_host::libraries::Node>,
    folders: HashMap<String, Vec<blue_host::libraries::Node>>,
    expanded: HashSet<String>,
    library_error: Option<String>,
    selected: Option<(String, u64)>,
    source: Option<ShareSource>,
    destination: Option<u32>,
    success: Option<String>,
    problem: Option<String>,
    terms: bool,
}

#[derive(Clone)]
struct UncertainDraft {
    kind: ShareKind,
    node_id: String,
    revision: u64,
    destination: Option<u32>,
    description: String,
}

struct ShareDialog {
    host: AnyWindowHandle,
    id: Option<DialogId>,
    worker: Option<Entity<Worker>>,
    library: Option<WeakEntity<Libraries>>,
    ready: bool,
    open_error: Option<String>,
    account: Option<ShareAccount>,
    account_notice: Option<String>,
    tab: Tab,
    kind: ShareKind,
    requests: Requests,
    categories: Vec<ShareCategory>,
    category_error: Option<String>,
    category: Option<u32>,
    expanded: HashSet<u32>,
    public: Listing,
    selected: Option<ShareKey>,
    detail: Option<ShareResource>,
    detail_error: Option<String>,
    import_feedback: Option<(bool, String)>,
    mine: Listing,
    owned: Option<ShareKey>,
    manage_feedback: Option<(bool, String)>,
    export: Export,
    write: Option<Write>,
    review: Option<Review>,
    review_account: Option<AccountScope>,
    review_id: Option<DialogId>,
    uncertain: Option<Uncertain>,
    uncertain_draft: Option<UncertainDraft>,
    reauth_export: Option<(String, UncertainDraft, Option<String>)>,
    mine_complete: bool,
    email: Entity<InputState>,
    password: Entity<InputState>,
    description: Entity<TextareaState>,
    _subscriptions: Vec<Subscription>,
    password_subscriptions: Option<[Subscription; 2]>,
}

impl ShareDialog {
    fn new(
        worker: Option<Entity<Worker>>,
        library: Option<Entity<Libraries>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let email = cx.new(|cx| InputState::new(window, cx).placeholder("you@example.com"));
        let password = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Password")
        });
        let description = cx.new(|cx| {
            TextareaState::new(window, cx).rows(4).placeholder(
                "Enter a description for the community (instructions, parameters, credits)…",
            )
        });
        let owner = cx.entity_id();
        let subscriptions = vec![
            cx.observe(&email, |_, _, cx| cx.notify()),
            crate::workbench::listeners::listen(cx, &email, window, Self::enter_sign_in),
            cx.observe(&description, |_, _, cx| cx.notify()),
            cx.on_release(move |dialog, cx| dialog.close_session(owner, cx)),
        ];
        let password_subscriptions = Some(Self::watch_password(&password, window, cx));
        Self {
            host: window.window_handle(),
            id: None,
            worker,
            library: library.map(|library| library.downgrade()),
            ready: false,
            open_error: None,
            account: None,
            account_notice: None,
            tab: Tab::Import,
            kind: ShareKind::Instrument,
            requests: Requests::default(),
            categories: Vec::new(),
            category_error: None,
            category: None,
            expanded: HashSet::new(),
            public: Listing::default(),
            selected: None,
            detail: None,
            detail_error: None,
            import_feedback: None,
            mine: Listing::default(),
            owned: None,
            manage_feedback: None,
            export: Export::default(),
            write: None,
            review: None,
            review_account: None,
            review_id: None,
            uncertain: None,
            uncertain_draft: None,
            reauth_export: None,
            mine_complete: false,
            email,
            password,
            description,
            _subscriptions: subscriptions,
            password_subscriptions,
        }
    }

    fn enter_sign_in(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::PressEnter { .. }) {
            self.sign_in(window, cx);
        }
    }

    fn watch_password(
        password: &Entity<InputState>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 2] {
        [
            cx.observe(password, |_, _, cx| cx.notify()),
            crate::workbench::listeners::listen(cx, password, window, Self::enter_sign_in),
        ]
    }

    fn observe_password(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.password_subscriptions = Some(Self::watch_password(&self.password, window, cx));
    }

    fn close_session(&mut self, owner: EntityId, cx: &mut App) {
        self.id = None;
        if let Some(worker) = self.worker.take() {
            worker.update(cx, |worker, cx| {
                worker.close_dialog(owner, cx);
            });
        }
    }

    fn can_dismiss(&self) -> bool {
        matches!(self.write, None | Some(Write::SignIn))
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_dismiss() || self.host != window.window_handle() {
            return;
        }
        if self.review.is_some() {
            self.close_review(window, cx);
        } else if let Some(id) = self.id {
            self.close_session(cx.entity_id(), cx);
            window.close_dialog_by_id(id, cx);
        }
    }

    fn close_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.review = None;
        self.review_account = None;
        if let Some(id) = self.review_id.take() {
            window.close_dialog_by_id(id, cx);
        }
        cx.notify();
    }

    fn signed_in(&self) -> bool {
        self.account_scope().is_some()
    }

    fn account_scope(&self) -> Option<AccountScope> {
        self.account.as_ref().and_then(AccountScope::from_snapshot)
    }

    fn busy(&self, lane: Lane) -> bool {
        self.requests.pending.contains_key(&lane)
    }

    fn request(
        &mut self,
        lane: Lane,
        job: Job,
        complete: impl FnOnce(&mut Self, worker::Result, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(worker) = &self.worker else {
            return;
        };
        let can_run = cx.weak_entity();
        let dialog = cx.weak_entity();
        let host = self.host;
        let local = self.library.clone();
        let owner = cx.entity_id();
        let signing_in = matches!(job, Job::SignIn { .. });
        let private_read = matches!(lane, Lane::Mine | Lane::Prepare | Lane::Library);
        let account_bound_read = private_read || matches!(job, Job::Share(ShareRequest::Account));
        let account = self.account_scope();
        let protected = match &job {
            Job::Share(ShareRequest::Publish { .. }) => Some(Uncertain::Publish(self.kind)),
            Job::Share(ShareRequest::Remove { key }) => Some(Uncertain::Remove(*key)),
            _ => None,
        };
        if (private_read || protected.is_some()) && account.is_none() {
            return;
        }
        let ticket = self.requests.begin(lane);
        let dispatch_account = if account_bound_read {
            account.clone()
        } else {
            None
        };
        let private_reply = account_bound_read || protected.is_some();
        let session = worker.downgrade();
        let importing = matches!(job, Job::Share(ShareRequest::Import { .. }));
        let source = importing.then(|| worker.read(cx).source.clone());
        worker.update(cx, |worker, cx| {
            worker.submit(
                job,
                move |cx| {
                    (lane == Lane::Write && !signing_in)
                        || can_run.upgrade().is_some_and(|dialog| {
                            let dialog = dialog.read(cx);
                            dialog.id.is_some()
                                && dialog.requests.accepts(lane, ticket)
                                && (!account_bound_read
                                    || dialog.account_scope() == dispatch_account)
                        })
                },
                move |result, cx| {
                    if let (Some(account), Some(protected)) = (&account, protected) {
                        _ = session.update(cx, |session, _| {
                            if actions::unknown(&result) {
                                session.uncertain.insert(account.owner.clone(), protected);
                            } else if matches!(
                                &result,
                                Ok(Reply::Share(
                                    blue_host::libraries::ShareResponse::Published(_)
                                        | blue_host::libraries::ShareResponse::Removed { .. }
                                ))
                            ) {
                                session.uncertain.remove(&account.owner);
                            }
                        });
                    }
                    let import_may_have_committed = importing
                        && match &result {
                            Ok(Reply::Share(blue_host::libraries::ShareResponse::Imported(_))) => {
                                true
                            }
                            Err(worker::Failure::Remote(error)) => {
                                error.outcome == Some(blue_host::libraries::ShareOutcome::Unknown)
                            }
                            _ => false,
                        };
                    if import_may_have_committed && let Some(source) = source {
                        source.notify_write(cx);
                        if let Some(library) = local.as_ref() {
                            _ = library.update(cx, |library, cx| library.refresh_after_save(cx));
                        }
                    }
                    let delivered = host.update(cx, |_, window, cx| {
                        dialog.update(cx, |dialog, cx| {
                            if dialog.id.is_none() || !dialog.requests.accepts(lane, ticket) {
                                return false;
                            }
                            dialog.requests.cancel(&[lane]);
                            if private_reply && dialog.account_scope() != account {
                                if lane == Lane::Write {
                                    dialog.write = None;
                                    // The receipt belongs to the prior session. An unknown
                                    // outcome still blocks retries by the same account.
                                    if let (Some(prior), Some(current), Some(operation)) =
                                        (account.as_ref(), dialog.account_scope(), protected)
                                        && current.owner == prior.owner
                                        && actions::unknown(&result)
                                    {
                                        dialog.invalidate_mine();
                                        dialog.uncertain = Some(operation);
                                    }
                                }
                                cx.notify();
                                return false;
                            }

                            let disconnected = result
                                .as_ref()
                                .err()
                                .filter(|error| error.disconnected())
                                .map(worker::Failure::message);
                            complete(dialog, result, window, cx);
                            if let Some(problem) = disconnected {
                                dialog.ready = false;
                                dialog.open_error = Some(problem);
                                dialog.lose_account(window, cx);
                                dialog
                                    .requests
                                    .pending
                                    .retain(|lane, _| *lane == Lane::Write);
                            }
                            cx.notify();
                            true
                        })
                    });
                    if signing_in && !matches!(delivered, Ok(Ok(true))) {
                        _ = session.update(cx, |worker, _| worker.retire_sign_in(owner));
                    }
                },
                cx,
            );
        });
        cx.notify();
    }
}
