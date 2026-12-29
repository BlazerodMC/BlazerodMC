//! Changing a block of the world, as `Level.setBlock`: the one way for the game to do it.

use blazerod_data::{Block, BlockState};
use blazerod_world::ChunkPos;
use blazerod_world::ticks::{NORMAL_PRIORITY, Tick};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use crate::block::{
    Direction, Ticked, aged_head, asks_tick, is_stalactite, tick, tick_delay, update_shape,
};
use crate::collision::BlockView;
use crate::fluid::{asked_by_shape, left_by};
use crate::loaded_chunks::LoadedChunks;

/// `Block.UPDATE_*`. `NEIGHBORS` (`neighborChanged`) only has fluids listening, not redstone yet.
pub const UPDATE_NEIGHBORS: u16 = 1;
/// Those who watch the chunk are told.
pub const UPDATE_CLIENTS: u16 = 2;
/// The shapes around are already right: they are not updated.
pub const UPDATE_KNOWN_SHAPE: u16 = 16;
/// What the change destroys drops nothing (nothing drops yet).
pub const UPDATE_SUPPRESS_DROPS: u16 = 32;
pub const UPDATE_ALL: u16 = UPDATE_NEIGHBORS | UPDATE_CLIENTS;

/// `Block.UPDATE_LIMIT`: how far a change may propagate from neighbour to neighbour.
const UPDATE_LIMIT: u16 = 512;
/// The default of `max-chained-neighbor-updates`: the updates one of the first six may bring about.
const MAX_CHAINED: i32 = 1_000_000;
/// `ChunkPyramid.MAX_CHUNK_COORDINATE_VALUE`: beyond it, nothing is written.
pub(crate) const MAX_CHUNK: u32 = 2_097_061;

/// `BlockBehaviour.UPDATE_SHAPE_ORDER`.
const SHAPE_ORDER: [Direction; 6] = [
    Direction::West,
    Direction::East,
    Direction::North,
    Direction::South,
    Direction::Down,
    Direction::Up,
];

/// A neighbour to judge again (`CollectingNeighborUpdater.ShapeUpdate`).
#[derive(Debug)]
pub(crate) struct ShapeUpdate {
    pos: [i32; 3],
    /// Where the change is, seen from `pos`.
    towards: Direction,
    /// What the change wrote.
    next: BlockState,
    flags: u16,
    limit: u16,
}

/// What a change leaves to be done.
#[derive(Debug)]
pub(crate) enum Update {
    /// `neighborChanged` of the neighbours of `pos`, from the one at `next` of `NEIGHBOR_ORDER`.
    Neighbors {
        pos: [i32; 3],
        next: usize,
    },
    Shape(ShapeUpdate),
}

/// `NeighborUpdater.UPDATE_ORDER`.
const NEIGHBOR_ORDER: [Direction; 6] = [
    Direction::West,
    Direction::East,
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
];

/// The six updates a change of `pos` to `state` calls for, in order.
fn around(pos: [i32; 3], state: BlockState, flags: u16, limit: u16) -> [ShapeUpdate; 6] {
    let flags = flags & !(UPDATE_NEIGHBORS | UPDATE_SUPPRESS_DROPS);
    SHAPE_ORDER.map(|direction| ShapeUpdate {
        pos: direction.from(pos),
        towards: direction.opposite(),
        next: state,
        flags,
        limit,
    })
}

impl BlockView for LoadedChunks {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        let chunk = self.get(ChunkPos {
            x: x >> 4,
            z: z >> 4,
        })?;
        Some(chunk.chunk.block(x, y, z))
    }

    fn brightness(&self, x: i32, y: i32, z: i32) -> u8 {
        let pos = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        let Some(chunk) = self.get(pos) else {
            return 15;
        };
        let Ok(section) = usize::try_from(((y - chunk.chunk.min_y()) >> 4) + 1) else {
            return 15;
        };
        let cell = (y & 15) << 8 | (z & 15) << 4 | (x & 15);
        chunk.light.brightness(section, cell as usize)
    }

    fn water_evaporates(&self) -> bool {
        self.fluid_rules.water_evaporates
    }

    fn block_light(&self, x: i32, y: i32, z: i32) -> u8 {
        let pos = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        let Some(chunk) = self.get(pos) else {
            return 0;
        };
        let Ok(section) = usize::try_from(((y - chunk.chunk.min_y()) >> 4) + 1) else {
            return 0;
        };
        let cell = (y & 15) << 8 | (z & 15) << 4 | (x & 15);
        chunk.light.block_brightness(section, cell as usize)
    }
}

impl LoadedChunks {
    /// Writes `state` at `pos` in a loaded chunk, then updates what is around according to `flags`,
    /// as far as the changes go. Stores, keeps the heightmaps and marks the chunks to be saved;
    /// records what the watchers must be told. False if nothing was written.
    pub fn change_block(&mut self, pos: [i32; 3], state: BlockState, flags: u16) -> bool {
        let Some(standing) = self.write_block(pos, state, flags) else {
            return false;
        };
        // Turned into another block on arrival: the updates are those of that one.
        let flags = if standing == state { flags } else { UPDATE_ALL };
        // A sponge does all of it as it is placed.
        let sponge = matches!(state.block(), Block::SPONGE | Block::WET_SPONGE);
        if sponge && standing != state {
            return true;
        }
        if let Some(queued) = &mut self.deferred {
            if flags & UPDATE_NEIGHBORS != 0 {
                queued.push(Update::Neighbors { pos, next: 0 });
            }
            if flags & UPDATE_KNOWN_SHAPE == 0 {
                let shapes = around(pos, standing, flags, UPDATE_LIMIT - 1);
                queued.extend(shapes.map(Update::Shape));
            }
            return true;
        }
        // The neighbours, then each of the six shapes, runs to its end with its own count.
        let mut stack = Vec::new();
        if flags & UPDATE_NEIGHBORS != 0 {
            self.run_updates(&mut stack, Update::Neighbors { pos, next: 0 });
        }
        if flags & UPDATE_KNOWN_SHAPE == 0 {
            for first in around(pos, standing, flags, UPDATE_LIMIT - 1) {
                self.run_updates(&mut stack, Update::Shape(first));
            }
        }
        true
    }

    /// Depth first: what an update brings about runs before the updates that were waiting.
    /// `stack` is empty before and after: one allocation serves all the chains of a change.
    fn run_updates(&mut self, stack: &mut Vec<Update>, first: Update) {
        // A negative setting means no limit; at 0, not even the first one runs.
        let max = self.max_chained.unwrap_or(MAX_CHAINED);
        let max = u32::try_from(max).map_or(usize::MAX, |max| max as usize);
        stack.extend((max > 0).then_some(first));
        // Every update asked for counts, those skipped included.
        let mut chained = 1_usize;
        let mut full = false;
        // Said once, where the first update is left out.
        let mut cut = |chained: usize, pos: [i32; 3]| {
            if chained > max && !full {
                full = true;
                log::error!("too many chained neighbour updates, skipping the rest from {pos:?}");
            }
        };
        while let Some(update) = stack.pop() {
            let (pos, written, flags, limit) = match update {
                Update::Neighbors { pos, next } => {
                    let Some(&direction) = NEIGHBOR_ORDER.get(next) else {
                        continue;
                    };
                    stack.push(Update::Neighbors {
                        pos,
                        next: next + 1,
                    });
                    let beside = direction.from(pos);
                    let [x, y, z] = beside;
                    let Some(state) = self.block_state(x, y, z) else {
                        continue;
                    };
                    if state.block() == Block::SPONGE {
                        let mut queued = self.sponge_updated(beside);
                        // Each counts, and past the limit is left out.
                        queued.retain(|_| {
                            let kept = chained < max;
                            chained = chained.saturating_add(1);
                            kept
                        });
                        stack.extend(queued.into_iter().rev());
                        cut(chained, beside);
                        continue;
                    }
                    let Some(turned) = self.liquid_changed(beside, state) else {
                        continue;
                    };
                    let Some(written) = self.write_block(beside, turned, UPDATE_ALL) else {
                        continue;
                    };
                    (beside, written, UPDATE_ALL, UPDATE_LIMIT - 1)
                }
                Update::Shape(update) => {
                    let (pos, limit) = (update.pos, update.limit);
                    let Some((written, flags)) = self.update_one(update) else {
                        continue;
                    };
                    // A block turned into another is written anew, with all its updates.
                    (pos, written, flags, limit)
                }
            };
            // `updateNeighborsAt`, counted and run before the shapes, so pushed over them.
            let neighbors = flags & UPDATE_NEIGHBORS != 0;
            let room_for_neighbors = neighbors && chained < max;
            chained = chained.saturating_add(usize::from(neighbors));
            if flags & UPDATE_KNOWN_SHAPE == 0 && limit > 0 {
                let children = around(pos, written, flags, limit - 1);
                let kept = children.len().min(max.saturating_sub(chained));
                chained = chained.saturating_add(children.len());
                let shapes = children.into_iter().take(kept).rev();
                stack.extend(shapes.map(Update::Shape));
            }
            if room_for_neighbors {
                stack.push(Update::Neighbors { pos, next: 0 });
            }
            cut(chained, pos);
        }
    }

    /// One `neighborShapeChanged`: what it has written, with the flags to go on with.
    fn update_one(&mut self, update: ShapeUpdate) -> Option<(BlockState, u16)> {
        let [x, y, z] = update.pos;
        let heights = self.heights(update.pos)?;
        let current = self.block_state(x, y, z)?;
        let (towards, next) = (update.towards, update.next);
        if asks_tick(&*self, heights.clone(), update.pos, current, towards, next) {
            let delay = tick_delay(current);
            self.schedule_tick(update.pos, current.block(), delay, NORMAL_PRIORITY);
        }
        if let Some(fluid) = asked_by_shape(current, update.towards, update.next) {
            let delay = self.fluid_rules.tick_delay(fluid);
            self.schedule_fluid_tick(update.pos, fluid, delay);
        }
        // A stalactite about to fall stays as it is.
        if is_stalactite(current) && self.awaits_tick(update.pos, current.block()) {
            return None;
        }
        let new = update_shape(
            &*self,
            heights,
            update.pos,
            current,
            update.towards,
            update.next,
        );
        if new == current {
            return None;
        }
        let random = self
            .shape_random
            .get_or_insert_with(|| LegacyRandom::new(0));
        let new = aged_head(current, new, random);
        // `updateOrDestroy`.
        let (new, flags) = if new.air() {
            self.destroyed.push((update.pos, current));
            (left_by(current), UPDATE_ALL)
        } else {
            (new, update.flags & !UPDATE_SUPPRESS_DROPS)
        };
        // `FireBlock.onPlace`: any change of a fire asks for its tick.
        let delay = (new.block() == Block::FIRE).then(|| 30 + random.next_int_bounded(10));
        let written = self.write_block(update.pos, new, flags)?;
        if let Some(delay) = delay {
            self.schedule_tick(update.pos, Block::FIRE, delay, NORMAL_PRIORITY);
        }
        let flags = if written == new { flags } else { UPDATE_ALL };
        Some((written, flags))
    }

    /// `ServerLevel.tickBlock`, for a due tick of the chunk `at`: nothing for a block which has
    /// changed since. The sound the block then makes, for all to hear.
    pub(crate) fn tick_block(&mut self, at: ChunkPos, scheduled: Tick) -> Option<i32> {
        let [x, y, z] = scheduled.pos;
        let state = self.block_state(x, y, z);
        let state = state.filter(|state| state.block() == scheduled.kind)?;
        let heights = self.heights(scheduled.pos)?;
        match tick(&*self, heights, scheduled.pos, state) {
            // Kept for the file.
            Ticked::Unhandled => self.ticks.park(at, scheduled),
            Ticked::Nothing => {}
            Ticked::Destroyed => {
                self.destroyed.push((scheduled.pos, state));
                self.change_block(scheduled.pos, left_by(state), UPDATE_ALL);
            }
            Ticked::Becomes(new) => {
                self.change_block(scheduled.pos, new, UPDATE_ALL);
            }
            Ticked::Released(new, sound) => {
                self.change_block(scheduled.pos, new, UPDATE_ALL);
                return Some(sound);
            }
        }
        None
    }

    /// The build heights of the world at `pos`, if its chunk is there.
    pub(crate) fn heights(&self, [x, _, z]: [i32; 3]) -> Option<std::ops::RangeInclusive<i32>> {
        let chunk = &self
            .get(ChunkPos {
                x: x >> 4,
                z: z >> 4,
            })?
            .chunk;
        let height = chunk.sections().len() as i32 * 16;
        Some(chunk.min_y()..=chunk.min_y() + height - 1)
    }

    /// The storage part of a change. Where the light of the change will be computed (#22): it
    /// sees every write, with the state before and after.
    fn write_block(
        &mut self,
        [x, y, z]: [i32; 3],
        state: BlockState,
        flags: u16,
    ) -> Option<BlockState> {
        if [x, z].iter().any(|c| (c >> 4).unsigned_abs() > MAX_CHUNK) {
            return None;
        }
        let pos = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        // Nothing for a state which is there already: nothing was placed.
        self.set_block(pos, (x & 15, y, z & 15), state)?;
        if flags & UPDATE_CLIENTS != 0 {
            self.block_changes.push([x, y, z]);
        }
        if let Some((event, data)) = crate::block::placed_event(&*self, [x, y, z], state) {
            self.level_events.push(([x, y, z], event, data));
        }
        // `onPlace`, which may write another block in its place: what is returned stands.
        if matches!(state.block(), Block::SPONGE | Block::WET_SPONGE) {
            return Some(self.sponge_placed([x, y, z], state));
        }
        match self.liquid_changed([x, y, z], state) {
            Some(turned) => self.write_block([x, y, z], turned, UPDATE_ALL),
            None => Some(state),
        }
    }
}

#[cfg(test)]
mod tests;
