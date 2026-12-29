//! Vectors returned by vanilla's `setInitialSpawn` and `PlayerSpawnFinder` on these layers, with
//! the first attempt imposed: "layers radius mode x y z draw [holes] | world spawn | position".
//! With `holes`, water covers the layers except at the columns where `7x + 13z` is a multiple of
//! it: the order of the attempts becomes visible.

use blazerod_data::Block;
use blazerod_world::flat::Layer;

use super::*;

const VECTORS: &str = "\
bedrock,dirt,grass_block 1 survival 15 -60 3 1351 31 | 0 -61 0 | 14.5 -61.0 2.5
bedrock,dirt,grass_block 2 survival 24 -60 23 1539 31 | 0 -61 0 | 23.5 -61.0 21.5
bedrock,dirt,grass_block 5 survival 27 -60 -7 2973 31 | 0 -61 0 | 27.5 -61.0 -4.5
bedrock,dirt,grass_block 16 survival 14 -60 -23 307 3 | 0 -61 0 | 26.5 -61.0 -28.5
bedrock,dirt,grass_block 40 survival 39 -60 -7 3445 11 | 0 -61 0 | 1.5 -61.0 -41.5
bedrock,dirt,grass_block 2 survival 37 -60 24 1883 997 | 0 -61 0 | 37.5 -60.0 24.5
bedrock,dirt,grass_block 31 adventure 9 -60 24 3712 4001 | 0 -61 0 | 9.5 -60.0 24.5
bedrock,dirt,grass_block 2 spectator 33 -60 -44 593 101 | 0 -61 0 | 33.5 -60.0 -43.5
- 10 survival 8 -64 8 3 | 8 -64 8 | 8.5 -64.0 8.5
- 10 adventure 8 64 8 0 | 8 -64 8 | 8.5 -63.0 8.5
stone*384 10 survival 8 -64 8 3 | 0 320 0 | 1.5 320.0 -1.5
stone*383 10 adventure 8 -64 8 0 | 0 319 0 | 8.5 319.0 8.5
water*2 2 survival 110 0 71 4775 | 8 -62 8 | 110.5 -62.0 71.5
oak_fence*2 10 survival 106 0 69 929 | 8 -62 8 | 106.5 -61.0 69.5
oak_fence*2 0 survival 8 -62 8 0 | 8 -62 8 | 8.5 -61.0 8.5
brain_coral*2 0 survival 8 -62 8 0 | 8 -62 8 | 8.5 -63.0 8.5
bedrock,dirt,brain_coral 1 survival 8 -61 8 4 | 8 -61 8 | 8.5 -62.0 8.5
bedrock,dirt,water 1 survival 8 -61 8 4 | 8 -61 8 | 8.5 -61.0 8.5
bedrock,dirt,oak_fence 1 survival 8 -61 8 4 | 0 -62 0 | 8.5 -60.0 8.5
bedrock,dirt,oak_slab 1 survival 8 -61 8 4 | 0 -62 0 | 8.5 -61.0 8.5
bedrock,dirt,oak_leaves 1 survival 8 -61 8 4 | 0 -61 0 | 8.5 -61.0 8.5
bedrock,dirt,scaffolding 1 survival 8 -61 8 4 | 0 -61 0 | 8.5 -61.0 8.5
bedrock,dirt,composter 1 survival 8 -61 8 4 | 0 -62 0 | 8.5 -61.0 8.5
bedrock,dirt,snow 1 survival 8 -61 8 4 | 0 -62 0 | 8.5 -62.0 8.5
stone,air,stone 0 adventure 8 -63 8 0 | 0 -61 0 | 8.5 -61.0 8.5
chorus_flower 1 survival 8 -61 8 0 | 8 -63 8 | 8.5 -63.0 8.5
oak_fence*2,slime_block 40 spectator -18 330 18 4461 | 0 -61 0 | -17.5 330.0 18.5
";

fn settings(layers: &str) -> FlatSettings {
    let layer = |layer: &str| {
        let (name, height) = layer.split_once('*').unwrap_or((layer, "1"));
        Layer {
            height: height.parse().unwrap(),
            block: Block::from_name(&format!("minecraft:{name}")).unwrap(),
        }
    };
    let layers = layers.split(',').filter(|&l| l != "-").map(layer).collect();
    FlatSettings { layers, biome: 0 }
}

#[test]
fn vanilla_vectors() {
    for line in VECTORS.lines() {
        let parts: Vec<&str> = line.split(" | ").collect();
        let case: Vec<&str> = parts[0].split(' ').collect();
        let number = |i: usize| -> i32 { case[i].parse().unwrap() };
        let game_type = match case[2] {
            "survival" => GameType::Survival,
            "creative" => GameType::Creative,
            "adventure" => GameType::Adventure,
            _ => GameType::Spectator,
        };
        let settings = settings(case[0]);
        let flat = settings.generator(-64, 384, 100);
        let holes = case.get(7).map_or(0, |_| number(7));
        let top = settings.spawn_height(-64, 384);
        let chunk = |pos: ChunkPos| {
            let mut chunk = flat.generate(pos);
            for (x, z) in (0..16).flat_map(|x| (0..16).map(move |z| (x, z))) {
                if holes > 0
                    && ((pos.x * 16 + x) * 7 + (pos.z * 16 + z) * 13).rem_euclid(holes) != 0
                {
                    chunk.set_block(x, top, z, Block::WATER.default_state());
                }
            }
            chunk
        };
        let world = initial_spawn(&settings, &chunk(ChunkPos { x: 0, z: 0 }));
        let around = [number(3), number(4), number(5)];
        let offset = number(6) as u32;
        let found = find_spawn(chunk, around, game_type, number(1), |_| offset);
        let [x, y, z] = world.pos;
        let [fx, fy, fz] = found;
        assert_eq!(format!("{x} {y} {z}"), parts[1], "{line}");
        assert_eq!(format!("{fx:?} {fy:?} {fz:?}"), parts[2], "{line}");
        assert_eq!(world.dimension, "minecraft:overworld");
    }
}

/// `PlayerSpawnFinder`: at most 1,024 attempts, and the border reduces the radius.
#[test]
fn candidates_are_bounded() {
    let flat = FlatSettings::default_with(0).generator(-64, 384, 100);
    let bound = |around, radius| {
        let mut seen = 0;
        find_spawn(
            |pos| flat.generate(pos),
            around,
            GameType::Survival,
            radius,
            |count| {
                seen = count;
                0
            },
        );
        seen
    };
    assert_eq!(bound([0, -60, 0], 0), 1);
    assert_eq!(bound([0, -60, 0], -5), 1);
    assert_eq!(bound([0, -60, 0], 10), 441);
    assert_eq!(bound([0, -60, 0], i32::MAX), 1024);
    assert_eq!(bound([29_999_982, -60, 0], 10), 25);
    assert_eq!(bound([0, -60, -29_999_983], 10), 9);
    assert_eq!(bound([0, -60, 29_999_990], 10), 9);
}

/// A waterlogged block with a full top is not ground (vanilla: spawn at (8, -61, 8)).
#[test]
fn waterlogged_ground_is_refused() {
    let settings = settings("bedrock,dirt,oak_slab");
    let flat = settings.generator(-64, 384, 100);
    let slab = Block::OAK_SLAB.default_state();
    let slab = slab.with_property("type", "top").unwrap();
    let slab = slab.with_property("waterlogged", "true").unwrap();
    let mut chunk = flat.generate(ChunkPos { x: 0, z: 0 });
    for (x, z) in (0..16).flat_map(|x| (0..16).map(move |z| (x, z))) {
        chunk.set_block(x, -62, z, slab);
    }
    assert_eq!(initial_spawn(&settings, &chunk).pos, [8, -61, 8]);
}

/// A spawn point of `level.dat` at the limits of `i32`, like the real `PlayerSpawnFinder`.
#[test]
fn extreme_spawn_points() {
    let flat = settings("bedrock,dirt*2,grass_block").generator(-64, 384, 100);
    let find = |around, game_type, offset| {
        find_spawn(|pos| flat.generate(pos), around, game_type, 10, |_| offset)
    };
    let (min, max) = (i32::MIN, i32::MAX);
    for [x, z] in [[min, 8], [max, 8], [8, min], [8, max], [max, min]] {
        let found = find([x, -60, z], GameType::Adventure, 0);
        assert_eq!(found, [f64::from(x) + 0.5, -60.0, f64::from(z) + 0.5]);
    }
    // Below the smallest `i32` comes the largest: the descent restarts from the sky.
    for y in [min, max, max - 1, 1_000_000] {
        let found = find([8, y, 8], GameType::Adventure, 0);
        assert_eq!(found, [8.5, -60.0, 8.5], "{y}");
    }
    assert_eq!(
        find([8, min + 1, 8], GameType::Adventure, 0)[1],
        f64::from(min + 1)
    );
    // Beyond the border, nine candidates around the point; they wrap around as in Java.
    for around in [[max, min, 8], [min, max, 8], [8, max, max], [8, min, min]] {
        let [x, y, z] = around;
        let mut ours: Vec<[f64; 3]> = (0..9)
            .map(|offset| find(around, GameType::Survival, offset))
            .collect();
        let near = |c: i32| [-1, 0, 1].map(|d| f64::from(c.wrapping_add(d)) + 0.5);
        let mut theirs: Vec<[f64; 3]> = near(x)
            .iter()
            .flat_map(|&x| near(z).map(|z| [x, -60.0, z]))
            .collect();
        ours.sort_by(|a, b| a.partial_cmp(b).unwrap());
        theirs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(ours, theirs, "{x} {y} {z}");
    }
}

/// The offsets from the origin of the 121 chunks, in the order they are looked at.
#[rustfmt::skip]
const SPIRAL: [(i32, i32); 121] = [
    (0, 0), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1), (2, -1), (2, 0),
    (2, 1), (2, 2), (1, 2), (0, 2), (-1, 2), (-2, 2), (-2, 1), (-2, 0), (-2, -1), (-2, -2),
    (-1, -2), (0, -2), (1, -2), (2, -2), (3, -2), (3, -1), (3, 0), (3, 1), (3, 2), (3, 3), (2, 3),
    (1, 3), (0, 3), (-1, 3), (-2, 3), (-3, 3), (-3, 2), (-3, 1), (-3, 0), (-3, -1), (-3, -2),
    (-3, -3), (-2, -3), (-1, -3), (0, -3), (1, -3), (2, -3), (3, -3), (4, -3), (4, -2), (4, -1),
    (4, 0), (4, 1), (4, 2), (4, 3), (4, 4), (3, 4), (2, 4), (1, 4), (0, 4), (-1, 4), (-2, 4),
    (-3, 4), (-4, 4), (-4, 3), (-4, 2), (-4, 1), (-4, 0), (-4, -1), (-4, -2), (-4, -3), (-4, -4),
    (-3, -4), (-2, -4), (-1, -4), (0, -4), (1, -4), (2, -4), (3, -4), (4, -4), (5, -4), (5, -3),
    (5, -2), (5, -1), (5, 0), (5, 1), (5, 2), (5, 3), (5, 4), (5, 5), (4, 5), (3, 5), (2, 5),
    (1, 5), (0, 5), (-1, 5), (-2, 5), (-3, 5), (-4, 5), (-5, 5), (-5, 4), (-5, 3), (-5, 2),
    (-5, 1), (-5, 0), (-5, -1), (-5, -2), (-5, -3), (-5, -4), (-5, -5), (-4, -5), (-3, -5),
    (-2, -5), (-1, -5), (0, -5), (1, -5), (2, -5), (3, -5), (4, -5), (5, -5),
];

#[test]
fn the_chunks_around_the_origin_are_visited_in_order() {
    let empty = settings("-").generator(-64, 384, 100);
    let origin = ChunkPos { x: 3, z: -7 };
    let mut visited = Vec::new();
    let spawn = noise_spawn(origin, |pos| {
        let offset = (pos.x - origin.x, pos.z - origin.z);
        if visited.last() != Some(&offset) {
            visited.push(offset);
        }
        empty.generate(pos)
    });
    assert_eq!(visited, SPIRAL);
    // Without ground: the middle of the origin chunk.
    assert_eq!(spawn.pos, [3 * 16 + 8, 64, -7 * 16 + 8]);
}

#[test]
fn the_first_chunk_then_the_first_column_which_suit_are_taken() {
    let empty = settings("-").generator(-64, 384, 100);
    let origin = ChunkPos { x: 0, z: 0 };
    let spawn = noise_spawn(origin, |pos| {
        let mut chunk = empty.generate(pos);
        // Two chunks of the spiral have ground, each in two columns.
        if [(-1, 1), (-1, 0)].contains(&(pos.x, pos.z)) {
            for (x, z) in [(3, 1), (2, 9)] {
                chunk.set_block(x, 70, z, Block::STONE.default_state());
            }
        }
        chunk
    });
    assert_eq!(spawn.pos, [-16 + 2, 71, 16 + 9]);
}
