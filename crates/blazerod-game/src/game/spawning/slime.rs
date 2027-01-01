//! Where slimes appear by themselves (`Slime.checkSlimeSpawnRules`): at night in swamps,
//! as much as the moon is full, and deep down in one chunk in ten, which the seed chooses.

use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::super::Game;
use super::super::mobs::biome_tagged;
use super::super::mobs::habits::MOON;

/// Whether slimes appear deep down in the chunk `x, z` of the world of `seed`
/// (`WorldgenRandom.seedSlimeChunk`, in Java's arithmetic).
pub(super) fn slime_chunk(seed: i64, x: i32, z: i32) -> bool {
    let seeded = seed
        .wrapping_add(i64::from(x.wrapping_mul(x).wrapping_mul(4_987_142)))
        .wrapping_add(i64::from(x.wrapping_mul(5_947_611)))
        .wrapping_add(i64::from(z.wrapping_mul(z)).wrapping_mul(4_392_871))
        .wrapping_add(i64::from(z.wrapping_mul(389_711)))
        ^ 987_234_911;
    LegacyRandom::new(seeded).next_int_bounded(10) == 0
}

impl Game {
    /// What a slime wants of a place, whatever is under it.
    pub(super) fn slime_rule(&mut self, pos: [i32; 3]) -> bool {
        let [x, y, z] = pos;
        let swamp = self
            .biome_at(pos)
            .is_some_and(|biome| biome_tagged(biome, "minecraft:allows_surface_slime_spawns"));
        if swamp && y > 50 && y < 70 {
            let phase = self.day_time().div_euclid(24_000).rem_euclid(8);
            // Half of the brightness of the moon (`surface_slime_spawn_chance`).
            let chance = usize::try_from(phase).map_or(0.0, |phase| MOON[phase] * 0.5);
            if self.entities.random.next_float() < chance
                && i32::from(self.brightness_now(pos)) <= self.entities.random.next_int_bounded(8)
            {
                return true;
            }
        }
        let chosen = slime_chunk(self.world_seed(), x >> 4, z >> 4);
        self.entities.random.next_int_bounded(10) == 0 && chosen && y < 40
    }
}

#[cfg(test)]
pub(in crate::game) mod tests;
