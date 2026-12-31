//! The wool of a sheep (`Sheep`): its colour and whether it is shorn, in one byte as players
//! are told it, the colour one of a new world has (`SheepColorSpawnRules`), and the grass it
//! eats to grow it back (`EatBlockGoal`).

use blazerod_data::Block;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::goals::Seen;
use super::{Mob, tagged};
use crate::body::{cell, state_at};
use crate::collision::BlockView;
use crate::game::mobs::biome_tagged;

/// The bit of the byte set while it is shorn; the colour is in the four below.
const SHORN: u8 = 16;
/// `reducedTickDelay` of the 40 ticks of a bite, and of the 4 before its end where it is taken.
const BITE: u8 = 20;
const BITTEN: u8 = 2;
/// The odds against beginning to eat, at each time the goals are asked.
const YOUNG_ODDS: i32 = 25;
const ODDS: i32 = 500;
/// The seconds a bite takes off what a young one has left to grow.
const GROWN_BY: i32 = 60;
/// `DyeColor.PINK`: one in five hundred of the commonest.
const PINK: u8 = 6;

/// What a tick asks of the game about the grass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Graze {
    /// The head goes down: players are told.
    Started,
    /// The bite is taken from what is in its cell, or under it.
    Bite,
}

impl Mob {
    /// The byte players are told.
    pub(crate) fn wool_byte(&self) -> i8 {
        self.wool as i8
    }

    /// Its colour, as `DyeColor` numbers them.
    #[must_use]
    pub(crate) fn color(&self) -> u8 {
        self.wool & (SHORN - 1)
    }

    pub(crate) fn set_color(&mut self, color: u8) {
        self.wool = self.wool & SHORN | color & (SHORN - 1);
    }

    #[must_use]
    pub(crate) fn shorn(&self) -> bool {
        self.wool & SHORN != 0
    }

    pub(crate) fn set_shorn(&mut self, shorn: bool) {
        self.wool = self.color() | if shorn { SHORN } else { 0 };
    }

    /// `ate`: the wool is back, and a young one is a minute nearer to being grown.
    pub(crate) fn ate(&mut self) {
        self.set_shorn(false);
        if self.baby() && !self.age_locked {
            self.set_age((self.age + GROWN_BY * 20).min(0));
        }
    }

    /// `EatBlockGoal.canUse`.
    pub(super) fn may_graze<V: BlockView>(&mut self, seen: &Seen<V>) -> bool {
        let odds = if self.baby() { YOUNG_ODDS } else { ODDS };
        if self.ai.random.next_int_bounded(odds) != 0 {
            return false;
        }
        let [x, y, z] = cell(self.position);
        let here = state_at(seen.world, [x, y, z]).block();
        tagged(here, "minecraft:edible_for_sheep")
            || state_at(seen.world, [x, y - 1, z]).block() == Block::GRASS_BLOCK
    }

    pub(super) fn start_grazing(&mut self) {
        self.ai.bite = BITE;
        self.graze = Some(Graze::Started);
        self.walk.stop();
    }

    pub(super) fn go_on_grazing(&mut self) {
        self.ai.bite = self.ai.bite.saturating_sub(1);
        if self.ai.bite == BITTEN {
            self.graze = Some(Graze::Bite);
        }
    }
}

/// `SheepColorSpawnRules`: the colour of a sheep made in a biome. The warm ones are mostly
/// brown, the cold ones black, the others white, one in five hundred of which is pink.
pub(crate) fn drawn_color(biome: Option<u16>, random: &mut LegacyRandom) -> u8 {
    let fits = |tag| biome.is_some_and(|biome| biome_tagged(biome, tag));
    // White 0, light gray 8, gray 7, black 15, brown 12: each list in its order, the last the
    // common colour of the climate.
    let (rare, common): ([(u8, i32); 4], u8) = if fits("minecraft:spawns_warm_variant_farm_animals")
    {
        ([(7, 5), (8, 5), (0, 5), (15, 3)], 12)
    } else if fits("minecraft:spawns_cold_variant_farm_animals") {
        ([(8, 5), (7, 5), (0, 5), (12, 3)], 15)
    } else {
        ([(15, 5), (7, 5), (8, 5), (12, 3)], 0)
    };
    let mut drawn = random.next_int_bounded(100);
    for (color, weight) in rare {
        drawn -= weight;
        if drawn < 0 {
            return color;
        }
    }
    if random.next_int_bounded(500) < 499 {
        common
    } else {
        PINK
    }
}

#[cfg(test)]
mod tests;
