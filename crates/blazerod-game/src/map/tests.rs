use std::collections::HashMap;
use std::sync::Arc;

use blazerod_data::{Block, BlockState};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};

use super::draw::{Changed, Level, Surface, draw};
use super::*;

const MIN_Y: i32 = -64;

fn state(name: &str) -> BlockState {
    Block::from_name(name).unwrap().default_state()
}

/// The blocks of the columns of the vectors, the same as in the program which made them.
fn palette() -> [BlockState; 14] {
    let slab = |half| {
        state("minecraft:oak_slab")
            .with_property("type", half)
            .and_then(|state| state.with_property("waterlogged", "true"))
            .unwrap()
    };
    let named = |name: &str| state(&format!("minecraft:{name}"));
    [
        named("stone"),
        named("grass_block"),
        named("sand"),
        named("glass"),
        named("oak_leaves"),
        named("snow_block"),
        named("water"),
        named("lava"),
        slab("top"),
        slab("bottom"),
        named("seagrass"),
        named("ice"),
        named("oak_log"),
        named("white_wool"),
    ]
}

/// Hills, sea, a patchwork and a void with pools, in squares of 24 blocks.
fn column(x: i32, z: i32) -> Vec<(i32, usize)> {
    let hash = (x.wrapping_mul(73_856_093) ^ z.wrapping_mul(19_349_663)).cast_unsigned() >> 8;
    let hash = hash as i32;
    let mut blocks = Vec::new();
    match (x.div_euclid(24) + z.div_euclid(24)).rem_euclid(4) {
        0 => {
            let top = 64 + x.rem_euclid(11) - z.rem_euclid(7) + hash % 3;
            blocks.extend((top - 3..top).map(|y| (y, 0)));
            blocks.push((top, [0, 1, 5, 12, 13][(hash / 3 % 5) as usize]));
        }
        1 => {
            let floor = 40 + (x + z).rem_euclid(17);
            blocks.push((floor, 2));
            blocks.extend((floor + 1..=62).map(|y| (y, 6)));
            if hash % 13 == 0 {
                blocks.push((63, [8, 9, 11, 10, 4][(hash / 13 % 5) as usize]));
            }
        }
        2 => {
            blocks.extend((67..=70).map(|y| (y, 0)));
            blocks.push((71, (hash % 14) as usize));
        }
        _ if hash % 5 != 0 => {
            let lava = hash % 17 == 0;
            blocks.push((50, if lava { 7 } else { 2 }));
            blocks.extend((51..=53).map(|y| (y, if lava { 7 } else { 6 })));
        }
        _ if hash % 10 == 0 => blocks.push((20, 3)),
        _ if hash % 7 == 0 => blocks.extend([(-64, 6), (-63, 6)]),
        _ => {}
    }
    blocks
}

fn chunk(pos: ChunkPos, palette: &[BlockState]) -> Chunk {
    let sections = (0..24).map(|_| Arc::new(Section::new(0, 65))).collect();
    let mut chunk = Chunk::new(pos, MIN_Y, sections);
    for x in 0..16 {
        for z in 0..16 {
            for (y, what) in column(pos.x * 16 + x, pos.z * 16 + z) {
                chunk.set_block(x, y, z, palette[what]);
            }
        }
    }
    chunk
}

/// The chunks within reach of `x`, `z`, but one in 29, which is not there.
fn around([x, z]: [f64; 2]) -> HashMap<ChunkPos, (Chunk, Surface)> {
    let palette = palette();
    let [x, z] = [x, z].map(|at| (at.floor() as i32) >> 4);
    (x - 10..=x + 10)
        .flat_map(|x| (z - 10..=z + 10).map(move |z| ChunkPos { x, z }))
        .filter(|pos| (pos.x * 7 + pos.z * 3).rem_euclid(29) != 0)
        .map(|pos| (pos, (chunk(pos, &palette), Surface::default())))
        .collect()
}

fn digest(colors: &[u8]) -> u64 {
    colors.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &color| {
        (hash ^ u64::from(color)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[test]
fn maps_are_drawn_as_vanilla_draws_them() {
    let mut cases = 0;
    for line in include_str!("vectors.txt").lines() {
        if line.starts_with('#') {
            continue;
        }
        let words: Vec<&str> = line.split(' ').collect();
        let number = |at: usize| words[at].parse::<f64>().unwrap();
        let [from, to] = [6, 7].map(|at| words[at].parse::<u32>().unwrap());
        let scale = words[0].parse().unwrap();
        let mut map = MapData::new("minecraft:overworld", [number(2), number(3)], scale);
        let center = [8, 9].map(|at| words[at].parse::<i32>().unwrap());
        assert_eq!(map.center, center, "{line}");
        let player = [number(4), number(5)];
        let chunks = around(player);
        let level = Level {
            chunk: |pos| chunks.get(&pos).map(|(chunk, surface)| (chunk, surface)),
            ceiling: words[1] == "1",
        };
        for step in from..=to {
            draw(&mut map, &level, player, step);
        }
        let drawn = map.colors.iter().filter(|&&color| color != 0).count();
        assert_eq!(
            (digest(&*map.colors), drawn),
            (
                u64::from_str_radix(words[10], 16).unwrap(),
                words[11].parse().unwrap()
            ),
            "{line}"
        );
        cases += 1;
    }
    assert_eq!(cases, 23);
}

/// What is said to have changed holds every pixel which did, and no more; a second round over
/// the same ground changes nothing.
#[test]
fn the_changes_are_those_made() {
    let player = [3.0, -5.0];
    let chunks = around(player);
    let level = Level {
        chunk: |pos| chunks.get(&pos).map(|(chunk, surface)| (chunk, surface)),
        ceiling: false,
    };
    let mut map = MapData::new("minecraft:overworld", player, 1);
    for step in 1..=16 {
        let before = map.colors.clone();
        let mut expected = None;
        let changed = draw(&mut map, &level, player, step);
        for (at, (old, new)) in before.iter().zip(map.colors.iter()).enumerate() {
            if old != new {
                Changed::add(&mut expected, [(at % SIDE) as u8, (at / SIDE) as u8]);
            }
        }
        assert_eq!(changed, expected);
        // A column which changed has the next one drawn: the first call draws most of it.
        assert!(step > 1 || changed.is_some());
    }
    for step in 17..=32 {
        assert_eq!(draw(&mut map, &level, player, step), None);
    }
}

/// A centre and a player as far as numbers go, from a file or a command, draw nothing wrong.
#[test]
fn positions_at_the_ends_of_the_numbers_are_drawn_without_harm() {
    let level = Level {
        chunk: |_| None::<(&Chunk, &Surface)>,
        ceiling: false,
    };
    // The last two are those whose columns in sight pass the ends of the numbers.
    let ends = [i32::MIN, -1, 0, 1, i32::MAX, 2_147_483_585, -2_147_483_585];
    let far = [f64::MIN, -3.0e7, 0.0, 3.0e7, f64::MAX, f64::NAN];
    for scale in 0..=MAX_SCALE {
        for center in ends {
            for at in far {
                let mut map = MapData::new("minecraft:overworld", [at, at], scale);
                map.center = [center, center];
                for step in [0, 1, u32::MAX] {
                    assert_eq!(draw(&mut map, &level, [at, at], step), None);
                }
            }
        }
    }
}

/// A column is looked at again once a block of it has changed, and only then.
#[test]
fn a_column_is_kept_until_it_changes() {
    let palette = palette();
    let pos = ChunkPos { x: 0, z: 0 };
    let mut at = (chunk(pos, &palette), Surface::default());
    let player = [0.0, 0.0];
    let drawn = |at: &(Chunk, Surface)| {
        let level = Level {
            chunk: |asked| (asked == pos).then_some((&at.0, &at.1)),
            ceiling: false,
        };
        let mut map = MapData::new("minecraft:overworld", player, 0);
        for step in 1..=16 {
            draw(&mut map, &level, player, step);
        }
        *map.colors
    };
    let first = drawn(&at);
    at.0.set_block(3, 120, 5, state("minecraft:lava"));
    assert_eq!(drawn(&at), first);
    at.1.forget(3 + 16, 5 - 32);
    let second = drawn(&at);
    assert_ne!(second, first);
    // A copy keeps what was known.
    at.0.set_block(3, 120, 5, state("minecraft:stone"));
    let copy = (at.0.clone(), at.1.clone());
    assert_eq!(drawn(&copy), second);
}

fn sample() -> MapData {
    let mut map = MapData::new("minecraft:the_nether", [1000.0, -1000.0], 3);
    map.colors[0] = 1;
    map.colors[PIXELS - 1] = 255;
    map.locked = true;
    map.unlimited_tracking = true;
    map.tracking_position = false;
    let marker = |n| {
        let mut marker = Compound::new();
        marker.insert("n", Tag::Int(n));
        Tag::Compound(marker)
    };
    map.markers = [vec![marker(1)], vec![marker(2), marker(3)]];
    map
}

#[test]
fn a_map_is_read_as_it_was_written() {
    let map = sample();
    assert_eq!(MapData::read(&map.write()), Some(map));
}

/// The names and types of vanilla's codec.
#[test]
fn the_file_holds_what_vanillas_does() {
    let Tag::Compound(data) = sample().write() else {
        panic!("not a compound");
    };
    assert_eq!(
        data.get("dimension"),
        Some(&Tag::String("minecraft:the_nether".into()))
    );
    assert_eq!(data.get("xCenter"), Some(&Tag::Int(1472)));
    assert_eq!(data.get("zCenter"), Some(&Tag::Int(-576)));
    assert_eq!(data.get("scale"), Some(&Tag::Byte(3)));
    assert_eq!(data.get("trackingPosition"), Some(&Tag::Byte(0)));
    assert_eq!(data.get("unlimitedTracking"), Some(&Tag::Byte(1)));
    assert_eq!(data.get("locked"), Some(&Tag::Byte(1)));
    let Some(Tag::ByteArray(colors)) = data.get("colors") else {
        panic!("no colors");
    };
    assert_eq!((colors.len(), colors[PIXELS - 1]), (PIXELS, -1));
    assert!(matches!(data.get("banners"), Some(Tag::List(list)) if list.len() == 1));
}

#[test]
fn a_file_from_elsewhere_is_bounded() {
    let with = |key: &str, tag: Option<Tag>| {
        let Tag::Compound(data) = sample().write() else {
            panic!("not a compound");
        };
        let mut kept = Compound::new();
        for (name, value) in data.iter() {
            if name.to_string_lossy() != key {
                kept.insert(name.to_string_lossy().as_str(), value.clone());
            }
        }
        if let Some(tag) = tag {
            kept.insert(key, tag);
        }
        MapData::read(&Tag::Compound(kept))
    };
    for (saved, scale) in [(-128, 0), (-1, 0), (0, 0), (4, 4), (5, 4), (127, 4)] {
        let map = with("scale", Some(Tag::Byte(saved))).unwrap();
        assert_eq!(map.scale, scale, "{saved}");
    }
    for length in [0, PIXELS - 1, PIXELS + 1] {
        let map = with("colors", Some(Tag::ByteArray(vec![5; length]))).unwrap();
        assert_eq!(*map.colors, [0; PIXELS], "{length}");
    }
    // What has a default may be absent.
    for key in ["scale", "trackingPosition", "unlimitedTracking", "locked"] {
        assert!(with(key, None).is_some(), "{key}");
    }
    assert!(with("trackingPosition", None).unwrap().tracking_position);
    assert!(with("banners", None).is_some());
    for key in ["dimension", "xCenter", "zCenter", "colors"] {
        assert_eq!(with(key, None), None, "{key}");
    }
    for key in ["xCenter", "zCenter", "scale", "colors", "locked"] {
        assert_eq!(with(key, Some(Tag::String("?".into()))), None, "{key}");
    }
    for key in ["dimension", "banners", "frames"] {
        assert_eq!(with(key, Some(Tag::Int(1))), None, "{key}");
    }
    let short = with("dimension", Some(Tag::String("overworld".into()))).unwrap();
    assert_eq!(short.dimension, "minecraft:overworld");
    let odd = Tag::String("Not A Dimension".into());
    assert_eq!(with("dimension", Some(odd)), None);
    let entry = Tag::Compound(Compound::new());
    let list = |count| Some(Tag::List(vec![entry.clone(); count]));
    assert!(with("banners", list(257)).is_some());
    assert_eq!(with("banners", list(258)), None);
    // A wall of copies of one map may hold more frames than are kept: the map is not lost.
    assert_eq!(with("frames", list(4096)).unwrap().markers[1].len(), 4096);
    let map = with("frames", list(4097)).unwrap();
    assert_eq!(
        (map.markers[1].len(), &map.colors),
        (4096, &sample().colors)
    );
    for key in ["banners", "frames"] {
        let other = Some(Tag::List(vec![Tag::Int(1)]));
        assert_eq!(with(key, other), None, "{key}");
    }
    assert_eq!(MapData::read(&Tag::List(Vec::new())), None);
}

#[test]
fn a_new_map_stands_on_the_grid_of_its_scale() {
    // Half a map is 64 blocks: the first map at scale 0 is centred on (0, 0).
    let at = |x, z, scale| MapData::new("minecraft:overworld", [x, z], scale).center;
    assert_eq!(at(63.9, -64.0, 0), [0, 0]);
    assert_eq!(at(64.0, -64.1, 0), [128, -128]);
    assert_eq!(at(0.0, 0.0, 4), [960, 960]);
    assert_eq!(MapData::new("a:b", [0.0, 0.0], 9).scale, MAX_SCALE);
}

#[test]
fn ids_count_up_from_zero() {
    let (first, file) = next_id(None);
    let (second, file) = next_id(Some(&file));
    assert_eq!((first, second), (0, 1));
    let Tag::Compound(data) = &file else {
        panic!("not a compound");
    };
    assert_eq!(data.get("map"), Some(&Tag::Int(1)));
    let mut last = Compound::new();
    last.insert("map", Tag::Int(i32::MAX));
    assert_eq!(next_id(Some(&Tag::Compound(last))).0, i32::MIN);
    assert_eq!(next_id(Some(&Tag::Int(5))).0, 0);
    assert_eq!(file_id(7), "minecraft:maps/7");
    assert_eq!(COUNTER, "minecraft:maps/last_id");
}

/// Copies for the cartography table keep what says how the map tracks, and the markers of
/// the frames stay with the map which hangs in them.
#[test]
fn a_locked_or_wider_copy_keeps_how_the_map_tracks() {
    let mut data = MapData::new("minecraft:overworld", [0.0, 0.0], 1);
    let marker = |id: i32| {
        let mut entry = Compound::new();
        entry.insert("id", Tag::Int(id));
        Tag::Compound(entry)
    };
    data.markers = [vec![marker(1)], vec![marker(2)]];
    for (tracking, unlimited) in [(false, true), (true, false)] {
        data.tracking_position = tracking;
        data.unlimited_tracking = unlimited;
        for copy in [data.scaled(), data.locked()] {
            assert_eq!(copy.tracking_position, tracking);
            assert_eq!(copy.unlimited_tracking, unlimited);
        }
    }
    assert_eq!(data.locked().markers, [vec![marker(1)], Vec::new()]);
}
