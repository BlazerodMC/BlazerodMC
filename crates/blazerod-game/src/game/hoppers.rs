//! Hoppers (`HopperBlockEntity`): every 8 ticks one item goes on into the container a hopper
//! points at, and one comes from the container above it, or the items lying on it.

use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_protocol::BlockPos;

use super::Game;
use crate::block::{Direction, connected, has_tag};
use crate::brewing;
use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::collision::{BlockView, Bounds};
use crate::container;
use crate::entities::{Entity, section};
use crate::furnace::{self, FurnaceKind};
use crate::inventory::{Slot, Stack, item_tagged};
use crate::item_entity::ItemEntity;
use crate::world_change::UPDATE_ALL;

/// `MOVE_ITEM_SPEED`.
const COOLDOWN: i32 = 8;
const SLOTS: usize = 5;

/// A slot of the container at a position.
type Place = ([i32; 3], usize);

/// What holds the items: a block entity, or the chest of the vehicle of an entity ID.
#[derive(Debug, Clone, Copy)]
enum Holder {
    Block([i32; 3]),
    Cargo(i32),
}

/// The numbers of the slots of the largest container, to take slices of.
const EVERY: [usize; 27] = {
    let mut every = [0; 27];
    let mut slot = 0;
    while slot < 27 {
        every[slot] = slot;
        slot += 1;
    }
    every
};

/// The slots which one face of a container shows, in their order: those of one block, or of the
/// two halves of a double chest, or the chest of a vehicle.
#[derive(Debug, Clone, Copy)]
pub(super) struct Reach {
    pub(super) block: Block,
    halves: [Option<Holder>; 2],
    slots: &'static [usize],
}

/// A container whose loot waits for the search of its map.
pub(super) struct Awaited;

/// Whether nothing more goes into the slot.
fn filled(slot: &Slot) -> bool {
    matches!(slot, Slot::Stack(stack) if stack.count >= stack.kind.max)
}

/// `canPlaceItemThroughFace`: whether the container `block` takes `stack` in its slot, `held`
/// being what it holds and `disabled` the slots of a crafter which are turned off.
fn takes(block: Block, held: &[Slot], disabled: u16, slot: usize, stack: &Stack) -> bool {
    let item = stack.kind.item;
    if block == Block::CRAFTER {
        return crafter_takes(held, disabled, slot);
    }
    if block == Block::CHISELED_BOOKSHELF {
        return held[slot] == Slot::Empty && item_tagged(item, "minecraft:bookshelf_books");
    }
    if block.class() == "ShulkerBoxBlock" {
        return !container::is_shulker_box(item);
    }
    if FurnaceKind::of(block).is_some() {
        let bucket = |slot: &Slot| matches!(slot, Slot::Stack(s) if s.kind.item == Item::BUCKET);
        return match slot {
            furnace::FUEL => {
                FurnaceKind::is_fuel(stack) || item == Item::BUCKET && !bucket(&held[slot])
            }
            // A dropper which looks up reaches the result from below.
            furnace::RESULT => false,
            _ => true,
        };
    }
    if block == Block::BREWING_STAND {
        return match slot {
            brewing::FUEL => brewing::is_fuel(stack),
            brewing::INGREDIENT => blazerod_data::recipes::is_brewing_reagent(item),
            _ => blazerod_data::recipes::is_brewing_input(item) && held[slot] == Slot::Empty,
        };
    }
    true
}

/// `CrafterBlockEntity.canPlaceItem`: not in a slot turned off, and not on a stack while a
/// later slot is empty or holds less of the same, so that the grid fills evenly.
fn crafter_takes(held: &[Slot], disabled: u16, slot: usize) -> bool {
    let off = |slot: usize| disabled >> slot & 1 != 0;
    if off(slot) {
        return false;
    }
    let Slot::Stack(there) = &held[slot] else {
        return true;
    };
    !(slot + 1..held.len()).any(|other| {
        !off(other)
            && match &held[other] {
                Slot::Empty => true,
                Slot::Stack(less) => less.count < there.count && less.kind == there.kind,
                Slot::Unreadable(_) => false,
            }
    })
}

/// `canTakeItemThroughFace` from below.
fn gives(block: Block, slot: usize, stack: &Stack) -> bool {
    if FurnaceKind::of(block).is_some() && slot == furnace::FUEL {
        return item_tagged(stack.kind.item, "minecraft:furnace_fuel_bottom_takeable");
    }
    if block == Block::BREWING_STAND && slot == brewing::INGREDIENT {
        return stack.kind.item == Item::GLASS_BOTTLE;
    }
    true
}

/// `canMergeItems`, with room left.
fn stacks_on(held: &Stack, more: &Stack) -> bool {
    held.count < held.kind.max && held.kind == more.kind
}

impl Game {
    pub(super) fn tick_hoppers(&mut self) {
        let tickets = &self.tickets;
        let hoppers = self.chunks.hoppers(|at| {
            let levels = tickets.levels(at);
            levels.loading <= BLOCK_TICKING_LEVEL && levels.simulation <= BLOCK_TICKING_LEVEL
        });
        for pos in hoppers {
            self.tick_hopper(pos);
        }
    }

    fn tick_hopper(&mut self, pos: [i32; 3]) {
        let [x, y, z] = pos;
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return;
        };
        let Some(mut hopper) = self.chunks.hopper(pos) else {
            return;
        };
        hopper.cooldown = hopper.cooldown.saturating_sub(1).max(0);
        hopper.ticked = self.chunks.time;
        self.chunks.set_hopper(pos, hopper);
        if hopper.cooldown > 0 || state.get(properties::ENABLED) != Some(true) {
            return;
        }
        let mut moved = self.push_from_hopper(pos, state);
        let full = self
            .chunks
            .container(pos)
            .is_none_or(|slots| slots.iter().all(filled));
        if !full {
            moved |= self.pull_into_hopper(pos);
        }
        if moved {
            hopper.cooldown = COOLDOWN;
            self.chunks.set_hopper(pos, hopper);
        }
    }

    /// What the face `face` of the container at `pos` shows, `None` without one.
    pub(super) fn reach(
        &mut self,
        pos: [i32; 3],
        face: Direction,
    ) -> Result<Option<Reach>, Awaited> {
        let [x, y, z] = pos;
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return Ok(None);
        };
        let block = state.block();
        if container::kind(block).is_none() {
            // `getContainerAt`: without a container block, one of the entities of the cell.
            return Ok(self.cargo_at(pos).map(|vehicle| Reach {
                block: Block::CHEST,
                halves: [Some(Holder::Cargo(vehicle)), None],
                slots: &EVERY,
            }));
        }
        if !self.draw_loot(pos) {
            return Err(Awaited);
        }
        let Some(size) = self.chunks.container(pos).map(<[Slot]>::len) else {
            return Ok(None);
        };
        let slots: &'static [usize] = if FurnaceKind::of(block).is_some() {
            match face {
                Direction::Up => &[0],
                Direction::Down => &[2, 1],
                _ => &[1],
            }
        } else if block == Block::BREWING_STAND {
            match face {
                Direction::Up => &[3],
                Direction::Down => &[0, 1, 2, 3],
                _ => &[0, 1, 2, 4],
            }
        } else {
            let Some(every) = EVERY.get(..size) else {
                return Ok(None);
            };
            every
        };
        let mut halves = [Some(pos), None];
        // A double chest is one container, its right half first.
        if let Some((kind, towards)) = connected(state)
            && kind != properties::Type::Single
        {
            let other = towards.from(pos);
            if self.other_half(state, other, towards) {
                if !self.draw_loot(other) {
                    return Err(Awaited);
                }
                // One whose table cannot be drawn is left out.
                if self.chunks.container(other).is_some() {
                    halves = match kind {
                        properties::Type::Right => [Some(pos), Some(other)],
                        _ => [Some(other), Some(pos)],
                    };
                }
            }
        }
        Ok(Some(Reach {
            block,
            halves: halves.map(|half| half.map(Holder::Block)),
            slots,
        }))
    }

    /// Draws the loot of the container at `pos`, if it has not been: whatever looks into one
    /// makes it (`unpackLootTable`). False while the search for its map goes on: nothing is to
    /// be done with the container yet.
    pub(super) fn draw_loot(&mut self, pos @ [x, y, z]: [i32; 3]) -> bool {
        // One which is held has its items.
        if self.chunks.container(pos).is_some() {
            return true;
        }
        if self.hunt(pos, false) {
            return false;
        }
        self.unpack_loot(BlockPos { x, y, z }, None);
        true
    }

    /// The containers which comparators have read before their loot was drawn.
    pub(super) fn draw_compared_loot(&mut self) {
        for pos in std::mem::take(&mut self.chunks.compared_loot) {
            if !self.draw_loot(pos) {
                self.chunks.compared_loot.insert(pos);
            }
        }
    }

    /// Whether the chest at `other`, `towards` from the half `state`, is its other half.
    fn other_half(&self, state: BlockState, other: [i32; 3], towards: Direction) -> bool {
        let [x, y, z] = other;
        let kind = connected(state).map(|(kind, _)| kind);
        self.chunks.block_state(x, y, z).is_some_and(|beside| {
            beside.block() == state.block()
                && connected(beside).is_some_and(|(other, back)| {
                    other != properties::Type::Single
                        && Some(other) != kind
                        && back == towards.opposite()
                })
        })
    }

    /// Whether no slot which `reach` shows takes anything more (`isFullContainer`).
    fn no_room(&mut self, reach: Reach) -> bool {
        reach.halves.into_iter().flatten().all(|holder| {
            let held = self.held(holder);
            held.is_none_or(|held| reach.slots.iter().all(|&slot| filled(&held[slot])))
        })
    }

    fn held(&mut self, holder: Holder) -> Option<&[Slot]> {
        match holder {
            Holder::Block(pos) => self.chunks.container(pos),
            Holder::Cargo(vehicle) => self.cargo(vehicle),
        }
    }

    /// Puts `stack` in a slot, which those who look into the container see.
    fn put(&mut self, holder: Holder, slot: usize, stack: Slot) {
        match holder {
            Holder::Block(pos) => self.set_slot((pos, slot), stack),
            Holder::Cargo(vehicle) => self.set_cargo_slot(vehicle, slot, stack),
        }
    }

    /// The first slot of `holder`, from the `from`th which `reach` shows on, for
    /// which `of` answers, with its answer.
    fn first<T>(
        &mut self,
        holder: Holder,
        reach: Reach,
        from: usize,
        of: impl Fn(&[Slot], usize) -> Option<T>,
    ) -> Option<(usize, T)> {
        let held = self.held(holder)?;
        let shown = reach.slots.iter().enumerate().skip(from);
        shown
            .filter_map(|(at, &slot)| of(held, slot).map(|found| (at, found)))
            .next()
    }

    /// `addItem` of `count` of `stack`: how many of them the slots of `reach` took.
    pub(super) fn insert(&mut self, reach: Reach, stack: &Stack, count: i32) -> i32 {
        let mut left = count;
        for holder in reach.halves.into_iter().flatten() {
            let mut from = 0;
            let disabled = match (reach.block, holder) {
                (Block::CRAFTER, Holder::Block(pos)) => self.chunks.disabled_slots(pos),
                _ => 0,
            };
            while left > 0 {
                let room = |held: &[Slot], slot: usize| {
                    let there = match &held[slot] {
                        Slot::Empty => 0,
                        Slot::Stack(there) if stacks_on(there, stack) => there.count,
                        _ => return None,
                    };
                    takes(reach.block, held, disabled, slot, stack).then_some((slot, there))
                };
                let Some((at, (slot, there))) = self.first(holder, reach, from, room) else {
                    break;
                };
                let more = match reach.block {
                    // One book a slot.
                    Block::CHISELED_BOOKSHELF => 1,
                    _ => left.min((stack.kind.max - there).max(1)),
                };
                self.put(holder, slot, Slot::Stack(stack.with_count(there + more)));
                left -= more;
                from = at + 1;
            }
        }
        count - left
    }

    pub(super) fn set_slot(&mut self, (pos, slot): Place, stack: Slot) {
        if self.chunks.set_slot(pos, slot, stack) {
            let [x, y, z] = pos;
            self.show_to_viewers([Some(BlockPos { x, y, z }), None], None);
        }
    }

    /// Moves one item of the first slot of `from` which `may` give it into `to`, and says
    /// whether one went.
    fn move_one(&mut self, from: Reach, to: Reach, may: impl Fn(usize, &Stack) -> bool) -> bool {
        for holder in from.halves.into_iter().flatten() {
            let mut next = 0;
            let held = |held: &[Slot], slot: usize| match &held[slot] {
                Slot::Stack(stack) if may(slot, stack) => Some((slot, stack.clone())),
                _ => None,
            };
            while let Some((at, (slot, stack))) = self.first(holder, from, next, held) {
                if self.insert(to, &stack, 1) == 1 {
                    let left = match stack.count {
                        1 => Slot::Empty,
                        count => Slot::Stack(stack.with_count(count - 1)),
                    };
                    self.put(holder, slot, left);
                    return true;
                }
                next = at + 1;
            }
        }
        false
    }

    /// An empty hopper which is given something waits: one tick less if another hopper gives it
    /// and it has had its tick already.
    pub(super) fn wake_hopper(&mut self, pos: [i32; 3], by_hopper: bool) {
        let time = self.chunks.time;
        if let Some(mut hopper) = self.chunks.hopper(pos)
            && hopper.cooldown <= COOLDOWN
        {
            hopper.cooldown = COOLDOWN - i32::from(by_hopper && hopper.ticked >= time);
            self.chunks.set_hopper(pos, hopper);
        }
    }

    /// `ejectItems`: one item into what the hopper points at.
    fn push_from_hopper(&mut self, pos: [i32; 3], state: BlockState) -> bool {
        let Some(facing) = state.get(properties::FACING).map(Direction::of) else {
            return false;
        };
        if self.holds_nothing(pos) {
            return false;
        }
        let target = facing.from(pos);
        if self.composter(target).is_some() {
            return self.push_into_composter(pos, target, facing.opposite());
        }
        if self.holds_disc(target).is_some() {
            return self.push_into_jukebox(pos, target);
        }
        let Ok(Some(reach)) = self.reach(target, facing.opposite()) else {
            return false;
        };
        if self.no_room(reach) {
            return false;
        }
        let wakes = reach.block == Block::HOPPER && self.holds_nothing(target);
        let moved = self.move_one(own(pos), reach, |_, _| true);
        if moved && wakes {
            self.wake_hopper(target, true);
        }
        moved
    }

    /// Whether the composter at `pos` is ripe; none if there is no composter.
    pub(super) fn composter(&self, [x, y, z]: [i32; 3]) -> Option<bool> {
        let state = self.chunks.block_state(x, y, z);
        let state = state.filter(|state| state.block() == Block::COMPOSTER)?;
        Some(state.get(properties::LEVEL) == Some(8))
    }

    /// The first item of the hopper at `pos` which the composter takes goes into it.
    fn push_into_composter(&mut self, pos: [i32; 3], into: [i32; 3], face: Direction) -> bool {
        for slot in 0..SLOTS {
            let held = self.chunks.container(pos).map(|held| held[slot].clone());
            let Some(Slot::Stack(stack)) = held else {
                continue;
            };
            if self.compost_through(into, face, &stack) {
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

    /// The bone meal of a ripe composter goes into the hopper under it. The composter empties
    /// even when the hopper has no room for it, as vanilla's container does.
    fn pull_from_composter(&mut self, pos: [i32; 3], [x, y, z]: [i32; 3]) -> bool {
        let taken = self.insert(own(pos), &Stack::plain(Item::BONE_MEAL, 1), 1) == 1;
        if let Some(state) = self.chunks.block_state(x, y, z)
            && let Some(empty) = state.set(properties::LEVEL, 0)
        {
            self.chunks.change_block([x, y, z], empty, UPDATE_ALL);
        }
        taken
    }

    pub(super) fn holds_nothing(&mut self, pos: [i32; 3]) -> bool {
        let held = self.chunks.container(pos);
        held.is_some_and(|slots| slots.iter().all(|slot| *slot == Slot::Empty))
    }

    /// `suckInItems`: one item from the container above, else the stacks lying on the hopper.
    fn pull_into_hopper(&mut self, pos: [i32; 3]) -> bool {
        let above = [pos[0], pos[1] + 1, pos[2]];
        // A composter is a container: nothing lying on the hopper is taken through it.
        if let Some(ripe) = self.composter(above) {
            return ripe && self.pull_from_composter(pos, above);
        }
        if let Some(disc) = self.holds_disc(above) {
            return disc && self.pull_from_jukebox(pos, above);
        }
        let reach = match self.reach(above, Direction::Down) {
            Ok(Some(reach)) => reach,
            Ok(None) => return self.take_items(pos, above),
            // The container is there: nothing lying on the hopper is taken.
            Err(Awaited) => return false,
        };
        self.move_one(reach, own(pos), |slot, stack| {
            gives(reach.block, slot, stack)
        })
    }

    /// Whether a whole stack of an item entity went in. One which only partly fits is taken as
    /// far as it goes, and the hopper does not wait for it.
    fn take_items(&mut self, pos: [i32; 3], above: [i32; 3]) -> bool {
        let [x, y, z] = above;
        let blocked = self.chunks.block_state(x, y, z).is_some_and(|state| {
            full_cube(state) && !has_tag(state.block(), "minecraft:does_not_block_hoppers")
        });
        if blocked {
            return false;
        }
        let base = pos.map(f64::from);
        let area = Bounds {
            min: [base[0], base[1] + 11.0 / 16.0, base[2]],
            max: [base[0] + 1.0, base[1] + 2.0, base[2] + 1.0],
        };
        let mut found = Vec::new();
        self.entities.store.find(
            section(area.min.map(|c| c - 1.0)),
            section(area.max.map(|c| c + 1.0)),
            None,
            |_, entity| {
                let Entity::Item(item) = entity else {
                    return false;
                };
                let bounds = item.body.bounds();
                !item.removed
                    && (0..3).all(|a| bounds.min[a] < area.max[a] && bounds.max[a] > area.min[a])
            },
            &mut found,
        );
        for at in found {
            let Entity::Item(item) = &self.entities.store.entry_mut(at).entity else {
                continue;
            };
            let id = item.id;
            if self.take_item(pos, id) {
                return true;
            }
        }
        false
    }

    /// Whether the whole stack of the item entity `id` went into the hopper at `pos`.
    fn take_item(&mut self, pos: [i32; 3], id: i32) -> bool {
        let Some(item) = self.entities.store.get_mut::<ItemEntity>(id) else {
            return false;
        };
        let stack = item.stack.clone();
        let moved = self.insert(own(pos), &stack, stack.count);
        if moved == stack.count {
            // Taken out of the world as every other way does.
            self.remove_entities(&[id]);
            return true;
        }
        if moved > 0
            && let Some(item) = self.entities.store.get_mut::<ItemEntity>(id)
        {
            item.stack = stack.with_count(stack.count - moved);
            item.dirty = true;
        }
        false
    }

    /// `entityInside`: the item entity `id` is in the cell of the hopper at `pos`, and tells it.
    /// Before the hoppers tick, so that what lies in the bowl goes in before anything from above.
    pub(super) fn item_in_hopper(&mut self, pos: [i32; 3], id: i32) {
        let [x, y, z] = pos;
        let (Some(state), Some(mut hopper)) =
            (self.chunks.block_state(x, y, z), self.chunks.hopper(pos))
        else {
            return;
        };
        if hopper.cooldown > 0 || state.get(properties::ENABLED) != Some(true) {
            return;
        }
        let floor = f64::from(y) + 11.0 / 16.0;
        let item = self.entities.store.get_mut::<ItemEntity>(id);
        if item.is_none_or(|item| item.removed || item.body.bounds().max[1] <= floor) {
            return;
        }
        let mut moved = self.push_from_hopper(pos, state);
        let full = self
            .chunks
            .container(pos)
            .is_none_or(|slots| slots.iter().all(filled));
        if !full {
            moved |= self.take_item(pos, id);
        }
        if moved {
            hopper.cooldown = COOLDOWN;
            self.chunks.set_hopper(pos, hopper);
        }
    }
}

/// The five slots of the hopper at `pos`.
fn own(pos: [i32; 3]) -> Reach {
    Reach {
        block: Block::HOPPER,
        halves: [Some(Holder::Block(pos)), None],
        slots: &EVERY[..SLOTS],
    }
}

/// `isCollisionShapeFullBlock`.
fn full_cube(state: BlockState) -> bool {
    matches!(state.collision_shape(), [[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]])
}

#[cfg(test)]
mod tests;
