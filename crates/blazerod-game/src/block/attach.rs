//! What holds onto a support or follows the clicked point: doors, trapdoors, torches, ladders,
//! lanterns, buttons, levers and cocoa; and what each needs to hold (`canSurvive`), plants
//! included.

use blazerod_data::{Block, BlockState, Fluid, properties};

use super::bell;
use super::chorus;
use super::context::{
    CENTER, Context, FULL, RIGID, World, covers, face_of, has_fluid_tag, has_tag,
};
use super::dripleaf;
use super::family::with;
use super::fire;
use super::growing;
use super::moss;
use super::multiface;
use super::redstone;
use super::scaffolding;
use super::shelf;
use super::signs;
use super::speleothem;
use super::vine;
use super::{Direction, Refusal};
use crate::collision::BlockView;

#[cfg(test)]
mod tests;

/// `canSurvive` of `state` at `pos`.
pub(super) fn survives<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<bool, Refusal> {
    let below = world.state(Direction::Down.from(pos))?;
    // The neighbour towards `towards` offers this block a face of at least `support`.
    let held = |towards: Direction, support| {
        let at = towards.from(pos);
        let next = world.state(at)?;
        let face = towards.opposite();
        Ok(world.sturdy(next, at, face, support))
    };
    let facing = || {
        let facing = state.get(properties::FACING).ok_or(Refusal::Unsupported)?;
        Ok::<_, Refusal>(Direction::of(facing))
    };
    Ok(match state.block().survival() {
        // A grindstone hangs as a lever does, but needs nothing to hold it.
        "BlockBehaviour" | "GrindstoneBlock" => true,
        "RedstoneWireBlock" => {
            let at = Direction::Down.from(pos);
            redstone::holds_wire(world.view, at, world.state(at)?)
        }
        "DiodeBlock" => {
            let at = Direction::Down.from(pos);
            redstone::holds_diode(world.view, at, world.state(at)?)
        }
        "BaseTorchBlock" => held(Direction::Down, CENTER)?,
        "WallTorchBlock" | "RedstoneWallTorchBlock" | "LadderBlock" => {
            held(facing()?.opposite(), FULL)?
        }
        "DoorBlock" => held(Direction::Down, FULL)?,
        "StandingSignBlock" | "BannerBlock" => below.legacy_solid(),
        "WallSignBlock" | "WallBannerBlock" => signs::wall_holds(world, pos, state)?,
        "CeilingHangingSignBlock" => held(Direction::Up, CENTER)?,
        "BaseRailBlock" => held(Direction::Down, RIGID)?,
        "ScaffoldingBlock" => scaffolding::distance(world, pos)? < scaffolding::UNSUPPORTED,
        "TripWireHookBlock" => held(facing()?.opposite(), FULL)?,
        "BaseCoralPlantTypeBlock" => held(Direction::Down, FULL)?,
        "BaseCoralWallFanBlock" => held(facing()?.opposite(), FULL)?,
        "BellBlock" => bell::survives(world, pos, state)?,
        "LanternBlock" => {
            let hanging = state.get(properties::HANGING) == Some(true);
            let towards = if hanging {
                Direction::Up
            } else {
                Direction::Down
            };
            held(towards, CENTER)?
        }
        "FaceAttachedHorizontalDirectionalBlock" => {
            let towards = match state.get(properties::FACE) {
                Some(properties::Face::Floor) => Direction::Down,
                Some(properties::Face::Ceiling) => Direction::Up,
                _ => facing()?.opposite(),
            };
            held(towards, FULL)?
        }
        "AbstractCrystalClusterBlock" => held(facing()?.opposite(), FULL)?,
        "CarpetBlock" => !below.air(),
        "CakeBlock" | "CandleCakeBlock" => below.legacy_solid(),
        "CandleBlock" => held(Direction::Down, CENTER)?,
        "HangingRootsBlock" => held(Direction::Up, FULL)?,
        "SporeBlossomBlock" => {
            let water = has_fluid_tag(world.state(pos)?.fluid(), "minecraft:water");
            !water && held(Direction::Up, CENTER)?
        }
        // More of itself, or a full face by either of its shapes.
        "HangingMossBlock" => {
            let at = Direction::Up.from(pos);
            let above = world.state(at)?;
            let face = face_of(above.collision_shape(), above, at, Direction::Down);
            above.block() == state.block()
                || held(Direction::Up, FULL)?
                || covers(&face, (0.0, 1.0), (0.0, 1.0))
        }
        "SpeleothemBlock" => {
            let tip = speleothem::tip_direction(state).ok_or(Refusal::Unsupported)?;
            speleothem::holds(world, pos, state.block(), tip)?
        }
        "SnowLayerBlock" => {
            let on = |tag| has_tag(below.block(), tag);
            let full = || {
                let under = Direction::Down.from(pos);
                let top = face_of(below.collision_shape(), below, under, Direction::Up);
                covers(&top, (0.0, 1.0), (0.0, 1.0))
            };
            !on("minecraft:cannot_support_snow_layer")
                && (on("minecraft:support_override_snow_layer")
                    || full()
                    || below.block() == state.block() && below.get(properties::LAYERS) == Some(8))
        }
        "VineBlock" => vine::holds(vine::updated(world, pos, state)?),
        "ChorusFlowerBlock" => chorus::flower_survives(world, pos)?,
        "ChorusPlantBlock" => chorus::plant_survives(world, pos)?,
        "FireBlock" | "SoulFireBlock" => fire::survives(world, pos, state)?,
        "GrowingPlantBlock" => growing::holds(world, pos, state)?,
        "BigDripleafBlock" | "BigDripleafStemBlock" => dripleaf::survives(world, pos, state)?,
        "MossyCarpetBlock" => moss::survives(world, pos, state)?,
        "MultifaceBlock" => multiface::survives(world, pos, state)?,
        "ShelfMushroomBlock" => shelf::survives(world, pos, state)?,
        "BambooStalkBlock" | "BambooSaplingBlock" => {
            has_tag(below.block(), "minecraft:supports_bamboo")
        }
        "VegetationBlock" => may_place_on(world, pos, state.block(), below)?,
        "CropBlock" => lit(world, pos) && may_place_on(world, pos, state.block(), below)?,
        "MushroomBlock" => held(Direction::Down, CENTER)?,
        "LeafLitterBlock" => held(Direction::Down, FULL)?,
        "SeaPickleBlock" => may_place_on(world, pos, state.block(), below)?,
        "CocoaBlock" => {
            let log = world.state(facing()?.from(pos))?;
            has_tag(log.block(), "minecraft:supports_cocoa")
        }
        "MangrovePropaguleBlock" => {
            if state.get(properties::HANGING) == Some(true) {
                let above = world.state(Direction::Up.from(pos))?;
                has_tag(
                    above.block(),
                    "minecraft:supports_hanging_mangrove_propagule",
                )
            } else {
                may_place_on(world, pos, state.block(), below)?
            }
        }
        // On water or a block of the tag, with no fluid in its own cell.
        "FrogspawnBlock" => {
            let still = below.fluid_amount() == 8
                && !below.fluid_falling()
                && has_fluid_tag(below.fluid(), "minecraft:supports_frogspawn");
            (still || has_tag(below.block(), "minecraft:supports_frogspawn"))
                && world.state(pos)?.fluid() == Fluid::EMPTY
        }
        "FarmlandBlock" => {
            let above = world.state(Direction::Up.from(pos))?;
            !above.legacy_solid() || has_tag(above.block(), "minecraft:maintains_farmland")
        }
        "PathBlock" => {
            let above = world.state(Direction::Up.from(pos))?;
            !above.legacy_solid() || above.block().class() == "FenceGateBlock"
        }
        "CactusBlock" => cactus(world, pos, state, below)?,
        "SugarCaneBlock" => sugar_cane(world, pos, state, below)?,
        // The upper half stands on the lower one, the lower one on soil (`VegetationBlock`).
        survival @ ("DoublePlantBlock" | "PitcherCropBlock" | "SmallDripleafBlock"
        | "TallSeagrassBlock") => {
            if state.get(properties::HALF) == Some(properties::Half::Upper) {
                return Ok(below.block() == state.block()
                    && below.get(properties::HALF) == Some(properties::Half::Lower));
            }
            let soil = |tag| has_tag(below.block(), tag);
            match survival {
                "PitcherCropBlock" => lit(world, pos) && soil("minecraft:supports_crops"),
                // In a full block of water.
                "TallSeagrassBlock" => {
                    let here = world.state(pos)?;
                    may_place_on(world, pos, state.block(), below)?
                        && has_fluid_tag(here.fluid(), "minecraft:water")
                        && here.fluid_amount() == 8
                }
                // Any soil for plants will do under water, at its source: the water which is
                // there, not the one a state being placed would take.
                "SmallDripleafBlock" => {
                    let here = world.state(pos)?;
                    let source = here.fluid() == Fluid::WATER
                        && here.fluid_amount() == 8
                        && !here.fluid_falling();
                    soil("minecraft:supports_small_dripleaf")
                        || source && soil("minecraft:supports_vegetation")
                }
                _ => soil("minecraft:supports_vegetation"),
            }
        }
        "BasePressurePlateBlock" => held(Direction::Down, RIGID)? || held(Direction::Down, CENTER)?,
        _ => return Err(Refusal::Unsupported),
    })
}

/// `CropBlock.hasSufficientLight`.
fn lit<V: BlockView>(world: &World<V>, [x, y, z]: [i32; 3]) -> bool {
    world.view.brightness(x, y, z) >= 8
}

/// `mayPlaceOn` of the plant `block` at `pos`, `below` being the block under it.
fn may_place_on<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    block: Block,
    below: BlockState,
) -> Result<bool, Refusal> {
    let under = Direction::Down.from(pos);
    let on = |tag| has_tag(below.block(), tag);
    let sturdy = |support| world.sturdy(below, under, Direction::Up, support);
    Ok(match block.soil() {
        "VegetationBlock" => on("minecraft:supports_vegetation"),
        "CropBlock" | "PitcherCropBlock" => on("minecraft:supports_crops"),
        "StemBlock" | "AttachedStemBlock" | "NetherFungusBlock" | "NetherRootsBlock" => {
            on(block.soil_tag().ok_or(Refusal::Unsupported)?)
        }
        "NetherSproutsBlock" => on("minecraft:supports_nether_sprouts"),
        "NetherWartBlock" => on("minecraft:supports_nether_wart"),
        "AzaleaBlock" => on("minecraft:supports_azalea"),
        "WitherRoseBlock" => on("minecraft:supports_wither_rose"),
        "DryVegetationBlock" => on("minecraft:supports_dry_vegetation"),
        "MangrovePropaguleBlock" => on("minecraft:supports_mangrove_propagule"),
        "CactusFlowerBlock" => on("minecraft:support_override_cactus_flower") || sturdy(CENTER),
        "SeagrassBlock" | "TallSeagrassBlock" => {
            sturdy(FULL) && !on("minecraft:cannot_support_seagrass")
        }
        // On still water, or ice: nothing but air in its own cell.
        "LilyPadBlock" => {
            let still = below.fluid_amount() == 8
                && !below.fluid_falling()
                && has_fluid_tag(below.fluid(), "minecraft:supports_lily_pad");
            (still || on("minecraft:supports_lily_pad"))
                && world.state(pos)?.fluid() == Fluid::EMPTY
        }
        // Any top face at all, or a sturdy one.
        "SeaPickleBlock" => {
            let top = face_of(below.collision_shape(), below, under, Direction::Up);
            !top.is_empty() || sturdy(FULL)
        }
        _ => return Err(Refusal::Unsupported),
    })
}

const HORIZONTAL: [Direction; 4] = [
    Direction::North,
    Direction::South,
    Direction::West,
    Direction::East,
];

fn cactus<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    below: BlockState,
) -> Result<bool, Refusal> {
    for side in HORIZONTAL {
        let beside = world.state(side.from(pos))?;
        let lava = beside.fluid() == Fluid::LAVA;
        if beside.legacy_solid() || lava {
            return Ok(false);
        }
    }
    let soil =
        below.block() == state.block() || has_tag(below.block(), "minecraft:supports_cactus");
    Ok(soil && !world.state(Direction::Up.from(pos))?.legacy_liquid())
}

fn sugar_cane<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    below: BlockState,
) -> Result<bool, Refusal> {
    if below.block() == state.block() {
        return Ok(true);
    }
    if !has_tag(below.block(), "minecraft:supports_sugar_cane") {
        return Ok(false);
    }
    let under = Direction::Down.from(pos);
    for side in HORIZONTAL {
        let beside = world.state(side.from(under))?;
        let water = "minecraft:supports_sugar_cane_adjacently";
        if has_fluid_tag(beside.fluid(), water) || has_tag(beside.block(), water) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The first choice that holds, from the closest to the look to the farthest: `choose` returns
/// the state for a direction, or nothing if it does not suit the family.
fn first_holding<V: BlockView>(
    context: &Context<V>,
    choose: impl Fn(Direction) -> Option<Result<BlockState, Refusal>>,
) -> Result<BlockState, Refusal> {
    for towards in context.directions() {
        if let Some(state) = choose(towards) {
            let state = state?;
            if survives(context, context.pos, state)? {
                return Ok(state);
            }
        }
    }
    Err(Refusal::Denied)
}

fn horizontal(direction: Direction) -> bool {
    !matches!(direction, Direction::Down | Direction::Up)
}

/// Back to a wall, facing the player: wall torches and ladders.
pub(super) fn on_wall<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    first_holding(context, |towards| {
        let facing = towards.opposite().facing();
        horizontal(towards).then(|| with(block.default_state(), properties::FACING, facing))
    })
}

pub(super) fn ladder<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    // A ladder is not placed at the end of another one facing the same way.
    if !context.replacing {
        let face = context.used.face;
        let behind = context.state(face.opposite().from(context.pos))?;
        if behind.block() == block && behind.get(properties::FACING) == Some(face.facing()) {
            return Err(Refusal::Denied);
        }
    }
    let state = on_wall(context, block)?;
    with(state, properties::WATERLOGGED, context.water(context.pos)?)
}

pub(super) fn lantern<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    let state = first_holding(context, |towards| {
        let hanging = towards == Direction::Up;
        (!horizontal(towards)).then(|| with(block.default_state(), properties::HANGING, hanging))
    })?;
    with(state, properties::WATERLOGGED, context.water(context.pos)?)
}

/// Against the first of the logs looked at.
pub(super) fn cocoa<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    first_holding(context, |towards| {
        let state = with(block.default_state(), properties::FACING, towards.facing());
        horizontal(towards).then_some(state)
    })
}

/// Buttons and levers: on the floor, the ceiling or a wall.
pub(super) fn switch<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    use properties::Face;
    first_holding(context, |towards| {
        let (face, facing) = match towards {
            Direction::Up => (Face::Ceiling, context.horizontal()),
            Direction::Down => (Face::Floor, context.horizontal()),
            side => (Face::Wall, side.opposite()),
        };
        let state = with(block.default_state(), properties::FACE, face);
        Some(state.and_then(|state| with(state, properties::FACING, facing.facing())))
    })
}

pub(super) fn trapdoor<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    use properties::Half;
    let face = context.used.face;
    // Against the side of a block, the trapdoor follows the face and the clicked point.
    let (facing, top) = if !context.replacing && horizontal(face) {
        (face, context.click_height(context.pos) > 0.5)
    } else {
        (context.horizontal().opposite(), face != Direction::Up)
    };
    let half = if top { Half::Top } else { Half::Bottom };
    let powered = context.powered(context.pos)?;
    let state = with(block.default_state(), properties::FACING, facing.facing())?;
    let state = with(state, properties::HALF, half)?;
    let state = with(state, properties::OPEN, powered)?;
    let state = with(state, properties::POWERED, powered)?;
    with(state, properties::WATERLOGGED, context.water(context.pos)?)
}

/// The lower half of a door; the upper one is its copy.
pub(super) fn door<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    let above = Direction::Up.from(context.pos);
    if context.pos[1] >= *context.used.heights.end() || !context.replaceable(above)? {
        return Err(Refusal::Denied);
    }
    let powered = context.powered(context.pos)? || context.powered(above)?;
    let looking = context.horizontal();
    let state = with(block.default_state(), properties::FACING, looking.facing())?;
    let state = with(state, properties::HINGE, hinge(context)?)?;
    let state = with(state, properties::POWERED, powered)?;
    let state = with(state, properties::OPEN, powered)?;
    with(state, properties::HALF, properties::Half::Lower)
}

/// The hinge: away from a neighbouring door, otherwise on the side of the full blocks,
/// otherwise on the clicked side.
fn hinge<V: BlockView>(context: &Context<V>) -> Result<properties::Hinge, Refusal> {
    use properties::{Half, Hinge};
    let looking = context.horizontal();
    let right = looking.clockwise();
    let mut full = [0, 0];
    let mut door = [false, false];
    for (i, side) in [right.opposite(), right].into_iter().enumerate() {
        let beside = side.from(context.pos);
        let lower = context.state(beside)?;
        door[i] = lower.block().placement() == "DoorBlock"
            && lower.get(properties::HALF) == Some(Half::Lower);
        for state in [lower, context.state(Direction::Up.from(beside))?] {
            let cube = [[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]];
            full[i] += i32::from(state.collision_shape() == cube);
        }
    }
    let ([left_door, right_door], balance) = (door, full[1] - full[0]);
    if left_door && !right_door || balance > 0 {
        return Ok(Hinge::Right);
    }
    if right_door && !left_door || balance < 0 {
        return Ok(Hinge::Left);
    }
    let at = |axis: usize| {
        let clicked = f64::from(context.used.clicked[axis]) + f64::from(context.used.cursor[axis]);
        clicked - f64::from(context.pos[axis])
    };
    // The half of the cell the player clicked, as they look at it; the middle is left.
    let left = match looking {
        Direction::North => at(0) <= 0.5,
        Direction::South => at(0) >= 0.5,
        Direction::West => at(2) >= 0.5,
        _ => at(2) <= 0.5,
    };
    Ok(if left { Hinge::Left } else { Hinge::Right })
}
