//! The block entities of the containers: created with their block, their items held as stacks
//! beside the chunks once asked for, and written back before the chunk is written.

use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

use blazerod_data::{Block, BlockState, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;

use super::{LoadedChunk, LoadedChunks, touch};
use crate::block_entity;
use crate::brewing::{self, Brewing};
use crate::campfire::{self, Campfire};
use crate::collision::BlockView;
use crate::container;
use crate::furnace::{Furnace, FurnaceKind, INPUT, Ticked};
use crate::inventory::{Slot, Stack};
use crate::player::number;
use crate::sign;
use crate::world_change::UPDATE_ALL;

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
    /// The wait of a hopper.
    hopper: Option<Hopper>,
    /// The times of a campfire, whose four places are those of `slots`.
    campfire: Option<Box<Campfire>>,
    /// The state of a crafter, whose grid is `slots`.
    crafter: Option<Crafter>,
}

#[derive(Debug, Clone, Copy)]
struct Crafter {
    /// The slots which are turned off, one bit each. None of them holds anything.
    disabled: u16,
    /// The ticks left during which it shows that it has crafted.
    crafting: i32,
}

/// When a hopper may move items again.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Hopper {
    /// `TransferCooldown`: the ticks left to wait.
    pub(crate) cooldown: i32,
    /// The game time of its last tick.
    pub(crate) ticked: i64,
}

/// What a tick did to one of those which tick.
#[derive(Debug)]
pub(crate) enum News {
    Furnace(Ticked),
    Brewing(brewing::Ticked),
    /// What a campfire has cooked.
    Campfire(Vec<Stack>),
}

impl Container {
    /// A slot which is given something is turned on again (`CrafterBlockEntity.setItem`).
    fn enable_filled(&mut self) {
        if let Some(crafter) = &mut self.crafter {
            crafter.disabled &= container::empty_slots(&self.slots);
        }
    }

    /// Its entry no longer says what it holds: `index`, where it is, goes among the `changed`.
    fn mark(&mut self, index: usize, changed: &mut Vec<usize>) {
        if !self.dirty {
            self.dirty = true;
            changed.push(index);
        }
    }

    /// What the entry of the block `block` at `pos` says. `None` with a loot table.
    fn read(pos: [i32; 3], block: Block, entity: &Compound) -> Option<Self> {
        let furnace = FurnaceKind::of(block).map(|_| Box::new(Furnace::read(entity)));
        let slots = container::read(block, entity)?;
        let brewing =
            (block == Block::BREWING_STAND).then(|| Box::new(Brewing::read(entity, &slots)));
        let hopper = (block == Block::HOPPER).then(|| {
            let kept = entity.get("TransferCooldown").and_then(number);
            Hopper {
                cooldown: kept.map_or(-1, |ticks| ticks as i32),
                ticked: 0,
            }
        });
        let campfire = campfire::is_campfire(block).then(|| Box::new(Campfire::read(entity)));
        let crafter = (block == Block::CRAFTER).then(|| Crafter {
            disabled: container::disabled(entity, &slots),
            crafting: entity
                .get("crafting_ticks_remaining")
                .and_then(number)
                .map_or(0, |ticks| ticks as i32),
        });
        Some(Self {
            pos,
            slots,
            dirty: false,
            openers: 0,
            furnace,
            brewing,
            hopper,
            campfire,
            crafter,
        })
    }
}

/// The containers of one chunk whose items are held, found by their position.
#[derive(Debug, Default)]
pub(super) struct Held {
    /// In the order they were taken, which is the order they tick and are written in. One let go
    /// leaves a hole, so that the others keep their places.
    list: Vec<Option<Container>>,
    /// Where in `list` the one of a position is.
    at: HashMap<[i32; 3], usize>,
    /// The places of those marked as changed since they were last written.
    changed: Vec<usize>,
}

impl Held {
    fn get_mut(&mut self, pos: [i32; 3]) -> Option<&mut Container> {
        self.list[*self.at.get(&pos)?].as_mut()
    }

    fn mark(&mut self, pos: [i32; 3]) {
        if let Some(&index) = self.at.get(&pos)
            && let Some(container) = &mut self.list[index]
        {
            container.mark(index, &mut self.changed);
        }
    }

    fn push(&mut self, container: Container) {
        self.at.insert(container.pos, self.list.len());
        self.list.push(Some(container));
    }

    fn remove(&mut self, pos: [i32; 3]) {
        let Some(index) = self.at.remove(&pos) else {
            return;
        };
        self.list[index] = None;
        // The holes are closed once they are the most of it: a removal costs the same.
        if self.list.len() > 2 * self.at.len() {
            self.list.retain(Option::is_some);
            // Places move: a removal comes after a write, which leaves no place listed.
            debug_assert!(self.changed.is_empty());
            for (index, container) in self.list.iter().flatten().enumerate() {
                self.at.insert(container.pos, index);
            }
        }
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
pub(super) fn store(held: &mut Held, chunk: &mut Arc<LoadedChunk>) {
    let Held { list, changed, .. } = held;
    // Written in the order of the list, whichever changed first.
    changed.sort_unstable();
    for &index in changed.iter() {
        if let Some(held) = &mut list[index] {
            held.dirty = false;
        }
    }
    let mut dirty: Vec<([i32; 3], &Container)> = Vec::new();
    for held in changed.drain(..).filter_map(|index| list[index].as_ref()) {
        let [x, y, z] = held.pos;
        if container::held_kind(chunk.chunk.block(x, y, z).block()).is_some() {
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
            Some((
                pos,
                container::held_kind(loaded.chunk.block(x, y, z).block())?,
            ))
        })
        .collect();
    // The crafters with a signal.
    let triggered: Vec<[i32; 3]> = dirty
        .iter()
        .map(|&(pos, _)| pos)
        .filter(|&[x, y, z]| {
            let state = loaded.chunk.block(x, y, z);
            state.get(properties::TRIGGERED) == Some(true)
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
            if let Some(campfire) = &held.campfire {
                campfire.write(entity);
            }
            if let Some(crafter) = held.crafter {
                container::write_disabled(entity, crafter.disabled);
                let ticks = Tag::Int(crafter.crafting);
                entity.insert("crafting_ticks_remaining", ticks);
                let signal = i32::from(triggered.contains(&held.pos));
                entity.insert("triggered", Tag::Int(signal));
            }
            if let Some(hopper) = &held.hopper {
                entity.insert("TransferCooldown", Tag::Int(hopper.cooldown));
            }
        },
    );
}

impl LoadedChunks {
    #[cfg(test)]
    pub(crate) fn held_containers(&self) -> usize {
        self.containers.len()
    }

    /// The places of the list of those held of the chunk at `chunk`, holes and all, and how many
    /// are listed as changed.
    #[cfg(test)]
    pub(crate) fn container_places(&self, chunk: ChunkPos) -> (usize, usize) {
        let held = self.containers.get(&chunk);
        held.map_or((0, 0), |held| (held.list.len(), held.changed.len()))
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
        let held = self.hold(pos).filter(|held| held.campfire.is_none());
        held.map(|held| &*held.slots)
    }

    /// `placeFood`: puts one of `stack` on the campfire at `pos`. False if it takes none.
    pub(crate) fn place_food(&mut self, pos: [i32; 3], stack: &Stack) -> bool {
        if self.hold(pos).is_none() {
            return false;
        }
        let Some(all) = self.containers.get_mut(&chunk_of(pos)) else {
            return false;
        };
        let Some(held) = all.get_mut(pos) else {
            return false;
        };
        let Some(campfire) = &mut held.campfire else {
            return false;
        };
        if !campfire.place(&mut held.slots, stack) {
            return false;
        }
        all.mark(pos);
        self.show_items(pos);
        true
    }

    /// `sendBlockUpdated` of a campfire or a shelf: its entry says what lies on it, for those
    /// who see it now and those who get the chunk later.
    pub(crate) fn show_items(&mut self, pos: [i32; 3]) {
        let chunk = chunk_of(pos);
        self.changed_container(chunk);
        self.sync_containers(chunk);
        if let Some(Some((Ok(loaded), _))) = self.chunks.get_mut(&chunk) {
            Arc::make_mut(loaded).frame = OnceLock::new();
        }
        self.block_changes.push(pos);
    }

    /// Puts `stack`, which is not what is there, in the slot `slot` of the container at `pos`,
    /// the others left where they are: whether there is such a slot.
    pub(crate) fn set_slot(&mut self, pos: [i32; 3], slot: usize, stack: Slot) -> bool {
        if self.hold(pos).is_none() {
            return false;
        }
        let Some(all) = self.containers.get_mut(&chunk_of(pos)) else {
            return false;
        };
        let Some(held) = all.get_mut(pos) else {
            return false;
        };
        // A campfire is not a container.
        if held.campfire.is_some() || slot >= held.slots.len() {
            return false;
        }
        if let Some(furnace) = &mut held.furnace
            && slot == INPUT
            && let Some(Some((Ok(loaded), _))) = self.chunks.get(&chunk_of(pos))
            && let Some(kind) = FurnaceKind::of(loaded.chunk.block(pos[0], pos[1], pos[2]).block())
        {
            furnace.input_set(kind, &held.slots[INPUT], &stack);
        }
        held.slots[slot] = stack;
        held.enable_filled();
        if let Some(brewing) = &mut held.brewing {
            brewing.wake();
        }
        all.mark(pos);
        self.changed_container(chunk_of(pos));
        self.book_moved(pos, slot);
        self.contents_changed(pos);
        true
    }

    /// Puts `slots` in the container at `pos`. True if it holds something else than before: its
    /// chunk is then to be written again. Equal stacks are taken over all the same, for their
    /// components to be shared.
    pub fn set_container(&mut self, pos: [i32; 3], slots: &[Slot]) -> bool {
        if self.hold(pos).is_none() {
            return false;
        }
        let Some(all) = self.containers.get_mut(&chunk_of(pos)) else {
            return false;
        };
        let Some(held) = all.get_mut(pos) else {
            return false;
        };
        if held.campfire.is_some() || held.slots.len() != slots.len() {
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
        held.enable_filled();
        if let Some(brewing) = &mut held.brewing {
            brewing.wake();
        }
        if changed {
            all.mark(pos);
            self.changed_container(chunk_of(pos));
            self.contents_changed(pos);
        }
        changed
    }

    /// The slots of the crafter at `pos` which are turned off, one bit each.
    pub(crate) fn disabled_slots(&mut self, pos: [i32; 3]) -> u16 {
        let crafter = self.hold(pos).and_then(|held| held.crafter);
        crafter.map_or(0, |crafter| crafter.disabled)
    }

    /// The crafter at `pos` has crafted: it shows it for 6 ticks.
    pub(crate) fn start_crafting(&mut self, pos: [i32; 3]) {
        self.change_crafter(pos, |crafter| crafter.crafting = 6);
    }

    /// The signal of the crafter at `pos` has changed, which its entry says.
    pub(crate) fn crafter_signalled(&mut self, pos: [i32; 3]) {
        self.change_crafter(pos, |_| {});
    }

    /// Changes the crafter at `pos`, and has its entry written anew.
    fn change_crafter(&mut self, pos: [i32; 3], change: impl FnOnce(&mut Crafter)) {
        if self.hold(pos).is_none() {
            return;
        }
        if let Some(all) = self.containers.get_mut(&chunk_of(pos))
            && let Some(held) = all.get_mut(pos)
            && let Some(crafter) = &mut held.crafter
        {
            change(crafter);
            all.mark(pos);
            self.changed_container(chunk_of(pos));
        }
    }

    /// Turns a slot of the crafter at `pos` on or off, which only an empty one may be
    /// (`setSlotState`). True if it did.
    pub(crate) fn set_slot_state(&mut self, pos: [i32; 3], slot: usize, enabled: bool) -> bool {
        if self.hold(pos).is_none() {
            return false;
        }
        let Some(all) = self.containers.get_mut(&chunk_of(pos)) else {
            return false;
        };
        let Some(held) = all.get_mut(pos) else {
            return false;
        };
        if held.slots.get(slot) != Some(&Slot::Empty) {
            return false;
        }
        let Some(crafter) = &mut held.crafter else {
            return false;
        };
        let bit = 1 << slot;
        if (crafter.disabled & bit == 0) == enabled {
            return false;
        }
        crafter.disabled ^= bit;
        all.mark(pos);
        self.changed_container(chunk_of(pos));
        self.contents_changed(pos);
        true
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
        if let Some(all) = self.containers.get_mut(&chunk_of(pos)) {
            all.mark(pos);
        }
        self.changed_container(chunk_of(pos));
        points
    }

    /// An ender chest holds nothing: its count is kept beside.
    pub(crate) fn openers(&mut self, pos: [i32; 3]) -> Option<&mut i32> {
        let [x, y, z] = pos;
        let block = self.block_state(x, y, z).map(BlockState::block);
        if block == Some(Block::ENDER_CHEST) {
            return Some(self.ender_openers.entry(pos).or_default());
        }
        self.ender_openers.remove(&pos);
        // Droppers and dispensers count nobody: their scheduled tick is the one which acts.
        if matches!(block, Some(Block::DROPPER | Block::DISPENSER)) {
            return None;
        }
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
        if !held.is_some_and(|held| held.at.contains_key(&pos)) {
            let loaded = self.get(chunk)?;
            let height = loaded.chunk.sections().len() as i32 * 16;
            let min = loaded.chunk.min_y();
            let block = (min..min + height)
                .contains(&y)
                .then(|| loaded.chunk.block(x, y, z).block())?;
            let kind = container::held_kind(block)?;
            let entity = loaded.saved().and_then(|saved| saved.block_entity(x, y, z));
            let container = match entity {
                Some(entity) => Container::read(pos, block, entity)?,
                None => Container::read(pos, block, &container::entity(kind, pos))?,
            };
            if container::has_tick(block) && !self.tickers.contains(&chunk) {
                self.tickers.push(chunk);
            }
            self.containers.entry(chunk).or_default().push(container);
        }
        self.containers.get_mut(&chunk)?.get_mut(pos)
    }

    /// Holds what ticks of a chunk which arrives, in the order of its entries.
    pub(super) fn hold_tickers(&mut self, chunk: ChunkPos) {
        let Some(loaded) = self.get(chunk) else {
            return;
        };
        let Some(saved) = loaded.saved() else {
            return;
        };
        let height = loaded.chunk.sections().len() as i32 * 16;
        let min = loaded.chunk.min_y();
        let mut held = Vec::new();
        for entity in saved.block_entities() {
            let get = |key| number(entity.get(key)?).map(|c| c as i32);
            let (Some(x), Some(y), Some(z)) = (get("x"), get("y"), get("z")) else {
                continue;
            };
            if !(min..min + height).contains(&y) {
                continue;
            }
            let pos = [chunk.x * 16 + (x & 15), y, chunk.z * 16 + (z & 15)];
            let block = loaded.chunk.block(x, y, z).block();
            if container::has_tick(block) {
                held.extend(Container::read(pos, block, entity));
            }
        }
        if !held.is_empty() {
            let all = self.containers.entry(chunk).or_default();
            for container in held {
                all.push(container);
            }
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
        let mut served = Vec::new();
        let mut rested = Vec::new();
        for &chunk in self.tickers.iter().filter(|&&chunk| ticking(chunk)) {
            let (Some(held), Some(Some((Ok(loaded), _)))) =
                (self.containers.get_mut(&chunk), self.chunks.get(&chunk))
            else {
                continue;
            };
            let marked = &mut held.changed;
            for (index, held) in held.list.iter_mut().enumerate() {
                let Some(held) = held else {
                    continue;
                };
                let [x, y, z] = held.pos;
                if let Some(crafter) = &mut held.crafter {
                    if crafter.crafting > 0 {
                        crafter.crafting -= 1;
                        if crafter.crafting == 0 {
                            rested.push(held.pos);
                        }
                        held.mark(index, marked);
                    }
                } else if let Some(campfire) = &mut held.campfire {
                    let state = loaded.chunk.block(x, y, z);
                    if !campfire::is_campfire(state.block()) {
                        continue;
                    }
                    let (counted, done) = if state.get(properties::LIT) == Some(true) {
                        campfire.cook(&mut held.slots)
                    } else {
                        (campfire.cool(), Vec::new())
                    };
                    if counted {
                        held.mark(index, marked);
                    }
                    if !done.is_empty() {
                        served.push(held.pos);
                        news.push((held.pos, News::Campfire(done)));
                    }
                } else if let Some(furnace) = &mut held.furnace {
                    let kind = FurnaceKind::of(loaded.chunk.block(x, y, z).block());
                    let (Some(kind), Ok(slots)) = (kind, (&mut *held.slots).try_into()) else {
                        continue;
                    };
                    let before = counters(furnace);
                    let ticked = furnace.tick(kind, slots);
                    // What only counts is written with the chunk, and does not have it written.
                    if ticked.changed || before != counters(furnace) {
                        held.mark(index, marked);
                    }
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
                    if ticked.changed || before != brewing.brew_time {
                        held.mark(index, marked);
                    }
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
        for pos @ [x, y, z] in rested {
            let state = self.block_state(x, y, z);
            let crafter = state.filter(|state| state.block() == Block::CRAFTER);
            if let Some(new) = crafter.and_then(|state| state.set(properties::CRAFTING, false)) {
                self.change_block(pos, new, UPDATE_ALL);
            }
        }
        changed.dedup();
        for chunk in changed {
            self.changed_container(chunk);
        }
        for pos in filled {
            self.contents_changed(pos);
        }
        for pos in served {
            self.show_items(pos);
        }
        news
    }

    /// The hoppers of the chunks which `ticking`, in the order they tick.
    pub(crate) fn hoppers(&self, ticking: impl Fn(ChunkPos) -> bool) -> Vec<[i32; 3]> {
        let chunks = self.tickers.iter().filter(|&&chunk| ticking(chunk));
        let held = chunks.filter_map(|chunk| self.containers.get(chunk));
        held.flat_map(|held| held.list.iter().flatten())
            .filter(|held| held.hopper.is_some())
            .map(|held| held.pos)
            .collect()
    }

    /// The wait of the hopper at `pos`.
    pub(crate) fn hopper(&mut self, pos: [i32; 3]) -> Option<Hopper> {
        self.hold(pos)?.hopper
    }

    /// Has the hopper at `pos` keep `hopper`. It is written with its chunk, without having it
    /// written.
    pub(crate) fn set_hopper(&mut self, pos: [i32; 3], hopper: Hopper) {
        let Some(all) = self.containers.get_mut(&chunk_of(pos)) else {
            return;
        };
        let Some(held) = all.get_mut(pos) else {
            return;
        };
        let waited = held.hopper.map(|was| was.cooldown);
        held.hopper = Some(hopper);
        if waited != Some(hopper.cooldown) {
            all.mark(pos);
        }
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
            held.remove(pos);
        }
        if let Some(kept) = self.read_signals.get_mut(&chunk) {
            kept.remove(&pos);
        }
    }

    /// The entry of a block which has just taken the place of another, if it has a block
    /// entity.
    pub(super) fn create_block_entity(&mut self, pos: [i32; 3], block: Block) {
        let [x, y, z] = pos;
        let entity = if let Some(kind) = container::kind(block) {
            container::entity(kind, pos)
        } else if let Some(kind) = block_entity::kind(block) {
            block_entity::entity(kind, pos)
        } else if let Some(kind) = sign::kind(block) {
            sign::entity(kind, pos)
        } else {
            return;
        };
        let Some(Some((Ok(loaded), _))) = self.chunks.get_mut(&chunk_of(pos)) else {
            return;
        };
        let saved = Arc::make_mut(loaded).saved_mut();
        if saved.block_entity(x, y, z).is_none() {
            saved.set_block_entity(entity);
        }
        self.hold_spawner(pos);
        self.hold_worker(pos);
        self.hold_detector(pos);
        // A hopper works from the start, before anybody opens it.
        if block == Block::HOPPER {
            self.hold(pos);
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

    /// Puts back an entry read elsewhere at the block which has just been written at `pos`,
    /// ticked from now on if it is one which works by itself.
    pub(crate) fn restore_block_entity(&mut self, pos @ [x, y, z]: [i32; 3], entity: Compound) {
        let block = self
            .get(chunk_of(pos))
            .map(|loaded| loaded.chunk.block(x, y, z).block());
        if block == Some(Block::COMPARATOR) {
            self.restore_comparator(pos, &entity);
        }
        if block == Some(Block::MOVING_PISTON) {
            self.restore_mover(pos, &entity);
        }
        self.replace_container(pos, entity);
        self.hold_spawner(pos);
        self.hold_worker(pos);
        if block.is_some_and(container::has_tick) {
            self.hold(pos);
        }
    }

    /// Adds `fields` to the entry of the block entity at `pos`.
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
        if container::has_tick(block) {
            self.hold(pos);
        }
        self.contents_changed(pos);
    }
}
