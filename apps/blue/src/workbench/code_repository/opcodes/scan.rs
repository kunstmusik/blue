//! One opcode listing for the application, keyed by the engine and library
//! paths in Program Settings. A menu takes what is there and never waits.
use super::menu::{self, Node, OpcodeCatalog};
use crate::{
    csound,
    engine::runtime::{RuntimePreferences, list_opcodes},
    lifecycle::{begin_observing, is_observed, observe_new},
    settings,
};
use blue_host::engine::audio_io::opcodes::Opcode;
use gpui_kit::{
    App, Context, Entity, Global,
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
    result: Option<(Arc<Vec<Node>>, Arc<OpcodeCatalog>)>,
    cancelled: Arc<AtomicBool>,
}
impl Global for Scan {}

/// Lists opcodes when a Csound editor first receives focus. Without this call,
/// as in most tests, no engine starts.
pub(crate) fn install(cx: &mut App) {
    install_with(list_opcodes, cx);
}

#[cfg(test)]
pub(crate) fn install_with(lister: Lister, cx: &mut App) {
    install_inner(lister, cx);
}

#[cfg(not(test))]
fn install_with(lister: Lister, cx: &mut App) {
    install_inner(lister, cx);
}

fn install_inner(lister: Lister, cx: &mut App) {
    cx.set_global(Scan {
        lister,
        paths: None,
        result: None,
        cancelled: Arc::default(),
    });
    observe_new::<EditorState>(cx, observe_focus);
}

fn observe_focus(_: &mut EditorState, cx: &mut Context<EditorState>) {
    if begin_observing::<Scan, _>(cx) {
        cx.subscribe_self(|editor: &mut EditorState, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Focus)
                && editor.language_name().as_ref() == csound::LANGUAGE
            {
                request(cx);
            }
        })
        .detach();
    }
}

pub(crate) fn recover_focus(editor: &Entity<EditorState>, cx: &mut App) {
    if cx.has_global::<Scan>() && !is_observed::<Scan>(editor.entity_id(), cx) {
        editor.update(cx, observe_focus);
        // The editor is already focused when Kit makes it available here.
        if editor.read(cx).language_name().as_ref() == csound::LANGUAGE {
            request(cx);
        }
    }
}

fn paths(preferences: &RuntimePreferences) -> (String, String) {
    (preferences.engine.clone(), preferences.library.clone())
}

/// Starts a listing unless one was already made for the current paths.
pub(crate) fn request(cx: &mut App) {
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
    scan.result = None;
    let lister = scan.lister;
    let token = cancelled.clone();
    let listing = cx.background_executor().spawn(async move {
        lister(preferences, &token).map(|opcodes| {
            (
                Arc::new(menu::scanned(&opcodes)),
                OpcodeCatalog::from_scanned(&opcodes),
            )
        })
    });
    cx.spawn(async move |cx| {
        let listed = listing.await;
        cx.update(|cx| {
            let scan = cx.global_mut::<Scan>();
            // A later request owns the result now.
            if Arc::ptr_eq(&scan.cancelled, &cancelled) {
                scan.result = listed.ok();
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
        .and_then(|scan| scan.result.as_ref().map(|(menu, _)| menu.clone()))
        .unwrap_or_else(menu::bundled)
}

/// The completion catalog of the current paths, or the bundled names.
/// Never starts or waits for a scan.
pub(crate) fn catalog(cx: &App) -> Arc<OpcodeCatalog> {
    let wanted = paths(&settings::runtime_preferences(cx));
    cx.try_global::<Scan>()
        .filter(|scan| scan.paths.as_ref() == Some(&wanted))
        .and_then(|scan| scan.result.as_ref().map(|(_, catalog)| catalog.clone()))
        .unwrap_or_else(OpcodeCatalog::bundled)
}

#[cfg(test)]
mod tests;
