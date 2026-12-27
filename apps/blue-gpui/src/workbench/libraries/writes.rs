//! All project windows use one user database. Deliver individual events after
//! the writer's update, without borrowing other panels during publication.
use super::{Libraries, Source};
use gpui_kit::*;

struct Writes;
impl EventEmitter<Source> for Writes {}

struct Shared(Entity<Writes>);
impl Global for Shared {}

pub(super) fn observe(cx: &mut Context<Libraries>) -> Subscription {
    if !cx.has_global::<Shared>() {
        let writes = cx.new(|_| Writes);
        cx.set_global(Shared(writes));
    }
    let writes = cx.global::<Shared>().0.clone();
    cx.subscribe(&writes, |panel, _, source: &Source, cx| {
        if panel.source.as_ref().is_some_and(|s| s.same_store(source)) {
            panel.store_changed(cx);
        }
    })
}

impl Source {
    fn same_store(&self, other: &Self) -> bool {
        match (self, other) {
            #[cfg(not(test))]
            (Self::User, Self::User) => true,
            #[cfg(test)]
            (Self::Disposable { profile: a, .. }, Self::Disposable { profile: b, .. }) => {
                a.database == b.database
            }
        }
    }

    pub(in crate::workbench) fn notify_write(self, cx: &mut App) {
        if let Some(writes) = cx.try_global::<Shared>().map(|s| s.0.clone()) {
            writes.update(cx, |_, cx| cx.emit(self));
        }
    }
}
