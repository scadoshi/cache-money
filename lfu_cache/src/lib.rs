use std::{
    collections::{BTreeMap, HashMap, btree_map},
    hash::Hash,
    num::NonZeroUsize,
    rc::Rc,
};

use cache_core::InsertOutcome;
use linked_list::{LinkedList, Slot};

/// A cached value, how many times its key has been used, and its slot in that use count's bucket.
struct Entry<V> {
    value: V,
    uses: u64,
    slot: Slot,
}

impl<V> Entry<V> {
    /// Pairs a value with its slot in bucket 0, since a new key has no uses yet.
    pub fn new(value: V, slot: Slot) -> Self {
        Self {
            value,
            uses: 0,
            slot,
        }
    }
}

/// A fixed-capacity cache that evicts the least frequently used entry.
///
/// Keys live in a map for lookup and in buckets keyed by use count. Each bucket is a
/// linked list ordered from most to least recently used, so ties evict the oldest key.
pub struct LfuCache<K, V> {
    entries: HashMap<Rc<K>, Entry<V>>,
    buckets: BTreeMap<u64, LinkedList<Rc<K>>>,
    capacity: NonZeroUsize,
}

impl<K: Eq + Hash, V> LfuCache<K, V> {
    /// Creates an empty cache that holds at most `capacity` entries.
    pub fn new(capacity: NonZeroUsize) -> Self {
        Self {
            entries: HashMap::new(),
            buckets: BTreeMap::new(),
            capacity,
        }
    }

    /// Returns true when no entries are stored.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns how many entries are stored.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Inserts or updates `key`.
    ///
    /// Updating an existing key counts as a use and never evicts. Inserting a new key
    /// into a full cache drops the least frequently used entry first, and the new key
    /// starts with no uses.
    pub fn insert(&mut self, key: K, mut value: V) -> InsertOutcome<V> {
        if let Some(old) = self.entries.get_mut(&key) {
            std::mem::swap(&mut value, &mut old.value);
            let key = self
                .buckets
                .get_mut(&old.uses)
                .expect("every entry has a bucket")
                .remove(old.slot)
                .expect("every entry's bucket holds its slot");
            if self.buckets[&old.uses].is_empty() {
                self.buckets.remove(&old.uses);
            }
            old.uses += 1;
            let slot = self.buckets.entry(old.uses).or_default().push_front(key);
            old.slot = slot;
            return InsertOutcome::Replaced(value);
        }
        let key = Rc::new(key);
        if self.entries.len() < self.capacity.get() {
            let slot = self
                .buckets
                .entry(0)
                .or_default()
                .push_front(Rc::clone(&key));
            let entry = Entry::new(value, slot);
            self.entries.insert(key, entry);
            InsertOutcome::Inserted
        } else {
            let mut bucket = self.buckets.first_entry().expect("not empty");
            let old = self
                .entries
                .remove(&bucket.get_mut().pop_back().expect("not empty"))
                .expect("every key has an entry");
            if bucket.get().is_empty() {
                bucket.remove();
            }
            self.entries.insert(
                Rc::clone(&key),
                Entry::new(value, self.buckets.entry(0).or_default().push_front(key)),
            );
            InsertOutcome::Evicted(old.value)
        }
    }

    /// Returns the value for `key` and counts it as a use.
    pub fn get(&mut self, key: &K) -> Option<&V> {
        let entry = self.entries.get_mut(key)?;
        let btree_map::Entry::Occupied(mut bucket) = self.buckets.entry(entry.uses) else {
            unreachable!("every entry has a bucket");
        };
        let key = bucket
            .get_mut()
            .remove(entry.slot)
            .expect("every entry's bucket holds its slot");
        if bucket.get().is_empty() {
            bucket.remove();
        }
        entry.uses += 1;
        entry.slot = self.buckets.entry(entry.uses).or_default().push_front(key);
        Some(&entry.value)
    }

    /// Removes `key` and frees its slot, returning its value.
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let entry = self.entries.remove(key)?;
        let btree_map::Entry::Occupied(mut bucket) = self.buckets.entry(entry.uses) else {
            unreachable!("every entry has a bucket");
        };
        bucket
            .get_mut()
            .remove(entry.slot)
            .expect("every entry's bucket holds its slot");
        if bucket.get().is_empty() {
            bucket.remove();
        }
        Some(entry.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache(capacity: usize) -> LfuCache<char, u32> {
        LfuCache::new(NonZeroUsize::new(capacity).unwrap())
    }

    /// Reads a key the way a caller would. Note this counts as a use.
    fn get(cache: &mut LfuCache<char, u32>, key: char) -> Option<u32> {
        cache.get(&key).copied()
    }

    /// No empty buckets, every entry sits in the bucket for its use count,
    /// and the buckets hold exactly as many keys as the map.
    fn assert_consistent(cache: &LfuCache<char, u32>) {
        assert!(cache.entries.len() <= cache.capacity.get());
        assert!(
            cache.buckets.values().all(|b| !b.is_empty()),
            "no empty buckets"
        );
        let listed: usize = cache.buckets.values().map(LinkedList::len).sum();
        assert_eq!(listed, cache.entries.len());
        for (key, entry) in &cache.entries {
            let bucket = &cache.buckets[&entry.uses];
            assert_eq!(
                bucket.get(entry.slot),
                Some(key),
                "slot is in its uses bucket"
            );
        }
    }

    #[test]
    fn empty() {
        let mut cache = cache(2);
        assert!(cache.is_empty());
        assert_eq!(cache.len(), 0);
        assert_eq!(get(&mut cache, 'a'), None);
        assert_eq!(cache.remove(&'a'), None);
        assert_consistent(&cache);
    }

    #[test]
    fn insert_then_get() {
        let mut cache = cache(2);
        assert_eq!(cache.insert('a', 1), InsertOutcome::Inserted);
        assert_eq!(cache.insert('b', 2), InsertOutcome::Inserted);
        assert_eq!(cache.len(), 2);
        assert_eq!(get(&mut cache, 'a'), Some(1));
        assert_eq!(get(&mut cache, 'b'), Some(2));
        assert_consistent(&cache);
    }

    #[test]
    fn evicts_the_least_used() {
        let mut cache = cache(2);
        cache.insert('a', 1);
        cache.insert('b', 2);
        get(&mut cache, 'a');
        get(&mut cache, 'a');
        get(&mut cache, 'b');
        assert_eq!(cache.insert('c', 3), InsertOutcome::Evicted(2));
        assert_eq!(get(&mut cache, 'b'), None);
        assert_eq!(get(&mut cache, 'a'), Some(1));
        assert_eq!(get(&mut cache, 'c'), Some(3));
        assert_consistent(&cache);
    }

    #[test]
    fn ties_evict_the_least_recently_used() {
        // a and b both have one use; a was used first, so it goes
        let mut cache = cache(2);
        cache.insert('a', 1);
        cache.insert('b', 2);
        get(&mut cache, 'a');
        get(&mut cache, 'b');
        assert_eq!(cache.insert('c', 3), InsertOutcome::Evicted(1));
        assert_eq!(get(&mut cache, 'b'), Some(2));
        assert_consistent(&cache);
    }

    #[test]
    fn untouched_keys_tie_at_zero() {
        // nothing read, so the oldest insert goes
        let mut cache = cache(3);
        cache.insert('a', 1);
        cache.insert('b', 2);
        cache.insert('c', 3);
        assert_eq!(cache.insert('d', 4), InsertOutcome::Evicted(1));
        assert_eq!(cache.insert('e', 5), InsertOutcome::Evicted(2));
        assert_consistent(&cache);
    }

    #[test]
    fn a_new_key_is_the_next_victim() {
        // a fresh key starts at zero uses, below everything that has been read
        let mut cache = cache(2);
        cache.insert('a', 1);
        cache.insert('b', 2);
        get(&mut cache, 'a');
        get(&mut cache, 'b');
        cache.insert('c', 3);
        assert_eq!(cache.insert('d', 4), InsertOutcome::Evicted(3));
        assert_eq!(get(&mut cache, 'b'), Some(2));
        assert_consistent(&cache);
    }

    #[test]
    fn replace_returns_the_old_value_and_counts_as_a_use() {
        let mut cache = cache(2);
        cache.insert('a', 1);
        cache.insert('b', 2);
        assert_eq!(cache.insert('a', 10), InsertOutcome::Replaced(1));
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.insert('c', 3), InsertOutcome::Evicted(2));
        assert_eq!(get(&mut cache, 'a'), Some(10));
        assert_consistent(&cache);
    }

    #[test]
    fn replacing_in_a_full_cache_never_evicts() {
        let mut cache = cache(2);
        cache.insert('a', 1);
        cache.insert('b', 2);
        assert_eq!(cache.insert('b', 20), InsertOutcome::Replaced(2));
        assert_eq!(cache.insert('b', 200), InsertOutcome::Replaced(20));
        assert_eq!(get(&mut cache, 'a'), Some(1));
        assert_eq!(get(&mut cache, 'b'), Some(200));
        assert_consistent(&cache);
    }

    #[test]
    fn repeated_gets_keep_climbing() {
        // the second get on the same key uses the slot the first one stored
        let mut cache = cache(2);
        cache.insert('a', 1);
        for _ in 0..5 {
            assert_eq!(get(&mut cache, 'a'), Some(1));
            assert_consistent(&cache);
        }
        assert_eq!(cache.entries[&'a'].uses, 5);
        assert_eq!(cache.buckets.len(), 1);
    }

    #[test]
    fn gets_leave_no_empty_buckets() {
        let mut cache = cache(3);
        cache.insert('a', 1);
        cache.insert('b', 2);
        get(&mut cache, 'a');
        get(&mut cache, 'b');
        get(&mut cache, 'b');
        assert_eq!(
            cache.buckets.keys().copied().collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert_consistent(&cache);
    }

    #[test]
    fn remove_returns_the_value_and_frees_room() {
        let mut cache = cache(2);
        cache.insert('a', 1);
        cache.insert('b', 2);
        assert_eq!(cache.remove(&'a'), Some(1));
        assert_eq!(cache.remove(&'a'), None);
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.insert('c', 3), InsertOutcome::Inserted);
        assert_eq!(get(&mut cache, 'b'), Some(2));
        assert_eq!(get(&mut cache, 'c'), Some(3));
        assert_consistent(&cache);
    }

    #[test]
    fn remove_drops_an_emptied_bucket() {
        let mut cache = cache(2);
        cache.insert('a', 1);
        get(&mut cache, 'a');
        cache.remove(&'a');
        assert!(cache.buckets.is_empty());
        assert!(cache.is_empty());
        assert_consistent(&cache);
    }

    #[test]
    fn capacity_one() {
        let mut cache = cache(1);
        cache.insert('a', 1);
        get(&mut cache, 'a');
        get(&mut cache, 'a');
        // even a well-used key goes when it is the only one
        assert_eq!(cache.insert('b', 2), InsertOutcome::Evicted(1));
        assert_eq!(get(&mut cache, 'a'), None);
        assert_eq!(get(&mut cache, 'b'), Some(2));
        assert_consistent(&cache);
    }

    #[test]
    fn eviction_recreates_bucket_zero() {
        // the only key at zero uses is evicted, then the new key needs bucket zero again
        let mut cache = cache(2);
        cache.insert('a', 1);
        get(&mut cache, 'a');
        cache.insert('b', 2);
        assert_eq!(cache.insert('c', 3), InsertOutcome::Evicted(2));
        assert_eq!(
            cache.buckets.keys().copied().collect::<Vec<_>>(),
            vec![0, 1]
        );
        assert_consistent(&cache);
    }

    #[test]
    fn churn_stays_consistent() {
        let mut cache = cache(3);
        for (i, key) in ('a'..='z').enumerate() {
            cache.insert(key, i as u32);
            if i % 3 == 0 {
                get(&mut cache, key);
            }
            if i % 5 == 0 {
                cache.remove(&key);
            }
            assert_consistent(&cache);
        }
        assert!(cache.len() <= 3);
    }
}
