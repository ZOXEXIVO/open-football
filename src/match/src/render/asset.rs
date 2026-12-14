use super::Held;
use crate::app::bill::MemoryBill;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::rc::Rc;

/// Charge at allocation, including any interval during which a replacement
/// and its predecessor are both live. A shared buffer has one charge.
pub struct Allocation {
    kind: Held,
    bytes: usize,
}

impl Allocation {
    pub fn new(kind: Held, bytes: usize) -> Self {
        MemoryBill::note(kind, bytes);
        Self { kind, bytes }
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

impl Drop for Allocation {
    fn drop(&mut self) {
        MemoryBill::release(self.kind, self.bytes);
    }
}

/// Identity is stable across clones and tied to the resource lifetime. A
/// draw batch retains its resources until the last reference is dropped.
#[derive(Debug)]
pub struct Handle<T>(Rc<T>);

impl<T> Handle<T> {
    pub fn new(value: T) -> Self {
        Self(Rc::new(value))
    }
}

impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T> PartialEq for Handle<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<T> Eq for Handle<T> {}

impl<T> Hash for Handle<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Rc::as_ptr(&self.0).hash(state);
    }
}

impl<T> Deref for Handle<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn sharing_keeps_one_charge_and_replacement_counts_the_overlap() {
        let start = MemoryBill::of(Held::Faces);
        let old = Handle::new(Allocation::new(Held::Faces, 96));
        let shared = old.clone();
        let mut batch = HashSet::new();
        batch.insert(old);
        batch.insert(shared.clone());
        assert_eq!(batch.len(), 1);
        assert_eq!(MemoryBill::of(Held::Faces), start + 96);
        let replacement = Handle::new(Allocation::new(Held::Faces, 64));
        assert_eq!(MemoryBill::of(Held::Faces), start + 160);
        drop(batch);
        assert_eq!(MemoryBill::of(Held::Faces), start + 160);
        drop(shared);
        assert_eq!(MemoryBill::of(Held::Faces), start + 64);
        drop(replacement);
        assert_eq!(MemoryBill::of(Held::Faces), start);
    }
}
