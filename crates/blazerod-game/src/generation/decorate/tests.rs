use blazerod_data::{Block, ChunkStatus};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;
use blazerod_worldgen::feature::{self, Level};
use blazerod_worldgen::provider::Anchors;
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::generation::Generator;

const SEED: i64 = 1234;

fn compound(entries: impl IntoIterator<Item = (&'static str, Tag)>) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
}

fn overworld() -> NoiseGenerator {
    overworld_of(SEED)
}

fn overworld_of(seed: i64) -> NoiseGenerator {
    let text = |text: &str| Tag::String(text.into());
    let source = compound([
        ("type", text("minecraft:multi_noise")),
        ("preset", text("minecraft:overworld")),
    ]);
    let generator = compound([
        ("type", text("minecraft:noise")),
        ("settings", text("minecraft:overworld")),
        ("biome_source", Tag::Compound(source)),
    ]);
    let stem = compound([
        ("type", text("minecraft:overworld")),
        ("generator", Tag::Compound(generator)),
    ]);
    NoiseGenerator::new(&stem, seed, -64, 384).unwrap()
}

/// Every block of a chunk, and its marks as a file orders them: section by section.
fn content(chunk: &Chunk, mut marks: Vec<[i32; 3]>) -> (Vec<u16>, Vec<[i32; 3]>) {
    let pos = chunk.pos();
    let block = |i: i32| {
        let [x, z, y] = [i & 15, i >> 4 & 15, i >> 8];
        chunk.block(pos.x * 16 + x, y - 64, pos.z * 16 + z).id()
    };
    marks.sort_by_key(|mark| mark[1] >> 4);
    ((0..16 * 16 * 384).map(block).collect(), marks)
}

fn all(held: &[Held]) -> Vec<(Vec<u16>, Vec<[i32; 3]>)> {
    let one = |held: &Held| content(held.saved.chunk(), held.saved.post_processing());
    held.iter().map(one).collect()
}

/// The same blocks as the features run on the chunks as the terrain made them, for a
/// chunk and then for its neighbour, which reads what the first one left.
#[test]
fn a_decoration_of_held_chunks_is_that_of_the_chunks_just_made() {
    let generator = overworld();
    let positions: Vec<_> = (-1..=2)
        .flat_map(|x| (-1..=1).map(move |z| ChunkPos { x, z }))
        .collect();
    let at = |x: i32, z: i32| ((x + 1) * 3 + z + 1) as usize;
    let mut held = Vec::new();
    let mut protos = Vec::new();
    for &pos in &positions {
        let (chunk, unfinished) = generator.generate(pos);
        let unfinished = unfinished.unwrap();
        held.push(Held::generated(chunk.clone(), &unfinished));
        let mut proto = ProtoChunk::new(chunk);
        proto.list_biomes(unfinished.noise_biomes.iter().map(|b| b.get(0)));
        // Those the terrain left.
        proto.post_processing = held.last().unwrap().saved.post_processing();
        protos.push(Some(proto));
    }
    let before = all(&held);
    for x in [0, 1] {
        let indices: Vec<_> = (0..9_i32).map(|i| at(x + i % 3 - 1, i / 3 - 1)).collect();
        let mut nine: [Held; 9] = std::array::from_fn(|i| held[indices[i]].clone());
        generator.decorate(&mut nine).unwrap();
        for (i, chunk) in nine.into_iter().enumerate() {
            held[indices[i]] = chunk;
        }
        let mut nine: [ProtoChunk; 9] = std::array::from_fn(|i| protos[indices[i]].take().unwrap());
        generator
            .features
            .decorate(&mut Region::new(&mut nine), SEED)
            .unwrap();
        for (i, proto) in nine.into_iter().enumerate() {
            protos[indices[i]] = Some(proto);
        }
    }
    let direct: Vec<_> = protos
        .into_iter()
        .map(|proto| {
            let proto = proto.unwrap();
            content(proto.chunk(), proto.post_processing.clone())
        })
        .collect();
    assert!(all(&held) == direct);
    assert!(direct != before);
    for (held, pos) in held.iter().zip(&positions) {
        let expected = if pos.z == 0 && (0..=1).contains(&pos.x) {
            ChunkStatus::FEATURES
        } else {
            ChunkStatus::TERRAIN
        };
        assert_eq!(held.saved.status, expected, "{pos:?}");
    }
}

/// The biomes which only the corners of a chunk have choose features too.
#[test]
fn features_see_the_biomes_of_the_corners() {
    let mut held = overworld().held(ChunkPos { x: 0, z: 0 });
    let listed = held.proto().biomes().clone();
    let other = (0..).find(|id| !listed.contains(id)).unwrap();
    held.corners = vec![other];
    assert!(held.proto().biomes().contains(&other));
}

/// A sealed chunk keeps its blocks, its marks and its status.
#[test]
fn a_decoration_leaves_a_sealed_chunk_as_it_is() {
    let generator = overworld();
    let nine: [Held; 9] = std::array::from_fn(|i| {
        let [x, z] = [i as i32 % 3 - 1, i as i32 / 3 - 1];
        generator.held(ChunkPos { x, z })
    });
    let before = all(&nine);
    let mut open = nine.clone();
    generator.decorate(&mut open).unwrap();
    let open = all(&open);
    let mut sealed = nine;
    for (i, held) in sealed.iter_mut().enumerate() {
        held.sealed = i != 4 && open[i] != before[i];
    }
    let count = sealed.iter().filter(|held| held.sealed).count();
    assert!(count > 0, "nothing to protect");
    generator.decorate(&mut sealed).unwrap();
    let after = all(&sealed);
    for (i, held) in sealed.iter().enumerate() {
        if held.sealed {
            assert!(after[i] == before[i], "chunk {i}");
        }
    }
}

/// A world made with `generate_structures` off has no start where one with it has a
/// pyramid.
#[test]
fn a_world_without_structures_has_no_start() {
    let pyramid = ChunkPos { x: -30, z: 19 };
    let starts = |generator: &NoiseGenerator| {
        let held = generator.held(pyramid);
        let structures = held.saved.structures();
        structures.is_some_and(|structures| match structures.get("starts") {
            Some(Tag::Compound(starts)) => starts.get("minecraft:desert_pyramid").is_some(),
            _ => false,
        })
    };
    let generator = overworld_of(7531);
    assert!(starts(&generator));
    assert!(!starts(&generator.without_structures()));
}

#[test]
fn a_tree_of_a_decoration_joins_the_fence_beside_it() {
    let anchors = Anchors {
        min_y: -64,
        height: 384,
        sea_level: 63,
    };
    let registries = crate::generation::registries().unwrap();
    let oak = feature::configured(&registries, "minecraft:oak", anchors).unwrap();
    let generator = overworld();
    let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
        let pos = ChunkPos {
            x: i as i32 % 3 - 1,
            z: i as i32 / 3 - 1,
        };
        generator.held(pos).proto()
    });
    let mut region = joined(&mut protos);
    // A floor of dirt well above the terrain, and the fence east of the trunk.
    for x in 4..13 {
        for z in 4..13 {
            region.set_block([x, 199, z], Block::DIRT.default_state(), 2);
        }
    }
    region.set_block([9, 200, 8], Block::OAK_FENCE.default_state(), 2);
    assert!(oak.place(&mut region, &mut LegacyRandom::new(1), [8, 200, 8]));
    let fence = region.block([9, 200, 8]);
    assert!(
        fence.properties().any(|p| p == ("west", "true")),
        "{fence:?}"
    );
}

/// Whatever its kind: who reads the chunk next keeps what it does not know.
#[test]
fn an_entity_a_decoration_made_is_kept_in_its_chunk() {
    let mut held = overworld().held(ChunkPos { x: 0, z: 0 });
    let mut proto = held.proto();
    let villager = compound([("id", Tag::String("minecraft:villager".into()))]);
    proto.entities.push(villager.clone());
    unfinished::keep(&mut held.saved, proto, true);
    let kept = held.saved.kept.get("entities");
    assert_eq!(kept, Some(&Tag::List(vec![Tag::Compound(villager)])));
}

/// Chunks of the Nether decorated alone, against vanilla 26.4.1's own feature classes run
/// over the same terrain by `xtask/java/LoneDecoration.java`, which says how: each is the
/// chunk, its biome, how many blocks of the nine chunks its features change and their
/// digest. The terrain is ours: after a change of it, run the program again.
#[test]
fn a_lone_chunk_of_the_nether_is_decorated_as_by_vanillas_classes() {
    use std::fmt::Write as _;
    const SEED: i64 = 899;
    const CASES: [&str; 5] = [
        "17 4 basalt_deltas",
        "30 -8 warped_forest",
        "-7 0 crimson_forest",
        "2 -20 soul_sand_valley",
        "3 5 nether_wastes",
    ];
    let text = |text: &str| Tag::String(text.into());
    let source = compound([
        ("type", text("minecraft:multi_noise")),
        ("preset", text("minecraft:nether")),
    ]);
    let generator = compound([
        ("type", text("minecraft:noise")),
        ("settings", text("minecraft:nether")),
        ("biome_source", Tag::Compound(source)),
    ]);
    let stem = compound([
        ("type", text("minecraft:the_nether")),
        ("generator", Tag::Compound(generator)),
    ]);
    let generator = NoiseGenerator::new(&stem, SEED, 0, 256).unwrap();
    // The nine chunks, x then z then y, as the program reads them.
    let blocks = |protos: &[ProtoChunk; 9]| {
        let mut all = Vec::with_capacity(48 * 48 * 256);
        for x in 0..48 {
            for z in 0..48 {
                let chunk = protos[x / 16 + z / 16 * 3].chunk();
                let pos = chunk.pos();
                let [bx, bz] = [pos.x * 16 + (x % 16) as i32, pos.z * 16 + (z % 16) as i32];
                all.extend((0..256).map(|y| ([bx, y, bz], chunk.block(bx, y, bz).id())));
            }
        }
        all
    };
    let mut found = Vec::new();
    // Both fires are among what the chunks hold.
    let flames = [Block::FIRE, Block::SOUL_FIRE].map(|fire| fire.default_state().id());
    let mut burning = [0; 2];
    for case in CASES {
        let mut words = case.split(' ');
        let [cx, cz] = [(), ()].map(|()| words.next().unwrap().parse::<i32>().unwrap());
        let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let i = i as i32;
            let pos = ChunkPos {
                x: cx + i % 3 - 1,
                z: cz + i / 3 - 1,
            };
            generator.held(pos).proto()
        });
        let before = blocks(&protos);
        if let Ok(dir) = std::env::var("BLAZEROD_TERRAIN_DIR") {
            let mut out = format!("{cx} {cz}\n");
            for &([x, y, z], id) in before.iter().filter(|block| block.1 != 0) {
                writeln!(out, "{x} {y} {z} {id}").unwrap();
            }
            std::fs::write(format!("{dir}/terrain_{cx}_{cz}.txt"), out).unwrap();
        }
        generator
            .features
            .decorate(&mut Region::new(&mut protos), SEED)
            .unwrap();
        let mut digest = 0xcbf2_9ce4_8422_2325_u64;
        let mut changed = 0;
        for ((at, new), (_, old)) in blocks(&protos).into_iter().zip(before) {
            if new != old {
                let [x, y, z] = at;
                for byte in format!("{x} {y} {z} {new}\n").bytes() {
                    digest = (digest ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
                }
                changed += 1;
                for (count, fire) in burning.iter_mut().zip(flames) {
                    *count += u32::from(new == fire);
                }
            }
        }
        let biome = words.next().unwrap();
        found.push(format!("{cx} {cz} {biome} {changed} {digest:016x}"));
    }
    assert_eq!(found, VANILLA);
    assert!(burning[0] > 0 && burning[1] > 0, "{burning:?}");
}

/// What the program prints.
const VANILLA: [&str; 5] = [
    "17 4 basalt_deltas 13665 948bcd77244cca4f",
    "30 -8 warped_forest 1127 ed4df5cec1fdc859",
    "-7 0 crimson_forest 1175 88fe167d3200aab9",
    "2 -20 soul_sand_valley 1114 8b9e17cd41f4a78e",
    "3 5 nether_wastes 803 7a937263362404f5",
];
