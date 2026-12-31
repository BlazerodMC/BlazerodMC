//! `BonemealableBlock`, dispatched on the class which defines `performBonemeal`. Saplings and
//! azaleas grow their trees in the game (`game/saplings.rs`). What needs another generator of
//! features (fungi, mushrooms, grass blocks, moss, nylium) is not grown: bone meal does nothing
//! to them.

use std::ops::RangeInclusive;

use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_worldgen::random::RandomSource;

use super::context::{World, has_tag};
use super::family::with;
use super::random::{self, Write};
use super::scaffolding::still_water;
use super::{Direction, Refusal, attach, growing, moss};
use crate::collision::BlockView;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

/// What one bone meal does: it is spent even if nothing comes of it.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Grown {
    pub writes: Vec<Write>,
    /// One of this item drops from the block (`popResource`).
    pub pops: Option<Item>,
}

/// `isValidBonemealTarget`, then `performBonemeal`. `None` if bone meal is not for this block, or
/// if it looks at a chunk which is not loaded.
pub(crate) fn bonemeal<V: BlockView>(
    view: &V,
    heights: RangeInclusive<i32>,
    pos: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
) -> Option<Grown> {
    let world = World { view, heights };
    let mut grown = Grown::default();
    let valid = rule(&world, pos, state, random, &mut grown);
    valid.is_ok_and(|valid| valid).then_some(grown)
}

fn rule<V: BlockView>(
    world: &World<V>,
    pos @ [x, y, z]: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
    grown: &mut Grown,
) -> Result<bool, Refusal> {
    let writes = &mut grown.writes;
    let block = state.block();
    let above = Direction::Up.from(pos);
    let below = Direction::Down.from(pos);
    let age = || state.get(properties::AGE).ok_or(Refusal::Unsupported);
    let aged = |age| with(state, properties::AGE, age);
    // `Mth.nextInt`, both ends included.
    let between = |random: &mut dyn RandomSource, low: u8, high: u8| {
        low + random.next_int_bounded(i32::from(high - low) + 1) as u8
    };
    // `isEmptyBlock` and inside the build heights.
    let free =
        |at: [i32; 3]| Ok::<_, Refusal>(world.heights.contains(&at[1]) && world.state(at)?.air());
    match block.bonemeal() {
        "CropBlock" => {
            let last = match block {
                Block::BEETROOTS => 3,
                Block::TORCHFLOWER_CROP => 2,
                _ => 7,
            };
            let age = age()?;
            if age >= last {
                return Ok(false);
            }
            let by = match block {
                Block::TORCHFLOWER_CROP => 1,
                Block::BEETROOTS => between(random, 2, 5) / 3,
                _ => between(random, 2, 5),
            };
            let new = (age + by).min(last);
            let flower = block == Block::TORCHFLOWER_CROP && new == last;
            let state = match flower {
                true => Block::TORCHFLOWER.default_state(),
                false => aged(new)?,
            };
            writes.push((pos, state, UPDATE_CLIENTS));
        }
        "PitcherCropBlock" => {
            let lower = |state: BlockState| {
                state.block() == block
                    && state.get(properties::HALF) == Some(properties::Half::Lower)
            };
            let (pos, state) = match lower(state) {
                true => (pos, state),
                false => (below, world.state(below)?),
            };
            if !lower(state) {
                return Ok(false);
            }
            let age = state.get(properties::AGE).ok_or(Refusal::Unsupported)?;
            let above = Direction::Up.from(pos);
            let over = world.state(above)?;
            let new = age + 1;
            let lit = world.view.brightness(pos[0], pos[1], pos[2]) >= 8;
            if age >= 4
                || !lit
                || !world.heights.contains(&above[1])
                || (new >= 3 && !(over.air() || over.block() == block))
            {
                return Ok(false);
            }
            let lower = with(state, properties::AGE, new)?;
            writes.push((pos, lower, UPDATE_CLIENTS));
            if new >= 3 {
                let upper = with(lower, properties::HALF, properties::Half::Upper)?;
                writes.push((above, upper, UPDATE_ALL));
            }
        }
        "StemBlock" => {
            if age()? == 7 {
                return Ok(false);
            }
            let new = (age()? + between(random, 2, 5)).min(7);
            writes.push((pos, aged(new)?, UPDATE_CLIENTS));
            // A stem which is full grown at once tries to bear.
            if new == 7 {
                writes.extend(random::random_tick(
                    world.view,
                    world.heights.clone(),
                    pos,
                    aged(new)?,
                    random,
                    Default::default(),
                ));
            }
        }
        "SweetBerryBushBlock" | "ShelfMushroomBlock" | "CocoaBlock" => {
            let last = match block.bonemeal() {
                "SweetBerryBushBlock" => 3,
                "CocoaBlock" => 2,
                _ => 1,
            };
            if age()? >= last {
                return Ok(false);
            }
            writes.push((pos, aged(age()? + 1)?, UPDATE_CLIENTS));
        }
        "MangrovePropaguleBlock" => {
            // One standing on the ground is a sapling.
            if state.get(properties::HANGING) != Some(true) || age()? >= 4 {
                return Ok(false);
            }
            writes.push((pos, aged(age()? + 1)?, UPDATE_CLIENTS));
        }
        "CaveVinesBlock" | "CaveVinesPlantBlock" => {
            if state.get(properties::BERRIES) != Some(false) {
                return Ok(false);
            }
            writes.push((pos, with(state, properties::BERRIES, true)?, UPDATE_CLIENTS));
        }
        "BambooSaplingBlock" => {
            if !free(above)? {
                return Ok(false);
            }
            writes.push(random::bamboo_from_shoot(pos)?);
        }
        "BambooStalkBlock" => return bamboo(world, pos, random, writes),
        "GrowingPlantHeadBlock" | "GrowingPlantBodyBlock" => {
            return growing::bonemeal(world, pos, state, random, writes);
        }
        "TallGrassBlock" => {
            let tall = match block {
                Block::FERN => Block::LARGE_FERN,
                _ => Block::TALL_GRASS,
            };
            let lower = tall.default_state();
            if !attach::survives(world, pos, lower)? || !free(above)? {
                return Ok(false);
            }
            let upper = with(lower, properties::HALF, properties::Half::Upper)?;
            writes.push((pos, lower, UPDATE_CLIENTS));
            writes.push((above, upper, UPDATE_CLIENTS));
        }
        "TallFlowerBlock" => grown.pops = Some(block.item()),
        "FlowerBedBlock" => {
            let amount = state.get(properties::FLOWER_AMOUNT);
            let amount = amount.ok_or(Refusal::Unsupported)?;
            match amount < 4 {
                true => {
                    let more = with(state, properties::FLOWER_AMOUNT, amount + 1)?;
                    writes.push((pos, more, UPDATE_CLIENTS));
                }
                false => grown.pops = Some(block.item()),
            }
        }
        "BushBlock" | "FireflyBushBlock" | "TallDryGrassBlock" => {
            let placed = match block.bonemeal() {
                "TallDryGrassBlock" => Block::SHORT_DRY_GRASS.default_state(),
                _ => block.default_state(),
            };
            let spreads = |side: Direction| {
                let at = side.from(pos);
                Ok::<_, Refusal>(world.state(at)?.air() && attach::survives(world, at, placed)?)
            };
            // `Direction.Plane.HORIZONTAL`.
            let mut sides = [
                Direction::North,
                Direction::East,
                Direction::South,
                Direction::West,
            ];
            let mut any = false;
            for side in sides {
                any |= spreads(side)?;
            }
            if !any {
                return Ok(false);
            }
            // `Util.shuffle`.
            for size in (2..=sides.len()).rev() {
                sides.swap(size - 1, random.next_int_bounded(size as i32) as usize);
            }
            for side in sides {
                if spreads(side)? {
                    writes.push((side.from(pos), placed, UPDATE_ALL));
                    break;
                }
            }
        }
        "ShortDryGrassBlock" => {
            let tall = Block::TALL_DRY_GRASS.default_state();
            writes.push((pos, tall, UPDATE_ALL));
        }
        "RootedDirtBlock" => {
            if !free(below)? {
                return Ok(false);
            }
            writes.push((below, Block::HANGING_ROOTS.default_state(), UPDATE_ALL));
        }
        "MangroveLeavesBlock" => {
            if !world.state(below)?.air() {
                return Ok(false);
            }
            let propagule = Block::MANGROVE_PROPAGULE.default_state();
            let hanging = with(propagule, properties::HANGING, true)?;
            writes.push((below, with(hanging, properties::AGE, 0)?, UPDATE_CLIENTS));
        }
        "HangingMossBlock" => {
            let mut tip = below;
            while world.state(tip)?.block() == block {
                tip = Direction::Down.from(tip);
            }
            if !free(tip)? {
                return Ok(false);
            }
            writes.push((tip, with(state, properties::TIP, true)?, UPDATE_ALL));
        }
        "NetherrackBlock" => {
            if !world.state(above)?.propagates_skylight_down() {
                return Ok(false);
            }
            let (mut warped, mut crimson) = (false, false);
            for (dx, dy, dz) in cube() {
                let there = world.state([x + dx, y + dy, z + dz])?.block();
                if has_tag(there, "minecraft:nylium") {
                    warped |= there == Block::WARPED_NYLIUM;
                    crimson |= there == Block::CRIMSON_NYLIUM;
                }
            }
            let nylium = match (warped, crimson) {
                (true, true) if random.next_bool() => Block::WARPED_NYLIUM,
                (true, true) | (false, true) => Block::CRIMSON_NYLIUM,
                (true, false) => Block::WARPED_NYLIUM,
                // Valid next to any nylium: there are only these two.
                (false, false) => return Ok(false),
            };
            writes.push((pos, nylium.default_state(), UPDATE_ALL));
        }
        "SeagrassBlock" => {
            if world.state(above)?.block() != Block::WATER {
                return Ok(false);
            }
            let lower = Block::TALL_SEAGRASS.default_state();
            let upper = with(lower, properties::HALF, properties::Half::Upper)?;
            writes.push((pos, lower, UPDATE_CLIENTS));
            writes.push((above, upper, UPDATE_CLIENTS));
        }
        "SeaPickleBlock" => {
            let coral = |at| {
                let there = world.state(Direction::Down.from(at))?.block();
                Ok::<_, Refusal>(has_tag(there, "minecraft:coral_blocks"))
            };
            // Dead out of water.
            if state.get(properties::WATERLOGGED) != Some(true) || !coral(pos)? {
                return Ok(false);
            }
            // A diamond of columns, two blocks each.
            for (dx, half) in (-2..=2).zip([0_i32, 1, 2, 1, 0]) {
                for dz in -half..=half {
                    for dy in -1..=0 {
                        let at = [x + dx, y + dy, z + dz];
                        if at == pos
                            || random.next_int_bounded(6) != 0
                            || world.state(at)?.block() != Block::WATER
                            || !coral(at)?
                        {
                            continue;
                        }
                        let pickle = Block::SEA_PICKLE.default_state();
                        let count = random.next_int_bounded(4) as u8 + 1;
                        let pickles = with(pickle, properties::PICKLES, count)?;
                        writes.push((at, pickles, UPDATE_ALL));
                    }
                }
            }
            writes.push((pos, with(state, properties::PICKLES, 4)?, UPDATE_CLIENTS));
        }
        "BigDripleafBlock" | "BigDripleafStemBlock" => {
            // The head of the plant which the clicked block is part of.
            let mut head = pos;
            while world.state(head)?.block() == Block::BIG_DRIPLEAF_STEM {
                head = Direction::Up.from(head);
            }
            let grows = Direction::Up.from(head);
            if world.state(head)?.block() != Block::BIG_DRIPLEAF
                || !world.heights.contains(&grows[1])
            {
                return Ok(false);
            }
            let there = world.state(grows)?;
            if !(there.air() || matches!(there.block(), Block::WATER | Block::SMALL_DRIPLEAF)) {
                return Ok(false);
            }
            let facing = state.get(properties::FACING).ok_or(Refusal::Unsupported)?;
            for (at, part) in [
                (head, Block::BIG_DRIPLEAF_STEM),
                (grows, Block::BIG_DRIPLEAF),
            ] {
                let part = with(part.default_state(), properties::FACING, facing)?;
                let wet = still_water(world.state(at)?);
                writes.push((at, with(part, properties::WATERLOGGED, wet)?, UPDATE_ALL));
            }
        }
        "MossyCarpetBlock" => {
            let base = state.get(properties::BOTTOM) == Some(true);
            let heights = world.heights.clone();
            let grown = base
                .then(|| moss::topper(world.view, heights, pos, &mut || true))
                .flatten();
            let Some(grown) = grown else {
                return Ok(false);
            };
            writes.push((above, grown, UPDATE_ALL));
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// `BambooStalkBlock`: the top of the stalk grows by one or two, up to 16 blocks.
fn bamboo<V: BlockView>(
    world: &World<V>,
    pos @ [x, y, z]: [i32; 3],
    random: &mut dyn RandomSource,
    writes: &mut Vec<Write>,
) -> Result<bool, Refusal> {
    let mut above = 0;
    while above < 16 && world.state([x, y + above + 1, z])?.block() == Block::BAMBOO {
        above += 1;
    }
    let height = above + 1 + random::bamboo_below(world, pos)?;
    let mut top = [x, y + above, z];
    let mut state = world.state(top)?;
    let mut under = world.state([x, y + above - 1, z])?;
    let room =
        |at: [i32; 3]| Ok::<_, Refusal>(world.heights.contains(&at[1]) && world.state(at)?.air());
    let done = |state: BlockState| state.get(properties::STAGE) == Some(1);
    if height >= 16 || done(state) || !room(Direction::Up.from(top))? {
        return Ok(false);
    }
    let rounds = 1 + random.next_int_bounded(2);
    for height in height..height + rounds {
        if height >= 16 || done(state) || !room(Direction::Up.from(top))? {
            break;
        }
        let mut second = world.state([x, top[1] - 2, z])?;
        // The second round stands on the block of the first, which is not in the world yet, and
        // a thicker top has thickened what is under it (`updateShape`) by then.
        if !writes.is_empty() {
            (under, second) = (thickened(under, state)?, thickened(second, state)?);
        }
        let new = random::grow_bamboo(top, state, [under, second], height, random, writes)?;
        under = state;
        state = new;
        top = Direction::Up.from(top);
    }
    Ok(true)
}

/// `below` once a stalk `top` stands somewhere above it: as thick.
fn thickened(below: BlockState, top: BlockState) -> Result<BlockState, Refusal> {
    let thick = top.get(properties::AGE) == Some(1);
    match thick && below.block() == Block::BAMBOO {
        true => with(below, properties::AGE, 1),
        false => Ok(below),
    }
}

/// The blocks around, the one in the middle too.
fn cube() -> impl Iterator<Item = (i32, i32, i32)> {
    (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| (x, y, z))))
}
