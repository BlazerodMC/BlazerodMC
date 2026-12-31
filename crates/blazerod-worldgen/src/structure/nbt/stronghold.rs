//! The pieces of a stronghold in the file of a chunk.

use blazerod_nbt::{Compound, Tag};

use super::{MAX_PIECES, MAX_VERTICAL, bounds, flag, number};
use crate::structure::{BoundingBox, Door, Facing, Piece, PieceKind, Room};

/// No piece of a stronghold is further from its first stairs, horizontally: none starts
/// more than 112 blocks away and none is longer than 16.
const REACH: i32 = 144;

/// The names of the doors, as `SmallDoorType` saves them.
const DOORS: [(Door, &str); 4] = [
    (Door::Opening, "OPENING"),
    (Door::Wood, "WOOD_DOOR"),
    (Door::Grates, "GRATES"),
    (Door::Iron, "IRON_DOOR"),
];

pub(super) fn id(room: Room) -> &'static str {
    match room {
        Room::Stairs { source: true, .. } => "minecraft:shstart",
        Room::Stairs { .. } => "minecraft:shsd",
        Room::Straight { .. } => "minecraft:shs",
        Room::PrisonHall { .. } => "minecraft:shph",
        Room::LeftTurn { .. } => "minecraft:shlt",
        Room::RightTurn { .. } => "minecraft:shrt",
        Room::Crossing { .. } => "minecraft:shrc",
        Room::StraightStairs { .. } => "minecraft:shssd",
        Room::FiveCrossing { .. } => "minecraft:sh5c",
        Room::ChestCorridor { .. } => "minecraft:shcc",
        Room::Library { .. } => "minecraft:shli",
        Room::PortalRoom { .. } => "minecraft:shpr",
        Room::Filler { .. } => "minecraft:shfc",
    }
}

pub(super) fn write(tag: &mut Compound, room: Room) {
    let door = match room {
        Room::Stairs { door, .. }
        | Room::Straight { door, .. }
        | Room::PrisonHall { door }
        | Room::LeftTurn { door }
        | Room::RightTurn { door }
        | Room::Crossing { door, .. }
        | Room::StraightStairs { door }
        | Room::FiveCrossing { door, .. }
        | Room::ChestCorridor { door, .. }
        | Room::Library { door, .. } => door,
        Room::PortalRoom { .. } | Room::Filler { .. } => Door::Opening,
    };
    let name = DOORS.iter().find(|known| known.0 == door);
    let name = name.map_or("OPENING", |known| known.1);
    tag.insert("EntryDoor", Tag::String(name.into()));
    let mut byte = |key: &str, value: bool| {
        tag.insert(key, Tag::Byte(value.into()));
    };
    match room {
        Room::Stairs { source, .. } => byte("Source", source),
        Room::Straight { left, right, .. } => {
            byte("Left", left);
            byte("Right", right);
        }
        Room::FiveCrossing {
            left_low,
            left_high,
            right_low,
            right_high,
            ..
        } => {
            byte("leftLow", left_low);
            byte("leftHigh", left_high);
            byte("rightLow", right_low);
            byte("rightHigh", right_high);
        }
        Room::ChestCorridor { chest, .. } => byte("Chest", chest),
        Room::Library { tall, .. } => byte("Tall", tall),
        Room::PortalRoom { spawner } => byte("Mob", spawner),
        Room::Crossing { kind, .. } => {
            tag.insert("Type", Tag::Int(kind.into()));
        }
        Room::Filler { steps } => {
            tag.insert("Steps", Tag::Int(steps));
        }
        Room::PrisonHall { .. }
        | Room::LeftTurn { .. }
        | Room::RightTurn { .. }
        | Room::StraightStairs { .. } => {}
    }
}

/// What a saved piece is, without its door's and its own fields being checked against
/// its box.
fn room(id: &str, tag: &Compound) -> Option<Room> {
    let door = match tag.get("EntryDoor") {
        Some(Tag::String(name)) => {
            let name = name.to_string_lossy();
            DOORS.iter().find(|known| known.1 == name)?.0
        }
        _ => return None,
    };
    let flag = |key| flag(tag, key);
    Some(match id {
        "shstart" => Room::Stairs { door, source: true },
        "shsd" => Room::Stairs {
            door,
            source: flag("Source"),
        },
        "shs" => Room::Straight {
            door,
            left: flag("Left"),
            right: flag("Right"),
        },
        "shph" => Room::PrisonHall { door },
        "shlt" => Room::LeftTurn { door },
        "shrt" => Room::RightTurn { door },
        "shrc" => Room::Crossing {
            door,
            // Any other leaves the middle empty, as five of vanilla's do.
            kind: u8::try_from(number(tag, "Type").unwrap_or(0)).unwrap_or(u8::MAX),
        },
        "shssd" => Room::StraightStairs { door },
        "sh5c" => Room::FiveCrossing {
            door,
            left_low: flag("leftLow"),
            left_high: flag("leftHigh"),
            right_low: flag("rightLow"),
            right_high: flag("rightHigh"),
        },
        "shcc" => Room::ChestCorridor {
            door,
            chest: flag("Chest"),
        },
        "shli" => Room::Library {
            door,
            tall: flag("Tall"),
        },
        "shpr" => Room::PortalRoom {
            spawner: flag("Mob"),
        },
        "shfc" => Room::Filler {
            steps: number(tag, "Steps")?,
        },
        _ => return None,
    })
}

/// Width, height and depth of a piece: what its box must measure.
fn size(room: Room) -> Option<[i32; 3]> {
    Some(match room {
        Room::Straight { .. } | Room::ChestCorridor { .. } => [5, 5, 7],
        Room::PrisonHall { .. } => [9, 5, 11],
        Room::LeftTurn { .. } | Room::RightTurn { .. } => [5, 5, 5],
        Room::Crossing { .. } => [11, 7, 11],
        Room::StraightStairs { .. } => [5, 11, 8],
        Room::Stairs { .. } => [5, 11, 5],
        Room::FiveCrossing { .. } => [10, 9, 11],
        Room::Library { tall, .. } => [14, if tall { 11 } else { 6 }, 15],
        Room::PortalRoom { .. } => [11, 8, 16],
        Room::Filler { steps } => [5, 5, (1..=4).contains(&steps).then_some(steps)?],
    })
}

fn piece(tag: &Compound, start: [i32; 2]) -> Option<Piece> {
    let Some(Tag::String(id)) = tag.get("id") else {
        return None;
    };
    let room = room(id.to_string_lossy().trim_start_matches("minecraft:"), tag)?;
    let held = bounds(tag.get("BB"))?;
    let facing = match number(tag, "O")? {
        0 => Facing::South,
        1 => Facing::West,
        2 => Facing::North,
        3 => Facing::East,
        _ => return None,
    };
    let [width, height, depth] = size(room)?;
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
        kind: PieceKind::Stronghold(room),
        bounds: held,
        facing: Some(facing),
        gen_depth: number(tag, "GD").unwrap_or(0),
        height_position: -1,
    })
}

/// The pieces of the stronghold of `chunk`, its first stairs first and where vanilla
/// puts them.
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
    let stairs = matches!(
        first.kind,
        PieceKind::Stronghold(Room::Stairs { source: true, .. })
    );
    (stairs && [min[0], min[2]] == [x, z]).then_some(pieces)
}
