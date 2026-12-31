//! Droppers (`DropperBlock`): told to by a signal, one item of a slot drawn at random goes into
//! the container in front of it, or out into the world.

use blazerod_data::{Block, BlockState, properties};

use blazerod_worldgen::random::RandomSource;

use super::Game;
use crate::block::Direction;
use crate::collision::BlockView;
use crate::inventory::{Slot, Stack};

/// The level events of a drop: its click, the click of an empty one and the puff of smoke.
const CLICK: i32 = 1000;
const EMPTY_CLICK: i32 = 1001;
const SMOKE: i32 = 2000;
/// How far from the centre of the dropper the item starts.
const REACH: f64 = 0.7;
/// `0.0172275 * accuracy`, 6 for a dropper.
const SPREAD: f64 = 0.103_365;

impl Game {
    pub(super) fn tick_dropper(&mut self, pos: [i32; 3]) {
        let [x, y, z] = pos;
        let state = self.chunks.block_state(x, y, z);
        let acting =
            |state: &BlockState| matches!(state.block(), Block::DROPPER | Block::DISPENSER);
        let Some(state) = state.filter(acting) else {
            return;
        };
        let Some(facing) = state.get(properties::FACING).map(Direction::of) else {
            return;
        };
        if !self.draw_loot(pos) {
            return;
        }
        let Some((slot, stack)) = self.drawn_slot(pos) else {
            self.level_event(EMPTY_CLICK, pos, 0);
            return;
        };
        if state.block() == Block::DISPENSER {
            self.dispense(pos, facing, slot, &stack);
            return;
        }
        let one = stack.with_count(1);
        let target = facing.from(pos);
        // A composter is a container: what it does not take stays in the dropper.
        if self
            .chunks
            .block_state(target[0], target[1], target[2])
            .is_some_and(|s| s.block() == Block::COMPOSTER)
        {
            if self.compost_through(target, facing.opposite(), &one) {
                self.take_drawn(pos, slot, &stack);
            }
            return;
        }
        // So is a jukebox, of one disc.
        if self.holds_disc(target).is_some() {
            if self.disc_in(target, &one) {
                self.take_drawn(pos, slot, &stack);
            }
            return;
        }
        // One which waits for its map keeps what it was to be given.
        let Ok(reach) = self.reach(target, facing.opposite()) else {
            return;
        };
        if let Some(reach) = reach {
            let wakes = reach.block == Block::HOPPER && self.holds_nothing(target);
            if self.insert(reach, &one, 1) == 0 {
                return;
            }
            if wakes {
                self.wake_hopper(target, false);
            }
        } else {
            self.spit(pos, facing, one);
            self.clicked(pos, facing);
        }
        self.take_drawn(pos, slot, &stack);
    }

    /// The puff of smoke and the click of one which acted.
    pub(super) fn clicked(&mut self, pos: [i32; 3], facing: Direction) {
        self.smoke(pos, facing);
        self.level_event(CLICK, pos, 0);
    }

    pub(super) fn smoke(&mut self, pos: [i32; 3], facing: Direction) {
        self.level_event(SMOKE, pos, number(facing));
    }

    /// The dry click of one which did nothing.
    pub(super) fn failed(&mut self, pos: [i32; 3], facing: Direction) {
        self.level_event(EMPTY_CLICK, pos, 0);
        self.smoke(pos, facing);
    }

    pub(super) fn take_drawn(&mut self, pos: [i32; 3], slot: usize, stack: &Stack) {
        let left = match stack.count {
            1 => Slot::Empty,
            count => Slot::Stack(stack.with_count(count - 1)),
        };
        self.set_slot((pos, slot), left);
    }

    /// One of the slots which hold something, each as likely (`getRandomSlot`).
    pub(super) fn drawn_slot(&mut self, pos: [i32; 3]) -> Option<(usize, Stack)> {
        let held = self.chunks.container(pos)?;
        let mut drawn = None;
        let mut seen = 0;
        for (slot, held) in held.iter().enumerate() {
            if let Slot::Stack(stack) = held {
                seen += 1;
                if self.entities.random.next_int_bounded(seen) == 0 {
                    drawn = Some((slot, stack));
                }
            }
        }
        drawn.map(|(slot, stack)| (slot, stack.clone()))
    }

    /// An item thrown out of the face of the block (`DropItemDispenseBehavior`).
    pub(super) fn spit(&mut self, pos: [i32; 3], facing: Direction, stack: Stack) {
        let step = facing.from([0; 3]).map(f64::from);
        let mut at = [0, 1, 2].map(|a| f64::from(pos[a]) + 0.5 + REACH * step[a]);
        at[1] -= if step[1] == 0.0 { 0.156_25 } else { 0.125 };
        self.toss(at, step, SPREAD, stack);
    }

    /// An item thrown from `at` towards `step`, `spread` wide (`spawnItem`).
    pub(super) fn toss(&mut self, at: [f64; 3], step: [f64; 3], spread: f64, stack: Stack) {
        // Drawn before the item is made, which takes draws of its own.
        let random = &mut self.entities.random;
        let speed = random.next_double() * 0.1 + 0.2;
        let velocity =
            [step[0] * speed, 0.2, step[2] * speed].map(|mode| random.triangle(mode, spread));
        let mut item = self.new_item(at, stack);
        item.body.velocity = velocity;
        self.add_item(item);
    }
}

/// `get3DDataValue`.
pub(super) fn number(facing: Direction) -> i32 {
    match facing {
        Direction::Down => 0,
        Direction::Up => 1,
        Direction::North => 2,
        Direction::South => 3,
        Direction::West => 4,
        Direction::East => 5,
    }
}

#[cfg(test)]
mod tests;
