use std::{
    collections::{BTreeMap, HashMap},
    num::NonZeroUsize,
    rc::Rc,
};

use linked_list::{LinkedList, Slot};

struct Entry<V> {
    value: V,
    bucket: usize,
    slot: Slot,
}

pub struct LfuCache<K, V> {
    entries: HashMap<Rc<K>, Entry<V>>,
    buckets: BTreeMap<usize, LinkedList<Rc<K>>>,
    capacity: NonZeroUsize,
}

impl<K, V> LfuCache<K, V> {
    pub fn new(capacity: NonZeroUsize) -> Self {
        Self {
            entries: HashMap::new(),
            buckets: BTreeMap::new(),
            capacity,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        todo!();
    }

    pub fn get(&mut self, key: &K) -> Option<&V> {
        todo!();
    }

    pub fn remove(&mut self, key: &K) -> Option<V> {
        todo!();
    }
}
