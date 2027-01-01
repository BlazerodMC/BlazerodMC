//! Lighting with flint and steel and with a fire charge (`FlintAndSteelItem.useOn`,
//! `FireChargeItem.useOn`): a campfire or a candle, else a fire against the clicked face.

use std::ops::RangeInclusive;

use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_worldgen::random::RandomSource;

use super::place::{BLOCKS_SOURCE, Click};
use super::{Game, SHIFT};
use crate::block::{self, Direction};
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::UPDATE_ALL;

/// `SoundSource.PLAYERS`.
const PLAYERS_SOURCE: i32 = 7;

pub(super) fn lights(item: Item) -> bool {
    matches!(item, Item::FLINT_AND_STEEL | Item::FIRE_CHARGE)
}

/// The blocks which answer a click but leave a lighter to its item.
pub(super) fn passes(clicked: BlockState) -> bool {
    matches!(
        clicked.block().interaction(),
        "CampfireBlock" | "CandleBlock" | "CandleCakeBlock"
    )
}

/// `canLight`: an unlit campfire, candle or candle cake out of water.
fn can_light(state: BlockState) -> bool {
    passes(state)
        && state.get(properties::LIT) == Some(false)
        && state.get(properties::WATERLOGGED) != Some(true)
}

/// The fire which may be lit at a position, if any.
type FireFor = fn(&LoadedChunks, RangeInclusive<i32>, [i32; 3]) -> Option<BlockState>;

impl Game {
    /// `Projectile.mayInteract`, for the projectile of `owner` at `pos`: a player where they
    /// may, a creature where creatures may change blocks, nobody anywhere.
    fn projectile_may_interact(&self, owner: Option<u128>, pos @ [x, _, z]: [i32; 3]) -> bool {
        let Some(owner) = owner else {
            return true;
        };
        let mut players = self.players.values();
        if let Some(playing) = players.find(|playing| playing.uuid == owner) {
            let y = pos[1];
            return !self.protected(playing, BlockPos { x, y, z }) && self.border.holds_block(x, z);
        }
        // The creatures are only looked through where the rule makes a difference.
        self.game_rules.values.mob_griefing || !self.mobs().iter().any(|mob| mob.uuid == owner)
    }

    /// What the burning projectile of `owner` lights where it strikes (`onProjectileHit` of
    /// TNT, campfires and candles): candles ask no leave.
    pub(super) fn light_by_projectile(&mut self, cell @ [x, y, z]: [i32; 3], owner: Option<u128>) {
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return;
        };
        let asks = matches!(
            state.block(),
            Block::TNT | Block::CAMPFIRE | Block::SOUL_CAMPFIRE
        );
        if asks && !self.projectile_may_interact(owner, cell) {
            return;
        }
        self.light_tnt_at(cell, owner);
        self.light_up(cell, state);
    }

    /// Lights the campfire or candle `state` at `pos`, if it is one which is out.
    pub(super) fn light_up(&mut self, pos: [i32; 3], state: BlockState) -> bool {
        let lit = can_light(state).then(|| state.set(properties::LIT, true));
        let Some(lit) = lit.flatten() else {
            return false;
        };
        self.chunks.change_block(pos, lit, UPDATE_ALL);
        true
    }

    /// Puts a fire at `at`, if one may be lit there (`canBePlacedAt`): also one which holds on
    /// nothing and makes a portal.
    pub(super) fn set_fire(&mut self, at: [i32; 3]) -> bool {
        let portals = !self.chunks.no_portals;
        self.lay_fire(at) || portals && self.light_by(at, block::portal_fire_at)
    }

    /// Puts a fire at `at`, if one holds there (`canSurvive`): that of lightning.
    pub(super) fn lay_fire(&mut self, at: [i32; 3]) -> bool {
        self.light_by(at, block::fire_at)
    }

    fn light_by(&mut self, at: [i32; 3], fire: FireFor) -> bool {
        let Some(heights) = self.chunks.heights(at) else {
            return false;
        };
        let Some(fire) = fire(&self.chunks, heights.clone(), at) else {
            return false;
        };
        let random = &mut self.loot.level;
        block::place_fire(&mut self.chunks, heights, at, fire, UPDATE_ALL, random);
        true
    }

    /// Lights at the click with the `item` in `slot`. False if there is nothing to light.
    pub(super) fn ignite(&mut self, id: i32, click: Click, slot: usize, item: Item) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let Some(clicked) = self.chunks.block_state(x, y, z) else {
            return false;
        };
        // Sneaking leaves out what the block does, and the lighting of TNT is the block's.
        let sneaking = self
            .players
            .get(&id)
            .is_some_and(|playing| playing.body.data.flag(SHIFT));
        let primes = clicked.block() == Block::TNT && !self.chunks.tnt_inert && !sneaking;
        // Before the sound of the fire charge: both draw.
        if primes {
            let owner = self.players.get(&id).map(|one| one.uuid);
            self.prime_tnt_by([x, y, z], owner);
        }
        // The fire charge sounds before it sets the block, the flint after: both draw.
        let charge = (item == Item::FIRE_CHARGE).then(|| {
            let random = &mut self.loot.level;
            (random.next_float() - random.next_float()) * 0.2 + 1.0
        });
        let at = if primes {
            let air = Block::AIR.default_state();
            self.chunks.change_block([x, y, z], air, UPDATE_ALL);
            [x, y, z]
        } else if self.light_up([x, y, z], clicked) {
            [x, y, z]
        } else {
            let face = match click.face {
                Face::Down => Direction::Down,
                Face::Up => Direction::Up,
                Face::North => Direction::North,
                Face::South => Direction::South,
                Face::West => Direction::West,
                Face::East => Direction::East,
            };
            let at = face.from([x, y, z]);
            if !self.set_fire(at) {
                return false;
            }
            at
        };
        let (sound, source, pitch) = match charge {
            Some(pitch) => ("minecraft:item.firecharge.use", BLOCKS_SOURCE, pitch),
            None => {
                let pitch = self.loot.level.next_float() * 0.4 + 0.8;
                ("minecraft:item.flintandsteel.use", PLAYERS_SOURCE, pitch)
            }
        };
        if let Some(sound) = super::eating::sound_id(sound) {
            let middle = at.map(|c| f64::from(c) + 0.5);
            self.play_sound(None, middle, sound, source, 1.0, pitch);
        }
        if charge.is_none() {
            self.damage_item(id, slot, 1);
        } else if let Some(playing) = self.players.get_mut(&id)
            && !playing.player.abilities.instabuild
        {
            playing.player.inventory_mut().take_one(slot);
        }
        true
    }
}

#[cfg(test)]
mod tests;
