//! The layout of strongholds against what vanilla's own `StrongholdStructure` laid for
//! the same worlds: every piece in order, its box, its way, its depth and what it saves.

use std::fmt::Write as _;

use blazerod_worldgen::structure::{Door, Laid, Room, stronghold};
use serde_json::Value;

/// The inputs the file was made with: seed, chunk, sea level, floor of the world.
fn inputs(i: i64) -> (i64, [i32; 2], i32, i32) {
    let seed = i.wrapping_mul(0x2545_F491_4F6C_DD1D);
    let chunk = [7919, 104_729].map(|step| ((i * step) % 20_001) as i32 - 10_000);
    let sea = [63, -40, 200, 63][(i % 4) as usize];
    let min_y = [-64, -64, -64, 0, -128][(i % 5) as usize];
    (seed, chunk, sea, min_y)
}

fn line(piece: &Laid) -> String {
    let flag = u8::from;
    let door = |door: Door| match door {
        Door::Opening => "OPENING",
        Door::Wood => "WOOD_DOOR",
        Door::Grates => "GRATES",
        Door::Iron => "IRON_DOOR",
    };
    let entry = |d| format!("EntryDoor={}", door(d));
    let (id, saved) = match piece.room {
        Room::Stairs { door, source: true } => ("shstart", format!("{} Source=1b", entry(door))),
        Room::Stairs { door, .. } => ("shsd", format!("{} Source=0b", entry(door))),
        Room::Straight { door, left, right } => (
            "shs",
            format!(
                "{} Left={}b Right={}b",
                entry(door),
                flag(left),
                flag(right)
            ),
        ),
        Room::PrisonHall { door } => ("shph", entry(door)),
        Room::LeftTurn { door } => ("shlt", entry(door)),
        Room::RightTurn { door } => ("shrt", entry(door)),
        Room::Crossing { door, kind } => ("shrc", format!("{} Type={kind}", entry(door))),
        Room::StraightStairs { door } => ("shssd", entry(door)),
        Room::FiveCrossing {
            door,
            left_low,
            left_high,
            right_low,
            right_high,
        } => (
            "sh5c",
            format!(
                "{} leftHigh={}b leftLow={}b rightHigh={}b rightLow={}b",
                entry(door),
                flag(left_high),
                flag(left_low),
                flag(right_high),
                flag(right_low)
            ),
        ),
        Room::ChestCorridor { door, chest } => {
            ("shcc", format!("Chest={}b {}", flag(chest), entry(door)))
        }
        Room::Library { door, tall } => ("shli", format!("{} Tall={}b", entry(door), flag(tall))),
        Room::PortalRoom { spawner } => (
            "shpr",
            format!("{} Mob={}b", entry(Door::Opening), flag(spawner)),
        ),
        Room::Filler { steps } => ("shfc", format!("{} Steps={steps}", entry(Door::Opening))),
    };
    let [a, b, c] = piece.bounds.min;
    let [d, e, f] = piece.bounds.max;
    let facing = piece.facing.data_2d();
    let depth = piece.gen_depth;
    format!("{id} {a} {b} {c} {d} {e} {f} {facing} {depth} {saved}")
}

fn laid(i: i64) -> Vec<String> {
    let (seed, chunk, sea, min_y) = inputs(i);
    stronghold(seed, chunk, sea, min_y)
        .iter()
        .map(line)
        .collect()
}

/// FNV-1a of the lines.
fn digest(lines: &[String]) -> String {
    let bytes = lines.iter().flat_map(|l| l.bytes().chain(*b"\n"));
    let hash = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    let mut text = String::new();
    let _ = write!(text, "{hash:016x}");
    text
}

#[test]
fn strongholds_are_laid_as_those_of_vanilla() {
    let file: Value = serde_json::from_str(include_str!("data/stronghold.json")).unwrap();
    let first: Vec<&str> = file["first"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_str().unwrap())
        .collect();
    assert_eq!(laid(1), first);
    let digests = file["digests"].as_array().unwrap();
    assert_eq!(digests.len(), 30);
    for (group, expected) in digests.iter().enumerate() {
        let lines: Vec<String> = (0..100)
            .flat_map(|i| laid(group as i64 * 100 + i))
            .collect();
        let from = group * 100;
        assert_eq!(
            digest(&lines),
            expected.as_str().unwrap(),
            "from case {from}"
        );
    }
}
