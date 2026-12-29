//! A bound on what the connections not yet in the game keep of their unfinished frames,
//! which vanilla does not have: 1000 of them holding 2 MiB each took 2 GiB.

use std::sync::atomic::{AtomicUsize, Ordering};

use blazerod_protocol::KEPT_CAPACITY;

/// What all the connections may keep, together, beyond [`KEPT_CAPACITY`] each. No packet
/// the vanilla client sends before the game reaches that much.
pub const SHARED: usize = 64 * 1024 * 1024;

/// The bytes of [`SHARED`] in use.
#[derive(Debug, Default)]
pub struct Room(AtomicUsize);

/// What one connection holds of the [`Room`], given back when dropped.
pub struct Held<'a> {
    room: &'a Room,
    bytes: usize,
}

impl Room {
    pub fn held(&self) -> Held<'_> {
        Held {
            room: self,
            bytes: 0,
        }
    }
}

impl Held<'_> {
    /// Accounts for a receive buffer of this capacity. `false` when there is no room left
    /// for it: the connection must then be closed.
    #[must_use]
    pub fn keep(&mut self, capacity: usize) -> bool {
        let wanted = capacity.saturating_sub(KEPT_CAPACITY);
        let Room(used) = self.room;
        if let Some(more) = wanted.checked_sub(self.bytes) {
            let taken = used.try_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                Some(used + more).filter(|&total| total <= SHARED)
            });
            if taken.is_err() {
                return false;
            }
        } else {
            used.fetch_sub(self.bytes - wanted, Ordering::Relaxed);
        }
        self.bytes = wanted;
        true
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.room.0.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_room_is_bounded_and_given_back() {
        let room = Room::default();
        let (mut first, mut second) = (room.held(), room.held());
        // What each keeps on its own takes nothing.
        assert!(first.keep(KEPT_CAPACITY));
        assert_eq!(room.0.load(Ordering::Relaxed), 0);
        assert!(first.keep(SHARED));
        assert!(!second.keep(2 * KEPT_CAPACITY + 1));
        assert!(second.keep(2 * KEPT_CAPACITY));
        assert!(second.keep(KEPT_CAPACITY));
        assert_eq!(room.0.load(Ordering::Relaxed), SHARED - KEPT_CAPACITY);
        assert!(first.keep(4 * KEPT_CAPACITY));
        assert!(second.keep(SHARED - 2 * KEPT_CAPACITY));
        drop(first);
        drop(second);
        assert_eq!(room.0.load(Ordering::Relaxed), 0);
    }
}
