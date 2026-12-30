//! Pistons: the list of what a move takes with it (`PistonStructureResolver`), what starts it
//! (`PistonBaseBlock`), the move itself, and the head (`PistonHeadBlock`). A signal only queues a
//! block event; the blocks then travel as moving pistons (`loaded_chunks/pistons.rs`).

use blazerod_data::{Block, BlockState, PushReaction, properties};

use super::{Direction, redstone};
use crate::collision::BlockView;
use crate::fluid::left_by;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::{
    UPDATE_ALL, UPDATE_CLIENTS, UPDATE_INVISIBLE, UPDATE_KNOWN_SHAPE, UPDATE_MOVED_BY_PISTON,
    UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS,
};

/// How many blocks one piston moves at most.
const MAX_PUSH: usize = 12;

/// The event which extends, the one which retracts, and the one which retracts and leaves behind
/// what a sticky piston has not finished pushing.
pub(crate) const EXTEND: u8 = 0;
pub(crate) const RETRACT: u8 = 1;
pub(crate) const DROP: u8 = 2;

pub(crate) const FACINGS: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

pub(crate) fn is_piston(state: BlockState) -> bool {
    state.block().class() == "PistonBaseBlock"
}

fn extended(state: BlockState) -> bool {
    state.get(properties::EXTENDED) == Some(true)
}

fn facing_of(state: BlockState) -> Option<Direction> {
    state.get(properties::FACING).map(Direction::of)
}

/// The default state of `block`, turned towards `facing`; sticky or not where it says so.
pub(crate) fn turned(block: Block, facing: Direction, sticky: bool) -> BlockState {
    let state = block.default_state();
    let state = state
        .with_property("facing", FACINGS[facing as usize])
        .unwrap_or(state);
    let kind = if sticky { "sticky" } else { "normal" };
    state.with_property("type", kind).unwrap_or(state)
}

/// Whether `head` rests on the piston which `base` is (`isFittingBase`).
fn fits(head: BlockState, base: BlockState) -> bool {
    let sticky = head.properties().any(|p| p == ("type", "sticky"));
    let block = if sticky {
        Block::STICKY_PISTON
    } else {
        Block::PISTON
    };
    base.block() == block && extended(base) && facing_of(base) == facing_of(head)
}

/// What a move takes, in the order it was found: the blocks which travel and those which break.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Moves {
    pub(crate) push: Vec<[i32; 3]>,
    pub(crate) destroy: Vec<[i32; 3]>,
}

struct Resolver<'a> {
    chunks: &'a LoadedChunks,
    base: [i32; 3],
    motion: Direction,
    moves: Moves,
}

fn sticky_block(state: BlockState) -> bool {
    matches!(state.block(), Block::SLIME_BLOCK | Block::HONEY_BLOCK)
}

/// Slime and honey hold each other back from nothing else.
fn stick(a: BlockState, b: BlockState) -> bool {
    let pair = (a.block(), b.block());
    let apart = matches!(
        pair,
        (Block::HONEY_BLOCK, Block::SLIME_BLOCK) | (Block::SLIME_BLOCK, Block::HONEY_BLOCK)
    );
    !apart && (sticky_block(a) || sticky_block(b))
}

impl Resolver<'_> {
    /// The state at `pos`, air above and below the world; `None` in a chunk which is not loaded,
    /// which nothing moves into or out of (vanilla loads it).
    fn state(&self, pos @ [x, y, z]: [i32; 3]) -> Option<BlockState> {
        self.chunks.heights(pos)?;
        let state = self.chunks.block_state(x, y, z);
        Some(state.unwrap_or(Block::AIR.default_state()))
    }

    /// `isPushable`: whether `state` at `pos` can go towards `motion`; `breaks` if what breaks may,
    /// `from` being the way it was reached.
    fn pushable(&self, pos: [i32; 3], breaks: bool, from: Direction) -> bool {
        self.chunks.pushable(pos, self.motion, breaks, from)
    }

    /// The blocks in line with `start`: what sticks behind it, then what stands in front.
    fn line(&mut self, start: [i32; 3], from: Direction) -> Option<()> {
        let mut state = self.state(start)?;
        if state.air()
            || !self.pushable(start, false, from)
            || start == self.base
            || self.moves.push.contains(&start)
        {
            return Some(());
        }
        let back = self.motion.opposite();
        let mut behind = vec![start];
        loop {
            if behind.len() + self.moves.push.len() > MAX_PUSH {
                return None;
            }
            if !sticky_block(state) {
                break;
            }
            let pos = back.from(behind[behind.len() - 1]);
            let next = self.state(pos)?;
            if next.air()
                || !stick(state, next)
                || !self.pushable(pos, false, back)
                || pos == self.base
            {
                break;
            }
            state = next;
            behind.push(pos);
        }
        let mut added = behind.len();
        self.moves.push.extend(behind.into_iter().rev());
        let mut pos = start;
        loop {
            pos = self.motion.from(pos);
            if let Some(met) = self.moves.push.iter().position(|&p| p == pos) {
                // This line goes first from where it meets an earlier one.
                let len = self.moves.push.len();
                self.moves.push[met..].rotate_right(added);
                debug_assert_eq!(len, self.moves.push.len());
                for at in 0..=met + added {
                    let Some(&moved) = self.moves.push.get(at) else {
                        break;
                    };
                    if sticky_block(self.state(moved)?) {
                        self.branches(moved)?;
                    }
                }
                return Some(());
            }
            let next = self.state(pos)?;
            if next.air() {
                return Some(());
            }
            if !self.pushable(pos, true, self.motion) || pos == self.base {
                return None;
            }
            if next.push_reaction() == PushReaction::Popped {
                self.moves.destroy.push(pos);
                return Some(());
            }
            if self.moves.push.len() >= MAX_PUSH {
                return None;
            }
            self.moves.push.push(pos);
            added += 1;
        }
    }

    /// The lines which the slime or honey at `pos` drags from its sides.
    fn branches(&mut self, pos: [i32; 3]) -> Option<()> {
        let state = self.state(pos)?;
        for side in Direction::ALL {
            if side == self.motion || side == self.motion.opposite() {
                continue;
            }
            let next = side.from(pos);
            if stick(self.state(next)?, state) {
                self.line(next, side)?;
            }
        }
        Some(())
    }
}

/// The order a `HashMap` of Java gives positions put in in the order of `positions`, at most 12
/// in its 16 buckets (`Vec3i.hashCode`): what contraptions see of the blocks left behind.
fn java_order(positions: &mut [([i32; 3], BlockState)]) {
    positions.sort_by_key(|&([x, y, z], _)| {
        let hash = y
            .wrapping_add(z.wrapping_mul(31))
            .wrapping_mul(31)
            .wrapping_add(x) as u32;
        (hash ^ (hash >> 16)) & 15
    });
}

impl LoadedChunks {
    fn pushable(&self, pos: [i32; 3], motion: Direction, breaks: bool, from: Direction) -> bool {
        let [x, y, z] = pos;
        let Some(heights) = self.heights(pos) else {
            return false;
        };
        if !heights.contains(&y) || !self.within_border(x, z) {
            return false;
        }
        let Some(state) = self.block_state(x, y, z) else {
            return false;
        };
        if state.air() {
            return true;
        }
        if (motion == Direction::Down && y == *heights.start())
            || (motion == Direction::Up && y == *heights.end())
        {
            return false;
        }
        if is_piston(state) {
            return !extended(state);
        }
        if state.destroy_speed() == -1.0 {
            return false;
        }
        match state.push_reaction() {
            PushReaction::Immoveable => return false,
            PushReaction::Popped => return breaks,
            PushReaction::Push => return motion == from,
            _ => {}
        }
        !state.block_entity()
    }

    /// What the piston at `base`, facing `facing`, would move: `None` if it cannot.
    pub(crate) fn resolve(
        &self,
        base: [i32; 3],
        facing: Direction,
        extending: bool,
    ) -> Option<Moves> {
        let (motion, start) = if extending {
            (facing, facing.from(base))
        } else {
            (facing.opposite(), facing.from(facing.from(base)))
        };
        let mut resolver = Resolver {
            chunks: self,
            base,
            motion,
            moves: Moves::default(),
        };
        let state = resolver.state(start)?;
        if !self.pushable(start, motion, false, facing) {
            let popped = extending && state.push_reaction() == PushReaction::Popped;
            return popped.then(|| Moves {
                push: Vec::new(),
                destroy: vec![start],
            });
        }
        resolver.line(start, motion)?;
        let mut at = 0;
        while let Some(&pos) = resolver.moves.push.get(at) {
            if sticky_block(resolver.state(pos)?) {
                resolver.branches(pos)?;
            }
            at += 1;
        }
        Some(resolver.moves)
    }

    /// `getNeighborSignal`: from any side but the face, from itself seen from below, and from
    /// around the block above (quasi-connectivity).
    fn piston_signal(&self, pos: [i32; 3], facing: Direction) -> bool {
        let reaches = |from, towards| redstone::signal(self, from, towards, true) > 0;
        let above = Direction::Up.from(pos);
        Direction::ALL
            .iter()
            .any(|&side| side != facing && reaches(side.from(pos), side))
            || reaches(pos, Direction::Down)
            || Direction::ALL
                .iter()
                .any(|&side| side != Direction::Down && reaches(side.from(above), side))
    }

    /// Asks for the event which the signal of the piston at `pos` calls for.
    pub(crate) fn check_piston(&mut self, pos: [i32; 3], state: BlockState) {
        let Some(facing) = facing_of(state) else {
            return;
        };
        let powered = self.piston_signal(pos, facing);
        let action = if powered && !extended(state) {
            if self.resolve(pos, facing, true).is_none() {
                return;
            }
            EXTEND
        } else if !powered && extended(state) {
            // What it has not finished pushing stays where it was going.
            let ahead = facing.from(facing.from(pos));
            let early = self.moving(ahead).is_some_and(|moving| {
                moving.extending
                    && moving.facing == facing
                    && (moving.last < 0.5 || moving.ticked == self.time || self.handling_tick)
            });
            if early { DROP } else { RETRACT }
        } else {
            return;
        };
        self.piston_events
            .push((pos, state.block(), action, facing as u8));
    }

    /// `triggerEvent`: whether the piston at `pos` takes the event, which clients are then told.
    pub(crate) fn piston_event(&mut self, pos: [i32; 3], action: u8, parameter: u8) -> bool {
        let [x, y, z] = pos;
        let Some(state) = self.block_state(x, y, z).filter(|&state| is_piston(state)) else {
            return false;
        };
        let (Some(facing), Some(out)) = (facing_of(state), state.set(properties::EXTENDED, true))
        else {
            return false;
        };
        // Nothing happens while the chunk its head is in is away: vanilla loads it.
        let arm = facing.from(pos);
        if self.heights(arm).is_none() {
            return false;
        }
        let sticky = state.block() == Block::STICKY_PISTON;
        let powered = self.piston_signal(pos, facing);
        if powered && action != EXTEND {
            self.change_block(pos, out, UPDATE_CLIENTS);
            return false;
        }
        if action == EXTEND {
            if !powered || !self.move_blocks(pos, facing, true, sticky) {
                return false;
            }
            let flags = UPDATE_MOVED_BY_PISTON | UPDATE_ALL;
            self.change_block(pos, out, flags);
            return true;
        }
        self.finish_moving(arm);
        let moving = turned(Block::MOVING_PISTON, facing, sticky);
        let back = Direction::ALL.get(usize::from(parameter & 7));
        let source = turned(state.block(), back.copied().unwrap_or(facing), false);
        let flags = UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS | UPDATE_KNOWN_SHAPE | UPDATE_INVISIBLE;
        self.change_block(pos, moving, flags);
        self.start_moving(pos, source, facing, false, true);
        self.update_neighbors(pos, Block::MOVING_PISTON);
        self.tell_shapes(pos, moving, UPDATE_CLIENTS);
        if !sticky {
            self.remove_block(arm);
            return true;
        }
        let ahead = facing.from(arm);
        let [x, y, z] = ahead;
        let next = self.block_state(x, y, z);
        let arriving = self
            .moving(ahead)
            .is_some_and(|moving| moving.facing == facing && moving.extending);
        if arriving {
            self.finish_moving(ahead);
            return true;
        }
        let pulled = action == RETRACT
            && next.is_some_and(|next| {
                !next.air()
                    && self.pushable(ahead, facing.opposite(), false, facing)
                    && (next.push_reaction() == PushReaction::PushPull || is_piston(next))
            });
        if pulled {
            self.move_blocks(pos, facing, false, sticky);
        } else {
            self.remove_block(arm);
        }
        true
    }

    fn remove_block(&mut self, pos @ [x, y, z]: [i32; 3]) {
        if let Some(state) = self.block_state(x, y, z) {
            self.change_block(pos, left_by(state), UPDATE_ALL);
        }
    }

    /// `moveBlocks`: what breaks breaks, what travels becomes moving pistons, and the head with
    /// them; then what was left is told. The order of the writes and of the updates is vanilla's.
    fn move_blocks(
        &mut self,
        base: [i32; 3],
        facing: Direction,
        extending: bool,
        sticky: bool,
    ) -> bool {
        let air = Block::AIR.default_state();
        let arm = facing.from(base);
        let [x, y, z] = arm;
        let head_there = self.block_state(x, y, z);
        if !extending && head_there.is_some_and(|state| state.block() == Block::PISTON_HEAD) {
            let flags =
                UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS | UPDATE_KNOWN_SHAPE | UPDATE_INVISIBLE;
            self.change_block(arm, air, flags);
        }
        let Some(moves) = self.resolve(base, facing, extending) else {
            return false;
        };
        let motion = if extending { facing } else { facing.opposite() };
        let read = |chunks: &Self, [x, y, z]: [i32; 3]| chunks.block_state(x, y, z).unwrap_or(air);
        let pushed: Vec<_> = moves
            .push
            .iter()
            .map(|&pos| (pos, read(self, pos)))
            .collect();
        // What nothing comes into is emptied at the end.
        let mut left = pushed.clone();
        let mut broken = Vec::new();
        for &pos in moves.destroy.iter().rev() {
            let state = read(self, pos);
            self.soaked.push((pos, state));
            self.change_block(pos, air, UPDATE_KNOWN_SHAPE | UPDATE_CLIENTS);
            broken.push((pos, state));
        }
        let flags =
            UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS | UPDATE_MOVED_BY_PISTON | UPDATE_INVISIBLE;
        let mut gone = Vec::new();
        for &(from, carried) in pushed.iter().rev() {
            gone.push((from, read(self, from)));
            let to = motion.from(from);
            left.retain(|&(pos, _)| pos != to);
            self.change_block(to, turned(Block::MOVING_PISTON, facing, false), flags);
            self.start_moving(to, carried, facing, extending, false);
        }
        if extending {
            let head = turned(Block::PISTON_HEAD, facing, sticky);
            left.retain(|&(pos, _)| pos != arm);
            self.change_block(arm, turned(Block::MOVING_PISTON, facing, sticky), flags);
            self.start_moving(arm, head, facing, true, true);
        }
        java_order(&mut left);
        for &(pos, _) in &left {
            let flags = UPDATE_MOVED_BY_PISTON | UPDATE_KNOWN_SHAPE | UPDATE_CLIENTS;
            self.change_block(pos, air, flags);
        }
        for &(pos, old) in &left {
            self.tell_diagonals(pos, old, UPDATE_CLIENTS);
            self.tell_shapes(pos, air, UPDATE_CLIENTS);
            self.tell_diagonals(pos, air, UPDATE_CLIENTS);
        }
        for (pos, state) in broken {
            self.signal_removed(pos, state);
            self.tell_diagonals(pos, state, UPDATE_CLIENTS);
            self.update_neighbors(pos, state.block());
        }
        for (pos, state) in gone {
            self.update_neighbors(pos, state.block());
        }
        if extending {
            self.update_neighbors(arm, Block::PISTON_HEAD);
        }
        true
    }

    /// Whether a head has what holds it at `pos`: its piston, or a moving piston of its way.
    pub(crate) fn head_holds(&self, pos: [i32; 3], head: BlockState) -> bool {
        head_holds(self, pos, head)
    }

    /// `neighborChanged` of a head: it passes it on to its piston.
    pub(crate) fn head_changed(&mut self, pos: [i32; 3], head: BlockState, source: Block) {
        if let Some(facing) = facing_of(head).filter(|_| self.head_holds(pos, head)) {
            self.neighbor_changed_at(facing.opposite().from(pos), source);
        }
    }

    /// `affectNeighborsAfterRemoval` of a head: its piston breaks with it.
    pub(crate) fn head_removed(&mut self, pos: [i32; 3], head: BlockState) {
        let Some(facing) = facing_of(head) else {
            return;
        };
        let base = facing.opposite().from(pos);
        let [x, y, z] = base;
        if let Some(state) = self.block_state(x, y, z).filter(|&state| fits(head, state)) {
            self.destroyed.push((base, state));
            self.change_block(base, left_by(state), UPDATE_ALL);
        }
    }
}

/// `canSurvive` of a head.
pub(crate) fn head_holds(
    view: &(impl BlockView + ?Sized),
    pos: [i32; 3],
    head: BlockState,
) -> bool {
    let Some(facing) = facing_of(head) else {
        return false;
    };
    let [x, y, z] = facing.opposite().from(pos);
    view.block_state(x, y, z).is_some_and(|base| {
        fits(head, base) || base.block() == Block::MOVING_PISTON && facing_of(base) == Some(facing)
    })
}
