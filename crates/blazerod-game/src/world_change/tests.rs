//! The vectors of `updates.txt` come from vanilla 26.4.1: `Level.setBlock` with flags 3 and its
//! `CollectingNeighborUpdater`, on an in-memory fake world. `BLAZEROD_UPDATES` names another file
//! of the same format.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use blazerod_data::Block;
use blazerod_world::chunk::Chunk;
use blazerod_world::light::{ChunkLight, SectionLight};
use blazerod_world::section::Section;

use super::*;
use crate::loaded_chunks::LoadedChunk;

type Cell = ([i32; 3], BlockState);

/// Empty chunks from -2 to 1 on both axes, with the heights of the overworld.
fn chunks() -> LoadedChunks {
    let empty = Arc::new(Section::new(0, 1));
    let layers = || vec![SectionLight::Absent; 26].into_boxed_slice();
    let light = Arc::new(ChunkLight {
        sky: layers(),
        block: layers(),
    });
    let mut chunks = LoadedChunks::default();
    for x in -2..2 {
        for z in -2..2 {
            let pos = ChunkPos { x, z };
            let sections = vec![empty.clone(); 24];
            let chunk = Chunk::new(pos, -64, sections);
            chunks.want(pos, true);
            chunks.insert(pos, Ok(Arc::new(LoadedChunk::new(chunk, light.clone()))));
        }
    }
    chunks
}

fn put(chunks: &mut LoadedChunks, ([x, y, z], state): Cell) {
    let pos = ChunkPos {
        x: x >> 4,
        z: z >> 4,
    };
    chunks.set_block(pos, (x & 15, y, z & 15), state);
}

fn state_at(chunks: &LoadedChunks, [x, y, z]: [i32; 3]) -> BlockState {
    chunks.block_state(x, y, z).expect("chunk")
}

fn cells(text: &str) -> Vec<Cell> {
    let parts = text.split(';').filter(|part| *part != "-");
    let cell = |part: &str| {
        let n: Vec<i32> = part
            .split(',')
            .map(|n| n.parse().expect("number"))
            .collect();
        let state = BlockState::from_id(n[3] as u16).expect("state");
        ([n[0], n[1], n[2]], state)
    };
    parts.map(cell).collect()
}

/// The differences between vanilla and us on one line.
fn replay(line: &str) -> Option<String> {
    let [world, change, destroyed, result] = line.split(' ').collect::<Vec<_>>()[..] else {
        panic!("case: {line}");
    };
    let world: BTreeMap<_, _> = cells(world).into_iter().collect();
    let mut chunks = chunks();
    for (&pos, &state) in &world {
        put(&mut chunks, (pos, state));
    }
    let [(at, state)] = cells(change)[..] else {
        panic!("change: {line}");
    };
    chunks.change_block(at, state, UPDATE_ALL);
    let air = Block::AIR.default_state();
    let before = |pos| world.get(&pos).copied().unwrap_or(air);
    let touched: BTreeSet<[i32; 3]> = chunks.block_changes.iter().copied().collect();
    // Air is one: `cave_air` and `void_air` are what the storage keeps of them.
    let same = |a: BlockState, b: BlockState| a == b || a.air() && b.air();
    let ours: BTreeMap<_, _> = touched
        .into_iter()
        .map(|pos| (pos, state_at(&chunks, pos)))
        .filter(|&(pos, state)| !same(before(pos), state))
        .collect();
    let theirs: BTreeMap<_, _> = cells(result)
        .into_iter()
        .filter(|&(pos, state)| !same(before(pos), state))
        .collect();
    let theirs_destroyed = cells(destroyed);
    (ours != theirs || chunks.destroyed != theirs_destroyed)
        .then(|| format!("{line}\n ours {ours:?}\n destroyed {:?}", chunks.destroyed))
}

#[test]
fn neighbour_updates_match_vanilla() {
    let other = std::env::var("BLAZEROD_UPDATES").ok();
    let other = other.map(|path| std::fs::read_to_string(path).expect("vectors"));
    let lines = other.as_deref().unwrap_or(include_str!("updates.txt"));
    let lines: Vec<_> = lines
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    let differences: Vec<_> = lines.iter().filter_map(|line| replay(line)).collect();
    println!("{} cases, {} differences", lines.len(), differences.len());
    if let Ok(path) = std::env::var("BLAZEROD_DIFFERENCES") {
        std::fs::write(path, differences.join("\n")).expect("written");
    }
    let first: Vec<_> = differences.iter().take(3).collect();
    assert!(
        lines.len() > 100 && differences.is_empty(),
        "{} differences: {first:#?}",
        differences.len()
    );
}

#[test]
fn the_chain_stops_at_the_configured_number_of_updates() {
    let carpet = Block::from_name("minecraft:white_carpet")
        .expect("block")
        .default_state();
    let stone = Block::STONE.default_state();
    // Ten carpets on a floor that goes: each removal calls for the next.
    let left = |max| {
        let mut chunks = chunks();
        chunks.max_chained = max;
        put(&mut chunks, ([0, 63, 0], stone));
        for y in 64..74 {
            put(&mut chunks, ([0, y, 0], carpet));
        }
        let air = Block::AIR.default_state();
        chunks.change_block([0, 63, 0], air, UPDATE_ALL);
        (64..74)
            .filter(|&y| state_at(&chunks, [0, y, 0]) == carpet)
            .count()
    };
    assert_eq!(left(None), 0);
    assert_eq!(left(Some(-1)), 0);
    assert_eq!(left(Some(1)), 9);
    assert_eq!(left(Some(0)), 10);
    // Vanilla: each destroyed carpet also counts its `neighborChanged`.
    let vanilla = [7, 13, 14, 20, 40].map(|max| left(Some(max)));
    assert_eq!(vanilla, [9, 8, 8, 7, 4]);
}

#[test]
fn a_known_shape_is_not_updated() {
    let torch = Block::TORCH.default_state();
    let mut chunks = chunks();
    put(&mut chunks, ([0, 63, 0], Block::STONE.default_state()));
    put(&mut chunks, ([0, 64, 0], torch));
    let air = Block::AIR.default_state();
    assert!(chunks.change_block([0, 63, 0], air, UPDATE_ALL | UPDATE_KNOWN_SHAPE));
    assert_eq!(state_at(&chunks, [0, 64, 0]), torch);
}

#[test]
fn nothing_is_written_beyond_the_last_chunk() {
    let mut chunks = chunks();
    let empty = Arc::new(Section::new(0, 1));
    let layers = || vec![SectionLight::Absent; 26].into_boxed_slice();
    let light = Arc::new(ChunkLight {
        sky: layers(),
        block: layers(),
    });
    let stone = Block::STONE.default_state();
    let last = i32::try_from(MAX_CHUNK).expect("fits");
    for (x, written) in [
        (last, true),
        (last + 1, false),
        (-last, true),
        (-last - 1, false),
    ] {
        let pos = ChunkPos { x, z: 0 };
        let chunk = Chunk::new(pos, -64, vec![empty.clone(); 24]);
        chunks.want(pos, true);
        chunks.insert(pos, Ok(Arc::new(LoadedChunk::new(chunk, light.clone()))));
        assert_eq!(
            chunks.change_block([x * 16, 0, 0], stone, UPDATE_ALL),
            written,
            "{x}"
        );
    }
}

#[test]
fn a_write_outside_the_height_leaves_a_shared_chunk_alone() {
    let mut chunks = chunks();
    let pos = ChunkPos { x: 0, z: 0 };
    let shared = chunks.get(pos).expect("chunk").clone();
    let stone = Block::STONE.default_state();
    for y in [-65, 320] {
        assert!(!chunks.change_block([0, y, 0], stone, UPDATE_ALL));
    }
    assert!(Arc::ptr_eq(&shared, chunks.get(pos).expect("chunk")));
}

#[test]
fn a_chain_goes_no_deeper_than_512_changes() {
    let carpet = Block::from_name("minecraft:white_carpet")
        .expect("block")
        .default_state();
    // A world taller than the overworld, for a column longer than the limit.
    let mut chunks = chunks();
    let pos = ChunkPos { x: 0, z: 0 };
    let layers = || vec![SectionLight::Absent; 42].into_boxed_slice();
    let light = Arc::new(ChunkLight {
        sky: layers(),
        block: layers(),
    });
    let empty = Arc::new(Section::new(0, 1));
    let chunk = Chunk::new(pos, -64, vec![empty; 40]);
    chunks.want(pos, false);
    chunks.want(pos, true);
    chunks.insert(pos, Ok(Arc::new(LoadedChunk::new(chunk, light))));
    put(&mut chunks, ([0, -64, 0], Block::STONE.default_state()));
    for y in -63..537 {
        put(&mut chunks, ([0, y, 0], carpet));
    }
    let air = Block::AIR.default_state();
    assert!(chunks.change_block([0, -64, 0], air, UPDATE_ALL));
    assert_eq!(chunks.destroyed.len(), 512);
}
