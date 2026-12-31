//! Decorated pots (`DecoratedPotBlock`): one kind of item in by hand, the wobble, and what a
//! projectile does to them. Their stack is the one of any container.

use blazerod_data::{Block, ParticleType, SoundEvent, properties};
use blazerod_protocol::BlockPos;
use blazerod_world::save::GameType;

use super::Game;
use super::place::{BLOCKS_SOURCE, Click, asks_the_block, clicks_the_block};
use crate::collision::BlockView;
use crate::inventory::{OFFHAND, Slot};
use crate::world_change::{UPDATE_CLIENTS, UPDATE_KNOWN_SHAPE};

const WOBBLE: u8 = 1;
/// `WobbleStyle`: a pot which took something, and one which did not.
const TOOK: u8 = 0;
const REFUSED: u8 = 1;

impl Game {
    pub(super) fn use_pot(&mut self, id: i32, click: Click) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let pos = [x, y, z];
        let state = self.chunks.block_state(x, y, z);
        if state.is_none_or(|state| state.block() != Block::DECORATED_POT) {
            return false;
        }
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        if playing.player.game_mode == GameType::Spectator || !asks_the_block(playing, click) {
            return false;
        }
        let selected = usize::from(playing.player.selected_slot);
        let slot = if click.offhand { OFFHAND } else { selected };
        let held = playing.player.inventory().slots[slot].clone();
        let kept = playing.player.abilities.instabuild;
        let main = clicks_the_block(playing, click);
        // `getTheItem`: its loot is drawn for nobody, whoever clicks.
        self.unpack_loot(click.pos, None);
        let there = self.chunks.container(pos).map(|held| held[0].clone());
        let filled = match (held, there) {
            (Slot::Stack(mut held), Some(Slot::Empty)) => {
                held.count = 1;
                Some(held)
            }
            (Slot::Stack(held), Some(Slot::Stack(mut there)))
                if held.kind == there.kind && there.count < there.kind.max =>
            {
                there.count += 1;
                Some(there)
            }
            _ => None,
        };
        let middle = pos.map(|c| f64::from(c) + 0.5);
        let Some(stack) = filled else {
            if !main {
                return false;
            }
            let sound = i32::from(SoundEvent::BLOCK_DECORATED_POT_INSERT_FAIL.id());
            self.play_sound(None, middle, sound, BLOCKS_SOURCE, 1.0, 1.0);
            self.block_event(pos, Block::DECORATED_POT, WOBBLE, REFUSED);
            self.swing_arm(id, click.offhand);
            return true;
        };
        let fill = stack.count as f32 / stack.kind.max as f32;
        self.chunks.set_slot(pos, 0, Slot::Stack(stack));
        if !kept && let Some(playing) = self.players.get_mut(&id) {
            playing.player.inventory_mut().take_one(slot);
            playing.send_slots(&[slot]);
        }
        let sound = i32::from(SoundEvent::BLOCK_DECORATED_POT_INSERT.id());
        let pitch = 0.7 + 0.5 * fill;
        self.play_sound(None, middle, sound, BLOCKS_SOURCE, 1.0, pitch);
        let above = [middle[0], f64::from(y) + 1.2, middle[2]];
        self.send_particles(ParticleType::DUST_PLUME, above, [0.0; 3], 0.0, 7);
        self.block_event(pos, Block::DECORATED_POT, WOBBLE, TOOK);
        self.swing_arm(id, click.offhand);
        true
    }

    /// `onProjectileHit`: the pot cracks, which lets its sherds go, and breaks. `owner` shot
    /// or threw what hit it.
    pub(super) fn shatter_pot(&mut self, pos @ [x, y, z]: [i32; 3], owner: Option<u128>) {
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return;
        };
        if state.block() != Block::DECORATED_POT
            || !self.game_rules.values.projectiles_can_break_blocks
        {
            return;
        }
        // `mayInteract` and `mayBreak`. Who is gone counts as nobody.
        let mut players = self.players.values();
        let player = players.find(|playing| Some(playing.uuid) == owner);
        let may = if let Some(playing) = player {
            playing.player.game_mode != GameType::Adventure
        } else {
            let mut there = self.entities.store.entities();
            let mob = there.any(|entity| Some(entity.uuid()) == owner);
            !mob || self.game_rules.values.mob_griefing
        };
        if !may {
            return;
        }
        if let Some(cracked) = state.set(properties::CRACKED, true) {
            let flags = UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE;
            self.chunks.change_block(pos, cracked, flags);
        }
        self.destroy_by_command(pos);
    }
}

#[cfg(test)]
mod tests;
