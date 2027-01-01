//! What only a silverfish does: after it is hurt it looks for those hidden in the stone around,
//! and when idle it hides in stone itself. A tick only notes it, [`crate::game`] does it.

use blazerod_data::{Block, EntityType};
use blazerod_worldgen::random::RandomSource;

use super::Mob;
use super::goals::Seen;
use crate::body::{cell, state_at};
use crate::collision::BlockView;

/// The ticks before it looks (`adjustedTickDelay(20)`), counted every other tick.
const LOOKS_AFTER: u8 = 10;
/// `Direction.getRandom`: down, up, north, south, west, east.
const SIDES: [[i32; 3]; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
];
/// The blocks a silverfish hides in, with what each becomes.
const HOSTS: [(Block, Block); 7] = [
    (Block::STONE, Block::INFESTED_STONE),
    (Block::COBBLESTONE, Block::INFESTED_COBBLESTONE),
    (Block::STONE_BRICKS, Block::INFESTED_STONE_BRICKS),
    (
        Block::MOSSY_STONE_BRICKS,
        Block::INFESTED_MOSSY_STONE_BRICKS,
    ),
    (
        Block::CRACKED_STONE_BRICKS,
        Block::INFESTED_CRACKED_STONE_BRICKS,
    ),
    (
        Block::CHISELED_STONE_BRICKS,
        Block::INFESTED_CHISELED_STONE_BRICKS,
    ),
    (Block::DEEPSLATE, Block::INFESTED_DEEPSLATE),
];

/// The block which hides a silverfish and looks like `host`.
pub(crate) fn infested(host: Block) -> Option<Block> {
    HOSTS.iter().find(|pair| pair.0 == host).map(|pair| pair.1)
}

/// What the infested `block` looks like.
pub(crate) fn host(block: Block) -> Option<Block> {
    HOSTS.iter().find(|pair| pair.1 == block).map(|pair| pair.0)
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Silverfish {
    /// The askings left before it looks for the others.
    wake: u8,
    /// The stone it is about to hide in.
    hides: Option<[i32; 3]>,
    pub(crate) news: Option<News>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum News {
    Wake,
    Hide([i32; 3]),
}

impl Mob {
    /// `SilverfishWakeUpFriendsGoal.notifyHurt`, which only a silverfish has.
    pub(crate) fn alerted(&mut self) {
        if self.species.kind == EntityType::SILVERFISH && self.silverfish.wake == 0 {
            self.silverfish.wake = LOOKS_AFTER;
        }
    }

    pub(super) fn looks_for_friends(&self) -> bool {
        self.silverfish.wake > 0
    }

    pub(super) fn go_on_looking(&mut self) {
        self.silverfish.wake = self.silverfish.wake.saturating_sub(1);
        if self.silverfish.wake == 0 {
            self.silverfish.news = Some(News::Wake);
        }
    }

    /// `SilverfishMergeWithStoneGoal.canUse`: with no target and nowhere to go, one asking in
    /// five tries a side for stone (`mob_griefing`), and one in five else strolls.
    pub(super) fn may_hide<V: BlockView>(&mut self, seen: &Seen<V>) -> bool {
        if self.hunt.target.is_some() || !self.walk.done() {
            return false;
        }
        self.silverfish.hides = None;
        if self.griefs && self.ai.random.next_int_bounded(5) == 0 {
            let side = SIDES[usize::try_from(self.ai.random.next_int_bounded(6)).unwrap_or(0)];
            let [x, y, z] = self.position;
            let beside = cell([x, y + 0.5, z]);
            let at = [0, 1, 2].map(|i| beside[i].saturating_add(side[i]));
            if infested(state_at(seen.world, at).block()).is_some() {
                self.silverfish.hides = Some(at);
                return true;
            }
        }
        self.may_wander(seen)
    }

    /// `RandomStrollGoal.canUse`, with an interval of 10.
    fn may_wander<V: BlockView>(&mut self, seen: &Seen<V>) -> bool {
        if self.idle >= 100 || self.ai.random.next_int_bounded(5) != 0 {
            return false;
        }
        let spot = self.wander(seen);
        self.ai.spot = spot.unwrap_or(self.ai.spot);
        spot.is_some()
    }

    /// Whether it goes into the stone now, rather than for a walk.
    pub(super) fn hide(&mut self) -> bool {
        self.silverfish.news = self.silverfish.hides.map(News::Hide);
        self.silverfish.hides.is_some()
    }

    pub(super) fn strolls_still(&self) -> bool {
        self.silverfish.hides.is_none() && !self.walk.done()
    }
}

#[cfg(test)]
mod tests;
