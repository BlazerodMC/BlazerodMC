//! `getStateForPlacement`, by family.

use blazerod_data::{Block, BlockState, Fluid, Property, PropertyValue, properties};

use super::bell;
use super::concrete::{self, hardened};
use super::context::{self, Context, FULL, World, has_tag, is_snow, is_water_at};
use super::copper;
use super::growing;
use super::note;
use super::rail;
use super::redstone;
use super::speleothem;
use super::ticking::leaf_distance;
use super::update;
use super::update::mushroom_face;
use super::vine;
use super::{Direction, Refusal, attach, chorus, connect, dripleaf, moss, multiface, shelf, signs};
use crate::collision::BlockView;
use crate::container;

#[cfg(test)]
mod tests;

/// `Unsupported` if the block lacks the property: the family is not the one we think.
pub(super) fn with<T: PropertyValue>(
    state: BlockState,
    property: Property<T>,
    value: T,
) -> Result<BlockState, Refusal> {
    state.set(property, value).ok_or(Refusal::Unsupported)
}

pub(super) fn state<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    let pos = context.pos;
    let face = context.used.face;
    let base = block.default_state();
    let watered = |state| with(state, properties::WATERLOGGED, context.water(pos)?);
    let facing = |direction: Direction| with(base, properties::FACING, direction.facing());
    let away = || facing(context.horizontal().opposite());
    match block.placement() {
        "Block" | "PitcherCropBlock" => Ok(base),
        "BigDripleafBlock" => dripleaf::placement(context),
        "MossyCarpetBlock" => moss::placement(context),
        "GrowingPlantBlock" | "KelpBlock" => growing::placement(context, block),
        "MultifaceBlock" => multiface::placement(context, block),
        "ShelfMushroomBlock" => shelf::placement(context, block),
        "ShelfBlock" => watered(with(away()?, properties::POWERED, context.powered(pos)?)?),
        "BarrierBlock" | "HeavyCoreBlock" | "MangroveRootsBlock" | "HangingRootsBlock"
        | "SculkSensorBlock" | "SculkShriekerBlock" => watered(base),
        // In place of water too, whatever its level.
        "ConcretePowderBlock" => {
            let replaced = is_water_at(context.state(pos)?);
            let hard = if replaced {
                Some(concrete::concrete(block)?)
            } else {
                hardened(context, pos, block)?
            };
            Ok(hard.map_or(base, Block::default_state))
        }
        // Any full water, falling too.
        "ConduitBlock" => {
            let full = full_water(context.state(pos)?);
            with(base, properties::WATERLOGGED, full)
        }
        "CalibratedSculkSensorBlock" | "DecoratedPotBlock" => {
            watered(facing(context.horizontal())?)
        }
        "DriedGhastBlock" | "CopperGolemStatueBlock" => watered(away()?),
        "NoteBlock" => {
            let above = context.state(Direction::Up.from(pos))?;
            let below = context.state(Direction::Down.from(pos))?;
            note::instrumented(base, above, below)
        }
        "BellBlock" => bell_placement(context, pos, base),
        "CampfireBlock" => {
            let below = context.state(Direction::Down.from(pos))?;
            let smoke = below.block() == Block::HAY_BLOCK;
            let state = watered(facing(context.horizontal())?)?;
            let state = with(state, properties::SIGNAL_FIRE, smoke)?;
            with(state, properties::LIT, !context.water(pos)?)
        }
        // Away from a rod which points at it.
        "EndRodBlock" => {
            let behind = context.state(face.opposite().from(pos))?;
            let pointed =
                behind.block() == block && behind.get(properties::FACING) == Some(face.facing());
            facing(if pointed { face.opposite() } else { face })
        }
        "JukeboxBlock" => {
            let above = context.state(Direction::Up.from(pos))?;
            with(base, properties::PLAYLIST_MODE, playlist(above))
        }
        // Between two logs it wakes or sleeps with the time of day, which is not read here.
        "CreakingHeartBlock" => {
            let logs = |towards: Direction| {
                let next = context.state(towards.from(pos))?;
                let along = next.get(properties::AXIS) == Some(face.axis());
                Ok::<_, Refusal>(along && has_tag(next.block(), "minecraft:pale_oak_logs"))
            };
            let [from, to] = match face {
                Direction::Down | Direction::Up => [Direction::Down, Direction::Up],
                Direction::North | Direction::South => [Direction::North, Direction::South],
                Direction::West | Direction::East => [Direction::West, Direction::East],
            };
            if logs(from)? && logs(to)? {
                return Err(Refusal::Unsupported);
            }
            with(base, properties::AXIS, face.axis())
        }
        "CandleBlock" => match one_more(context, block, properties::CANDLES)? {
            Some(state) => Ok(state),
            None => watered(base),
        },
        "TripWireBlock" => Direction::ALL
            .into_iter()
            .filter(|towards| !matches!(towards, Direction::Down | Direction::Up))
            .try_fold(base, |state, towards| {
                let next = context.state(towards.from(pos))?;
                let side = match towards {
                    Direction::North => properties::NORTH,
                    Direction::South => properties::SOUTH,
                    Direction::West => properties::WEST,
                    _ => properties::EAST,
                };
                with(state, side, redstone::string_connects(next, towards))
            }),
        // Out of the first wall looked at which holds it.
        "TripWireHookBlock" => {
            for towards in context.directions() {
                if matches!(towards, Direction::Down | Direction::Up) {
                    continue;
                }
                let state = with(base, properties::FACING, towards.opposite().facing())?;
                if attach::survives(context, pos, state)? {
                    return Ok(state);
                }
            }
            Err(Refusal::Denied)
        }
        // The full blocks of coral are the same in water or out.
        "CoralBlock" => Ok(base),
        // In water only where it is full, falling too.
        "BaseCoralPlantTypeBlock" => {
            let full = full_water(context.state(pos)?);
            with(base, properties::WATERLOGGED, full)
        }
        // Out of the first wall looked at which holds it.
        "BaseCoralWallFanBlock" => {
            let full = full_water(context.state(pos)?);
            let state = with(base, properties::WATERLOGGED, full)?;
            for towards in context.directions() {
                if matches!(towards, Direction::Down | Direction::Up) {
                    continue;
                }
                let state = with(state, properties::FACING, towards.opposite().facing())?;
                if attach::survives(context, pos, state)? {
                    return Ok(state);
                }
            }
            Err(Refusal::Denied)
        }
        "TurtleEggBlock" => Ok(one_more(context, block, properties::EGGS)?.unwrap_or(base)),
        "SnowLayerBlock" => Ok(one_more(context, block, properties::LAYERS)?.unwrap_or(base)),
        "HugeMushroomBlock" => Direction::ALL.into_iter().try_fold(base, |state, towards| {
            let next = context.state(towards.from(pos))?;
            with(state, mushroom_face(towards), next.block() != block)
        }),
        // Under what would turn it into dirt, it is dirt already.
        "FarmlandBlock" | "PathBlock" => {
            if attach::survives(context, pos, base)? {
                Ok(base)
            } else {
                Ok(Block::DIRT.default_state())
            }
        }
        "SkullBlock" => {
            let powered = redstone::has_neighbor_signal(context.view, pos);
            let turns = f64::from(context.used.yaw) * 16.0 / 360.0;
            let segment = ((turns + 0.5).floor() as i64).rem_euclid(16) as u8;
            let state = with(base, properties::POWERED, powered)?;
            with(state, properties::ROTATION, segment)
        }
        // Out of the first wall looked at which is there.
        "WallSkullBlock" => {
            let powered = redstone::has_neighbor_signal(context.view, pos);
            let state = with(base, properties::POWERED, powered)?;
            for towards in context.directions() {
                let flat = !matches!(towards, Direction::Down | Direction::Up);
                if flat && !context.replaceable(towards.from(pos))? {
                    let facing = towards.opposite().facing();
                    return with(state, properties::FACING, facing);
                }
            }
            Err(Refusal::Denied)
        }
        "RedstoneLampBlock" => {
            let lit = redstone::has_neighbor_signal(context.view, pos);
            with(base, properties::LIT, lit)
        }
        "RedstoneWireBlock" => Ok(redstone::placed_wire(context.view, pos)),
        "BaseRailBlock" => watered(rail::placed(base, context.horizontal())?),
        "DiodeBlock" => away(),
        "RepeaterBlock" => {
            let state = away()?;
            let locked = redstone::locked(context.view, pos, state);
            with(state, properties::LOCKED, locked)
        }
        "SnowyBlock" => {
            let above = context.state(Direction::Up.from(pos))?;
            with(base, properties::SNOWY, is_snow(above))
        }
        "VineBlock" => vine::placement(context),
        "RotatedPillarBlock" | "InfestedRotatedPillarBlock" => {
            with(base, properties::AXIS, face.axis())
        }
        "ChainBlock" => watered(with(base, properties::AXIS, face.axis())?),
        "WaterloggedTransparentBlock" => watered(base),
        "SlabBlock" => slab(context, block),
        "StairBlock" => watered(stairs(context, base)?),
        "LeavesBlock" => {
            let state = with(base, properties::PERSISTENT, true)?;
            with(
                watered(state)?,
                properties::DISTANCE,
                leaf_distance(context, pos)?,
            )
        }
        "AbstractFurnaceBlock"
        | "GlazedTerracottaBlock"
        | "BeehiveBlock"
        | "LoomBlock"
        | "StonecutterBlock"
        | "CarvedPumpkinBlock"
        | "ChiseledBookShelfBlock"
        | "LecternBlock"
        | "EndPortalFrameBlock"
        | "VaultBlock" => away(),
        "EnderChestBlock" => watered(away()?),
        "ChestBlock" => watered(chest(context, base)?),
        "CopperChestBlock" | "WeatheringCopperChestBlock" => watered(copper_chest(context, base)?),
        "AnvilBlock" => facing(context.horizontal().clockwise()),
        "DispenserBlock" | "BarrelBlock" => facing(context.looking()[0].opposite()),
        "ObserverBlock" => facing(context.looking()[0]),
        "CrafterBlock" => crafter(context, base),
        "AbstractBedBlock" => {
            let towards = context.horizontal();
            match context.replaceable(towards.from(pos))? {
                true => facing(towards),
                false => Err(Refusal::Denied),
            }
        }
        "PistonBaseBlock" => facing(context.looking()[0].opposite()),
        "HopperBlock" => {
            // Downwards under a block as well as on top of one: a hopper does not pour upwards.
            facing(match face {
                Direction::Down => Direction::Down,
                side => side.opposite(),
            })
        }
        "ShulkerBoxBlock" => facing(face),
        "LightningRodBlock" | "AbstractCrystalClusterBlock" => watered(facing(face)?),
        "SpeleothemBlock" => speleothem_piece(context, base),
        "IcicleBlock" => {
            let piece = speleothem_piece(context, base)?;
            let tip = speleothem::tip_direction(piece).ok_or(Refusal::Unsupported)?;
            let start = speleothem::starts(context, context.pos, block, tip)?;
            with(piece, properties::ATTACHED, start)
        }
        "ChorusPlantBlock" => chorus::connected(|at| context.state(at), context.pos, base),
        "FenceBlock" | "IronBarsBlock" => watered(connect::post(context, block)?),
        "WallBlock" => connect::wall(context, block),
        "FenceGateBlock" => connect::fence_gate(context, block),
        "DoorBlock" => attach::door(context, block),
        "StandingSignBlock" | "BannerBlock" => signs::standing(context, block),
        "WallSignBlock" | "WallBannerBlock" => signs::on_wall(context, block),
        "CeilingHangingSignBlock" => signs::ceiling(context, block),
        // It holds where this finds it (`canPlace`).
        "WallHangingSignBlock" => signs::wall_hanging(context, block),
        "TrapDoorBlock" => attach::trapdoor(context, block),
        "WallTorchBlock" => attach::on_wall(context, block),
        // That of the plain wall torch, of which only the orientation is kept.
        "RedstoneWallTorchBlock" => attach::on_wall(context, block),
        "LadderBlock" => attach::ladder(context, block),
        "LanternBlock" => attach::lantern(context, block),
        "FaceAttachedHorizontalDirectionalBlock" => attach::switch(context, block),
        "DoublePlantBlock" => {
            room_above(context)?;
            Ok(base)
        }
        "SmallDripleafBlock" => {
            room_above(context)?;
            with(watered_by_any(context, pos, base)?, properties::FACING, {
                context.horizontal().opposite().facing()
            })
        }
        "SeagrassBlock" => {
            let replaced = context.state(pos)?;
            full_water(replaced).then_some(base).ok_or(Refusal::Denied)
        }
        "MangrovePropaguleBlock" => with(watered(base)?, properties::AGE, 4),
        "BambooStalkBlock" => bamboo(context, base),
        "CocoaBlock" => attach::cocoa(context, block),
        "FlowerBedBlock" => segment(context, block, properties::FLOWER_AMOUNT),
        "LeafLitterBlock" => segment(context, block, properties::SEGMENT_AMOUNT),
        "SeaPickleBlock" => {
            let replaced = context.state(pos)?;
            match replaced.get(properties::PICKLES) {
                Some(count) if replaced.block() == block => {
                    with(replaced, properties::PICKLES, (count + 1).min(4))
                }
                _ => watered(base),
            }
        }
        _ => Err(Refusal::Unsupported),
    }
}

/// The block of the cell with one more of what it counts, if it is this one. A full one is not
/// replaceable, so it is never asked.
fn one_more<V: BlockView>(
    context: &Context<V>,
    block: Block,
    count: Property<u8>,
) -> Result<Option<BlockState>, Refusal> {
    let replaced = context.state(context.pos)?;
    if replaced.block() != block {
        return Ok(None);
    }
    let more = replaced.get(count).ok_or(Refusal::Unsupported)? + 1;
    with(replaced, count, more).map(Some)
}

/// `BellBlock.getStateForPlacement`: on the floor or the ceiling which is clicked, else against
/// the wall, between two if both hold, else on the floor, else under the ceiling.
fn bell_placement<V: BlockView>(
    context: &Context<V>,
    pos: [i32; 3],
    base: BlockState,
) -> Result<BlockState, Refusal> {
    use properties::Attachment::{Ceiling, DoubleWall, Floor, SingleWall};
    let face = context.used.face;
    let held = |state| {
        let holds = bell::survives(&context.world, pos, state)?;
        Ok::<_, Refusal>(holds.then_some(state))
    };
    if matches!(face, Direction::Down | Direction::Up) {
        let attachment = if face == Direction::Down {
            Ceiling
        } else {
            Floor
        };
        let state = with(base, properties::ATTACHMENT, attachment)?;
        let state = with(state, properties::FACING, context.horizontal().facing())?;
        return held(state)?.ok_or(Refusal::Denied);
    }
    let sturdy = |towards: Direction| {
        let at = towards.from(pos);
        let next = context.state(at)?;
        Ok::<_, Refusal>(context.world.sturdy(next, at, towards.opposite(), FULL))
    };
    let double = sturdy(face)? && sturdy(face.opposite())?;
    let state = with(base, properties::FACING, face.opposite().facing())?;
    let attachment = if double { DoubleWall } else { SingleWall };
    if let Some(wall) = held(with(state, properties::ATTACHMENT, attachment)?)? {
        return Ok(wall);
    }
    let attachment = if sturdy(Direction::Down)? {
        Floor
    } else {
        Ceiling
    };
    held(with(state, properties::ATTACHMENT, attachment)?)?.ok_or(Refusal::Denied)
}

/// `JukeboxBlockEntity.isInPlaylistMode`: a single container of the tag above.
fn playlist(above: BlockState) -> bool {
    has_tag(above.block(), "minecraft:jukebox_containers")
        && container::kind(above.block()).is_some()
        && !matches!(
            above.get(properties::TYPE),
            Some(properties::Type::Left | properties::Type::Right)
        )
}

/// A plant of two blocks needs the cell above (`DoublePlantBlock`).
/// `SpeleothemBlock.getStateForPlacement`: away from where the player looks, up or down, else
/// the other way round, joined to an opposing tip unless sneaking.
fn speleothem_piece<V: BlockView>(
    context: &Context<V>,
    base: BlockState,
) -> Result<BlockState, Refusal> {
    let looking = match context.used.pitch < 0.0 {
        true => Direction::Down,
        false => Direction::Up,
    };
    let holds = |tip| speleothem::holds(context, context.pos, base.block(), tip);
    let tip = match holds(looking)? {
        true => looking,
        false if holds(looking.opposite())? => looking.opposite(),
        false => return Err(Refusal::Denied),
    };
    let merge = !context.used.sneaking;
    let thickness = speleothem::thickness(context, context.pos, base.block(), tip, merge)?;
    let vertical = match tip {
        Direction::Up => properties::VerticalDirection::Up,
        _ => properties::VerticalDirection::Down,
    };
    let piece = with(base, properties::VERTICAL_DIRECTION, vertical)?;
    let piece = with(piece, properties::THICKNESS, thickness)?;
    let wet = context.water(context.pos)?;
    with(piece, properties::WATERLOGGED, wet)
}

fn room_above<V: BlockView>(context: &Context<V>) -> Result<(), Refusal> {
    let above = Direction::Up.from(context.pos);
    if context.pos[1] < *context.used.heights.end() && context.replaceable(above)? {
        Ok(())
    } else {
        Err(Refusal::Denied)
    }
}

pub(super) fn full_water(state: BlockState) -> bool {
    context::has_fluid_tag(state.fluid(), "minecraft:water") && state.fluid_amount() == 8
}

/// `copyWaterloggedFrom`: any water at `pos` will do.
pub(super) fn watered_by_any<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<BlockState, Refusal> {
    let water = context::has_fluid_tag(world.state(pos)?.fluid(), "minecraft:water");
    Ok(state.set(properties::WATERLOGGED, water).unwrap_or(state))
}

fn bamboo<V: BlockView>(context: &Context<V>, base: BlockState) -> Result<BlockState, Refusal> {
    let pos = context.pos;
    let below = context.state(Direction::Down.from(pos))?;
    let dry = context.state(pos)?.fluid() == Fluid::EMPTY;
    if !dry || !context::has_tag(below.block(), "minecraft:supports_bamboo") {
        return Err(Refusal::Denied);
    }
    let age = |state: BlockState| state.get(properties::AGE).unwrap_or(0);
    if below.block() == Block::BAMBOO_SAPLING {
        return with(base, properties::AGE, 0);
    }
    if below.block() == Block::BAMBOO {
        return with(base, properties::AGE, age(below).min(1));
    }
    let above = context.state(Direction::Up.from(pos))?;
    if above.block() == Block::BAMBOO {
        with(base, properties::AGE, age(above))
    } else {
        Ok(Block::BAMBOO_SAPLING.default_state())
    }
}

/// `SegmentableBlock`: one more segment in the cell, or a first one facing the player.
fn segment<V: BlockView>(
    context: &Context<V>,
    block: Block,
    amount: Property<u8>,
) -> Result<BlockState, Refusal> {
    let replaced = context.state(context.pos)?;
    if replaced.block() == block {
        let count = replaced.get(amount).ok_or(Refusal::Unsupported)?;
        return with(replaced, amount, (count + 1).min(4));
    }
    let facing = context.horizontal().opposite().facing();
    with(block.default_state(), properties::FACING, facing)
}

/// `CopperChestBlock.getStateForPlacement`: a chest which joins another agrees with it on what
/// copper they are.
fn copper_chest<V: BlockView>(
    context: &Context<V>,
    base: BlockState,
) -> Result<BlockState, Refusal> {
    let placed = chest(context, base)?;
    let Some((kind, towards)) = update::connected(placed) else {
        return Ok(placed);
    };
    if kind == properties::Type::Single {
        return Ok(placed);
    }
    let other = context.state(towards.from(context.pos))?;
    Ok(copper::agreed(placed, other))
}

/// `ChestBlock.getStateForPlacement`: alone, or half of a double chest.
fn chest<V: BlockView>(context: &Context<V>, base: BlockState) -> Result<BlockState, Refusal> {
    use properties::Type;
    let (facing, kind) = match partner(context, base.block())? {
        Some((side, facing)) if side == facing.clockwise() => (facing, Type::Left),
        Some((_, facing)) => (facing, Type::Right),
        None => (context.horizontal().opposite(), Type::Single),
    };
    let state = with(base, properties::FACING, facing.facing())?;
    with(state, properties::TYPE, kind)
}

/// The chest the placed one joins: the side it is on and where both face. Sneaking, only the
/// chest clicked on a side of it can be joined, and it gives the facing; otherwise a neighbour
/// on either hand which faces as the placed one will.
fn partner<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<Option<(Direction, Direction)>, Refusal> {
    // Where the chest of `block` on the side `side` faces, if it is not yet double.
    let single = |side: Direction| {
        let state = context.state(side.from(context.pos))?;
        // `chestCanConnectTo`: any copper chest takes any other.
        let joins =
            state.block() == block || copper::is_chest(block) && copper::is_chest(state.block());
        let alone = joins && state.get(properties::TYPE) == Some(properties::Type::Single);
        let facing = state.get(properties::FACING).filter(|_| alone);
        Ok::<_, Refusal>(facing.map(Direction::of))
    };
    if context.used.sneaking {
        let face = context.used.face;
        if matches!(face, Direction::Down | Direction::Up) {
            return Ok(None);
        }
        let side = face.opposite();
        let facing = single(side)?.filter(|facing| facing.axis() != face.axis());
        return Ok(facing.map(|facing| (side, facing)));
    }
    let facing = context.horizontal().opposite();
    for side in [facing.clockwise(), facing.counter_clockwise()] {
        if single(side)? == Some(facing) {
            return Ok(Some((side, facing)));
        }
    }
    Ok(None)
}

fn slab<V: BlockView>(context: &Context<V>, block: Block) -> Result<BlockState, Refusal> {
    let replaced = context.state(context.pos)?;
    let (state, kind, water) = if replaced.block() == block {
        (replaced, properties::Type::Double, false)
    } else {
        let kind = if context.upper_half() {
            properties::Type::Top
        } else {
            properties::Type::Bottom
        };
        (block.default_state(), kind, context.water(context.pos)?)
    };
    let state = with(state, properties::TYPE, kind)?;
    with(state, properties::WATERLOGGED, water)
}

/// The front of a crafter towards who places it; its top up, or as they look if the front is
/// up or down.
fn crafter<V: BlockView>(context: &Context<V>, base: BlockState) -> Result<BlockState, Refusal> {
    let front = context.looking()[0].opposite();
    let top = match front {
        Direction::Down => context.horizontal().opposite(),
        Direction::Up => context.horizontal(),
        _ => Direction::Up,
    };
    let name = |side: Direction| side.facing().name();
    let orientation = format!("{}_{}", name(front), name(top));
    let state = base.with_property("orientation", &orientation);
    let state = state.ok_or(Refusal::Unsupported)?;
    with(state, properties::TRIGGERED, context.powered(context.pos)?)
}

/// The orientation and half of a stair.
#[derive(Clone, Copy)]
struct Stair {
    facing: properties::Facing,
    half: properties::Half,
}

fn stair(state: BlockState) -> Option<Stair> {
    (state.block().placement() == "StairBlock").then_some(())?;
    Some(Stair {
        facing: state.get(properties::FACING)?,
        half: state.get(properties::HALF)?,
    })
}

/// A placed stair takes a corner shape with the one behind, otherwise with the one in front.
fn stairs<V: BlockView>(context: &Context<V>, base: BlockState) -> Result<BlockState, Refusal> {
    use properties::Half;
    let looking = context.horizontal();
    let half = if context.upper_half() {
        Half::Top
    } else {
        Half::Bottom
    };
    let state = with(base, properties::FACING, looking.facing())?;
    let state = with(state, properties::HALF, half)?;
    let shape = stair_shape(context, context.pos, state)?;
    with(state, properties::SHAPE, shape)
}

/// `StairBlock.getStairsShape` of the stair `state` at `pos`.
pub(super) fn stair_shape<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<properties::Shape, Refusal> {
    use properties::Shape;
    let own = stair(state).ok_or(Refusal::Unsupported)?;
    let looking = Direction::of(own.facing);
    let beside = |direction: Direction| world.state(direction.from(pos)).map(stair);
    let left = looking.clockwise().opposite();
    let mut shape = Shape::Straight;
    for (side, outer) in [(looking, true), (looking.opposite(), false)] {
        let Some(other) = beside(side)? else {
            continue;
        };
        let turned = [looking.clockwise(), left]
            .into_iter()
            .find(|d| d.facing() == other.facing);
        let Some(turned) = turned.filter(|_| other.half == own.half) else {
            continue;
        };
        // No corner if the stair on that side already continues the one being placed.
        let check = if outer { turned.opposite() } else { turned };
        let continued =
            beside(check)?.is_some_and(|next| next.facing == own.facing && next.half == own.half);
        if continued {
            continue;
        }
        shape = match (outer, turned == left) {
            (true, true) => Shape::OuterLeft,
            (true, false) => Shape::OuterRight,
            (false, true) => Shape::InnerLeft,
            (false, false) => Shape::InnerRight,
        };
        break;
    }
    Ok(shape)
}
