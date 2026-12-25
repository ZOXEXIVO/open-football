use super::TransferListing;
use rayon::prelude::*;
use std::ops::{Index, IndexMut};
use std::sync::Arc;

type Entry = (usize, TransferListing);

#[derive(Clone, Copy, Debug)]
enum Location {
    Current(u32),
    Archived(u32, u32),
}

/// Listing IDs are permanent positions in publication order. Only the
/// current book participates in market passes. Closed batches are shared
/// across published worlds, including their reasons and original prices.
#[derive(Clone, Debug, Default)]
pub struct TransferListings {
    positions: Vec<Location>,
    current: Vec<Entry>,
    archive: Vec<Arc<Vec<Entry>>>,
}

impl TransferListings {
    pub fn len(&self) -> usize {
        self.positions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn push(&mut self, row: TransferListing) {
        self.current.push((self.len(), row));
        self.positions
            .push(Location::Current((self.current.len() - 1) as u32));
    }

    pub fn get(&self, id: usize) -> Option<&TransferListing> {
        let entry = match *self.positions.get(id)? {
            Location::Current(i) => &self.current[i as usize],
            Location::Archived(b, i) => &self.archive[b as usize][i as usize],
        };
        Some(&entry.1)
    }

    pub fn get_mut(&mut self, id: usize) -> Option<&mut TransferListing> {
        let index = match *self.positions.get(id)? {
            Location::Current(i) => i as usize,
            Location::Archived(b, i) => self.restore(b, i),
        };
        Some(&mut self.current[index].1)
    }

    /// All listings, including the archive, in original publication order.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &TransferListing> + ExactSizeIterator {
        (0..self.len()).map(|id| &self[id])
    }

    /// Bulk edits may reopen any historical row. The next market update
    /// will archive closed rows again. Daily writers use open_mut instead.
    pub fn iter_mut(
        &mut self,
    ) -> impl DoubleEndedIterator<Item = &mut TransferListing> + ExactSizeIterator {
        if !self.archive.is_empty() {
            for batch in self.archive.drain(..) {
                self.current.extend(Arc::unwrap_or_clone(batch));
            }
            self.current.sort_unstable_by_key(|e| e.0);
            self.reindex(0);
        }
        self.current.iter_mut().map(|(_, row)| row)
    }

    pub fn open(&self) -> impl DoubleEndedIterator<Item = &TransferListing> {
        self.open_with_ids().map(|(_, row)| row)
    }

    pub(crate) fn open_mut(&mut self) -> impl Iterator<Item = &mut TransferListing> {
        self.open_with_ids_mut().map(|(_, row)| row)
    }

    pub(crate) fn par_current(&self) -> impl IndexedParallelIterator<Item = &TransferListing> {
        self.current.par_iter().map(|(_, row)| row)
    }

    pub(super) fn open_with_ids(
        &self,
    ) -> impl DoubleEndedIterator<Item = (usize, &TransferListing)> {
        self.current
            .iter()
            .filter(|(_, row)| row.status.is_open())
            .map(|(id, row)| (*id, row))
    }

    pub(super) fn open_with_ids_mut(
        &mut self,
    ) -> impl Iterator<Item = (usize, &mut TransferListing)> {
        self.current
            .iter_mut()
            .filter(|(_, row)| row.status.is_open())
            .map(|(id, row)| (*id, row))
    }

    pub(super) fn compact(&mut self) {
        let mut closed: Vec<_> = self
            .current
            .extract_if(.., |(_, row)| !row.status.is_open())
            .collect();
        if closed.is_empty() {
            return;
        }
        closed.shrink_to_fit();
        if self.current.capacity() > 4 * self.current.len().max(64) {
            self.current.shrink_to(2 * self.current.len());
        }
        let batch = self.archive.len() as u32;
        for (i, (id, _)) in closed.iter().enumerate() {
            self.positions[*id] = Location::Archived(batch, i as u32);
        }
        self.archive.push(Arc::new(closed));
        self.reindex(0);
    }

    /// A failed registration can reopen a closed advert. Move just that
    /// advert back into its original order, leaving older snapshots intact.
    fn restore(&mut self, batch: u32, offset: u32) -> usize {
        let rows = Arc::make_mut(&mut self.archive[batch as usize]);
        let entry = rows.swap_remove(offset as usize);
        if let Some((id, _)) = rows.get(offset as usize) {
            self.positions[*id] = Location::Archived(batch, offset);
        }
        let at = self.current.partition_point(|(id, _)| *id < entry.0);
        self.current.insert(at, entry);
        self.reindex(at);
        at
    }

    fn reindex(&mut self, start: usize) {
        for (i, (id, _)) in self.current.iter().enumerate().skip(start) {
            self.positions[*id] = Location::Current(i as u32);
        }
    }
}

impl Index<usize> for TransferListings {
    type Output = TransferListing;

    fn index(&self, index: usize) -> &Self::Output {
        self.get(index).expect("listing id out of range")
    }
}

impl IndexMut<usize> for TransferListings {
    fn index_mut(&mut self, index: usize) -> &mut Self::Output {
        self.get_mut(index).expect("listing id out of range")
    }
}

impl Extend<TransferListing> for TransferListings {
    fn extend<T: IntoIterator<Item = TransferListing>>(&mut self, iter: T) {
        for row in iter {
            self.push(row);
        }
    }
}

impl<'a> IntoIterator for &'a TransferListings {
    type Item = &'a TransferListing;
    type IntoIter = Box<dyn DoubleEndedIterator<Item = Self::Item> + 'a>;

    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter())
    }
}

impl<'a> IntoIterator for &'a mut TransferListings {
    type Item = &'a mut TransferListing;
    type IntoIter = Box<dyn DoubleEndedIterator<Item = Self::Item> + 'a>;

    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter_mut())
    }
}
