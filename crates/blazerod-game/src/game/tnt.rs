//! TNT which is lit: from its block to the entity (`TntBlock.prime`).

use std::f32::consts::TAU;

use blazerod_data::Block;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::place::BLOCKS_SOURCE;
use crate::tnt::{FUSE, Tnt};

/// `DATA_FUSE_ID` and `DATA_BLOCK_STATE_ID`, the first of the entity's own.
const DATA_FUSE: u8 = 8;
const DATA_BLOCK_STATE: u8 = 9;

/// What the clients are told of it: what is not as they suppose.
pub(super) fn data(tnt: &Tnt) -> Vec<(u8, EntityValue<'static>)> {
    let fuse = (tnt.fuse != FUSE).then_some((DATA_FUSE, EntityValue::Int(tnt.fuse)));
    let state = (tnt.state != Block::TNT.default_state()).then(|| {
        let state = EntityValue::BlockState(i32::from(tnt.state.id()));
        (DATA_BLOCK_STATE, state)
    });
    fuse.into_iter().chain(state).collect()
}

impl Game {
    /// The entity of the TNT lit in the cell `pos`, thrown up a little to a side drawn.
    pub(super) fn prime_tnt(&mut self, pos: [i32; 3]) {
        // A `float` in vanilla, as the height below.
        let turn = self.loot.level.next_double() * f64::from(TAU);
        let [x, y, z] = pos.map(f64::from);
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let at = [x + 0.5, y, z + 0.5];
        let mut tnt = Tnt::new(self.last_entity_id, uuid, at);
        tnt.velocity = [-turn.sin() * 0.02, f64::from(0.2_f32), -turn.cos() * 0.02];
        self.add_entity(tnt);
        if let Some(sound) = super::eating::sound_id("minecraft:entity.tnt.primed") {
            self.play_sound(None, at, sound, BLOCKS_SOURCE, 1.0, 1.0);
        }
    }

    /// The entities of the TNT which the world lit since the last time.
    pub(super) fn prime_lit_tnt(&mut self) {
        for pos in std::mem::take(&mut self.chunks.primed) {
            self.prime_tnt(pos);
        }
    }
}

#[cfg(test)]
mod tests;
