//! The block entities of the moving pistons (`PistonMovingBlockEntity`): what each carries and
//! how far it has come. They tick in the order they started, and are saved with their chunk.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use blazerod_data::{Block, BlockState, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;

use super::{LoadedChunk, LoadedChunks, chunk_of};
use crate::arrow::nbt::{state_of, state_tag};
use crate::block::{Direction, covers, piston};
use crate::collision::BlockView;
use crate::collision::Parts;
use crate::player::number;
use crate::world_change::{
    UPDATE_ALL, UPDATE_CLIENTS, UPDATE_INVISIBLE, UPDATE_KNOWN_SHAPE, UPDATE_MOVED_BY_PISTON,
    UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS,
};

const ID: &str = "minecraft:piston";

#[derive(Debug, Clone, Copy)]
pub(crate) struct Moving {
    pub(crate) carried: BlockState,
    pub(crate) facing: Direction,
    pub(crate) extending: bool,
    /// The head, or the piston which draws itself in.
    pub(crate) source: bool,
    pub(crate) progress: f32,
    /// `progressO`: what its last tick found.
    pub(crate) last: f32,
    /// The game time of its last tick.
    pub(crate) ticked: i64,
    /// Its place in the order of the ticks.
    turn: u64,
}

impl Moving {
    /// The way the block goes.
    pub(crate) fn towards(&self) -> Direction {
        if self.extending {
            self.facing
        } else {
            self.facing.opposite()
        }
    }

    /// `getCollisionShape`: the states whose shapes it has, and how far each is from the cell:
    /// the piston which stays while it draws its head in, then what it carries where it has got
    /// to. That one is not there for what a piston moving `noclip` is putting out of the way.
    pub(crate) fn shapes(&self, noclip: Option<Direction>) -> Parts {
        let stays = (!self.extending && self.source)
            .then(|| self.carried.set(properties::EXTENDED, true))
            .flatten()
            .map(|state| (state, [0.0; 3]));
        if self.progress < 1.0 && noclip == Some(self.towards()) {
            return [stays, None];
        }
        let carried = if self.source {
            let short = self.extending != (1.0 - self.progress < 0.25);
            let head = piston::turned(Block::PISTON_HEAD, self.facing, false);
            head.set(properties::SHORT, short).unwrap_or(head)
        } else {
            self.carried
        };
        let way = if self.extending {
            self.progress - 1.0
        } else {
            1.0 - self.progress
        };
        let step = self.facing.from([0, 0, 0]);
        let by = step.map(|c| f64::from(c as f32 * way));
        [stays, Some((carried, by))]
    }

    /// `getBlockSupportShape`, which is that of its `getCollisionShape`.
    pub(crate) fn sturdy_faces(&self) -> u32 {
        let parts = self.shapes(None).into_iter().flatten();
        let boxes = parts.flat_map(|(state, by)| {
            let moved = move |b: &[f64; 6]| std::array::from_fn(|at| b[at] + by[at % 3]);
            state.collision_shape().iter().map(moved)
        });
        faces_held(&boxes.collect::<Vec<[f64; 6]>>())
    }
}

/// The faces of the block which `boxes` fill, for each support: the whole face, its middle
/// (`SupportType.CENTER`) or its rim (`SupportType.RIGID`), in the bits of `sturdy_faces`.
fn faces_held(boxes: &[[f64; 6]]) -> u32 {
    const EDGE: f64 = 1.0e-7;
    let (low, high) = (2.0 / 16.0, 14.0 / 16.0);
    let mut held = 0;
    for (index, &face) in Direction::ALL.iter().enumerate() {
        let step = face.from([0, 0, 0]);
        let axis = step.iter().position(|&c| c != 0).unwrap_or(0);
        // The two axes of the face, the height last on a side.
        let [u, v] = match axis {
            0 => [2, 1],
            1 => [0, 2],
            _ => [0, 1],
        };
        let reaches = |b: &&[f64; 6]| {
            let plane = if step[axis] > 0 { 1.0 } else { 0.0 };
            let (from, to) = (b[axis], b[axis + 3]);
            match step[axis] > 0 {
                true => from < plane - EDGE && to >= plane - EDGE,
                false => from <= plane + EDGE && to > plane + EDGE,
            }
        };
        let rects: Vec<[f64; 4]> = boxes
            .iter()
            .filter(reaches)
            .map(|b| [b[u], b[u + 3], b[v], b[v + 3]])
            .collect();
        let middle = (7.0 / 16.0, 9.0 / 16.0);
        let column = if axis == 1 {
            middle
        } else {
            (0.0, 10.0 / 16.0)
        };
        let rim = [
            ((0.0, 1.0), (0.0, low)),
            ((0.0, 1.0), (high, 1.0)),
            ((0.0, low), (low, high)),
            ((high, 1.0), (low, high)),
        ];
        let supports = [
            covers(&rects, (0.0, 1.0), (0.0, 1.0)),
            covers(&rects, middle, column),
            rim.iter().all(|&(x, z)| covers(&rects, x, z)),
        ];
        for (support, &holds) in supports.iter().enumerate() {
            held |= u32::from(holds) << (index * 3 + support);
        }
    }
    held
}

#[derive(Debug, Default)]
pub(crate) struct Movers {
    held: HashMap<ChunkPos, HashMap<[i32; 3], Moving>>,
    order: BTreeMap<u64, [i32; 3]>,
    started: u64,
}

impl Movers {
    fn put(&mut self, pos: [i32; 3], mut moving: Moving) {
        self.take(pos);
        moving.turn = self.started;
        self.started += 1;
        self.order.insert(moving.turn, pos);
        self.held
            .entry(chunk_of(pos))
            .or_default()
            .insert(pos, moving);
    }

    pub(super) fn take(&mut self, pos: [i32; 3]) -> Option<Moving> {
        let chunk = chunk_of(pos);
        let held = self.held.get_mut(&chunk)?;
        let moving = held.remove(&pos)?;
        if held.is_empty() {
            self.held.remove(&chunk);
        }
        self.order.remove(&moving.turn);
        Some(moving)
    }

    pub(super) fn forget(&mut self, chunk: ChunkPos) {
        if let Some(held) = self.held.remove(&chunk) {
            for moving in held.values() {
                self.order.remove(&moving.turn);
            }
        }
    }
}

fn entry([x, y, z]: [i32; 3]) -> Compound {
    let mut entity = Compound::new();
    entity.insert("id", Tag::String(ID.into()));
    for (key, value) in [("x", x), ("y", y), ("z", z)] {
        entity.insert(key, Tag::Int(value));
    }
    entity.insert("keepPacked", Tag::Byte(0));
    entity
}

fn write(entity: &mut Compound, moving: &Moving) {
    entity.insert("blockState", state_tag(moving.carried));
    entity.insert("facing", Tag::Byte(moving.facing as i8));
    entity.insert("progress", Tag::Float(moving.last));
    entity.insert("extending", Tag::Byte(moving.extending.into()));
    entity.insert("source", Tag::Byte(moving.source.into()));
}

fn read(entity: &Compound) -> Moving {
    let carried = entity.get("blockState").and_then(state_of);
    let facing = entity
        .get("facing")
        .and_then(number)
        .map_or(0, |f| f as usize);
    let flag = |key| entity.get(key).and_then(number).is_some_and(|v| v != 0.0);
    let progress = entity.get("progress").and_then(number);
    // Whatever the file says, it arrives in two ticks at most.
    let progress = progress.map_or(0.0, |p| (p as f32).clamp(0.0, 1.0));
    Moving {
        carried: carried.unwrap_or(Block::AIR.default_state()),
        facing: Direction::ALL[facing % 6],
        extending: flag("extending"),
        source: flag("source"),
        progress,
        last: progress,
        ticked: 0,
        turn: 0,
    }
}

/// Writes into the entries of `chunk` its moving pistons.
pub(super) fn store(movers: &Movers, at: ChunkPos, chunk: &mut Arc<LoadedChunk>) {
    let Some(held) = movers.held.get(&at) else {
        return;
    };
    let mut held: Vec<([i32; 3], Moving)> = held.iter().map(|(&pos, &m)| (pos, m)).collect();
    held.sort_unstable_by_key(|(_, moving)| moving.turn);
    Arc::make_mut(chunk)
        .saved_mut()
        .change_block_entities(&held, entry, write);
}

impl LoadedChunks {
    pub(crate) fn moving(&self, pos: [i32; 3]) -> Option<&Moving> {
        self.movers.held.get(&chunk_of(pos))?.get(&pos)
    }

    /// Puts in the entries of the chunk at `chunk` what its moving pistons carry.
    pub(crate) fn sync_movers(&mut self, chunk: ChunkPos) {
        if let Some(Some((Ok(loaded), _))) = self.chunks.get_mut(&chunk) {
            store(&self.movers, chunk, loaded);
        }
    }

    /// The block entity of the moving piston just written at `pos`.
    pub(crate) fn start_moving(
        &mut self,
        pos: [i32; 3],
        carried: BlockState,
        facing: Direction,
        extending: bool,
        source: bool,
    ) {
        let [x, y, z] = pos;
        // Nothing was written past the edge of the world.
        let there = self.block_state(x, y, z);
        if there.is_none_or(|state| state.block() != Block::MOVING_PISTON) {
            return;
        }
        let moving = Moving {
            carried,
            facing,
            extending,
            source,
            progress: 0.0,
            last: 0.0,
            ticked: 0,
            turn: 0,
        };
        self.movers.put(pos, moving);
    }

    /// An entry read elsewhere has been put at the moving piston at `pos`: it carries on from
    /// where that one was.
    pub(super) fn restore_mover(&mut self, pos: [i32; 3], entity: &Compound) {
        self.movers.put(pos, read(entity));
    }

    /// Reads those of a chunk which arrives, in the order of its entries.
    pub(super) fn hold_movers(&mut self, chunk: ChunkPos) {
        let Some(loaded) = self.get(chunk) else {
            return;
        };
        let Some(saved) = loaded.saved() else {
            return;
        };
        let height = loaded.chunk.sections().len() as i32 * 16;
        let min = loaded.chunk.min_y();
        let mut found = Vec::new();
        for entity in saved.block_entities() {
            let get = |key| number(entity.get(key)?).map(|c| c as i32);
            let (Some(x), Some(y), Some(z)) = (get("x"), get("y"), get("z")) else {
                continue;
            };
            if (min..min + height).contains(&y)
                && loaded.chunk.block(x, y, z).block() == Block::MOVING_PISTON
            {
                let pos = [chunk.x * 16 + (x & 15), y, chunk.z * 16 + (z & 15)];
                found.push((pos, read(entity)));
            }
        }
        for (pos, moving) in found {
            self.movers.put(pos, moving);
        }
    }

    /// The moving pistons, in the order they started: those which tick, and their turns.
    pub(crate) fn piston_order(&self) -> Vec<(u64, [i32; 3])> {
        self.movers.order.iter().map(|(&t, &p)| (t, p)).collect()
    }

    /// Whether any block is moving.
    pub(crate) fn any_moving(&self) -> bool {
        !self.movers.order.is_empty()
    }

    /// The tick of the moving piston at `pos`, if it is still the one of `turn`: it arrives, or
    /// goes on by half a block, and then this gives what it was, for what stands in its way.
    pub(crate) fn tick_piston(&mut self, turn: u64, pos: [i32; 3]) -> Option<Moving> {
        let time = self.time;
        let held = self.movers.held.get_mut(&chunk_of(pos))?;
        let moving = held.get_mut(&pos).filter(|moving| moving.turn == turn)?;
        moving.ticked = time;
        moving.last = moving.progress;
        if moving.last < 1.0 {
            return Some(*moving);
        }
        self.arrive(pos);
        None
    }

    /// The stroke of the moving piston at `pos` is done: only now is it further on, as what it
    /// met was put out of the way of where it was.
    pub(crate) fn step_piston(&mut self, pos: [i32; 3]) {
        let held = self.movers.held.get_mut(&chunk_of(pos));
        if let Some(moving) = held.and_then(|held| held.get_mut(&pos)) {
            moving.progress = (moving.progress + 0.5).min(1.0);
        }
    }

    /// The tick of all of them, without the entities a world in memory does not have. Those
    /// which start while it runs are left for the next one.
    #[cfg(test)]
    pub(crate) fn tick_pistons(&mut self, ticking: impl Fn(ChunkPos) -> bool) {
        for (turn, pos) in self.piston_order() {
            if ticking(chunk_of(pos)) && self.tick_piston(turn, pos).is_some() {
                self.step_piston(pos);
            }
        }
    }

    /// The block carried takes its place, at the end of its way.
    fn arrive(&mut self, pos: [i32; 3]) {
        let Some(moving) = self.movers.take(pos) else {
            return;
        };
        let [x, y, z] = pos;
        let there = self.block_state(x, y, z);
        if there.is_none_or(|state| state.block() != Block::MOVING_PISTON) {
            return;
        }
        let air = Block::AIR.default_state();
        let new = self.shaped_by_neighbors(pos, moving.carried);
        if new.air() {
            let flags = UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS
                | UPDATE_MOVED_BY_PISTON
                | UPDATE_KNOWN_SHAPE
                | UPDATE_INVISIBLE;
            self.change_block(pos, moving.carried, flags);
            // `updateOrDestroy`: what cannot stay there breaks.
            if moving.carried != air {
                self.destroyed.push((pos, moving.carried));
                self.change_block(pos, air, UPDATE_ALL);
            }
            return;
        }
        let new = new.with_property("waterlogged", "false").unwrap_or(new);
        self.change_block(pos, new, UPDATE_MOVED_BY_PISTON | UPDATE_ALL);
        self.neighbor_changed_at(pos, new.block());
    }

    /// `finalTick`: a moving piston put where it was going at once.
    pub(crate) fn finish_moving(&mut self, pos: [i32; 3]) {
        if self.moving(pos).is_none_or(|moving| moving.last >= 1.0) {
            return;
        }
        let Some(moving) = self.movers.take(pos) else {
            return;
        };
        let [x, y, z] = pos;
        let there = self.block_state(x, y, z);
        if there.is_none_or(|state| state.block() != Block::MOVING_PISTON) {
            return;
        }
        let new = if moving.source {
            Block::AIR.default_state()
        } else {
            self.shaped_by_neighbors(pos, moving.carried)
        };
        self.change_block(pos, new, UPDATE_CLIENTS | UPDATE_ALL);
        self.neighbor_changed_at(pos, new.block());
    }
}
