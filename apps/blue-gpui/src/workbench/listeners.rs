//! Pin project callbacks to their actual window. GPUI's entity-relative
//! subscriptions follow the last window that read an entity. Every frame
//! reads this workbench to determine command availability.
use super::Workbench;
use gpui_kit::*;

// These field entities are remounted when their host changes. Keep each
// input's subscription on the same native window as its focus listeners.
pub(super) fn listen<V: 'static, T: EventEmitter<E> + 'static, E: 'static>(
    cx: &mut Context<V>,
    entity: &Entity<T>,
    window: &Window,
    action: impl FnMut(&mut V, &Entity<T>, &E, &mut Window, &mut Context<V>) + 'static,
) -> Subscription {
    listen_in(cx, entity, window.window_handle(), action)
}

pub(super) fn listen_in<V: 'static, T: EventEmitter<E> + 'static, E: 'static>(
    cx: &mut Context<V>,
    entity: &Entity<T>,
    handle: AnyWindowHandle,
    mut action: impl FnMut(&mut V, &Entity<T>, &E, &mut Window, &mut Context<V>) + 'static,
) -> Subscription {
    let owner = cx.weak_entity();
    App::subscribe(cx, entity, move |source, event, cx| {
        _ = handle.update(cx, |_, window, cx| {
            _ = owner.update(cx, |view, cx| action(view, &source, event, window, cx));
        });
    })
}

// Long-lived score editors keep their identity and follow their new host.
pub(super) fn follow_project<V: 'static>(
    cx: &mut Context<V>,
    project: &Entity<super::ProjectEditor>,
    host: fn(&V) -> AnyWindowHandle,
    sync: fn(&mut V, &mut Window, &mut Context<V>),
) -> Subscription {
    let editor = cx.weak_entity();
    App::observe(cx, project, move |_, cx| {
        let Some(editor) = editor.upgrade() else {
            return;
        };
        _ = host(editor.read(cx)).update(cx, |_, window, cx| {
            editor.update(cx, |view, cx| sync(view, window, cx));
        });
    })
}

impl Workbench {
    pub(super) fn observe_main<T: 'static>(
        cx: &mut Context<Self>,
        entity: &Entity<T>,
        window: &mut Window,
        mut action: impl FnMut(&mut Self, Entity<T>, &mut Window, &mut Context<Self>) + 'static,
    ) -> Subscription {
        let owner = cx.weak_entity();
        window.observe(entity, cx, move |source, window, cx| {
            _ = owner.update(cx, |this, cx| {
                if Self::owns_window(window, cx) {
                    action(this, source, window, cx)
                }
            });
        })
    }

    pub(super) fn subscribe_main<T: EventEmitter<E> + 'static, E: 'static>(
        cx: &mut Context<Self>,
        entity: &Entity<T>,
        window: &mut Window,
        mut action: impl FnMut(&mut Self, &Entity<T>, &E, &mut Window, &mut Context<Self>) + 'static,
    ) -> Subscription {
        let owner = cx.weak_entity();
        window.subscribe(entity, cx, move |source, event, window, cx| {
            _ = owner.update(cx, |this, cx| {
                if Self::owns_window(window, cx) {
                    action(this, &source, event, window, cx)
                }
            });
        })
    }
}
