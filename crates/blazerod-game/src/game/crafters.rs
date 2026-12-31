//! A crafter told to by a signal (`CrafterBlock.dispenseFrom`): what its grid makes goes into
//! the container it faces, or out into the world.

use blazerod_data::{Block, BlockState, properties};

use super::Game;
use super::hoppers::Reach;
use crate::block::Direction;
use crate::collision::BlockView;
use crate::crafting;
use crate::inventory::{Slot, Stack};
use crate::world_change::UPDATE_CLIENTS;

/// The level events of a crafter: it crafted and threw out, it had nothing to craft, and the
/// puff of smoke.
const CRAFTED: i32 = 1049;
const FAILED: i32 = 1050;
const SMOKE: i32 = 2010;

/// The face a crafter gives from: the first of the two of its `orientation`.
fn front(state: BlockState) -> Option<Direction> {
    let (_, orientation) = state
        .properties()
        .find(|&(name, _)| name == "orientation")?;
    let (front, _) = orientation.split_once('_')?;
    let found = properties::Facing::ALL
        .iter()
        .find(|face| face.name() == front)?;
    Some(Direction::of(*found))
}

impl Game {
    pub(super) fn tick_crafter(&mut self, pos: [i32; 3]) {
        let [x, y, z] = pos;
        let state = self.chunks.block_state(x, y, z);
        let Some(state) = state.filter(|state| state.block() == Block::CRAFTER) else {
            return;
        };
        let Some(facing) = front(state) else {
            return;
        };
        if !self.draw_loot(pos) {
            return;
        }
        let Some(slots) = self.chunks.container(pos).map(<[Slot]>::to_vec) else {
            return;
        };
        let stacks = slots.iter().filter_map(|slot| match slot {
            Slot::Stack(stack) => Some(stack),
            _ => None,
        });
        let maps = self.maps.facts(stacks);
        let made = crafting::craft_with(3, &slots, &maps);
        let made = made.map(|made| (made.result(), made.remainders()));
        let Some((result, remainders)) = made else {
            self.level_event(FAILED, pos, 0);
            return;
        };
        let target = facing.from(pos);
        // One which waits for its map keeps what it was to be given.
        let Ok(reach) = self.reach(target, facing.opposite()) else {
            return;
        };
        // `onCraftedBySystem`: an extended map gets its id as it comes out.
        let result = self.draw_crafted_map(result);
        self.chunks.start_crafting(pos);
        if let Some(new) = state.set(properties::CRAFTING, true) {
            self.chunks.change_block(pos, new, UPDATE_CLIENTS);
        }
        for stack in [result].into_iter().chain(remainders.into_iter().flatten()) {
            self.eject(pos, facing, reach, stack);
        }
        // One of each leaves the grid, once what it made is gone.
        let Some(mut left) = self.chunks.container(pos).map(<[Slot]>::to_vec) else {
            return;
        };
        for slot in &mut left {
            if let Slot::Stack(stack) = slot {
                *slot = match stack.count {
                    1 => Slot::Empty,
                    count => Slot::Stack(stack.with_count(count - 1)),
                };
            }
        }
        if self.chunks.set_container(pos, &left) {
            let position = blazerod_protocol::BlockPos { x, y, z };
            self.show_to_viewers([Some(position), None], None);
        }
    }

    /// Puts `stack` into what `reach` shows, and throws out what does not fit.
    fn eject(&mut self, pos: [i32; 3], facing: Direction, reach: Option<Reach>, stack: Stack) {
        let mut left = stack.count;
        let into = facing.from(pos);
        if self.composter(into).is_some() {
            // Its container takes one item of each stack put out, from above.
            left -= i32::from(self.compost_through(into, facing.opposite(), &stack));
        } else if let Some(reach) = reach {
            let target = facing.from(pos);
            let wakes = reach.block == Block::HOPPER && self.holds_nothing(target);
            if reach.block == Block::CRAFTER {
                // One at a time: each goes where the grid then holds the least.
                while left > 0 && self.insert(reach, &stack, 1) == 1 {
                    left -= 1;
                }
            } else {
                left -= self.insert(reach, &stack, left);
            }
            if wakes && left < stack.count {
                self.wake_hopper(target, false);
            }
        }
        if left > 0 {
            self.spit(pos, facing, stack.with_count(left));
            self.level_event(CRAFTED, pos, 0);
            self.level_event(SMOKE, pos, super::droppers::number(facing));
        }
    }
}

#[cfg(test)]
mod tests;
