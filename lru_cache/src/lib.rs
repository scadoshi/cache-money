use std::{collections::HashMap, hash::Hash, num::NonZeroUsize, rc::Rc};

use linked_list::{LinkedList, Slot};

/// A cached value and the slot of its key in the recency list.
#[derive(Debug, Default)]
pub struct Entry<V> {
    value: V,
    slot: Slot,
}

impl<V> Entry<V> {
    /// Pairs a value with its recency slot.
    pub fn new(value: V, slot: Slot) -> Self {
        Self { value, slot }
    }
}

/// A fixed-capacity cache that evicts the least recently used entry.
///
/// Keys live in a map for lookup and in a linked list ordered from most to least
/// recently used. Each entry keeps its key's slot, so a use moves it to the front in O(1).
#[derive(Debug)]
pub struct LruCache<K, V> {
    entries: HashMap<Rc<K>, Entry<V>>,
    recency: LinkedList<Rc<K>>,
    capacity: NonZeroUsize,
}

/// What an insert did to the cache.
#[derive(Debug, PartialEq, Eq)]
pub enum InsertOutcome<T> {
    /// The key was new and there was room for it.
    Inserted,
    /// The key was already cached; holds its previous value.
    Replaced(T),
    /// The key was new and the cache was full; holds the least recently used value that was dropped.
    Evicted(T),
}

impl<K, V> LruCache<K, V>
where
    K: PartialEq + Eq + Hash + Clone + Default,
    V: Clone + PartialEq + Eq + Default,
{
    /// Creates an empty cache that holds at most `capacity` entries.
    pub fn new(capacity: NonZeroUsize) -> Self {
        Self {
            entries: HashMap::new(),
            recency: LinkedList::new(),
            capacity,
        }
    }

    /// Returns true when no entries are stored.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Inserts or updates `key` and marks it most recently used.
    ///
    /// Updating an existing key never evicts. Inserting a new key into a full cache
    /// drops the least recently used entry first.
    pub fn insert(&mut self, key: K, mut value: V) -> InsertOutcome<V> {
        if let Some(old) = self.entries.get_mut(&key) {
            std::mem::swap(&mut value, &mut old.value);
            self.recency
                .move_to_front(old.slot)
                .expect("entry slot should be live in recency");
            return InsertOutcome::Replaced(value);
        }
        let key = Rc::new(key);
        if self.entries.len() < self.capacity.get() {
            let slot = self.recency.push_front(Rc::clone(&key));
            let entry = Entry::new(value, slot);
            self.entries.insert(key, entry);
            InsertOutcome::Inserted
        } else {
            let old = self
                .entries
                .remove(&self.recency.pop_back().expect("non-empty implies tail"))
                .expect("every listed key has an entry")
                .value;
            self.entries.insert(
                Rc::clone(&key),
                Entry::new(value, self.recency.push_front(key)),
            );
            InsertOutcome::Evicted(old)
        }
    }

    /// Returns the value for `key` and marks it most recently used.
    pub fn get(&mut self, key: &K) -> Option<&V> {
        self.entries.get(key).map(|e| {
            self.recency.move_to_front(e.slot);
            &e.value
        })
    }

    /// Removes `key` and frees its slot in the recency list, returning its value.
    pub fn remove(&mut self, key: &K) -> Option<V> {
        self.entries.remove(key).map(|r| {
            self.recency.remove(r.slot);
            r.value
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache(capacity: usize) -> LruCache<char, u32> {
        LruCache::new(NonZeroUsize::new(capacity).unwrap())
    }

    /// Reads a key the way a caller would. Note this counts as a use.
    fn get(cache: &mut LruCache<char, u32>, key: char) -> Option<u32> {
        cache.get(&key).copied()
    }

    #[test]
    fn empty() {
        let mut cache = cache(2);
        assert!(cache.is_empty());
        assert_eq!(get(&mut cache, 'a'), None);
        assert_eq!(cache.remove(&'a'), None);
    }

    #[test]
    fn lru() {
        // the car test: a get counts as a use, so b is the one evicted
        let mut cache = cache(2);
        cache.insert('a', 1);
        cache.insert('b', 2);
        assert_eq!(get(&mut cache, 'a'), Some(1));
        cache.insert('c', 3);
        assert_eq!(get(&mut cache, 'b'), None, "b should be evicted");
        assert_eq!(get(&mut cache, 'a'), Some(1));
        assert_eq!(get(&mut cache, 'c'), Some(3));
    }

    #[test]
    fn single() {
        // capacity 1: head and tail are the same slot
        let mut cache = cache(1);
        cache.insert('a', 1);
        assert_eq!(get(&mut cache, 'a'), Some(1));
        cache.insert('b', 2);
        assert_eq!(get(&mut cache, 'a'), None, "a should be evicted");
        assert_eq!(get(&mut cache, 'b'), Some(2));
    }

    #[test]
    fn update() {
        // updating a key returns the old value and counts as a use
        let mut cache = cache(2);
        cache.insert('a', 1);
        cache.insert('b', 2);
        assert_eq!(cache.insert('a', 10), InsertOutcome::Replaced(1));
        cache.insert('c', 3);
        assert_eq!(get(&mut cache, 'b'), None, "b should be evicted");
        assert_eq!(get(&mut cache, 'a'), Some(10));
        assert_eq!(get(&mut cache, 'c'), Some(3));
    }

    #[test]
    fn remove() {
        // a removed key frees its slot, so the next insert evicts nobody
        let mut cache = cache(2);
        cache.insert('a', 1);
        cache.insert('b', 2);
        assert_eq!(cache.remove(&'a'), Some(1));
        assert_eq!(get(&mut cache, 'a'), None);
        cache.insert('c', 3);
        assert_eq!(get(&mut cache, 'b'), Some(2));
        assert_eq!(get(&mut cache, 'c'), Some(3));
    }

    #[test]
    fn refill() {
        // removing the only key, then inserting again
        let mut cache = cache(2);
        cache.insert('a', 1);
        assert_eq!(cache.remove(&'a'), Some(1));
        cache.insert('b', 2);
        assert_eq!(get(&mut cache, 'a'), None);
        assert_eq!(get(&mut cache, 'b'), Some(2));
    }

    #[test]
    fn churn() {
        // many evictions in a row: only the last three keys survive
        let mut cache = cache(3);
        let keys = ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j'];
        for (value, &key) in (0..).zip(&keys) {
            cache.insert(key, value);
        }
        for &key in &keys[..7] {
            assert_eq!(get(&mut cache, key), None, "{key:?} should be evicted");
        }
        assert_eq!(get(&mut cache, 'h'), Some(7));
        assert_eq!(get(&mut cache, 'i'), Some(8));
        assert_eq!(get(&mut cache, 'j'), Some(9));
    }

    #[test]
    fn existing() {
        let mut cache = cache(2);
        cache.insert('a', 1);
        cache.insert('a', 2);
        cache.insert('a', 2); // same value again
        cache.insert('b', 3);
        assert_eq!(get(&mut cache, 'a'), Some(2), "a should not be evicted");
        assert_eq!(get(&mut cache, 'b'), Some(3));
    }

    #[test]
    fn slot() {
        // issue 2: a key placed in a freed slot must remember that slot
        let mut cache = cache(2);
        cache.insert('a', 1);
        cache.insert('b', 2);
        cache.remove(&'a'); // frees a's slot
        cache.insert('c', 3); // takes the freed slot; order is c, b
        get(&mut cache, 'b'); // order is b, c
        get(&mut cache, 'c'); // order should be c, b; a wrong slot leaves b, c
        cache.insert('d', 4); // evicts the tail
        assert_eq!(get(&mut cache, 'b'), None, "b should be evicted");
        assert_eq!(get(&mut cache, 'c'), Some(3), "c was used last, keep it");
        assert_eq!(get(&mut cache, 'd'), Some(4));
    }

    #[test]
    fn reuse() {
        // issue 3: a slot reused on eviction must not also sit in the free list
        let mut cache = cache(2);
        cache.insert('a', 1);
        cache.insert('b', 2);
        cache.insert('c', 3); // evicts a, reuses its slot
        cache.insert('d', 4); // must evict b, not overwrite c
        assert_eq!(get(&mut cache, 'a'), None);
        assert_eq!(get(&mut cache, 'b'), None, "b should be evicted");
        assert_eq!(get(&mut cache, 'c'), Some(3), "c should survive");
        assert_eq!(get(&mut cache, 'd'), Some(4));
    }

    #[test]
    fn returns() {
        // a new key is Inserted, an existing key gives back its old value,
        // and a new key in a full cache gives back the evicted value
        let mut cache = cache(2);
        assert_eq!(cache.insert('a', 1), InsertOutcome::Inserted);
        assert_eq!(cache.insert('b', 2), InsertOutcome::Inserted);
        assert_eq!(cache.insert('c', 3), InsertOutcome::Evicted(1));
        assert_eq!(cache.insert('c', 30), InsertOutcome::Replaced(3));
    }

    #[test]
    fn evicts_the_least_recently_used_value() {
        // a get moves a to the front, so b is the one handed back
        let mut cache = cache(2);
        cache.insert('a', 1);
        cache.insert('b', 2);
        get(&mut cache, 'a');
        assert_eq!(cache.insert('c', 3), InsertOutcome::Evicted(2));
    }

    #[test]
    fn replacing_never_evicts() {
        // updating a key in a full cache keeps every key
        let mut cache = cache(2);
        cache.insert('a', 1);
        cache.insert('b', 2);
        assert_eq!(cache.insert('a', 10), InsertOutcome::Replaced(1));
        assert_eq!(cache.insert('b', 20), InsertOutcome::Replaced(2));
        assert_eq!(get(&mut cache, 'a'), Some(10));
        assert_eq!(get(&mut cache, 'b'), Some(20));
    }
}
