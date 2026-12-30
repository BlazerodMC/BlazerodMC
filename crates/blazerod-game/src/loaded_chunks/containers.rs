//! The block entities of the containers: created with their block, their items held as stacks
//! beside the chunks once asked for, and written back before the chunk is written.

use std::{
    collections::{HashMap, hash_map::Entry},
    sync::Arc,
};

use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;

use super::{LoadedChunk, LoadedChunks, touch};
use crate::brewing::{self, Brewing};
use crate::collision::BlockView;
use crate::container;
use crate::furnace::{Furnace, FurnaceKind, INPUT, Ticked};
use crate::inventory::Slot;
use crate::player::number;

#[derive(Debug)]
pub(super) struct Container {
    pos: [i32; 3],
    slots: Box<[Slot]>,
    /// The entry of the chunk does not say what `slots` holds.
    dirty: bool,
    /// The players who look into it (`ContainerOpenersCounter.openCount`), forgotten with the
    /// block or its chunk, as its block entity is.
    openers: i32,
    /// The counters of a furnace, whose slots are the three of `slots`.
    furnace: Option<Box<Furnace>>,
    /// The counters of a brewing stand, whose slots are the five of `slots`.
    brewing: Option<Box<Brewing>>,
}

/// What a tick did to one of those which tick.
#[derive(Debug)]
pub(crate) enum News {
    Furnace(Ticked),
    Brewing(brewing::Ticked),
}

impl Container {
    /// What the entry of the block `block` at `pos` says. `None` with a loot table.
    fn read(pos: [i32; 3], block: Block, entity: &Compound) -> Option<Self> {
        let furnace = FurnaceKind::of(block).map(|_| Box::new(Furnace::read(entity)));
        let slots = container::read(block, entity)?;
        let brewing =
            (block == Block::BREWING_STAND).then(|| Box::new(Brewing::read(entity, &slots)));
        Some(Self {
            pos,
            slots,
            dirty: false,
            openers: 0,
            furnace,
            brewing,
        })
    }
}

pub(crate) fn chunk_of([x, _, z]: [i32; 3]) -> ChunkPos {
    ChunkPos {
        x: x >> 4,
        z: z >> 4,
    }
}

fn counters(furnace: &Furnace) -> [i32; 4] {
    [
        furnace.lit_time_remaining,
        furnace.lit_total_time,
        furnace.cooking_time_spent,
        furnace.cooking_total_time,
    ]
}

/// Writes into the entries of `chunk` those of its containers `held` which changed, in one pass:
/// every lit furnace changes each tick.
pub(super) fn store(held: &mut [Container], chunk: &mut Arc<LoadedChunk>) {
    let mut dirty: Vec<([i32; 3], &Container)> = Vec::new();
    for held in held.iter_mut().filter(|held| held.dirty) {
        held.dirty = false;
        let [x, y, z] = held.pos;
        if container::kind(chunk.chunk.block(x, y, z).block()).is_some() {
            dirty.push((held.pos, held));
        }
    }
    if dirty.is_empty() {
        return;
    }
    let loaded = Arc::make_mut(chunk);
    // `saved_mut` takes the whole chunk: the blocks say what an entry which is missing is.
    let kinds: HashMap<[i32; 3], _> = dirty
        .iter()
        .filter_map(|&(pos @ [x, y, z], _)| {
            Some((pos, container::kind(loaded.chunk.block(x, y, z).block())?))
        })
        .collect();
    loaded.saved_mut().change_block_entities(
        &dirty,
        |pos| container::entity(kinds[&pos], pos),
        |entity, held| {
            container::write(entity, &held.slots);
            if let Some(furnace) = &held.furnace {
                furnace.write(entity);
            }
            if let Some(brewing) = &held.brewing {
                brewing.write(entity);
            }
        },
    );
}

impl LoadedChunks {
    #[cfg(test)]
    pub(crate) fn held_containers(&self) -> usize {
        self.containers.len()
    }

    /// The positions of the entries of the chunk at `chunk`, as it would be written.
    #[cfg(test)]
    pub(crate) fn entry_positions(&mut self, chunk: ChunkPos) -> Vec<[i32; 3]> {
        self.sync_containers(chunk);
        let saved = self.get(chunk).and_then(|loaded| loaded.saved());
        saved.map_or_else(Vec::new, |saved| saved.block_entity_positions().collect())
    }

    /// The slots of the container at `pos`: `None` for another block, an unloaded chunk, or a
    /// container whose loot table is not rolled.
    pub fn container(&mut self, pos: [i32; 3]) -> Option<&[Slot]> {
        self.hold(pos).map(|held| &*held.slots)
    }

    /// Puts `slots` in the container at `pos`. True if it holds something else than before: its
    /// chunk is then to be written again. Equal stacks are taken over all the same, for their
    /// components to be shared.
    pub fn set_container(&mut self, pos: [i32; 3], slots: &[Slot]) -> bool {
        if self.hold(pos).is_none() {
            return false;
        }
        let held = self.containers.get_mut(&chunk_of(pos));
        let Some(held) = held.and_then(|held| held.iter_mut().find(|held| held.pos == pos)) else {
            return false;
        };
        if held.slots.len() != slots.len() {
            return false;
        }
        // An entry which cannot be read may hold a NaN: it is the same if it is not another.
        let same = |(was, is): (&Slot, &Slot)| match (was, is) {
            (Slot::Unreadable(was), Slot::Unreadable(is)) => Arc::ptr_eq(was, is),
            _ => was == is,
        };
        let changed = !held.slots.iter().zip(slots).all(same);
        if let Some(furnace) = &mut held.furnace
            && held.slots[INPUT] != slots[INPUT]
            && let Some(Some((Ok(loaded), _))) = self.chunks.get(&chunk_of(pos))
            && let Some(kind) = FurnaceKind::of(loaded.chunk.block(pos[0], pos[1], pos[2]).block())
        {
            furnace.input_set(kind, &held.slots[INPUT], &slots[INPUT]);
        }
        held.slots.clone_from_slice(slots);
        if let Some(brewing) = &mut held.brewing {
            brewing.wake();
        }
        held.dirty |= changed;
        if changed {
            self.changed_container(chunk_of(pos));
            self.contents_changed(pos);
        }
        changed
    }

    /// `BlockEntity.setChanged`: the comparators which read the block are told.
    fn contents_changed(&mut self, [x, y, z]: [i32; 3]) {
        if let Some(state) = self.block_state(x, y, z) {
            self.output_changed([x, y, z], state.block());
        }
    }

    /// The four values of the furnace or brewing stand at `pos` which its menu shows
    /// (`dataAccess`).
    pub(crate) fn container_data(&mut self, pos: [i32; 3]) -> Option<[i32; 4]> {
        let held = self.hold(pos)?;
        if let Some(stand) = &held.brewing {
            let brew = [stand.brew_time, stand.fuel];
            let total = [stand.total_brew_time, stand.total_fuel];
            return Some([brew[0], brew[1], total[0], total[1]]);
        }
        held.furnace.as_deref().map(counters)
    }

    /// The experience the furnace at `pos` owes, which it forgets.
    pub(crate) fn furnace_experience(
        &mut self,
        pos: [i32; 3],
        next_float: impl FnMut() -> f32,
    ) -> i32 {
        let Some(held) = self.hold(pos) else {
            return 0;
        };
        let Some(furnace) = &mut held.furnace else {
            return 0;
        };
        if furnace.recipes_used.is_empty() {
            return 0;
        }
        let points = furnace.take_experience(next_float);
        held.dirty = true;
        self.changed_container(chunk_of(pos));
        points
    }

    pub(crate) fn openers(&mut self, pos: [i32; 3]) -> Option<&mut i32> {
        self.hold(pos).map(|held| &mut held.openers)
    }

    pub(super) fn changed_container(&mut self, chunk: ChunkPos) {
        if let Some(Some((Ok(loaded), _))) = self.chunks.get_mut(&chunk) {
            touch(loaded);
            self.mark_changed(chunk);
        }
    }

    fn hold(&mut self, pos: [i32; 3]) -> Option<&mut Container> {
        let [x, y, z] = pos;
        let chunk = chunk_of(pos);
        let held = self.containers.get(&chunk);
        let at = held.and_then(|held| held.iter().position(|held| held.pos == pos));
        let at = match at {
            Some(at) => at,
            None => {
                let loaded = self.get(chunk)?;
                let height = loaded.chunk.sections().len() as i32 * 16;
                let min = loaded.chunk.min_y();
                let block = (min..min + height)
                    .contains(&y)
                    .then(|| loaded.chunk.block(x, y, z).block())?;
                let kind = container::kind(block)?;
                let entity = loaded.saved().and_then(|saved| saved.block_entity(x, y, z));
                let container = match entity {
                    Some(entity) => Container::read(pos, block, entity)?,
                    None => Container::read(pos, block, &container::entity(kind, pos))?,
                };
                if container::ticks(block) && !self.tickers.contains(&chunk) {
                    self.tickers.push(chunk);
                }
                let held = self.containers.entry(chunk).or_default();
                held.push(container);
                held.len() - 1
            }
        };
        self.containers.get_mut(&chunk)?.get_mut(at)
    }

    /// Holds what ticks of a chunk which arrives, in the order of its entries.
    pub(super) fn hold_tickers(&mut self, chunk: ChunkPos) {
        let Some(loaded) = self.get(chunk) else {
            return;
        };
        let saved = loaded.saved();
        let Some(Tag::List(entities)) = saved.and_then(|saved| saved.kept.get("block_entities"))
        else {
            return;
        };
        let height = loaded.chunk.sections().len() as i32 * 16;
        let min = loaded.chunk.min_y();
        // One entry for each position, the last one, as everywhere.
        let mut at: HashMap<[i32; 3], usize> = HashMap::new();
        let mut found: Vec<([i32; 3], Block, &Compound)> = Vec::new();
        for entity in entities {
            let Tag::Compound(entity) = entity else {
                continue;
            };
            let get = |key| number(entity.get(key)?).map(|c| c as i32);
            let (Some(x), Some(y), Some(z)) = (get("x"), get("y"), get("z")) else {
                continue;
            };
            if !(min..min + height).contains(&y) {
                continue;
            }
            let pos = [chunk.x * 16 + (x & 15), y, chunk.z * 16 + (z & 15)];
            let block = loaded.chunk.block(x, y, z).block();
            if !container::ticks(block) {
                continue;
            }
            match at.entry(pos) {
                Entry::Occupied(index) => found[*index.get()].2 = entity,
                Entry::Vacant(index) => {
                    index.insert(found.len());
                    found.push((pos, block, entity));
                }
            }
        }
        let held: Vec<Container> = found
            .into_iter()
            .filter_map(|(pos, block, entity)| Container::read(pos, block, entity))
            .collect();
        if !held.is_empty() {
            self.containers.entry(chunk).or_default().extend(held);
            self.tickers.push(chunk);
        }
    }

    /// The tick of the furnaces and brewing stands in the chunks which `ticking`, in the order
    /// their chunks came to hold one. Returns those which did more than count, with where they
    /// are.
    pub(crate) fn tick_containers(
        &mut self,
        ticking: impl Fn(ChunkPos) -> bool,
    ) -> Vec<([i32; 3], News)> {
        let mut news = Vec::new();
        let mut changed = Vec::new();
        let mut filled = Vec::new();
        for &chunk in self.tickers.iter().filter(|&&chunk| ticking(chunk)) {
            let (Some(held), Some(Some((Ok(loaded), _)))) =
                (self.containers.get_mut(&chunk), self.chunks.get(&chunk))
            else {
                continue;
            };
            for held in held {
                let [x, y, z] = held.pos;
                if let Some(furnace) = &mut held.furnace {
                    let kind = FurnaceKind::of(loaded.chunk.block(x, y, z).block());
                    let (Some(kind), Ok(slots)) = (kind, (&mut *held.slots).try_into()) else {
                        continue;
                    };
                    let before = counters(furnace);
                    let ticked = furnace.tick(kind, slots);
                    // What only counts is written with the chunk, and does not have it written.
                    held.dirty |= ticked.changed || before != counters(furnace);
                    if ticked.changed {
                        changed.push(chunk);
                        filled.push(held.pos);
                        news.push((held.pos, News::Furnace(ticked)));
                    }
                } else if let Some(brewing) = &mut held.brewing
                    && !brewing.asleep()
                    && loaded.chunk.block(x, y, z).block() == Block::BREWING_STAND
                    && let Ok(slots) = (&mut *held.slots).try_into()
                {
                    let before = brewing.brew_time;
                    let ticked = brewing.tick(slots);
                    held.dirty |= ticked.changed || before != brewing.brew_time;
                    if ticked.changed {
                        changed.push(chunk);
                        filled.push(held.pos);
                    }
                    if !ticked.is_quiet() {
                        news.push((held.pos, News::Brewing(ticked)));
                    }
                }
            }
        }
        changed.dedup();
        for chunk in changed {
            self.changed_container(chunk);
        }
        for pos in filled {
            self.contents_changed(pos);
        }
        news
    }

    /// Puts in the entries of the chunk at `chunk` what its containers hold.
    pub(crate) fn sync_containers(&mut self, chunk: ChunkPos) {
        self.sync_comparators(chunk);
        if let Some(held) = self.containers.get_mut(&chunk)
            && let Some(Some((Ok(loaded), _))) = self.chunks.get_mut(&chunk)
        {
            store(held, loaded);
        }
    }

    /// Before the block at `pos` gives way to another: its items are written and let go.
    pub(super) fn forget_container(&mut self, pos: [i32; 3]) {
        let chunk = chunk_of(pos);
        self.sync_containers(chunk);
        if let Some(held) = self.containers.get_mut(&chunk) {
            held.retain(|held| held.pos != pos);
        }
        if let Some(kept) = self.read_signals.get_mut(&chunk) {
            kept.remove(&pos);
        }
    }

    /// The entry of a block which has just taken the place of another, if it is a container.
    pub(super) fn create_container(&mut self, pos: [i32; 3], block: Block) {
        let [x, y, z] = pos;
        let Some(kind) = container::kind(block) else {
            return;
        };
        let Some(Some((Ok(loaded), _))) = self.chunks.get_mut(&chunk_of(pos)) else {
            return;
        };
        let saved = Arc::make_mut(loaded).saved_mut();
        if saved.block_entity(x, y, z).is_none() {
            saved.set_block_entity(container::entity(kind, pos));
        }
    }

    /// Puts `entity` in place of the entry of the container at `pos`.
    pub(crate) fn replace_container(&mut self, pos: [i32; 3], entity: Compound) {
        let chunk = chunk_of(pos);
        self.forget_container(pos);
        if let Some(Some((Ok(loaded), _))) = self.chunks.get_mut(&chunk) {
            Arc::make_mut(loaded).saved_mut().set_block_entity(entity);
            self.changed_container(chunk);
            self.contents_changed(pos);
        }
    }

    /// Adds `fields` to the entry of the container at `pos`.
    pub(crate) fn fill_container(&mut self, pos: [i32; 3], fields: Compound) {
        let [x, y, z] = pos;
        let chunk = chunk_of(pos);
        self.forget_container(pos);
        let Some(Some((Ok(loaded), _))) = self.chunks.get_mut(&chunk) else {
            return;
        };
        let loaded = Arc::make_mut(loaded);
        let Some(entity) = loaded.saved().and_then(|saved| saved.block_entity(x, y, z)) else {
            return;
        };
        let mut entity = entity.clone();
        for (key, value) in fields.iter() {
            entity.insert(key.clone(), value.clone());
        }
        loaded.saved_mut().set_block_entity(entity);
        let block = loaded.chunk.block(x, y, z).block();
        self.changed_container(chunk);
        // Ticked from now on, whether anyone looks into it or not.
        if container::ticks(block) {
            self.hold(pos);
        }
        self.contents_changed(pos);
    }
}
