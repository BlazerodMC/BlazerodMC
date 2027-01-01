//! Where the villages of the overworld start and what the file of their chunk holds,
//! against vanilla 26.4.1. `data/village_starts.txt` comes from a Java program, outside
//! the repository, which chooses among the villages of the set as
//! `ChunkGenerator.createStructures` does, over vanilla's own noise, biomes and
//! `Structure.generate`: for each chunk, the seed, the structure, how many pieces and a
//! hash of the start as `StructureStart.createTag` writes it.

use std::{
    collections::BTreeMap, collections::BTreeSet, fmt::Write as _, num::NonZeroUsize, path::Path,
    sync::Arc,
};

use blazerod_data::{Block, BlockState, TEMPLATES, synced::WORLDGEN_BIOME};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::{
    ChunkPos,
    chunk::Chunk,
    section::{Biomes, Blocks, Section},
};
use blazerod_worldgen::{
    biome::BiomeSource,
    density::Registries,
    feature::Features,
    random::{LegacyRandom, Random, RandomSource, WorldgenRandom, XoroshiroRandom},
    region::{ProtoChunk, Region},
    structure::{
        Piece, PieceKind, Start, Structure, StructureState, StructureType, Structures, alias,
        jigsaw::{Named, StartHeight},
        layout,
        nbt::{read_start, write_start},
        template::Rotation,
    },
    terrain::{Biome, Terrain},
};
use serde_json::{Value, json};

fn registries() -> Registries {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read(path.join("datapack_entries.json"));
    let entries: Value = serde_json::from_slice(&text.expect("run `cargo xtask vanilla`")).unwrap();
    Registries::from_entries(&entries).unwrap()
}

fn biomes() -> Vec<Biome> {
    let biome = |name: &&str| Biome {
        name: (*name).to_owned(),
        temperature: 0.0,
        frozen: false,
    };
    WORLDGEN_BIOME.registry.entries.iter().map(biome).collect()
}

/// The overworld of a seed with the villages switched on, and no other set.
struct World {
    terrain: Terrain,
    source: BiomeSource,
    state: StructureState,
    features: Features,
}

fn world(registries: &Registries, seed: i64) -> World {
    changed_world(registries, seed, |_| {})
}

fn changed_world(registries: &Registries, seed: i64, change: fn(&mut Structures)) -> World {
    world_of(registries, seed, "minecraft:villages", change)
}

/// The same with the structures of `only_set` in place of the villages.
fn world_of(
    registries: &Registries,
    seed: i64,
    only_set: &str,
    change: fn(&mut Structures),
) -> World {
    let overworld = ("overworld", "overworld", -64, 384);
    world_in(registries, overworld, seed, only_set, change)
}

/// [`world_of`] in the dimension of these noise settings, biomes and heights.
fn world_in(
    registries: &Registries,
    (settings, preset, min_y, height): (&str, &str, i32, u32),
    seed: i64,
    only_set: &str,
    change: fn(&mut Structures),
) -> World {
    let biomes = biomes();
    let preset = format!("minecraft:{preset}");
    let source = json!({"type": "minecraft:multi_noise", "preset": preset});
    let source = BiomeSource::from_json(registries, &source, &biomes).unwrap();
    let terrain = Terrain::new(registries, settings, seed, min_y, height).unwrap();
    let mut structures = Structures::load(registries, &biomes).unwrap();
    for structure in &mut structures.structures {
        structure.written = structure.jigsaw.is_some();
    }
    for set in &mut structures.sets {
        if set.name != only_set {
            set.entries.clear();
        }
    }
    change(&mut structures);
    let pooled = structures.pools.features();
    let features = terrain.features_with(registries, &biomes, &source, &pooled);
    let features = features.unwrap();
    let state = terrain.structures(structures, &source, [0, 0], NonZeroUsize::MIN);
    World {
        terrain,
        source,
        state,
        features,
    }
}

/// Keys sorted, every value with its type, as the Java program writes it.
fn canonical(tag: &Tag, text: &mut String) {
    match tag {
        Tag::Compound(compound) => {
            let mut entries: Vec<_> = compound
                .iter()
                .map(|(key, value)| (key.to_string_lossy().to_owned(), value))
                .collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            text.push('{');
            for (key, value) in entries {
                *text += &key;
                text.push('=');
                canonical(value, text);
                text.push(';');
            }
            text.push('}');
        }
        Tag::List(list) => {
            text.push('[');
            for one in list {
                canonical(one, text);
                text.push(',');
            }
            text.push(']');
        }
        Tag::Int(number) => *text += &format!("i{number}"),
        Tag::String(string) => *text += &format!("s{}", string.to_string_lossy()),
        Tag::IntArray(ints) => {
            text.push('I');
            for one in ints {
                *text += &format!("{one},");
            }
        }
        other => panic!("unexpected {other:?}"),
    }
}

/// What `write_start` puts in the file for `start`.
fn written(name: &str, start: &Start) -> (Compound, String) {
    let mut structures = Compound::new();
    write_start(&mut structures, name, start);
    let Some(Tag::Compound(starts)) = structures.get("starts") else {
        panic!("no starts");
    };
    let mut text = String::new();
    canonical(starts.get(name).unwrap(), &mut text);
    (structures, text)
}

fn hash(text: &str) -> i64 {
    text.encode_utf16().fold(0, |hash: i64, unit| {
        hash.wrapping_mul(31).wrapping_add(i64::from(unit))
    })
}

#[test]
fn villages_start_and_are_saved_as_vanillas_are() {
    let registries = registries();
    let mut current: Option<(i64, World)> = None;
    let (mut checked, mut found) = (0, 0);
    for line in include_str!("data/village_starts.txt").lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let number = |i: usize| words[i].parse::<i64>().unwrap();
        let seed = number(1);
        if current.as_ref().is_none_or(|current| current.0 != seed) {
            current = Some((seed, world(&registries, seed)));
        }
        let Some((_, world)) = &current else {
            unreachable!()
        };
        let chunk = [number(2) as i32, number(3) as i32];
        let starts = world
            .terrain
            .structure_starts(&world.state, &world.source, chunk);
        checked += 1;
        if words[4] == "-" {
            assert!(starts.is_empty(), "{line}");
            continue;
        }
        let [start] = starts.as_slice() else {
            panic!("{line}: {} starts", starts.len());
        };
        let name = &world.state.structures().structures[start.structure].name;
        let (structures, text) = written(name, start);
        let ours = (name.as_str(), start.pieces.len() as i64, hash(&text));
        assert_eq!(ours, (words[4], number(5), number(6)), "{line}\n{text}");

        // Read back, every piece is the same; a box made larger for what joins within
        // is that of its element again, as vanilla reads it.
        let read = read_start(
            &structures,
            name,
            start.structure,
            StructureType::Jigsaw,
            chunk,
        );
        let read = read.unwrap_or_else(|| panic!("{line}: not read back"));
        assert_eq!(read.pieces.len(), start.pieces.len());
        for (read, made) in read.pieces.iter().zip(&start.pieces) {
            assert!(matches!(read.kind, PieceKind::Jigsaw(_)));
            assert_eq!(read.kind, made.kind);
            assert_eq!(read.bounds.min, made.bounds.min);
            assert!(read.bounds.max[1] <= made.bounds.max[1]);
        }
        found += 1;
    }
    assert_eq!((checked, found), (30, 18));
}

/// `start_height` is where the first piece is put above the ground, 0 for every village
/// of vanilla's.
#[test]
fn a_village_starts_at_the_height_its_structure_says() {
    let registries = registries();
    let bottom = |world: World| {
        let starts = world
            .terrain
            .structure_starts(&world.state, &world.source, [-203, -670]);
        starts[0].pieces[0].bounds.min[1]
    };
    let raised = changed_world(&registries, 1, |structures| {
        for structure in &mut structures.structures {
            if let Some(config) = &mut structure.jigsaw {
                config.start_height = StartHeight::At(3);
            }
        }
    });
    assert_eq!(bottom(raised), bottom(world(&registries, 1)) + 3);
}

/// Every village with its own start pool an alias of those of two kinds, its height a
/// range of one value and water left alone.
fn aliased_villages(structures: &mut Structures) {
    for structure in &mut structures.structures {
        if let Some(config) = &mut structure.jigsaw {
            let target = |kind| (format!("minecraft:village/{kind}/town_centers"), 1);
            config.aliases = vec![alias::Binding::Random {
                alias: config.start_pool.clone(),
                targets: ["desert", "taiga"].map(target).to_vec(),
            }];
            config.start_height = StartHeight::Uniform(7, 7);
            config.waterlogging = false;
        }
    }
}

fn templates(start: &Start) -> Vec<&str> {
    start.pieces.iter().filter_map(template).collect()
}

fn template(piece: &Piece) -> Option<&str> {
    match &piece.kind {
        PieceKind::Jigsaw(part) => match &part.element {
            Named::Template { location, .. } => Some(location),
            Named::Feature(_) | Named::List(_) => None,
        },
        _ => None,
    }
}

/// The aliases of a start are drawn from the seed of the world and the place of the
/// start, its height included, and a drawn height takes a number before the layout.
#[test]
fn a_start_follows_its_aliases_and_its_drawn_height() {
    let registries = registries();
    let aliased = changed_world(&registries, 1, aliased_villages);
    let at_seven = changed_world(&registries, 1, |structures| {
        aliased_villages(structures);
        for structure in &mut structures.structures {
            if let Some(config) = &mut structure.jigsaw {
                config.start_height = StartHeight::At(7);
            }
        }
    });
    let (mut kinds, mut moved) = (BTreeMap::<&str, usize>::new(), 0);
    let mut chunks = Vec::new();
    for line in include_str!("data/village_starts.txt").lines() {
        let words: Vec<&str> = line.split(' ').collect();
        if words[4] != "-" {
            chunks.push([2, 3].map(|i| words[i].parse::<i32>().unwrap()));
        }
    }
    for chunk in chunks {
        let start = |world: &World| {
            let terrain = &world.terrain;
            terrain.structure_starts(&world.state, &world.source, chunk)
        };
        let Some(found) = start(&aliased).pop() else {
            continue;
        };
        let structure = &aliased.state.structures().structures[found.structure];
        let bindings = &structure.jigsaw.as_ref().unwrap().aliases;
        let position = [chunk[0] * 16, 7, chunk[1] * 16];
        let drawn = alias::resolve(bindings, 1, position);
        let kind = ["desert", "taiga"];
        let kind = kind.into_iter().find(|kind| drawn[0].1.contains(kind));
        let kind = kind.unwrap();
        let centre = templates(&found)[0].to_owned();
        assert!(
            centre.starts_with(&format!("minecraft:village/{kind}/")),
            "{chunk:?}: {centre}, not of {kind}"
        );
        *kinds.entry(kind).or_default() += 1;
        let fixed = start(&at_seven).pop();
        moved += usize::from(fixed.is_none_or(|fixed| templates(&fixed) != templates(&found)));
    }
    assert!(kinds.len() == 2 && moved > 0, "{kinds:?} {moved}");
}

/// The pools an alias may stand for are read with those of the start, though no jigsaw
/// names them, and a structure whose alias stands for what is not written is left
/// without its pieces.
#[test]
fn the_pools_of_the_aliases_are_loaded() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read(path.join("datapack_entries.json")).unwrap();
    let entries: Value = serde_json::from_slice(&text).unwrap();
    let start = "minecraft:village/plains/town_centers";
    // A village whose alias stands for `test:aliased`, a pool of `elements`.
    let load = |elements: Option<Value>| {
        let mut entries = entries.clone();
        let pool = entries["worldgen/template_pool"][start].as_str().unwrap();
        let mut pool: Value = serde_json::from_str(pool).unwrap();
        if let Some(elements) = elements {
            pool["elements"] = elements;
        }
        entries["worldgen/template_pool"]["test:aliased"] = Value::String(pool.to_string());
        let village = &mut entries["worldgen/structure"]["minecraft:village_plains"];
        let mut json: Value = serde_json::from_str(village.as_str().unwrap()).unwrap();
        json["pool_aliases"] = json!([
            {"type": "minecraft:direct", "alias": "test:alias", "target": "test:aliased"}]);
        *village = Value::String(json.to_string());
        let registries = Registries::from_entries(&entries).unwrap();
        Structures::load(&registries, &biomes()).unwrap()
    };
    let plains = |structures: &Structures| {
        let named = |one: &&Structure| one.name == "minecraft:village_plains";
        structures
            .structures
            .iter()
            .find(named)
            .unwrap()
            .jigsaw
            .is_some()
    };
    let read = load(None);
    assert!(read.pools.get("test:aliased").is_some() && plains(&read));
    let unwritten = json!([{"weight": 1, "element": {
        "element_type": "minecraft:list_pool_element", "projection": "rigid", "elements": []}}]);
    let left = load(Some(unwritten));
    assert!(!plains(&left));
}

/// The block entities of the templates of the trial chambers keep what vanilla saves in
/// them, and their containers the loot table they are to be given.
#[test]
fn the_templates_of_the_trial_chambers_keep_their_block_entities() {
    let mut held = BTreeMap::new();
    let mut tables = BTreeSet::new();
    let chambers = TEMPLATES
        .iter()
        .filter(|(name, _)| name.starts_with("minecraft:trial_chambers/"));
    for (_, template) in chambers {
        for (_, bytes) in template.data {
            let (entity, _) = blazerod_nbt::read_named(bytes, 1 << 20).unwrap();
            let Some(Tag::String(id)) = entity.get("id") else {
                panic!("no id");
            };
            let id = id.to_string_lossy();
            let given = ["x", "y", "z", "LootTable", "LootTableSeed"];
            assert!(given.iter().all(|key| entity.get(key).is_none()), "{id}");
            let has = |key| entity.get(key).is_some();
            match id.as_str() {
                "minecraft:vault" => assert!(has("config")),
                "minecraft:trial_spawner" => {
                    assert!(has("normal_config") && has("ominous_config"));
                }
                _ => {}
            }
            *held.entry(id).or_insert(0) += 1;
        }
        let loot = template
            .held
            .iter()
            .filter_map(|held| Some(held.strip_prefix("minecraft:")?.split_once('/')?.0));
        tables.extend(loot);
    }
    let held: Vec<(&str, i32)> = held.iter().map(|(id, &n)| (id.as_str(), n)).collect();
    let expected = [
        ("minecraft:decorated_pot", 5),
        ("minecraft:dispenser", 1),
        ("minecraft:hopper", 1),
        ("minecraft:trial_spawner", 14),
        ("minecraft:vault", 2),
    ];
    assert_eq!(held, expected);
    let tables: Vec<&str> = tables.into_iter().collect();
    assert_eq!(tables, ["chests", "dispensers", "pots"]);
}

/// The pieces of a structure which leaves water alone take none of what is there.
#[test]
fn a_piece_which_leaves_water_alone_takes_none_in_the_world() {
    let registries = registries();
    let soaked = |world: World| {
        let chunk = [-203, -670];
        let mut starts = world
            .terrain
            .structure_starts(&world.state, &world.source, chunk);
        let mut start = starts.pop().unwrap();
        assert!(!start.pieces.is_empty());
        let bounds = start.bounds().unwrap();
        let low = [bounds.min[0] >> 4, bounds.min[2] >> 4];
        let high = [bounds.max[0] >> 4, bounds.max[2] >> 4];
        let mut found = 0;
        for x in low[0]..=high[0] {
            for z in low[1]..=high[1] {
                let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
                    let [dx, dz] = [i as i32 % 3 - 1, i as i32 / 3 - 1];
                    flooded([x + dx, z + dz], bounds.min[1]..=bounds.max[1])
                });
                let mut region = Region::new(&mut protos);
                let mut random = WorldgenRandom::new(Random::Xoroshiro(XoroshiroRandom::new(0)));
                let structures = world.state.structures();
                start.place_from(
                    Some((&structures.pools, &world.features)),
                    &world.terrain,
                    &mut region,
                    &mut random,
                    &|_, _, state, _, _| state,
                );
                for y in bounds.min[1]..=bounds.max[1] {
                    for at in 0..256 {
                        let pos = [x * 16 + at % 16, y, z * 16 + at / 16];
                        let [x, y, z] = pos;
                        let state = protos[4].chunk().block(x, y, z);
                        let wet = state.properties().any(|p| p == ("waterlogged", "true"));
                        found += usize::from(wet);
                    }
                }
            }
        }
        found
    };
    let dry = changed_world(&registries, 1, |structures| {
        for structure in &mut structures.structures {
            if let Some(config) = &mut structure.jigsaw {
                config.waterlogging = false;
            }
        }
    });
    let (dry, wet) = (soaked(dry), soaked(world(&registries, 1)));
    assert!(wet > dry, "{wet} {dry}");
}

/// Water at each height of `heights`.
fn flooded(at: [i32; 2], heights: std::ops::RangeInclusive<i32>) -> ProtoChunk {
    let mut chunk = flat_chunk(at);
    for y in heights {
        for column in 0..256 {
            let (x, z) = (at[0] * 16 + column % 16, at[1] * 16 + column / 16);
            chunk.set_generated_block(x, y, z, Block::WATER.default_state());
        }
    }
    ProtoChunk::new(chunk)
}

/// The chunks which refer to a village reach 12 blocks further than its pieces.
#[test]
fn a_village_reaches_as_far_as_the_ground_it_shapes() {
    use blazerod_worldgen::structure::TerrainAdjustment;
    let world = world(&registries(), 1);
    let starts = world
        .terrain
        .structure_starts(&world.state, &world.source, [-203, -670]);
    let bounds = starts[0].bounds().unwrap();
    let reach = starts[0].reach(TerrainAdjustment::BeardThin).unwrap();
    assert_eq!(reach.min, bounds.min.map(|at| at - 12));
    assert_eq!(reach.max, bounds.max.map(|at| at + 12));
    assert_eq!(starts[0].reach(TerrainAdjustment::None), Some(bounds));
}

/// The heights of a layout are those of the noise column (`getFirstFreeHeight` of the
/// generator), before any carver: where one lowered the ground a village is joined on,
/// the two give two villages, and the start is that of the noise.
#[test]
fn a_village_is_laid_out_over_the_noise_and_not_the_carved_ground() {
    let registries = registries();
    let seed = 1;
    let world = world(&registries, seed);
    let carvers = world.terrain.carvers(&registries, &biomes()).unwrap();
    let structures = world.state.structures();
    let chunk = [-301, -364];
    let starts = world
        .terrain
        .structure_starts(&world.state, &world.source, chunk);
    let [start] = starts.as_slice() else {
        panic!("no village at {chunk:?}");
    };
    let structure = &structures.structures[start.structure];
    let asked = structure.jigsaw.as_ref().unwrap();
    let config = layout::Config {
        start_pool: structures.pools.get(&asked.start_pool).unwrap().0,
        start_jigsaw: asked.start_jigsaw.clone(),
        depth: asked.depth,
        expansion_hack: asked.expansion_hack,
        on_ground: asked.on_ground,
        horizontal: asked.horizontal,
        vertical: asked.vertical,
        padding: asked.padding,
        aliases: Vec::new(),
    };
    let lay = |height: &dyn Fn(i32, i32) -> i32| {
        let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
        random.set_large_feature_seed(seed, chunk[0], chunk[1]);
        let position = [
            chunk[0] * 16,
            asked.start_height.sample(&mut random),
            chunk[1] * 16,
        ];
        let pools = &structures.pools;
        let world = [-64, 319];
        let all = |_| true;
        let layout = layout::assemble(pools, &config, position, world, &mut random, height, all);
        let pieces = layout.unwrap().pieces;
        pieces.iter().map(|piece| piece.bounds).collect::<Vec<_>>()
    };
    let noise = |x, z| world.terrain.base_height(x, z);
    let carved = |x: i32, z: i32| {
        let mask = world
            .terrain
            .carving_mask(&carvers, &world.source, x >> 4, z >> 4);
        let mut height = noise(x, z);
        while mask.is_carved((x & 15) as usize, height - 1, (z & 15) as usize) {
            height -= 1;
        }
        height
    };
    let ours: Vec<_> = start.pieces.iter().map(|piece| piece.bounds).collect();
    assert_eq!(ours, lay(&noise));
    assert_ne!(ours, lay(&carved));
}

/// A chunk of a flat world: stone under a layer of grass at 63.
fn flat(at: [i32; 2]) -> ProtoChunk {
    ProtoChunk::new(flat_chunk(at))
}

fn flat_chunk([x, z]: [i32; 2]) -> Chunk {
    let pos = ChunkPos { x, z };
    let state = |block: Block| block.default_state();
    let sections = (0..24).map(|i| {
        let block = if i < 8 { Block::STONE } else { Block::AIR };
        let blocks = Blocks::new(state(block).id(), BlockState::COUNT);
        Arc::new(Section::from_parts(blocks, Biomes::new(0, 1)))
    });
    let mut chunk = Chunk::new(pos, -64, sections.collect());
    for dx in 0..16 {
        for dz in 0..16 {
            let [x, z] = [x * 16 + dx, z * 16 + dz];
            chunk.set_generated_block(x, 63, z, state(Block::GRASS_BLOCK));
        }
    }
    chunk
}

/// `village_blocks.txt`: villages of vanilla's generator placed chunk by chunk on flat
/// ground, each chunk anew, by vanilla: how many blocks changed and chests have loot,
/// the next draw of the generator after, and a hash of the blocks, loot tables and
/// their seeds. The features of the pools are left out on both sides (#899).
#[test]
fn the_templates_of_a_village_are_written_as_vanilla_writes_them() {
    let registries = registries();
    let mut lines = BTreeMap::<(i64, [i32; 2]), BTreeMap<[i32; 2], Vec<i64>>>::new();
    for line in include_str!("data/village_blocks.txt").lines() {
        let n: Vec<i64> = line
            .split(' ')
            .skip(1)
            .map(|w| w.parse().unwrap())
            .collect();
        let at = |i: usize| n[i] as i32;
        let chunks = lines.entry((n[0], [at(1), at(2)])).or_default();
        chunks.insert([at(3), at(4)], n[5..].to_vec());
    }
    let connect = |_: &Region<'_>, _: [i32; 3], state, _: usize, _| state;
    let mut villages = 0;
    for (&(seed, start_chunk), chunks) in &lines {
        let world = world(&registries, seed);
        let starts = world
            .terrain
            .structure_starts(&world.state, &world.source, start_chunk);
        let mut start = starts.into_iter().next().unwrap();
        let structures = world.state.structures();
        let step = structures.structures[start.structure].step;
        let before = &structures.structures[..start.structure];
        let index = before.iter().filter(|other| other.step == step).count();
        let saved: usize = start.pieces.iter().map(entities_written).sum();
        let mut made = 0;
        let bounds = start.bounds().unwrap();
        let [low, high] = [bounds.min, bounds.max].map(|at| [at[0] >> 4, at[2] >> 4]);
        for x in low[0]..=high[0] {
            for z in low[1]..=high[1] {
                let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
                    let [dx, dz] = [i as i32 % 3 - 1, i as i32 / 3 - 1];
                    flat([x + dx, z + dz])
                });
                let mut random = WorldgenRandom::new(Random::Xoroshiro(XoroshiroRandom::new(0)));
                let decoration = random.set_decoration_seed(seed, x * 16, z * 16);
                random.set_feature_seed(decoration, index as i32, step as i32);
                let mut region = Region::new(&mut protos);
                region.join_with(logs);
                start.place_from(
                    Some((&structures.pools, &world.features)),
                    &world.terrain,
                    &mut region,
                    &mut random,
                    &connect,
                );
                made += protos.iter().map(|p| p.entities.len()).sum::<usize>();
                let (blocks, text) = changes(&protos);
                let Some(wanted) = chunks.get(&[x, z]) else {
                    assert_eq!(blocks, 0, "seed {seed}, chunk {x} {z}");
                    continue;
                };
                let looted = protos.iter().map(|proto| proto.loot.len() as i64).sum();
                let found = vec![blocks, looted, random.next_long(), hash(&text)];
                assert_eq!(&found, wanted, "seed {seed}, chunk {x} {z}");
            }
        }
        // Each entity of each template, in one chunk and one only.
        assert!(saved > 0, "seed {seed}");
        assert_eq!(made, saved, "seed {seed}");
        villages += 1;
    }
    assert_eq!(villages, 12);
}

/// Both templates of a list are written, the second over the first: the watchtower of
/// the outpost vanilla 26.4.1 locates at 96, 3168 in seed 899 is cobblestone, mossy
/// where the overgrown one, rotted down to one block in twenty, was left.
#[test]
fn the_two_templates_of_a_watchtower_are_written() {
    let registries = registries();
    let world = world_of(&registries, 899, "minecraft:pillager_outposts", |_| {});
    let starts = world
        .terrain
        .structure_starts(&world.state, &world.source, [6, 198]);
    let mut start = starts.into_iter().next().expect("an outpost");
    let tower = start.pieces.iter().find_map(|piece| match &piece.kind {
        PieceKind::Jigsaw(part) if matches!(part.element, Named::List(_)) => Some(piece.bounds),
        _ => None,
    });
    let tower = tower.expect("a tower");
    let middle = [0, 2].map(|a| (tower.min[a] + tower.max[a]) >> 5);
    let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
        let [dx, dz] = [i as i32 % 3 - 1, i as i32 / 3 - 1];
        flat([middle[0] + dx, middle[1] + dz])
    });
    let mut random = WorldgenRandom::new(Random::Xoroshiro(XoroshiroRandom::new(0)));
    let structures = world.state.structures();
    let connect = |_: &Region<'_>, _: [i32; 3], state, _: usize, _| state;
    start.place_from(
        Some((&structures.pools, &world.features)),
        &world.terrain,
        &mut Region::new(&mut protos),
        &mut random,
        &connect,
    );
    let chunk = protos[4].chunk();
    let count = |block: Block| {
        let heights = tower.min[1]..=tower.max[1];
        let places = heights.flat_map(|y| (0..256).map(move |i| [i % 16, y, i / 16]));
        let found = places.filter(|&[x, y, z]| chunk.block(x, y, z).block() == block);
        found.count()
    };
    let [plain, mossy] = [Block::COBBLESTONE, Block::MOSSY_COBBLESTONE].map(count);
    assert!(mossy > 0 && plain > mossy, "{plain} {mossy}");
}

/// How many entities of a piece's template are written. As in vanilla, a piece is placed
/// only in the chunks its box meets: an entity saved outside its template, turned over the
/// edge of such a chunk, is lost (some villager babies and cats).
fn entities_written(piece: &Piece) -> usize {
    let PieceKind::Jigsaw(part) = &piece.kind else {
        return 0;
    };
    let Named::Template { location, .. } = &part.element else {
        return 0;
    };
    let Some(found) = TEMPLATES.iter().find(|template| template.0 == location) else {
        return 0;
    };
    let chunk = |x: i32, z: i32| [x >> 4, z >> 4];
    let [low, high] = [piece.bounds.min, piece.bounds.max].map(|at| chunk(at[0], at[2]));
    let written = found.1.entities.iter().filter(|entity| {
        let [x, _, z] = entity.block;
        let [x, z] = match part.rotation {
            Rotation::None => [x, z],
            Rotation::Quarter => [-z, x],
            Rotation::Half => [-x, -z],
            Rotation::ThreeQuarters => [z, -x],
        };
        let at = chunk(part.position[0] + x, part.position[2] + z);
        (0..2).all(|i| (low[i]..=high[i]).contains(&at[i]))
    });
    written.count()
}

/// Fences join a log beside them, the only connection which the features of these villages
/// ask for: the server's own are in `blazerod-game`.
fn logs(
    _: &Region<'_>,
    _: [i32; 3],
    state: BlockState,
    towards: usize,
    neighbour: BlockState,
) -> BlockState {
    let side = ["", "", "north", "south", "west", "east"][towards];
    if neighbour.block() == Block::OAK_LOG {
        state.with_property(side, "true").unwrap_or(state)
    } else {
        state
    }
}

/// How many blocks of the flat ground changed, in the chunk decorated and around it where
/// a feature reaches further, and a line for each, then for each loot.
fn changes(protos: &[ProtoChunk; 9]) -> (i64, String) {
    let mut blocks = Vec::new();
    for proto in protos {
        let pos = proto.chunk().pos();
        let ground = flat([pos.x, pos.z]);
        for y in -64..320 {
            for z in pos.z * 16..pos.z * 16 + 16 {
                for x in pos.x * 16..pos.x * 16 + 16 {
                    let state = proto.chunk().block(x, y, z);
                    if state != ground.chunk().block(x, y, z) {
                        blocks.push(([y, z, x], state.id()));
                    }
                }
            }
        }
    }
    blocks.sort_unstable_by_key(|block| block.0);
    let mut text = String::new();
    for ([y, z, x], state) in &blocks {
        writeln!(text, "B {x} {y} {z} {state}").unwrap();
    }
    let mut loot: Vec<_> = protos.iter().flat_map(|proto| &proto.loot).collect();
    loot.sort_by_key(|&(&[x, y, z], _)| (y, z, x));
    for (&[x, y, z], loot) in loot {
        writeln!(text, "L {x} {y} {z} {} {}", loot.table, loot.seed).unwrap();
    }
    (blocks.len() as i64, text)
}

/// The other jigsaw structures ask for what is not written: they stay off.
#[test]
fn of_the_jigsaw_structures_those_compared_with_vanilla_are_switched_on() {
    let structures = Structures::load(&registries(), &biomes()).unwrap();
    let on: Vec<&str> = structures
        .structures
        .iter()
        .filter(|structure| structure.written && structure.kind == StructureType::Jigsaw)
        .map(|structure| structure.name.as_str())
        .collect();
    let villages = ["desert", "plains", "savanna", "snowy", "taiga"];
    let others = [
        "ancient_city",
        "bastion_remnant",
        "pillager_outpost",
        "trail_ruins",
        "trial_chambers",
    ];
    let mut expected = others.map(|name| format!("minecraft:{name}")).to_vec();
    expected.extend(villages.map(|kind| format!("minecraft:village_{kind}")));
    assert_eq!(on, expected);
}

/// What vanilla 26.4.1 saved in the chunks of two seeds which the set of the ancient cities
/// picks: four cities, by their number of pieces and the hash of all that is written of
/// them, and chunks without one.
#[test]
fn ancient_cities_start_and_are_saved_as_vanillas_are() {
    let registries = registries();
    let mut current: Option<(i64, World)> = None;
    let (mut checked, mut found) = (0, 0);
    for line in include_str!("data/ancient_city_starts.txt").lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let number = |i: usize| words[i].parse::<i64>().unwrap();
        let seed = number(1);
        if current.as_ref().is_none_or(|current| current.0 != seed) {
            let world = world_of(&registries, seed, "minecraft:ancient_cities", |_| {});
            current = Some((seed, world));
        }
        let Some((_, world)) = &current else {
            unreachable!()
        };
        let chunk = [number(2) as i32, number(3) as i32];
        let starts = world
            .terrain
            .structure_starts(&world.state, &world.source, chunk);
        checked += 1;
        if words[4] == "-" {
            assert!(starts.is_empty(), "{line}");
            continue;
        }
        let [start] = starts.as_slice() else {
            panic!("{line}: {} starts", starts.len());
        };
        let name = &world.state.structures().structures[start.structure].name;
        let (_, text) = written(name, start);
        let ours = (name.as_str(), start.pieces.len() as i64, hash(&text));
        assert_eq!(ours, (words[4], number(5), number(6)), "{line}\n{text}");
        found += 1;
    }
    assert_eq!((checked, found), (16, 4));
}

/// Where vanilla 26.4.1 puts four trail ruins of two seeds: how many pieces, and the
/// boxes of the first and of the last, as the chunk of the start saves them.
#[test]
fn trail_ruins_start_as_vanillas_do() {
    type Ends = [[i32; 6]; 2];
    let ruins: [(i64, [i32; 2], usize, Ends); 4] = [
        (
            899,
            [-9, -22],
            17,
            [
                [-148, 51, -356, -144, 63, -352],
                [-148, 45, -391, -144, 49, -387],
            ],
        ),
        (
            899,
            [240, -10],
            19,
            [
                [3836, 73, -164, 3840, 85, -160],
                [3833, 71, -196, 3835, 75, -192],
            ],
        ),
        (
            26,
            [22, -67],
            17,
            [
                [348, 76, -1072, 352, 88, -1068],
                [316, 71, -1080, 322, 77, -1074],
            ],
        ),
        (
            26,
            [-128, -202],
            19,
            [
                [-2048, 62, -3232, -2042, 74, -3226],
                [-2047, 58, -3195, -2043, 62, -3191],
            ],
        ),
    ];
    let registries = registries();
    for (seed, chunk, count, ends) in ruins {
        let world = world_of(&registries, seed, "minecraft:trail_ruins", |_| {});
        let starts = world
            .terrain
            .structure_starts(&world.state, &world.source, chunk);
        let [start] = starts.as_slice() else {
            panic!("seed {seed} {chunk:?}: {} starts", starts.len());
        };
        let bounds = |piece: Option<&Piece>| {
            let bounds = piece.expect("a piece").bounds;
            let ([a, b, c], [d, e, f]) = (bounds.min, bounds.max);
            [a, b, c, d, e, f]
        };
        let found = [bounds(start.pieces.first()), bounds(start.pieces.last())];
        assert_eq!(
            (start.pieces.len(), found),
            (count, ends),
            "seed {seed} {chunk:?}"
        );
    }
}

/// Where vanilla 26.4.1 puts four trial chambers of two seeds: how many pieces, and the
/// boxes of the first and of the last, as the chunk of the start saves them. The pieces
/// name pools by alias, the height of the first is drawn, and all leave water alone.
#[test]
fn trial_chambers_start_as_vanillas_do() {
    type Ends = [[i32; 6]; 2];
    let chambers: [(i64, [i32; 2], usize, Ends); 4] = [
        (
            899,
            [-13, -25],
            303,
            [
                [-226, -35, -418, -208, -16, -400],
                [-254, 8, -369, -253, 10, -367],
            ],
        ),
        (
            899,
            [175, 2],
            283,
            [
                [2800, -23, 32, 2818, -4, 50],
                [2783, -40, 26, 2785, -38, 27],
            ],
        ),
        (
            26,
            [-29, 3],
            285,
            [
                [-482, -36, 48, -464, -17, 66],
                [-453, -16, 65, -450, -10, 69],
            ],
        ),
        (
            26,
            [189, 15],
            254,
            [
                [3006, -41, 222, 3024, -22, 240],
                [3049, -27, 253, 3051, -26, 255],
            ],
        ),
    ];
    let registries = registries();
    for (seed, chunk, count, ends) in chambers {
        let world = world_of(&registries, seed, "minecraft:trial_chambers", |_| {});
        let starts = world
            .terrain
            .structure_starts(&world.state, &world.source, chunk);
        let [start] = starts.as_slice() else {
            panic!("seed {seed} {chunk:?}: {} starts", starts.len());
        };
        let bounds = |piece: Option<&Piece>| {
            let bounds = piece.expect("a piece").bounds;
            let ([a, b, c], [d, e, f]) = (bounds.min, bounds.max);
            [a, b, c, d, e, f]
        };
        let found = [bounds(start.pieces.first()), bounds(start.pieces.last())];
        assert_eq!(
            (start.pieces.len(), found),
            (count, ends),
            "seed {seed} {chunk:?}"
        );
    }
}

/// The bastions vanilla 26.4.1 saved in the Nether of three seeds: the chunk, how many
/// pieces and the box of the first. Held back until its creatures are made.
#[test]
fn bastions_are_laid_out_as_vanillas_are() {
    let registries = registries();
    let nether = ("nether", "nether", 0, 256);
    let bastions = [(899, [-34, -45], 53), (26, [-26, 3], 91), (1, [12, 0], 176)];
    for (seed, chunk, pieces) in bastions {
        let world = world_in(
            &registries,
            nether,
            seed,
            "minecraft:nether_complexes",
            |_| {},
        );
        let starts = world
            .terrain
            .structure_starts(&world.state, &world.source, chunk);
        let start = starts
            .first()
            .unwrap_or_else(|| panic!("{seed}: no bastion"));
        assert_eq!(start.pieces.len(), pieces, "{seed}");
        if seed == 1 {
            assert_eq!(start.pieces[0].bounds.min, [192, 32, 0]);
            assert_eq!(start.pieces[0].bounds.max, [229, 79, 37]);
        }
    }
}

/// The treasure room of the bastion of seed 1: its chest and the spawner of magma cubes,
/// where vanilla's chunk has them.
#[test]
fn a_bastion_has_its_treasure_chest_and_its_spawner() {
    let registries = registries();
    let nether = ("nether", "nether", 0, 256);
    let set = "minecraft:nether_complexes";
    let world = world_in(&registries, nether, 1, set, |_| {});
    let starts = world
        .terrain
        .structure_starts(&world.state, &world.source, [12, 0]);
    let mut start = starts.into_iter().next().expect("a bastion");
    let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
        let [dx, dz] = [i as i32 % 3 - 1, i as i32 / 3 - 1];
        flat([13 + dx, 1 + dz])
    });
    let mut random = WorldgenRandom::new(Random::Xoroshiro(XoroshiroRandom::new(0)));
    let structures = world.state.structures();
    let connect = |_: &Region<'_>, _: [i32; 3], state, _: usize, _| state;
    start.place_from(
        Some((&structures.pools, &world.features)),
        &world.terrain,
        &mut Region::new(&mut protos),
        &mut random,
        &connect,
    );
    let chest = protos[4].loot.get(&[211, 36, 21]).expect("the chest");
    assert_eq!(chest.table, "minecraft:chests/bastion_treasure");
    let spawner = protos[4].chunk().block(210, 39, 26);
    assert_eq!(spawner.block(), Block::SPAWNER);
    let held = protos[4].block_data.contains_key(&[210, 39, 26]);
    assert!(held, "the spawner keeps what it spawns");
}

/// The cells of one chunk of a rampart of the bastion of seed 1 which a 26.4.1 server left
/// empty where the template has a block: `high_rampart` drops blocks by a chance which
/// goes with their height over the middle of the first piece.
const DROPPED: [[i32; 3]; 31] = [
    [209, 85, -26],
    [215, 85, -24],
    [209, 86, -28],
    [213, 86, -23],
    [215, 86, -26],
    [217, 86, -20],
    [212, 87, -27],
    [214, 87, -20],
    [208, 88, -20],
    [212, 88, -24],
    [213, 88, -26],
    [213, 88, -20],
    [216, 88, -26],
    [214, 89, -20],
    [209, 90, -22],
    [212, 90, -27],
    [213, 90, -25],
    [214, 90, -23],
    [215, 90, -24],
    [216, 90, -22],
    [217, 90, -20],
    [209, 91, -27],
    [216, 91, -20],
    [210, 92, -27],
    [208, 93, -30],
    [209, 93, -28],
    [217, 94, -27],
    [213, 95, -28],
    [209, 96, -26],
    [212, 96, -27],
    [208, 97, -27],
];

#[test]
fn a_rampart_loses_the_blocks_vanillas_loses() {
    let registries = registries();
    let nether = ("nether", "nether", 0, 256);
    let set = "minecraft:nether_complexes";
    let world = world_in(&registries, nether, 1, set, |_| {});
    let starts = world
        .terrain
        .structure_starts(&world.state, &world.source, [12, 0]);
    let mut start = starts.into_iter().next().expect("a bastion");
    let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
        let [dx, dz] = [i as i32 % 3 - 1, i as i32 / 3 - 1];
        flat([13 + dx, -2 + dz])
    });
    let mut random = WorldgenRandom::new(Random::Xoroshiro(XoroshiroRandom::new(0)));
    let structures = world.state.structures();
    let connect = |_: &Region<'_>, _: [i32; 3], state, _: usize, _| state;
    start.place_from(
        Some((&structures.pools, &world.features)),
        &world.terrain,
        &mut Region::new(&mut protos),
        &mut random,
        &connect,
    );

    // The twenty-first piece: a top wall, turned a quarter.
    let rampart = &start.pieces[20];
    let PieceKind::Jigsaw(part) = &rampart.kind else {
        panic!("{rampart:?}");
    };
    let name = "minecraft:bastion/treasure/ramparts/top_wall";
    assert_eq!(template(rampart), Some(name));
    assert_eq!(part.rotation, Rotation::Quarter);
    let (_, held) = TEMPLATES
        .iter()
        .find(|known| known.0 == name)
        .expect("extracted");
    let later = &start.pieces[21..];
    let mut dropped: Vec<[i32; 3]> = held
        .blocks
        .iter()
        .filter_map(|&([x, y, z], index, _)| {
            let ids = held.palettes[0].get(usize::from(index))?;
            let block = BlockState::from_id(ids[0])?.block();
            let [x, y, z] = [x, y, z].map(i32::from);
            let [px, py, pz] = part.position;
            let at = [px - z, py + y, pz + x];
            let nothing = [Block::AIR, Block::JIGSAW, Block::STRUCTURE_BLOCK];
            let here = [at[0] >> 4, at[2] >> 4] == [13, -2]
                && !nothing.contains(&block)
                && !later.iter().any(|piece| piece.bounds.contains(at));
            let written = protos[4].chunk().block(at[0] & 15, at[1], at[2] & 15);
            (here && written.block() == Block::AIR).then_some(at)
        })
        .collect();
    dropped.sort_unstable_by_key(|&[x, y, z]| [y, x, z]);
    assert_eq!(dropped, DROPPED);
}
