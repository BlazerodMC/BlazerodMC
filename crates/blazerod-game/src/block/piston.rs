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

/// What a move takes: the blocks which travel, in the order they are kept, and those which break.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Moves {
    pub(crate) push: Vec<[i32; 3]>,
    pub(crate) destroy: Vec<[i32; 3]>,
}

fn sticky_block(state: BlockState) -> bool {
    matches!(state.block(), Block::SLIME_BLOCK | Block::HONEY_BLOCK)
}

/// Whether two blocks side by side hold each other: one of them is sticky, and they are not slime
/// and honey.
fn stick(a: BlockState, b: BlockState) -> bool {
    let apart = matches!(
        (a.block(), b.block()),
        (Block::HONEY_BLOCK, Block::SLIME_BLOCK) | (Block::SLIME_BLOCK, Block::HONEY_BLOCK)
    );
    !apart && (sticky_block(a) || sticky_block(b))
}

// How often a column ran into an earlier one, and how often looking again at the sticky blocks
// it displaced added to the move: a comparison with vanilla which never gets there sees nothing.
#[cfg(test)]
thread_local! {
    pub(crate) static MET: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    pub(crate) static ADDED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// What stands where a column goes on to.
enum Ahead {
    /// Nothing: the column ends freely.
    Air,
    /// A block of an earlier column, at this place in the list.
    Listed(usize),
    /// A block which the column breaks, and ends at.
    Breaks,
    /// One which goes with the column.
    Goes,
}

// What a move takes is found column by column, a column being blocks in line with the motion.
//
// A column starts at a block which may be dragged (not air, movable from the way it was reached,
// neither the piston nor already listed; any other is simply left). It holds, from the back to
// the front: what sticks behind that block, as long as each holds the next, can be moved and is
// not the piston; the block itself; then everything in front, sticky or not, until air or a block
// which breaks, which is listed apart. Anything else in front which cannot move stops the whole
// move, as does a list of more than 12, or a chunk which is not there.
//
// A column goes at the end of the list, unless it runs into a listed block: it then goes just
// before that one, and the sticky blocks up to the last one so displaced are looked at again.
//
// A sticky block drags from its four sides which are across the motion, in the order of the
// directions, each of those it holds starting a column. Every sticky block of the list is looked
// at in the order of the list, which grows meanwhile.
struct Gather<'a> {
    chunks: &'a LoadedChunks,
    piston: [i32; 3],
    motion: Direction,
    moves: Moves,
}

impl Gather<'_> {
    /// The state at `pos`, air above and below the world; `None` in a chunk which is not loaded,
    /// which nothing moves into or out of (vanilla loads it).
    fn state(&self, pos @ [x, y, z]: [i32; 3]) -> Option<BlockState> {
        self.chunks.heights(pos)?;
        let state = self.chunks.block_state(x, y, z);
        Some(state.unwrap_or(Block::AIR.default_state()))
    }

    fn movable(&self, pos: [i32; 3], breaks: bool, from: Direction) -> bool {
        pos != self.piston && self.chunks.pushable(pos, self.motion, breaks, from)
    }

    /// `block`, then what sticks behind it, nearest first.
    fn trail(&self, block: [i32; 3]) -> Option<Vec<[i32; 3]>> {
        let back = self.motion.opposite();
        let mut trail = vec![block];
        let mut last = (block, self.state(block)?);
        // One past the limit is enough to know that there are too many.
        while sticky_block(last.1) && trail.len() <= MAX_PUSH {
            let pos = back.from(last.0);
            let state = self.state(pos)?;
            if state.air() || !stick(last.1, state) || !self.movable(pos, false, back) {
                break;
            }
            trail.push(pos);
            last = (pos, state);
        }
        Some(trail)
    }

    fn ahead(&self, pos: [i32; 3]) -> Option<Ahead> {
        if let Some(at) = self.moves.push.iter().position(|&listed| listed == pos) {
            return Some(Ahead::Listed(at));
        }
        let state = self.state(pos)?;
        if state.air() {
            Some(Ahead::Air)
        } else if !self.movable(pos, true, self.motion) {
            None
        } else if state.push_reaction() == PushReaction::Popped {
            Some(Ahead::Breaks)
        } else {
            Some(Ahead::Goes)
        }
    }

    /// Lists the column of `block`, reached from `from`. `None`: nothing can move.
    fn column(&mut self, block: [i32; 3], from: Direction) -> Option<()> {
        let dragged = !self.state(block)?.air()
            && self.movable(block, false, from)
            && !self.moves.push.contains(&block);
        if !dragged {
            return Some(());
        }
        let mut column = self.trail(block)?;
        column.reverse();
        let mut front = block;
        let met = loop {
            if self.moves.push.len() + column.len() > MAX_PUSH {
                return None;
            }
            front = self.motion.from(front);
            match self.ahead(front)? {
                Ahead::Goes => column.push(front),
                Ahead::Air => break None,
                Ahead::Breaks => {
                    self.moves.destroy.push(front);
                    break None;
                }
                Ahead::Listed(at) => break Some(at),
            }
        };
        let Some(met) = met else {
            self.moves.push.append(&mut column);
            return Some(());
        };
        let displaced = met + column.len();
        self.moves.push.splice(met..met, column);
        #[cfg(test)]
        let before = self.moves.push.len();
        self.spread(displaced)?;
        #[cfg(test)]
        {
            MET.set(MET.get() + 1);
            let added = u32::from(self.moves.push.len() > before);
            ADDED.set(ADDED.get() + added);
        }
        Some(())
    }

    /// The columns which the sticky blocks of the list drag from their sides, up to the one at
    /// `last`.
    fn spread(&mut self, last: usize) -> Option<()> {
        let mut at = 0;
        while at <= last
            && let Some(&pos) = self.moves.push.get(at)
        {
            let state = self.state(pos)?;
            if sticky_block(state) {
                let along = self.motion.axis();
                let across = move |side: &Direction| side.axis() != along;
                for side in Direction::ALL.into_iter().filter(across) {
                    let next = side.from(pos);
                    if stick(self.state(next)?, state) {
                        self.column(next, side)?;
                    }
                }
            }
            at += 1;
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
        let mut gather = Gather {
            chunks: self,
            piston: base,
            motion,
            moves: Moves::default(),
        };
        let state = gather.state(start)?;
        if !self.pushable(start, motion, false, facing) {
            // What breaks is in no way of a piston which pushes it.
            let popped = extending && state.push_reaction() == PushReaction::Popped;
            return popped.then(|| Moves {
                push: Vec::new(),
                destroy: vec![start],
            });
        }
        gather.column(start, motion)?;
        gather.spread(usize::MAX)?;
        Some(gather.moves)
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

    // A move, once what it takes is known, in this order:
    // 1. what breaks drops and gives way to air, the last found first;
    // 2. each travelling block, the last listed first, is replaced one step on by a moving block
    //    which carries it; then the head, for an extension;
    // 3. the cells which nothing came into are emptied, in the order of a Java `HashMap`;
    // 4. those cells tell the shapes around them; then the neighbours are told of what broke, of
    //    what left, and of the head.
    /// Whether the move took place. The order of the writes and of the updates is vanilla's.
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
        // A head which is drawn in goes first: it is in the way of what follows it.
        if !extending && head_there.is_some_and(|state| state.block() == Block::PISTON_HEAD) {
            let flags =
                UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS | UPDATE_KNOWN_SHAPE | UPDATE_INVISIBLE;
            self.change_block(arm, air, flags);
        }
        let Some(moves) = self.resolve(base, facing, extending) else {
            return false;
        };
        let motion = if extending { facing } else { facing.opposite() };
        let travellers: Vec<_> = moves
            .push
            .iter()
            .map(|&pos| (pos, self.state_or_air(pos)))
            .collect();
        let filled: Vec<_> = (moves.push.iter().map(|&pos| motion.from(pos)))
            .chain(extending.then_some(arm))
            .collect();
        let mut vacated: Vec<_> = travellers.clone();
        vacated.retain(|(pos, _)| !filled.contains(pos));
        java_order(&mut vacated);

        let broken = self.break_in_the_way(&moves.destroy);
        let flags =
            UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS | UPDATE_MOVED_BY_PISTON | UPDATE_INVISIBLE;
        let mut left_from = Vec::with_capacity(travellers.len());
        for &(from, carried) in travellers.iter().rev() {
            left_from.push((from, self.state_or_air(from)));
            let to = motion.from(from);
            self.change_block(to, turned(Block::MOVING_PISTON, facing, false), flags);
            self.start_moving(to, carried, facing, extending, false);
        }
        if extending {
            let head = turned(Block::PISTON_HEAD, facing, sticky);
            self.change_block(arm, turned(Block::MOVING_PISTON, facing, sticky), flags);
            self.start_moving(arm, head, facing, true, true);
        }
        self.empty(&vacated);
        for (pos, state) in broken {
            self.signal_removed(pos, state);
            self.tell_diagonals(pos, state, UPDATE_CLIENTS);
            self.update_neighbors(pos, state.block());
        }
        for (pos, state) in left_from {
            self.update_neighbors(pos, state.block());
        }
        if extending {
            self.update_neighbors(arm, Block::PISTON_HEAD);
        }
        true
    }

    fn state_or_air(&self, [x, y, z]: [i32; 3]) -> BlockState {
        let state = self.block_state(x, y, z);
        state.unwrap_or(Block::AIR.default_state())
    }

    /// Breaks what is at `positions`, the last first, and gives what was there.
    fn break_in_the_way(&mut self, positions: &[[i32; 3]]) -> Vec<([i32; 3], BlockState)> {
        let air = Block::AIR.default_state();
        let mut broken = Vec::with_capacity(positions.len());
        for &pos in positions.iter().rev() {
            let state = self.state_or_air(pos);
            self.keep_for_drops(pos, state);
            self.soaked.push((pos, state));
            self.change_block(pos, air, UPDATE_KNOWN_SHAPE | UPDATE_CLIENTS);
            broken.push((pos, state));
        }
        broken
    }

    /// Empties the cells which a move leaves, then tells the shapes around each.
    fn empty(&mut self, cells: &[([i32; 3], BlockState)]) {
        let air = Block::AIR.default_state();
        for &(pos, _) in cells {
            let flags = UPDATE_MOVED_BY_PISTON | UPDATE_KNOWN_SHAPE | UPDATE_CLIENTS;
            self.change_block(pos, air, flags);
        }
        for &(pos, old) in cells {
            self.tell_diagonals(pos, old, UPDATE_CLIENTS);
            self.tell_shapes(pos, air, UPDATE_CLIENTS);
            self.tell_diagonals(pos, air, UPDATE_CLIENTS);
        }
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
