//! The vectors of `tests/data` are two chunks built by us with the vanilla 26.4.1 classes, in the
//! form `SerializableChunkData` rewrites after loading them.

use std::io::Read;
use std::sync::Arc;

use blazerod_data::{Block, BlockState, ChunkStatus, Fluid, synced};
use blazerod_nbt::{Compound, Tag, read_named, write_named};
use blazerod_world::{
    ChunkPos, Error,
    heightmap::HeightmapType,
    light::SectionLight,
    saved_chunk::{Dimension, SavedChunk, read},
    ticks::SavedTick,
};

const POS: ChunkPos = ChunkPos { x: 3, z: -7 };

const OVERWORLD: Dimension = Dimension {
    min_y: -64,
    height: 384,
    sky_light: true,
    biomes: &synced::WORLDGEN_BIOME.registry,
};

fn vector(name: &str) -> Compound {
    let path = format!("{}/tests/data/{name}.nbt", env!("CARGO_MANIFEST_DIR"));
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).unwrap();
    flate2::read::GzDecoder::new(file)
        .read_to_end(&mut bytes)
        .unwrap();
    read_named(&bytes, u64::MAX).unwrap().0
}

fn load(root: &Compound) -> SavedChunk {
    read(root, POS, &OVERWORLD).unwrap()
}

fn with(root: &Compound, key: &str, value: Tag) -> Compound {
    let mut root = root.clone();
    root.insert(key, value);
    root
}

fn compound<const N: usize>(entries: [(&str, Tag); N]) -> Tag {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    Tag::Compound(compound)
}

fn string(value: &str) -> Tag {
    Tag::String(value.into())
}

/// A root with a single section at `y = 0`.
fn one_section<const N: usize>(entries: [(&str, Tag); N]) -> Compound {
    with(
        &vector("chunk_full"),
        "sections",
        Tag::List(vec![compound(entries)]),
    )
}

fn palette(entries: Vec<Tag>) -> Tag {
    compound([("palette", Tag::List(entries))])
}

fn items(tag: Option<&Tag>) -> &[Tag] {
    match tag {
        Some(Tag::List(values)) => values,
        _ => panic!("list expected"),
    }
}

#[test]
fn vanilla_chunks_are_written_back_unchanged() {
    for name in ["chunk_full", "chunk_proto"] {
        let root = vector(name);
        assert_eq!(load(&root).write(&OVERWORLD), root, "{name}");
    }
}

#[test]
fn vanilla_chunks_are_read() {
    let full = load(&vector("chunk_full"));
    let block = |name: &str| Block::from_name(name).unwrap().default_state();
    assert_eq!(full.status, ChunkStatus::FULL);
    assert_eq!((full.last_update, full.inhabited_time), (123_456, 789));
    assert!(full.light_correct && full.noise_biomes.is_empty());
    // Section -4 alternates a slice of air and one of stone.
    assert_eq!(full.chunk().block(0, -64, 0), Block::AIR.default_state());
    assert_eq!(full.chunk().block(0, -64, 1), block("minecraft:stone"));
    assert!(matches!(full.light.sky[0], SectionLight::Data(_)));
    assert!(matches!(full.light.block[1], SectionLight::Data(_)));
    assert_eq!(full.light.block[0], SectionLight::Absent);
    assert_eq!(full.block_entities().count(), 1);
    let proto = load(&vector("chunk_proto"));
    assert_eq!(proto.status, ChunkStatus::BIOMES);
    assert_eq!(proto.noise_biomes.len(), 24);
    assert_eq!(items(proto.kept.get("entities")).len(), 1);
}

#[test]
fn saved_heightmaps_are_taken_and_missing_or_short_ones_computed() {
    let (full, proto) = (vector("chunk_full"), vector("chunk_proto"));
    let short = compound([("WORLD_SURFACE", Tag::LongArray(vec![1; 36]))]);
    // Absent or of another length: primed like vanilla.
    for (root, bad) in [
        (&full, compound([])),
        (&full, short),
        (&proto, compound([])),
    ] {
        let written = load(&with(root, "Heightmaps", bad)).write(&OVERWORLD);
        assert_eq!(&written, root);
    }
    // Of the right length: taken back, even if wrong.
    let maps = compound([("MOTION_BLOCKING", Tag::LongArray(vec![7; 37]))]);
    let saved = load(&with(&vector("chunk_full"), "Heightmaps", maps));
    let chunk = saved.chunk();
    assert_eq!(
        chunk.heightmap(HeightmapType::MotionBlocking).words(),
        [7; 37]
    );
    assert_ne!(
        chunk.heightmap(HeightmapType::WorldSurface).words(),
        [7; 37]
    );
}

#[test]
fn palette_entries_are_read_as_vanilla() {
    let entry = |id: &str, key: &str, value: &str| {
        let properties = compound([(key, string(value)), ("unknown", string("1"))]);
        compound([("id", string(id)), ("properties", properties)])
    };
    let read_block = |tag: Tag| {
        let root = one_section([("Y", Tag::Byte(0)), ("block_states", palette(vec![tag]))]);
        load(&root).chunk().block(0, 0, 0)
    };
    let default = |name: &str| Block::from_name(name).unwrap().default_state();
    let stairs = default("minecraft:oak_stairs");
    assert_eq!(read_block(string("stone")), default("minecraft:stone"));
    assert_eq!(read_block(string("mod:x")), Block::AIR.default_state());
    assert_eq!(read_block(Tag::Int(1)), Block::AIR.default_state());
    assert_eq!(
        read_block(entry("oak_stairs", "facing", "west")),
        stairs.with_property("facing", "west").unwrap()
    );
    assert_eq!(read_block(entry("oak_stairs", "facing", "up")), stairs);
    assert_eq!(
        read_block(entry("redstone_wire", "power", "+07")),
        default("minecraft:redstone_wire")
            .with_property("power", "7")
            .unwrap()
    );
}

#[test]
fn refusals_tell_corrupt_data_from_unsupported_data() {
    let root = vector("chunk_full");
    let corrupt = |root: &Compound| {
        let error = read(root, POS, &OVERWORLD).unwrap_err();
        assert!(matches!(error, Error::Corrupt(_)), "{error}");
    };
    let unsupported = |root: &Compound| {
        let error = read(root, POS, &OVERWORLD).unwrap_err();
        assert!(matches!(error, Error::Unsupported(_)), "{error}");
    };
    let section = |key: &str, value: Tag| one_section([("Y", Tag::Byte(0)), (key, value)]);
    let states = |entries: Vec<Tag>, words: usize| {
        compound([
            ("palette", Tag::List(entries)),
            ("data", Tag::LongArray(vec![-1; words])),
        ])
    };
    let biomes = || ["desert", "plains", "ocean"].map(string).to_vec();

    for version in [5140, 5142, -1] {
        unsupported(&with(&root, "DataVersion", Tag::Int(version)));
    }
    unsupported(&compound_root([("status", string("minecraft:full"))]));
    corrupt(&with(&root, "status", Tag::Int(10)));
    corrupt(&section("BlockLight", Tag::ByteArray(vec![0; 2047])));
    corrupt(&section("block_states", compound([])));
    corrupt(&section("biomes", compound([])));
    corrupt(&section("block_states", palette(Vec::new())));
    let two = || vec![string("stone"), string("dirt")];
    corrupt(&section("block_states", states(two(), 255)));
    corrupt(&section("biomes", states(biomes(), 3)));
    let three = vec![string("stone"), string("dirt"), string("sand")];
    corrupt(&section("block_states", states(three, 256)));
    // Vanilla only notices it on use: the file is not to be regenerated.
    unsupported(&section("biomes", states(biomes(), 128)));
    unsupported(&section("biomes", palette(Vec::new())));
    // Vanilla throws away the noise biomes of a `full` chunk without reading them.
    let noise = load(&section("noise_biomes", palette(Vec::new())));
    assert!(noise.noise_biomes.is_empty());
    unsupported(&section(
        "block_states",
        states(vec![string("stone"); 40_000], 0),
    ));
    let huge = compound([
        ("palette", Tag::List(two())),
        ("data", Tag::ByteArray(vec![0; 1 << 20])),
    ]);
    corrupt(&section("block_states", huge));
    let mut offsets = vec![Tag::List(Vec::new()); 24];
    offsets.push(Tag::List(vec![Tag::Short(1)]));
    corrupt(&with(&root, "PostProcessing", Tag::List(offsets)));
}

fn compound_root<const N: usize>(entries: [(&str, Tag); N]) -> Compound {
    match compound(entries) {
        Tag::Compound(root) => root,
        _ => unreachable!(),
    }
}

#[test]
fn what_is_not_handled_is_kept() {
    let mut root = vector("chunk_full");
    root.insert("mod_data", compound([("a", Tag::Int(1))]));
    root.insert("entities", Tag::List(vec![compound([])]));
    root.insert("retrogen", string("anything"));
    let chunk = load(&root);
    assert_eq!(chunk.write(&OVERWORLD), root);
    // Read at another position, the chunk is moved there.
    let moved = read(&root, ChunkPos { x: 0, z: 0 }, &OVERWORLD).unwrap();
    assert_eq!(moved.write(&OVERWORLD).get("xPos"), Some(&Tag::Int(0)));
}

fn state(name: &str) -> BlockState {
    Block::from_name(name).unwrap().default_state()
}

/// `(isLightOn, sections written with a light)`.
fn lights(written: &Compound) -> (bool, usize) {
    let sections = items(written.get("sections")).iter();
    let count = sections
        .filter(|s| match s {
            Tag::Compound(s) => s.get("BlockLight").is_some() || s.get("SkyLight").is_some(),
            _ => false,
        })
        .count();
    (written.get("isLightOn").is_some(), count)
}

fn entities(written: &Compound) -> &[Tag] {
    items(written.get("block_entities"))
}

/// The position of the blocks placed by the tests, in an air section of the vector.
const AT: (i32, i32, i32) = (5, 100, 5);

fn entity(marker: &str) -> Tag {
    compound([
        ("id", string(marker)),
        // World position, brought into the chunk on reading.
        ("x", Tag::Int(POS.x * 16 + AT.0)),
        ("y", Tag::Int(AT.1)),
        ("z", Tag::Int(POS.z * 16 + AT.2)),
    ])
}

fn put(saved: &mut SavedChunk, state: BlockState) {
    saved.set_block(AT.0, AT.1, AT.2, state);
}

/// Adds the block entity of the placed block, as the simulation will.
fn add_entity(saved: &mut SavedChunk, marker: &str) {
    let Tag::Compound(entity) = entity(marker) else {
        panic!("a compound");
    };
    saved.set_block_entity(entity);
}

/// The vector, with `block` and its block entity at [`AT`].
fn holding(block: BlockState) -> SavedChunk {
    let mut saved = load(&vector("chunk_full"));
    put(&mut saved, block);
    add_entity(&mut saved, "old");
    let written = saved.write(&OVERWORLD);
    load(&written)
}

#[test]
fn a_replaced_block_loses_its_block_entity_for_good() {
    let chest = state("minecraft:chest");
    let mut saved = holding(chest);
    let others = entities(&vector("chunk_full")).len();
    assert_eq!(entities(&saved.write(&OVERWORLD)).len(), others + 1);
    // Broken, saved, then placed again: empty.
    put(&mut saved, state("minecraft:air"));
    assert_eq!(entities(&saved.write(&OVERWORLD)).len(), others);
    put(&mut saved, chest);
    assert_eq!(entities(&saved.write(&OVERWORLD)).len(), others);
    // The block entity of the new chest remains, save after save.
    add_entity(&mut saved, "new");
    for _ in 0..2 {
        assert_eq!(
            entities(&saved.write(&OVERWORLD)).last(),
            Some(&entity("new"))
        );
    }
    // Changing a neighboring block too.
    let (x, y, z) = AT;
    saved.set_block(x, y + 1, z, chest);
    saved.set_block(x, y + 1, z, state("minecraft:air"));
    assert_eq!(entities(&saved.write(&OVERWORLD)).len(), others + 1);
    // Another state of the same block keeps it.
    let turned = chest.with_property("facing", "west").unwrap();
    put(&mut saved, turned);
    assert_eq!(
        entities(&saved.write(&OVERWORLD)).last(),
        Some(&entity("new"))
    );
}

/// A block entity without its block is a leftover: it does not fill the chest placed there.
#[test]
fn a_leftover_block_entity_does_not_come_back() {
    let mut saved = load(&vector("chunk_full"));
    let others = saved.block_entities().count();
    add_entity(&mut saved, "leftover");
    put(&mut saved, state("minecraft:chest"));
    assert_eq!(entities(&saved.write(&OVERWORLD)).len(), others);
}

#[test]
fn oxidizing_and_waxing_copper_keeps_the_block_entity() {
    for (from, to) in [
        ("copper_chest", "exposed_copper_chest"),
        ("copper_chest", "waxed_copper_chest"),
        ("copper_golem_statue", "waxed_exposed_copper_golem_statue"),
    ] {
        let block = |name| state(&format!("minecraft:{name}"));
        let mut saved = holding(block(from));
        put(&mut saved, block(to));
        let written = saved.write(&OVERWORLD);
        assert_eq!(entities(&written).last(), Some(&entity("old")), "{to}");
        put(&mut saved, block(from));
        assert_eq!(
            entities(&saved.write(&OVERWORLD)).last(),
            Some(&entity("old"))
        );
    }
    // From one family to another, no.
    let mut saved = holding(state("minecraft:copper_chest"));
    put(&mut saved, state("minecraft:copper_golem_statue"));
    let others = entities(&vector("chunk_full")).len();
    assert_eq!(entities(&saved.write(&OVERWORLD)).len(), others);
}

#[test]
fn only_a_change_of_light_properties_drops_the_light() {
    let root = vector("chunk_full");
    assert_eq!(lights(&root), (true, 3));
    // `old` then `new` only differ by the named property.
    let drops = |old: &str, new: BlockState| {
        let mut saved = load(&root);
        put(&mut saved, state(old));
        let mut saved = load(&with(&saved.write(&OVERWORLD), "isLightOn", Tag::Byte(1)));
        put(&mut saved, new);
        !saved.write(&OVERWORLD).get("isLightOn").is_some()
    };
    let same = |a: BlockState, b: BlockState| {
        (
            a.light_dampening() == b.light_dampening(),
            a.light_emission() == b.light_emission(),
            a.shape_light_occlusion() || b.shape_light_occlusion(),
        )
    };
    let (air, torch) = (state("minecraft:air"), state("minecraft:torch"));
    assert_eq!(same(air, torch), (true, false, false));
    assert!(drops("minecraft:air", torch), "emission");
    let slab = state("minecraft:stone_slab");
    assert_eq!(same(air, slab), (true, true, true));
    assert!(drops("minecraft:air", slab), "shape");
    let (stone, dirt) = (state("minecraft:stone"), state("minecraft:dirt"));
    assert_eq!(same(stone, dirt), (true, true, false));
    assert!(!drops("minecraft:stone", dirt));

    let mut saved = load(&root);
    put(&mut saved, stone);
    let written = saved.write(&OVERWORLD);
    assert_eq!(lights(&written), (false, 0));
    // A change without effect afterwards does not make the light right.
    put(&mut saved, dirt);
    assert_eq!(lights(&saved.write(&OVERWORLD)), (false, 0));
    put(&mut saved, stone);
    // The light in memory is not touched, and the result reads back.
    assert_eq!(saved.light, load(&root).light);
    assert_eq!(load(&written).chunk().block(AT.0, AT.1, AT.2), stone);
}

#[test]
fn generation_heightmaps_follow_a_change_before_terrain() {
    let root = vector("chunk_proto");
    let mut saved = load(&root);
    put(&mut saved, state("minecraft:stone"));
    let written = saved.write(&OVERWORLD);
    let Some(Tag::Compound(maps)) = written.get("Heightmaps") else {
        panic!("maps")
    };
    for (name, kind) in [
        ("WORLD_SURFACE_WG", HeightmapType::WorldSurface),
        ("OCEAN_FLOOR_WG", HeightmapType::OceanFloor),
    ] {
        let words = saved.chunk().heightmap(kind).words();
        let words = Tag::LongArray(words.iter().map(|&w| w.cast_signed()).collect());
        assert_eq!(maps.get(name), Some(&words), "{name}");
        assert_ne!(written.get("Heightmaps"), root.get("Heightmaps"));
    }
}

#[test]
fn a_full_chunk_is_written_without_noise_biomes() {
    let noise = palette(vec![string("minecraft:desert")]);
    let root = one_section([("Y", Tag::Byte(0)), ("noise_biomes", noise)]);
    let saved = load(&root);
    assert!(!saved.noise_biomes.is_empty());
    for section in items(saved.write(&OVERWORLD).get("sections")) {
        let Tag::Compound(section) = section else {
            panic!("section")
        };
        assert!(section.get("noise_biomes").is_none());
    }
}

#[test]
fn whole_light_takes_a_decorated_chunk_to_light() {
    let read_full = load(&vector("chunk_full"));
    let light = read_full.light.clone();
    let at = |status| {
        let mut saved = load(&vector("chunk_full"));
        saved.status = status;
        saved.light_correct = false;
        saved
    };
    // Each status, and the one written once it is given its light.
    for (status, reached) in [
        (ChunkStatus::TERRAIN, ChunkStatus::TERRAIN),
        (ChunkStatus::FEATURES, ChunkStatus::LIGHT),
        (ChunkStatus::INITIALIZE_LIGHT, ChunkStatus::LIGHT),
        (ChunkStatus::SPAWN, ChunkStatus::SPAWN),
        (ChunkStatus::FULL, ChunkStatus::FULL),
    ] {
        let mut saved = at(status);
        assert!(saved.saved_light().is_none());
        saved.set_light(&light);
        assert_eq!(saved.status, reached);
        let written = saved.write(&OVERWORLD);
        assert_eq!(written.get("status"), Some(&string(reached.name())));
        let on = written.get("isLightOn").is_some();
        assert_eq!(on, status >= ChunkStatus::FEATURES);
        assert_eq!(load(&written).saved_light().is_some(), on);
    }
    // As vanilla, the light of a file below `light` is computed again.
    let mut early = at(ChunkStatus::INITIALIZE_LIGHT);
    early.light_correct = true;
    assert!(early.saved_light().is_none() && early.awaits_light());
}

#[test]
fn a_new_chunk_is_read_back() {
    let loaded = load(&vector("chunk_full"));
    let mut light = loaded.light.clone();
    light.sky[25] = SectionLight::Uniform(15);
    let written = SavedChunk::new(loaded.chunk().clone(), light).write(&OVERWORLD);
    let again = load(&written);
    assert_eq!(again.write(&OVERWORLD), written);
    assert_eq!(again.light.sky[25], SectionLight::Uniform(15));
    assert_eq!(
        again.chunk().block(1, -48, 1),
        loaded.chunk().block(1, -48, 1)
    );
}

#[test]
fn light_waiting_for_its_section_is_written() {
    let loaded = load(&vector("chunk_full"));
    let mut light = loaded.light.clone();
    let (sky, block) = (Arc::new([0x21; 2048]), Arc::new([0x43; 2048]));
    light.sky[25] = SectionLight::Waiting(sky.clone());
    light.block[25] = SectionLight::Waiting(block.clone());
    let written = SavedChunk::new(loaded.chunk().clone(), light).write(&OVERWORLD);
    let again = load(&written).light;
    assert_eq!(again.sky[25], SectionLight::Data(sky));
    assert_eq!(again.block[25], SectionLight::Data(block));
}

/// Randomly damaged bytes: never a panic, and what is accepted reads back identically.
#[test]
fn damaged_files_never_panic() {
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut random = move |bound: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % bound as u64) as usize
    };
    for name in ["chunk_full", "chunk_proto"] {
        let mut bytes = Vec::new();
        write_named(&vector(name), &mut bytes);
        let mut accepted = 0;
        for _ in 0..1000 {
            let mut damaged = bytes.clone();
            for _ in 0..=random(4) {
                let at = random(damaged.len());
                damaged[at] = [0, 1, 0x7f, 0x80, 0xff, random(256) as u8][random(6)];
            }
            let Ok((root, _)) = read_named(&damaged, u64::MAX) else {
                continue;
            };
            let Ok(chunk) = read(&root, POS, &OVERWORLD) else {
                continue;
            };
            accepted += 1;
            let written = chunk.write(&OVERWORLD);
            assert_eq!(load(&written).write(&OVERWORLD), written);
        }
        assert!(accepted > 150, "{name}: {accepted}");
    }
}

#[test]
fn fluid_ticks_are_read_and_written() {
    let entry = |i: &str, t: i32| {
        compound([
            ("i", string(i)),
            ("x", Tag::Int(48)),
            ("y", Tag::Int(2)),
            ("z", Tag::Int(-111)),
            ("t", Tag::Int(t)),
            ("p", Tag::Int(0)),
        ])
    };
    // A block is not a fluid.
    let listed = Tag::List(vec![
        entry("water", 5),
        entry("minecraft:stone", 1),
        entry("minecraft:lava", 30),
    ]);
    let saved = load(&with(&vector("chunk_full"), "fluid_ticks", listed));
    let read: Vec<_> = saved
        .fluid_ticks()
        .iter()
        .map(|t| (t.kind, t.delay))
        .collect();
    assert_eq!(read, [(Fluid::WATER, 5), (Fluid::LAVA, 30)]);
    let written = saved.write(&OVERWORLD);
    let again = load(&written);
    assert_eq!(again.fluid_ticks(), saved.fluid_ticks());
    let Some(Tag::List(entries)) = written.get("fluid_ticks") else {
        panic!("no list");
    };
    let Tag::Compound(first) = &entries[0] else {
        panic!("not a compound");
    };
    assert_eq!(first.get("i"), Some(&string("minecraft:water")));
}

/// What `SavedTick.codec(BLOCK).listOf()` read from these entries, asked of vanilla.
#[test]
fn block_ticks_are_read_as_vanilla_and_written() {
    let entry = |i: Tag, x: Tag, t: i32, p: i32| {
        compound([
            ("i", i),
            ("x", x),
            ("y", Tag::Long(2)),
            ("z", Tag::Double(-111.9)),
            ("t", Tag::Int(t)),
            ("p", Tag::Int(p)),
        ])
    };
    let stone = || string("minecraft:stone");
    let listed = Tag::List(vec![
        entry(string("cactus"), Tag::Byte(48), -4, 9),
        entry(string("minecraft:nope"), Tag::Int(48), 1, 0),
        entry(stone(), string("48"), 1, 0),
        entry(Tag::Int(5), Tag::Int(48), 1, 0),
        compound([("i", stone()), ("x", Tag::Int(48)), ("t", Tag::Int(1))]),
        Tag::Int(3),
        entry(stone(), Tag::Float(49.9), 7, -9),
        // Outside the chunk.
        entry(stone(), Tag::Int(64), 1, 0),
    ]);
    let mut saved = load(&with(&vector("chunk_full"), "block_ticks", listed));
    let read = saved.block_ticks().clone();
    let expected = [(Block::CACTUS, 48, -4, 3), (Block::STONE, 49, 7, -3)].map(
        |(block, x, delay, priority)| SavedTick {
            kind: block,
            pos: [x, 2, -111],
            delay,
            priority,
        },
    );
    assert_eq!(*read, expected);
    saved.set_block_ticks(read);
    let written = saved.write(&OVERWORLD);
    let again = load(&written);
    assert_eq!(**again.block_ticks(), expected);
    let Some(Tag::List(entries)) = written.get("block_ticks") else {
        panic!("no list");
    };
    let Tag::Compound(first) = &entries[0] else {
        panic!("not a compound");
    };
    assert_eq!(first.get("i"), Some(&string("minecraft:cactus")));
}

#[test]
fn replaced_blocks_take_their_block_entities_with_them() {
    let mut saved = load(&vector("chunk_full"));
    assert!(saved.block_entities().count() > 0);
    let (chunk, light) = (saved.chunk().clone(), saved.light.clone());
    saved.finish(chunk, light, None);
    assert_eq!(saved.block_entities().count(), 0);
}
