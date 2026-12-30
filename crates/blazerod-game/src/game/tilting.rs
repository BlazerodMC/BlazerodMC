//! Who stands on the big dripleaves (`BigDripleafBlock.entityInside`).

use blazerod_data::{Block, SoundEvent};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::entities::ticks;
use super::place::BLOCKS_SOURCE;
use super::plates::cells;
use crate::collision::{BlockView, Bounds};
use crate::entities::Entity;

/// `canEntityTilt`: how far above the foot of the leaf's cell the feet must be.
const ON_TOP: f32 = 0.6875;

impl Game {
    /// The leaves heard since the last call.
    pub(super) fn send_tilts(&mut self) {
        for (pos, down) in std::mem::take(&mut self.chunks.tilts) {
            let sound = if down {
                SoundEvent::BLOCK_BIG_DRIPLEAF_TILT_DOWN
            } else {
                SoundEvent::BLOCK_BIG_DRIPLEAF_TILT_UP
            };
            let at = pos.map(|c| f64::from(c) + 0.5);
            // `Mth.randomBetween(0.8F, 1.2F)`.
            let pitch = self.loot.level.next_float() * (1.2 - 0.8) + 0.8;
            self.play_sound(None, at, i32::from(sound.id()), BLOCKS_SOURCE, 1.0, pitch);
        }
    }

    /// Every player but the spectators, and every entity which ticks, which stands on the ground
    /// tilts the leaf under it.
    pub(super) fn tilt_leaves(&mut self) {
        let players = self.players.values().filter(|playing| {
            let player = &playing.player;
            player.game_mode != GameType::Spectator && !playing.death.buried && player.on_ground
        });
        let players = players.map(|playing| {
            let position = playing.player.position;
            (position[1], playing.size().bounds(position))
        });
        let entities = self.entities.store.live().filter_map(|entry| {
            // A cloud never applies the blocks it is in.
            if matches!(entry.entity, Entity::Cloud(_)) {
                return None;
            }
            let body = entry.entity.body();
            let chunk = [0, 2].map(|i| (body.position[i].floor() as i32) >> 4);
            let stands = body.on_ground && ticks(&self.chunks, &self.tickets, chunk);
            stands.then(|| (body.position[1], body.bounds()))
        });
        let mut stepped = Vec::new();
        for (feet, body) in players.chain(entities) {
            leaves(&self.chunks, feet, &body, &mut stepped);
        }
        for pos in stepped {
            self.chunks.step_on_leaf(pos);
        }
    }
}

/// The leaves in the cells of `body` whose top it is on.
fn leaves<V: BlockView>(view: &V, feet: f64, body: &Bounds, stepped: &mut Vec<[i32; 3]>) {
    for pos @ [x, y, z] in cells(body) {
        let leaf = view.block_state(x, y, z);
        if leaf.is_some_and(|state| state.block() == Block::BIG_DRIPLEAF)
            && feet > f64::from(y as f32 + ON_TOP)
        {
            stepped.push(pos);
        }
    }
}

#[cfg(test)]
mod tests;
