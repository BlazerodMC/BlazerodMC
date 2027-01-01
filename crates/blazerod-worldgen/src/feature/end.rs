//! The features of the End: its small islands, the platform one arrives on, its chorus
//! plants and its gateways.

use blazerod_data::{Block, BlockState};
use blazerod_nbt::{Compound, Tag, write_named};
use serde_json::Value;

use super::{HORIZONTAL, Level, Writer, offset_by, step};
use crate::{density::LoadError, random::RandomSource, region::Region};

/// The most one island looks at: eleven layers of fifteen by fifteen at most.
pub(super) const ISLAND_COST: u64 = 11 * 15 * 15;
/// The blocks of the platform.
pub(super) const PLATFORM_COST: u64 = 5 * 5 * 4;

/// `end_island` (`EndIslandFeature`): discs of end stone under one another, from a radius
/// of four to six down to nothing, each narrower by a half or one and a half.
pub(super) fn island(
    region: &mut Region<'_>,
    random: &mut impl RandomSource,
    origin: [i32; 3],
) -> bool {
    let stone = Block::END_STONE.default_state();
    let mut radius = (random.next_int_bounded(3) as f32) + 4.0;
    let mut y = origin[1];
    while radius > 0.5 {
        let (from, to) = ((-radius).floor() as i32, radius.ceil() as i32);
        let reach = (radius + 1.0) * (radius + 1.0);
        for x in from..=to {
            for z in from..=to {
                if (x * x + z * z) as f32 <= reach {
                    let at = [origin[0].wrapping_add(x), y, origin[2].wrapping_add(z)];
                    region.set_block(at, stone, 3);
                }
            }
        }
        radius -= random.next_int_bounded(2) as f32 + 0.5;
        y = y.wrapping_sub(1);
    }
    true
}

/// `end_platform` (`EndPlatformFeature`): five by five of obsidian under `origin`, and
/// three blocks of air over it.
pub(super) fn platform(region: &mut Region<'_>, origin: [i32; 3]) -> bool {
    for z in -2..=2 {
        for x in -2..=2 {
            for y in -1..3 {
                let block = if y == -1 { Block::OBSIDIAN } else { Block::AIR };
                let at = [
                    origin[0].wrapping_add(x),
                    origin[1].wrapping_add(y),
                    origin[2].wrapping_add(z),
                ];
                if region.block(at).block() != block {
                    region.set_block(at, block.default_state(), 3);
                }
            }
        }
    }
    true
}

/// The most one plant looks at: 341 branches at most (one, four of it and so on down four
/// forks), each of five blocks which look at five and write two of seven.
pub(super) const CHORUS_COST: u64 = 341 * 5 * 20;

/// A block of chorus plant at `pos`, joined to what is around it; `ground` also holds it
/// from below.
fn joined(region: &Region<'_>, pos: [i32; 3], ground: &[u16]) -> BlockState {
    let sides = [
        ("down", [0, -1, 0]),
        ("up", [0, 1, 0]),
        ("north", [0, 0, -1]),
        ("east", [1, 0, 0]),
        ("south", [0, 0, 1]),
        ("west", [-1, 0, 0]),
    ];
    let mut state = Block::CHORUS_PLANT.default_state();
    for (side, offset) in sides {
        let there = region.block(offset_by(pos, offset)).block();
        let joins = there == Block::CHORUS_PLANT
            || there == Block::CHORUS_FLOWER
            || side == "down" && ground.contains(&there.id());
        let value = if joins { "true" } else { "false" };
        state = state.with_property(side, value).unwrap_or(state);
    }
    state
}

/// Whether the four blocks beside `pos` are air, the one towards `but` aside.
fn alone(region: &Region<'_>, pos: [i32; 3], but: Option<usize>) -> bool {
    (0..4).all(|side| Some(side) == but || region.block(step(pos, HORIZONTAL[side])).air())
}

/// `chorus_plant` (`ChorusPlantFeature`, `ChorusFlowerBlock.generatePlant`): on a block of
/// `ground`, a stem which forks four times at most, each end bearing a dead flower.
pub(super) fn chorus(
    region: &mut Region<'_>,
    random: &mut impl RandomSource,
    origin: [i32; 3],
    ground: &[u16],
) -> bool {
    let below = offset_by(origin, [0, -1, 0]);
    if !region.block(origin).air() || !ground.contains(&region.block(below).block().id()) {
        return false;
    }
    let foot = joined(region, origin, ground);
    region.set_block(origin, foot, 2);
    branch(region, random, origin, 0, ground);
    true
}

/// One stem from `from`, `depth` forks from the foot of its plant.
fn branch(
    region: &mut Region<'_>,
    random: &mut impl RandomSource,
    from: [i32; 3],
    depth: u32,
    ground: &[u16],
) {
    let height = random.next_int_bounded(4) + 1 + i32::from(depth == 0);
    let above = |up: i32| offset_by(from, [0, up, 0]);
    let place = |region: &mut Region<'_>, pos| {
        let state = joined(region, pos, ground);
        region.set_block(pos, state, 2);
    };
    for up in 1..=height {
        if !alone(region, above(up), None) {
            return;
        }
        place(region, above(up));
        place(region, above(up - 1));
    }
    let mut forked = false;
    if depth < 4 {
        let forks = random.next_int_bounded(4) + i32::from(depth == 0);
        for _ in 0..forks {
            let side = random.next_int_bounded(4) as usize;
            let next = step(above(height), HORIZONTAL[side]);
            // Vanilla also keeps a fork within eight blocks of the foot, which four forks
            // of one block each never reach.
            if region.block(next).air()
                && region.block(offset_by(next, [0, -1, 0])).air()
                && alone(region, next, Some((side + 2) % 4))
            {
                forked = true;
                place(region, next);
                place(region, above(height));
                branch(region, random, next, depth + 1, ground);
            }
        }
    }
    if !forked {
        let flower = Block::CHORUS_FLOWER.default_state();
        let flower = flower.with_property("age", "5").unwrap_or(flower);
        region.set_block(above(height), flower, 2);
    }
}

/// The blocks around a gateway.
pub(super) const GATEWAY_COST: u64 = 3 * 5 * 3;

/// `end_gateway` (`EndGatewayFeature`): what its block entity holds, as a file has it.
#[derive(Debug)]
pub struct Gateway {
    held: Vec<u8>,
}

impl Gateway {
    /// `exit`, if any, is where it leads; without it the exit is looked for when somebody
    /// first goes through. `exact` says not to look for a safe block near it.
    pub(super) fn from_json(json: &Value) -> Result<Self, LoadError> {
        let invalid = |what: &str| LoadError(format!("invalid {what} of an end gateway"));
        let exact = json["exact"].as_bool().ok_or_else(|| invalid("exact"))?;
        let mut held = Compound::new();
        held.insert("id", Tag::String("minecraft:end_gateway".into()));
        held.insert("Age", Tag::Long(0));
        if let Some(exit) = json.get("exit") {
            let exit: Option<Vec<i32>> = exit.as_array().and_then(|exit| {
                let number = |n: &Value| n.as_i64().and_then(|n| i32::try_from(n).ok());
                exit.iter().map(number).collect()
            });
            let exit = exit.filter(|exit| exit.len() == 3);
            held.insert(
                "exit_portal",
                Tag::IntArray(exit.ok_or_else(|| invalid("exit"))?),
            );
        }
        // `setExitPosition` alone sets it: without an exit it is not kept.
        if exact && held.get("exit_portal").is_some() {
            held.insert("ExactTeleport", Tag::Byte(1));
        }
        let mut bytes = Vec::new();
        write_named(&held, &mut bytes);
        Ok(Self { held: bytes })
    }

    /// [`place_gateway`] at `origin`, with what its block entity holds.
    pub(super) fn place(&self, region: &mut Region<'_>, origin: [i32; 3]) -> bool {
        place_gateway(region, origin);
        region.set_block_data(origin, self.held.clone());
        true
    }
}

/// The blocks of a gateway at `origin`: itself between two points of bedrock, the rest of
/// its own layer air. Its block entity is the one the block has by itself, which looks for
/// its exit when somebody first goes through.
pub fn place_gateway(world: &mut impl Writer, origin: [i32; 3]) {
    for z in -1_i32..=1 {
        for y in -2_i32..=2 {
            for x in -1_i32..=1 {
                let column = x == 0 && z == 0;
                let block = match y.abs() {
                    0 if column => Block::END_GATEWAY,
                    1 if x == 0 || z == 0 => Block::BEDROCK,
                    2 if column => Block::BEDROCK,
                    _ => Block::AIR,
                };
                world.set_block(offset_by(origin, [x, y, z]), block.default_state(), 3);
            }
        }
    }
}
