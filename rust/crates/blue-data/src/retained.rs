//! Retained storage for linear history. Charge each root once for its inline
//! representation and each owning field only for the storage it points to.
//! This is a portable budget, not an allocator or process RSS measurement.
use crate::project::{ProjectDocument, ProjectOperation, UndoRecord};
use std::{alloc::Layout, sync::Arc};

pub(crate) trait Retained {
    fn heap_bytes(&self) -> usize;
}

macro_rules! measure {
    ($($ty:ty),*) => {$(
        impl $ty {
            /// Estimated retained bytes, including inline storage and spare
            /// capacity. Shared allocations are charged in full per owner.
            pub fn retained_bytes(&self) -> usize {
                size_of::<Self>().saturating_add(self.heap_bytes())
            }
        }
    )*};
}
measure!(UndoRecord, ProjectOperation, ProjectDocument);

macro_rules! inline {
    ($($ty:ty),*) => {$(
        impl Retained for $ty {
            fn heap_bytes(&self) -> usize { 0 }
        }
    )*};
}
inline!(
    str,
    i128,
    std::sync::atomic::AtomicU64,
    (),
    bool,
    char,
    u8,
    u16,
    u32,
    u64,
    usize,
    i8,
    i16,
    i32,
    i64,
    isize,
    f32,
    f64,
    &'static str
);

impl Retained for String {
    fn heap_bytes(&self) -> usize {
        self.capacity()
    }
}

impl<T: Retained> Retained for Option<T> {
    fn heap_bytes(&self) -> usize {
        self.as_ref().map_or(0, Retained::heap_bytes)
    }
}

impl<T: Retained + ?Sized> Retained for Box<T> {
    fn heap_bytes(&self) -> usize {
        size_of_val(&**self).saturating_add((**self).heap_bytes())
    }
}

impl<T: Retained + ?Sized> Retained for Arc<T> {
    fn heap_bytes(&self) -> usize {
        // Include strong and weak counters and alignment for unsized tails.
        let Ok((allocation, _)) = Layout::new::<[usize; 2]>().extend(Layout::for_value(&**self))
        else {
            return usize::MAX;
        };
        allocation
            .pad_to_align()
            .size()
            .saturating_add((**self).heap_bytes())
    }
}

impl<T: Retained, const N: usize> Retained for [T; N] {
    fn heap_bytes(&self) -> usize {
        contents(self)
    }
}

impl<T: Retained> Retained for Vec<T> {
    fn heap_bytes(&self) -> usize {
        self.capacity()
            .saturating_mul(size_of::<T>())
            .saturating_add(contents(self))
    }
}

fn contents<T: Retained>(items: &[T]) -> usize {
    // No per-sample walk for buffers of plain values. Every owning
    // container supported by this trait has drop glue.
    if !std::mem::needs_drop::<T>() {
        return 0;
    }
    items.iter().fold(0usize, |bytes, item| {
        bytes.saturating_add(item.heap_bytes())
    })
}

impl<A: Retained, B: Retained> Retained for (A, B) {
    fn heap_bytes(&self) -> usize {
        self.0.heap_bytes().saturating_add(self.1.heap_bytes())
    }
}

impl<T: Retained> Retained for [T] {
    fn heap_bytes(&self) -> usize {
        contents(self)
    }
}

impl<A: Retained, B: Retained, C: Retained> Retained for (A, B, C) {
    fn heap_bytes(&self) -> usize {
        self.0
            .heap_bytes()
            .saturating_add(self.1.heap_bytes())
            .saturating_add(self.2.heap_bytes())
    }
}

// Hash tables expose usable capacity, not bucket count. Allow twice that
// many slots plus control bytes, including the small-table minimum.
fn table<T>(capacity: usize) -> usize {
    if capacity == 0 {
        return 0;
    }
    capacity
        .saturating_mul(2)
        .max(4)
        .saturating_mul(size_of::<T>().saturating_add(1))
        .saturating_add(16)
}

impl<K: Retained, V: Retained> Retained for std::collections::HashMap<K, V> {
    fn heap_bytes(&self) -> usize {
        self.iter()
            .fold(table::<(K, V)>(self.capacity()), |n, (k, v)| {
                n.saturating_add(k.heap_bytes())
                    .saturating_add(v.heap_bytes())
            })
    }
}

impl<K: Retained> Retained for std::collections::HashSet<K> {
    fn heap_bytes(&self) -> usize {
        self.iter().fold(table::<K>(self.capacity()), |n, k| {
            n.saturating_add(k.heap_bytes())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::ProjectCodeField;

    #[test]
    fn charge_spare_capacity_and_each_reference_to_a_shared_value() {
        #[derive(Retained)]
        struct Nested {
            names: Vec<String>,
        }
        #[derive(Retained)]
        struct Owner(Arc<Nested>);
        #[derive(Retained)]
        enum Payload {
            Empty,
            One(Owner),
            Pair { left: Owner, right: Owner },
        }

        let mut names = Vec::with_capacity(12);
        names.push(String::with_capacity(4096));
        let buffers = names.capacity() * size_of::<String>() + names[0].capacity();
        let shared = Arc::new(Nested { names });
        let expected = size_of::<[usize; 2]>() + size_of::<Nested>() + buffers;
        assert_eq!(Payload::Empty.heap_bytes(), 0);
        assert_eq!(Payload::One(Owner(shared.clone())).heap_bytes(), expected);
        let pair = Payload::Pair {
            left: Owner(shared.clone()),
            right: Owner(shared),
        };
        assert_eq!(pair.heap_bytes(), expected * 2);
    }

    #[test]
    fn prospective_edit_document_and_replay_charge_the_current_owner() {
        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(include_str!("../../../fixtures/sine.blue"), "doc", "doc")
                .ok
        );
        let before = doc.retained_bytes();
        let mut code = String::with_capacity(100_000);
        code.push_str("; one short line");
        let capacity = code.capacity();
        let op = ProjectOperation::ProjectCode(
            doc.project_code_patch(ProjectCodeField::GlobalScore, code),
        );
        assert!(op.retained_bytes() >= capacity + size_of::<ProjectOperation>());
        let inverse = doc.submit(op).unwrap().unwrap().inverse;
        assert!(doc.retained_bytes() >= before + capacity);
        assert!(inverse.retained_bytes() < capacity);
        let redo = doc.replay(&inverse).unwrap().inverse;
        assert!(redo.retained_bytes() >= capacity + size_of::<UndoRecord>());
        let undo = doc.replay(&redo).unwrap().inverse;
        assert!(undo.retained_bytes() < capacity);
    }
}
