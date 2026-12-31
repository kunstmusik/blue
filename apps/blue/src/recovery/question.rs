//! GPUI exposes fallback prompts through the window. Native sheets also
//! need a shared guard for the owner and its floating panels.
use crate::workbench::Workbench;
use gpui_kit::{App, EntityId, Global, Window, component::WindowExt};
use std::{
    collections::HashMap,
    rc::{Rc, Weak},
};

#[derive(Default)]
struct Questions(HashMap<EntityId, Weak<()>>);
impl Global for Questions {}

pub(crate) fn question_pending(key: EntityId, cx: &App) -> bool {
    cx.try_global::<Questions>()
        .and_then(|q| q.0.get(&key))
        .is_some_and(|w| w.strong_count() != 0)
}

/// Hold the lease through the answer and final identity check. Dropping a
/// task also frees the slot, even when its window has already disappeared.
pub(crate) fn claim(owner: Option<EntityId>, window: &mut Window, cx: &mut App) -> Option<Rc<()>> {
    if owner != crate::window_content_id(window, cx)
        || window.has_active_prompt()
        || window.has_active_dialog(cx)
    {
        return None;
    }
    let key = Workbench::recovery_prompt_key(window, cx)?;
    claim_project(key, cx)
}

/// The main Workbench already holds its own entity mutably. It checks all
/// frame guards before calling this with the known project identity.
pub(crate) fn claim_project(key: EntityId, cx: &mut App) -> Option<Rc<()>> {
    if question_pending(key, cx) {
        return None;
    }
    let token = Rc::new(());
    let questions = &mut cx.default_global::<Questions>().0;
    questions.retain(|_, weak| weak.strong_count() != 0);
    questions.insert(key, Rc::downgrade(&token));
    Some(token)
}
