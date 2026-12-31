//! `randomTick`, dispatched on the class which defines it, like placement. Saplings are not
//! here: their trees are built by the game (`game/saplings.rs`).

use std::ops::RangeInclusive;

use blazerod_data::{Block, BlockState, Fluid, properties};
use blazerod_world::light::faces_block;
use blazerod_worldgen::random::RandomSource;

use super::chorus;
use super::context::{CENTER, World, has_fluid_tag, has_tag, is_snow};
use super::copper;
use super::family::with;
use super::growing;
use super::speleothem;
use super::vine;
use super::{Direction, Refusal, attach};
use crate::collision::BlockView;
use crate::fluid::left_by;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

/// A block to write, with the flags of `setBlock`.
pub(crate) type Write = ([i32; 3], BlockState, u16);

/// Vanilla's `UPDATE_NONE`: the clients are not told, they see no difference.
const UNSEEN: u16 = 0;

/// What the sky does to the block ticked, which the world alone does not say.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Sky {
    /// Rain falls on the block above.
    pub rained_above: bool,
    /// `getSkyDarken`: what the night and the weather take off the light of the sky.
    pub darken: u8,
}

/// `getMaxLocalRawBrightness`: the light at a position as it is at this hour. The plants which
/// ask `getRawBrightness(pos, 0)` do not, and read `BlockView::brightness`.
pub(crate) fn light_now<V: BlockView>(view: &V, [x, y, z]: [i32; 3], darken: u8) -> u8 {
    // Where a lamp is brighter than the sky, the second is the whole brightness.
    let day = view.brightness(x, y, z);
    day.saturating_sub(darken).max(view.block_light(x, y, z))
}

/// What the random tick of `state` at `pos` writes, in order. A family without a rule writes
/// nothing.
pub(crate) fn random_tick<V: BlockView>(
    view: &V,
    heights: RangeInclusive<i32>,
    pos: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
    sky: Sky,
) -> Vec<Write> {
    let mut writes = Vec::new();
    let world = World { view, heights };
    // A neighbour which is not loaded stops the rule.
    let _ = rule(&world, pos, state, random, sky, &mut writes);
    writes
}

fn rule<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
    sky: Sky,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    let above = Direction::Up.from(pos);
    let light = |[x, y, z]: [i32; 3]| world.view.brightness(x, y, z);
    let age = || state.get(properties::AGE).ok_or(Refusal::Unsupported);
    let aged = |age| with(state, properties::AGE, age);
    match state.block().random_tick() {
        "BuddingAmethystBlock" => grow_crystal(world, pos, random, writes)?,
        "SpeleothemBlock" | "PointedDripstoneBlock" | "IcicleBlock" => {
            speleothem::random_tick(world, pos, state, random, writes)?;
        }
        "ChorusFlowerBlock" => chorus::grow(world, pos, state, random, writes)?,
        // `ChangeOverTimeBlock`: every block of copper which is not waxed.
        class if class.starts_with("Weathering") && !copper::follows(state) => {
            if let Some(next) = copper::weathered(world.view, pos, state, random) {
                writes.push((pos, next, UPDATE_ALL));
            }
        }
        "VineBlock" => vine::random_tick(world, pos, state, random, writes)?,
        "MushroomBlock" => spread_mushroom(world, pos, state, random, writes)?,
        "CropBlock" => grow_crop(world, pos, state, random, writes)?,
        "BeetrootBlock" | "TorchflowerCropBlock" => {
            if random.next_int_bounded(3) != 0 {
                grow_crop(world, pos, state, random, writes)?;
            }
        }
        "PitcherCropBlock" => {
            if !draws_growth(world, pos, state.block(), random)? {
                return Ok(());
            }
            let grown = (age()? + 1).min(4);
            let double = grown >= 3;
            let room = || {
                let there = world.state(above)?;
                Ok::<_, Refusal>(there.air() || there.block() == state.block())
            };
            if age()? < 4
                && light(pos) >= 8
                && world.heights.contains(&above[1])
                && (!double || room()?)
            {
                let lower = aged(grown)?;
                writes.push((pos, lower, UPDATE_CLIENTS));
                if double {
                    let upper = with(lower, properties::HALF, properties::Half::Upper)?;
                    writes.push((above, upper, UPDATE_ALL));
                }
            }
        }
        "StemBlock" => {
            if light(pos) < 9 || !draws_growth(world, pos, state.block(), random)? {
                return Ok(());
            }
            if age()? < 7 {
                writes.push((pos, aged(age()? + 1)?, UPDATE_CLIENTS));
                return Ok(());
            }
            let sides = [
                Direction::North,
                Direction::East,
                Direction::South,
                Direction::West,
            ];
            let side = sides[random.next_int_bounded(4) as usize];
            let beside = side.from(pos);
            let soil = world.state(Direction::Down.from(beside))?.block();
            let tag = state.block().fruit_tag().ok_or(Refusal::Unsupported)?;
            if world.state(beside)?.air() && has_tag(soil, tag) {
                let (stem, fruit) = state.block().stem().ok_or(Refusal::Unsupported)?;
                writes.push((beside, fruit.default_state(), UPDATE_ALL));
                let attached = with(stem.default_state(), properties::FACING, side.facing())?;
                writes.push((pos, attached, UPDATE_ALL));
            }
        }
        "SugarCaneBlock" => {
            if !world.state(above)?.air() || height(world, pos, state.block())? >= 3 {
                return Ok(());
            }
            if age()? == 15 {
                writes.push((above, state.block().default_state(), UPDATE_ALL));
                writes.push((pos, aged(0)?, UNSEEN));
            } else {
                writes.push((pos, aged(age()? + 1)?, UNSEEN));
            }
        }
        "CactusBlock" => {
            if !world.state(above)?.air() {
                return Ok(());
            }
            let (age, height) = (age()?, height(world, pos, state.block())?);
            // A full grown column of three has nothing left to do.
            if age == 15 && height >= 3 {
                return Ok(());
            }
            let fresh = state.block().default_state();
            if age == 8 && attach::survives(world, above, fresh)? {
                let chance = if height >= 3 { 0.25 } else { 0.1 };
                if random.next_double() <= chance {
                    writes.push((above, Block::CACTUS_FLOWER.default_state(), UPDATE_ALL));
                }
            } else if age == 15 {
                writes.push((above, fresh, UPDATE_ALL));
                writes.push((pos, aged(0)?, UNSEEN));
            }
            if age < 15 {
                writes.push((pos, aged(age + 1)?, UNSEEN));
            }
        }
        "SweetBerryBushBlock" => {
            if age()? < 3 && random.next_int_bounded(5) == 0 && light(above) >= 9 {
                writes.push((pos, aged(age()? + 1)?, UPDATE_CLIENTS));
            }
        }
        "CocoaBlock" => {
            if random.next_int_bounded(5) == 0 && age()? < 2 {
                writes.push((pos, aged(age()? + 1)?, UPDATE_CLIENTS));
            }
        }
        "NetherWartBlock" => {
            if age()? < 3 && random.next_int_bounded(10) == 0 {
                writes.push((pos, aged(age()? + 1)?, UPDATE_CLIENTS));
            }
        }
        // Only decaying leaves tick at random, as the data says (`isRandomlyTicking` is
        // `decaying`). What they drop is for the game to roll.
        "LeavesBlock" => writes.push((pos, left_by(state), UPDATE_ALL)),
        // `IceBlock` melts into water, which the game removes where water evaporates.
        "IceBlock" => {
            let [x, y, z] = pos;
            if world.view.block_light(x, y, z) > 11_u8.saturating_sub(state.light_dampening()) {
                writes.push((pos, Block::WATER.default_state(), UPDATE_ALL));
            }
        }
        // `dropResources` first, which gives nothing: snow drops only to who digs it.
        "SnowLayerBlock" => {
            let [x, y, z] = pos;
            if world.view.block_light(x, y, z) > 11 {
                writes.push((pos, Block::AIR.default_state(), UPDATE_ALL));
            }
        }
        // `canBeNylium`: what is above hides it from the light.
        "NyliumBlock" => {
            let over = world.state(above)?;
            if over.light_dampening() >= 15 || faces_block(state, over, 3) {
                writes.push((pos, Block::NETHERRACK.default_state(), UPDATE_ALL));
            }
        }
        "BambooStalkBlock" | "BambooSaplingBlock" => bamboo(world, pos, state, random, writes)?,
        "GrowingPlantHeadBlock" => growing::grow(world, pos, state, random, writes)?,
        "FarmlandBlock" => farmland(world, pos, state, sky.rained_above, writes)?,
        "SpreadingSnowyBlock" => spread(world, pos, state, random, sky.darken, writes)?,
        _ => {}
    }
    Ok(())
}

/// `randomTick` of `BambooStalkBlock` and `BambooSaplingBlock`, then `growBamboo`: one more
/// block, up to 16, the leaves moving up with the top.
fn bamboo<V: BlockView>(
    world: &World<V>,
    pos @ [x, y, z]: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    let sapling = state.block() == Block::BAMBOO_SAPLING;
    // A stalk which is done growing draws nothing.
    if !sapling && state.get(properties::STAGE) != Some(0) {
        return Ok(());
    }
    let above = Direction::Up.from(pos);
    if random.next_int_bounded(3) != 0
        || !world.state(above)?.air()
        || world.view.brightness(x, y + 1, z) < 9
    {
        return Ok(());
    }
    // Under the top of the world vanilla grows all the same: only the new block is refused.
    let inside = world.heights.contains(&above[1]);
    if sapling {
        if inside {
            writes.push(bamboo_from_shoot(pos)?);
        }
        return Ok(());
    }
    let height = 1 + bamboo_below(world, pos)?;
    if height >= 16 {
        return Ok(());
    }
    let under = world.state(Direction::Down.from(pos))?;
    let second = world.state([x, y - 2, z])?;
    grow_bamboo(pos, state, [under, second], height, random, writes)?;
    if !inside {
        // The new top, last.
        writes.pop();
    }
    Ok(())
}

/// `getHeightBelowUpToMax`.
pub(super) fn bamboo_below<V: BlockView>(
    world: &World<V>,
    [x, y, z]: [i32; 3],
) -> Result<i32, Refusal> {
    let mut count = 0;
    while count < 16 && world.state([x, y - count - 1, z])?.block() == Block::BAMBOO {
        count += 1;
    }
    Ok(count)
}

/// `BambooStalkBlock.growBamboo` on the top `state` of a stalk, with the two blocks below it,
/// nearest first. Returns the new top.
pub(super) fn grow_bamboo(
    pos: [i32; 3],
    state: BlockState,
    [under, second]: [BlockState; 2],
    height: i32,
    random: &mut dyn RandomSource,
    writes: &mut Vec<Write>,
) -> Result<BlockState, Refusal> {
    use properties::Leaves;
    let below = Direction::Down.from(pos);
    let leafy =
        under.block() == Block::BAMBOO && under.get(properties::LEAVES) != Some(Leaves::None);
    let leaves = if leafy { Leaves::Large } else { Leaves::Small };
    if leafy && second.block() == Block::BAMBOO {
        let small = with(under, properties::LEAVES, Leaves::Small)?;
        writes.push((below, small, UPDATE_ALL));
        let bare = with(second, properties::LEAVES, Leaves::None)?;
        writes.push((Direction::Down.from(below), bare, UPDATE_ALL));
    }
    let thick = state.get(properties::AGE) == Some(1) || second.block() == Block::BAMBOO;
    // Tall enough, it may stop there; at 15 blocks it does.
    let done = height >= 11 && random.next_float() < 0.25 || height == 15;
    let top = with(
        Block::BAMBOO.default_state(),
        properties::AGE,
        u8::from(thick),
    )?;
    let top = with(top, properties::LEAVES, leaves)?;
    let top = with(top, properties::STAGE, u8::from(done))?;
    writes.push((Direction::Up.from(pos), top, UPDATE_ALL));
    Ok(top)
}

/// `BambooSaplingBlock.growBamboo`.
pub(super) fn bamboo_from_shoot(pos: [i32; 3]) -> Result<Write, Refusal> {
    let stalk = Block::BAMBOO.default_state();
    let stalk = with(stalk, properties::LEAVES, properties::Leaves::Small)?;
    Ok((Direction::Up.from(pos), stalk, UPDATE_ALL))
}

/// The blocks of `block` from `pos` down.
fn height<V: BlockView>(
    world: &World<V>,
    [x, y, z]: [i32; 3],
    block: Block,
) -> Result<i32, Refusal> {
    let mut height = 1;
    while world.state([x, y - height, z])?.block() == block {
        height += 1;
    }
    Ok(height)
}

/// `CropBlock.getGrowthSpeed`, then the draw it decides.
fn draws_growth<V: BlockView>(
    world: &World<V>,
    [x, y, z]: [i32; 3],
    block: Block,
    random: &mut dyn RandomSource,
) -> Result<bool, Refusal> {
    let mut speed = 1.0_f32;
    for dx in -1..=1 {
        for dz in -1..=1 {
            let soil = world.state([x + dx, y - 1, z + dz])?;
            let mut own = 0.0;
            if has_tag(soil.block(), "minecraft:grows_crops") {
                let moist = soil.get(properties::MOISTURE).is_some_and(|m| m > 0);
                own = if moist { 3.0 } else { 1.0 };
            }
            if dx != 0 || dz != 0 {
                own /= 4.0;
            }
            speed += own;
        }
    }
    // A crowded crop grows half as fast.
    let same = |dx, dz| Ok::<_, Refusal>(world.state([x + dx, y, z + dz])?.block() == block);
    let in_rows = (same(-1, 0)? || same(1, 0)?) && (same(0, -1)? || same(0, 1)?);
    if in_rows || same(-1, -1)? || same(1, -1)? || same(1, 1)? || same(-1, 1)? {
        speed /= 2.0;
    }
    Ok(random.next_int_bounded((25.0 / speed) as i32 + 1) == 0)
}

/// `BuddingAmethystBlock.randomTick`: one side in five ticks, a bud starts in air or water, or
/// the one which points away from the budding block goes on to its next size.
fn grow_crystal<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    random: &mut dyn RandomSource,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    use Direction::{Down, East, North, South, Up, West};
    if random.next_int_bounded(5) != 0 {
        return Ok(());
    }
    let side = [Down, Up, North, South, West, East][random.next_int_bounded(6) as usize];
    let at = side.from(pos);
    let there = world.state(at)?;
    let water = there.fluid() == Fluid::WATER && there.fluid_amount() == 8;
    let outward = there.get(properties::FACING) == Some(side.facing());
    let next = if there.air() || there.block() == Block::WATER && water {
        Block::SMALL_AMETHYST_BUD
    } else if outward && there.block() == Block::SMALL_AMETHYST_BUD {
        Block::MEDIUM_AMETHYST_BUD
    } else if outward && there.block() == Block::MEDIUM_AMETHYST_BUD {
        Block::LARGE_AMETHYST_BUD
    } else if outward && there.block() == Block::LARGE_AMETHYST_BUD {
        Block::AMETHYST_CLUSTER
    } else {
        return Ok(());
    };
    let grown = with(next.default_state(), properties::FACING, side.facing())?;
    let source = water && !there.fluid_falling();
    let grown = with(grown, properties::WATERLOGGED, source)?;
    writes.push((at, grown, UPDATE_ALL));
    Ok(())
}

/// `CropBlock.randomTick`: one more stage, in enough light.
fn grow_crop<V: BlockView>(
    world: &World<V>,
    pos @ [x, y, z]: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    if world.view.brightness(x, y, z) < 9 {
        return Ok(());
    }
    let age = state.get(properties::AGE).ok_or(Refusal::Unsupported)?;
    // The torchflower crop has one age less than stages: its last one is the flower.
    let grown = match state.set(properties::AGE, age + 1) {
        Some(grown) => grown,
        None if state.block() == Block::TORCHFLOWER_CROP => Block::TORCHFLOWER.default_state(),
        None => return Ok(()),
    };
    if draws_growth(world, pos, state.block(), random)? {
        writes.push((pos, grown, UPDATE_CLIENTS));
    }
    Ok(())
}

/// `FarmlandBlock.randomTick`.
fn farmland<V: BlockView>(
    world: &World<V>,
    pos @ [x, y, z]: [i32; 3],
    state: BlockState,
    rained_above: bool,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    let moisture = state
        .get(properties::MOISTURE)
        .ok_or(Refusal::Unsupported)?;
    let watered = (-4..=4).any(|dx| {
        (0..=1).any(|dy| {
            (-4..=4).any(|dz| {
                let there = world.state([x + dx, y + dy, z + dz]);
                there.is_ok_and(|there| has_fluid_tag(there.fluid(), "minecraft:water"))
            })
        })
    });
    if watered || rained_above {
        if moisture < 7 {
            writes.push((pos, with(state, properties::MOISTURE, 7)?, UPDATE_CLIENTS));
        }
    } else if moisture > 0 {
        let drier = with(state, properties::MOISTURE, moisture - 1)?;
        writes.push((pos, drier, UPDATE_CLIENTS));
    } else {
        let above = world.state(Direction::Up.from(pos))?;
        if !has_tag(above.block(), "minecraft:maintains_farmland") {
            writes.push((pos, Block::DIRT.default_state(), UPDATE_ALL));
        }
    }
    Ok(())
}

/// `SpreadingSnowyBlock.canStayAlive`: light still reaches the top face.
fn alive<V: BlockView>(
    world: &World<V>,
    state: BlockState,
    pos: [i32; 3],
) -> Result<bool, Refusal> {
    let above = world.state(Direction::Up.from(pos))?;
    if above.block() == Block::SNOW && above.get(properties::LAYERS) == Some(1) {
        return Ok(true);
    }
    // 3: the face toward positive `y`, as the light engine numbers them.
    Ok(above.fluid_amount() < 8 && above.light_dampening() < 15 && !faces_block(state, above, 3))
}

/// `SpreadingSnowyBlock.randomTick`: grass and mycelium.
fn spread<V: BlockView>(
    world: &World<V>,
    pos @ [x, y, z]: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
    darken: u8,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    let dirt = Block::DIRT.default_state();
    if !alive(world, state, pos)? {
        writes.push((pos, dirt, UPDATE_ALL));
        return Ok(());
    }
    if light_now(world.view, [x, y + 1, z], darken) < 9 {
        return Ok(());
    }
    let own = state.block().default_state();
    for _ in 0..4 {
        let dx = random.next_int_bounded(3) - 1;
        let dy = random.next_int_bounded(5) - 3;
        let dz = random.next_int_bounded(3) - 1;
        let to = [x + dx, y + dy, z + dz];
        if world.state(to)? != dirt || writes.iter().any(|&(at, ..)| at == to) {
            continue;
        }
        let over = world.state(Direction::Up.from(to))?;
        if alive(world, own, to)? && !has_fluid_tag(over.fluid(), "minecraft:water") {
            let snowy = is_snow(over);
            writes.push((to, with(own, properties::SNOWY, snowy)?, UPDATE_ALL));
        }
    }
    Ok(())
}

/// `MushroomBlock.randomTick`: now and then a copy a few blocks away, unless five of its kind
/// are around.
fn spread_mushroom<V: BlockView>(
    world: &World<V>,
    pos @ [x, y, z]: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    if random.next_int_bounded(25) != 0 {
        return Ok(());
    }
    // `canSpread`: the box of 9 by 3 by 9, itself included.
    let mut same = 0;
    for dy in -1..=1 {
        for dz in -4..=4 {
            for dx in -4..=4 {
                let there = world.state([x + dx, y + dy, z + dz])?;
                same += usize::from(there.block() == state.block());
                if same > 4 {
                    return Ok(());
                }
            }
        }
    }
    let step = |[x, y, z]: [i32; 3], random: &mut dyn RandomSource| {
        let x = x + random.next_int_bounded(3) - 1;
        let up = random.next_int_bounded(2);
        let y = y + up - random.next_int_bounded(2);
        [x, y, z + random.next_int_bounded(3) - 1]
    };
    // `canSpreadTo`: air, in the dark over a face which holds its centre, or on the soils
    // which take any light.
    let takes = |at @ [x, y, z]: [i32; 3]| -> Result<bool, Refusal> {
        if !world.state(at)?.air() {
            return Ok(false);
        }
        let under = Direction::Down.from(at);
        let below = world.state(under)?;
        let any_light = has_tag(
            below.block(),
            "minecraft:overrides_mushroom_light_requirement",
        );
        let dark = world.view.brightness(x, y, z) < 13;
        Ok(any_light || dark && world.sturdy(below, under, Direction::Up, CENTER))
    };
    // A walk of five steps: the first four move the start where they land on a place which
    // takes a mushroom, the last one plants there.
    let mut from = pos;
    for left in (0..5).rev() {
        let to = step(from, random);
        if takes(to)? {
            if left > 0 {
                from = to;
            } else {
                writes.push((to, state, UPDATE_CLIENTS));
            }
        }
    }
    Ok(())
}
