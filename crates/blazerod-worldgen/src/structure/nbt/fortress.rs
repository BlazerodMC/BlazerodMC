//! The pieces of a nether fortress in the file of a chunk.

use blazerod_nbt::{Compound, Tag};

use super::{MAX_PIECES, MAX_VERTICAL, bounds, flag, number};
use crate::structure::{BoundingBox, Facing, Piece, PieceKind, piece::fortress::Part};

/// No part of a fortress is further from the corner of its first one, horizontally: none
/// starts more than 112 blocks away and none is longer than 19.
const REACH: i32 = 144;

pub(super) fn id(part: Part) -> &'static str {
    match part {
        Part::BridgeCrossing { start: true } => "minecraft:nestart",
        Part::BridgeCrossing { start: false } => "minecraft:nebcr",
        Part::BridgeStraight => "minecraft:nebs",
        Part::RoomCrossing => "minecraft:nerc",
        Part::StairsRoom => "minecraft:nesr",
        Part::MonsterThrone { .. } => "minecraft:nemt",
        Part::CastleEntrance => "minecraft:nece",
        Part::SmallCorridor => "minecraft:nesc",
        Part::SmallCorridorCrossing => "minecraft:nescsc",
        Part::RightTurn { .. } => "minecraft:nescrt",
        Part::LeftTurn { .. } => "minecraft:nesclt",
        Part::CorridorStairs => "minecraft:neccs",
        Part::TBalcony => "minecraft:nectb",
        Part::StalkRoom => "minecraft:necsr",
        Part::EndFiller { .. } => "minecraft:nebef",
    }
}

/// The part of this id, with what its tag holds for it.
fn part(id: &str, tag: &Compound) -> Option<Part> {
    Some(match id {
        "nestart" => Part::BridgeCrossing { start: true },
        "nebcr" => Part::BridgeCrossing { start: false },
        "nebs" => Part::BridgeStraight,
        "nerc" => Part::RoomCrossing,
        "nesr" => Part::StairsRoom,
        "nemt" => Part::MonsterThrone {
            spawner: flag(tag, "Mob"),
        },
        "nece" => Part::CastleEntrance,
        "nesc" => Part::SmallCorridor,
        "nescsc" => Part::SmallCorridorCrossing,
        "nescrt" => Part::RightTurn {
            chest: flag(tag, "Chest"),
        },
        "nesclt" => Part::LeftTurn {
            chest: flag(tag, "Chest"),
        },
        "neccs" => Part::CorridorStairs,
        "nectb" => Part::TBalcony,
        "necsr" => Part::StalkRoom,
        "nebef" => Part::EndFiller {
            seed: number(tag, "Seed").unwrap_or(0),
        },
        _ => return None,
    })
}

/// Width, height and depth before the part is turned.
fn size(part: Part) -> [i32; 3] {
    match part {
        Part::BridgeStraight => [5, 10, 19],
        Part::BridgeCrossing { .. } => [19, 10, 19],
        Part::RoomCrossing => [7, 9, 7],
        Part::StairsRoom => [7, 11, 7],
        Part::MonsterThrone { .. } => [7, 8, 9],
        Part::CastleEntrance | Part::StalkRoom => [13, 14, 13],
        Part::SmallCorridor
        | Part::SmallCorridorCrossing
        | Part::RightTurn { .. }
        | Part::LeftTurn { .. } => [5, 7, 5],
        Part::CorridorStairs => [5, 14, 10],
        Part::TBalcony => [9, 7, 9],
        Part::EndFiller { .. } => [5, 10, 8],
    }
}

pub(super) fn write(tag: &mut Compound, part: Part) {
    match part {
        Part::MonsterThrone { spawner } => {
            tag.insert("Mob", Tag::Byte(spawner.into()));
        }
        Part::RightTurn { chest } | Part::LeftTurn { chest } => {
            tag.insert("Chest", Tag::Byte(chest.into()));
        }
        Part::EndFiller { seed } => {
            tag.insert("Seed", Tag::Int(seed));
        }
        _ => {}
    }
}

fn piece(tag: &Compound, start: [i32; 2]) -> Option<Piece> {
    let Some(Tag::String(id)) = tag.get("id") else {
        return None;
    };
    let part = part(id.to_string_lossy().trim_start_matches("minecraft:"), tag)?;
    let held = bounds(tag.get("BB"))?;
    let facing = match number(tag, "O")? {
        0 => Facing::South,
        1 => Facing::West,
        2 => Facing::North,
        3 => Facing::East,
        _ => return None,
    };
    let [width, height, depth] = size(part);
    let [along_x, along_z] = facing.across([width, depth]);
    let near = |a: usize, at: i32| {
        held.min[a] >= at.saturating_sub(REACH) && held.max[a] <= at.saturating_add(REACH)
    };
    // Its box is near before its sizes are taken, which then cannot overflow.
    let fits = near(0, start[0])
        && near(2, start[1])
        && held.min[1].unsigned_abs() <= MAX_VERTICAL as u32
        && held.max[1].unsigned_abs() <= MAX_VERTICAL as u32
        && held.max[0] - held.min[0] == along_x - 1
        && held.max[1] - held.min[1] == height - 1
        && held.max[2] - held.min[2] == along_z - 1;
    fits.then(|| Piece {
        kind: PieceKind::Fortress(part),
        bounds: held,
        facing: Some(facing),
        gen_depth: number(tag, "GD").unwrap_or(0),
        height_position: -1,
    })
}

/// The pieces of the fortress of `chunk`, its first crossing first and where vanilla puts
/// it.
pub(super) fn pieces(children: &[Tag], chunk: [i32; 2]) -> Option<Vec<Piece>> {
    if children.len() > MAX_PIECES {
        return None;
    }
    let corner = chunk.map(|c| c.checked_mul(16).and_then(|c| c.checked_add(2)));
    let [Some(x), Some(z)] = corner else {
        return None;
    };
    let pieces = children
        .iter()
        .map(|child| match child {
            Tag::Compound(tag) => piece(tag, [x, z]),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let first = pieces.first()?;
    let BoundingBox { min, .. } = first.bounds;
    let starts = matches!(
        first.kind,
        PieceKind::Fortress(Part::BridgeCrossing { start: true })
    );
    (starts && [min[0], min[2]] == [x, z]).then_some(pieces)
}
