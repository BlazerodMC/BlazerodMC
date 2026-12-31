use std::time::Instant;

use blazerod_data::Block;
use blazerod_world::chunk::Chunk;
use blazerod_world::light::{ChunkLight, SectionLight};
use blazerod_world::section::Section;

use super::*;
use crate::loaded_chunks::LoadedChunk;

/// Nine sections from `y = -64`, air but for `blocks`, by their position in the world.
fn arrive(chunks: &mut LoadedChunks, pos: ChunkPos, blocks: &[([i32; 3], Block)]) {
    let sections = (0..9).map(|_| Arc::new(Section::new(0, 1))).collect();
    let layers = || vec![SectionLight::Absent; 11].into_boxed_slice();
    let light = ChunkLight {
        sky: layers(),
        block: layers(),
    };
    let chunk = Chunk::new(pos, -64, sections);
    let mut loaded = LoadedChunk::new(chunk, Arc::new(light));
    for &([x, y, z], block) in blocks {
        assert_eq!(chunk_of([x, y, z]), pos);
        loaded.set_block(x, y, z, block.default_state()).unwrap();
    }
    loaded.mark_saved();
    chunks.want(pos, true);
    chunks.insert(pos, Ok(Arc::new(loaded)));
}

/// Loaded chunks around these positions, with a block at each.
fn world(blocks: &[([i32; 3], Block)]) -> LoadedChunks {
    let mut chunks = LoadedChunks::default();
    for &(at, _) in blocks {
        let pos = chunk_of(at);
        if chunks.get(pos).is_none() {
            let of: Vec<_> = blocks
                .iter()
                .copied()
                .filter(|&(at, _)| chunk_of(at) == pos)
                .collect();
            arrive(&mut chunks, pos, &of);
        }
    }
    chunks
}

fn any(center: [i32; 3], radius: i32) -> Around {
    Around {
        center,
        radius,
        occupancy: Occupancy::Any,
    }
}

fn positions(found: impl IntoIterator<Item = Found>) -> Vec<[i32; 3]> {
    found.into_iter().map(|(at, _)| at).collect()
}

const HERE: [i32; 3] = [-20, 0, -20];

#[test]
fn a_range_is_a_ball_on_every_side() {
    // Ten blocks each way from here, and one more.
    let near = [
        [-30, 0, -20],
        [-10, 0, -20],
        [-20, -10, -20],
        [-20, 10, -20],
        [-20, 0, -30],
        [-20, 0, -10],
    ];
    let far = [
        [-31, 1, -20],
        [-9, 1, -20],
        [-20, -11, -21],
        [-20, 11, -21],
        [-21, 1, -31],
        [-21, 1, -9],
        // Within the square, outside the ball.
        [-13, 8, -20],
    ];
    let blocks: Vec<_> = near
        .iter()
        .chain(&far)
        .map(|&at| (at, Block::LOOM))
        .collect();
    let chunks = world(&blocks);
    let found = positions(chunks.points_in_range(any(HERE, 10), |_| true));
    assert_eq!(found.len(), near.len(), "{found:?}");
    assert!(near.iter().all(|at| found.contains(at)));
    assert_eq!(chunks.points_in_range(any(HERE, 10), |_| false).count(), 0);
}

#[test]
fn the_order_is_by_chunk_then_height_and_the_closest_comes_first() {
    let (west, north, up, here) = ([-40, 0, -20], [-20, 0, -40], [-20, 20, -20], [-19, 0, -20]);
    let chunks = world(&[
        (here, Block::LOOM),
        (up, Block::LOOM),
        (west, Block::BARREL),
        (north, Block::LOOM),
    ]);
    let around = any(HERE, 48);
    // Chunks by `z` then `x`, from the bottom in each.
    let found = positions(chunks.points_in_range(around, |_| true));
    assert_eq!(found, [north, west, here, up]);
    let closest = positions(chunks.points_closest_first(around, |_| true));
    // West and north are as close as `up`: the order of the range stays.
    assert_eq!(closest, [here, north, west, up]);
    assert_eq!(
        chunks.closest_point(around, |_| true).map(|f| f.0),
        Some(here)
    );
    let fisherman = |kind: &PoiKind| kind.name == "minecraft:fisherman";
    assert_eq!(
        chunks.closest_point(around, fisherman).map(|f| f.0),
        Some(west)
    );
    assert_eq!(
        chunks.point_at(west).map(|r| r.kind.name),
        Some("minecraft:fisherman")
    );
    assert_eq!(chunks.point_at(HERE), None);
    // A chunk which is not there has nothing to say.
    assert_eq!(chunks.point_at([1000, 0, 0]), None);
}

#[test]
fn claims_are_taken_and_given_back_and_their_chunk_is_to_be_written() {
    let (near, far) = ([-19, 0, -20], [-40, 0, -20]);
    let mut chunks = world(&[(near, Block::LOOM), (far, Block::LOOM)]);
    let of = chunk_of(near);
    let unsaved = |chunks: &LoadedChunks| chunks.get(of).unwrap().is_unsaved();
    let queued = |chunks: &mut LoadedChunks| {
        let changed = chunks.take_changed(Instant::now());
        let mut positions: Vec<_> = changed.iter().map(|chunk| chunk.chunk.pos()).collect();
        positions.sort_by_key(|pos| (pos.x, pos.z));
        positions
    };
    assert!(!chunks.release_point(near));
    assert!(!unsaved(&chunks));
    assert_eq!(queued(&mut chunks), []);

    let loom = |_: &PoiKind| true;
    let not_near = |_: &PoiKind, at: [i32; 3]| at != near;
    assert_eq!(chunks.take_point(HERE, 48, loom, not_near), Some(far));
    assert!(!unsaved(&chunks));
    assert_eq!(chunks.take_point(HERE, 48, loom, |_, _| true), Some(near));
    assert!(unsaved(&chunks));
    // Each has its one claim taken.
    assert_eq!(chunks.take_point(HERE, 48, loom, |_, _| true), None);
    let with = |occupancy| Around {
        occupancy,
        ..any(HERE, 48)
    };
    assert_eq!(
        chunks
            .points_in_range(with(Occupancy::HasSpace), loom)
            .count(),
        0
    );
    assert_eq!(
        chunks
            .points_in_range(with(Occupancy::IsOccupied), loom)
            .count(),
        2
    );

    // A claim alone has its chunk written, and so does its return.
    assert_eq!(queued(&mut chunks), [chunk_of(far), of]);
    assert!(chunks.release_point(near));
    assert_eq!(queued(&mut chunks), [of]);
    assert!(!chunks.release_point(near));
    let free = positions(chunks.points_in_range(with(Occupancy::HasSpace), loom));
    assert_eq!(free, [near]);
    assert_eq!(chunks.take_point([0, 0, 0], 3, loom, |_, _| true), None);
}

#[test]
fn a_village_is_near_a_claimed_bed_bell_or_job_block() {
    let bell = [-20, 0, -20];
    let mut chunks = world(&[(bell, Block::BELL), ([-24, 0, -20], Block::LIGHTNING_ROD)]);
    let section = [-2, 0, -2];
    assert_eq!(chunks.sections_to_village(section), 7);
    chunks.take_point(bell, 1, |_| true, |_, _| true).unwrap();
    assert_eq!(chunks.sections_to_village(section), 0);
    // Six sections away is near a village, seven is not; a diagonal counts for one.
    for (dx, dy, dz) in [(1, 0, 0), (0, 1, 0), (0, 0, 1)] {
        for sign in [-1, 1] {
            let away = |by: i32| {
                [
                    section[0] + sign * by * dx,
                    section[1] + sign * by * dy,
                    section[2] + sign * by * dz,
                ]
            };
            assert_eq!(
                chunks.sections_to_village(away(6)),
                6,
                "{sign} {dx}{dy}{dz}"
            );
            assert_eq!(
                chunks.sections_to_village(away(7)),
                7,
                "{sign} {dx}{dy}{dz}"
            );
        }
    }
    assert_eq!(chunks.sections_to_village([1, 3, 1]), 3);
    assert!(chunks.release_point(bell));
    assert_eq!(chunks.sections_to_village(section), 7);
}

/// The chunks which are not loaded are read; the loaded ones are known already.
#[test]
fn a_search_of_locate_takes_the_closest_of_the_loaded_and_the_stored() {
    let chunks = world(&[
        ([-19, 0, -20], Block::LOOM),
        ([-19, 0, -200], Block::BARREL),
    ]);
    let kind = |name| PoiKind::from_name(name).unwrap();
    let (loom, barrel) = (kind("minecraft:shepherd"), kind("minecraft:fisherman"));
    let record = |kind: &'static PoiKind| PoiRecord {
        kind,
        free_tickets: 0,
    };
    let loaded = [chunk_of([-19, 0, -20]), chunk_of([-19, 0, -200])];
    let closest = chunks.point_at([-19, 0, -200]).map(|r| ([-19, 0, -200], r));
    let search = |closest, kinds: &[&'static PoiKind], stored: &[Found]| {
        let mut read = Vec::new();
        let found = locate_stored(HERE, kinds, closest, &loaded, |pos| {
            read.push(pos);
            stored
                .iter()
                .copied()
                .filter(|&(at, _)| chunk_of(at) == pos)
                .collect()
        });
        // Every chunk within 256 blocks, 17 each way, but the loaded ones.
        assert_eq!(read.len(), 35 * 35 - 2);
        assert!(loaded.iter().all(|pos| !read.contains(pos)));
        found.map(|(at, _)| at)
    };
    let near = ([-20, 0, 80], record(barrel));
    assert_eq!(search(closest, &[barrel], &[near]), Some(near.0));
    assert_eq!(search(closest, &[barrel], &[]), Some([-19, 0, -200]));
    // Of another kind.
    let other = ([-20, 0, 80], record(loom));
    assert_eq!(search(closest, &[barrel], &[other]), Some([-19, 0, -200]));
    // As close as the loaded one, on its other side: the chunk of lower `z` comes first.
    let south = ([-19, 0, 160], record(barrel));
    assert_eq!(search(closest, &[barrel], &[south]), Some([-19, 0, -200]));
    // Between two chunks as far north, that of lower `x`; `z` counts before `x`.
    let east = Some(([160, 0, -20], record(barrel)));
    let west = ([-200, 0, -20], record(barrel));
    assert_eq!(search(east, &[barrel], &[west]), Some(west.0));
    let south = ([-20, 0, 160], record(barrel));
    assert_eq!(search(east, &[barrel], &[south]), Some([160, 0, -20]));
    // 256 blocks away and one more.
    let last = |z| ([HERE[0], 0, z], record(loom));
    assert_eq!(search(None, &[loom], &[last(236)]), Some([-20, 0, 236]));
    assert_eq!(search(None, &[loom], &[last(237)]), None);
}
