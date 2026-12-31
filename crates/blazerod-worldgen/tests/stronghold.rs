//! The layout of strongholds against what vanilla's own `StrongholdStructure` laid for
//! the same worlds: every piece in order, its box, its way, its depth and what it saves.

use std::fmt::Write as _;

use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::structure::{
    Door, Laid, Room, Start, StructureType,
    nbt::{read_start, write_start},
    stronghold,
};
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

fn start(i: i64) -> Start {
    let (seed, chunk, sea, min_y) = inputs(i);
    let pieces = stronghold(seed, chunk, sea, min_y);
    Start {
        structure: 3,
        chunk,
        references: 2,
        pieces: pieces.into_iter().map(Laid::piece).collect(),
    }
}

fn read(held: &Compound, chunk: [i32; 2]) -> Option<Start> {
    read_start(held, "test:hold", 3, StructureType::Stronghold, chunk)
}

/// The pieces of the file, as compounds, to be changed.
fn children(held: &mut Compound) -> &mut Vec<Tag> {
    let Some(Tag::Compound(starts)) = held.get_mut("starts") else {
        panic!("no starts");
    };
    let Some(Tag::Compound(start)) = starts.get_mut("test:hold") else {
        panic!("no start");
    };
    match start.get_mut("Children") {
        Some(Tag::List(children)) => children,
        _ => panic!("no children"),
    }
}

/// What the file holds of a piece is what vanilla saves of it, and reads back.
#[test]
fn the_file_of_a_chunk_holds_a_stronghold_as_vanillas_does() {
    for i in 0..200 {
        let start = start(i);
        let mut held = Compound::new();
        write_start(&mut held, "test:hold", &start);
        assert_eq!(read(&held, start.chunk), Some(start.clone()), "{i}");
        for (child, expected) in children(&mut held).iter().zip(laid(i)) {
            let Tag::Compound(tag) = child else {
                panic!("not a compound");
            };
            let text = |key: &str| match tag.get(key) {
                Some(Tag::String(value)) => value.to_string_lossy().to_string(),
                Some(Tag::Byte(value)) => format!("{value}b"),
                Some(Tag::Int(value)) => value.to_string(),
                _ => panic!("{key}"),
            };
            let Some(Tag::IntArray(bounds)) = tag.get("BB") else {
                panic!("no box");
            };
            let mut line = text("id").replace("minecraft:", "");
            for value in bounds {
                let _ = write!(line, " {value}");
            }
            let _ = write!(line, " {} {}", text("O"), text("GD"));
            let mut keys: Vec<String> = tag
                .iter()
                .map(|(key, _)| key.to_string_lossy().to_string())
                .filter(|key| !["id", "BB", "O", "GD"].contains(&key.as_str()))
                .collect();
            keys.sort_unstable();
            for key in keys {
                let _ = write!(line, " {key}={}", text(&key));
            }
            assert_eq!(line, expected, "{i}");
        }
    }
}

/// A file which vanilla cannot have written gives no start: it is left alone.
#[test]
fn a_broken_stronghold_of_a_file_is_not_built() {
    let start = start(1);
    let mut held = Compound::new();
    write_start(&mut held, "test:hold", &start);
    // Each change is made to the second piece, or to the piece named.
    let refused = |at: usize, change: &dyn Fn(&mut Compound)| {
        let mut held = held.clone();
        let Tag::Compound(tag) = &mut children(&mut held)[at] else {
            panic!("not a compound");
        };
        change(tag);
        read(&held, start.chunk).is_none()
    };
    let set = |key: &'static str, value: Tag| {
        move |tag: &mut Compound| {
            tag.insert(key, value.clone());
        }
    };
    let moved = |axis: usize, by: [i32; 2]| {
        move |tag: &mut Compound| {
            let Some(Tag::IntArray(bounds)) = tag.get_mut("BB") else {
                panic!("no box");
            };
            bounds[axis] += by[0];
            bounds[axis + 3] += by[1];
        }
    };
    assert!(!refused(1, &|_| {}));
    assert!(refused(
        1,
        &set("id", Tag::String("minecraft:msroom".into()))
    ));
    assert!(refused(1, &set("O", Tag::Int(4))));
    assert!(refused(1, &set("O", Tag::Int(-1))));
    assert!(refused(1, &set("EntryDoor", Tag::String("AJAR".into()))));
    // One block larger or smaller than its kind, along each axis.
    for axis in 0..3 {
        assert!(refused(1, &moved(axis, [0, 1])), "{axis}");
        assert!(refused(1, &moved(axis, [0, -1])), "{axis}");
    }
    // Further than any piece gets, on each side.
    for axis in [0, 2] {
        assert!(refused(1, &moved(axis, [200, 200])), "{axis}");
        assert!(refused(1, &moved(axis, [-200, -200])), "{axis}");
    }
    assert!(refused(1, &moved(1, [5000, 5000])));
    assert!(refused(1, &moved(1, [-5000, -5000])));
    // The first is the source stairs at its corner.
    assert!(refused(0, &|tag| {
        tag.insert("id", Tag::String("minecraft:shsd".into()));
        tag.insert("Source", Tag::Byte(0));
    }));
    assert!(!refused(0, &moved(1, [1, 1])));
    assert!(refused(0, &moved(0, [1, 1])));
    // No more pieces than the file of a start may have.
    let mut many = held.clone();
    let pieces = children(&mut many);
    let second = pieces[1].clone();
    pieces.resize(2048, second.clone());
    assert!(read(&many, start.chunk).is_some());
    children(&mut many).push(second);
    assert!(read(&many, start.chunk).is_none());
    children(&mut many).clear();
    assert!(read(&many, start.chunk).is_none());
}
