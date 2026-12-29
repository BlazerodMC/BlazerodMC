//! Chorus: how a flower grows its plant, and what holds each (`ChorusFlowerBlock`,
//! `ChorusPlantBlock`).

use blazerod_data::{Block, BlockState, Property, properties};
use blazerod_worldgen::random::RandomSource;

use super::context::{World, has_tag};
use super::family::with;
use super::random::Write;
use super::{Direction, Refusal, connect};
use crate::collision::BlockView;
use crate::world_change::UPDATE_CLIENTS;

#[cfg(test)]
mod tests;

/// The age of a flower which grows no more (`DEAD_AGE`).
const DEAD: u8 = 5;

/// `Direction.Plane.HORIZONTAL`, in the order its random one is drawn from.
const HORIZONTAL: [Direction; 4] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
];

/// The blocks as the writes of a tick leave them.
struct Grown<'a, 'w, V> {
    world: &'a World<'w, V>,
    writes: &'a mut Vec<Write>,
}

impl<V: BlockView> Grown<'_, '_, V> {
    fn state(&self, pos: [i32; 3]) -> Result<BlockState, Refusal> {
        match self.writes.iter().rev().find(|write| write.0 == pos) {
            Some(write) => Ok(write.1),
            None => self.world.state(pos),
        }
    }

    fn empty(&self, pos: [i32; 3]) -> Result<bool, Refusal> {
        Ok(self.state(pos)?.air())
    }

    /// `allNeighborsEmpty`: the four sides but `ignored`.
    fn alone(&self, pos: [i32; 3], ignored: Option<Direction>) -> Result<bool, Refusal> {
        for side in HORIZONTAL {
            if Some(side) != ignored && !self.empty(side.from(pos))? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn flower(&mut self, pos: [i32; 3], flower: BlockState, age: u8) -> Result<(), Refusal> {
        let flower = with(flower, properties::AGE, age)?;
        self.writes.push((pos, flower, UPDATE_CLIENTS));
        Ok(())
    }

    /// The flower at `pos` turns into the plant which carries what it has grown.
    fn stem(&mut self, pos: [i32; 3]) -> Result<(), Refusal> {
        let plant = connected(
            |at| self.state(at),
            pos,
            Block::CHORUS_PLANT.default_state(),
        )?;
        self.writes.push((pos, plant, UPDATE_CLIENTS));
        Ok(())
    }
}

/// A block a chorus flower grows from.
fn is_soil(state: BlockState) -> bool {
    has_tag(state.block(), "minecraft:supports_chorus_flower")
}

/// What the column under a flower lets it do.
struct Stalk {
    /// The flower may climb one block.
    climbs: bool,
    /// The column of plant it ends stands on the soil.
    rooted: bool,
}

impl<V: BlockView> Grown<'_, '_, V> {
    /// The blocks of plant from the one under `pos` downwards, counted up to five, and whether
    /// what ends them is soil.
    fn column(&self, pos: [i32; 3]) -> Result<(i32, bool), Refusal> {
        let [x, y, z] = pos;
        for length in 1..5 {
            let under = self.state([x, y - length - 1, z])?;
            if under.block() != Block::CHORUS_PLANT {
                return Ok((length, is_soil(under)));
            }
        }
        Ok((5, false))
    }

    /// Looks under the flower at `pos`. On the soil or over air it climbs; on plant it climbs
    /// if a draw reaches the length of the column, a single block of it always being enough.
    fn stalk(&self, pos: [i32; 3], random: &mut dyn RandomSource) -> Result<Stalk, Refusal> {
        let below = self.state(Direction::Down.from(pos))?;
        if is_soil(below) || below.block() != Block::CHORUS_PLANT {
            return Ok(Stalk {
                climbs: is_soil(below) || below.air(),
                rooted: false,
            });
        }
        let (length, rooted) = self.column(pos)?;
        let climbs = length < 2 || length <= random.next_int_bounded(if rooted { 5 } else { 4 });
        Ok(Stalk { climbs, rooted })
    }

    /// Puts out up to `tries` flowers of `age` beside `pos`, each on a side drawn anew, where
    /// the cell has nothing under it and nothing around but the flower it comes from. Whether
    /// any came out.
    fn branch(
        &mut self,
        pos: [i32; 3],
        flower: BlockState,
        age: u8,
        tries: i32,
        random: &mut dyn RandomSource,
    ) -> Result<bool, Refusal> {
        let mut any = false;
        for _ in 0..tries {
            let side = HORIZONTAL[random.next_int_bounded(4) as usize];
            let target = side.from(pos);
            if self.empty(target)?
                && self.empty(Direction::Down.from(target))?
                && self.alone(target, Some(side.opposite()))?
            {
                self.flower(target, flower, age)?;
                any = true;
            }
        }
        Ok(any)
    }
}

/// `ChorusFlowerBlock.randomTick`: a flower with room above climbs, or else branches, leaving
/// plant behind; one which can do neither, or is too old to branch, dies.
pub(super) fn grow<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    let mut grown = Grown { world, writes };
    let above = Direction::Up.from(pos);
    let age = state.get(properties::AGE).ok_or(Refusal::Unsupported)?;
    if !world.heights.contains(&above[1]) || !grown.empty(above)? || age >= DEAD {
        return Ok(());
    }
    let stalk = grown.stalk(pos, random)?;
    if stalk.climbs && grown.alone(above, None)? && grown.empty(Direction::Up.from(above))? {
        grown.stem(pos)?;
        return grown.flower(above, state, age);
    }
    if age < 4 {
        let tries = random.next_int_bounded(4) + i32::from(stalk.rooted);
        if grown.branch(pos, state, age + 1, tries, random)? {
            return grown.stem(pos);
        }
    }
    grown.flower(pos, state, DEAD)
}

/// `ChorusPlantBlock.getStateWithConnections`.
pub(super) fn connected(
    at: impl Fn([i32; 3]) -> Result<BlockState, Refusal>,
    pos: [i32; 3],
    plant: BlockState,
) -> Result<BlockState, Refusal> {
    let mut state = plant;
    for side in Direction::ALL {
        let next = at(side.from(pos))?;
        state = with(state, arm(side)?, joins(side, next))?;
    }
    Ok(state)
}

/// The property of the plant for the side `side`.
pub(super) fn arm(side: Direction) -> Result<Property<bool>, Refusal> {
    match side {
        Direction::Down => Ok(properties::DOWN),
        Direction::Up => Ok(properties::UP),
        side => connect::arm(side).ok_or(Refusal::Unsupported),
    }
}

/// Whether the plant reaches towards `next`.
pub(super) fn joins(side: Direction, next: BlockState) -> bool {
    matches!(next.block(), Block::CHORUS_PLANT | Block::CHORUS_FLOWER)
        || side == Direction::Down && has_tag(next.block(), "minecraft:supports_chorus_plant")
}

/// `ChorusFlowerBlock.canSurvive`: on its plant or soil, or in the air beside one plant.
pub(super) fn flower_survives<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
) -> Result<bool, Refusal> {
    let below = world.state(Direction::Down.from(pos))?;
    if below.block() == Block::CHORUS_PLANT
        || has_tag(below.block(), "minecraft:supports_chorus_flower")
    {
        return Ok(true);
    }
    if !below.air() {
        return Ok(false);
    }
    // In the air it hangs from a single plant, with nothing else on its sides.
    let mut around = HORIZONTAL
        .into_iter()
        .map(|side| world.state(side.from(pos)))
        .filter(|beside| !matches!(beside, Ok(state) if state.air()));
    let Some(first) = around.next() else {
        return Ok(false);
    };
    Ok(first?.block() == Block::CHORUS_PLANT && around.next().transpose()?.is_none())
}

/// `ChorusPlantBlock.canSurvive`.
pub(super) fn plant_survives<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
) -> Result<bool, Refusal> {
    let holds = |state: BlockState| {
        state.block() == Block::CHORUS_PLANT
            || has_tag(state.block(), "minecraft:supports_chorus_plant")
    };
    let below = world.state(Direction::Down.from(pos))?;
    let above = world.state(Direction::Up.from(pos))?;
    // The plants beside this one.
    let mut branches = HORIZONTAL.into_iter().filter_map(|side| {
        let beside = side.from(pos);
        match world.state(beside) {
            Ok(state) => (state.block() == Block::CHORUS_PLANT).then_some(Ok(beside)),
            Err(refusal) => Some(Err(refusal)),
        }
    });
    // Closed in above and below, it may have none, and only what is under it holds it.
    if !above.air() && !below.air() {
        return Ok(branches.next().transpose()?.is_none() && holds(below));
    }
    // Otherwise a branch which is itself held holds it too.
    for branch in branches {
        if holds(world.state(Direction::Down.from(branch?))?) {
            return Ok(true);
        }
    }
    Ok(holds(below))
}
