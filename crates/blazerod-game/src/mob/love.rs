//! Food given to a creature: the love of an adult and the growth of a young one (`Animal`,
//! `AgeableMob`).

use blazerod_data::EntityType;
use blazerod_worldgen::random::RandomSource;

use super::Mob;

/// The ticks of love after a feeding.
const LOVE: i32 = 600;
/// The ticks during which a young one which was fed shows it grows, and how often it does.
const SHOWN: u8 = 40;
const EVERY: u8 = 4;

/// What a creature made of the food it was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fed {
    /// An adult, which now looks for another one.
    InLove,
    /// A young one, which is nearer to being grown.
    Grew,
}

impl Mob {
    /// `Animal.mobInteract` with its food, from the player of `by`. `None` if it has no use for it.
    pub(crate) fn feed(&mut self, by: u128) -> Option<Fed> {
        // `Hoglin.mobInteract`: one which was fed stays.
        let hoglin = self.species.kind == EntityType::HOGLIN;
        // `canFallInLove`: not one which something repels.
        if self.age == 0 && self.love <= 0 && self.pacified == 0 {
            self.persistent |= hoglin;
            (self.love, self.love_cause) = (LOVE, Some(by));
            return Some(Fed::InLove);
        }
        if self.age >= 0 || self.age_locked {
            return None;
        }
        self.persistent |= hoglin;
        // A tenth of the seconds left, in the single precision and the rounding of the game.
        let left = self.age.saturating_neg();
        let seconds = ((left / 20) as f32 * 0.1) as i32;
        // Never all of it: a young one does not grow up from being fed.
        self.forced_age = self.forced_age.saturating_add(seconds * 20);
        if self.growth_shown == 0 {
            self.growth_shown = SHOWN;
        }
        self.set_age(self.age + seconds * 20);
        Some(Fed::Grew)
    }

    /// The end of `aiStep` for love and growth.
    pub(super) fn pass_love(&mut self) {
        self.shows_growth = self.growth_shown > 0 && self.growth_shown.is_multiple_of(EVERY);
        self.growth_shown = self.growth_shown.saturating_sub(1);
        // Only a grown one which has rested stays in love.
        self.love = if self.age == 0 {
            (self.love - 1).max(0)
        } else {
            0
        };
    }

    /// Where a particle of this creature appears: `getRandomX`, `getRandomY` and half a block.
    pub(crate) fn somewhere(&mut self) -> [f64; 3] {
        let [width, height, _] = self.dimensions();
        let [x, y, z] = self.position;
        let mut across = || f64::from(width) * (2.0 * self.ai.random.next_double() - 1.0);
        let x = x + across();
        let y = y + f64::from(height) * self.ai.random.next_double() + 0.5;
        let z = z + f64::from(width) * (2.0 * self.ai.random.next_double() - 1.0);
        [x, y, z]
    }
}

#[cfg(test)]
mod tests;
