//! `updateShape`: what a block becomes when a neighbour changes, air if it can no longer stay.
//!
//! Dispatched on the class that defines the rule, like placement. A block whose rule is missing
//! is left as it is. The ticks some rules ask for, the distance of leaves among them, are in
//! [`super::ticking`], those of fluids in [`crate::fluid`], the fall of sand in [`crate::falling`].

use std::ops::RangeInclusive;

use blazerod_data::{Block, BlockState, Property, properties};

use super::bell;
use super::chorus;
use super::concrete::hardened;
use super::context::{World, has_tag, is_snow};
use super::copper;
use super::dripleaf;
use super::family::{stair_shape, with};
use super::fire;
use super::growing;
use super::moss;
use super::multiface;
use super::note;
use super::piston;
use super::redstone;
use super::shelf;
use super::speleothem;
use super::vine;
use super::{Direction, Refusal, attach, connect, portal};
use crate::collision::BlockView;

/// The state of the block `state` at `pos` once its neighbour towards `towards` has become
/// `next`. Unchanged if the rule is missing or looks at a chunk that is not there.
pub(crate) fn update_shape(
    view: &impl BlockView,
    heights: RangeInclusive<i32>,
    pos: [i32; 3],
    state: BlockState,
    towards: Direction,
    next: BlockState,
) -> BlockState {
    let world = World { view, heights };
    shape(&world, pos, state, towards, next).unwrap_or(state)
}

/// `canSurvive`, true where the rule is not known.
pub(crate) fn can_survive(
    view: &impl BlockView,
    heights: RangeInclusive<i32>,
    pos: [i32; 3],
    state: BlockState,
) -> bool {
    attach::survives(&World { view, heights }, pos, state).unwrap_or(true)
}

fn shape<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    towards: Direction,
    next: BlockState,
) -> Result<BlockState, Refusal> {
    let block = state.block();
    let vertical = matches!(towards, Direction::Down | Direction::Up);
    let facing = || {
        let facing = state.get(properties::FACING).ok_or(Refusal::Unsupported)?;
        Ok::<_, Refusal>(Direction::of(facing))
    };
    // Air when the block loses what it hangs on, on the side `support`.
    let unless_held = |support: Direction| {
        let lost = towards == support && !attach::survives(world, pos, state)?;
        Ok(if lost { air() } else { state })
    };
    match block.shape_update() {
        "VineBlock" if towards != Direction::Down => {
            let kept = vine::updated(world, pos, state)?;
            Ok(if vine::holds(kept) { kept } else { air() })
        }
        "FenceBlock" | "IronBarsBlock" if !vertical => {
            let arm = connect::arm(towards).ok_or(Refusal::Unsupported)?;
            with(state, arm, connect::joins(world, pos, block, towards, next))
        }
        "ConcretePowderBlock" => {
            let hard = hardened(world, pos, block)?;
            Ok(hard.map_or(state, Block::default_state))
        }
        "PistonHeadBlock"
            if facing()?.opposite() == towards && !piston::head_holds(world.view, pos, state) =>
        {
            Ok(air())
        }
        "RepeaterBlock" | "ComparatorBlock"
            if towards == Direction::Down
                && !redstone::holds_diode(world.view, towards.from(pos), next) =>
        {
            Ok(air())
        }
        "RepeaterBlock" if towards.axis() != facing()?.axis() => {
            let locked = redstone::locked(world.view, pos, state);
            with(state, properties::LOCKED, locked)
        }
        "WallBlock" if towards != Direction::Down => {
            connect::wall_update(world, pos, state, towards, next)
        }
        "FenceGateBlock" if facing()?.clockwise().axis() == towards.axis() => {
            let other = world.state(towards.opposite().from(pos))?;
            let wall = |state: BlockState| has_tag(state.block(), "minecraft:walls");
            with(state, properties::IN_WALL, wall(next) || wall(other))
        }
        "StairBlock" if !vertical => {
            with(state, properties::SHAPE, stair_shape(world, pos, state)?)
        }
        "TripWireBlock" if !vertical => {
            let side = match towards {
                Direction::North => properties::NORTH,
                Direction::South => properties::SOUTH,
                Direction::West => properties::WEST,
                _ => properties::EAST,
            };
            with(state, side, redstone::string_connects(next, towards))
        }
        "TripWireHookBlock" if towards.opposite() == facing()? => {
            let held = attach::survives(world, pos, state)?;
            Ok(if held { state } else { air() })
        }
        // A coral plant or fan falls with what it stands on, or hangs on.
        "BaseCoralPlantTypeBlock" | "CoralPlantBlock" | "CoralFanBlock"
            if towards == Direction::Down =>
        {
            let held = attach::survives(world, pos, state)?;
            Ok(if held { state } else { air() })
        }
        "BaseCoralWallFanBlock" | "CoralWallFanBlock" if towards.opposite() == facing()? => {
            let held = attach::survives(world, pos, state)?;
            Ok(if held { state } else { air() })
        }
        "DoorBlock" => door(world, pos, state, towards, next),
        "ChestBlock" => chest(state, towards, next),
        "CopperChestBlock" | "WeatheringCopperChestBlock" => {
            let state = chest(state, towards, next)?;
            // The other half says what copper both are.
            let other = connected(state)
                .is_some_and(|(kind, half)| kind != properties::Type::Single && half == towards);
            Ok(if other && copper::is_chest(next.block()) {
                copper::as_block(state, next.block())
            } else {
                state
            })
        }
        "AbstractBedBlock" => bed(state, towards, next),
        // A young pitcher crop is a single block: it only asks to be held.
        "PitcherCropBlock" if !has_two_halves(state) => {
            let held = attach::survives(world, pos, state)?;
            Ok(if held { state } else { air() })
        }
        "DoublePlantBlock" | "PitcherCropBlock" | "SmallDripleafBlock" => {
            let half = state.get(properties::HALF);
            let lower = half == Some(properties::Half::Lower);
            let partner = next.block() == block && next.get(properties::HALF) != half;
            let alone = vertical && lower == (towards == Direction::Up) && !partner;
            // Whatever the side, it also goes once its support does not hold it.
            let lost = alone || !attach::survives(world, pos, state)?;
            Ok(if lost { air() } else { state })
        }
        "BaseTorchBlock" | "BasePressurePlateBlock" | "StandingSignBlock" | "BannerBlock" => {
            unless_held(Direction::Down)
        }
        "CeilingHangingSignBlock" => unless_held(Direction::Up),
        "WallTorchBlock"
        | "WallSignBlock"
        | "WallBannerBlock"
        | "RedstoneWallTorchBlock"
        | "LadderBlock"
        | "AbstractCrystalClusterBlock" => unless_held(facing()?.opposite()),
        "LanternBlock" => unless_held(match state.get(properties::HANGING) {
            Some(true) => Direction::Up,
            _ => Direction::Down,
        }),
        "FaceAttachedHorizontalDirectionalBlock" => {
            unless_held(match state.get(properties::FACE) {
                Some(properties::Face::Floor) => Direction::Down,
                Some(properties::Face::Ceiling) => Direction::Up,
                _ => facing()?.opposite(),
            })
        }
        // It ages as the cane above it (the rest is in `ticking`).
        "BambooStalkBlock" if towards == Direction::Up && next.block() == block => {
            match (state.get(properties::AGE), next.get(properties::AGE)) {
                (Some(age), Some(above)) if above > age => with(state, properties::AGE, above),
                _ => Ok(state),
            }
        }
        "BambooSaplingBlock" => {
            if !attach::survives(world, pos, state)? {
                Ok(air())
            } else if towards == Direction::Up && next.block() == Block::BAMBOO {
                Ok(Block::BAMBOO.default_state())
            } else {
                Ok(state)
            }
        }
        "GrowingPlantHeadBlock" | "GrowingPlantBodyBlock" => {
            growing::shape(world, pos, state, towards, next)
        }
        // Without its hold it waits for its tick, as it was.
        "SpeleothemBlock" if vertical => {
            use properties::Thickness;
            let tip = speleothem::tip_direction(state).ok_or(Refusal::Unsupported)?;
            if towards == tip.opposite() && !attach::survives(world, pos, state)? {
                return Ok(state);
            }
            let merged = state.get(properties::THICKNESS) == Some(Thickness::TipMerge);
            let thickness = speleothem::thickness(world, pos, block, tip, merged)?;
            with(state, properties::THICKNESS, thickness)
        }
        // Grass, podzol and mycelium under snow.
        "RedstoneWireBlock" => Ok(redstone::wire_shape(world.view, pos, state, towards, next)),
        "SnowyBlock" if towards == Direction::Up => with(state, properties::SNOWY, is_snow(next)),
        // Without its hold it waits for its tick, as it was.
        "ChorusPlantBlock" => {
            if !attach::survives(world, pos, state)? {
                return Ok(state);
            }
            let arm = chorus::arm(towards)?;
            with(state, arm, chorus::joins(towards, next))
        }
        "FireBlock" | "SoulFireBlock" => fire::shape(world, pos, state),
        "NetherPortalBlock" => Ok(portal::shape(
            world.view,
            &world.heights,
            pos,
            state,
            towards,
            next,
        )),
        "CakeBlock" | "CandleCakeBlock" => unless_held(Direction::Down),
        "BigDripleafBlock" => dripleaf::shape(world, pos, state, towards, next),
        "MossyCarpetBlock" => moss::shape(world, pos, state),
        "MultifaceBlock" => multiface::shape(state, towards, next),
        "ShelfMushroomBlock" => shelf::shape(world, pos, state, towards),
        "SporeBlossomBlock" | "HangingRootsBlock" => unless_held(Direction::Up),
        "NoteBlock" if vertical => {
            let above = match towards {
                Direction::Up => next,
                _ => world.state(Direction::Up.from(pos))?,
            };
            let below = match towards {
                Direction::Down => next,
                _ => world.state(Direction::Down.from(pos))?,
            };
            note::instrumented(state, above, below)
        }
        "BellBlock" => bell::shape(world, pos, state, towards, next),
        "CampfireBlock" if towards == Direction::Down => {
            let smoke = next.block() == Block::HAY_BLOCK;
            with(state, properties::SIGNAL_FIRE, smoke)
        }
        "HugeMushroomBlock" if next.block() == block => with(state, mushroom_face(towards), false),
        // Only the last of a strand is its tip.
        "HangingMossBlock" => {
            let below = world.state(Direction::Down.from(pos))?;
            with(state, properties::TIP, below.block() != block)
        }
        // Whatever the side. A waterlogged one also asks for its water to flow: not run.
        "CarpetBlock"
        | "SnowLayerBlock"
        | "VegetationBlock"
        | "FrogspawnBlock"
        | "SeagrassBlock"
        | "SeaPickleBlock"
        | "MangrovePropaguleBlock" => unless_held(towards),
        "CocoaBlock" if facing()? == towards => unless_held(towards),
        // Without its fruit, it is a full grown stem again.
        "AttachedStemBlock" => {
            let (stem, fruit) = block.stem().ok_or(Refusal::Unsupported)?;
            if towards == facing()? && next.block() != fruit {
                with(stem.default_state(), properties::AGE, 7)
            } else {
                unless_held(towards)
            }
        }
        _ => Ok(state),
    }
}

/// The side of a huge mushroom block towards `towards`, `true` where it has its skin.
pub(super) fn mushroom_face(towards: Direction) -> Property<bool> {
    match towards {
        Direction::Down => properties::DOWN,
        Direction::Up => properties::UP,
        Direction::North => properties::NORTH,
        Direction::South => properties::SOUTH,
        Direction::West => properties::WEST,
        Direction::East => properties::EAST,
    }
}

fn air() -> BlockState {
    Block::AIR.default_state()
}

/// `PitcherCropBlock.isDouble`.
fn has_two_halves(state: BlockState) -> bool {
    let mut properties = state.properties();
    properties.any(|p| matches!(p, ("age", "3" | "4")))
}

/// Which half of a double chest `chest` is, and where the other one is
/// (`getConnectedDirection`).
pub(crate) fn connected(chest: BlockState) -> Option<(properties::Type, Direction)> {
    let facing = Direction::of(chest.get(properties::FACING)?);
    let kind = chest.get(properties::TYPE)?;
    let towards = match kind {
        properties::Type::Left => facing.clockwise(),
        _ => facing.counter_clockwise(),
    };
    Some((kind, towards))
}

/// `ChestBlock.updateShape`: a chest takes the other half which turns to it, and is alone again
/// once its own is gone.
fn chest(state: BlockState, towards: Direction, next: BlockState) -> Result<BlockState, Refusal> {
    use properties::Type;
    let facing = |chest: BlockState| chest.get(properties::FACING);
    let (kind, other_half) = connected(state).ok_or(Refusal::Unsupported)?;
    let vertical = matches!(towards, Direction::Down | Direction::Up);
    let joins_with = next.block() == state.block()
        || copper::is_chest(state.block()) && copper::is_chest(next.block());
    if joins_with && !vertical {
        let theirs = connected(next).ok_or(Refusal::Unsupported)?;
        let joins = kind == Type::Single
            && theirs.0 != Type::Single
            && facing(state) == facing(next)
            && theirs.1 == towards.opposite();
        if joins {
            let kind = match theirs.0 {
                Type::Left => Type::Right,
                _ => Type::Left,
            };
            return with(state, properties::TYPE, kind);
        }
    } else if other_half == towards {
        return with(state, properties::TYPE, Type::Single);
    }
    Ok(state)
}

/// Half a bed goes without the other one, and is as occupied as it is.
fn bed(state: BlockState, towards: Direction, next: BlockState) -> Result<BlockState, Refusal> {
    let read = |bed: BlockState| {
        let facing = Direction::of(bed.get(properties::FACING)?);
        Some((bed.get(properties::PART)?, facing))
    };
    let (part, facing) = read(state).ok_or(Refusal::Unsupported)?;
    let other = match part {
        properties::Part::Foot => facing,
        properties::Part::Head => facing.opposite(),
    };
    if towards != other {
        return Ok(state);
    }
    match next.get(properties::OCCUPIED) {
        Some(occupied)
            if next.block() == state.block() && next.get(properties::PART) != Some(part) =>
        {
            with(state, properties::OCCUPIED, occupied)
        }
        _ => Ok(air()),
    }
}

/// A door half copies the other one; alone, or without its floor, it goes.
fn door<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    towards: Direction,
    next: BlockState,
) -> Result<BlockState, Refusal> {
    use properties::Half;
    let half = state.get(properties::HALF).ok_or(Refusal::Unsupported)?;
    let lower = half == Half::Lower;
    let vertical = matches!(towards, Direction::Down | Direction::Up);
    if vertical && lower == (towards == Direction::Up) {
        let door = next.block().shape_update() == "DoorBlock";
        return match next.get(properties::HALF) {
            Some(other) if door && other != half => with(next, properties::HALF, half),
            _ => Ok(air()),
        };
    }
    let lost = lower && towards == Direction::Down && !attach::survives(world, pos, state)?;
    Ok(if lost { air() } else { state })
}
