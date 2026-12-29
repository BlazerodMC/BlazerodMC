//! What a bucket does to the world: `BucketItem.emptyContents` and the `pickupBlock` of the blocks.

use blazerod_data::{Block, Fluid, SoundEvent, properties};

use super::{Liquid, air, at, container, holds, is_liquid_block, left_by};
use crate::block::can_survive;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS, UPDATE_NEIGHBORS};

/// `Block.UPDATE_ALL_IMMEDIATE`, as buckets write.
const BUCKET_FLAGS: u16 = UPDATE_NEIGHBORS | UPDATE_CLIENTS | 8;

/// The one who holds the bucket.
#[derive(Debug, Clone, Copy)]
pub(crate) struct User {
    pub sneaking: bool,
    pub creative: bool,
}

/// What a full bucket has done, and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Emptied {
    Poured([i32; 3]),
    /// Water, where `water_evaporates`.
    Evaporated([i32; 3]),
}

/// What an empty bucket has taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Taken {
    /// The item the bucket becomes.
    pub item: &'static str,
    pub sound: SoundEvent,
}

impl LoadedChunks {
    /// Whether the block at `pos` is a `LiquidBlockContainer`.
    pub(crate) fn holds_water_itself(&self, pos: [i32; 3]) -> bool {
        container(at(self, pos))
    }

    /// `emptyContents` of the `fluid` of a bucket at `pos`; `beside` is the cell against the
    /// clicked face, tried once if `pos` takes nothing.
    pub(crate) fn empty_bucket(
        &mut self,
        pos: [i32; 3],
        beside: Option<[i32; 3]>,
        fluid: Fluid,
        user: User,
    ) -> Option<Emptied> {
        let state = at(self, pos);
        let water = fluid == Fluid::WATER;
        let replaced = !matches!(state.block(), Block::END_PORTAL | Block::END_GATEWAY)
            && (state.replaceable() || !state.legacy_solid());
        let barred = state.block() == Block::BARRIER && !user.creative;
        let filled = water
            && !barred
            && if state.block() == Block::BARRIER {
                state.get(properties::WATERLOGGED) == Some(false)
            } else {
                container(state) && holds(state, Some(Liquid::source_of(fluid)))
            };
        let takes = state.air() || (replaced || filled) && (!user.sneaking || beside.is_none());
        if !takes {
            return self.empty_bucket(beside?, None, fluid, user);
        }
        if water && self.fluid_rules.water_evaporates {
            return Some(Emptied::Evaporated(pos));
        }
        if water && container(state) {
            if filled {
                self.place_liquid(pos, state, Liquid::source_of(fluid));
            }
            return Some(Emptied::Poured(pos));
        }
        // `BlockState.liquid`, which a bubble column is too: it is replaced, not broken.
        let liquid = is_liquid_block(state) || state.block() == Block::BUBBLE_COLUMN;
        if replaced && !state.air() && !liquid {
            self.destroy(pos, state);
            self.change_block(pos, left_by(state), UPDATE_ALL);
        }
        let new = Liquid::source_of(fluid).block();
        let written = self.change_block(pos, new, BUCKET_FLAGS);
        let there = Liquid::of(state).is_some_and(Liquid::source);
        (written || there).then_some(Emptied::Poured(pos))
    }

    /// `pickupBlock` of the block at `pos`, if it gives something to a bucket.
    pub(crate) fn pick_up(&mut self, pos: [i32; 3], user: User) -> Option<Taken> {
        let state = at(self, pos);
        let water = Taken {
            item: "minecraft:water_bucket",
            sound: SoundEvent::ITEM_BUCKET_FILL,
        };
        if is_liquid_block(state) {
            if state.get(properties::LEVEL) != Some(0) {
                return None;
            }
            self.change_block(pos, air(), BUCKET_FLAGS);
            return Some(match state.fluid() {
                Fluid::LAVA => Taken {
                    item: "minecraft:lava_bucket",
                    sound: SoundEvent::ITEM_BUCKET_FILL_LAVA,
                },
                _ => water,
            });
        }
        let block = state.block();
        if block == Block::BUBBLE_COLUMN {
            self.change_block(pos, air(), BUCKET_FLAGS);
            return Some(water);
        }
        if block == Block::POWDER_SNOW {
            self.change_block(pos, air(), BUCKET_FLAGS);
            return Some(Taken {
                item: "minecraft:powder_snow_bucket",
                sound: SoundEvent::ITEM_BUCKET_FILL_POWDER_SNOW,
            });
        }
        let barred = block == Block::BARRIER && !user.creative;
        if barred || state.get(properties::WATERLOGGED) != Some(true) {
            return None;
        }
        let dry = state.set(properties::WATERLOGGED, false).unwrap_or(state);
        self.change_block(pos, dry, UPDATE_ALL);
        // What needed the water goes with it.
        if let Some(heights) = self.heights(pos)
            && !can_survive(self, heights, pos, dry)
        {
            self.destroy(pos, dry);
            self.change_block(pos, air(), UPDATE_ALL);
        }
        Some(water)
    }
}
