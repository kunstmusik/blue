use super::*;
use blue_host::libraries::{LibraryType, NodeKind, ShareOutcome, ShareResponse};
use worker::Failure;

const DESCRIPTION_LIMIT: usize = 65536;

impl ShareDialog {
    pub(super) fn connect(&mut self, cx: &mut Context<Self>) {
        self.open_error = None;
        self.request(
            Lane::Open,
            Job::Share(ShareRequest::Open),
            |this, result, window, cx| match result {
                Ok(Reply::Share(ShareResponse::Open(account))) => {
                    this.ready = true;
                    this.set_account(account, window, cx);
                    this.load_tab(cx);
                }
                result => this.open_error = Some(error(result)),
            },
            cx,
        );
    }

    pub(super) fn select_kind(
        &mut self,
        kind: ShareKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.ready || self.kind == kind || self.write.is_some() || self.review.is_some() {
            return;
        }
        self.kind = kind;
        self.requests.cancel(&[
            Lane::Categories,
            Lane::Public,
            Lane::Detail,
            Lane::Library,
            Lane::Prepare,
            Lane::Mine,
        ]);
        self.category = None;
        self.categories.clear();
        self.category_error = None;
        self.expanded.clear();
        self.public = Listing::default();
        self.clear_detail();
        self.mine = Listing::default();
        self.owned = None;
        self.mine_complete = false;
        self.manage_feedback = None;
        self.reset_export(window, cx);
        self.load_tab(cx);
    }

    pub(super) fn select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if !self.ready || self.tab == tab || self.write.is_some() || self.review.is_some() {
            return;
        }
        self.tab = tab;
        self.load_tab(cx);
    }

    fn load_tab(&mut self, cx: &mut Context<Self>) {
        match self.tab {
            Tab::Import => {
                if self.categories.is_empty() && !self.busy(Lane::Categories) {
                    self.categories(cx);
                }
                if self.public.items.is_empty() && !self.busy(Lane::Public) {
                    self.load_public(false, cx);
                }
            }
            Tab::Export if self.signed_in() => {
                if self.categories.is_empty() && !self.busy(Lane::Categories) {
                    self.categories(cx);
                }
                if self.export.library_root.is_none() && !self.busy(Lane::Library) {
                    self.load_library(cx);
                }
            }
            Tab::Manage if self.signed_in() && !self.busy(Lane::Mine) => self.load_mine(false, cx),
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn categories(&mut self, cx: &mut Context<Self>) {
        self.category_error = None;
        self.request(
            Lane::Categories,
            Job::Share(ShareRequest::Categories { kind: self.kind }),
            |this, result, _, _| match result {
                Ok(Reply::Share(ShareResponse::Categories(categories))) => {
                    this.expanded.extend(
                        categories
                            .iter()
                            .filter(|cat| cat.parent_id.is_none())
                            .map(|cat| cat.id),
                    );
                    this.categories = categories;
                }
                result => this.category_error = Some(error(result)),
            },
            cx,
        );
    }

    pub(super) fn pick_category(&mut self, id: Option<u32>, cx: &mut Context<Self>) {
        if self.write.is_some()
            || self.tab != Tab::Import
            || id == self.category
            || id.is_some_and(|id| !self.categories.iter().any(|category| category.id == id))
        {
            return;
        }
        self.category = id;
        self.public = Listing::default();
        self.clear_detail();
        self.load_public(false, cx);
    }

    fn clear_detail(&mut self) {
        self.requests.cancel(&[Lane::Detail]);
        self.selected = None;
        self.detail = None;
        self.detail_error = None;
        self.import_feedback = None;
    }

    pub(super) fn load_public(&mut self, more: bool, cx: &mut Context<Self>) {
        if self.write.is_some() || self.busy(Lane::Public) && more {
            return;
        }
        let request = match (self.category, more) {
            (None, false) => ShareRequest::Latest { kind: self.kind },
            (Some(category_id), _) => {
                if more && self.public.cursor.is_none() {
                    return;
                }
                ShareRequest::List {
                    kind: self.kind,
                    category_id: Some(category_id),
                    before_id: if more { self.public.cursor } else { None },
                }
            }
            (None, true) => return,
        };
        self.request(
            Lane::Public,
            Job::Share(request),
            move |this, result, _, _| match result {
                Ok(Reply::Share(ShareResponse::Page(page))) => this.public.append(page, more),
                result => this.public.problem = Some(error(result)),
            },
            cx,
        );
    }

    pub(super) fn load_detail(&mut self, key: ShareKey, cx: &mut Context<Self>) {
        if self.tab != Tab::Import
            || self.write.is_some()
            || !self
                .public
                .items
                .iter()
                .any(|resource| resource.key() == key)
        {
            return;
        }
        self.clear_detail();
        self.selected = Some(key);
        self.request(
            Lane::Detail,
            Job::Share(ShareRequest::Detail { key }),
            move |this, result, _, _| match result {
                Ok(Reply::Share(ShareResponse::Detail(detail))) if detail.key() == key => {
                    this.detail = Some(detail);
                }
                result => this.detail_error = Some(error(result)),
            },
            cx,
        );
    }

    fn local_busy(&self, cx: &App) -> bool {
        self.library
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .is_some_and(|library| {
                let library = library.read(cx);
                library.exchange_pending()
                    || library.organization_busy()
                    || library
                        .item
                        .as_ref()
                        .and_then(WeakEntity::upgrade)
                        .is_some_and(|item| item.read(cx).blocks_exchange(cx))
            })
    }

    pub(super) fn import(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.detail.as_ref().map(ShareResource::key) else {
            return;
        };
        if self.tab != Tab::Import || self.selected != Some(key) || self.write.is_some() {
            return;
        }
        if self.local_busy(cx) {
            self.import_feedback =
                Some((false, "Finish the pending library operation first.".into()));
            cx.notify();
            return;
        }
        self.import_feedback = None;
        self.write = Some(Write::Import);
        self.request(
            Lane::Write,
            Job::Share(ShareRequest::Import { key }),
            |this, result, _, _| {
                this.write = None;
                if matches!(&result, Ok(Reply::Share(ShareResponse::Imported(_))))
                    || unknown(&result)
                {
                    this.requests.cancel(&[Lane::Library]);
                    this.export.library_root = None;
                    this.export.folders.clear();
                    this.export.expanded.clear();
                    this.export.library_error = None;
                }
                this.import_feedback = Some(match result {
                    Ok(Reply::Share(ShareResponse::Imported(receipt))) => (
                        true,
                        format!("“{}” was imported to your library.", receipt.display_name),
                    ),
                    result => (false, error(result)),
                });
            },
            cx,
        );
    }

    pub(super) fn can_sign_in(&self, cx: &App) -> bool {
        let email = self.email.read(cx);
        let password = self.password.read(cx);
        self.write.is_none()
            && !email.is_composing()
            && !password.is_composing()
            && !email.value().trim().is_empty()
            && password.text().len() > 0
    }

    pub(super) fn sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab != Tab::Manage || self.signed_in() || !self.can_sign_in(cx) {
            return;
        }
        let email = self.email.read(cx).value().trim().to_owned();
        let password = self.password.read(cx).text().to_string();
        self.password = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Password")
        });
        self.observe_password(window, cx);
        self.account_notice = None;
        self.write = Some(Write::SignIn);
        self.request(
            Lane::Write,
            Job::SignIn {
                owner: cx.entity_id(),
                email,
                password,
            },
            |this, result, window, cx| {
                this.write = None;
                match result {
                    Ok(Reply::Share(ShareResponse::Account(account))) => {
                        let draft = this.reauth_export.take().filter(|(owner, _, _)| {
                            account.user.as_ref().is_some_and(|user| &user.id == owner)
                        });
                        this.set_account(account, window, cx);
                        if let Some((_, draft, problem)) = draft {
                            this.tab = Tab::Export;
                            if this.kind != draft.kind {
                                this.categories.clear();
                                this.category_error = None;
                                this.category = None;
                                this.expanded.clear();
                                this.public = Listing::default();
                                this.clear_detail();
                            }
                            this.kind = draft.kind;
                            this.set_description(&draft.description, window, cx);
                            this.export.destination = draft.destination;
                            this.export.problem = problem;
                            this.load_tab(cx);
                            if this.uncertain.is_some() {
                                this.uncertain_draft = Some(draft);
                            } else {
                                this.prepare_node(
                                    draft.node_id.clone(),
                                    draft.revision,
                                    Some(draft),
                                    cx,
                                );
                            }
                        } else {
                            this.load_tab(cx);
                        }
                    }
                    result => this.account_notice = Some(error(result)),
                }
            },
            cx,
        );
    }

    pub(super) fn sign_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.signed_in() || self.write.is_some() {
            return;
        }
        self.clear_account(window, cx);
        self.reauth_export = None;
        self.write = Some(Write::SignOut);
        self.request(
            Lane::Write,
            Job::Share(ShareRequest::SignOut),
            |this, result, _, cx| {
                this.write = None;
                match result {
                    Ok(Reply::Share(ShareResponse::SignedOut {
                        remote_revocation_confirmed,
                    })) => {
                        if !remote_revocation_confirmed {
                            this.account_notice = Some(
                                "Signed out locally. The server did not confirm session revocation."
                                    .into(),
                            );
                        }
                    }
                    result => {
                        let disconnected = result.as_ref().is_err_and(Failure::disconnected);
                        this.account_notice = Some(format!(
                            "Signed out locally. Remote revocation could not be confirmed. {}",
                            error(result)
                        ));
                        this.ready = false;
                        if !disconnected {
                            this.connect(cx);
                        }
                    }
                }
            },
            cx,
        );
    }

    pub(super) fn set_account(
        &mut self,
        account: ShareAccount,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let previous = self.account_scope();
        let next = AccountScope::from_snapshot(&account);
        if previous != next {
            if previous.is_some() {
                if next.is_none() {
                    self.lose_account(window, cx);
                } else {
                    self.clear_account(window, cx);
                    self.reauth_export = None;
                }
            }
            self.uncertain = next.as_ref().and_then(|scope| {
                self.worker
                    .as_ref()?
                    .read(cx)
                    .uncertain
                    .get(&scope.owner)
                    .copied()
            });
            self.mine_complete = false;
        }
        self.account = Some(account);
    }

    fn clear_uncertain(&mut self, cx: &mut App) {
        if let Some(worker) = &self.worker
            && let Some(user) = self
                .account
                .as_ref()
                .and_then(|account| account.user.as_ref())
        {
            worker.update(cx, |worker, _| {
                worker.uncertain.remove(&user.id);
            });
        }
        self.uncertain = None;
        self.uncertain_draft = None;
    }

    pub(super) fn lose_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let notice = self.account_notice.take();
        let draft = self
            .account
            .as_ref()
            .and_then(|account| account.user.as_ref())
            .and_then(|user| {
                self.export_draft(cx)
                    .or_else(|| self.uncertain_draft.clone())
                    .map(|draft| (user.id.clone(), draft, self.export.problem.clone()))
            });
        self.clear_account(window, cx);
        self.account_notice = notice;
        if draft.is_some() {
            self.reauth_export = draft;
        }
    }

    fn clear_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.review.is_some() {
            self.close_review(window, cx);
        }
        self.account = None;
        self.account_notice = None;
        self.mine = Listing::default();
        self.owned = None;
        self.mine_complete = false;
        self.manage_feedback = None;
        self.uncertain = None;
        self.uncertain_draft = None;
        self.requests
            .cancel(&[Lane::Open, Lane::Mine, Lane::Library, Lane::Prepare]);
        self.reset_export(window, cx);
    }

    fn check_account(&mut self, cx: &mut Context<Self>) {
        self.request(
            Lane::Open,
            Job::Share(ShareRequest::Account),
            |this, result, window, cx| {
                if let Ok(Reply::Share(ShareResponse::Account(account))) = result {
                    this.set_account(account, window, cx);
                }
            },
            cx,
        );
    }

    pub(super) fn load_library(&mut self, cx: &mut Context<Self>) {
        if !self.signed_in() {
            return;
        }
        let kind = match self.kind {
            ShareKind::Instrument => LibraryType::Instrument,
            ShareKind::Effect => LibraryType::Effect,
            ShareKind::SoundObject => LibraryType::SoundObject,
        };
        self.export.library_error = None;
        self.request(
            Lane::Library,
            Job::Root(kind),
            |this, result, _, cx| match result {
                Ok(Reply::Root(root)) => {
                    let id = root.id.clone();
                    this.export.library_root = Some(root);
                    this.open_folder(id, cx);
                }
                result => this.export.library_error = Some(error(result)),
            },
            cx,
        );
    }

    pub(super) fn open_folder(&mut self, id: String, cx: &mut Context<Self>) {
        if self.write.is_some() || self.busy(Lane::Library) {
            return;
        }
        if self.export.expanded.remove(&id) {
            cx.notify();
            return;
        }
        self.export.expanded.insert(id.clone());
        if self.export.folders.contains_key(&id) {
            cx.notify();
            return;
        }
        self.export.library_error = None;
        self.request(
            Lane::Library,
            Job::Children(id.clone()),
            move |this, result, _, _| match result {
                Ok(Reply::Children(children)) => {
                    this.export.folders.insert(id, children);
                }
                result => {
                    this.export.expanded.remove(&id);
                    this.export.library_error = Some(error(result));
                }
            },
            cx,
        );
    }

    pub(super) fn prepare(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.tab != Tab::Export
            || !self.signed_in()
            || self.write.is_some()
            || !self.mutation_available()
        {
            return;
        }
        let Some(node) = self
            .export
            .folders
            .values()
            .flatten()
            .find(|node| node.node_kind == NodeKind::Item && node.id == id)
        else {
            return;
        };
        let restore = self
            .export_draft(cx)
            .filter(|draft| draft.node_id == node.id);
        self.prepare_node(node.id.clone(), node.revision, restore, cx);
    }

    fn export_draft(&self, cx: &App) -> Option<UncertainDraft> {
        let (node_id, revision) = self.export.selected.as_ref()?;
        Some(UncertainDraft {
            kind: self.kind,
            node_id: node_id.clone(),
            revision: *revision,
            destination: self.export.destination,
            description: self.description.read(cx).value().to_string(),
        })
    }

    pub(super) fn restore_uncertain(&mut self, cx: &mut Context<Self>) {
        if self.tab != Tab::Export
            || !self.signed_in()
            || self.write.is_some()
            || !self.mutation_available()
        {
            return;
        }
        if let Some(draft) = self.uncertain_draft.clone()
            && draft.kind == self.kind
        {
            self.prepare_node(draft.node_id.clone(), draft.revision, Some(draft), cx);
        }
    }

    fn prepare_node(
        &mut self,
        id: String,
        revision: u64,
        restore: Option<UncertainDraft>,
        cx: &mut Context<Self>,
    ) {
        let job = Job::Share(ShareRequest::Prepare {
            kind: self.kind,
            node_id: id.clone(),
            expected_revision: revision,
        });
        // Rehydrate the author's text even if a renamed item can no longer
        // be prepared. Only a fresh source token authorizes another review.
        self.export.selected = Some((id, revision));
        self.export.source = None;
        if restore.is_none() {
            self.export.problem = None;
        }
        self.export.terms = false;
        self.export.success = None;
        self.request(
            Lane::Prepare,
            job,
            move |this, result, window, cx| match result {
                Ok(Reply::Share(ShareResponse::Prepared(source))) if source.kind == this.kind => {
                    if let Some(draft) = restore {
                        this.export.destination = draft.destination;
                        this.set_description(&draft.description, window, cx);
                    } else {
                        this.set_description(&source.description_seed, window, cx);
                    }
                    this.export.source = Some(source);
                    if this.uncertain.is_none() && this.uncertain_draft.as_ref().is_some_and(|draft| draft.kind == this.kind) {
                        this.uncertain_draft = None;
                    }
                }
                result => {
                    if matches!(&result, Err(Failure::Remote(error)) if error.code == "reconciliation_required") {
                        this.uncertain = Some(Uncertain::Publish(this.kind));
                        this.invalidate_mine();
                    }
                    this.export.problem = Some(error(result));
                    this.check_account(cx);
                }
            },
            cx,
        );
    }

    pub(super) fn reset_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export = Export::default();
        self.set_description("", window, cx);
    }

    fn set_description(&self, value: &str, window: &mut Window, cx: &mut App) {
        self.description
            .update(cx, |input, cx| input.set_value(value, window, cx));
    }

    pub(super) fn select_destination(&mut self, id: u32, cx: &mut Context<Self>) {
        if self.tab == Tab::Export && self.write.is_none() && self.destination_valid(id) {
            self.export.destination = Some(id);
            cx.notify();
        }
    }

    pub(super) fn can_publish(&self, cx: &App) -> bool {
        let input = self.description.read(cx);
        self.write.is_none()
            && self.signed_in()
            && !input.is_composing()
            && input.text().len() <= DESCRIPTION_LIMIT
            && self
                .export
                .destination
                .is_some_and(|id| self.destination_valid(id))
            && self
                .export
                .source
                .as_ref()
                .is_some_and(|source| source.kind == self.kind)
            && self.mutation_available()
    }

    fn destination_valid(&self, id: u32) -> bool {
        self.categories
            .iter()
            .any(|category| category.kind == self.kind && category.id == id)
    }

    pub(super) fn review_publish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_publish(cx) || self.tab != Tab::Export {
            return;
        }
        if let (Some(source), Some(category)) = (&self.export.source, self.export.destination) {
            self.review_account = self.account_scope();
            self.review = Some(Review::Publish {
                name: source.name.clone(),
                token: source.source_token.clone(),
                category,
                description: self.description.read(cx).value().to_string(),
            });
            self.show_review(window, cx);
        }
    }

    pub(super) fn load_mine(&mut self, more: bool, cx: &mut Context<Self>) {
        if !self.signed_in()
            || self.write.is_some()
            || more && (self.mine.cursor.is_none() || self.busy(Lane::Mine))
        {
            return;
        }
        if !more {
            self.invalidate_mine();
        }
        let kind = self.kind;
        let before_id = if more { self.mine.cursor } else { None };
        self.request(
            Lane::Mine,
            Job::Share(ShareRequest::Mine { kind, before_id }),
            move |this, result, _, cx| match result {
                Ok(Reply::Share(ShareResponse::Page(page))) => {
                    this.mine.append(page, more);
                    if this
                        .owned
                        .is_some_and(|key| !this.mine.items.iter().any(|item| item.key() == key))
                    {
                        this.owned = None;
                    }
                    if this.mine.cursor.is_none() {
                        this.finish_mine(cx);
                    }
                }
                result => {
                    this.invalidate_mine();
                    this.mine.problem = Some(error(result));
                    this.check_account(cx);
                }
            },
            cx,
        );
    }

    pub(super) fn invalidate_mine(&mut self) {
        self.requests.cancel(&[Lane::Mine]);
        self.mine.cursor = None;
        self.mine_complete = false;
    }

    pub(super) fn finish_mine(&mut self, cx: &mut App) {
        self.mine_complete = true;
        let Some(operation) = self.uncertain.filter(|op| op.kind() == self.kind) else {
            return;
        };
        if let Uncertain::Remove(key) = operation
            && !self.mine.items.iter().any(|item| item.key() == key)
        {
            self.public = Listing::default();
            self.clear_detail();
            self.manage_feedback = Some((
                true,
                "The submission no longer appears in My Submissions.".into(),
            ));
        }
        // An exhaustive traversal lifts the write barrier even if the author
        // chooses a different kind next. Restoring a draft stays optional.
        let draft = self.uncertain_draft.take();
        self.clear_uncertain(cx);
        self.uncertain_draft = draft;
    }

    pub(super) fn mutation_available(&self) -> bool {
        self.uncertain
            .is_none_or(|operation| operation.kind() == self.kind && self.mine_complete)
    }

    pub(super) fn review_remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab != Tab::Manage
            || self.write.is_some()
            || !self.signed_in()
            || !self.mutation_available()
        {
            return;
        }
        if let Some(resource) = self
            .mine
            .items
            .iter()
            .find(|resource| Some(resource.key()) == self.owned)
        {
            self.review_account = self.account_scope();
            self.review = Some(Review::Remove {
                name: resource.name.clone(),
                key: resource.key(),
            });
            self.show_review(window, cx);
        }
    }

    pub(super) fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.write.is_some() || !self.mutation_available() || !self.signed_in() {
            return;
        }
        if self.review_account != self.account_scope() {
            self.close_review(window, cx);
            return;
        }
        let Some(review) = self.review.take() else {
            return;
        };
        self.close_review(window, cx);
        match review {
            Review::Publish {
                name,
                token,
                category,
                description,
            } if self.tab == Tab::Export
                && self
                    .export
                    .source
                    .as_ref()
                    .is_some_and(|source| source.source_token == token)
                && self.export.destination == Some(category)
                && self.can_publish(cx)
                && self.description.read(cx).value().as_ref() == description.as_str() =>
            {
                self.publish(name, token, category, description, cx);
            }
            Review::Remove { key, .. } if self.tab == Tab::Manage && self.owned == Some(key) => {
                self.remove(key, cx);
            }
            _ => cx.notify(),
        }
    }

    fn publish(
        &mut self,
        name: String,
        token: String,
        category: u32,
        description: String,
        cx: &mut Context<Self>,
    ) {
        self.write = Some(Write::Publish);
        self.export.success = None;
        self.export.problem = None;
        self.export.terms = false;
        let draft = self
            .export
            .selected
            .as_ref()
            .map(|(node_id, revision)| UncertainDraft {
                kind: self.kind,
                node_id: node_id.clone(),
                revision: *revision,
                destination: Some(category),
                description: description.clone(),
            });
        self.request(
            Lane::Write,
            Job::Share(ShareRequest::Publish {
                source_token: token,
                category_id: category,
                name,
                description: (!description.is_empty()).then_some(description),
            }),
            move |this, result, _, cx| {
                this.write = None;
                match result {
                    Ok(Reply::Share(ShareResponse::Published(resource))) => {
                        this.clear_uncertain(cx);
                        this.export.success = Some(format!("“{}” published to Blue Share.", resource.name));
                        this.export.source = None;
                        this.public = Listing::default();
                        this.clear_detail();
                    }
                    result => {
                        this.export.terms = matches!(&result, Err(Failure::Remote(remote)) if remote.code.eq_ignore_ascii_case("terms_not_accepted"));
                        if matches!(&result, Err(Failure::Remote(error)) if matches!(error.code.as_str(), "stale_source" | "invalid_source_token")) {
                            this.export.source = None;
                            this.export.library_root = None;
                            this.export.expanded.clear();
                            this.export.folders.clear();
                            this.load_library(cx);
                        }
                        if unknown(&result) {
                            this.uncertain = Some(Uncertain::Publish(this.kind));
                            this.uncertain_draft = draft;
                            this.invalidate_mine();
                        }
                        this.export.problem = Some(error(result));
                        this.check_account(cx);
                    }
                }
            },
            cx,
        );
    }

    fn remove(&mut self, key: ShareKey, cx: &mut Context<Self>) {
        self.write = Some(Write::Remove);
        self.manage_feedback = None;
        self.request(
            Lane::Write,
            Job::Share(ShareRequest::Remove { key }),
            move |this, result, _, cx| {
                this.write = None;
                match result {
                    Ok(Reply::Share(ShareResponse::Removed { kind, id, .. }))
                        if kind == key.kind && id == key.id =>
                    {
                        this.owned = None;
                        this.clear_uncertain(cx);
                        this.manage_feedback = Some((true, "Submission removed.".into()));
                        this.mine.items.retain(|resource| resource.key() != key);
                        this.public = Listing::default();
                        this.clear_detail();
                        this.load_mine(false, cx);
                    }
                    result => {
                        if unknown(&result) {
                            this.uncertain = Some(Uncertain::Remove(key));
                            this.invalidate_mine();
                        }
                        this.manage_feedback = Some((false, error(result)));
                        this.check_account(cx);
                    }
                }
            },
            cx,
        );
    }
}

fn error(result: worker::Result) -> String {
    result.err().unwrap_or(Failure::Unexpected).message()
}

pub(super) fn unknown(result: &worker::Result) -> bool {
    matches!(
        result,
        Err(Failure::Remote(error)) if error.outcome == Some(ShareOutcome::Unknown)
    ) || matches!(
        result,
        Err(Failure::Host(
            blue_host::libraries::Error::UnconfirmedMutation { .. }
        ))
    )
}
