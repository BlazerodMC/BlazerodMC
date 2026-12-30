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

/// `MOVE_ITEM_SPEED`.
const COOLDOWN: i32 = 8;
const SLOTS: usize = 5;

/// A slot of the container at a position.
type Place = ([i32; 3], usize);

/// `canPlaceItemThroughFace`: whether the container `block` takes `stack` in its slot, `held`
/// being what it holds.
fn takes(block: Block, held: &[Slot], slot: usize, stack: &Stack) -> bool {
    let item = stack.kind.item;
    if FurnaceKind::of(block).is_some() {
        let bucket = |slot: &Slot| matches!(slot, Slot::Stack(s) if s.kind.item == Item::BUCKET);
        return match slot {
            furnace::FUEL => {
                FurnaceKind::is_fuel(stack) || item == Item::BUCKET && !bucket(&held[slot])
            }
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
fn stacks_on(held: &Stack, one: &Stack) -> bool {
    held.count < held.kind.max && held.with_count(1) == one.with_count(1)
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
        let full = self.chunks.container(pos).is_none_or(|slots| {
            slots
                .iter()
                .all(|slot| matches!(slot, Slot::Stack(s) if s.count == s.kind.max))
        });
        if !full {
            moved |= self.pull_into_hopper(pos);
        }
        if moved {
            hopper.cooldown = COOLDOWN;
            self.chunks.set_hopper(pos, hopper);
        }
    }

    /// The slots which the container at `pos` shows to the face `face`, `None` without one.
    pub(super) fn places(&mut self, pos: [i32; 3], face: Direction) -> Option<(Block, Vec<Place>)> {
        let [x, y, z] = pos;
        let state = self.chunks.block_state(x, y, z)?;
        let block = state.block();
        container::kind(block)?;
        let size = self.chunks.container(pos)?.len();
        let slots: Vec<usize> = if FurnaceKind::of(block).is_some() {
            match face {
                Direction::Up => vec![0],
                Direction::Down => vec![2, 1],
                _ => vec![1],
            }
        } else if block == Block::BREWING_STAND {
            match face {
                Direction::Up => vec![3],
                Direction::Down => vec![0, 1, 2, 3],
                _ => vec![0, 1, 2, 4],
            }
        } else {
            (0..size).collect()
        };
        let mut places: Vec<Place> = slots.into_iter().map(|slot| (pos, slot)).collect();
        // A double chest is one container, its right half first.
        if let Some((kind, towards)) = connected(state)
            && kind != properties::Type::Single
        {
            let other = towards.from(pos);
            let joined = self.other_half(state, other, towards);
            if joined && self.chunks.container(other).is_some() {
                let beside = (0..size).map(|slot| (other, slot));
                match kind {
                    properties::Type::Right => places.extend(beside),
                    _ => places = beside.chain(places).collect(),
                }
            }
        }
        Some((block, places))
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

    fn slot(&mut self, (pos, slot): Place) -> Slot {
        let held = self.chunks.container(pos);
        held.and_then(|held| held.get(slot))
            .cloned()
            .unwrap_or_default()
    }

    pub(super) fn set_slot(&mut self, (pos, slot): Place, stack: Slot) {
        let Some(mut held) = self.chunks.container(pos).map(<[Slot]>::to_vec) else {
            return;
        };
        held[slot] = stack;
        if self.chunks.set_container(pos, &held) {
            let [x, y, z] = pos;
            self.show_to_viewers([Some(BlockPos { x, y, z }), None], None);
        }
    }

    /// `addItem` of `one` item: whether one of `places` took it.
    pub(super) fn insert(&mut self, block: Block, places: &[Place], one: &Stack) -> bool {
        for &(pos, slot) in places {
            let Some(held) = self.chunks.container(pos) else {
                continue;
            };
            if !takes(block, held, slot, one) {
                continue;
            }
            let new = match &held[slot] {
                Slot::Empty => one.clone(),
                Slot::Stack(there) if stacks_on(there, one) => there.with_count(there.count + 1),
                _ => continue,
            };
            self.set_slot((pos, slot), Slot::Stack(new));
            return true;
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
        let Some((block, places)) = self.places(target, facing.opposite()) else {
            return false;
        };
        let wakes = block == Block::HOPPER && self.holds_nothing(target);
        for slot in 0..SLOTS {
            let Slot::Stack(stack) = self.slot((pos, slot)) else {
                continue;
            };
            if self.insert(block, &places, &stack.with_count(1)) {
                let left = match stack.count {
                    1 => Slot::Empty,
                    count => Slot::Stack(stack.with_count(count - 1)),
                };
                self.set_slot((pos, slot), left);
                if wakes {
                    self.wake_hopper(target, true);
                }
                return true;
            }
        }
        false
    }

    pub(super) fn holds_nothing(&mut self, pos: [i32; 3]) -> bool {
        let held = self.chunks.container(pos);
        held.is_some_and(|slots| slots.iter().all(|slot| *slot == Slot::Empty))
    }

    /// `suckInItems`: one item from the container above, else the stacks lying on the hopper.
    fn pull_into_hopper(&mut self, pos: [i32; 3]) -> bool {
        let above = [pos[0], pos[1] + 1, pos[2]];
        let into: Vec<Place> = (0..SLOTS).map(|slot| (pos, slot)).collect();
        let Some((block, places)) = self.places(above, Direction::Down) else {
            return self.take_items(pos, above, &into);
        };
        for place in places {
            let Slot::Stack(stack) = self.slot(place) else {
                continue;
            };
            if gives(block, place.1, &stack)
                && self.insert(Block::HOPPER, &into, &stack.with_count(1))
            {
                let left = match stack.count {
                    1 => Slot::Empty,
                    count => Slot::Stack(stack.with_count(count - 1)),
                };
                self.set_slot(place, left);
                return true;
            }
        }
        false
    }

    /// Whether a whole stack of an item entity went in. One which only partly fits is taken as
    /// far as it goes, and the hopper does not wait for it.
    fn take_items(&mut self, pos: [i32; 3], above: [i32; 3], into: &[Place]) -> bool {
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
            let stack = item.stack.clone();
            let mut left = stack.count;
            while left > 0 && self.insert(Block::HOPPER, into, &stack.with_count(1)) {
                left -= 1;
            }
            if left == stack.count {
                continue;
            }
            let Entity::Item(item) = &mut self.entities.store.entry_mut(at).entity else {
                continue;
            };
            if left == 0 {
                item.removed = true;
                return true;
            }
            item.stack = stack.with_count(left);
            item.dirty = true;
        }
        false
    }
}

/// `isCollisionShapeFullBlock`.
fn full_cube(state: BlockState) -> bool {
    matches!(state.collision_shape(), [[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]])
}

#[cfg(test)]
mod tests;
