#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Generation(u32);

impl Generation {
    pub fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

#[derive(Debug, Clone)]
pub struct Node<T> {
    previous: Option<usize>,
    next: Option<usize>,
    value: Option<T>,
    generation: Generation,
}

impl<T> Node<T> {
    pub fn new(previous: Option<usize>, next: Option<usize>, value: T) -> Self {
        Self {
            previous,
            next,
            value: Some(value),
            generation: Generation::default(),
        }
    }

    pub fn to_slot(&self, index: usize) -> Slot {
        Slot {
            index,
            generation: self.generation,
        }
    }

    pub fn bump_generation(&mut self) {
        self.generation = self.generation.next();
    }

    pub fn with_generation(mut self, generation: Generation) -> Self {
        self.generation = generation;
        self
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Slot {
    index: usize,
    generation: Generation,
}

impl Slot {
    fn new(index: usize) -> Self {
        Self {
            index,
            generation: Generation::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LinkedList<T> {
    nodes: Vec<Node<T>>,
    len: usize,
    head: usize,
    tail: usize,
    free: Vec<usize>,
}

impl<T> Default for LinkedList<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> LinkedList<T> {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            len: 0,
            head: 0,
            tail: 0,
            free: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn store(&mut self, new: Node<T>) -> Slot {
        let index = self.free.pop().unwrap_or(self.nodes.len());
        if let Some(old) = self.nodes.get_mut(index) {
            *old = new.with_generation(old.generation.next());
            old.to_slot(index)
        } else {
            self.nodes.push(new);
            Slot::new(index)
        }
    }

    pub fn push_front(&mut self, value: T) -> Slot {
        let empty = self.is_empty();
        let new = Node::new(None, (!empty).then_some(self.head), value);
        let slot = self.store(new);
        if empty {
            self.tail = slot.index;
        } else {
            self.nodes[self.head].previous = Some(slot.index);
        }
        self.head = slot.index;
        self.len += 1;
        slot
    }

    pub fn push_back(&mut self, value: T) -> Slot {
        let empty = self.is_empty();
        let new = Node::new((!empty).then_some(self.tail), None, value);
        let slot = self.store(new);
        if empty {
            self.head = slot.index;
        } else {
            self.nodes[self.tail].next = Some(slot.index);
        }
        self.tail = slot.index;
        self.len += 1;
        slot
    }

    pub fn remove(&mut self, slot: Slot) -> Option<T> {
        let Node {
            previous,
            next,
            value,
            ..
        } = self
            .nodes
            .get_mut(slot.index)
            .filter(|n| n.generation == slot.generation)?;
        let value = value.take()?;
        match (*previous, *next) {
            (None, None) => (),
            (None, Some(next)) => {
                self.nodes[next].previous = None;
                self.head = next;
            }
            (Some(previous), None) => {
                self.nodes[previous].next = None;
                self.tail = previous;
            }
            (Some(previous), Some(next)) => {
                self.nodes[previous].next = Some(next);
                self.nodes[next].previous = Some(previous);
            }
        }
        self.free.push(slot.index);
        self.len -= 1;
        Some(value)
    }

    pub fn get(&self, slot: Slot) -> Option<&T> {
        self.nodes
            .get(slot.index)
            .filter(|n| n.generation == slot.generation)
            .and_then(|n| n.value.as_ref())
    }

    pub fn get_mut(&mut self, slot: Slot) -> Option<&mut T> {
        self.nodes
            .get_mut(slot.index)
            .filter(|n| n.generation == slot.generation)
            .and_then(|n| n.value.as_mut())
    }

    pub fn move_to_front(&mut self, slot: Slot) -> Option<()> {
        let node = self.nodes.get(slot.index)?;
        if node.value.is_none() || node.generation != slot.generation {
            return None;
        }
        if self.head == slot.index {
            return Some(());
        }
        match (node.previous, node.next) {
            (None, _) => unreachable!("non head node must have previous"),
            (Some(previous), None) => {
                self.nodes[previous].next = None; // neighbor becomes tail
                self.tail = previous;
            }
            (Some(previous), Some(next)) => {
                self.nodes[previous].next = Some(next); // neighbors join
                self.nodes[next].previous = Some(previous);
            }
        }
        self.nodes[slot.index].previous = None; // node becomes head
        self.nodes[slot.index].next = Some(self.head);
        self.nodes[self.head].previous = Some(slot.index); // head becomes neighbor
        self.head = slot.index;
        Some(())
    }

    pub fn move_to_back(&mut self, slot: Slot) -> Option<()> {
        let node = self.nodes.get(slot.index)?;
        if node.value.is_none() || node.generation != slot.generation {
            return None;
        }
        if self.tail == slot.index {
            return Some(());
        }
        match (node.previous, node.next) {
            (_, None) => unreachable!("non tail node must have next"),
            (None, Some(next)) => {
                self.nodes[next].previous = None; // neighbor becomes head
                self.head = next;
            }
            (Some(previous), Some(next)) => {
                self.nodes[previous].next = Some(next); // neighbors join
                self.nodes[next].previous = Some(previous);
            }
        }
        self.nodes[slot.index].previous = Some(self.tail); // node becomes tail
        self.nodes[slot.index].next = None;
        self.nodes[self.tail].next = Some(slot.index); // tail becomes neighbor
        self.tail = slot.index;
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values from head to tail, following `next` links.
    fn forward<T: Clone>(list: &LinkedList<T>) -> Vec<T> {
        let mut values = Vec::new();
        let mut current = (!list.is_empty()).then_some(list.head);
        while let Some(slot) = current {
            let node = &list.nodes[slot];
            values.push(node.value.clone().expect("live node has a value"));
            current = node.next;
            assert!(
                values.len() <= list.len,
                "forward walk ran past len, links loop"
            );
        }
        values
    }

    /// Values from tail to head, following `previous` links.
    fn backward<T: Clone>(list: &LinkedList<T>) -> Vec<T> {
        let mut values = Vec::new();
        let mut current = (!list.is_empty()).then_some(list.tail);
        while let Some(slot) = current {
            let node = &list.nodes[slot];
            values.push(node.value.clone().expect("live node has a value"));
            current = node.previous;
            assert!(
                values.len() <= list.len,
                "backward walk ran past len, links loop"
            );
        }
        values
    }

    /// Both walks agree with each other and with `len`, and the ends have no outer links.
    fn assert_order<T: Clone + PartialEq + std::fmt::Debug>(list: &LinkedList<T>, expected: &[T]) {
        assert_eq!(list.len, expected.len());
        assert_eq!(forward(list), expected);
        let mut reversed = expected.to_vec();
        reversed.reverse();
        assert_eq!(backward(list), reversed);
        if !list.is_empty() {
            assert_eq!(list.nodes[list.head].previous, None);
            assert_eq!(list.nodes[list.tail].next, None);
        }
    }

    #[test]
    fn new_list_is_empty() {
        let list: LinkedList<i32> = LinkedList::new();
        assert!(list.is_empty());
        assert_order(&list, &[]);
    }

    #[test]
    fn single_push_front_is_head_and_tail() {
        let mut list = LinkedList::new();
        let slot = list.push_front(1);
        assert_eq!(list.head, slot.index);
        assert_eq!(list.tail, slot.index);
        assert_order(&list, &[1]);
    }

    #[test]
    fn single_push_back_is_head_and_tail() {
        let mut list = LinkedList::new();
        let slot = list.push_back(1);
        assert_eq!(list.head, slot.index);
        assert_eq!(list.tail, slot.index);
        assert_order(&list, &[1]);
    }

    #[test]
    fn push_front_puts_newest_first() {
        let mut list = LinkedList::new();
        list.push_front(1);
        list.push_front(2);
        list.push_front(3);
        assert_order(&list, &[3, 2, 1]);
    }

    #[test]
    fn push_back_puts_newest_last() {
        let mut list = LinkedList::new();
        list.push_back(1);
        list.push_back(2);
        list.push_back(3);
        assert_order(&list, &[1, 2, 3]);
    }

    #[test]
    fn mixed_pushes_keep_order() {
        let mut list = LinkedList::new();
        list.push_back(3);
        list.push_front(2);
        list.push_back(4);
        list.push_front(1);
        list.push_back(5);
        assert_order(&list, &[1, 2, 3, 4, 5]);
    }

    #[test]
    fn pushes_return_the_slot_holding_the_value() {
        let mut list = LinkedList::new();
        let a = list.push_back("a");
        let b = list.push_front("b");
        let c = list.push_back("c");
        assert_eq!(list.nodes[a.index].value, Some("a"));
        assert_eq!(list.nodes[b.index].value, Some("b"));
        assert_eq!(list.nodes[c.index].value, Some("c"));
    }

    #[test]
    fn store_reuses_a_free_slot_before_growing() {
        let mut list = LinkedList::new();
        list.push_back(1);
        list.push_back(2);
        list.free.push(0);
        let slot = list.store(Node::new(None, None, 9));
        assert_eq!(slot.index, 0);
        assert_eq!(slot.generation, Generation(1));
        assert_eq!(list.nodes[0].generation, slot.generation);
        assert_eq!(list.nodes.len(), 2);
        assert_eq!(list.nodes[0].value, Some(9));
    }

    #[test]
    fn store_grows_when_nothing_is_free() {
        let mut list = LinkedList::new();
        list.push_back(1);
        let slot = list.store(Node::new(None, None, 9));
        assert_eq!(slot.index, 1);
        assert_eq!(slot.generation, Generation(0));
        assert_eq!(list.nodes.len(), 2);
    }

    #[test]
    fn remove_head() {
        let mut list = LinkedList::new();
        let a = list.push_back(1);
        list.push_back(2);
        list.push_back(3);
        assert_eq!(list.remove(a), Some(1));
        assert_order(&list, &[2, 3]);
    }

    #[test]
    fn remove_tail() {
        let mut list = LinkedList::new();
        list.push_back(1);
        list.push_back(2);
        let c = list.push_back(3);
        assert_eq!(list.remove(c), Some(3));
        assert_order(&list, &[1, 2]);
    }

    #[test]
    fn remove_middle() {
        let mut list = LinkedList::new();
        list.push_back(1);
        let b = list.push_back(2);
        list.push_back(3);
        assert_eq!(list.remove(b), Some(2));
        assert_order(&list, &[1, 3]);
    }

    #[test]
    fn remove_only_node_empties_the_list() {
        let mut list = LinkedList::new();
        let a = list.push_back(1);
        assert_eq!(list.remove(a), Some(1));
        assert!(list.is_empty());
        assert_order(&list, &[]);
    }

    #[test]
    fn remove_twice_returns_none_and_leaves_len_alone() {
        let mut list = LinkedList::new();
        let a = list.push_back(1);
        list.push_back(2);
        assert_eq!(list.remove(a), Some(1));
        assert_eq!(list.remove(a), None);
        assert_eq!(list.free, vec![a.index]);
        assert_order(&list, &[2]);
    }

    #[test]
    fn remove_out_of_range_returns_none() {
        let mut list = LinkedList::new();
        list.push_back(1);
        assert_eq!(list.remove(Slot::new(99)), None);
        assert_order(&list, &[1]);
    }

    #[test]
    fn push_after_remove_reuses_the_slot() {
        let mut list = LinkedList::new();
        list.push_back(1);
        let b = list.push_back(2);
        list.push_back(3);
        list.remove(b);
        let d = list.push_front(4);
        assert_eq!(d.index, b.index);
        assert_ne!(d.generation, b.generation);
        assert_eq!(list.nodes.len(), 3);
        assert_order(&list, &[4, 1, 3]);
    }

    #[test]
    fn empty_then_refill_from_freed_slots() {
        let mut list = LinkedList::new();
        let slots: Vec<Slot> = (1..=3).map(|g| list.push_back(g)).collect();
        for slot in slots {
            list.remove(slot);
        }
        assert_order(&list, &[]);
        list.push_back(10);
        list.push_front(9);
        list.push_back(11);
        assert_eq!(list.nodes.len(), 3);
        assert_order(&list, &[9, 10, 11]);
    }

    #[test]
    fn remove_every_position_in_turn() {
        for target in 0..5 {
            let mut list = LinkedList::new();
            let slots: Vec<Slot> = (0..5).map(|g| list.push_back(g)).collect();
            assert_eq!(list.remove(slots[target]), Some(target));
            let expected: Vec<usize> = (0..5).filter(|g| *g != target).collect();
            assert_order(&list, &expected);
        }
    }

    #[test]
    fn stale_handle_cannot_remove_the_node_that_reused_its_slot() {
        let mut list = LinkedList::new();
        list.push_back(1);
        let stale = list.push_back(2);
        list.push_back(3);
        assert_eq!(list.remove(stale), Some(2));
        let fresh = list.push_back(4);
        assert_eq!(fresh.index, stale.index);
        assert_eq!(list.remove(stale), None);
        assert_order(&list, &[1, 3, 4]);
        assert_eq!(list.remove(fresh), Some(4));
        assert_order(&list, &[1, 3]);
    }

    #[test]
    fn generations_keep_climbing_across_reuses() {
        let mut list = LinkedList::new();
        let mut handles = vec![list.push_back(0)];
        for v in 1..=3 {
            list.remove(*handles.last().unwrap());
            handles.push(list.push_back(v));
        }
        assert!(handles.iter().all(|h| h.index == 0));
        let generations: Vec<Generation> = handles.iter().map(|h| h.generation).collect();
        assert_eq!(
            generations,
            vec![Generation(0), Generation(1), Generation(2), Generation(3)]
        );
        for old in &handles[..3] {
            assert_eq!(list.remove(*old), None);
        }
        assert_order(&list, &[3]);
    }

    #[test]
    fn get_returns_the_value_for_a_live_handle() {
        let mut list = LinkedList::new();
        let a = list.push_back("a");
        let b = list.push_front("b");
        assert_eq!(list.get(a), Some(&"a"));
        assert_eq!(list.get(b), Some(&"b"));
    }

    #[test]
    fn get_returns_none_after_remove() {
        let mut list = LinkedList::new();
        let a = list.push_back(1);
        list.remove(a);
        assert_eq!(list.get(a), None);
    }

    #[test]
    fn get_rejects_a_stale_handle_after_reuse() {
        let mut list = LinkedList::new();
        let stale = list.push_back(1);
        list.remove(stale);
        let fresh = list.push_back(2);
        assert_eq!(fresh.index, stale.index);
        assert_eq!(list.get(stale), None);
        assert_eq!(list.get(fresh), Some(&2));
    }

    #[test]
    fn get_out_of_range_returns_none() {
        let list: LinkedList<i32> = LinkedList::new();
        assert_eq!(list.get(Slot::new(5)), None);
    }

    #[test]
    fn get_mut_changes_the_value_in_place() {
        let mut list = LinkedList::new();
        list.push_back(1);
        let b = list.push_back(2);
        list.push_back(3);
        *list.get_mut(b).unwrap() = 20;
        assert_order(&list, &[1, 20, 3]);
    }

    #[test]
    fn get_mut_rejects_stale_and_removed_handles() {
        let mut list = LinkedList::new();
        let stale = list.push_back(1);
        list.remove(stale);
        assert!(list.get_mut(stale).is_none());
        list.push_back(2);
        assert!(list.get_mut(stale).is_none());
        assert!(list.get_mut(Slot::new(99)).is_none());
    }

    #[test]
    fn move_to_front_from_the_tail() {
        let mut list = LinkedList::new();
        list.push_back(1);
        list.push_back(2);
        let c = list.push_back(3);
        assert_eq!(list.move_to_front(c), Some(()));
        assert_order(&list, &[3, 1, 2]);
    }

    #[test]
    fn move_to_front_from_the_middle() {
        let mut list = LinkedList::new();
        list.push_back(1);
        let b = list.push_back(2);
        list.push_back(3);
        assert_eq!(list.move_to_front(b), Some(()));
        assert_order(&list, &[2, 1, 3]);
    }

    #[test]
    fn move_to_front_of_the_head_changes_nothing() {
        let mut list = LinkedList::new();
        let a = list.push_back(1);
        list.push_back(2);
        assert_eq!(list.move_to_front(a), Some(()));
        assert_order(&list, &[1, 2]);
    }

    #[test]
    fn move_to_front_of_the_only_node() {
        let mut list = LinkedList::new();
        let a = list.push_back(1);
        assert_eq!(list.move_to_front(a), Some(()));
        assert_order(&list, &[1]);
    }

    #[test]
    fn move_to_front_in_a_two_node_list() {
        let mut list = LinkedList::new();
        list.push_back(1);
        let b = list.push_back(2);
        assert_eq!(list.move_to_front(b), Some(()));
        assert_order(&list, &[2, 1]);
    }

    #[test]
    fn move_to_front_keeps_the_handle_valid() {
        let mut list = LinkedList::new();
        list.push_back(1);
        let b = list.push_back(2);
        list.move_to_front(b);
        assert_eq!(list.get(b), Some(&2));
        assert_eq!(list.remove(b), Some(2));
        assert_order(&list, &[1]);
    }

    #[test]
    fn move_to_front_rejects_removed_and_stale_handles() {
        let mut list = LinkedList::new();
        list.push_back(1);
        let stale = list.push_back(2);
        list.push_back(3);
        list.remove(stale);
        assert_eq!(list.move_to_front(stale), None);
        assert_order(&list, &[1, 3]);
        list.push_back(4);
        assert_eq!(list.move_to_front(stale), None);
        assert_order(&list, &[1, 3, 4]);
        assert_eq!(list.move_to_front(Slot::new(99)), None);
    }

    #[test]
    fn stale_handle_at_the_head_index_is_rejected() {
        let mut list = LinkedList::new();
        let stale = list.push_back(1);
        list.remove(stale);
        list.push_back(2);
        assert_eq!(list.head, stale.index);
        assert_eq!(list.move_to_front(stale), None);
    }

    #[test]
    fn move_to_front_repeatedly_cycles_the_list() {
        let mut list = LinkedList::new();
        let slots: Vec<Slot> = (0..4).map(|v| list.push_back(v)).collect();
        list.move_to_front(slots[3]);
        list.move_to_front(slots[2]);
        list.move_to_front(slots[1]);
        list.move_to_front(slots[0]);
        assert_order(&list, &[0, 1, 2, 3]);
        list.move_to_front(slots[2]);
        assert_order(&list, &[2, 0, 1, 3]);
    }

    #[test]
    fn move_to_back_from_the_head() {
        let mut list = LinkedList::new();
        let a = list.push_back(1);
        list.push_back(2);
        list.push_back(3);
        assert_eq!(list.move_to_back(a), Some(()));
        assert_order(&list, &[2, 3, 1]);
    }

    #[test]
    fn move_to_back_from_the_middle() {
        let mut list = LinkedList::new();
        list.push_back(1);
        let b = list.push_back(2);
        list.push_back(3);
        assert_eq!(list.move_to_back(b), Some(()));
        assert_order(&list, &[1, 3, 2]);
    }

    #[test]
    fn move_to_back_of_the_tail_changes_nothing() {
        let mut list = LinkedList::new();
        list.push_back(1);
        let b = list.push_back(2);
        assert_eq!(list.move_to_back(b), Some(()));
        assert_order(&list, &[1, 2]);
    }

    #[test]
    fn move_to_back_of_the_only_node() {
        let mut list = LinkedList::new();
        let a = list.push_back(1);
        assert_eq!(list.move_to_back(a), Some(()));
        assert_order(&list, &[1]);
    }

    #[test]
    fn move_to_back_in_a_two_node_list() {
        let mut list = LinkedList::new();
        let a = list.push_back(1);
        list.push_back(2);
        assert_eq!(list.move_to_back(a), Some(()));
        assert_order(&list, &[2, 1]);
    }

    #[test]
    fn move_to_back_keeps_the_handle_valid() {
        let mut list = LinkedList::new();
        let a = list.push_back(1);
        list.push_back(2);
        list.move_to_back(a);
        assert_eq!(list.get(a), Some(&1));
        assert_eq!(list.remove(a), Some(1));
        assert_order(&list, &[2]);
    }

    #[test]
    fn move_to_back_rejects_removed_and_stale_handles() {
        let mut list = LinkedList::new();
        list.push_back(1);
        let stale = list.push_back(2);
        list.push_back(3);
        list.remove(stale);
        assert_eq!(list.move_to_back(stale), None);
        assert_order(&list, &[1, 3]);
        list.push_front(4);
        assert_eq!(list.move_to_back(stale), None);
        assert_order(&list, &[4, 1, 3]);
        assert_eq!(list.move_to_back(Slot::new(99)), None);
    }

    #[test]
    fn stale_handle_at_the_tail_index_is_rejected() {
        let mut list = LinkedList::new();
        let stale = list.push_back(1);
        list.remove(stale);
        list.push_back(2);
        assert_eq!(list.tail, stale.index);
        assert_eq!(list.move_to_back(stale), None);
    }

    #[test]
    fn moves_in_both_directions_keep_links_consistent() {
        let mut list = LinkedList::new();
        let s: Vec<Slot> = (0..5).map(|v| list.push_back(v)).collect();
        list.move_to_back(s[0]);
        assert_order(&list, &[1, 2, 3, 4, 0]);
        list.move_to_front(s[4]);
        assert_order(&list, &[4, 1, 2, 3, 0]);
        list.move_to_back(s[2]);
        assert_order(&list, &[4, 1, 3, 0, 2]);
        list.move_to_front(s[0]);
        assert_order(&list, &[0, 4, 1, 3, 2]);
        list.remove(s[1]);
        list.move_to_back(s[0]);
        assert_order(&list, &[4, 3, 2, 0]);
    }
}
