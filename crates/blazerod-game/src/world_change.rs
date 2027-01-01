//! Changing a block of the world, as `Level.setBlock`: the one way for the game to do it.

use std::ops::RangeInclusive;

use blazerod_data::{Block, BlockState, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;
use blazerod_world::ticks::{NORMAL_PRIORITY, Tick};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use crate::block::portal;
use crate::block::redstone::has_analog;
use crate::block::{
    Direction, Ticked, aged_head, asks_tick, is_stalactite, tick, tick_delay, update_shape,
};
use crate::block_data;
use crate::collision::BlockView;
use crate::collision::Parts;
use crate::command::BlockInput;
use crate::fluid::{asked_by_shape, left_by};
use crate::loaded_chunks::{Fallen, LoadedChunks, chunk_of};

/// `Block.UPDATE_*`.
pub const UPDATE_NEIGHBORS: u16 = 1;
/// Those who watch the chunk are told.
pub const UPDATE_CLIENTS: u16 = 2;
/// The client does not draw it again.
pub const UPDATE_INVISIBLE: u16 = 4;
/// The shapes around are already right: they are not updated.
pub const UPDATE_KNOWN_SHAPE: u16 = 16;
/// What the change destroys drops nothing (nothing drops yet).
pub const UPDATE_SUPPRESS_DROPS: u16 = 32;
/// Written by a piston: what goes is told even without neighbour updates.
pub const UPDATE_MOVED_BY_PISTON: u16 = 64;
/// The block entity which goes takes what it holds with it, without letting it out.
pub const UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS: u16 = 256;
/// The block written does nothing about being there (`onPlace`).
pub const UPDATE_SKIP_ON_PLACE: u16 = 512;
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
        /// The block which tells them (`sourceBlock`).
        source: Block,
        /// The side left out (`updateNeighborsAtExceptFromFacing`).
        except: Option<Direction>,
    },
    Shape(ShapeUpdate),
    /// `neighborChanged` of the one block at `pos`.
    Changed {
        pos: [i32; 3],
        source: Block,
    },
}

/// `CollectingNeighborUpdater`: the updates which wait, depth first. One chain runs at a time:
/// what an update asks for while it runs goes before what was waiting, in the order asked.
#[derive(Debug, Default)]
pub(crate) struct Chain {
    /// The waiting updates, the next one last.
    stack: Vec<Update>,
    /// Those asked for by the update which runs.
    layer: Vec<Update>,
    /// The updates asked for since the chain began, those left out included: 0 between chains.
    count: usize,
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
    fn sturdy_faces(&self, pos: [i32; 3], state: BlockState) -> u32 {
        if state.block() == Block::MOVING_PISTON {
            self.moving(pos).map_or(0, |moving| moving.sturdy_faces())
        } else {
            state.sturdy_faces()
        }
    }

    fn moves_blocks(&self) -> bool {
        self.any_moving()
    }

    fn moving_shapes(&self, pos: [i32; 3]) -> Parts {
        let moving = self.moving(pos);
        moving.map_or([None; 2], |moving| moving.shapes(None))
    }

    fn comparator_output(&self, pos: [i32; 3]) -> u8 {
        self.output_of(pos).clamp(0, 15) as u8
    }

    fn song_playing(&self, pos: [i32; 3]) -> bool {
        self.song_playing(pos)
    }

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
        // Where nothing is loaded there is the light of the sky alone, if there is one.
        let unloaded = if self.no_sky { 0 } else { 15 };
        let Some(chunk) = self.get(pos) else {
            return unloaded;
        };
        let Ok(section) = usize::try_from(((y - chunk.chunk.min_y()) >> 4) + 1) else {
            return unloaded;
        };
        let cell = ((y & 15) << 8 | (z & 15) << 4 | (x & 15)) as usize;
        if self.no_sky {
            return chunk.light.block_brightness(section, cell);
        }
        chunk.light.brightness(section, cell)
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
    /// The light of the sky alone at a position, not darkened by the hour: 15 outside the
    /// loaded chunks, and nothing anywhere in a dimension without a sky.
    pub(crate) fn sky_light(&self, x: i32, y: i32, z: i32) -> u8 {
        if self.no_sky {
            return 0;
        }
        let pos = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        let found = self.get(pos).and_then(|chunk| {
            let section = usize::try_from(((y - chunk.chunk.min_y()) >> 4) + 1).ok()?;
            Some((chunk, section))
        });
        found.map_or(15, |(chunk, section)| {
            let cell = (y & 15) << 8 | (z & 15) << 4 | (x & 15);
            chunk.light.sky_brightness(section, cell as usize)
        })
    }

    /// Writes `state` at `pos` in a loaded chunk, then updates what is around according to `flags`,
    /// as far as the changes go. Stores, keeps the heightmaps and marks the chunks to be saved;
    /// records what the watchers must be told. False if nothing was written.
    pub fn change_block(&mut self, pos: [i32; 3], state: BlockState, flags: u16) -> bool {
        self.change_block_within(pos, state, flags, UPDATE_LIMIT)
    }

    /// [`Self::change_block`] with `limit` steps of shape updates left.
    fn change_block_within(
        &mut self,
        pos: [i32; 3],
        state: BlockState,
        flags: u16,
        limit: u16,
    ) -> bool {
        let [x, y, z] = pos;
        let old = self.block_state(x, y, z);
        let Some(standing) = self.write_block(pos, state, flags) else {
            return false;
        };
        if let Some(old) = old.filter(|_| flags & UPDATE_SKIP_ON_PLACE == 0) {
            // `onPlace`, which may have written another state: that change has had its updates.
            self.signal_placed(pos, standing, old);
            if self.block_state(x, y, z) != Some(standing) {
                return true;
            }
        }
        // Turned into another block on arrival: the updates are those of that one.
        let flags = if standing == state { flags } else { UPDATE_ALL };
        // A sponge does all of it as it is placed.
        let sponge = matches!(state.block(), Block::SPONGE | Block::WET_SPONGE);
        if sponge && standing != state {
            return true;
        }
        if flags & UPDATE_NEIGHBORS != 0 {
            self.update_neighbors(pos, old.map_or(Block::AIR, BlockState::block));
            if has_analog(standing) {
                self.output_changed(pos, standing.block());
            }
        }
        if flags & UPDATE_KNOWN_SHAPE == 0 && limit > 0 {
            let shapes = flags & !(UPDATE_NEIGHBORS | UPDATE_SUPPRESS_DROPS);
            if let Some(old) = old {
                self.update_diagonal_wires(pos, old, shapes, limit - 1);
            }
            for shape in around(pos, standing, flags, limit - 1) {
                self.add_update(Update::Shape(shape));
            }
            self.update_diagonal_wires(pos, standing, shapes, limit - 1);
        }
        true
    }

    /// `BlockInput.place`: `input` at `pos`, shaped by what is around unless the flags say the
    /// shape is known. False if nothing was written. `read` is shared by the blocks of one
    /// command.
    pub(crate) fn place_input(
        &mut self,
        pos: [i32; 3],
        input: &BlockInput,
        flags: u16,
        read: &mut block_data::Read,
    ) -> bool {
        let mut state = input.state;
        if flags & UPDATE_KNOWN_SHAPE == 0 {
            let shaped = self.shaped_by_neighbors(pos, state);
            if !shaped.air() && shaped != state {
                state = input.overwrite(shaped);
            }
        }
        let changed = self.change_block(pos, state, flags);
        let loaded = input.data.as_ref();
        let loaded = loaded.is_some_and(|data| self.load_block_data(pos, data, changed, read));
        changed || loaded
    }

    /// `BlockDataAccessor.setData`: `data` in place of what the block entity at `pos` holds.
    /// False, changing nothing, for one which this server cannot keep so.
    pub(crate) fn set_block_data(&mut self, pos @ [x, y, z]: [i32; 3], data: &Compound) -> bool {
        let Some(state) = self.block_state(x, y, z) else {
            return false;
        };
        let block = state.block();
        self.sync_spawners(chunk_of(pos));
        let previous = self.synced_block_entity(pos).cloned();
        if block_data::load(block, pos, previous.as_ref(), data).is_err() {
            return false;
        }
        // Nothing to do when it reads the same: the command still succeeds.
        self.load_block_data(pos, data, false, &mut None);
        true
    }

    /// Loads the `data` of an item in the block entity of the block just placed at `pos`,
    /// which then takes what its components say (`updateCustomBlockEntityTag`, then
    /// `applyComponentsFromItemStack`).
    pub(crate) fn load_item_data(&mut self, pos @ [x, y, z]: [i32; 3], data: &Compound) {
        let Some(state) = self.block_state(x, y, z) else {
            return;
        };
        let block = state.block();
        let Some(previous) = self.synced_block_entity(pos).cloned() else {
            return;
        };
        let Ok(mut entry) = block_data::merge(block, pos, &previous, data) else {
            return;
        };
        block_data::reset_implicit(block, &mut entry);
        self.restore_block_entity(pos, entry);
        self.block_changes.push(pos);
        // `JukeboxBlock.setPlacedBy`: the data alone says it holds a record.
        if block == Block::JUKEBOX
            && data.get("RecordItem").is_some()
            && let Some(state) = state.with_property("has_record", "true")
        {
            self.change_block(pos, state, UPDATE_CLIENTS);
        }
    }

    /// Loads `data` in the block entity of the block at `pos`: whether it then saves something
    /// else than before. Those who see the block are told at the end of the tick. When the
    /// block has just been `changed`, the answer does not matter and nothing is compared.
    fn load_block_data(
        &mut self,
        pos @ [x, y, z]: [i32; 3],
        data: &Compound,
        changed: bool,
        read: &mut block_data::Read,
    ) -> bool {
        let Some(state) = self.block_state(x, y, z) else {
            return false;
        };
        let block = state.block();
        if !block_data::taken(block) {
            return false;
        }
        let keeps_old = block_data::keeps_old(block, data);
        let previous = (keeps_old || !changed).then(|| {
            self.sync_spawners(chunk_of(pos));
            self.synced_block_entity(pos).cloned()
        });
        let previous = previous.flatten();
        let previous = previous.as_ref();
        let entry = match read {
            Some((of, entry)) if *of == block && !keeps_old => {
                let mut entry = entry.clone();
                for (key, value) in [("x", x), ("y", y), ("z", z)] {
                    entry.insert(key, Tag::Int(value));
                }
                entry
            }
            _ => {
                let Ok(entry) = block_data::load(block, pos, previous, data) else {
                    return false;
                };
                *read = Some((block, entry.clone()));
                entry
            }
        };
        if !changed {
            // The same as it is, or as this server saves what it has read.
            let same = previous == Some(&entry)
                || previous.is_some_and(|was| {
                    block_data::load(block, pos, Some(was), was).as_ref() == Ok(&entry)
                });
            if same {
                return false;
            }
        }
        // The players who look into it go on doing so.
        let openers = self.openers(pos).map(|count| *count);
        self.restore_block_entity(pos, entry);
        if let (Some(openers), Some(kept)) = (openers, self.openers(pos)) {
            *kept = openers;
        }
        if block == Block::JUKEBOX
            && let Some(was) = previous
        {
            self.disc_replaced(pos, was);
        }
        self.block_changes.push(pos);
        true
    }

    /// `updateFromNeighbourShapes`: `state` once each neighbour of `pos` has had its say, with
    /// the ticks it asks for on the way.
    pub(crate) fn shaped_by_neighbors(
        &mut self,
        pos: [i32; 3],
        mut state: BlockState,
    ) -> BlockState {
        let Some(heights) = self.heights(pos) else {
            return state;
        };
        for towards in SHAPE_ORDER {
            let [x, y, z] = towards.from(pos);
            // Outside the world, there is only air to see.
            let next = self.block_state(x, y, z);
            let next = next.unwrap_or(Block::AIR.default_state());
            self.ask_ticks(pos, heights.clone(), state, towards, next);
            state = update_shape(&*self, heights.clone(), pos, state, towards, next);
        }
        state
    }

    /// The ticks which `state` at `pos` asks for, its neighbour towards `towards` being `next`.
    fn ask_ticks(
        &mut self,
        pos: [i32; 3],
        heights: RangeInclusive<i32>,
        state: BlockState,
        towards: Direction,
        next: BlockState,
    ) {
        if asks_tick(&*self, heights, pos, state, towards, next) {
            let delay = tick_delay(state);
            self.schedule_tick(pos, state.block(), delay, NORMAL_PRIORITY);
        }
        self.coral_asks_tick(pos, state);
        if let Some(fluid) = asked_by_shape(state, towards, next) {
            let delay = self.fluid_rules.tick_delay(fluid);
            self.schedule_fluid_tick(pos, fluid, delay);
        }
    }

    /// `updateShapeAtEdge`, for a block just outside what has grown: the ticks it asks for,
    /// which the writes of the growth, made without shape updates, did not.
    pub(crate) fn ticks_at_edge(&mut self, pos: [i32; 3], towards: Direction) {
        let Some(heights) = self.heights(pos) else {
            return;
        };
        let at = |[x, y, z]: [i32; 3]| self.block_state(x, y, z);
        let (Some(state), Some(next)) = (at(pos), at(towards.from(pos))) else {
            return;
        };
        self.ask_ticks(pos, heights, state, towards, next);
    }

    /// `updateNeighboursOnBlockSet`: what a write without the flag of the neighbours left to do,
    /// `old` being what was at `pos`.
    pub(crate) fn update_neighbors_on_set(&mut self, pos: [i32; 3], old: BlockState) {
        let [x, y, z] = pos;
        let Some(now) = self.block_state(x, y, z) else {
            return;
        };
        if old.block() != now.block() {
            self.signal_removed(pos, old);
        }
        // The block which is there now, where `Level.setBlock` says the one which was.
        self.update_neighbors(pos, now.block());
        if has_analog(now) {
            self.output_changed(pos, now.block());
        }
    }

    /// `updateNeighborsAt`: `neighborChanged` of the six blocks around `pos`.
    pub(crate) fn update_neighbors(&mut self, pos: [i32; 3], source: Block) {
        self.add_update(Update::Neighbors {
            pos,
            next: 0,
            source,
            except: None,
        });
    }

    /// `updateNeighborsAtExceptFromFacing`.
    pub(crate) fn update_neighbors_except(
        &mut self,
        pos: [i32; 3],
        source: Block,
        except: Direction,
    ) {
        self.add_update(Update::Neighbors {
            pos,
            next: 0,
            source,
            except: Some(except),
        });
    }

    /// `updateNeighbourShapes`: the blocks around `pos` see `state` there.
    pub(crate) fn tell_shapes(&mut self, pos: [i32; 3], state: BlockState, flags: u16) {
        for shape in around(pos, state, flags, UPDATE_LIMIT) {
            self.add_update(Update::Shape(shape));
        }
    }

    /// `updateIndirectNeighbourShapes`: the wires up and down from `state`.
    pub(crate) fn tell_diagonals(&mut self, pos: [i32; 3], state: BlockState, flags: u16) {
        self.update_diagonal_wires(pos, state, flags, UPDATE_LIMIT);
    }

    /// `neighborChanged` of the block at `pos` alone.
    pub(crate) fn neighbor_changed_at(&mut self, pos: [i32; 3], source: Block) {
        self.add_update(Update::Changed { pos, source });
    }

    /// `neighborShapeChanged` of the block at `pos`, whose neighbour `towards` is `next`.
    pub(crate) fn update_shape_at(
        &mut self,
        pos: [i32; 3],
        towards: Direction,
        next: BlockState,
        flags: u16,
        limit: u16,
    ) {
        self.add_update(Update::Shape(ShapeUpdate {
            pos,
            towards,
            next,
            flags,
            limit,
        }));
    }

    /// `CollectingNeighborUpdater.addAndRun`: outside a chain, `update` is one by itself and has
    /// run to its end on return. Inside one, it waits.
    fn add_update(&mut self, update: Update) {
        // A negative setting means no limit; at 0, not even the first one runs.
        let max = self.max_chained.unwrap_or(MAX_CHAINED);
        let max = u32::try_from(max).map_or(usize::MAX, |max| max as usize);
        let count = self.chain.count;
        self.chain.count = count.saturating_add(1);
        if count < max {
            self.chain.layer.push(update);
        } else if count == max {
            let (Update::Neighbors { pos, .. }
            | Update::Changed { pos, .. }
            | Update::Shape(ShapeUpdate { pos, .. })) = update;
            log::error!("too many chained neighbour updates, skipping the rest from {pos:?}");
        }
        if count == 0 {
            self.run_updates();
        }
    }

    fn run_updates(&mut self) {
        // Kept from one chain to the next for its allocation.
        let mut stack = std::mem::take(&mut self.chain.stack);
        loop {
            stack.extend(self.chain.layer.drain(..).rev());
            match stack.pop() {
                None => break,
                Some(Update::Neighbors {
                    pos,
                    next,
                    source,
                    except,
                }) => {
                    let Some(&direction) = NEIGHBOR_ORDER.get(next) else {
                        continue;
                    };
                    if next + 1 < NEIGHBOR_ORDER.len() {
                        stack.push(Update::Neighbors {
                            pos,
                            next: next + 1,
                            source,
                            except,
                        });
                    }
                    if except != Some(direction) {
                        self.neighbor_changed(direction.from(pos), source);
                    }
                }
                Some(Update::Changed { pos, source }) => self.neighbor_changed(pos, source),
                Some(Update::Shape(update)) => self.update_one(update),
            }
        }
        self.chain.stack = stack;
        self.chain.count = 0;
    }

    /// `neighborChanged` of the block at `pos`.
    fn neighbor_changed(&mut self, pos: [i32; 3], source: Block) {
        let [x, y, z] = pos;
        let Some(state) = self.block_state(x, y, z) else {
            return;
        };
        if state.block() == Block::SPONGE {
            self.sponge_updated(pos);
        } else if let Some(turned) = self.liquid_changed(pos, state) {
            self.change_block(pos, turned, UPDATE_ALL);
        } else {
            self.signal_changed(pos, state, source);
        }
    }

    /// One `neighborShapeChanged`.
    fn update_one(&mut self, update: ShapeUpdate) {
        let [x, y, z] = update.pos;
        let Some(heights) = self.heights(update.pos) else {
            return;
        };
        let Some(current) = self.block_state(x, y, z) else {
            return;
        };
        let (towards, next) = (update.towards, update.next);
        if asks_tick(&*self, heights.clone(), update.pos, current, towards, next) {
            let delay = tick_delay(current);
            self.schedule_tick(update.pos, current.block(), delay, NORMAL_PRIORITY);
        }
        self.coral_asks_tick(update.pos, current);
        if let Some(fluid) = asked_by_shape(current, update.towards, update.next) {
            let delay = self.fluid_rules.tick_delay(fluid);
            self.schedule_fluid_tick(update.pos, fluid, delay);
        }
        // A stalactite about to fall stays as it is.
        if is_stalactite(current) && self.awaits_tick(update.pos, current.block()) {
            return;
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
            return;
        }
        if new.air() {
            self.destroy(update.pos, current);
        }
        let random = self
            .shape_random
            .get_or_insert_with(|| LegacyRandom::new(0));
        let new = aged_head(current, new, random);
        // `updateOrDestroy`.
        let (new, flags) = if new.air() {
            (left_by(current), UPDATE_ALL)
        } else {
            (new, update.flags & !UPDATE_SUPPRESS_DROPS)
        };
        // `FireBlock.onPlace`: any change of a fire asks for its tick.
        let delay = (new.block() == Block::FIRE).then(|| 30 + random.next_int_bounded(10));
        let written = self.change_block_within(update.pos, new, flags, update.limit);
        if let Some(delay) = delay.filter(|_| written) {
            self.schedule_tick(update.pos, Block::FIRE, delay, NORMAL_PRIORITY);
        }
    }

    /// The due tick `scheduled` is no longer about to run.
    pub(crate) fn has_run(&mut self, scheduled: &Tick) {
        self.due_now.remove(&(scheduled.pos, scheduled.kind));
    }

    /// `ServerLevel.tickBlock`, for a due tick of the chunk `at`: nothing for a block which has
    /// changed since. The sound the block then makes, for all to hear.
    pub(crate) fn tick_block(&mut self, at: ChunkPos, scheduled: Tick) -> Option<i32> {
        self.has_run(&scheduled);
        let [x, y, z] = scheduled.pos;
        let state = self.block_state(x, y, z);
        let state = state.filter(|state| state.block() == scheduled.kind)?;
        let heights = self.heights(scheduled.pos)?;
        self.brush_fades(scheduled.pos);
        if crate::falling::falls(state.block()) {
            self.let_fall(scheduled.pos, state);
            return None;
        }
        if is_stalactite(state) {
            self.drop_stalactite(scheduled.pos);
            return None;
        }
        if matches!(
            state.block().class(),
            "RedstoneTorchBlock" | "RedstoneWallTorchBlock"
        ) {
            self.torch_tick(scheduled.pos, state);
            return None;
        }
        if matches!(state.block(), Block::WATER | Block::BUBBLE_COLUMN) {
            self.update_bubble_column(scheduled.pos);
            return None;
        }
        if crate::block::is_lightning_rod(state) {
            self.rod_tick(scheduled.pos, state);
            return None;
        }
        if state.block() == Block::LECTERN {
            self.lectern_tick(scheduled.pos, state);
            return None;
        }
        if state.block() == Block::BIG_DRIPLEAF {
            self.leaf_tick(scheduled.pos, state);
            return None;
        }
        if state.block().class() == "DetectorRailBlock" {
            self.release_detector(scheduled.pos);
            return None;
        }
        if state.block() == Block::TRIPWIRE_HOOK {
            self.hook_tick(scheduled.pos, state);
            return None;
        }
        if state.block().class() == "ObserverBlock" {
            self.observer_tick(scheduled.pos, state);
            return None;
        }
        if state.block().class() == "RepeaterBlock" {
            self.repeater_tick(scheduled.pos, state);
            return None;
        }
        if state.block().class() == "ComparatorBlock" {
            self.comparator_tick(scheduled.pos, state);
            return None;
        }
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
            Ticked::Heard(new, sound) => {
                self.change_block(scheduled.pos, new, UPDATE_ALL);
                return Some(sound);
            }
            Ticked::Released(new, sound) => {
                self.change_block(scheduled.pos, new, UPDATE_ALL);
                self.switch_changed(scheduled.pos, new);
                return Some(sound);
            }
            Ticked::Seen(new) => {
                self.change_block(scheduled.pos, new, UPDATE_CLIENTS);
            }
            Ticked::Fell(new) => {
                let (pos, hurts) = (scheduled.pos, None);
                self.fallen.push(Fallen {
                    pos,
                    state: new,
                    hurts,
                });
                self.change_block(scheduled.pos, left_by(state), UPDATE_ALL);
            }
        }
        None
    }

    /// `FallingBlock.tick`: what nothing holds leaves its cell.
    fn let_fall(&mut self, pos: [i32; 3], state: BlockState) {
        let [x, y, z] = pos;
        // Under the world there is nothing to stand on.
        let below = self.block_state(x, y - 1, z);
        if below.is_none_or(crate::falling::is_free) {
            let hurts = None;
            self.fallen.push(Fallen { pos, state, hurts });
            self.change_block(pos, left_by(state), UPDATE_ALL);
        }
    }

    /// `SpeleothemBlock.spawnFallingStalactite`: what hangs from `pos` down leaves its cells,
    /// whether or not something holds it again.
    pub(crate) fn drop_stalactite(&mut self, [x, top, z]: [i32; 3]) {
        let mut y = top;
        let hanging = |state: &BlockState| is_stalactite(*state);
        while let Some(state) = self.block_state(x, y, z).filter(hanging) {
            use properties::Thickness::{Tip, TipMerge};
            let tip = matches!(state.get(properties::THICKNESS), Some(Tip | TipMerge));
            // The longer the stalactite, the harder its tip hits.
            let hurts = tip.then(|| ((1 + top - y).max(6) as f32, 40));
            let pos = [x, y, z];
            self.fallen.push(Fallen { pos, state, hurts });
            self.change_block(pos, left_by(state), UPDATE_ALL);
            if tip {
                break;
            }
            y -= 1;
        }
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

    /// Fills the frame around `pos` with portal, if there is an empty one and the dimension
    /// has portals.
    fn light_portal(&mut self, pos: [i32; 3]) {
        if self.no_portals {
            return;
        }
        let Some(heights) = self.heights(pos) else {
            return;
        };
        let Some(shape) = portal::Shape::unlit(&*self, &heights, pos) else {
            return;
        };
        let state = portal::portal(shape.along_x);
        for cell in shape.cells() {
            self.change_block(cell, state, UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE);
        }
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
        let removed = self.removed_entities.len();
        let old = self.set_block(pos, (x & 15, y, z & 15), state)?;
        if flags & UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS != 0 {
            self.removed_entities.truncate(removed);
        }
        if flags & UPDATE_CLIENTS != 0 {
            self.block_changes.push([x, y, z]);
        }
        // `affectNeighborsAfterRemoval`.
        if old.block() != state.block() && flags & (UPDATE_NEIGHBORS | UPDATE_MOVED_BY_PISTON) != 0
        {
            self.signal_removed([x, y, z], old);
        }
        if flags & UPDATE_SKIP_ON_PLACE != 0 {
            return Some(state);
        }
        if let Some((event, data)) = crate::block::placed_event(&*self, [x, y, z], state) {
            self.level_events.push(([x, y, z], event, data));
        }
        // `onPlace`, which may write another block in its place: what is returned stands.
        if matches!(state.block(), Block::SPONGE | Block::WET_SPONGE) {
            return Some(self.sponge_placed([x, y, z], state));
        }
        // `FireBlock.onPlace`: a fire asks for its first tick, whoever writes it. The fire rules
        // ask with a delay of their own draw.
        if state.block() == Block::FIRE && old.block() != Block::FIRE && !self.fire_asks {
            let random = self
                .shape_random
                .get_or_insert_with(|| LegacyRandom::new(0));
            let delay = 30 + random.next_int_bounded(10);
            self.schedule_tick([x, y, z], Block::FIRE, delay, NORMAL_PRIORITY);
        }
        // `BaseFireBlock.onPlace`: a new fire in a frame turns into its portal.
        if matches!(state.block(), Block::FIRE | Block::SOUL_FIRE) && old.block() != state.block() {
            self.light_portal([x, y, z]);
        }
        match self.liquid_changed([x, y, z], state) {
            Some(turned) => self.write_block([x, y, z], turned, UPDATE_ALL),
            None => Some(state),
        }
    }
}

#[cfg(test)]
mod tests;
