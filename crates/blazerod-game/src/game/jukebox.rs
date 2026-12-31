//! The jukebox: a disc put in and taken out, by hand, hopper or dropper (`JukeboxBlock`). Who
//! comes near a song already on hears nothing of it, as with vanilla.

use blazerod_data::{Block, ParticleType};
use blazerod_protocol::BlockPos;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::place::{Click, asks_the_block, clicks_the_block};
use crate::collision::BlockView;
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::loaded_chunks::song_of;

/// Where a note rises, above the middle of the block's floor.
const NOTE_HEIGHT: f64 = 1.2;

impl Game {
    /// Whether the jukebox at `pos` has a disc; none if there is no jukebox.
    pub(super) fn holds_disc(&self, [x, y, z]: [i32; 3]) -> Option<bool> {
        let state = self.chunks.block_state(x, y, z);
        state.filter(|state| state.block() == Block::JUKEBOX)?;
        Some(self.chunks.record([x, y, z]).is_some())
    }

    /// Puts one of `stack` in the empty jukebox at `pos`, if it is a disc.
    pub(super) fn disc_in(&mut self, pos: [i32; 3], stack: &Stack) -> bool {
        let takes = self.holds_disc(pos) == Some(false) && song_of(stack).is_some();
        if takes {
            self.chunks.set_record(pos, Some(&stack.with_count(1)));
        }
        takes
    }

    /// A right click with a disc on an empty jukebox, or any on a full one.
    pub(super) fn use_jukebox(&mut self, id: i32, click: Click) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let pos = [x, y, z];
        let Some(full) = self.holds_disc(pos) else {
            return false;
        };
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        if playing.player.game_mode == GameType::Spectator || !asks_the_block(playing, click) {
            return false;
        }
        if full {
            if !clicks_the_block(playing, click) {
                return false;
            }
            self.pop_record(pos);
        } else {
            let selected = usize::from(playing.player.selected_slot);
            let slot = if click.offhand { OFFHAND } else { selected };
            let kept = playing.player.abilities.instabuild;
            let Slot::Stack(held) = &playing.player.inventory().slots[slot] else {
                return false;
            };
            let held = held.clone();
            if !self.disc_in(pos, &held) {
                return false;
            }
            if !kept && let Some(playing) = self.players.get_mut(&id) {
                playing.player.inventory_mut().take_one(slot);
                playing.send_slots(&[slot]);
            }
        }
        self.swing_arm(id, click.offhand);
        true
    }

    /// `popOutTheItem`: the disc jumps out on top.
    fn pop_record(&mut self, pos: [i32; 3]) {
        if let Some(disc) = self.chunks.take_record(pos) {
            self.pop_disc(pos.map(f64::from), disc);
        }
    }

    pub(super) fn push_into_jukebox(&mut self, pos: [i32; 3], into: [i32; 3]) -> bool {
        for slot in 0..5 {
            let held = self.chunks.container(pos).map(|held| held[slot].clone());
            let Some(Slot::Stack(stack)) = held else {
                continue;
            };
            if self.disc_in(into, &stack) {
                let left = match stack.count {
                    1 => Slot::Empty,
                    count => Slot::Stack(stack.with_count(count - 1)),
                };
                self.set_slot((pos, slot), left);
                return true;
            }
        }
        false
    }

    /// The disc of the jukebox above goes into the hopper at `pos`, if a slot of it is empty
    /// (`canTakeItem`).
    pub(super) fn pull_from_jukebox(&mut self, pos: [i32; 3], above: [i32; 3]) -> bool {
        let empty = self
            .chunks
            .container(pos)
            .and_then(|held| held.iter().position(|slot| *slot == Slot::Empty));
        let Some(slot) = empty else {
            return false;
        };
        let Some(disc) = self.chunks.take_record(above) else {
            return false;
        };
        self.set_slot((pos, slot), Slot::Stack(disc));
        true
    }

    pub(super) fn tick_jukebox(&mut self, pos: [i32; 3]) {
        if !self.chunks.jukebox_tick(pos) {
            return;
        }
        let color = self.entities.random.next_int_bounded(4) as f32 / 24.0;
        let [x, y, z] = pos.map(f64::from);
        let at = [x + 0.5, y + NOTE_HEIGHT, z + 0.5];
        self.send_particles(ParticleType::NOTE, at, [color, 0.0, 0.0], 1.0, 0);
    }
}

#[cfg(test)]
mod tests;
