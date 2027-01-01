//! The respawn point of a player (`ServerPlayer.RespawnConfig`) and where one stands up beside a
//! bed (`AbstractBedBlock.findStandUpPosition`, `DismountHelper`).

use blazerod_data::{Block, BlockState, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::{BlockPos, Identifier};

use crate::block::Direction;
use crate::collision::{BlockView, Bounds, Collider, Mover};
use crate::game::border::WorldBorder;
use crate::player::number;
use blazerod_worldgen::mth::{cos, sin};

/// The height of a standing player.
const HEIGHT: f32 = 1.8;

#[derive(Debug, Clone, PartialEq)]
pub struct RespawnPoint {
    pub dimension: Identifier,
    pub position: BlockPos,
    pub yaw: f32,
    pub pitch: f32,
    /// Set by a command: it holds without a bed.
    pub forced: bool,
}

impl RespawnPoint {
    /// The `respawn` entry of a player file; `None` if vanilla's codec would refuse it.
    pub(crate) fn read(tag: &Tag) -> Option<Self> {
        let at = crate::player::global_pos(tag)?;
        let Tag::Compound(data) = tag else {
            return None;
        };
        let angle = |key, limit: f32| {
            let angle = data.get(key).and_then(number)? as f32;
            (-limit..=limit).contains(&angle).then_some(angle)
        };
        Some(Self {
            dimension: at.dimension,
            position: at.position,
            yaw: angle("yaw", 180.0)?,
            pitch: angle("pitch", 90.0)?,
            forced: data.get("forced").and_then(number).unwrap_or(0.0) != 0.0,
        })
    }

    pub(crate) fn write(&self) -> Tag {
        let mut data = Compound::new();
        data.insert("dimension", Tag::String(self.dimension.as_str().into()));
        let BlockPos { x, y, z } = self.position;
        data.insert("pos", Tag::IntArray(vec![x, y, z]));
        data.insert("yaw", Tag::Float(self.yaw));
        data.insert("pitch", Tag::Float(self.pitch));
        if self.forced {
            data.insert("forced", Tag::Byte(1));
        }
        Tag::Compound(data)
    }
}

fn state(view: &impl BlockView, [x, y, z]: [i32; 3]) -> BlockState {
    let air = Block::AIR.default_state();
    view.block_state(x, y, z).unwrap_or(air)
}

fn tagged(block: Block, tag: &str) -> bool {
    let tags = blazerod_data::synced::TAGS
        .iter()
        .find(|t| t.registry == "minecraft:block");
    let found = tags.and_then(|t| t.tags.iter().find(|t| t.0 == tag));
    found.is_some_and(|t| t.1.contains(&block.id()))
}

/// `EntityType.isBlockDangerous` of a player.
fn dangerous(state: BlockState) -> bool {
    let block = state.block();
    matches!(
        block,
        Block::LAVA
            | Block::MAGMA_BLOCK
            | Block::LAVA_CAULDRON
            | Block::WITHER_ROSE
            | Block::SWEET_BERRY_BUSH
            | Block::CACTUS
            | Block::POWDER_SNOW
    ) || tagged(block, "minecraft:fire")
        || tagged(block, "minecraft:campfires") && state.get(properties::LIT) == Some(true)
}

/// The top of the collision shape (`nonClimbableShape`), `None` if it is empty.
fn top(state: BlockState) -> Option<f64> {
    // Every trapdoor, the copper ones too: they keep `TrapDoorBlock.updateShape`.
    let open = state.block().shape_update() == "TrapDoorBlock"
        && state.get(properties::OPEN) == Some(true);
    // Powder snow has no shape for what is not moving in it.
    if open || tagged(state.block(), "minecraft:climbable") || state.block() == Block::POWDER_SNOW {
        return None;
    }
    let boxes = state.collision_shape().iter();
    boxes.map(|shape| shape[4]).reduce(f64::max)
}

/// `DismountHelper.findSafeDismountLocation` of a standing player.
fn safe_at(
    view: &impl BlockView,
    pos: [i32; 3],
    check_dangerous: bool,
    border: &WorldBorder,
) -> Option<[f64; 3]> {
    let here = state(view, pos);
    if check_dangerous && dangerous(here) {
        return None;
    }
    let below = state(view, Direction::Down.from(pos));
    // `getBlockFloorHeight`.
    let floor = match top(here) {
        Some(top) => top,
        None => top(below).filter(|&top| top >= 1.0)? - 1.0,
    };
    if floor >= 1.0 || check_dangerous && floor <= 0.0 && dangerous(below) {
        return None;
    }
    let [x, y, z] = pos.map(f64::from);
    let position = [x + 0.5, y + floor, z + 0.5];
    let body = Bounds::player(position, HEIGHT);
    // High above every cell, as the context of nobody: scaffolding is solid.
    let nobody = Mover {
        bottom: f64::MAX,
        ..Mover::default()
    };
    if Collider::default().touches(view, nobody, body) {
        return None;
    }
    let invalid = |pos| tagged(state(view, pos).block(), "minecraft:invalid_spawn_inside");
    let outside = !border.holds_box([body.min[0], body.min[2]], [body.max[0], body.max[2]]);
    (!invalid(pos) && !invalid(Direction::Up.from(pos)) && !outside).then_some(position)
}

fn step(direction: Direction) -> [i32; 2] {
    let [x, _, z] = direction.from([0; 3]);
    [x, z]
}

fn clockwise(direction: Direction) -> Direction {
    match direction {
        Direction::North => Direction::East,
        Direction::East => Direction::South,
        Direction::South => Direction::West,
        _ => Direction::North,
    }
}

/// Where one who comes back by the anchor at `pos` stands
/// (`RespawnAnchorBlock.findStandUpPosition`): beside it, a block down, a block up, on it; with
/// nothing dangerous around if that can be.
pub(crate) fn stand_up_by_anchor(
    view: &impl BlockView,
    pos: [i32; 3],
    border: &WorldBorder,
) -> Option<[f64; 3]> {
    const AROUND: [[i32; 2]; 8] = [
        [0, -1],
        [-1, 0],
        [0, 1],
        [1, 0],
        [-1, -1],
        [1, -1],
        [-1, 1],
        [1, 1],
    ];
    let [x, y, z] = pos;
    let beside = |dy: i32| AROUND.map(|[dx, dz]| [x + dx, y + dy, z + dz]);
    let all = [beside(0), beside(-1), beside(1)].concat();
    let all = all.into_iter().chain([[x, y + 1, z]]);
    let find = |check| {
        let mut all = all.clone();
        all.find_map(|at| safe_at(view, at, check, border))
    };
    find(true).or_else(|| find(false))
}

/// Where the player of a bed at `pos` stands up, the bed facing `forward` and they `yaw`.
pub(crate) fn stand_up(
    view: &impl BlockView,
    pos: [i32; 3],
    forward: Direction,
    yaw: f32,
    border: &WorldBorder,
) -> Option<[f64; 3]> {
    let right = clockwise(forward);
    // `Direction.isFacingAngle`.
    let radians = yaw * (std::f64::consts::PI / 180.0) as f32;
    let [dx, dz] = step(right).map(|c| c as f32);
    let side = match dx * -sin(radians) + dz * cos(radians) > 0.0 {
        true => right.opposite(),
        false => right,
    };
    let ([fx, fz], [sx, sz]) = (step(forward), step(side));
    let around = [
        [sx, sz],
        [sx - fx, sz - fz],
        [sx - fx * 2, sz - fz * 2],
        [-fx * 2, -fz * 2],
        [-sx - fx * 2, -sz - fz * 2],
        [-sx - fx, -sz - fz],
        [-sx, -sz],
        [-sx + fx, -sz + fz],
        [fx, fz],
        [sx + fx, sz + fz],
    ];
    let above = [[0, 0], [-fx, -fz]];
    let find = |[x, y, z]: [i32; 3], offsets: &[[i32; 2]], check: bool| {
        let mut positions = offsets.iter().map(|[dx, dz]| [x + dx, y, z + dz]);
        positions.find_map(|pos| safe_at(view, pos, check, border))
    };
    let below = Direction::Down.from(pos);
    let bunk = state(view, below).block().shape_update() == "AbstractBedBlock";
    if !bunk {
        let all = [&around[..], &above[..]].concat();
        return find(pos, &all, true).or_else(|| find(pos, &all, false));
    }
    find(pos, &around, true)
        .or_else(|| find(below, &around, true))
        .or_else(|| find(pos, &above, true))
        .or_else(|| find(pos, &around, false))
        .or_else(|| find(below, &around, false))
        .or_else(|| find(pos, &above, false))
}

#[cfg(test)]
mod tests;
