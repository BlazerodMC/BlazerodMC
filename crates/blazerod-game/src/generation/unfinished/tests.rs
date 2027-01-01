use std::sync::Arc;

use crate::chunk_packet::{block_entities, encode_level_chunk};
use crate::{block_entity, container};
use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{Block, BlockEntityType, BlockState, ChunkStatus, Fluid};
use blazerod_nbt::{Compound, Tag, read_named};
use blazerod_protocol::play::Clientbound;
use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::light::ChunkLight;
use blazerod_world::saved_chunk::{self, Dimension, SavedChunk, Unfinished};
use blazerod_world::section::Section;
use blazerod_world::ticks::SavedTick;
use blazerod_worldgen::feature::{self, Heightmap, Level};
use blazerod_worldgen::provider::Anchors;
use blazerod_worldgen::random::{Random, XoroshiroRandom};
use blazerod_worldgen::region::{ProtoChunk, Region};

use std::io::Read;

use super::*;
use crate::loaded_chunks::LoadedChunk;

const DIMENSION: Dimension<'static> = Dimension {
    min_y: -64,
    height: 384,
    sky_light: true,
    biomes: &WORLDGEN_BIOME.registry,
};

fn state(block: Block) -> BlockState {
    block.default_state()
}

/// Stone up to y = -33, as the terrain left it.
fn terrain(pos: ChunkPos) -> SavedChunk {
    let count = WORLDGEN_BIOME.registry.entries.len() as u16;
    let sections = (0..24).map(|i| {
        let mut section = Section::new(0, count);
        if i < 2 {
            for index in 0..4096 {
                let [x, z, y] = [index & 15, index >> 4 & 15, index >> 8];
                section.set_block(x, y, z, state(Block::STONE));
            }
        }
        Arc::new(section)
    });
    let chunk = Chunk::new(pos, -64, sections.collect());
    let unfinished = Unfinished {
        structures: Default::default(),
        noise_biomes: Vec::new(),
        post_processing: vec![Vec::new(); 24],
    };
    let mut saved = SavedChunk::unfinished(chunk, ChunkLight::absent(24), &unfinished);
    saved.keep_generation_heightmaps();
    saved
}

fn region() -> [SavedChunk; 9] {
    std::array::from_fn(|i| {
        terrain(ChunkPos {
            x: i as i32 % 3 - 2,
            z: i as i32 / 3 - 1,
        })
    })
}

/// What a decoration may leave: blocks, marks and block entities, over chunk borders.
fn decorate(chunks: &mut [ProtoChunk; 9]) {
    let mut region = Region::new(chunks);
    for (at, block) in [
        ([-16, -33, 0], Block::MAGMA_BLOCK),
        ([-17, -20, 3], Block::BROWN_MUSHROOM),
        ([-1, 40, 15], Block::CHEST),
        ([-30, -64, -16], Block::SOUL_SAND),
        ([-16, -40, 0], Block::CHEST),
        ([-16, -40, 0], Block::GOLD_ORE),
    ] {
        assert!(region.set_block(at, state(block), 3));
    }
}

fn written(saved: &SavedChunk) -> SavedChunk {
    let root = saved.write(&DIMENSION);
    saved_chunk::read(&root, saved.chunk().pos(), &DIMENSION).unwrap()
}

/// All that features see of nine chunks.
fn seen(chunks: &mut [ProtoChunk; 9]) -> impl PartialEq + std::fmt::Debug + use<> {
    let marks: Vec<_> = chunks
        .iter()
        .map(|proto| {
            // Saved section by section: only their order within one remains.
            let mut marks = proto.post_processing.clone();
            marks.sort_by_key(|mark| mark[1] >> 4);
            (marks, proto.block_entities.clone())
        })
        .collect();
    let region = Region::new(chunks);
    let mut blocks = Vec::new();
    let mut heights = Vec::new();
    for x in -48..0 {
        for z in -16..32 {
            for y in -64..48 {
                blocks.push(region.block([x, y, z]));
            }
            for map in [Heightmap::WorldSurfaceWg, Heightmap::WorldSurface] {
                heights.push(region.height(map, x, z));
            }
        }
    }
    (marks, blocks, heights)
}

#[test]
fn what_a_decoration_leaves_is_read_back_from_the_file() {
    let mut saved = region();
    let mut chunks = saved.each_ref().map(proto);
    decorate(&mut chunks);
    let expected = seen(&mut chunks);
    for (i, (saved, chunk)) in saved.iter_mut().zip(chunks).enumerate() {
        keep(saved, chunk, i == 4);
    }
    let read = saved.each_ref().map(written);
    assert_eq!(seen(&mut read.each_ref().map(proto)), expected);
    for (i, chunk) in read.iter().enumerate() {
        let status = if i == 4 {
            ChunkStatus::FEATURES
        } else {
            ChunkStatus::TERRAIN
        };
        assert_eq!(chunk.status, status, "chunk {i}");
        assert_eq!(stage(chunk), (i == 4, false), "chunk {i}");
    }
    // The terrain under the chest of the middle chunk, as vanilla keeps it.
    assert_eq!(
        Region::new(&mut read.each_ref().map(proto)).height(Heightmap::WorldSurfaceWg, -1, 15),
        -32
    );
}

#[test]
fn a_block_entity_of_a_chunk_still_to_decorate_is_vanillas_dummy() {
    let mut saved = region();
    let mut chunks = saved.each_ref().map(proto);
    decorate(&mut chunks);
    let [.., chunk, _, _, _, _] = chunks;
    keep(&mut saved[4], chunk, false);
    let root = saved[4].write(&DIMENSION);
    let mut entity = Compound::new();
    for (key, value) in [("x", -1), ("y", 40), ("z", 15)] {
        entity.insert(key, Tag::Int(value));
    }
    entity.insert("id", Tag::String("DUMMY".into()));
    assert_eq!(
        root.get("block_entities"),
        Some(&Tag::List(vec![Tag::Compound(entity)]))
    );
}

#[test]
fn the_bees_of_a_nest_are_saved_with_the_unfinished_chunk() {
    let at = [-20, 40, 3];
    let mut saved = region();
    let mut chunks = saved.each_ref().map(proto);
    let mut decoration = Region::new(&mut chunks);
    assert!(decoration.set_block(at, state(Block::BEE_NEST), 19));
    decoration.set_bees(at, vec![0, 598]);
    for (saved, chunk) in saved.iter_mut().zip(chunks) {
        keep(saved, chunk, false);
    }
    let bee = |ticks| {
        let mut data = Compound::new();
        data.insert("id", Tag::String("minecraft:bee".into()));
        let mut bee = Compound::new();
        bee.insert("entity_data", Tag::Compound(data));
        bee.insert("ticks_in_hive", Tag::Int(ticks));
        bee.insert("min_ticks_in_hive", Tag::Int(600));
        Tag::Compound(bee)
    };
    let mut nest = Compound::new();
    for (key, value) in ["x", "y", "z"].into_iter().zip(at) {
        nest.insert(key, Tag::Int(value));
    }
    nest.insert("id", Tag::String("minecraft:beehive".into()));
    nest.insert("bees", Tag::List(vec![bee(0), bee(598)]));
    nest.insert("components", Tag::Compound(Compound::new()));
    let held = |saved: &[SavedChunk; 9]| {
        let entity = |chunk: &SavedChunk| chunk.block_entity(at[0], at[1], at[2]).cloned();
        saved.iter().filter_map(entity).collect::<Vec<_>>()
    };
    let mut read = saved.each_ref().map(written);
    assert_eq!(held(&read), [nest.clone()]);
    // The decoration of a neighbour takes the chunk again and keeps them.
    for chunk in &mut read {
        let proto = proto(chunk);
        keep(chunk, proto, false);
    }
    assert_eq!(held(&read.each_ref().map(written)), [nest]);
    let mut chunks = read.each_ref().map(proto);
    assert!(Region::new(&mut chunks).set_block(at, state(Block::STONE), 3));
    for (saved, chunk) in read.iter_mut().zip(chunks) {
        keep(saved, chunk, false);
    }
    assert_eq!(held(&read), []);
}

#[test]
fn a_chunk_vanilla_finished_is_decorated_and_left_alone() {
    let mut saved = terrain(ChunkPos { x: 0, z: 0 });
    assert_eq!(stage(&saved), (false, false));
    saved.status = ChunkStatus::INITIALIZE_LIGHT;
    assert_eq!(stage(&saved), (true, false));
    // With its light, its neighbours are decorated: nothing more is written into it.
    saved.status = ChunkStatus::LIGHT;
    assert_eq!(stage(&saved), (true, true));
    saved.status = ChunkStatus::FULL;
    assert_eq!(stage(&saved), (true, true));
    // Blocks under a status without terrain.
    saved.status = ChunkStatus::BIOMES;
    assert_eq!(stage(&saved), (true, true));
}

#[test]
fn a_chunk_with_unknown_blocks_is_left_alone() {
    let saved = terrain(ChunkPos { x: 0, z: 0 });
    let mut root = saved.write(&DIMENSION);
    let Some(Tag::List(mut sections)) = root.get("sections").cloned() else {
        panic!("no sections");
    };
    let mut palette = Compound::new();
    palette.insert("palette", Tag::List(vec![Tag::String("mod:ore".into())]));
    let Some(Tag::Compound(section)) = sections.first_mut() else {
        panic!("no section");
    };
    section.insert("block_states", Tag::Compound(palette));
    root.insert("sections", Tag::List(sections));
    let read = saved_chunk::read(&root, saved.chunk().pos(), &DIMENSION).unwrap();
    assert_eq!(stage(&read), (true, true));
}

/// A block entity of the file, with what only its own block has.
fn entity([x, y, z]: [i32; 3], id: &str) -> Tag {
    let mut entity = Compound::new();
    for (key, value) in [("x", x), ("y", y), ("z", z)] {
        entity.insert(key, Tag::Int(value));
    }
    entity.insert("id", Tag::String(id.into()));
    if id != "DUMMY" {
        entity.insert("data", Tag::Int(7));
    }
    Tag::Compound(entity)
}

const CHEST: [i32; 3] = [-10, 0, 3];
const SPAWNER: [i32; 3] = [-9, 5, 4];

/// The middle chunk of a region with a chest and a spawner, their data in its file.
fn furnished() -> [SavedChunk; 9] {
    let mut saved = region();
    let mut chunks = saved.each_ref().map(proto);
    let mut region = Region::new(&mut chunks);
    for (at, block) in [(CHEST, Block::CHEST), (SPAWNER, Block::SPAWNER)] {
        assert!(region.set_block(at, state(block), 3));
    }
    let [.., chunk, _, _, _, _] = chunks;
    keep(&mut saved[4], chunk, true);
    let mut root = saved[4].write(&DIMENSION);
    let entities = vec![
        entity(CHEST, "minecraft:chest"),
        entity(SPAWNER, "minecraft:mob_spawner"),
    ];
    root.insert("block_entities", Tag::List(entities));
    saved[4] = saved_chunk::read(&root, saved[4].chunk().pos(), &DIMENSION).unwrap();
    saved
}

/// What the middle chunk holds after a decoration which writes these blocks at [`CHEST`].
fn after(writes: &[Block]) -> Tag {
    let mut saved = furnished();
    let mut chunks = saved.each_ref().map(proto);
    let mut region = Region::new(&mut chunks);
    for &block in writes {
        assert!(region.set_block(CHEST, state(block), 3));
    }
    let [.., chunk, _, _, _, _] = chunks;
    keep(&mut saved[4], chunk, true);
    saved[4]
        .write(&DIMENSION)
        .get("block_entities")
        .unwrap()
        .clone()
}

/// Losing one leaves the next ones as they were, without a second entry.
#[test]
fn a_block_entity_covered_leaves_the_others_alone() {
    let spawner = entity(SPAWNER, "minecraft:mob_spawner");
    assert_eq!(after(&[Block::STONE]), Tag::List(vec![spawner]));
}

#[test]
fn a_block_entity_written_again_is_made_anew() {
    let spawner = entity(SPAWNER, "minecraft:mob_spawner");
    let new = |id: &str| {
        let kind = BlockEntityType::from_name(id).unwrap();
        let mut made = match id {
            "minecraft:chest" => container::entity(kind, CHEST),
            _ => block_entity::entity(kind, CHEST),
        };
        made.insert("components", Tag::Compound(Compound::new()));
        Tag::List(vec![spawner.clone(), Tag::Compound(made)])
    };
    // What the block which is there at the end makes, not what the file had.
    for (writes, id) in [
        (&[Block::SPAWNER][..], "minecraft:mob_spawner"),
        (&[Block::CHEST], "minecraft:chest"),
        (&[Block::AIR, Block::CHEST], "minecraft:chest"),
    ] {
        assert_eq!(after(writes), new(id), "{writes:?}");
    }
}

#[test]
fn the_block_ticks_of_a_decoration_are_saved_and_read_back() {
    let mut saved = region();
    let mut chunks = saved.each_ref().map(proto);
    let asked = ([-16, -30, 2], Block::WATER);
    chunks[4].block_ticks.push(asked);
    let [.., chunk, _, _, _, _] = chunks;
    keep(&mut saved[4], chunk, true);
    let read = written(&saved[4]);
    assert_eq!(proto(&read).block_ticks, [asked]);
    let [tick] = &**read.block_ticks() else {
        panic!("one tick");
    };
    assert_eq!((tick.delay, tick.priority), (0, 0));
}

/// A world saved by a server which ran no feature, with what a player built in it, one
/// decorated by this server, and one of vanilla: none of their chunks is decorated.
#[test]
fn nothing_a_player_may_have_changed_is_decorated() {
    let pos = ChunkPos { x: 3, z: -7 };
    // As the server saves a generated chunk in which a block was placed: with no `_WG`
    // heightmap, the form it had before there were features too.
    let chunk = terrain(pos).chunk().clone();
    let unfinished = Unfinished {
        structures: Default::default(),
        noise_biomes: Vec::new(),
        post_processing: vec![Vec::new(); 24],
    };
    let light = Arc::new(ChunkLight::absent(24));
    let mut loaded = LoadedChunk::generated(chunk, light, Some(Arc::new(unfinished)));
    assert!(
        loaded
            .set_block(48, 20, -112, state(Block::GOLD_BLOCK))
            .is_some()
    );
    let built = written(loaded.saved().unwrap());
    assert_eq!(built.status, ChunkStatus::TERRAIN);
    assert!(!built.has_generation_heightmaps());
    assert_eq!(stage(&built), (true, true));

    // A chunk read from a file with its `_WG` heightmaps, as vanilla's proto chunks at the
    // border of explored land, loses them when a block or a block entity of it changes.
    let file = written(&terrain(pos));
    assert_eq!(stage(&file), (false, false));
    let light = Arc::new(ChunkLight::absent(24));
    let mut loaded = LoadedChunk::stored(file.clone(), light);
    assert!(
        loaded
            .set_block(48, 20, -112, state(Block::GOLD_BLOCK))
            .is_some()
    );
    assert_eq!(stage(&written(loaded.saved().unwrap())), (true, true));
    let mut touched = file;
    let mut entity = Compound::new();
    for (key, value) in [("x", 48), ("y", -40), ("z", -112)] {
        entity.insert(key, Tag::Int(value));
    }
    touched.set_block_entity(entity);
    assert_eq!(stage(&written(&touched)), (true, true));

    // Decorated by this server: a player's blocks in it are not run over again.
    let mut saved = region();
    let mut chunks = saved.each_ref().map(proto);
    decorate(&mut chunks);
    let [.., chunk, _, _, _, _] = chunks;
    keep(&mut saved[4], chunk, true);
    assert_eq!(stage(&written(&saved[4])), (true, false));

    // A chunk a player of vanilla has been in, written by the vanilla classes.
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../blazerod-world/tests/data/chunk_full.nbt"
    );
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).unwrap();
    flate2::read::GzDecoder::new(file)
        .read_to_end(&mut bytes)
        .unwrap();
    let root = read_named(&bytes, u64::MAX).unwrap().0;
    let full = saved_chunk::read(&root, pos, &DIMENSION).unwrap();
    assert_eq!(stage(&full), (true, true));
}

#[test]
fn a_saved_tick_keeps_its_delay_and_priority_through_a_decoration() {
    let mut saved = region();
    let tick = SavedTick {
        kind: Block::WATER,
        pos: [-16, -30, 2],
        delay: 7,
        priority: -1,
    };
    saved[4].set_block_ticks(Arc::new([tick]));
    let mut chunks = saved.each_ref().map(proto);
    chunks[4].block_ticks.push(([-16, -29, 2], Block::WATER));
    let fluid = ([-16, -28, 2], Fluid::LAVA);
    chunks[4].fluid_ticks.push(fluid);
    let [.., chunk, _, _, _, _] = chunks;
    keep(&mut saved[4], chunk, true);
    let read = written(&saved[4]);
    let new = SavedTick {
        pos: [-16, -29, 2],
        delay: 0,
        priority: 0,
        ..tick
    };
    assert_eq!(**read.block_ticks(), [tick, new]);
    let [asked] = &**read.fluid_ticks() else {
        panic!("one fluid tick");
    };
    assert_eq!((asked.pos, asked.kind), fluid);
    let again = proto(&read);
    assert_eq!(again.fluid_ticks, [fluid]);
}

/// The containers of a chunk changed in play seal it too.
#[test]
fn a_change_of_containers_takes_the_generation_heightmaps() {
    let mut saved = written(&terrain(ChunkPos { x: 3, z: -7 }));
    let new = |_| Compound::new();
    saved.change_block_entities(&[] as &[([i32; 3], ())], new, |_, ()| {});
    assert_eq!(stage(&written(&saved)), (false, false));
    saved.change_block_entities(&[([48, -40, -112], ())], new, |_, ()| {});
    assert_eq!(stage(&written(&saved)), (true, true));
}

/// Only at `terrain` do the `_WG` heightmaps tell whether features may run.
#[test]
fn a_change_after_the_features_keeps_the_generation_heightmaps() {
    let mut saved = region();
    let chunks = saved.each_ref().map(proto);
    let [.., chunk, _, _, _, _] = chunks;
    keep(&mut saved[4], chunk, true);
    let pos = saved[4].chunk().pos();
    let gold = state(Block::GOLD_BLOCK);
    assert!(
        saved[4]
            .set_block(pos.x * 16, 20, pos.z * 16, gold)
            .is_some()
    );
    assert!(written(&saved[4]).has_generation_heightmaps());
}

/// `ProtoChunkTicks`: of two ticks of a file for one place and block, the first counts.
#[test]
fn of_two_saved_ticks_for_one_place_the_first_is_kept() {
    let mut saved = region();
    let first = SavedTick {
        kind: Block::WATER,
        pos: [-16, -30, 2],
        delay: 7,
        priority: -1,
    };
    let second = SavedTick {
        delay: 9,
        priority: 2,
        ..first
    };
    saved[4].set_block_ticks(Arc::new([first, second]));
    let chunks = saved.each_ref().map(proto);
    let [.., chunk, _, _, _, _] = chunks;
    keep(&mut saved[4], chunk, true);
    assert_eq!(**written(&saved[4]).block_ticks(), [first]);
}

#[test]
fn the_entity_of_a_spawner_is_saved_with_the_unfinished_chunk() {
    let at = [-20, 40, 3];
    let mut saved = region();
    let mut chunks = saved.each_ref().map(proto);
    let mut decoration = Region::new(&mut chunks);
    assert!(decoration.set_block(at, state(Block::SPAWNER), 2));
    decoration.set_spawner(at, "minecraft:spider");
    for (saved, chunk) in saved.iter_mut().zip(chunks) {
        keep(saved, chunk, false);
    }
    let held = |saved: &[SavedChunk; 9]| {
        let entity = |chunk: &SavedChunk| chunk.block_entity(at[0], at[1], at[2]).cloned();
        saved.iter().filter_map(entity).collect::<Vec<_>>()
    };
    let mut read = saved.each_ref().map(written);
    let spawners = held(&read);
    assert_eq!(spawners.len(), 1);
    let mut entity = Compound::new();
    entity.insert("id", Tag::String("minecraft:spider".into()));
    let mut data = Compound::new();
    data.insert("entity", Tag::Compound(entity));
    // What a client is sent, then what only the file holds.
    let mut update = Compound::new();
    for (key, value) in [
        ("Delay", 20),
        ("MinSpawnDelay", 200),
        ("MaxSpawnDelay", 800),
        ("SpawnCount", 4),
        ("MaxNearbyEntities", 6),
        ("RequiredPlayerRange", 16),
        ("SpawnRange", 4),
    ] {
        update.insert(key, Tag::Short(value));
    }
    update.insert("SpawnData", Tag::Compound(data));
    let mut whole = update.clone();
    for (key, value) in [("x", at[0]), ("y", at[1]), ("z", at[2])] {
        whole.insert(key, Tag::Int(value));
    }
    whole.insert("id", Tag::String("minecraft:mob_spawner".into()));
    whole.insert("SpawnPotentials", Tag::List(Vec::new()));
    whole.insert("components", Tag::Compound(Compound::new()));
    assert_eq!(spawners[0], whole);

    let holder = |chunk: &&SavedChunk| chunk.block_entity(at[0], at[1], at[2]).is_some();
    let chunk = read.iter().find(holder).unwrap();
    let mut bytes = Vec::new();
    let light = ChunkLight::absent(24);
    encode_level_chunk(chunk.chunk(), &light, Some(chunk), &mut bytes).unwrap();
    let Ok(Clientbound::LevelChunkWithLight(packet)) = Clientbound::decode(&bytes) else {
        panic!("not decoded");
    };
    let [sent] = &packet.chunk.block_entities[..] else {
        panic!("{:?}", packet.chunk.block_entities);
    };
    assert_eq!((sent.packed_xz, sent.y), (12 << 4 | 3, 40));
    assert_eq!(sent.kind.name(), "minecraft:mob_spawner");
    assert_eq!(sent.tag, Some(Tag::Compound(update)));
    // Another block in its place has no entity to spawn.
    let mut chunks = read.each_ref().map(proto);
    assert!(Region::new(&mut chunks).set_block(at, state(Block::STONE), 3));
    for (saved, chunk) in read.iter_mut().zip(chunks) {
        keep(saved, chunk, false);
    }
    assert_eq!(held(&read), []);
}

/// What a template gives a block entity to hold is in the file of its chunk, the text
/// of a sign is sent to clients, and both go with the block.
#[test]
fn a_template_s_block_entity_keeps_what_it_holds() {
    let signs = [
        (Block::OAK_WALL_SIGN, "minecraft:sign", [-20, 40, 3]),
        (
            Block::OAK_HANGING_SIGN,
            "minecraft:hanging_sign",
            [-20, 41, 3],
        ),
    ];
    let side = |color: &str| {
        let line = Tag::String("a".into());
        let mut side = Compound::new();
        side.insert("messages", Tag::List(vec![line; 4]));
        side.insert("color", Tag::String(color.into()));
        side.insert("has_glowing_text", Tag::Byte(0));
        side
    };
    let (text, back) = (side("black"), side("red"));
    let mut saved = region();
    let mut chunks = saved.each_ref().map(proto);
    let mut decoration = Region::new(&mut chunks);
    let mut expected = Vec::new();
    for (block, kind, at) in signs {
        let mut held = Compound::new();
        held.insert("id", Tag::String(kind.into()));
        held.insert("front_text", Tag::Compound(text.clone()));
        held.insert("back_text", Tag::Compound(back.clone()));
        held.insert("is_waxed", Tag::Byte(1));
        let mut bytes = Vec::new();
        blazerod_nbt::write_named(&held, &mut bytes);
        assert!(decoration.set_block(at, state(block), 2));
        decoration.set_block_data(at, bytes.leak());
        for (key, value) in [("x", at[0]), ("y", at[1]), ("z", at[2])] {
            held.insert(key, Tag::Int(value));
        }
        held.insert("components", Tag::Compound(Compound::new()));
        expected.push((kind, at, held));
    }
    for (saved, chunk) in saved.iter_mut().zip(chunks) {
        keep(saved, chunk, false);
    }
    let read = saved.each_ref().map(written);
    let at = signs[0].2;
    let holder = |chunk: &&SavedChunk| chunk.block_entity(at[0], at[1], at[2]).is_some();
    let chunk = read.iter().find(holder).unwrap();
    let mut bytes = Vec::new();
    let light = ChunkLight::absent(24);
    encode_level_chunk(chunk.chunk(), &light, Some(chunk), &mut bytes).unwrap();
    let Ok(Clientbound::LevelChunkWithLight(packet)) = Clientbound::decode(&bytes) else {
        panic!("not decoded");
    };
    let mut sent: Vec<_> = packet.chunk.block_entities.iter().collect();
    sent.sort_by_key(|sent| sent.y);
    assert_eq!(sent.len(), 2);
    let mut update = Compound::new();
    update.insert("front_text", Tag::Compound(text));
    update.insert("back_text", Tag::Compound(back));
    update.insert("is_waxed", Tag::Byte(1));
    for (sent, (kind, at, whole)) in sent.iter().zip(&expected) {
        assert_eq!(chunk.block_entity(at[0], at[1], at[2]), Some(whole));
        assert_eq!(sent.kind.name(), *kind);
        assert_eq!(sent.tag, Some(Tag::Compound(update.clone())));
    }
    // Another block written there in the same decoration has nothing of it.
    let mut chunks = region().each_ref().map(proto);
    let mut decoration = Region::new(&mut chunks);
    assert!(decoration.set_block(at, state(Block::OAK_WALL_SIGN), 2));
    decoration.set_block_data(at, &[10, 0, 0, 0]);
    assert!(decoration.set_block(at, state(Block::CHEST), 2));
    assert!(chunks.iter().all(|chunk| chunk.block_data.is_empty()));
}

/// The loot table of a container of a template is saved with its seed and what the
/// template gave it besides, whatever the container.
#[test]
fn a_loot_table_is_saved_for_each_container_beside_what_it_holds() {
    let containers = [
        ("minecraft:chest", "minecraft:chest"),
        ("minecraft:trapped_chest", "minecraft:trapped_chest"),
        ("minecraft:waxed_oxidized_copper_chest", "minecraft:chest"),
        ("minecraft:barrel", "minecraft:barrel"),
        ("minecraft:dispenser", "minecraft:dispenser"),
        ("minecraft:dropper", "minecraft:dropper"),
        ("minecraft:hopper", "minecraft:hopper"),
        ("minecraft:crafter", "minecraft:crafter"),
        ("minecraft:red_shulker_box", "minecraft:shulker_box"),
        ("minecraft:decorated_pot", "minecraft:decorated_pot"),
    ];
    let at = |i: usize| [-20 + i as i32, 40, 3];
    let pot = at(containers.len() - 1);
    let mut held = Compound::new();
    held.insert("id", Tag::String("minecraft:decorated_pot".into()));
    held.insert("sherds", Tag::String("kept".into()));
    let mut bytes = Vec::new();
    blazerod_nbt::write_named(&held, &mut bytes);

    let mut saved = region();
    let mut chunks = saved.each_ref().map(proto);
    let mut decoration = Region::new(&mut chunks);
    for (i, (block, _)) in containers.iter().enumerate() {
        let block = Block::from_name(block).unwrap();
        assert!(decoration.set_block(at(i), state(block), 2));
    }
    decoration.set_block_data(pot, bytes.leak());
    for (saved, chunk) in saved.iter_mut().zip(chunks) {
        keep(saved, chunk, false);
        let pos = saved.chunk().pos();
        let loot = (0..containers.len()).map(|i| (at(i), "minecraft:chests/a", i as i64));
        saved.keep_loot(loot.filter(|one| (one.0[0] >> 4, one.0[2] >> 4) == (pos.x, pos.z)));
    }
    for (i, (block, id)) in containers.iter().enumerate() {
        let [x, y, z] = at(i);
        let entry = saved.iter().find_map(|chunk| {
            let pos = chunk.chunk().pos();
            let here = (x >> 4, z >> 4) == (pos.x, pos.z);
            here.then(|| chunk.block_entity(x, y, z)).flatten()
        });
        let entry = entry.unwrap_or_else(|| panic!("{block}: no entry"));
        assert_eq!(entry.get("id"), Some(&Tag::String((*id).into())), "{block}");
        let table = Tag::String("minecraft:chests/a".into());
        assert_eq!(entry.get("LootTable"), Some(&table), "{block}");
        let seed = (i != 0).then_some(Tag::Long(i as i64));
        assert_eq!(entry.get("LootTableSeed"), seed.as_ref(), "{block}");
        let sherds = (at(i) == pot).then(|| Tag::String("kept".into()));
        assert_eq!(entry.get("sherds"), sherds.as_ref(), "{block}");
    }
}

/// A dungeon built by its feature is there after the chunks are written and read back,
/// with the loot table and seed of its chests and the entity of its spawner, and stays
/// when a neighbour is decorated afterwards.
#[test]
fn a_dungeon_is_there_after_a_restart() {
    let registries = crate::generation::registries().unwrap();
    let anchors = Anchors {
        min_y: -64,
        height: 384,
        sea_level: 63,
    };
    let room = feature::configured(&registries, "minecraft:monster_room", anchors).unwrap();
    let origin = [-20, -45, 3];
    let mut saved = region();
    let mut chunks = saved.each_ref().map(proto);
    let mut decoration = Region::new(&mut chunks);
    // A doorway out of the rock, wherever the wall falls.
    for dx in -5..=0 {
        for dy in 0..2 {
            let at = [origin[0] + dx, origin[1] + dy, origin[2]];
            assert!(decoration.set_block(at, state(Block::CAVE_AIR), 2));
        }
    }
    let mut random = Random::Xoroshiro(XoroshiroRandom::new(3));
    assert!(room.place(&mut decoration, &mut random, origin));
    for (saved, chunk) in saved.iter_mut().zip(chunks) {
        keep(saved, chunk, false);
    }
    // The entries of the chests and of the spawner, by their place.
    let held = |saved: &[SavedChunk; 9]| {
        let mut entries = Vec::new();
        for x in -5..=5 {
            for z in -5..=5 {
                let [x, y, z] = [origin[0] + x, origin[1], origin[2] + z];
                let found = saved.iter().find_map(|chunk| {
                    let pos = chunk.chunk().pos();
                    ((x >> 4, z >> 4) == (pos.x, pos.z))
                        .then(|| chunk.block_entity(x, y, z).cloned())
                        .flatten()
                });
                entries.extend(found);
            }
        }
        entries
    };
    let mut read = saved.each_ref().map(written);
    let entries = held(&read);
    let is = |entry: &&Compound, id: &str| entry.get("id") == Some(&Tag::String(id.into()));
    let chests: Vec<_> = entries
        .iter()
        .filter(|e| is(e, "minecraft:chest"))
        .collect();
    assert!(!chests.is_empty());
    let table = Tag::String("minecraft:chests/simple_dungeon".into());
    for chest in &chests {
        assert_eq!(chest.get("LootTable"), Some(&table));
        assert!(matches!(chest.get("LootTableSeed"), Some(Tag::Long(_))));
    }
    let spawners: Vec<_> = entries
        .iter()
        .filter(|e| is(e, "minecraft:mob_spawner"))
        .collect();
    assert_eq!(spawners.len(), 1);
    assert!(spawners[0].get("SpawnData").is_some());
    for chunk in &mut read {
        let proto = proto(chunk);
        keep(chunk, proto, true);
    }
    assert_eq!(held(&read.each_ref().map(written)), entries);
}

/// A position listed many times in a file is sent once, its data copied once.
#[test]
fn a_spawner_listed_many_times_is_copied_once() {
    let at = [-20, 40, 3];
    let mut saved = region();
    let mut chunks = saved.each_ref().map(proto);
    let mut decoration = Region::new(&mut chunks);
    assert!(decoration.set_block(at, state(Block::SPAWNER), 2));
    decoration.set_spawner(at, "minecraft:spider");
    for (saved, chunk) in saved.iter_mut().zip(chunks) {
        keep(saved, chunk, false);
    }
    let holder = |chunk: &&SavedChunk| chunk.block_entity(at[0], at[1], at[2]).is_some();
    let held = saved.iter().find(holder).unwrap();
    let mut root = held.write(&DIMENSION);
    let entry = held.block_entity(at[0], at[1], at[2]).unwrap().clone();
    let entries = vec![Tag::Compound(entry); 1000];
    root.insert("block_entities", Tag::List(entries));
    let read = saved_chunk::read(&root, held.chunk().pos(), &DIMENSION).unwrap();
    let mut copies = 0;
    let sent = block_entities(read.chunk(), &read, |_| {
        copies += 1;
        Tag::Compound(Compound::new())
    });
    assert_eq!((sent.len(), copies), (1, 1));
}

/// The kinds of the file, by block: each what a new block of it has.
#[test]
fn a_decorated_chunk_holds_the_block_entities_of_its_blocks() {
    let blocks = [
        (Block::BARREL, "minecraft:barrel", true),
        (Block::BELL, "minecraft:bell", false),
        (Block::CAMPFIRE, "minecraft:campfire", true),
        (Block::LECTERN, "minecraft:lectern", false),
        (Block::SCULK_SENSOR, "minecraft:sculk_sensor", false),
        (Block::SCULK_SHRIEKER, "minecraft:sculk_shrieker", false),
        (Block::SCULK_CATALYST, "minecraft:sculk_catalyst", false),
        (Block::POTENT_SULFUR, "minecraft:potent_sulfur", false),
        (Block::OAK_SIGN, "minecraft:sign", false),
    ];
    let at = |i: usize| [-16 + i as i32, 40, 3];
    let mut saved = region();
    let mut chunks = saved.each_ref().map(proto);
    let mut region = Region::new(&mut chunks);
    for (i, (block, ..)) in blocks.into_iter().enumerate() {
        assert!(region.set_block(at(i), state(block), 3));
    }
    let [.., chunk, _, _, _, _] = chunks;
    keep(&mut saved[4], chunk, true);
    for (i, (block, id, items)) in blocks.into_iter().enumerate() {
        let [x, y, z] = at(i);
        let entity = saved[4].block_entity(x, y, z).unwrap();
        assert_eq!(entity.get("id"), Some(&Tag::String(id.into())));
        assert_eq!(entity.get("Items").is_some(), items, "{id}");
        let none = Tag::Compound(Compound::new());
        assert_eq!(entity.get("components"), Some(&none), "{id}");
        let times = Tag::IntArray(vec![0; 4]);
        for key in ["CookingTimes", "CookingTotalTimes"] {
            let held = (block == Block::CAMPFIRE).then_some(&times);
            assert_eq!(entity.get(key), held, "{id}");
        }
        // What the three sculk block entities save, as a 26.4.1 server writes them.
        let mut listener = Compound::new();
        let mut selector = Compound::new();
        selector.insert("tick", Tag::Long(-1));
        listener.insert("selector", Tag::Compound(selector));
        listener.insert("event_delay", Tag::Int(0));
        let heard = (block == Block::SCULK_SENSOR || block == Block::SCULK_SHRIEKER)
            .then(|| Tag::Compound(listener));
        assert_eq!(entity.get("listener"), heard.as_ref(), "{id}");
        let none = Tag::Int(0);
        let frequency = (block == Block::SCULK_SENSOR).then_some(&none);
        assert_eq!(entity.get("last_vibration_frequency"), frequency, "{id}");
        let warning = (block == Block::SCULK_SHRIEKER).then_some(&none);
        assert_eq!(entity.get("warning_level"), warning, "{id}");
        let empty = Tag::List(Vec::new());
        let cursors = (block == Block::SCULK_CATALYST).then_some(&empty);
        assert_eq!(entity.get("cursors"), cursors, "{id}");
    }
}

/// A decoration writes into its neighbours too, and theirs may have run already.
#[test]
fn a_neighbour_decorated_before_takes_the_block_entity_of_what_is_written_into_it() {
    let mut saved = region();
    let mut chunks = saved.each_ref().map(proto);
    let [.., chunk, _, _, _, _] = chunks;
    keep(&mut saved[4], chunk, true);
    chunks = saved.each_ref().map(proto);
    let at = [-10, 40, 3];
    let mut region = Region::new(&mut chunks);
    assert!(region.set_block(at, state(Block::BELL), 3));
    let [.., chunk, _, _, _, _] = chunks;
    keep(&mut saved[4], chunk, false);
    let entity = saved[4].block_entity(at[0], at[1], at[2]).unwrap();
    assert_eq!(
        entity.get("id"),
        Some(&Tag::String("minecraft:bell".into()))
    );
}
