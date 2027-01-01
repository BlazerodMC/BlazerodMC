//! The layouts made lately. One is made once for all the chunks its pieces reach, and
//! the one unused for the longest is dropped when there are too many.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use super::Layout;

/// The most layouts kept. A village has about 150 pieces, so this is a few megabytes.
pub const CAPACITY: usize = 128;

/// Which structure, and the chunk it starts in.
pub type Key = (usize, i32, i32);

#[derive(Debug)]
struct Kept<T> {
    /// How many times anything was asked: the order of the uses.
    uses: u64,
    /// With the last use of each; none where nothing starts, which is kept too.
    layouts: HashMap<Key, (u64, Option<Arc<T>>)>,
    /// How many were made.
    made: u64,
}

#[derive(Debug)]
pub struct Layouts<T = Layout> {
    capacity: usize,
    kept: Mutex<Kept<T>>,
}

impl<T> Default for Layouts<T> {
    fn default() -> Self {
        Self::new(CAPACITY)
    }
}

impl<T> Layouts<T> {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            kept: Mutex::new(Kept {
                uses: 0,
                layouts: HashMap::new(),
                made: 0,
            }),
        }
    }

    /// The layout of `key`, made by `make` if it is not kept. `make` runs without the
    /// lock: two threads may both make one, and both get the first which was kept.
    pub fn get_or_make(&self, key: Key, make: impl FnOnce() -> Option<T>) -> Option<Arc<T>> {
        {
            let mut kept = self.lock();
            kept.uses += 1;
            let now = kept.uses;
            if let Some((used, layout)) = kept.layouts.get_mut(&key) {
                *used = now;
                return layout.clone();
            }
        }
        let made = make().map(Arc::new);
        let mut kept = self.lock();
        let now = kept.uses;
        kept.made += 1;
        if let Some((_, first)) = kept.layouts.get(&key) {
            return first.clone();
        }
        if kept.layouts.len() >= self.capacity {
            let oldest = kept.layouts.iter().min_by_key(|(_, entry)| entry.0);
            if let Some(oldest) = oldest.map(|(&key, _)| key) {
                kept.layouts.remove(&oldest);
            }
        }
        kept.layouts.insert(key, (now, made.clone()));
        made
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn made(&self) -> u64 {
        self.lock().made
    }

    fn lock(&self) -> MutexGuard<'_, Kept<T>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::{super::Cost, *};

    /// A layout told apart by `mark`.
    fn layout(mark: i32) -> Option<Layout> {
        Some(Layout {
            pieces: Vec::new(),
            center: [mark, 0, 0],
            cost: Cost::default(),
        })
    }

    /// The mark of what is kept for `key`, made with `mark` if it is not.
    fn ask(store: &Layouts, key: i32, mark: i32) -> i32 {
        let found = store.get_or_make((0, key, 0), || layout(mark));
        found.unwrap().center[0]
    }

    #[test]
    fn a_layout_is_made_once_for_its_structure_and_chunk() {
        let store = Layouts::default();
        assert_eq!(ask(&store, 1, 10), 10);
        assert_eq!(ask(&store, 1, 11), 10);
        for (key, mark) in [((0, 2, 0), 12), ((0, 1, 1), 13), ((1, 1, 0), 14)] {
            let found = store.get_or_make(key, || layout(mark));
            assert_eq!(found.unwrap().center[0], mark);
        }
        // Where nothing starts is not looked for again.
        assert!(store.get_or_make((0, 3, 0), || None).is_none());
        assert!(store.get_or_make((0, 3, 0), || layout(15)).is_none());
    }

    #[test]
    fn the_layout_unused_for_the_longest_is_dropped() {
        let store = Layouts::new(3);
        for key in [1, 2, 3] {
            ask(&store, key, key);
        }
        ask(&store, 1, 0);
        ask(&store, 4, 4);
        assert_eq!(store.lock().layouts.len(), 3);
        // 2 was the oldest; 1 was used since.
        for key in [1, 3, 4] {
            assert_eq!(ask(&store, key, 100), key);
        }
        assert_eq!(ask(&store, 2, 100), 100);
    }

    #[test]
    fn a_layout_is_made_off_the_lock_and_the_first_kept_wins() {
        let store = Layouts::new(1);
        let found = store.get_or_make((0, 1, 0), || {
            assert!(store.kept.try_lock().is_ok());
            // As another thread which was faster.
            assert_eq!(ask(&store, 1, 20), 20);
            layout(21)
        });
        assert_eq!(found.unwrap().center[0], 20);
        assert_eq!(ask(&store, 1, 22), 20);
        assert_eq!(Layouts::<Layout>::new(0).capacity, 1);
    }
}
