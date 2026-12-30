//! The blocks which are played: what a click does to a note block and a bell, and what is heard
//! of them.

use blazerod_data::{BlockState, SoundEvent, properties, properties::Instrument};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::clientbound::SoundHolder;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::eating::sound_id;
use super::place::{BLOCKS_SOURCE, Click};
use crate::block::{Direction, bell, note};
use crate::collision::BlockView;
use crate::inventory::{OFFHAND, Slot, item_tagged};
use crate::world_change::UPDATE_ALL;

/// `SoundSource.RECORDS`.
const RECORDS_SOURCE: i32 = 2;

/// The volume of a note, heard from 48 blocks.
const NOTE_VOLUME: f32 = 3.0;

/// The volume of a bell.
const BELL_VOLUME: f32 = 2.0;

/// The sound of an instrument, but the one of a custom head.
fn sound_of(instrument: Instrument) -> Option<i32> {
    let name = match instrument {
        Instrument::CustomHead => return None,
        Instrument::Zombie => "imitate.zombie",
        Instrument::Skeleton => "imitate.skeleton",
        Instrument::Creeper => "imitate.creeper",
        Instrument::Dragon => "imitate.ender_dragon",
        Instrument::WitherSkeleton => "imitate.wither_skeleton",
        Instrument::Piglin => "imitate.piglin",
        other => other.name(),
    };
    sound_id(&format!("minecraft:block.note_block.{name}"))
}

fn direction(face: Face) -> Direction {
    match face {
        Face::Down => Direction::Down,
        Face::Up => Direction::Up,
        Face::North => Direction::North,
        Face::South => Direction::South,
        Face::West => Direction::West,
        Face::East => Direction::East,
    }
}

/// `getPitchFromNote`: two octaves around the twelfth note.
fn pitch_of(note: u8) -> f32 {
    2f64.powf((f64::from(note) - 12.0) / 12.0) as f32
}

impl Game {
    /// Tunes a note block or rings a bell. False if the click does neither, and goes on.
    pub(super) fn use_sound_block(&mut self, id: i32, click: Click) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let pos = [x, y, z];
        let (Some(playing), Some(state)) =
            (self.players.get(&id), self.chunks.block_state(x, y, z))
        else {
            return false;
        };
        let inventory = playing.player.inventory();
        let selected = usize::from(playing.player.selected_slot);
        let holds = [selected, OFFHAND]
            .iter()
            .any(|&slot| inventory.slots[slot] != Slot::Empty);
        let sneaking = playing.body.data.flag(super::SHIFT) && holds;
        // What the block does without an item is only the main hand's.
        if playing.player.game_mode == GameType::Spectator || click.offhand || sneaking {
            return false;
        }
        match state.block().class() {
            "NoteBlock" => {
                // A head goes on top of it.
                let head = matches!(&inventory.slots[selected], Slot::Stack(stack)
                    if item_tagged(stack.kind.item, "minecraft:noteblock_top_instruments"));
                if head && click.face == Face::Up {
                    return false;
                }
                let Some(next) = note::tuned(state) else {
                    return false;
                };
                self.chunks.change_block(pos, next, UPDATE_ALL);
                self.chunks.play_note(pos);
            }
            "BellBlock" => {
                let face = direction(click.face);
                if !bell::proper_hit(state, face, f64::from(click.cursor[1])) {
                    return false;
                }
                self.chunks.ring_bell(pos, Some(face));
            }
            _ => return false,
        }
        self.swing_arm(id, false);
        true
    }

    /// The bells rung since the last call.
    pub(super) fn send_rings(&mut self) {
        let sound = i32::from(SoundEvent::BLOCK_BELL_USE.id());
        for pos in std::mem::take(&mut self.chunks.rings) {
            let at = pos.map(|c| f64::from(c) + 0.5);
            self.play_sound(None, at, sound, BLOCKS_SOURCE, BELL_VOLUME, 1.0);
        }
    }

    /// `NoteBlock.triggerEvent`: the note is heard. False for a custom head which names no
    /// sound, which the clients are not told of.
    pub(super) fn sound_note(&mut self, [x, y, z]: [i32; 3], state: BlockState) -> bool {
        let Some(instrument) = state.get(properties::INSTRUMENT) else {
            return false;
        };
        let pitch = match state.get(properties::NOTE) {
            Some(note) if !note::works_above(instrument) => pitch_of(note),
            _ => 1.0,
        };
        let sound = if instrument == Instrument::CustomHead {
            let head = self.chunks.block_entity([x, y + 1, z]);
            let named = head.and_then(|head| head.get("note_block_sound"));
            let name = named.and_then(crate::player::identifier);
            name.map(|name| SoundHolder::Named(name, None))
        } else {
            sound_of(instrument).map(SoundHolder::Registered)
        };
        let Some(sound) = sound else {
            return false;
        };
        let at = [x, y, z].map(|c| f64::from(c) + 0.5);
        let seed = self.loot.level.next_long();
        self.play_held_sound(None, at, sound, RECORDS_SOURCE, NOTE_VOLUME, pitch, seed);
        true
    }
}

#[cfg(test)]
mod tests;
