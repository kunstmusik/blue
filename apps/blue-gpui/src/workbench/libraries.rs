//! The user library navigator owns browsing state. The workbench decides
//! whether a preview still belongs to its project and presentation.
pub(super) mod exchange;
pub(super) mod organization;
pub(super) mod share;
mod view;
pub(super) mod worker;
mod writes;

#[cfg(test)]
mod tests;

// Pause exactly one completed host task before its UI callback. Never
// block a dispatcher thread or keep a database mutex across the barrier.
#[cfg(test)]
#[derive(Clone, Default)]
pub(super) struct ReplyGate(std::rc::Rc<std::cell::RefCell<Option<std::task::Waker>>>);

#[cfg(test)]
impl ReplyGate {
    pub(super) async fn wait(self) {
        let mut parked = false;
        std::future::poll_fn(|cx| {
            if parked && self.0.borrow().is_none() {
                return std::task::Poll::Ready(());
            }
            parked = true;
            *self.0.borrow_mut() = Some(cx.waker().clone());
            std::task::Poll::Pending
        })
        .await
    }

    pub(super) fn verify_ui_progress(&self, cx: &mut gpui_kit::TestAppContext) {
        let completed = std::rc::Rc::new(std::cell::Cell::new(false));
        let flag = completed.clone();
        cx.update(|cx| cx.defer(move |_| flag.set(true)));
        cx.run_until_parked();
        assert!(completed.get() && self.0.borrow().is_some());
    }

    pub(super) fn release(&self) {
        let waker = self
            .0
            .borrow_mut()
            .take()
            .expect("reply did not reach the barrier");
        waker.wake();
    }
}

#[cfg(test)]
fn check_recovery_lease(profile: &blue_host::libraries::Profile, held: bool) {
    use blue_host::libraries::{Client, Error, RecoveryAction};
    // Every caller supplies its own disposable SQLite profile.
    let result = Client::recover(profile, std::sync::Arc::default(), RecoveryAction::Fresh);
    // Both attempts must refuse replacement. Once the lease is gone the
    // recovery path can acquire exclusivity and identify the healthy store.
    let Err(Error::Rejected(reason)) = result else {
        panic!("expected a protected, healthy test library");
    };
    let expected = if held {
        "recovery is locked by another open or starting library"
    } else {
        "Unified Library can be opened"
    };
    assert!(reason.contains(expected), "{reason}");
}

use blue_host::libraries::{ItemPayload, LibraryType, Node, NodeKind};
use gpui_kit::{
    component::input::{InputEvent, InputState},
    *,
};
use std::collections::{HashMap, HashSet};
use worker::{Data, Job, Outcome, Source, Worker};

pub(super) struct Preview {
    pub node: Node,
    pub payload: ItemPayload,
    pub breadcrumb: Vec<String>,
}

pub(super) struct StoreReset;

impl EventEmitter<Preview> for Libraries {}
impl EventEmitter<StoreReset> for Libraries {}

#[derive(Clone, Debug, PartialEq, Eq)]
enum More {
    Folder(String),
    Search,
}

#[derive(Clone)]
enum Row {
    Node {
        node: Node,
        depth: usize,
        breadcrumb: Vec<String>,
    },
    More {
        source: More,
        depth: usize,
    },
}

impl Row {
    fn id(&self) -> String {
        match self {
            Self::Node { node, .. } => node.id.clone(),
            Self::More {
                source: More::Folder(id),
                ..
            } => format!("more-{id}"),
            Self::More {
                source: More::Search,
                ..
            } => "more-results".into(),
        }
    }
}

struct Page<T> {
    entries: Vec<T>,
    has_more: bool,
}

impl<T> Page<T> {
    fn append(page: &mut Option<Self>, entries: Vec<T>, has_more: bool) {
        if let Some(page) = page {
            page.entries.extend(entries);
            page.has_more = has_more;
        } else {
            *page = Some(Self { entries, has_more });
        }
    }
}

/// Display only. The live rows and preview receipts are invalidated on each
/// query change, while the last complete page stays in place until replaced.
struct RetainedRows {
    rows: Vec<Row>,
    tree: bool,
    slow: bool,
    _delay: Task<()>,
}

struct SearchInput {
    state: Entity<InputState>,
    host: AnyWindowHandle,
    _events: Subscription,
}

impl SearchInput {
    fn mount(value: SharedString, window: &mut Window, cx: &mut Context<Libraries>) -> Self {
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search reusable objects")
                .default_value(value)
        });
        let events =
            crate::workbench::listeners::listen(cx, &state, window, Libraries::search_event);
        Self {
            state,
            host: window.window_handle(),
            _events: events,
        }
    }
}

pub(super) struct Libraries {
    pub(super) item: Option<WeakEntity<super::library_item::Item>>,
    focus: FocusHandle,
    search: SearchInput,
    _writes: Subscription,
    scroll: ScrollHandle,
    source: Option<Source>,
    worker: Option<Worker>,
    revision: Option<u64>,
    store_identity: std::rc::Rc<()>,
    warning: Option<String>,
    failure: Option<String>,
    generation: u64,
    running: bool,
    retried: bool,
    roots: Vec<Node>,
    folders: HashMap<String, Page<Node>>,
    expanded: HashSet<String>,
    query: String,
    filter: Option<LibraryType>,
    results: Option<Page<Row>>,
    retained: Option<RetainedRows>,
    rows: Vec<Row>,
    selected: Option<String>,
    selection_revision: u64,
    provisional_selection: Option<String>,
    pending_preview: Option<Job>,
    published_preview: Option<(String, u64)>,
    more: Option<More>,
    exchange: exchange::State,
    organization: organization::Organization,
}

impl Libraries {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        #[cfg(not(test))]
        let source = Some(Source::User);
        #[cfg(test)]
        let source = None;
        #[cfg(all(feature = "visual-audit", target_os = "macos"))]
        let source = source.filter(|_| !cx.has_global::<super::visual_audit::Audit>());
        cx.observe_global::<super::library_transfer::Clipboard>(|panel, cx| {
            if panel.organization.copying.is_some() && panel.copy_status(cx).is_none() {
                panel.organization.copying = None;
                cx.notify();
            }
        })
        .detach();
        Self {
            focus: cx.focus_handle(),
            item: None,
            _writes: writes::observe(cx),
            search: SearchInput::mount("".into(), window, cx),
            scroll: ScrollHandle::new(),
            source,
            worker: None,
            revision: None,
            store_identity: std::rc::Rc::new(()),
            warning: None,
            failure: None,
            generation: 0,
            running: false,
            retried: false,
            roots: Vec::new(),
            folders: HashMap::new(),
            expanded: HashSet::new(),
            query: String::new(),
            filter: None,
            results: None,
            retained: None,
            rows: Vec::new(),
            selected: None,
            selection_revision: 0,
            provisional_selection: None,
            pending_preview: None,
            published_preview: None,
            more: None,
            exchange: Default::default(),
            organization: organization::Organization::default(),
        }
    }

    #[cfg(test)]
    pub(super) fn use_disposable(&mut self, profile: blue_host::libraries::Profile) {
        assert!(self.worker.is_none());
        self.source = Some(Source::Disposable {
            profile,
            share_origin: None,
        });
    }

    #[cfg(test)]
    pub(super) fn use_disposable_with_share_origin(
        &mut self,
        profile: blue_host::libraries::Profile,
        share_origin: String,
    ) {
        assert!(self.worker.is_none());
        self.source = Some(Source::Disposable {
            profile,
            share_origin: Some(share_origin),
        });
    }

    pub(super) fn activate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.host != window.window_handle() {
            let value = self.search.state.read(cx).value();
            self.cancel_exchange(cx);
            self.cancel_host_fields(cx);
            self.search = SearchInput::mount(value, window, cx);
            self.cancel_preview();
            cx.notify();
        }
        if self.worker.is_none() && self.failure.is_none() {
            self.refresh(cx);
        }
    }

    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.exchange_writing() {
            return;
        }
        self.cancel_exchange(cx);
        self.clear_exchange_status();
        self.reset_store();
        cx.emit(StoreReset);
        if self.worker.is_none() {
            let Some(source) = self.source.clone() else {
                self.failure = Some("Library storage is unavailable in this test.".into());
                cx.notify();
                return;
            };
            self.worker = Some(Worker::new(cx.background_executor().clone(), source));
        }
        self.schedule(cx);
        cx.notify();
    }

    /// A saved item publishes its own updated preview. Refresh only the
    /// browser's projections and invalidate any older selection receipt.
    pub(super) fn refresh_after_save(&mut self, cx: &mut Context<Self>) {
        if self.worker.is_some() {
            self.reset_store();
            self.schedule(cx);
            cx.notify();
        }
    }

    pub(super) fn source(&self) -> Option<worker::Source> {
        self.source.clone()
    }

    /// A hidden tab keeps its session. Removing the pane retires the worker.
    pub(super) fn retire(&mut self, cx: &mut Context<Self>) {
        self.cancel_exchange(cx);
        self.retire_organization(cx);
        if self.worker.take().is_none() && self.failure.is_none() {
            return;
        }
        self.reset_store();
        // An outstanding request still owns the running slot until cancellation
        // finishes. Its generation can no longer publish into this pane.
        cx.notify();
    }

    fn reset_store(&mut self) {
        self.store_identity = std::rc::Rc::new(());
        self.organization.copying = None;
        self.failure = None;
        self.warning = None;
        self.retried = false;
        self.revision = None;
        self.retained = None;
        self.roots.clear();
        self.folders.clear();
        self.reset_results();
    }

    pub(super) fn transfer_presentation_changed(
        &mut self,
        host: Option<AnyWindowHandle>,
        cx: &mut Context<Self>,
    ) {
        if host != Some(self.search.host) && self.organization.has_transfers() {
            self.organization.retire_transfers();
            self.cancel_preview();
            cx.notify();
        }
    }

    /// Drop an unpublished item request on project or presentation changes.
    pub(super) fn invalidate_preview(&mut self, cx: &mut Context<Self>) {
        self.cancel_preview();
        cx.notify();
    }

    pub(super) fn preview_current(&self, id: &str, revision: u64) -> bool {
        self.preview_receipt(id, revision).is_some()
    }

    pub(super) fn preview_receipt(&self, id: &str, revision: u64) -> Option<u64> {
        let (current, current_revision) = self.published_preview.as_ref()?;
        (current == id && *current_revision == revision).then_some(self.selection_revision)
    }

    #[cfg(test)]
    pub(super) fn prime_preview_for_test(&mut self, node: &Node, published: bool) -> u64 {
        self.cancel_preview();
        self.selected = Some(node.id.clone());
        self.provisional_selection = self.selected.clone();
        let target = self.selection_revision;
        if published {
            self.published_preview = Some((node.id.clone(), node.revision));
        } else {
            self.pending_preview = Some(Job::Preview {
                node_id: node.id.clone(),
                node_revision: node.revision,
                target,
                breadcrumb: vec![node.display_name.clone()],
            });
        }
        target
    }

    #[cfg(test)]
    pub(super) fn search_rows_for_test(
        &mut self,
        query: &str,
        nodes: &[Node],
        cx: &mut Context<Self>,
    ) {
        self.set_query(query.into(), cx);
        self.results = Some(Page {
            entries: nodes
                .iter()
                .map(|node| Row::Node {
                    node: node.clone(),
                    depth: 0,
                    breadcrumb: vec![node.display_name.clone()],
                })
                .collect(),
            has_more: false,
        });
        self.rebuild_rows();
    }

    #[cfg(test)]
    pub(super) fn pick_row_for_test(&mut self, node: &Node, cx: &mut Context<Self>) {
        self.open_row(&node.id, cx);
        let Some(Job::Preview { target, .. }) = self.pending_preview.take() else {
            panic!("expected a preview read");
        };
        assert_eq!(target, self.selection_revision);
        self.published_preview = Some((node.id.clone(), node.revision));
    }

    #[cfg(test)]
    pub(super) fn selected_for_test(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub(super) fn accept_preview(&mut self, receipt: u64) {
        if self.selection_revision == receipt {
            self.provisional_selection = None;
        }
    }

    fn cancel_preview(&mut self) {
        // The highlight is provisional across both the storage read and
        // editor preparation. Retire it here, never from a stale reply.
        if let Some(id) = self.provisional_selection.take()
            && self.selected.as_ref() == Some(&id)
        {
            self.selected = None;
        }
        self.selection_revision += 1;
        self.pending_preview = None;
        self.published_preview = None;
    }

    fn reset_results(&mut self) {
        self.generation += 1;
        self.organization.retire_query();
        self.results = None;
        self.more = None;
        self.cancel_preview();
        self.rebuild_rows();
    }

    fn search_event(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if input == &self.search.state
            && self.search.host == window.window_handle()
            && matches!(event, InputEvent::Change)
        {
            self.set_query(input.read(cx).value().trim().to_owned(), cx);
        }
    }

    fn set_query(&mut self, query: String, cx: &mut Context<Self>) {
        if self.query == query {
            return;
        }
        self.replace_search(query, self.filter, cx);
    }

    fn set_filter(&mut self, filter: Option<LibraryType>, cx: &mut Context<Self>) {
        if self.filter != filter {
            self.replace_search(self.query.clone(), filter, cx);
        }
    }

    fn replace_search(
        &mut self,
        query: String,
        filter: Option<LibraryType>,
        cx: &mut Context<Self>,
    ) {
        if query.is_empty() {
            self.retained = None;
            self.scroll = ScrollHandle::new();
        } else if self.retained.is_none() && !self.roots.is_empty() {
            // One delay for a continuous wait, even when the worker is still
            // draining an obsolete request. Dropping the page cancels its timer.
            let delay = cx
                .background_executor()
                .timer(std::time::Duration::from_millis(250));
            self.retained = Some(RetainedRows {
                rows: std::mem::take(&mut self.rows),
                tree: self.query.is_empty(),
                slow: false,
                _delay: cx.spawn(async move |panel, cx| {
                    delay.await;
                    _ = panel.update(cx, |this, cx| {
                        if let Some(previous) = &mut this.retained {
                            previous.slow = true;
                            cx.notify();
                        }
                    });
                }),
            });
        }
        self.query = query;
        self.filter = filter;
        self.retried = false;
        self.reset_results();
        self.schedule(cx);
        cx.notify();
    }

    fn next_job(&mut self) -> Option<Job> {
        if self.roots.is_empty() {
            return Some(Job::Roots);
        }
        if let Some(job) = self.pending_preview.take() {
            return Some(job);
        }
        if let Some(more) = self.more.take() {
            match more {
                More::Folder(parent) => {
                    if let Some(page) = self.folders.get(&parent).filter(|page| page.has_more) {
                        return Some(Job::Children {
                            parent,
                            offset: u32::try_from(page.entries.len()).ok()?,
                        });
                    }
                }
                More::Search => {
                    if let Some(page) = self.results.as_ref().filter(|page| page.has_more) {
                        return Some(Job::Search {
                            query: self.query.clone(),
                            filter: self.filter,
                            offset: u32::try_from(page.entries.len()).ok()?,
                        });
                    }
                }
            }
        }
        if !self.query.is_empty() {
            return self.results.is_none().then(|| Job::Search {
                query: self.query.clone(),
                filter: self.filter,
                offset: 0,
            });
        }
        self.rows.iter().find_map(|row| match row {
            Row::Node { node, .. }
                if self.expanded.contains(&node.id) && !self.folders.contains_key(&node.id) =>
            {
                Some(Job::Children {
                    parent: node.id.clone(),
                    offset: 0,
                })
            }
            _ => None,
        })
    }

    fn schedule(&mut self, cx: &mut Context<Self>) {
        if self.running || self.failure.is_some() || self.worker.is_none() {
            return;
        }
        let Some(job) = self.next_job() else {
            return;
        };
        let task = self
            .worker
            .as_ref()
            .unwrap()
            .run(job.clone(), self.revision);
        #[cfg(test)]
        let gate = self.worker.as_mut().unwrap().gate.take();
        let generation = self.generation;
        let store = self.store_identity.clone();
        self.running = true;
        cx.spawn(async move |owner, cx| {
            let outcome = task.await;
            #[cfg(test)]
            if let Some(gate) = gate {
                gate.wait().await;
            }
            _ = owner.update(cx, |this, cx| {
                // An obsolete selection still observed a real store change.
                // Never carry that observation into a new store session.
                if matches!(outcome, Outcome::Changed)
                    && std::rc::Rc::ptr_eq(&store, &this.store_identity)
                    && let Some(source) = this.source()
                {
                    source.notify_write(cx);
                }
                this.completed(generation, job, outcome, cx)
            });
        })
        .detach();
    }

    fn completed(&mut self, generation: u64, job: Job, outcome: Outcome, cx: &mut Context<Self>) {
        self.running = false;
        if generation != self.generation
            || matches!(&job, Job::Preview { target, .. } if *target != self.selection_revision)
        {
            self.schedule(cx);
            cx.notify();
            return;
        }
        match outcome {
            Outcome::Changed if self.retried => {
                self.failure =
                    Some("The library changed while loading. Refresh to try again.".into());
            }
            Outcome::Changed => {
                self.refresh(cx);
                self.retried = true;
                return;
            }
            Outcome::Failed(message) => {
                self.failure = Some(message);
            }
            Outcome::Read { snapshot, data } => {
                self.revision = Some(snapshot.content_revision);
                self.warning = snapshot.migration_warning;
                self.apply(job, data, cx);
            }
        }
        if self.failure.is_some() {
            self.retained = None;
            self.organization.retire_transfers();
        }
        self.schedule(cx);
        cx.notify();
    }

    fn apply(&mut self, job: Job, data: Data, cx: &mut Context<Self>) {
        match (job, data) {
            (Job::Roots, Data::Roots(roots)) => self.roots = roots,
            (Job::Children { parent, offset }, Data::Children(page)) => {
                if offset == 0 {
                    self.folders.insert(
                        parent,
                        Page {
                            entries: page.nodes,
                            has_more: page.has_more,
                        },
                    );
                } else if let Some(existing) = self.folders.get_mut(&parent) {
                    existing.has_more = page.has_more;
                    existing.entries.extend(page.nodes);
                }
            }
            (Job::Search { .. }, Data::Search(page)) => {
                Page::append(
                    &mut self.results,
                    page.items
                        .into_iter()
                        .map(|item| Row::Node {
                            node: item.node,
                            breadcrumb: display_breadcrumb(item.breadcrumb),
                            depth: 0,
                        })
                        .collect(),
                    page.has_more,
                );
            }
            (Job::Preview { target, .. }, Data::Preview(preview)) => {
                if target == self.selection_revision
                    && self.selected.as_deref() == Some(preview.node.id.as_str())
                {
                    self.published_preview = Some((preview.node.id.clone(), preview.node.revision));
                    self.organization.preview(&preview);
                    cx.emit(*preview);
                }
                return;
            }
            _ => return,
        }
        self.rebuild_rows();
    }

    fn rebuild_rows(&mut self) {
        let mut rows = Vec::new();
        if self.query.is_empty() {
            for node in &self.roots {
                if self.filter.is_none_or(|kind| kind == node.library_type) {
                    self.append_node(&mut rows, node, 0, &[]);
                }
            }
        } else if let Some(page) = &self.results {
            if self.retained.take().is_some() {
                self.scroll = ScrollHandle::new();
            }
            rows.extend(page.entries.iter().cloned());
            if page.has_more {
                rows.push(Row::More {
                    source: More::Search,
                    depth: 0,
                });
            }
        }
        self.rows = rows;
    }

    fn append_node(&self, rows: &mut Vec<Row>, node: &Node, depth: usize, parents: &[String]) {
        let mut breadcrumb = parents.to_vec();
        breadcrumb.push(if node.node_kind == NodeKind::Root {
            type_label(node.library_type).to_owned()
        } else {
            node.display_name.clone()
        });
        rows.push(Row::Node {
            node: node.clone(),
            depth,
            breadcrumb: breadcrumb.clone(),
        });
        if depth >= 64 || !self.expanded.contains(&node.id) {
            return;
        }
        let Some(page) = self.folders.get(&node.id) else {
            return;
        };
        for child in &page.entries {
            self.append_node(rows, child, depth + 1, &breadcrumb);
        }
        if page.has_more {
            rows.push(Row::More {
                source: More::Folder(node.id.clone()),
                depth: depth + 1,
            });
        }
    }

    fn selected_index(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        self.rows.iter().position(|row| row.id() == *selected)
    }

    fn select(&mut self, index: usize) {
        if let Some(id) = self.rows.get(index).map(Row::id) {
            self.cancel_preview();
            self.selected = Some(id);
            let heading = usize::from(self.query.is_empty() && !self.roots.is_empty());
            self.scroll.scroll_to_item(index + heading);
        }
    }

    // A rejected navigation keeps the mounted editor. Don't leave the
    // tree highlighting another (possibly identically named) item.
    pub(super) fn restore_preview_selection(&mut self, id: Option<&str>, cx: &mut Context<Self>) {
        if let Some(index) = self
            .rows
            .iter()
            .position(|row| Some(row.id().as_str()) == id)
        {
            self.select(index);
        } else {
            self.selected = None;
            self.cancel_preview();
        }
        cx.notify();
    }

    fn toggle(&mut self, id: &str) {
        if !self.expanded.remove(id) {
            self.expanded.insert(id.to_owned());
        }
        self.rebuild_rows();
    }

    fn open_row(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(index) = self.rows.iter().position(|row| row.id() == id) else {
            return;
        };
        self.select(index);
        self.retried = false;
        match &self.rows[index] {
            Row::Node {
                node, breadcrumb, ..
            } if node.node_kind == NodeKind::Item => {
                if self.item.is_some() {
                    self.provisional_selection = Some(node.id.clone());
                }
                self.pending_preview = Some(Job::Preview {
                    node_id: node.id.clone(),
                    node_revision: node.revision,
                    target: self.selection_revision,
                    breadcrumb: breadcrumb.clone(),
                });
            }
            Row::Node { .. } => self.toggle(id),
            Row::More { source, .. } => self.more = Some(source.clone()),
        }
        self.schedule(cx);
        cx.notify();
    }

    fn navigate(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) {
            return;
        }
        if self.organization_key(event, window, cx) {
            cx.stop_propagation();
            window.prevent_default();
            return;
        }
        let key = event.keystroke.key.as_str();
        let index = self.selected_index();
        match key {
            "up" | "down" | "home" | "end" if !self.rows.is_empty() => {
                let last = self.rows.len() - 1;
                let index = match key {
                    "up" => index.map_or(last, |i| i.saturating_sub(1)),
                    "down" => index.map_or(0, |i| (i + 1).min(last)),
                    "home" => 0,
                    _ => last,
                };
                self.select(index);
            }
            "enter" | "space" => {
                if let Some(index) = index {
                    let id = self.rows[index].id();
                    self.open_row(&id, cx);
                }
            }
            "left" | "right" if self.query.is_empty() => {
                let Some(Row::Node { node, depth, .. }) = index.and_then(|i| self.rows.get(i))
                else {
                    return;
                };
                let id = node.id.clone();
                let expanded = self.expanded.contains(&id);
                if key == "right" && node.node_kind != NodeKind::Item {
                    if !expanded {
                        self.open_row(&id, cx);
                    } else if let Some(index) = index
                        && matches!(self.rows.get(index + 1), Some(Row::Node { depth: child, .. }) if child > depth)
                    {
                        self.select(index + 1);
                    }
                } else if key == "left" && expanded {
                    self.open_row(&id, cx);
                } else if key == "left"
                    && let Some(parent) = &node.parent_id
                    && let Some(parent) = self.rows.iter().position(|row| row.id() == *parent)
                {
                    self.select(parent);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl super::Workbench {
    pub(super) fn open_effects_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use gpui_kit::component::WindowExt;
        if window.has_active_dialog(cx) || !self.owns_project_window(window, cx) {
            return;
        }
        let Some(panel) = self.library_panels().map(|p| p.user.clone()) else {
            return;
        };
        if !self.settle_mixer(None, window, cx) {
            return;
        }
        panel.update(cx, |library, cx| {
            library.set_filter(Some(LibraryType::Effect), cx)
        });
        self.activate_panel(super::PanelKey::Libraries, window, cx);
    }
}

fn type_label(kind: LibraryType) -> &'static str {
    match kind {
        LibraryType::Instrument => "Instruments",
        LibraryType::Udo => "User-Defined Opcodes",
        LibraryType::SoundObject => "SoundObjects",
        LibraryType::Effect => "Effects",
    }
}

fn display_breadcrumb(mut breadcrumb: Vec<String>) -> Vec<String> {
    if let Some(root) = breadcrumb.first_mut() {
        *root = match root.as_str() {
            "Instrument Library" => "Instruments",
            "UDO Library" => "User-Defined Opcodes",
            "SoundObject Library" => "SoundObjects",
            "Effect Library" => "Effects",
            _ => return breadcrumb,
        }
        .into();
    }
    breadcrumb
}

impl Focusable for Libraries {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
