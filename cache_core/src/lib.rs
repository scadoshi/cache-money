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
