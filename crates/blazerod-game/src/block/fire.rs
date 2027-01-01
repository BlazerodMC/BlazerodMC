//! Fire and soul fire (`FireBlock`, `SoulFireBlock`, `BaseFireBlock`): which of the two stands
//! somewhere and on what, and the tick which ages a fire, puts it out, burns what is around and
//! spreads it.

use std::ops::RangeInclusive;

use blazerod_data::{Block, BlockState, properties};
use blazerod_worldgen::random::RandomSource;

use super::context::{FULL, World, has_tag};
use super::{Direction, Refusal};
use crate::collision::BlockView;
use crate::fluid::left_by;
use crate::world_change::UPDATE_ALL;

/// Vanilla's `UPDATE_NONE`: only the age changes, which clients do not see.
const UNSEEN: u16 = 260;
const MAX_AGE: u8 = 15;
/// The chances, out of 300 on a side and 250 above and below, of consuming a neighbour.
const BURN_OUT: [(Direction, i32); 6] = [
    (Direction::East, 300),
    (Direction::West, 300),
    (Direction::Down, 250),
    (Direction::Up, 250),
    (Direction::North, 300),
    (Direction::South, 300),
];

/// Where a fire burns: it reads blocks as they are written.
pub(crate) trait FireWorld: BlockView {
    fn set(&mut self, pos: [i32; 3], state: BlockState, flags: u16);
    /// `Level.isRainingAt`.
    fn raining_at(&self, pos: [i32; 3]) -> bool;
    /// A block tick of the fire at `pos`.
    fn schedule(&mut self, pos: [i32; 3], delay: i32);
    /// Fire on bedrock does not go out (`infiniburn` of the End; those of the Overworld and of
    /// the Nether are the same blocks).
    fn bedrock_burns(&self) -> bool {
        false
    }
    /// The TNT which fire has eaten at `pos` is lit.
    fn prime(&mut self, _pos: [i32; 3]) {}
}

/// What the world around a fire says.
#[derive(Debug, Clone)]
pub(crate) struct Surroundings {
    pub heights: RangeInclusive<i32>,
    /// The difficulty, from 0 for peaceful to 3 for hard.
    pub difficulty: i32,
    /// `increased_fire_burnout`, of the biome of the fire.
    pub damp: bool,
}

fn odds(state: BlockState) -> (i32, i32) {
    if state.get(properties::WATERLOGGED) == Some(true) {
        return (0, 0);
    }
    let (ignite, burn) = state.block().flammability();
    (ignite.into(), burn.into())
}

fn burns(state: BlockState) -> bool {
    odds(state).0 > 0
}

fn flammable_beside<V: BlockView>(world: &World<V>, pos: [i32; 3]) -> Result<bool, Refusal> {
    for side in Direction::ALL {
        if burns(world.state(side.from(pos))?) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn floor<V: BlockView>(world: &World<V>, pos: [i32; 3]) -> Result<bool, Refusal> {
    let below = Direction::Down.from(pos);
    Ok(world.sturdy(world.state(below)?, below, Direction::Up, FULL))
}

/// `canSurvive` of fire and of soul fire.
pub(super) fn survives<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<bool, Refusal> {
    if state.block() == Block::SOUL_FIRE {
        let below = world.state(Direction::Down.from(pos))?;
        return Ok(has_tag(below.block(), "minecraft:soul_fire_base_blocks"));
    }
    Ok(floor(world, pos)? || flammable_beside(world, pos)?)
}

/// `BaseFireBlock.getState`: the fire which would stand at `pos`, leaning on what burns beside
/// it when nothing below holds it.
pub(super) fn state_at<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
) -> Result<BlockState, Refusal> {
    let below = world.state(Direction::Down.from(pos))?;
    if has_tag(below.block(), "minecraft:soul_fire_base_blocks") {
        return Ok(Block::SOUL_FIRE.default_state());
    }
    let mut fire = Block::FIRE.default_state();
    if burns(below) || floor(world, pos)? {
        return Ok(fire);
    }
    let faces = [
        (Direction::Up, properties::UP),
        (Direction::North, properties::NORTH),
        (Direction::South, properties::SOUTH),
        (Direction::West, properties::WEST),
        (Direction::East, properties::EAST),
    ];
    for (side, face) in faces {
        let on = burns(world.state(side.from(pos))?);
        fire = fire.set(face, on).ok_or(Refusal::Unsupported)?;
    }
    Ok(fire)
}

fn aged<V: BlockView>(world: &World<V>, pos: [i32; 3], age: u8) -> Result<BlockState, Refusal> {
    let fire = state_at(world, pos)?;
    Ok(fire.set(properties::AGE, age).unwrap_or(fire))
}

/// `updateShape`.
pub(super) fn shape<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<BlockState, Refusal> {
    if !survives(world, pos, state)? {
        return Ok(Block::AIR.default_state());
    }
    match state.get(properties::AGE) {
        Some(age) => aged(world, pos, age),
        None => Ok(state),
    }
}

/// `getFireTickDelay`.
fn delay(random: &mut dyn RandomSource) -> i32 {
    30 + random.next_int_bounded(10)
}

/// `setBlock`, then the `onPlace` of a fire: it goes where it cannot hold, and asks for a tick.
pub(crate) fn place<W: FireWorld>(
    world: &mut W,
    heights: RangeInclusive<i32>,
    pos: [i32; 3],
    state: BlockState,
    flags: u16,
    random: &mut dyn RandomSource,
) {
    if !heights.contains(&pos[1]) {
        return;
    }
    let before = world.block_state(pos[0], pos[1], pos[2]);
    world.set(pos, state, flags);
    let block = state.block();
    if !matches!(block, Block::FIRE | Block::SOUL_FIRE) {
        return;
    }
    let view = World {
        view: &*world,
        heights,
    };
    let new_here = before.is_none_or(|before| before.block() != block);
    // A fire which lit a portal is gone already.
    let stands = view.view.block_state(pos[0], pos[1], pos[2]) == Some(state);
    if new_here && stands && survives(&view, pos, state) == Ok(false) {
        world.set(pos, left_by(state), UPDATE_ALL);
    }
    if block == Block::FIRE {
        let delay = delay(random);
        world.schedule(pos, delay);
    }
}

/// `removeBlock`: the block goes, what fluid it held stays.
fn remove<W: FireWorld>(world: &mut W, [x, y, z]: [i32; 3]) {
    if let Some(there) = world.block_state(x, y, z) {
        world.set([x, y, z], left_by(there), UPDATE_ALL);
    }
}

/// `isNearRain`: rain on the block or on one of the four beside it.
fn near_rain<W: FireWorld>(world: &W, [x, y, z]: [i32; 3]) -> bool {
    let cells = [
        [x, y, z],
        [x - 1, y, z],
        [x + 1, y, z],
        [x, y, z - 1],
        [x, y, z + 1],
    ];
    cells.into_iter().any(|at| world.raining_at(at))
}

/// `FireBlock.tick`, where fire may spread. It stops at a chunk which is not loaded.
pub(crate) fn tick<W: FireWorld>(
    world: &mut W,
    around: &Surroundings,
    pos: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
) {
    let _ = run(world, around, pos, state, random);
}

fn run<W: FireWorld>(
    world: &mut W,
    around: &Surroundings,
    pos: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
) -> Result<(), Refusal> {
    let view = World {
        view: &*world,
        heights: around.heights.clone(),
    };
    // A fire which cannot hold goes, and its tick still runs to the end.
    if !survives(&view, pos, state)? {
        remove(world, pos);
    }
    let blaze = Blaze {
        around,
        pos,
        age: state.get(properties::AGE).ok_or(Refusal::Unsupported)?,
    };
    let under = blaze.view(world).state(Direction::Down.from(pos))?;
    let eternal = has_tag(under.block(), "minecraft:infiniburn_overworld")
        || world.bedrock_burns() && under.block() == Block::BEDROCK;
    if !eternal && blaze.doused(world, random) {
        remove(world, pos);
        return Ok(());
    }
    blaze.grow_older(world, state, random)?;
    if !eternal {
        match blaze.fate(world, random)? {
            Fate::Out => {
                remove(world, pos);
                return Ok(());
            }
            Fate::Stays => return Ok(()),
            Fate::Spreads => {}
        }
    }
    blaze.consume(world, random)?;
    blaze.spread(world, random)
}

/// What the fuel around makes of a fire which does not burn for ever.
enum Fate {
    Out,
    /// It burns where it is and goes nowhere.
    Stays,
    Spreads,
}

/// A fire in the middle of its tick: where it is, and how old it was when the tick began.
struct Blaze<'a> {
    around: &'a Surroundings,
    pos: [i32; 3],
    age: u8,
}

/// The places a fire may jump to, with the bound of the draw of each: three by three, from
/// one below to four above, harder the higher up.
fn jumps([x, y, z]: [i32; 3]) -> impl Iterator<Item = ([i32; 3], i32)> {
    let column = |dx, dz| (-1..=4).map(move |dy| [dx, dy, dz]);
    (-1..=1)
        .flat_map(move |dx| (-1..=1).flat_map(move |dz| column(dx, dz)))
        .filter(|&offset| offset != [0, 0, 0])
        .map(move |[dx, dy, dz]| ([x + dx, y + dy, z + dz], 100 + (dy - 1).max(0) * 100))
}

impl Blaze<'_> {
    fn view<'w, W: FireWorld>(&self, world: &'w W) -> World<'w, W> {
        World {
            view: world,
            heights: self.around.heights.clone(),
        }
    }

    /// Whether rain puts it out: the older it is, the more likely.
    fn doused<W: FireWorld>(&self, world: &W, random: &mut dyn RandomSource) -> bool {
        near_rain(world, self.pos) && random.next_float() < 0.2 + f32::from(self.age) * 0.03
    }

    /// One time in three it is a year older.
    fn grow_older<W: FireWorld>(
        &self,
        world: &mut W,
        state: BlockState,
        random: &mut dyn RandomSource,
    ) -> Result<(), Refusal> {
        let older = (self.age + random.next_int_bounded(3) as u8 / 2).min(MAX_AGE);
        if older != self.age {
            let state = state.set(properties::AGE, older);
            let state = state.ok_or(Refusal::Unsupported)?;
            let heights = self.around.heights.clone();
            place(world, heights, self.pos, state, UNSEEN, random);
        }
        Ok(())
    }

    fn fate<W: FireWorld>(
        &self,
        world: &W,
        random: &mut dyn RandomSource,
    ) -> Result<Fate, Refusal> {
        let view = self.view(world);
        if flammable_beside(&view, self.pos)? {
            // At its oldest, over what does not burn, it dies one time in four.
            let dies = self.age == MAX_AGE
                && random.next_int_bounded(4) == 0
                && !burns(view.state(Direction::Down.from(self.pos))?);
            return Ok(if dies { Fate::Out } else { Fate::Spreads });
        }
        // With nothing to feed it, only a young fire on a floor stays.
        let stays = floor(&view, self.pos)? && self.age <= 3;
        Ok(if stays { Fate::Stays } else { Fate::Out })
    }

    /// Eats at the six blocks beside: each one eaten catches fire or is gone.
    fn consume<W: FireWorld>(
        &self,
        world: &mut W,
        random: &mut dyn RandomSource,
    ) -> Result<(), Refusal> {
        let damper = if self.around.damp { -50 } else { 0 };
        for (side, chance) in BURN_OUT {
            let at = side.from(self.pos);
            let (_, burn) = odds(self.view(world).state(at)?);
            if random.next_int_bounded(chance + damper) >= burn {
                continue;
            }
            // The older the fire, the less often the block catches.
            let catches = random.next_int_bounded(i32::from(self.age) + 10) < 5;
            let tnt = self.view(world).state(at)?.block() == Block::TNT;
            if catches && !world.raining_at(at) {
                self.light(world, at, random)?;
            } else {
                remove(world, at);
            }
            if tnt {
                world.prime(at);
            }
        }
        Ok(())
    }

    /// Jumps to the air around which has something to burn beside it.
    fn spread<W: FireWorld>(
        &self,
        world: &mut W,
        random: &mut dyn RandomSource,
    ) -> Result<(), Refusal> {
        for (at, bound) in jumps(self.pos) {
            let ignite = ignite_odds(&self.view(world), at)?;
            if ignite == 0 {
                continue;
            }
            let warmth = ignite + 40 + self.around.difficulty * 7;
            let mut chance = warmth / (i32::from(self.age) + 30);
            if self.around.damp {
                chance /= 2;
            }
            if chance > 0 && random.next_int_bounded(bound) <= chance && !near_rain(world, at) {
                self.light(world, at, random)?;
            }
        }
        Ok(())
    }

    /// Sets a fire at `at`, of the age of this one or a year more.
    fn light<W: FireWorld>(
        &self,
        world: &mut W,
        at: [i32; 3],
        random: &mut dyn RandomSource,
    ) -> Result<(), Refusal> {
        let age = (self.age + random.next_int_bounded(5) as u8 / 4).min(MAX_AGE);
        let fire = aged(&self.view(world), at, age)?;
        let heights = self.around.heights.clone();
        place(world, heights, at, fire, UPDATE_ALL, random);
        Ok(())
    }
}

/// `LavaFluid.randomTick`, where fire may spread: lava lights what is near and above it.
pub(crate) fn lava<W: FireWorld>(
    world: &mut W,
    heights: RangeInclusive<i32>,
    pos: [i32; 3],
    random: &mut dyn RandomSource,
) {
    let _ = run_lava(world, heights, pos, random);
}

fn run_lava<W: FireWorld>(
    world: &mut W,
    heights: RangeInclusive<i32>,
    [x, y, z]: [i32; 3],
    random: &mut dyn RandomSource,
) -> Result<(), Refusal> {
    macro_rules! view {
        () => {
            World {
                view: &*world,
                heights: heights.clone(),
            }
        };
    }
    // `ignitedByLava`, of a cell the chunk of which is there.
    macro_rules! catches {
        ($at:expr) => {
            view!().state($at)?.ignited_by_lava()
        };
    }
    let beside = |random: &mut dyn RandomSource| random.next_int_bounded(3) - 1;
    let passes = random.next_int_bounded(3);
    if passes > 0 {
        let [mut x, mut y, mut z] = [x, y, z];
        for _ in 0..passes {
            x += beside(random);
            y += 1;
            z += beside(random);
            let at = [x, y, z];
            let state = view!().state(at)?;
            if state.air() {
                let mut near = false;
                for side in Direction::ALL {
                    near = near || catches!(side.from(at));
                }
                if near {
                    let fire = state_at(&view!(), at)?;
                    place(world, heights.clone(), at, fire, UPDATE_ALL, random);
                    return Ok(());
                }
            } else if has_tag(state.block(), "minecraft:blocks_lava_fire_spread") {
                return Ok(());
            }
        }
    } else {
        for _ in 0..3 {
            let dx = beside(random);
            let at = [x + dx, y, z + beside(random)];
            // Loaded, before what is above is read.
            view!().state(at)?;
            let above = Direction::Up.from(at);
            if view!().state(above)?.air() && catches!(at) {
                let fire = state_at(&view!(), above)?;
                place(world, heights.clone(), above, fire, UPDATE_ALL, random);
            }
        }
    }
    Ok(())
}

/// How readily the air at `pos` catches, from what is around it.
fn ignite_odds<V: BlockView>(world: &World<V>, pos: [i32; 3]) -> Result<i32, Refusal> {
    if !world.state(pos)?.air() {
        return Ok(0);
    }
    let mut most = 0;
    for side in Direction::ALL {
        most = most.max(odds(world.state(side.from(pos))?).0);
    }
    Ok(most)
}
