//! Project audio queries can overlap. Only another request of the same
//! kind supersedes a lookup, but both retire with the Workbench.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
pub(super) struct AudioLookups {
    pub(super) browse: Lookup,
    pub(super) discovery: Lookup,
}

impl AudioLookups {
    pub(super) fn cancel_all(&mut self) {
        self.browse.cancel();
        self.discovery.cancel();
    }
}

impl Drop for AudioLookups {
    fn drop(&mut self) {
        self.cancel_all();
    }
}

#[derive(Default)]
pub(super) struct Lookup(Option<Arc<AtomicBool>>);

impl Lookup {
    pub(super) fn start(&mut self, token: &Arc<AtomicBool>) {
        self.cancel();
        self.0 = Some(token.clone());
    }

    pub(super) fn cancel(&mut self) {
        if let Some(token) = self.0.take() {
            token.store(true, Ordering::Release);
        }
    }

    pub(super) fn abandon(&mut self, token: &Arc<AtomicBool>) {
        if self.finish(token) {
            token.store(true, Ordering::Release);
        }
    }

    // A completed scan can pass its live token on to the repair dialog.
    pub(super) fn finish(&mut self, token: &Arc<AtomicBool>) -> bool {
        self.0
            .take_if(|current| Arc::ptr_eq(current, token))
            .is_some()
    }

    #[cfg(test)]
    pub(super) fn active(&self) -> Option<&Arc<AtomicBool>> {
        self.0.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_browse_cannot_clear_its_replacement_or_cancel_discovery() {
        let mut lookups = AudioLookups::default();
        let old = Arc::default();
        let new = Arc::default();
        let scan = Arc::default();
        lookups.browse.start(&old);
        lookups.discovery.start(&scan);
        lookups.browse.start(&new);
        assert!(old.load(Ordering::Acquire));
        assert!(!lookups.browse.finish(&old));
        assert!(lookups.discovery.finish(&scan));
        lookups.cancel_all();
        assert!(new.load(Ordering::Acquire));
        assert!(!lookups.browse.finish(&new));
        drop(lookups);
        assert!(!scan.load(Ordering::Acquire));
    }

    #[test]
    fn undeliverable_browse_releases_only_its_own_slot() {
        let mut browse = Lookup::default();
        let old = Arc::default();
        let new = Arc::default();
        browse.start(&old);
        browse.start(&new);
        browse.abandon(&old);
        assert!(!new.load(Ordering::Acquire));
        browse.abandon(&new);
        assert!(new.load(Ordering::Acquire));
        assert!(browse.active().is_none());
    }

    #[test]
    fn dropping_the_owner_cancels_both_pending_workers() {
        let mut lookups = AudioLookups::default();
        let browse = Arc::default();
        let scan = Arc::default();
        lookups.browse.start(&browse);
        lookups.discovery.start(&scan);
        drop(lookups);
        assert!(browse.load(Ordering::Acquire));
        assert!(scan.load(Ordering::Acquire));
    }
}
