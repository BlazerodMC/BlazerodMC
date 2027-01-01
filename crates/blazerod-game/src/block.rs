//! Placing a block: the exact position and state of vanilla (`BlockItem.place`), writing nothing.
//!
//! In order: the clicked block is replaced if it agrees to it, otherwise the cell in front of
//! its face must agree (`BlockPlaceContext`); the state comes from the block's family
//! (`getStateForPlacement`); it must hold there (`canSurvive`) and cover no entity
//! (`isUnobstructed`).
//!
//! A family is the vanilla class that defines a rule, extracted by `cargo xtask vanilla`: a
//! subclass that overrides it is another family. A family that is not implemented is refused
//! ([`Refusal::Unsupported`]), never placed in a default state.
//!
//! Placement only returns the state of the placed block: updating the neighbours, `onPlace` and
//! the ticks it schedules (falling, water) are left to the caller.

mod attach;
pub(crate) mod bell;
mod bonemeal;
pub(crate) mod bubble;
#[cfg(test)]
pub(crate) mod cases;
mod chorus;
mod concrete;
mod connect;
mod context;
pub(crate) use context::horizontal;
pub(crate) mod copper;
mod coral;
mod dripleaf;
mod scaffolding;
pub(crate) use context::{covers, has_tag};
pub(crate) use growing::placed_age;
mod family;
mod fire;
mod growing;
mod moss;
mod multiface;
pub(crate) mod note;
pub(crate) mod piston;
pub(crate) mod portal;
pub(crate) mod rail;
mod random;
pub(crate) mod redstone;
pub(crate) use redstone::is_lightning_rod;
mod shelf;
pub(crate) mod shelves;
mod signs;
mod speleothem;
#[cfg(test)]
mod tests;
mod ticking;
mod tilt;
mod update;
mod used;
mod vine;

use std::ops::RangeInclusive;

use blazerod_data::{Block, Item, properties};

pub use blazerod_data::BlockState;

use crate::collision::{BlockView, Bounds};
use crate::world_change::MAX_CHUNK;
pub(crate) use bonemeal::bonemeal;
pub(crate) use concrete::solidified;
use context::Context;
pub(crate) use context::{is_water_at, is_water_source};
pub(crate) use fire::{FireWorld, Surroundings, lava as lava_tick, tick as fire_tick};

/// `BaseFireBlock.canBePlacedAt`, the portals apart ([`portal_fire_at`]): the fire which may be
/// lit at `pos`.
pub(crate) fn fire_at(
    view: &impl BlockView,
    heights: RangeInclusive<i32>,
    pos: [i32; 3],
) -> Option<BlockState> {
    let world = context::World { view, heights };
    let there = world.state(pos).ok()?;
    let fire = fire::state_at(&world, pos).ok()?;
    let holds = fire::survives(&world, pos, fire) == Ok(true);
    (there.block() != Block::VOID_AIR && there.air() && holds).then_some(fire)
}

/// The other half of `canBePlacedAt`: fire which holds on nothing may still be lit beside
/// obsidian, in a frame which it makes a portal of.
pub(crate) fn portal_fire_at(
    view: &impl BlockView,
    heights: RangeInclusive<i32>,
    pos: [i32; 3],
) -> Option<BlockState> {
    let world = context::World {
        view,
        heights: heights.clone(),
    };
    let air = world.state(pos).ok()?.air();
    let beside = Direction::ALL.iter().any(|side| {
        let there = world.state(side.from(pos));
        there.is_ok_and(|state| has_tag(state.block(), "minecraft:nether_portal_frame"))
    });
    if !(air && beside && portal::Shape::unlit(view, &heights, pos).is_some()) {
        return None;
    }
    fire::state_at(&world, pos).ok()
}

pub(crate) use fire::place as place_fire;
pub(crate) use moss::topper;
pub(crate) use random::{Sky, light_now, random_tick};

/// The age a body turned into a head draws.
pub(crate) fn aged_head(
    old: BlockState,
    new: BlockState,
    random: &mut dyn blazerod_worldgen::random::RandomSource,
) -> BlockState {
    growing::aged_head(old, new, random)
}
pub(crate) use ticking::{Ticked, asks_tick, is_stalactite, tick, tick_delay};
pub(crate) use update::{can_survive, connected, update_shape};
pub(crate) use used::{burst, held_down, used};

/// The level event, with its data, of a block which is heard or seen as it is written
/// (`onPlace` of the sniffer egg and of the turtle egg), from what it stands on.
pub(crate) fn placed_event<V: BlockView>(
    view: &V,
    [x, y, z]: [i32; 3],
    state: BlockState,
) -> Option<(i32, i32)> {
    let (event, data, ground) = match state.block() {
        Block::SNIFFER_EGG => (3009, 0, "minecraft:sniffer_egg_hatch_boost"),
        Block::TURTLE_EGG => (2012, 15, "minecraft:sand"),
        _ => return None,
    };
    let below = view.block_state(x, y.checked_sub(1)?, z)?;
    context::has_tag(below.block(), ground).then_some((event, data))
}

/// A face or an orientation, ordered as in vanilla and the `use_item_on` packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

/// An item used on a face of a block.
#[derive(Debug, Clone)]
pub struct Use<'a> {
    pub item: Item,
    /// The clicked block.
    pub clicked: [i32; 3],
    pub face: Direction,
    /// The clicked point from the corner of `clicked`, as in the packet.
    pub cursor: [f32; 3],
    /// Whether the player sneaks (`isSecondaryUseActive`).
    pub sneaking: bool,
    /// The player's rotation, in degrees.
    pub yaw: f32,
    pub pitch: f32,
    /// The build heights of the world.
    pub heights: RangeInclusive<i32>,
    /// The boxes of the entities that block a placement (`blocksBuilding`), the placer included.
    pub entities: &'a [Bounds],
}

/// What the placement would write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub pos: [i32; 3],
    pub state: BlockState,
    /// The upper half of a door or of a tall plant, to be written one block above `pos`.
    pub above: Option<BlockState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Vanilla would place nothing.
    Denied,
    /// Vanilla might place something: the rule is not implemented.
    Unsupported,
}

/// What vanilla would place. A chunk missing from `view` where the rule looks refuses the
/// placement.
pub fn place(view: &impl BlockView, used: &Use) -> Result<Placed, Refusal> {
    let item = used.item.block_item().ok_or(Refusal::Denied)?;
    let mut context = Context::new(view, used)?;
    let state = match (item.class, item.wall) {
        ("ScaffoldingBlockItem", _) => {
            scaffolding::aim(&mut context)?;
            scaffolding::placed(&context)?
        }
        ("BlockItem" | "DoubleHighBlockItem" | "PlaceOnFluidBlockItem" | "SolidBucketItem", _) => {
            let state = candidate(&context, item.block)?.ok_or(Refusal::Denied)?;
            if !attach::survives(&context, context.pos, state)? {
                return Err(Refusal::Denied);
            }
            state
        }
        // A head only adds its name to what its class places.
        (
            "StandingAndWallBlockItem" | "BannerItem" | "HangingSignItem" | "PlayerHeadItem",
            Some((wall, attachment)),
        ) => standing_or_wall(&context, item.block, wall, attachment)?,
        _ => return Err(Refusal::Unsupported),
    };
    let pos = context.pos;
    // `Level.setBlock` refuses outside the world.
    let outside = [pos[0], pos[2]]
        .iter()
        .any(|&c| (c >> 4).unsigned_abs() > MAX_CHUNK);
    // Scaffolding has no shape as it is placed: nobody is in its way.
    let obstructed = state.block() != Block::SCAFFOLDING && context.obstructed(state);
    if obstructed || outside || !used.heights.contains(&pos[1]) {
        return Err(Refusal::Denied);
    }
    // `setPlacedBy`: the other half of a door or of a tall plant.
    let tall = ["DoorBlock", "DoublePlantBlock", "SmallDripleafBlock"];
    let above = state
        .set(properties::HALF, properties::Half::Upper)
        .filter(|_| tall.contains(&state.block().placement()));
    let above = match above {
        Some(upper) if state.block().placement() != "DoorBlock" => {
            let at = Direction::Up.from(pos);
            Some(family::watered_by_any(&context, at, upper)?)
        }
        other => other,
    };
    Ok(Placed { pos, state, above })
}

/// The state the family of `block` offers, `None` if it has none here.
fn candidate<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<Option<BlockState>, Refusal> {
    match family::state(context, block) {
        Ok(state) => Ok(Some(state)),
        Err(Refusal::Denied) => Ok(None),
        Err(unsupported) => Err(unsupported),
    }
}

/// `StandingAndWallBlockItem`: standing or on the wall, after the first looking direction in
/// which one of the two holds.
fn standing_or_wall<V: BlockView>(
    context: &Context<V>,
    standing: Block,
    wall: Block,
    attachment: u8,
) -> Result<BlockState, Refusal> {
    let attachment = *Direction::ALL
        .get(usize::from(attachment))
        .ok_or(Refusal::Unsupported)?;
    let wall = candidate(context, wall)?;
    for towards in context.directions() {
        if towards == attachment.opposite() {
            continue;
        }
        let state = if towards == attachment {
            candidate(context, standing)?
        } else {
            wall
        };
        if let Some(state) = state
            && attach::survives(context, context.pos, state)?
        {
            return Ok(state);
        }
    }
    Err(Refusal::Denied)
}
