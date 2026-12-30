//! Redstone wire (`RedstoneWireBlock`) with `DefaultRedstoneWireEvaluator`. The experimental
//! evaluator only runs under the `redstone_experiments` feature, which this server does not enable.

use blazerod_data::{Block, BlockState, properties, properties::Side};

use super::{MAX_SIGNAL, best_neighbor_signal};
use crate::block::Direction;
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

/// `Direction.Plane.HORIZONTAL`.
const HORIZONTAL: [Direction; 4] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
];

pub(crate) fn is_wire(state: BlockState) -> bool {
    state.block() == Block::REDSTONE_WIRE
}

/// How wire joins towards one of its four sides, `None` for up and down.
fn side(state: BlockState, towards: Direction) -> Option<Side> {
    state.get(match towards {
        Direction::North => properties::NORTH_SIDE,
        Direction::East => properties::EAST_SIDE,
        Direction::South => properties::SOUTH_SIDE,
        Direction::West => properties::WEST_SIDE,
        Direction::Down | Direction::Up => return None,
    })
}

fn with_side(state: BlockState, towards: Direction, joined: Side) -> BlockState {
    let property = match towards {
        Direction::North => properties::NORTH_SIDE,
        Direction::East => properties::EAST_SIDE,
        Direction::South => properties::SOUTH_SIDE,
        Direction::West => properties::WEST_SIDE,
        Direction::Down | Direction::Up => return state,
    };
    state.set(property, joined).unwrap_or(state)
}

fn joined(state: BlockState, towards: Direction) -> bool {
    side(state, towards).is_some_and(|side| side != Side::None)
}

fn is_cross(state: BlockState) -> bool {
    HORIZONTAL.iter().all(|&towards| joined(state, towards))
}

fn is_dot(state: BlockState) -> bool {
    !HORIZONTAL.iter().any(|&towards| joined(state, towards))
}

/// Wire with these four sides and the power of `of`.
fn sides(of: BlockState, all: Side) -> BlockState {
    let base = Block::REDSTONE_WIRE.default_state();
    let power = of.get(properties::POWER).unwrap_or(0);
    let base = base.set(properties::POWER, power).unwrap_or(base);
    HORIZONTAL
        .into_iter()
        .fold(base, |state, towards| with_side(state, towards, all))
}

fn state_at(view: &impl BlockView, [x, y, z]: [i32; 3]) -> BlockState {
    let there = view.block_state(x, y, z);
    there.unwrap_or_else(|| Block::AIR.default_state())
}

fn sturdy(view: &impl BlockView, at: [i32; 3], state: BlockState, face: Direction) -> bool {
    // The full support of a face, which no offset moves.
    view.sturdy_faces(at, state) & (1 << (face as u32 * 3)) != 0
}

/// `canSurviveOn`: what wire stands on.
pub(crate) fn holds_wire(view: &impl BlockView, at: [i32; 3], below: BlockState) -> bool {
    sturdy(view, at, below, Direction::Up) || below.block() == Block::HOPPER
}

/// `shouldRedstoneWireConnectTo`: `from` is the way the wire looks at `state`, `None` for one
/// reached up or down a step.
fn connects_to(state: BlockState, from: Option<Direction>) -> bool {
    let facing = || state.get(properties::FACING).map(Direction::of);
    match state.block().class() {
        "RedstoneWireBlock" => true,
        "RepeaterBlock" => {
            from.is_some() && facing().map(Direction::axis) == from.map(Direction::axis)
        }
        "ObserverBlock" => from.is_some() && facing() == from,
        _ => state.signal_source() && from.is_some(),
    }
}

/// `getConnectingSide`.
fn connecting_side(view: &impl BlockView, pos: [i32; 3], towards: Direction) -> Side {
    let beside = towards.from(pos);
    let state = state_at(view, beside);
    let open_above = !state_at(view, Direction::Up.from(pos)).redstone_conductor();
    let steps = state.block().shape_update() == "TrapDoorBlock" || holds_wire(view, beside, state);
    if open_above && steps && connects_to(state_at(view, Direction::Up.from(beside)), None) {
        return match sturdy(view, beside, state, towards.opposite()) {
            true => Side::Up,
            false => Side::Side,
        };
    }
    let below = || connects_to(state_at(view, Direction::Down.from(beside)), None);
    if !connects_to(state, Some(towards)) && (state.redstone_conductor() || !below()) {
        Side::None
    } else {
        Side::Side
    }
}

/// `getConnectionState`: how `state` joins at `pos`, two arms going on where only the others do.
pub(crate) fn connections(view: &impl BlockView, pos: [i32; 3], state: BlockState) -> BlockState {
    let was_dot = is_dot(state);
    let mut joins = sides(state, Side::None);
    for towards in HORIZONTAL {
        joins = with_side(joins, towards, connecting_side(view, pos, towards));
    }
    if was_dot && is_dot(joins) {
        return joins;
    }
    use Direction::{East, North, South, West};
    let [north, east, south, west] = HORIZONTAL.map(|towards| joined(joins, towards));
    for (towards, lone) in [
        (West, !west && !north && !south),
        (East, !east && !north && !south),
        (North, !north && !east && !west),
        (South, !south && !east && !west),
    ] {
        if lone {
            joins = with_side(joins, towards, Side::Side);
        }
    }
    joins
}

/// The state of wire as it is placed: a cross, shortened by what is around.
pub(crate) fn placed(view: &impl BlockView, pos: [i32; 3]) -> BlockState {
    let cross = sides(Block::REDSTONE_WIRE.default_state(), Side::Side);
    connections(view, pos, cross)
}

/// `updateShape`.
pub(crate) fn shape(
    view: &impl BlockView,
    pos: [i32; 3],
    state: BlockState,
    towards: Direction,
    next: BlockState,
) -> BlockState {
    match towards {
        Direction::Down if holds_wire(view, Direction::Down.from(pos), next) => state,
        Direction::Down => Block::AIR.default_state(),
        Direction::Up => connections(view, pos, state),
        _ => {
            let new = connecting_side(view, pos, towards);
            if (new != Side::None) == joined(state, towards) && !is_cross(state) {
                with_side(state, towards, new)
            } else {
                let cross = sides(state, Side::Side);
                connections(view, pos, with_side(cross, towards, new))
            }
        }
    }
}

/// `getSignal` of wire, which is its direct one too: the block it is on and those it points at.
pub(super) fn signal(
    view: &impl BlockView,
    pos: [i32; 3],
    state: BlockState,
    towards: Direction,
) -> u8 {
    let power = state.get(properties::POWER).unwrap_or(0);
    let gives = match towards {
        Direction::Down => false,
        Direction::Up => true,
        _ => power > 0 && joined(connections(view, pos, state), towards.opposite()),
    };
    if gives { power } else { 0 }
}

/// The power of the wire a step away which comes to `pos`, one less.
fn incoming(view: &impl BlockView, pos: [i32; 3]) -> u8 {
    let power = |at| {
        let state = state_at(view, at);
        let wire = state.get(properties::POWER).filter(|_| is_wire(state));
        wire.unwrap_or(0)
    };
    let covered = state_at(view, Direction::Up.from(pos)).redstone_conductor();
    let mut best = 0;
    for towards in HORIZONTAL {
        let beside = towards.from(pos);
        best = best.max(power(beside));
        let conductor = state_at(view, beside).redstone_conductor();
        if conductor && !covered {
            best = best.max(power(Direction::Up.from(beside)));
        } else if !conductor {
            best = best.max(power(Direction::Down.from(beside)));
        }
    }
    best.saturating_sub(1)
}

/// The place of `pos` in the table of a `HashSet` of Java of sixteen buckets.
fn java_bucket([x, y, z]: [i32; 3]) -> u32 {
    let hash = y
        .wrapping_add(z.wrapping_mul(31))
        .wrapping_mul(31)
        .wrapping_add(x) as u32;
    (hash ^ (hash >> 16)) & 15
}

impl LoadedChunks {
    /// `DefaultRedstoneWireEvaluator.updatePowerStrength` for the wire `state` at `pos`.
    pub(crate) fn update_wire(&mut self, pos: [i32; 3], state: BlockState) {
        // Wire gives nothing while wire asks what powers it.
        let block = best_neighbor_signal(self, pos, false);
        let target = match block {
            MAX_SIGNAL => block,
            _ => block.max(incoming(self, pos)),
        };
        if state.get(properties::POWER) == Some(target) {
            return;
        }
        let [x, y, z] = pos;
        if self.block_state(x, y, z) == Some(state)
            && let Some(new) = state.set(properties::POWER, target)
        {
            self.change_block(pos, new, UPDATE_CLIENTS);
        }
        // Vanilla goes through a `HashSet` of these, in the order of its buckets: contraptions
        // see it.
        let mut around = [pos; 7];
        for (slot, towards) in around.iter_mut().skip(1).zip(Direction::ALL) {
            *slot = towards.from(pos);
        }
        around.sort_by_key(|&at| java_bucket(at));
        for at in around {
            self.update_neighbors(at, Block::REDSTONE_WIRE);
        }
    }

    /// `neighborChanged`.
    pub(super) fn wire_changed(&mut self, pos: [i32; 3], state: BlockState) {
        let below = Direction::Down.from(pos);
        if holds_wire(self, below, state_at(self, below)) {
            self.update_wire(pos, state);
        } else {
            self.soaked.push((pos, state));
            self.change_block(pos, Block::AIR.default_state(), UPDATE_ALL);
        }
    }

    /// `onPlace`.
    pub(super) fn wire_placed(&mut self, pos: [i32; 3], state: BlockState) {
        self.update_wire(pos, state);
        for towards in [Direction::Up, Direction::Down] {
            self.update_neighbors(towards.from(pos), Block::REDSTONE_WIRE);
        }
        self.update_wires_around(pos);
    }

    /// `affectNeighborsAfterRemoval`.
    pub(super) fn wire_removed(&mut self, pos: [i32; 3], old: BlockState) {
        for towards in Direction::ALL {
            self.update_neighbors(towards.from(pos), Block::REDSTONE_WIRE);
        }
        self.update_wire(pos, old);
        self.update_wires_around(pos);
    }

    /// `updateNeighborsOfNeighboringWires`: the wires beside, then those a step up or down.
    fn update_wires_around(&mut self, pos: [i32; 3]) {
        for towards in HORIZONTAL {
            self.wire_corner(towards.from(pos));
        }
        for towards in HORIZONTAL {
            let beside = towards.from(pos);
            let step = match state_at(self, beside).redstone_conductor() {
                true => Direction::Up,
                false => Direction::Down,
            };
            self.wire_corner(step.from(beside));
        }
    }

    /// `checkCornerChangeAt`.
    fn wire_corner(&mut self, pos: [i32; 3]) {
        if is_wire(state_at(self, pos)) {
            self.update_neighbors(pos, Block::REDSTONE_WIRE);
            for towards in Direction::ALL {
                self.update_neighbors(towards.from(pos), Block::REDSTONE_WIRE);
            }
        }
    }

    /// `updateIndirectNeighbourShapes`: the wires up or down a step from where `state`, written
    /// at `pos`, points.
    pub(crate) fn update_diagonal_wires(
        &mut self,
        pos: [i32; 3],
        state: BlockState,
        flags: u16,
        limit: u16,
    ) {
        if !is_wire(state) {
            return;
        }
        for towards in HORIZONTAL {
            let beside = towards.from(pos);
            if !joined(state, towards) || is_wire(state_at(self, beside)) {
                continue;
            }
            for step in [Direction::Down, Direction::Up] {
                let diagonal = step.from(beside);
                if is_wire(state_at(self, diagonal)) {
                    let back = towards.opposite();
                    let next = state_at(self, back.from(diagonal));
                    self.update_shape_at(diagonal, back, next, flags, limit);
                }
            }
        }
    }

    /// `useWithoutItem`: wire joined to nothing turns into a cross and back. Whether it did.
    pub(crate) fn toggle_wire(&mut self, pos: [i32; 3]) -> bool {
        let state = state_at(self, pos);
        if !is_wire(state) || !(is_cross(state) || is_dot(state)) {
            return false;
        }
        let other = match is_cross(state) {
            true => sides(state, Side::None),
            false => sides(state, Side::Side),
        };
        let new = connections(self, pos, other);
        if new == state {
            return false;
        }
        self.change_block(pos, new, UPDATE_ALL);
        // `updatesOnShapeChange`: what a conductor beside passes on has changed.
        for towards in HORIZONTAL {
            let beside = towards.from(pos);
            if joined(state, towards) != joined(new, towards)
                && state_at(self, beside).redstone_conductor()
            {
                self.update_neighbors_except(beside, Block::REDSTONE_WIRE, towards.opposite());
            }
        }
        true
    }
}
