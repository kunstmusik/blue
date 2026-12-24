//! One opcode listing for the application, keyed by the engine and library
//! paths in Program Settings. A menu takes what is there and never waits.
use super::menu::{self, Node};
use crate::{
    csound,
    engine::runtime::{RuntimePreferences, list_opcodes},
    settings,
};
use blue_host::engine::audio_io::opcodes::Opcode;
use gpui_kit::{
    App, Global,
    component::input::{EditorState, InputEvent},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

type Lister = fn(RuntimePreferences, &Arc<AtomicBool>) -> Result<Vec<Opcode>, String>;

struct Scan {
    lister: Lister,
    /// The engine and library of the running or finished listing.
    paths: Option<(String, String)>,
    /// Set when the listing succeeds. A failure is not repeated for its paths.
    menu: Option<Arc<Vec<Node>>>,
    cancelled: Arc<AtomicBool>,
}
impl Global for Scan {}

/// Lists opcodes when a Csound editor first receives focus. Without this call,
/// as in most tests, no engine starts.
pub(crate) fn install(cx: &mut App) {
    install_with(list_opcodes, cx);
}

pub(in super::super) fn install_with(lister: Lister, cx: &mut App) {
    cx.set_global(Scan {
        lister,
        paths: None,
        menu: None,
        cancelled: Arc::default(),
    });
    cx.observe_new::<EditorState>(|_, _, cx| {
        cx.subscribe_self(|editor: &mut EditorState, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Focus)
                && editor.language_name().as_ref() == csound::LANGUAGE
            {
                request(cx);
            }
        })
        .detach();
    })
    .detach();
}

fn paths(preferences: &RuntimePreferences) -> (String, String) {
    (preferences.engine.clone(), preferences.library.clone())
}

/// Starts a listing unless one was already made for the current paths.
pub(in super::super) fn request(cx: &mut App) {
    let preferences = settings::runtime_preferences(cx);
    let wanted = paths(&preferences);
    if !cx.has_global::<Scan>() || cx.global::<Scan>().paths.as_ref() == Some(&wanted) {
        return;
    }
    let scan = cx.global_mut::<Scan>();
    scan.cancelled.store(true, Ordering::Release);
    let cancelled = Arc::<AtomicBool>::default();
    scan.cancelled = cancelled.clone();
    scan.paths = Some(wanted);
    scan.menu = None;
    let lister = scan.lister;
    let token = cancelled.clone();
    let listing = cx.background_executor().spawn(async move {
        lister(preferences, &token).map(|opcodes| Arc::new(menu::scanned(&opcodes)))
    });
    cx.spawn(async move |cx| {
        let listed = listing.await;
        cx.update(|cx| {
            let scan = cx.global_mut::<Scan>();
            // A later request owns the result now.
            if Arc::ptr_eq(&scan.cancelled, &cancelled) {
                scan.menu = listed.ok();
            }
        });
    })
    .detach();
}

/// The listed opcodes of the current paths, or the bundled names.
pub(in super::super) fn current(cx: &App) -> Arc<Vec<Node>> {
    let wanted = paths(&settings::runtime_preferences(cx));
    cx.try_global::<Scan>()
        .filter(|scan| scan.paths.as_ref() == Some(&wanted))
        .and_then(|scan| scan.menu.clone())
        .unwrap_or_else(menu::bundled)
}

#[cfg(test)]
mod tests;
