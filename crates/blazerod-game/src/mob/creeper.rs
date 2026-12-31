//! `Creeper` and `SwellGoal`: the fuse of a creeper. A tick only notes the hiss and the blast,
//! [`crate::game`] makes them.

use blazerod_data::EntityType;
use blazerod_nbt::Tag;

use super::Mob;
use super::goals::{Seen, squared};
use crate::collision::BlockView;

/// It starts to swell within this of its target and stops past [`GIVES_UP`], both squared.
const STARTS: f64 = 3.0 * 3.0;
const GIVES_UP: f64 = 7.0 * 7.0;
/// `maxSwell` and `explosionRadius` of one which says nothing.
const FUSE: i32 = 30;
const RADIUS: i32 = 3;

#[derive(Debug, Clone)]
pub(crate) struct Fuse {
    /// Ticks it has swollen.
    pub(crate) swell: i32,
    /// 1 while it swells, -1 while it goes down.
    pub(crate) dir: i32,
    /// It has started to hiss, and it blows up: for the game to do.
    pub(crate) primed: bool,
    pub(crate) blown: bool,
}

impl Default for Fuse {
    fn default() -> Self {
        Self {
            swell: 0,
            dir: -1,
            primed: false,
            blown: false,
        }
    }
}

impl Mob {
    pub(crate) fn creeper(&self) -> bool {
        self.species.kind == EntityType::CREEPER
    }

    fn number(&self, name: &str, unsaid: i32) -> i32 {
        let said = self.tag(name).and_then(Tag::as_int);
        said.unwrap_or(unsaid)
    }

    /// Struck by lightning: its blast is twice as wide.
    pub(crate) fn powered(&self) -> bool {
        self.number("powered", 0) != 0
    }

    /// Lit with flint and steel: nothing stops it any more.
    pub(crate) fn ignited(&self) -> bool {
        self.number("ignited", 0) != 0
    }

    /// The power of its blast.
    pub(crate) fn blast_power(&self) -> f32 {
        let radius = self.number("ExplosionRadius", RADIUS).max(0);
        (radius * if self.powered() { 2 } else { 1 }) as f32
    }

    /// `Creeper.tick`.
    pub(super) fn tick_fuse(&mut self) {
        if self.ignited() {
            self.fuse.dir = 1;
        }
        if self.fuse.dir > 0 && self.fuse.swell == 0 {
            self.fuse.primed = true;
        }
        let whole = self.number("Fuse", FUSE);
        self.fuse.swell = (self.fuse.swell + self.fuse.dir).max(0);
        if self.fuse.swell >= whole {
            self.fuse.swell = whole;
            self.fuse.blown = true;
        }
    }

    /// `SwellGoal.canUse`: swelling already, or its target within three blocks.
    pub(super) fn swells<V: BlockView>(&self, seen: &Seen<V>) -> bool {
        let near = |player: crate::experience_orb::Follower| {
            squared(self.position, player.position) < STARTS
        };
        self.fuse.dir > 0 || self.target_of(seen).is_some_and(near)
    }

    /// `SwellGoal.tick`.
    pub(super) fn swell<V: BlockView>(&mut self, seen: &Seen<V>) {
        let near = self.target_of(seen).is_some_and(|player| {
            squared(self.position, player.position) <= GIVES_UP && self.sees(&player, seen)
        });
        self.fuse.dir = if near { 1 } else { -1 };
    }
}

#[cfg(test)]
mod tests;
