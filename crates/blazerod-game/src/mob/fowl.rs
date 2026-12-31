//! What a bird does of its own (`Chicken.aiStep`): it flutters down, and lays.

use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::Mob;

/// The least ticks between two eggs, and how many more may be drawn.
const LEAST: i32 = 6000;

/// The ticks until the next one.
pub(crate) fn laying_wait(random: &mut LegacyRandom) -> i32 {
    random.next_int_bounded(LEAST) + LEAST
}

impl Mob {
    /// Once a tick, after it has moved.
    pub(super) fn flutter(&mut self) {
        if self.species.lays.is_none() {
            return;
        }
        if !self.body.on_ground && self.body.velocity[1] < 0.0 {
            self.body.velocity[1] *= 0.6;
        }
        if !self.dead() && !self.baby() && !self.jockey() {
            self.egg_time = self.egg_time.saturating_sub(1);
        }
    }

    /// Whether the game is to have it lay now.
    pub(crate) fn due_to_lay(&self) -> bool {
        let lays = self.species.lays.is_some() && !self.dead() && !self.baby();
        lays && self.egg_time <= 0 && !self.jockey()
    }

    /// A chicken a zombie rode, which only a file says so far.
    fn jockey(&self) -> bool {
        let tag = self.tag("IsChickenJockey");
        tag.and_then(blazerod_nbt::Tag::as_int)
            .is_some_and(|is| is != 0)
    }
}

#[cfg(test)]
mod tests;
