//! The events of blocks (`Level.blockEvent`, `ServerLevel.runBlockEvents`): queued, run after the
//! block changes of the tick, and told to the players around if the block takes them.

use std::collections::{HashSet, VecDeque};

use blazerod_data::{Block, SoundEvent};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::BlockEvent;
use blazerod_protocol::{BlockPos, VarInt};
use blazerod_world::ChunkPos;
use blazerod_worldgen::random::RandomSource;

use super::place::BLOCKS_SOURCE;
use super::{Game, Out, encoded};
use crate::block::piston;
use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::collision::BlockView;

const RANGE: f64 = 64.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Event {
    pos: [i32; 3],
    block: Block,
    action: u8,
    parameter: u8,
}

#[derive(Debug, Default)]
pub(super) struct BlockEvents {
    queue: VecDeque<Event>,
    /// Those in the queue: an equal event is not queued twice.
    queued: HashSet<Event>,
}

impl BlockEvents {
    /// Something for a test to find again.
    #[cfg(test)]
    pub(super) fn mark(&mut self) {
        self.push(Event {
            pos: [1, 2, 3],
            block: Block::STONE,
            action: 0,
            parameter: 0,
        });
    }

    #[cfg(test)]
    pub(super) fn marked(&self) -> bool {
        !self.queue.is_empty()
    }

    fn push(&mut self, event: Event) {
        if self.queued.insert(event) {
            self.queue.push_back(event);
        }
    }
}

/// `BlockState.triggerEvent`: whether the block takes the event, which the clients are then told.
/// The lid of a chest or a shulker box (`triggerEvent` of their block entities) and the swing
/// of a bell (`BellBlockEntity.triggerEvent`). Pistons and note blocks are answered apart.
fn takes(block: Block, action: u8) -> bool {
    action == 1
        && matches!(
            block.class(),
            "SpawnerBlock"
                | "ChestBlock"
                | "TrappedChestBlock"
                | "CopperChestBlock"
                | "WeatheringCopperChestBlock"
                | "BellBlock"
                | "DecoratedPotBlock"
                | "EnderChestBlock"
                | "ShulkerBoxBlock"
        )
}

impl Game {
    #[cfg(test)]
    pub(super) fn waiting_block_events(&self) -> usize {
        self.block_events.queue.len()
    }

    pub(super) fn block_event(&mut self, pos: [i32; 3], block: Block, action: u8, parameter: u8) {
        self.block_events.push(Event {
            pos,
            block,
            action,
            parameter,
        });
    }

    fn queue_asked_events(&mut self) {
        for (pos, block, action, parameter) in std::mem::take(&mut self.chunks.asked_events) {
            self.block_event(pos, block, action, parameter);
        }
    }

    fn piston_sound(&mut self, pos: [i32; 3], action: u8) {
        let (sound, spread) = if action == piston::EXTEND {
            (SoundEvent::BLOCK_PISTON_EXTEND, 0.25)
        } else {
            (SoundEvent::BLOCK_PISTON_CONTRACT, 0.15)
        };
        let at = pos.map(|c| f64::from(c) + 0.5);
        let pitch = self.entities.random.next_float() * spread + 0.6;
        self.play_sound(None, at, i32::from(sound.id()), BLOCKS_SOURCE, 0.5, pitch);
    }

    /// Those of a chunk which does not tick blocks wait for it to.
    pub(super) fn run_block_events(&mut self) {
        let mut postponed = Vec::new();
        self.queue_asked_events();
        while let Some(event) = self.block_events.queue.pop_front() {
            self.block_events.queued.remove(&event);
            let [x, y, z] = event.pos;
            let chunk = ChunkPos {
                x: x >> 4,
                z: z >> 4,
            };
            if self.tickets.levels(chunk).simulation > BLOCK_TICKING_LEVEL {
                postponed.push(event);
                continue;
            }
            let there = self.chunks.block_state(x, y, z);
            if there.is_none_or(|state| state.block() != event.block) {
                continue;
            }
            let taken = if event.block.class() == "PistonBaseBlock" {
                let taken = self
                    .chunks
                    .piston_event(event.pos, event.action, event.parameter);
                // What it asked for runs after what already waits.
                self.queue_asked_events();
                if taken {
                    self.piston_sound(event.pos, event.action);
                }
                taken
            } else if event.block.class() == "NoteBlock" {
                there.is_some_and(|state| self.sound_note(event.pos, state))
            } else {
                takes(event.block, event.action)
            };
            if !taken {
                continue;
            }
            let packet = Clientbound::BlockEvent(BlockEvent {
                position: BlockPos { x, y, z },
                action: event.action,
                parameter: event.parameter,
                block: VarInt(event.block.id().into()),
            });
            let Ok(out): Result<Out, _> = encoded(&packet) else {
                continue;
            };
            let at = event.pos.map(f64::from);
            for playing in self.players.values_mut() {
                let away = playing.player.position.iter().zip(at);
                let squared: f64 = away.map(|(&from, to)| (to - from).powi(2)).sum();
                if squared < RANGE * RANGE {
                    playing.out.push(out.clone());
                }
            }
        }
        for event in postponed {
            self.block_events.push(event);
        }
    }
}
