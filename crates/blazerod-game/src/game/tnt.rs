//! TNT which is lit: from its block to the entity (`TntBlock.prime`).

use std::f32::consts::TAU;

use blazerod_data::{Block, BlockState};
use blazerod_protocol::play::entity::EntityValue;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::explosion::{Interaction, Source};
use super::place::BLOCKS_SOURCE;
use crate::collision::BlockView;
use crate::tnt::{FUSE, Tnt};
use crate::world_change::UPDATE_ALL;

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
    /// The entity of the TNT lit in the cell `pos`, with its sound.
    pub(super) fn prime_tnt(&mut self, pos: [i32; 3]) {
        self.prime_tnt_by(pos, None);
    }

    /// [`Self::prime_tnt`] by the player of the UUID `owner`.
    pub(super) fn prime_tnt_by(&mut self, pos: [i32; 3], owner: Option<u128>) {
        let mut tnt = self.new_tnt(pos);
        tnt.owner = owner;
        let at = tnt.position;
        self.add_entity(tnt);
        if let Some(sound) = super::eating::sound_id("minecraft:entity.tnt.primed") {
            self.play_sound(None, at, sound, BLOCKS_SOURCE, 1.0, 1.0);
        }
    }

    /// Lights the TNT which a burning projectile of `owner` has struck, unless `tnt_explodes`
    /// is off.
    pub(super) fn light_tnt_at(&mut self, pos @ [x, y, z]: [i32; 3], owner: Option<u128>) {
        let tnt = |state: BlockState| state.block() == Block::TNT;
        let there = self.chunks.block_state(x, y, z).is_some_and(tnt);
        if there && self.game_rules.values.tnt_explodes {
            let air = Block::AIR.default_state();
            self.chunks.change_block(pos, air, UPDATE_ALL);
            self.prime_tnt_by(pos, owner);
        }
    }

    /// `wasExploded`: the TNT which an explosion reaches goes off soon after, in silence.
    pub(super) fn set_off_tnt(&mut self, pos: [i32; 3], owner: Option<u128>) {
        let mut tnt = self.new_tnt(pos);
        tnt.owner = owner;
        // `getRandomShortFuse`, drawn after the side.
        tnt.fuse = self.loot.level.next_int_bounded(FUSE / 4) + FUSE / 8;
        self.add_entity(tnt);
    }

    /// Thrown up a little to a side drawn.
    fn new_tnt(&mut self, pos: [i32; 3]) -> Tnt {
        // A `float` in vanilla, as the height.
        let turn = self.loot.level.next_double() * f64::from(TAU);
        let [x, y, z] = pos.map(f64::from);
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut tnt = Tnt::new(self.last_entity_id, uuid, [x + 0.5, y, z + 0.5]);
        tnt.velocity = [-turn.sin() * 0.02, f64::from(0.2_f32), -turn.cos() * 0.02];
        tnt
    }

    /// Blows up the TNT at the place `at`, which has burnt down. False if it is not one.
    pub(super) fn explode_tnt(&mut self, at: usize) -> bool {
        let Some(tnt) = self.entities.store.at_mut::<Tnt>(at) else {
            return false;
        };
        let (mut center, power) = (tnt.position, tnt.power());
        let (id, owner) = (tnt.id, tnt.owner);
        // `getY(0.0625)`.
        center[1] += crate::tnt::SIZE * 0.0625;
        if self.game_rules.values.tnt_explodes {
            let mut players = self.players.iter();
            let source = Source {
                direct: self.entity_name(id).map(|name| (id, name)),
                owner: players
                    .find(|(_, one)| Some(one.uuid) == owner)
                    .map(|(&id, _)| id),
                creature: false,
                ..Source::default()
            };
            self.explode_from(center, power, Interaction::Tnt, &source);
        }
        true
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
