//! `fluidTicks.tick` in `ServerLevel.tick`, and what fluids make heard.

use super::Game;
#[cfg(test)]
mod tests;

use super::place::BLOCKS_SOURCE;
use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::fluid::FluidEffect;
use blazerod_data::SoundEvent;
use blazerod_worldgen::random::RandomSource;

/// `LevelEvent.LAVA_FIZZ`.
const FIZZ: i32 = 1501;
/// `LevelEvent.PARTICLES_WATER_EVAPORATING`.
const DRIED: i32 = 2009;

impl Game {
    /// The due fluid ticks of the chunks which tick blocks, after the block ticks.
    pub(super) fn tick_fluids(&mut self) {
        let tickets = &self.tickets;
        let ticking = |at| tickets.levels(at).simulation <= BLOCK_TICKING_LEVEL;
        for (_, tick) in self.chunks.due_fluid_ticks(ticking) {
            self.chunks
                .tick_fluid(tick.pos, tick.kind, &mut self.loot.level);
        }
        self.tell_fluids();
    }

    pub(super) fn tell_fluids(&mut self) {
        for (pos, effect) in std::mem::take(&mut self.chunks.fluid_effects) {
            match effect {
                FluidEffect::Sound(sound) => {
                    let at = pos.map(|c| f64::from(c) + 0.5);
                    self.play_sound(None, at, sound.id().into(), BLOCKS_SOURCE, 1.0, 1.0);
                }
                FluidEffect::Fizz => self.level_event(FIZZ, pos, 0),
                FluidEffect::Dried => {
                    self.level_event(DRIED, pos, 0);
                    let at = pos.map(|c| f64::from(c) + 0.5);
                    let pitch = (1.0 + self.loot.level.next_float() * 0.2) * 0.7;
                    let sound = SoundEvent::BLOCK_WET_SPONGE_DRIES.id().into();
                    self.play_sound(None, at, sound, BLOCKS_SOURCE, 1.0, pitch);
                }
            }
        }
    }

    /// Whether water, then lava, makes new sources.
    #[must_use]
    pub fn source_conversion(&self) -> (bool, bool) {
        let rules = &self.chunks.fluid_rules;
        (rules.water_sources, rules.lava_sources)
    }

    /// The game rules `water_source_conversion` and `lava_source_conversion`.
    pub fn set_source_conversion(&mut self, water: bool, lava: bool) {
        self.chunks.fluid_rules.water_sources = water;
        self.chunks.fluid_rules.lava_sources = lava;
    }
}
