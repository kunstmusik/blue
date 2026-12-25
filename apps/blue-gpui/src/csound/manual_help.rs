//! Session-only in-memory cache and async fetcher for Csound manual opcode help.
//!
//! Fetches only when explicit help is requested for a documented opcode.
//! Completion popups may read `cached_summary` but never start a request.

use crate::workbench::code_repository::opcodes::CatalogEntry;
use blue_host::manual::{self, ManualError, ManualPage};
use gpui_kit::{App, Global};
use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

pub(crate) const MAX_CACHE_BYTES: usize = 2 * 1024 * 1024;
pub(crate) const MAX_CACHE_ENTRIES: usize = 256;
pub(crate) const RETRY_AFTER: Duration = Duration::from_secs(60);
pub(crate) const WAIT_TIMEOUT: Duration = Duration::from_secs(1);

type CacheKey = (String, String);
type FetchResult = Result<Arc<ManualPage>, ManualError>;
type Fetcher = Arc<dyn Fn(&str, &str) -> Result<ManualPage, ManualError> + Send + Sync>;
#[cfg(test)]
type AsyncFetcher = Arc<
    dyn Fn(&str, &str) -> Pin<Box<dyn Future<Output = Result<ManualPage, ManualError>> + Send>>
        + Send
        + Sync,
>;

struct PositiveEntry {
    page: Arc<ManualPage>,
    bytes: usize,
    last_used: u64,
}

struct NegativeEntry {
    failed_at: Instant,
}

#[derive(Default)]
struct SignalState {
    value: Option<FetchResult>,
    wakers: Vec<Waker>,
}

#[derive(Clone)]
pub(crate) struct Waiter(Arc<Mutex<SignalState>>);

impl Waiter {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(SignalState::default())))
    }

    fn resolve(&self, result: FetchResult) {
        let mut state = self.0.lock().unwrap();
        state.value = Some(result);
        for waker in state.wakers.drain(..) {
            waker.wake();
        }
    }
}

impl Future for Waiter {
    type Output = FetchResult;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut state = self.0.lock().unwrap();
        if let Some(value) = state.value.clone() {
            Poll::Ready(value)
        } else {
            if !state.wakers.iter().any(|w| w.will_wake(cx.waker())) {
                state.wakers.push(cx.waker().clone());
            }
            Poll::Pending
        }
    }
}

pub(crate) enum Either<A, B> {
    First(A),
    Second(B),
}

pub(crate) struct Race<A, B> {
    first: Pin<Box<A>>,
    second: Pin<Box<B>>,
}

impl<A, B> Race<A, B> {
    pub(crate) fn new(first: A, second: B) -> Self {
        Self {
            first: Box::pin(first),
            second: Box::pin(second),
        }
    }
}

impl<A: Future, B: Future> Future for Race<A, B> {
    type Output = Either<A::Output, B::Output>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if let Poll::Ready(value) = self.first.as_mut().poll(cx) {
            return Poll::Ready(Either::First(value));
        }
        if let Poll::Ready(value) = self.second.as_mut().poll(cx) {
            return Poll::Ready(Either::Second(value));
        }
        Poll::Pending
    }
}

pub(crate) struct ManualHelpCache {
    entries: HashMap<CacheKey, PositiveEntry>,
    failures: HashMap<CacheKey, NegativeEntry>,
    in_flight: HashMap<CacheKey, Waiter>,
    total_bytes: usize,
    tick: u64,
    fetcher: Fetcher,
    #[cfg(test)]
    async_fetcher: Option<AsyncFetcher>,
    retry_after: Duration,
    wait_timeout: Duration,
    now: Arc<dyn Fn() -> Instant + Send + Sync>,
}

impl Global for ManualHelpCache {}

impl Default for ManualHelpCache {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            failures: HashMap::new(),
            in_flight: HashMap::new(),
            total_bytes: 0,
            tick: 0,
            fetcher: Arc::new(manual::fetch_page),
            #[cfg(test)]
            async_fetcher: None,
            retry_after: RETRY_AFTER,
            wait_timeout: WAIT_TIMEOUT,
            now: Arc::new(Instant::now),
        }
    }
}

impl ManualHelpCache {
    fn now(&self) -> Instant {
        (self.now)()
    }

    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.saturating_add(1);
        self.tick
    }

    fn entry_bytes(key: &CacheKey, page: &ManualPage) -> usize {
        key.0.len()
            + key.1.len()
            + page.markdown.len()
            + page.summary.as_ref().map_or(0, String::len)
    }

    fn insert_positive(&mut self, key: CacheKey, page: Arc<ManualPage>) {
        self.failures.remove(&key);
        let bytes = Self::entry_bytes(&key, &page);
        let tick = self.next_tick();
        if let Some(old) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
        }
        if bytes > MAX_CACHE_BYTES {
            return;
        }
        self.total_bytes = self.total_bytes.saturating_add(bytes);
        self.entries.insert(
            key,
            PositiveEntry {
                page,
                bytes,
                last_used: tick,
            },
        );
        self.evict_lru();
    }

    fn evict_lru(&mut self) {
        while self.entries.len() > MAX_CACHE_ENTRIES || self.total_bytes > MAX_CACHE_BYTES {
            let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest_key) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.bytes);
            }
        }
    }

    fn insert_failure(&mut self, key: CacheKey) {
        let now = self.now();
        let retry_after = self.retry_after;
        self.failures.remove(&key);
        if self.failures.len() >= MAX_CACHE_ENTRIES {
            self.failures
                .retain(|_, f| now.duration_since(f.failed_at) < retry_after);
        }
        while self.failures.len() >= MAX_CACHE_ENTRIES {
            let Some(oldest_key) = self
                .failures
                .iter()
                .min_by_key(|(_, f)| f.failed_at)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.failures.remove(&oldest_key);
        }
        self.failures.insert(key, NegativeEntry { failed_at: now });
    }
}

pub(crate) enum FetchState {
    Hit(Arc<ManualPage>),
    RecentFailure,
    Pending { waiter: Waiter, timeout: Duration },
}

/// Pure read of a cached manual summary for completion popups.
/// Never starts a network request and never mutates the cache.
pub(crate) fn cached_summary(manual_url: &str, page: &str, cx: &App) -> Option<String> {
    let cache = cx.try_global::<ManualHelpCache>()?;
    let key = (manual_url.to_owned(), page.to_owned());
    cache.entries.get(&key)?.page.summary.clone()
}

/// Look up or start a detached background fetch for `(manual_url, page)`.
/// Concurrent requests for the same key share the single in-flight fetch.
pub(crate) fn request(manual_url: String, page: &'static str, cx: &mut App) -> FetchState {
    if !cx.has_global::<ManualHelpCache>() {
        cx.set_global(ManualHelpCache::default());
    }
    let key = (manual_url.clone(), page.to_owned());
    let now = cx.global::<ManualHelpCache>().now();
    let retry_after = cx.global::<ManualHelpCache>().retry_after;
    let wait_timeout = cx.global::<ManualHelpCache>().wait_timeout;

    if cx.global::<ManualHelpCache>().entries.contains_key(&key) {
        let cache = cx.global_mut::<ManualHelpCache>();
        let tick = cache.next_tick();
        if let Some(entry) = cache.entries.get_mut(&key) {
            entry.last_used = tick;
            return FetchState::Hit(entry.page.clone());
        }
    }

    if let Some(failure) = cx.global::<ManualHelpCache>().failures.get(&key)
        && now.duration_since(failure.failed_at) < retry_after
    {
        return FetchState::RecentFailure;
    }

    if let Some(existing) = cx.global::<ManualHelpCache>().in_flight.get(&key) {
        return FetchState::Pending {
            waiter: existing.clone(),
            timeout: wait_timeout,
        };
    }

    let waiter = Waiter::new();
    let fetcher = cx.global::<ManualHelpCache>().fetcher.clone();
    #[cfg(test)]
    let async_fetcher = cx.global::<ManualHelpCache>().async_fetcher.clone();
    cx.global_mut::<ManualHelpCache>()
        .in_flight
        .insert(key.clone(), waiter.clone());

    let bg = cx.background_executor().spawn(async move {
        #[cfg(test)]
        if let Some(async_fetcher) = async_fetcher {
            return async_fetcher(&manual_url, page).await.map(Arc::new);
        }
        fetcher(&manual_url, page).map(Arc::new)
    });
    let waiter_done = waiter.clone();
    cx.spawn(async move |cx| {
        let result = bg.await;
        cx.update(|cx| {
            if cx.has_global::<ManualHelpCache>() {
                let cache = cx.global_mut::<ManualHelpCache>();
                cache.in_flight.remove(&key);
                match &result {
                    Ok(page) => cache.insert_positive(key, page.clone()),
                    Err(_) => cache.insert_failure(key),
                }
            }
            waiter_done.resolve(result);
        });
    })
    .detach();

    FetchState::Pending {
        waiter,
        timeout: wait_timeout,
    }
}

/// Escape plain text so `TextView::markdown` (with GFM autolinks and math
/// enabled) cannot treat it as links, autolinks, headings, math, or entities.
pub(crate) fn escape_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(
            ch,
            '\\' | '['
                | ']'
                | '('
                | ')'
                | '*'
                | '_'
                | '`'
                | '<'
                | '>'
                | '#'
                | '!'
                | '~'
                | '|'
                | ':'
                | '.'
                | '-'
                | '+'
                | '='
                | '$'
                | '&'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Wrap literal code/placeholder text in a backtick span strictly longer than
/// any backtick run inside `content`. Collapses line breaks so blank lines can
/// never break out of the code span.
pub(crate) fn inline_code(content: &str) -> String {
    let sanitized = if content.contains(['\r', '\n']) {
        content.replace(['\r', '\n'], " ")
    } else {
        content.to_owned()
    };
    let fence = backtick_fence(&sanitized, 1);
    let needs_pad = sanitized.starts_with('`')
        || sanitized.ends_with('`')
        || (sanitized.starts_with(' ')
            && sanitized.ends_with(' ')
            && sanitized.chars().any(|c| c != ' '));
    if needs_pad {
        format!("{fence} {sanitized} {fence}")
    } else {
        format!("{fence}{sanitized}{fence}")
    }
}

fn backtick_fence(content: &str, min_len: usize) -> String {
    let mut best = 0usize;
    let mut cur = 0usize;
    for b in content.bytes() {
        if b == b'`' {
            cur += 1;
            best = best.max(cur);
        } else {
            cur = 0;
        }
    }
    "`".repeat((best + 1).max(min_len))
}

fn append_open_manual(out: &mut String, open_url: Option<&str>) {
    let Some(url) = open_url else {
        return;
    };
    if url.starts_with("https://")
        && !url.chars().any(|ch| {
            ch.is_whitespace() || matches!(ch, '<' | '>' | '(' | ')' | '[' | ']' | '"' | '\'')
        })
    {
        out.push_str("\n\n[Open Manual](");
        out.push_str(url);
        out.push(')');
    } else if url.starts_with("file://") {
        out.push_str("\n\nUse Open Manual in the editor menu to open the local manual page.");
    }
}

/// Format generated opcode info (name, category, scanned forms, optional cached
/// summary paragraph, optional unavailable note, optional Open Manual action).
pub(crate) fn format_generated_opcode_markdown(
    entry: &CatalogEntry,
    cached_summary: Option<&str>,
    open_url: Option<&str>,
    unavailable_note: bool,
) -> String {
    let mut out = String::new();
    out.push_str("### ");
    out.push_str(&escape_markdown(&entry.name));
    out.push_str("\n\n");
    out.push_str(&escape_markdown(entry.category));

    if !entry.forms.is_empty() {
        let body = entry.forms.join("\n");
        let fence = backtick_fence(&body, 3);
        out.push_str("\n\n");
        out.push_str(&fence);
        out.push('\n');
        out.push_str(&body);
        out.push('\n');
        out.push_str(&fence);
    }

    if let Some(summary) = cached_summary.filter(|s| !s.trim().is_empty()) {
        out.push_str("\n\n");
        out.push_str(&escape_markdown(summary.trim()));
    }

    if unavailable_note {
        out.push_str("\n\nThe manual page could not be read.");
    }

    append_open_manual(&mut out, open_url);
    out
}

/// Format reduced manual article markdown with at most one Open Manual action.
pub(crate) fn format_manual_opcode_markdown(page: &ManualPage, open_url: Option<&str>) -> String {
    let mut out = page.markdown.clone();
    append_open_manual(&mut out, open_url);
    out
}

#[cfg(test)]
pub(crate) mod test_hooks {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    pub(crate) struct MockManual {
        pub(crate) requests: Arc<AtomicUsize>,
        pub(crate) clock_offset: Arc<Mutex<Duration>>,
    }

    impl MockManual {
        pub(crate) fn advance(&self, delta: Duration) {
            let mut offset = self.clock_offset.lock().unwrap();
            *offset += delta;
        }

        pub(crate) fn count(&self) -> usize {
            self.requests.load(Ordering::Acquire)
        }
    }

    pub(crate) fn install(
        cx: &mut App,
        wait_timeout: Duration,
        retry_after: Duration,
        handler: impl Fn(&str, &str) -> Result<ManualPage, ManualError> + Send + Sync + 'static,
    ) -> MockManual {
        let requests = Arc::new(AtomicUsize::new(0));
        let req_clone = requests.clone();
        let base = Instant::now();
        let clock_offset = Arc::new(Mutex::new(Duration::ZERO));
        let clock_clone = clock_offset.clone();
        cx.set_global(ManualHelpCache {
            entries: HashMap::new(),
            failures: HashMap::new(),
            in_flight: HashMap::new(),
            total_bytes: 0,
            tick: 0,
            fetcher: Arc::new(move |url, page| {
                req_clone.fetch_add(1, Ordering::AcqRel);
                handler(url, page)
            }),
            #[cfg(test)]
            async_fetcher: None,
            retry_after,
            wait_timeout,
            now: Arc::new(move || base + *clock_clone.lock().unwrap()),
        });
        MockManual {
            requests,
            clock_offset,
        }
    }

    pub(crate) fn install_deferred(
        cx: &mut App,
        wait_timeout: Duration,
        retry_after: Duration,
    ) -> (MockManual, Waiter) {
        let requests = Arc::new(AtomicUsize::new(0));
        let req_clone = requests.clone();
        let base = Instant::now();
        let clock_offset = Arc::new(Mutex::new(Duration::ZERO));
        let clock_clone = clock_offset.clone();
        let waiter = Waiter::new();
        let waiter_clone = waiter.clone();
        let async_fetcher: AsyncFetcher = Arc::new(move |_, _| {
            req_clone.fetch_add(1, Ordering::AcqRel);
            let waiter = waiter_clone.clone();
            Box::pin(async move { waiter.await.map(|arc| (*arc).clone()) })
        });
        cx.set_global(ManualHelpCache {
            entries: HashMap::new(),
            failures: HashMap::new(),
            in_flight: HashMap::new(),
            total_bytes: 0,
            tick: 0,
            fetcher: Arc::new(|_, _| Err(ManualError::Network)),
            async_fetcher: Some(async_fetcher),
            retry_after,
            wait_timeout,
            now: Arc::new(move || base + *clock_clone.lock().unwrap()),
        });
        (
            MockManual {
                requests,
                clock_offset,
            },
            waiter,
        )
    }

    pub(crate) fn resolve_waiter(waiter: &Waiter, result: Result<ManualPage, ManualError>) {
        waiter.resolve(result.map(Arc::new));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{self as gpui, TestAppContext};

    fn synthetic_page(summary: &str, markdown: &str) -> ManualPage {
        ManualPage {
            markdown: markdown.into(),
            summary: Some(summary.into()),
        }
    }

    #[gpui::test]
    fn failure_suppression_retries_after_retry_after(cx: &mut TestAppContext) {
        let mock = cx.update(|cx| {
            test_hooks::install(
                cx,
                Duration::from_secs(1),
                Duration::from_secs(60),
                |_, _| Err(ManualError::Network),
            )
        });
        let first = cx.update(|cx| request("https://example.invalid/manual".into(), "demo_op", cx));
        let FetchState::Pending { waiter, .. } = first else {
            panic!("expected pending");
        };
        cx.run_until_parked();
        assert!(matches!(
            waiter.0.lock().unwrap().value,
            Some(Err(ManualError::Network))
        ));
        assert_eq!(mock.count(), 1);

        let second =
            cx.update(|cx| request("https://example.invalid/manual".into(), "demo_op", cx));
        assert!(matches!(second, FetchState::RecentFailure));
        assert_eq!(mock.count(), 1);

        mock.advance(Duration::from_secs(61));
        let third = cx.update(|cx| request("https://example.invalid/manual".into(), "demo_op", cx));
        assert!(matches!(third, FetchState::Pending { .. }));
        cx.run_until_parked();
        assert_eq!(mock.count(), 2);
    }

    #[gpui::test]
    fn cache_isolates_manual_urls_and_evicts_lru_by_byte_cap(cx: &mut TestAppContext) {
        let mock = cx.update(|cx| {
            test_hooks::install(
                cx,
                Duration::from_secs(1),
                Duration::from_secs(60),
                |url, page| {
                    Ok(synthetic_page(
                        &format!("summary {url} {page}"),
                        &format!("body {url} {page}"),
                    ))
                },
            )
        });

        for url in ["https://a.invalid/m", "https://b.invalid/m"] {
            let _ = cx.update(|cx| request(url.into(), "demo_op", cx));
            cx.run_until_parked();
        }
        assert_eq!(mock.count(), 2);
        cx.read(|cx| {
            assert_eq!(
                cached_summary("https://a.invalid/m", "demo_op", cx).as_deref(),
                Some("summary https://a.invalid/m demo_op")
            );
            assert_eq!(
                cached_summary("https://b.invalid/m", "demo_op", cx).as_deref(),
                Some("summary https://b.invalid/m demo_op")
            );
        });

        // Insert entries exceeding MAX_CACHE_BYTES and confirm oldest is evicted.
        cx.update(|cx| {
            let cache = cx.global_mut::<ManualHelpCache>();
            let big = "x".repeat(900 * 1024);
            cache.insert_positive(
                ("https://big.invalid".into(), "first".into()),
                Arc::new(synthetic_page("s1", &big)),
            );
            cache.insert_positive(
                ("https://big.invalid".into(), "second".into()),
                Arc::new(synthetic_page("s2", &big)),
            );
            cache.insert_positive(
                ("https://big.invalid".into(), "third".into()),
                Arc::new(synthetic_page("s3", &big)),
            );
            assert!(cache.total_bytes <= MAX_CACHE_BYTES);
            assert!(cached_summary("https://a.invalid/m", "demo_op", cx).is_none());
            assert!(cached_summary("https://big.invalid", "first", cx).is_none());
            assert!(cached_summary("https://big.invalid", "second", cx).is_some());
            assert!(cached_summary("https://big.invalid", "third", cx).is_some());
        });
    }

    #[gpui::test]
    fn coalesces_in_flight_requests_for_same_key(cx: &mut TestAppContext) {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let rx = Arc::new(Mutex::new(rx));
        let mock = cx.update(|cx| {
            test_hooks::install(
                cx,
                Duration::from_secs(1),
                Duration::from_secs(60),
                move |_, _| {
                    let _ = rx.lock().unwrap().recv();
                    Ok(synthetic_page("Shared summary", "Shared body"))
                },
            )
        });
        let a = cx.update(|cx| request("https://a.invalid".into(), "demo_op", cx));
        let b = cx.update(|cx| request("https://a.invalid".into(), "demo_op", cx));
        assert!(matches!(a, FetchState::Pending { .. }));
        assert!(matches!(b, FetchState::Pending { .. }));
        tx.send(()).unwrap();
        cx.run_until_parked();
        assert_eq!(mock.count(), 1);
        assert_eq!(
            cx.read(|cx| cached_summary("https://a.invalid", "demo_op", cx)),
            Some("Shared summary".into())
        );
    }

    #[test]
    fn generated_markdown_escapes_fields_and_computes_fence() {
        let entry = CatalogEntry {
            name: "demo_[x]".into(),
            name_lower: "demo_[x]".into(),
            forms: vec!["a demo ``` x".into()],
            category: "Test:*Cat*",
            page: Some("demo"),
        };
        let md = format_generated_opcode_markdown(
            &entry,
            Some("[evil](https://evil.example)"),
            Some("https://example.invalid/manual/opcodes/demo/"),
            true,
        );
        assert!(md.contains(r"### demo\_\[x\]"));
        assert!(md.contains(r"Test\:\*Cat\*"));
        assert!(md.contains("````\na demo ``` x\n````"));
        assert!(md.contains(r"\[evil\]\(https\://evil\.example\)"));
        assert!(md.contains("The manual page could not be read."));
        assert!(md.contains("[Open Manual](https://example.invalid/manual/opcodes/demo/)"));

        let escaped = escape_markdown("a:b.c-d+e=f$g&h");
        assert_eq!(escaped, r"a\:b\.c\-d\+e\=f\$g\&h");
        assert_eq!(inline_code("a\n\nb"), "`a  b`");
        assert_eq!(inline_code("`x`"), "`` `x` ``");

        let local = format_generated_opcode_markdown(
            &entry,
            None,
            Some("file:///tmp/manual/opcodes/demo/index.html"),
            false,
        );
        assert!(!local.contains("[Open Manual]("));
        assert!(local.contains("Open Manual in the editor menu"));
    }

    #[gpui::test]
    fn failure_map_stays_capped_during_offline_burst(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let _ = test_hooks::install(
                cx,
                Duration::from_secs(1),
                Duration::from_secs(60),
                |_, _| Err(ManualError::Network),
            );
            let cache = cx.global_mut::<ManualHelpCache>();
            for i in 0..(MAX_CACHE_ENTRIES + 40) {
                cache.insert_failure(("https://offline.invalid".into(), format!("op_{i}")));
            }
            assert!(cache.failures.len() <= MAX_CACHE_ENTRIES);
        });
    }
}
