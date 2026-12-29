//! The events of blocks (`Level.blockEvent`, `ServerLevel.runBlockEvents`): queued, run after the
//! block changes of the tick, and told to the players around if the block takes them.

use std::collections::{HashSet, VecDeque};

use blazerod_data::Block;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::BlockEvent;
use blazerod_protocol::{BlockPos, VarInt};
use blazerod_world::ChunkPos;

use super::{Game, Out, encoded};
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
    fn push(&mut self, event: Event) {
        if self.queued.insert(event) {
            self.queue.push_back(event);
        }
    }
}

/// `BlockState.triggerEvent`: whether the block takes the event, which the clients are then told.
/// Only the lid of a chest so far (`ChestBlockEntity.triggerEvent`).
fn takes(block: Block, action: u8) -> bool {
    action == 1
        && block.class() != "BarrelBlock"
        && matches!(
            block.class(),
            "ChestBlock" | "TrappedChestBlock" | "CopperChestBlock" | "WeatheringCopperChestBlock"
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

    /// Those of a chunk which does not tick blocks wait for it to.
    pub(super) fn run_block_events(&mut self) {
        let mut postponed = Vec::new();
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
            if there.is_none_or(|state| state.block() != event.block)
                || !takes(event.block, event.action)
            {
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
