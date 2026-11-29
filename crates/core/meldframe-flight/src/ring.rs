//! A ring that holds the newest entries within a count and a byte budget.

use std::collections::VecDeque;

/// Entries with a size each; the oldest go first when a new one would pass either cap. An entry bigger than the byte
/// cap is not kept at all (it would empty the ring for nothing).
#[derive(Debug, Clone)]
pub struct Ring<T> {
    items: VecDeque<(usize, T)>,
    bytes: usize,
    max_entries: usize,
    max_bytes: usize,
}

impl<T> Ring<T> {
    pub fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            items: VecDeque::new(),
            bytes: 0,
            max_entries,
            max_bytes,
        }
    }

    /// Adds `item` of `size` bytes. Returns false when it was too big to keep.
    pub fn push(&mut self, size: usize, item: T) -> bool {
        if size > self.max_bytes || self.max_entries == 0 {
            return false;
        }
        while self.items.len() >= self.max_entries || self.bytes + size > self.max_bytes {
            if let Some((old, _)) = self.items.pop_front() {
                self.bytes -= old;
            }
        }
        self.bytes += size;
        self.items.push_back((size, item));
        true
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// The newest `n` entries, oldest of them first.
    pub fn newest(&self, n: usize) -> impl Iterator<Item = &T> {
        let skip = self.items.len().saturating_sub(n);
        self.items.iter().skip(skip).map(|(_, t)| t)
    }
}
