//! Rails: which way they run, how they join, and the powered ones (`BaseRailBlock`,
//! `RailState`). There are no minecarts yet: nothing presses a detector rail.

use blazerod_data::{Block, BlockState, properties};

use super::redstone::{MAX_SIGNAL, has_neighbor_signal, holds_diode};
use super::{Direction, Refusal};
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::UPDATE_ALL;

/// How many rails away a powered rail can be from what powers the first one.
const POWER_REACH: u32 = 8;

/// `RailShape`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Shape {
    NorthSouth,
    EastWest,
    AscendingEast,
    AscendingWest,
    AscendingNorth,
    AscendingSouth,
    SouthEast,
    SouthWest,
    NorthWest,
    NorthEast,
}

const SHAPES: [(Shape, &str); 10] = [
    (Shape::NorthSouth, "north_south"),
    (Shape::EastWest, "east_west"),
    (Shape::AscendingEast, "ascending_east"),
    (Shape::AscendingWest, "ascending_west"),
    (Shape::AscendingNorth, "ascending_north"),
    (Shape::AscendingSouth, "ascending_south"),
    (Shape::SouthEast, "south_east"),
    (Shape::SouthWest, "south_west"),
    (Shape::NorthWest, "north_west"),
    (Shape::NorthEast, "north_east"),
];

impl Shape {
    fn of(state: BlockState) -> Option<Self> {
        let (_, value) = state.properties().find(|property| property.0 == "shape")?;
        SHAPES.iter().find(|shape| shape.1 == value).map(|s| s.0)
    }

    fn written(self, state: BlockState) -> Option<BlockState> {
        let (_, name) = SHAPES.iter().find(|shape| shape.0 == self)?;
        state.with_property("shape", name)
    }

    /// The side it climbs to.
    fn climbs(self) -> Option<Direction> {
        match self {
            Self::AscendingEast => Some(Direction::East),
            Self::AscendingWest => Some(Direction::West),
            Self::AscendingNorth => Some(Direction::North),
            Self::AscendingSouth => Some(Direction::South),
            _ => None,
        }
    }

    /// The two sides it runs to.
    fn sides(self) -> [Direction; 2] {
        use Direction::{East, North, South, West};
        match self {
            Self::NorthSouth | Self::AscendingNorth | Self::AscendingSouth => [North, South],
            Self::EastWest | Self::AscendingEast | Self::AscendingWest => [West, East],
            Self::SouthEast => [East, South],
            Self::SouthWest => [West, South],
            Self::NorthWest => [West, North],
            Self::NorthEast => [East, North],
        }
    }

    /// Where it leads from `pos`: one up on the side it climbs to.
    fn ends(self, pos: [i32; 3]) -> [[i32; 3]; 2] {
        self.sides().map(|side| {
            let [x, y, z] = side.from(pos);
            [x, y + i32::from(self.climbs() == Some(side)), z]
        })
    }
}

pub(crate) fn is_rail(state: BlockState) -> bool {
    matches!(
        state.block().class(),
        "RailBlock" | "PoweredRailBlock" | "DetectorRailBlock"
    )
}

/// A rail as a hand puts it down, facing `towards`: it takes its shape once there.
pub(super) fn placed(base: BlockState, towards: Direction) -> Result<BlockState, Refusal> {
    let shape = match towards {
        Direction::East | Direction::West => Shape::EastWest,
        _ => Shape::NorthSouth,
    };
    shape.written(base).ok_or(Refusal::Unsupported)
}

/// What a detector rail gives, `None` for another block.
pub(crate) fn signal(state: BlockState) -> Option<u8> {
    let detector = state.block().class() == "DetectorRailBlock";
    let pressed = detector && state.get(properties::POWERED)?;
    detector.then_some(if pressed { MAX_SIGNAL } else { 0 })
}

/// Only a plain rail turns (`isStraight`).
fn straight(state: BlockState) -> bool {
    state.block().class() != "RailBlock"
}

/// A rail and where it leads (`RailState`).
struct Rail {
    pos: [i32; 3],
    state: BlockState,
    ends: Vec<[i32; 3]>,
}

impl Rail {
    fn new(pos: [i32; 3], state: BlockState) -> Option<Self> {
        let ends = Shape::of(state)?.ends(pos).to_vec();
        Some(Self { pos, state, ends })
    }

    /// Whether it leads to the column of `pos`, at any height.
    fn leads_to(&self, pos: [i32; 3]) -> bool {
        self.ends
            .iter()
            .any(|end| end[0] == pos[0] && end[2] == pos[2])
    }

    /// Whether it leads to `other`, or has an end free for it.
    fn can_join(&self, other: &Self) -> bool {
        self.leads_to(other.pos) || self.ends.len() != 2
    }
}

impl LoadedChunks {
    fn state_of(&self, [x, y, z]: [i32; 3]) -> Option<BlockState> {
        self.block_state(x, y, z)
    }

    fn rail_here(&self, pos: [i32; 3]) -> bool {
        self.state_of(pos).is_some_and(is_rail)
    }

    /// The rail of the column of `pos`: there, above it or below it.
    fn rail_near(&self, pos: [i32; 3]) -> Option<Rail> {
        let above = Direction::Up.from(pos);
        let below = Direction::Down.from(pos);
        [pos, above, below].into_iter().find_map(|at| {
            let state = self.state_of(at).filter(|&state| is_rail(state))?;
            Rail::new(at, state)
        })
    }

    /// Keeps of the ends of `rail` those where a rail leads back.
    fn drop_loose_ends(&self, rail: &mut Rail) {
        let back = |end: &[i32; 3]| {
            let other = self.rail_near(*end)?;
            other.leads_to(rail.pos).then_some(other.pos)
        };
        rail.ends = rail.ends.iter().filter_map(back).collect();
    }

    /// The `shape` of a flat rail at `pos`, climbing if a rail is one up at one of its ends.
    fn climbing(&self, pos: [i32; 3], shape: Shape) -> Shape {
        // The second of each pair wins.
        let slopes = match shape {
            Shape::NorthSouth => [Shape::AscendingNorth, Shape::AscendingSouth],
            Shape::EastWest => [Shape::AscendingEast, Shape::AscendingWest],
            _ => return shape,
        };
        let up = |slope: &Shape| {
            let side = slope.climbs()?;
            self.rail_here(Direction::Up.from(side.from(pos)))
                .then_some(*slope)
        };
        slopes.iter().rev().find_map(up).unwrap_or(shape)
    }

    /// Turns `rail` towards `other`, which has just turned to it (`connectTo`).
    fn join(&mut self, mut rail: Rail, other: [i32; 3]) {
        rail.ends.push(other);
        let [north, south, west, east] = sides_of(rail.pos).map(|side| rail.leads_to(side));
        let mut shape = None;
        if north || south {
            shape = Some(Shape::NorthSouth);
        }
        if west || east {
            shape = Some(Shape::EastWest);
        }
        if !straight(rail.state) {
            shape = only_curve([north, south, west, east]).or(shape);
        }
        let shape = self.climbing(rail.pos, shape.unwrap_or(Shape::NorthSouth));
        if let Some(state) = shape.written(rail.state) {
            self.change_block(rail.pos, state, UPDATE_ALL);
        }
    }

    /// Gives the rail `state` at `pos` its shape from the rails around, then turns them to it
    /// (`RailState.place`). The state written.
    fn settle_rail(&mut self, pos: [i32; 3], state: BlockState, first: bool) -> BlockState {
        let (Some(mut rail), Some(current)) = (Rail::new(pos, state), Shape::of(state)) else {
            return state;
        };
        let joins = sides_of(pos).map(|side| {
            self.rail_near(side).is_some_and(|mut other| {
                self.drop_loose_ends(&mut other);
                other.can_join(&rail)
            })
        });
        let powered = has_neighbor_signal(self, pos);
        let shape = chosen(joins, straight(state), powered, current);
        let shape = shape.map_or(current, |shape| self.climbing(pos, shape));
        rail.ends = shape.ends(pos).to_vec();
        rail.state = shape.written(state).unwrap_or(state);
        if first || self.state_of(pos) != Some(rail.state) {
            self.change_block(pos, rail.state, UPDATE_ALL);
            for end in rail.ends.clone() {
                let Some(mut other) = self.rail_near(end) else {
                    continue;
                };
                self.drop_loose_ends(&mut other);
                if other.can_join(&rail) {
                    self.join(other, pos);
                }
            }
        }
        rail.state
    }

    /// `onPlace` of a rail which has taken the place of another block.
    pub(crate) fn rail_placed(&mut self, pos: [i32; 3], state: BlockState) {
        let state = self.settle_rail(pos, state, true);
        match state.block().class() {
            "PoweredRailBlock" => self.neighbor_changed_at(pos, state.block()),
            "DetectorRailBlock" => {
                self.neighbor_changed_at(pos, state.block());
                self.release_detector(pos);
            }
            _ => {}
        }
    }

    /// `neighborChanged` of the rail `state` at `pos`, told by `source`: it falls without its
    /// support, turns at a junction or takes the power.
    pub(crate) fn rail_changed(&mut self, pos: [i32; 3], state: BlockState, source: Block) {
        let Some(shape) = Shape::of(state) else {
            return;
        };
        if !self.rigid(Direction::Down.from(pos))
            || shape
                .climbs()
                .is_some_and(|side| !self.rigid(side.from(pos)))
        {
            self.soaked.push((pos, state));
            self.change_block(pos, crate::fluid::left_by(state), UPDATE_ALL);
            return;
        }
        match state.block().class() {
            // Told by a source of signal where three rails meet.
            "RailBlock" => {
                let rails = |side| {
                    let above = Direction::Up.from(side);
                    let below = Direction::Down.from(side);
                    [side, above, below]
                        .into_iter()
                        .any(|at| self.rail_here(at))
                };
                let near = sides_of(pos).into_iter().filter(|&side| rails(side));
                if source.default_state().signal_source() && near.count() == 3 {
                    self.settle_rail(pos, state, false);
                }
            }
            "PoweredRailBlock" => self.power_rail(pos, state, shape),
            _ => {}
        }
    }

    /// Whether the block at `pos` has a rigid top face.
    fn rigid(&self, pos: [i32; 3]) -> bool {
        self.state_of(pos)
            .is_some_and(|state| holds_diode(self, pos, state))
    }

    fn power_rail(&mut self, pos: [i32; 3], state: BlockState, shape: Shape) {
        let powered = has_neighbor_signal(self, pos)
            || self.powered_along(pos, state, true, 0)
            || self.powered_along(pos, state, false, 0);
        if state.get(properties::POWERED) == Some(powered) {
            return;
        }
        if let Some(next) = state.set(properties::POWERED, powered) {
            self.change_block(pos, next, UPDATE_ALL);
            self.update_neighbors(Direction::Down.from(pos), state.block());
            if shape.climbs().is_some() {
                self.update_neighbors(Direction::Up.from(pos), state.block());
            }
        }
    }

    /// Whether power comes to the powered rail `state` at `pos` along the line, one way or
    /// the other (`findPoweredRailSignal`).
    fn powered_along(&self, pos: [i32; 3], state: BlockState, forward: bool, depth: u32) -> bool {
        if depth >= POWER_REACH {
            return false;
        }
        let Some(shape) = Shape::of(state) else {
            return false;
        };
        // `forward` goes south along `z`, west along `x`.
        let [first, second] = shape.sides();
        let side = match first {
            Direction::North if forward => second,
            Direction::North => first,
            _ if forward => first,
            _ => second,
        };
        let [x, y, z] = side.from(pos);
        let climbs = shape.climbs() == Some(side);
        let y = y + i32::from(climbs);
        let along = match shape {
            Shape::NorthSouth | Shape::AscendingNorth | Shape::AscendingSouth => Shape::NorthSouth,
            _ => Shape::EastWest,
        };
        let found = |at| self.powered_rail_at(at, state, along, forward, depth);
        found([x, y, z]) || !climbs && found([x, y - 1, z])
    }

    /// `isSameRailWithPower`.
    fn powered_rail_at(
        &self,
        pos: [i32; 3],
        first: BlockState,
        along: Shape,
        forward: bool,
        depth: u32,
    ) -> bool {
        let Some(state) = self.state_of(pos) else {
            return false;
        };
        let across = Shape::of(state).is_none_or(|shape| shape.sides() != along.sides());
        if state.block() != first.block() || across || state.get(properties::POWERED) != Some(true)
        {
            return false;
        }
        has_neighbor_signal(self, pos) || self.powered_along(pos, state, forward, depth + 1)
    }

    /// `checkPressed` with no minecart to find: a detector rail left powered lets go.
    pub(crate) fn release_detector(&mut self, pos: [i32; 3]) {
        let Some(state) = self.state_of(pos) else {
            return;
        };
        if state.block().class() != "DetectorRailBlock"
            || state.get(properties::POWERED) != Some(true)
            || !self.rigid(Direction::Down.from(pos))
        {
            return;
        }
        let (Some(next), Some(shape)) = (state.set(properties::POWERED, false), Shape::of(state))
        else {
            return;
        };
        self.change_block(pos, next, UPDATE_ALL);
        for end in shape.ends(pos) {
            if let Some(there) = self.state_of(end) {
                self.neighbor_changed_at(end, there.block());
            }
        }
        self.update_neighbors(pos, state.block());
        self.update_neighbors(Direction::Down.from(pos), state.block());
    }

    /// `affectNeighborsAfterRemoval` of the rail `old`.
    pub(crate) fn rail_removed(&mut self, pos: [i32; 3], old: BlockState) {
        if Shape::of(old).is_some_and(|shape| shape.climbs().is_some()) {
            self.update_neighbors(Direction::Up.from(pos), old.block());
        }
        if straight(old) {
            self.update_neighbors(pos, old.block());
            self.update_neighbors(Direction::Down.from(pos), old.block());
        }
    }
}

/// North, south, west and east of `pos`.
fn sides_of(pos: [i32; 3]) -> [[i32; 3]; 4] {
    use Direction::{East, North, South, West};
    [North, South, West, East].map(|side| side.from(pos))
}

/// The curve between two sides when the two others lead nowhere.
fn only_curve([north, south, west, east]: [bool; 4]) -> Option<Shape> {
    match (north, south, west, east) {
        (false, true, false, true) => Some(Shape::SouthEast),
        (false, true, true, false) => Some(Shape::SouthWest),
        (true, false, true, false) => Some(Shape::NorthWest),
        (true, false, false, true) => Some(Shape::NorthEast),
        _ => None,
    }
}

/// The flat shape of a rail which can join those sides (north, south, west, east), `None`
/// when none does. Between two curves, power picks.
fn chosen(joins: [bool; 4], straight: bool, powered: bool, current: Shape) -> Option<Shape> {
    let [north, south, west, east] = joins;
    match (north || south, west || east) {
        (false, false) => return None,
        (true, false) => return Some(Shape::NorthSouth),
        (false, true) => return Some(Shape::EastWest),
        (true, true) => {}
    }
    if straight {
        return Some(current);
    }
    // With three or four sides, the first of this list which joins when powered, else the last.
    let mut curves = [
        (north && west, Shape::NorthWest),
        (north && east, Shape::NorthEast),
        (south && west, Shape::SouthWest),
        (south && east, Shape::SouthEast),
    ]
    .into_iter()
    .filter_map(|(joined, shape)| joined.then_some(shape));
    let among = if powered {
        curves.next()
    } else {
        curves.next_back()
    };
    only_curve(joins).or(among)
}

#[cfg(test)]
mod tests;
