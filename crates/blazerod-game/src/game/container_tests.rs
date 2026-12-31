use std::time::Instant;

use blazerod_data::{Block, DataComponentType, Item};
use blazerod_nbt::{Compound, MAX_DEPTH, Tag, read_named, write_named};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::item::UntrustedStack;
use blazerod_protocol::{Encode, VarInt};
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;
use blazerod_world::saved_chunk::{self, Dimension};

use crate::chunk_packet::encode_level_chunk;
use crate::game::movement::tests::{FLOOR, world};
use crate::inventory::{Creative, Inventory, Originals, Slot, Stack, creative_stack};
use crate::loaded_chunks::{LoadedChunk, LoadedChunks};
use crate::world_change::UPDATE_ALL;

const AT: [i32; 3] = [2, FLOOR as i32, 0];
const POS: ChunkPos = ChunkPos { x: 0, z: 0 };

fn entry(chunks: &LoadedChunks) -> Option<&Compound> {
    chunks.block_entity(AT)
}

fn set(chunks: &mut LoadedChunks, block: Block) {
    assert!(chunks.change_block(AT, block.default_state(), UPDATE_ALL));
}

fn items(entity: &Compound) -> usize {
    match entity.get("Items") {
        Some(Tag::List(items)) => items.len(),
        _ => 0,
    }
}

fn put(chunks: &mut LoadedChunks, slot: usize) {
    let mut slots = chunks.container(AT).unwrap().to_vec();
    slots[slot] = dirt();
    assert!(chunks.set_container(AT, &slots));
}

fn dirt() -> Slot {
    Slot::Stack(Stack::new(Item::DIRT, 3, {
        let mut raw = Compound::new();
        raw.insert("id", Tag::String("minecraft:dirt".into()));
        raw
    }))
}

#[test]
fn an_entry_comes_and_goes_with_its_block() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let chunks = &mut game.chunks;
    set(chunks, Block::STONE);
    assert!(entry(chunks).is_none() && chunks.held_containers() == 0);
    assert!(chunks.container(AT).is_none() && chunks.held_containers() == 0);
    set(chunks, Block::BARREL);
    let made = entry(chunks).unwrap();
    assert_eq!(
        made.get("id"),
        Some(&Tag::String("minecraft:barrel".into()))
    );
    assert_eq!(made.get("y"), Some(&Tag::Int(AT[1])));
    put(chunks, 0);
    set(chunks, Block::CHEST);
    let made = entry(chunks).unwrap();
    assert_eq!(made.get("id"), Some(&Tag::String("minecraft:chest".into())));
    assert_eq!(chunks.container(AT).unwrap()[0], Slot::Empty);
    set(chunks, Block::AIR);
    assert!(entry(chunks).is_none() && chunks.container(AT).is_none());
}

#[test]
fn what_is_put_in_a_container_is_written_with_its_chunk() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let chunks = &mut game.chunks;
    set(chunks, Block::BARREL);
    // No light thread here: said to be done, for the chunk itself to be handed over.
    chunks.take_written();
    chunks.applied(u64::MAX);
    for chunk in chunks.take_changed(Instant::now()) {
        chunk.mark_saved();
    }
    // Looking changes nothing.
    assert!(chunks.container(AT).is_some());
    assert!(!chunks.get(POS).unwrap().is_unsaved());
    put(chunks, 5);
    assert!(chunks.get(POS).unwrap().is_unsaved());
    let written = chunks.take_changed(Instant::now());
    let saved = written[0].saved().unwrap();
    assert_eq!(items(saved.block_entity(AT[0], AT[1], AT[2]).unwrap()), 1);
    written[0].mark_saved();
    // Changed again, then released: written too.
    put(chunks, 6);
    chunks.want(POS, false);
    assert!(chunks.held_containers() == 0);
    let released = chunks.take_unloaded();
    let released = released
        .iter()
        .find(|chunk| chunk.chunk.pos() == POS)
        .unwrap();
    assert!(released.is_unsaved());
    // Loaded again, both are there.
    chunks.want(POS, true);
    chunks.insert(POS, Ok(released.clone()));
    let slots = chunks.container(AT).unwrap();
    assert_eq!((&slots[5], &slots[6]), (&dirt(), &dirt()));
}

/// Whichever way the chunk is handed over, with light behind, once it is back and on release.
#[test]
fn a_chunk_is_written_with_both_its_items_and_its_ticks() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let chunks = &mut game.chunks;
    set(chunks, Block::BARREL);
    let change = |chunks: &mut LoadedChunks, n: usize| {
        put(chunks, n);
        chunks.schedule_tick([AT[0], AT[1] + n as i32, AT[2]], Block::CACTUS, 5, 0);
    };
    let holds = |written: &[std::sync::Arc<LoadedChunk>], n: usize| {
        let written = written.iter().find(|c| c.chunk.pos() == POS).unwrap();
        let saved = written.saved().unwrap();
        assert_eq!(items(saved.block_entity(AT[0], AT[1], AT[2]).unwrap()), n);
        assert_eq!(saved.block_ticks().len(), n);
    };
    change(chunks, 1);
    // No light thread here: the block just set is behind, and a copy is handed over.
    holds(&chunks.take_changed(Instant::now()), 1);
    chunks.take_written();
    chunks.applied(u64::MAX);
    change(chunks, 2);
    holds(&chunks.take_changed(Instant::now()), 2);
    change(chunks, 3);
    chunks.want(POS, false);
    holds(&chunks.take_unloaded(), 3);
}

/// The writer marks as saved the chunk it was given, which a change made meanwhile is not in.
#[test]
fn what_changes_during_a_write_is_written_again() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let chunks = &mut game.chunks;
    set(chunks, Block::BARREL);
    chunks.take_written();
    chunks.applied(u64::MAX);
    let ours = |written: Vec<std::sync::Arc<LoadedChunk>>| {
        let ours = written.into_iter().find(|c| c.chunk.pos() == POS);
        ours.expect("to be written")
    };
    let held = |written: &LoadedChunk| {
        let saved = written.saved().unwrap();
        items(saved.block_entity(AT[0], AT[1], AT[2]).unwrap())
    };

    let writing = ours(chunks.take_changed(Instant::now()));
    put(chunks, 0);
    writing.mark_saved();
    let writing = ours(chunks.take_changed(Instant::now()));
    assert_eq!(held(&writing), 1);

    // The same, then released before the next handover.
    put(chunks, 1);
    writing.mark_saved();
    chunks.want(POS, false);
    let released = ours(chunks.take_unloaded());
    assert!(released.is_unsaved());
    assert_eq!(held(&released), 2);
}

/// What a restart finds: the chunk as written to its file and read back.
#[test]
fn the_file_of_the_chunk_holds_the_items_and_its_other_fields() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let chunks = &mut game.chunks;
    set(chunks, Block::BARREL);
    let mut entity = entry(chunks).unwrap().clone();
    entity.insert("mod:field", Tag::Int(7));
    chunks.fill_container(AT, entity);
    put(chunks, 26);
    let written = chunks.take_changed(Instant::now());
    let barrel = written.iter().find(|c| c.chunk.pos() == POS).unwrap();
    let saved = barrel.saved().unwrap();
    let chunk = &barrel.chunk;
    let dimension = Dimension {
        min_y: chunk.min_y(),
        height: chunk.sections().len() as u16 * 16,
        sky_light: true,
        biomes: &blazerod_data::synced::WORLDGEN_BIOME.registry,
    };
    let read = saved_chunk::read(&saved.write(&dimension), POS, &dimension).unwrap();
    let entity = read.block_entity(AT[0], AT[1], AT[2]).unwrap();
    assert_eq!(entity.get("mod:field"), Some(&Tag::Int(7)));
    assert_eq!(items(entity), 1);
}

/// Vanilla sends the containers without any data; the client draws the chests from this list.
#[test]
fn the_packet_of_a_chunk_lists_its_containers() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let chunks = &mut game.chunks;
    let listed = |chunks: &LoadedChunks| {
        let loaded = chunks.get(POS).unwrap();
        let mut body = Vec::new();
        encode_level_chunk(&loaded.chunk, &loaded.light, loaded.saved(), &mut body).unwrap();
        let Ok(Clientbound::LevelChunkWithLight(packet)) = Clientbound::decode(&body) else {
            panic!("not a chunk");
        };
        packet.chunk.block_entities.into_owned()
    };
    assert!(listed(chunks).is_empty());
    set(chunks, Block::CHEST);
    let [chest] = &listed(chunks)[..] else {
        panic!("one block entity");
    };
    assert_eq!((chest.packed_xz, chest.y), (0x20, AT[1] as i16));
    assert_eq!(chest.kind.name(), "minecraft:chest");
    assert_eq!(chest.tag, None);
}

/// Containers let go leave holes, closed once they are the most: those which stay are still
/// found, ticked in the order they were taken, and written.
#[test]
fn the_others_keep_their_order_when_containers_are_let_go() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let chunks = &mut game.chunks;
    let at = |x: i32| [x, FLOOR as i32 + 1, 0];
    let stack = |item, name: &str| {
        let mut raw = Compound::new();
        raw.insert("id", Tag::String(name.into()));
        Slot::Stack(Stack::new(item, 3, raw))
    };
    let slots = [
        stack(Item::RAW_IRON, "minecraft:raw_iron"),
        stack(Item::COAL, "minecraft:coal"),
        Slot::Empty,
    ];
    // Taken in another order than their places.
    let order = [4, 0, 6, 2, 5, 1, 3];
    for x in order {
        assert!(chunks.change_block(at(x), Block::FURNACE.default_state(), UPDATE_ALL));
    }
    for x in order {
        assert!(chunks.set_container(at(x), &slots));
    }
    // Four of seven, the last of which closes the holes; those left are changed and not written.
    for x in [4, 6, 2, 1] {
        assert!(chunks.change_block(at(x), Block::AIR.default_state(), UPDATE_ALL));
    }
    let news = chunks.tick_containers(|_| true);
    let ticked: Vec<_> = news.iter().map(|&(pos, _)| pos).collect();
    assert_eq!(ticked, [at(0), at(5), at(3)]);
    chunks.sync_containers(POS);
    for x in [0, 5, 3] {
        // Lit: one coal is burnt, in the slots held and in the entry.
        let held = chunks.container(at(x)).unwrap();
        assert!(matches!(&held[1], Slot::Stack(coal) if coal.count == 2));
        let Some(Tag::List(written)) = chunks.block_entity(at(x)).unwrap().get("Items") else {
            panic!("no items at {x}");
        };
        assert_eq!(written.len(), 2);
    }
}

/// One hole, not yet closed: those taken after it tick on, and each is listed as changed once.
#[test]
fn the_furnaces_behind_a_hole_tick_on() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let chunks = &mut game.chunks;
    let at = |x: i32| [x, FLOOR as i32 + 1, 0];
    let stack = |item, name: &str| {
        let mut raw = Compound::new();
        raw.insert("id", Tag::String(name.into()));
        Slot::Stack(Stack::new(item, 3, raw))
    };
    let slots = [
        stack(Item::RAW_IRON, "minecraft:raw_iron"),
        stack(Item::COAL, "minecraft:coal"),
        Slot::Empty,
    ];
    for x in 0..3 {
        assert!(chunks.change_block(at(x), Block::FURNACE.default_state(), UPDATE_ALL));
        assert!(chunks.set_container(at(x), &slots));
    }
    assert!(chunks.change_block(at(0), Block::AIR.default_state(), UPDATE_ALL));
    assert_eq!(chunks.container_places(POS), (3, 0));
    let news = chunks.tick_containers(|_| true);
    let ticked: Vec<_> = news.iter().map(|&(pos, _)| pos).collect();
    assert_eq!(ticked, [at(1), at(2)]);
    for _ in 0..3 {
        chunks.tick_containers(|_| true);
    }
    assert_eq!(chunks.container_places(POS), (3, 2));
}

/// The holes are closed once they are the most of the list, not at each removal.
#[test]
fn the_holes_are_closed_once_they_are_the_most() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let chunks = &mut game.chunks;
    let at = |x: i32| [x, FLOOR as i32 + 1, 0];
    for x in 0..6 {
        assert!(chunks.change_block(at(x), Block::BARREL.default_state(), UPDATE_ALL));
        assert!(chunks.container(at(x)).is_some());
    }
    for (x, places) in [(0, 6), (1, 6), (2, 6), (3, 2)] {
        assert!(chunks.change_block(at(x), Block::AIR.default_state(), UPDATE_ALL));
        assert_eq!(chunks.container_places(POS).0, places, "after {x}");
    }
    assert!(chunks.container(at(4)).is_some() && chunks.container(at(5)).is_some());
}

/// Experience taken from a furnace is not in its entry, so not there again after a reload.
#[test]
fn experience_taken_from_a_furnace_does_not_come_back() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let chunks = &mut game.chunks;
    set(chunks, Block::FURNACE);
    let mut used = Compound::new();
    used.insert("minecraft:iron_ingot_from_smelting_raw_iron", Tag::Int(10));
    let mut fields = Compound::new();
    fields.insert("RecipesUsed", Tag::Compound(used));
    chunks.fill_container(AT, fields);
    chunks.sync_containers(POS);
    assert!(chunks.furnace_experience(AT, || 0.0) > 0);
    chunks.want(POS, false);
    let released = chunks.take_unloaded();
    let released = released.iter().find(|chunk| chunk.chunk.pos() == POS);
    let released = released.unwrap().clone();
    chunks.want(POS, true);
    chunks.insert(POS, Ok(released));
    assert_eq!(chunks.furnace_experience(AT, || 0.0), 0);
}

/// An entry which is missing comes at the end as the containers were taken, not as they changed.
#[test]
fn entries_which_are_missing_are_written_in_the_order_of_the_containers() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let chunks = &mut game.chunks;
    let other = [5, FLOOR as i32, 0];
    // As a file may have them: the blocks without their entries.
    let mut chunk = LoadedChunk::clone(chunks.get(POS).unwrap());
    for [x, y, z] in [AT, other] {
        chunk.set_block(x, y, z, Block::BARREL.default_state());
    }
    chunks.want(POS, false);
    chunks.want(POS, true);
    chunks.insert(POS, Ok(std::sync::Arc::new(chunk)));
    assert!(chunks.entry_positions(POS).is_empty());
    for at in [other, AT] {
        assert!(chunks.container(at).is_some());
    }
    for at in [AT, other] {
        let mut slots = chunks.container(at).unwrap().to_vec();
        slots[0] = dirt();
        assert!(chunks.set_container(at, &slots));
    }
    assert_eq!(chunks.entry_positions(POS), [other, AT]);
}

/// `cargo test --release -p blazerod-game held_containers_bench -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn held_containers_bench() {
    // 32,768 blocks, the default limit of `/fill`, over four chunks.
    let boxed =
        || (0..32).flat_map(|y| (0..32).flat_map(move |z| (0..32).map(move |x| [x, 100 + y, z])));
    for (name, block, held) in [
        ("chests never read", Block::CHEST, false),
        ("chests held", Block::CHEST, true),
        ("furnaces held", Block::FURNACE, true),
    ] {
        let (mut game, _) = world(GameType::Survival, &[]);
        let chunks = &mut game.chunks;
        for at in boxed() {
            assert!(chunks.change_block(at, block.default_state(), UPDATE_ALL));
        }
        let start = Instant::now();
        if held {
            for at in boxed() {
                assert!(chunks.container(at).is_some());
            }
        }
        let read = start.elapsed();
        let start = Instant::now();
        for _ in 0..20 {
            assert!(chunks.tick_containers(|_| true).is_empty());
        }
        let ticks = start.elapsed() / 20;
        // What `/clone` does for each block it puts down, on a part of the box.
        let entity = chunks.block_entity([0, 100, 0]).unwrap().clone();
        let start = Instant::now();
        for at @ [x, y, z] in boxed() {
            let mut entity = entity.clone();
            for (key, value) in [("x", x), ("y", y), ("z", z)] {
                entity.insert(key, Tag::Int(value));
            }
            chunks.restore_block_entity(at, entity);
        }
        let restored = start.elapsed();
        // Chests put down are not held: looked into again.
        if held {
            for at in boxed() {
                assert!(chunks.container(at).is_some());
            }
        }
        let start = Instant::now();
        for at in boxed() {
            assert!(chunks.change_block(at, Block::DIRT.default_state(), UPDATE_ALL));
        }
        let filled = start.elapsed();
        println!("{name}: read {read:?}, tick {ticks:?}, restored {restored:?}, filled {filled:?}");
    }
}

/// The tick and the writing of lit furnaces, a handful and many.
#[test]
#[ignore = "a measurement"]
fn held_containers_lit_bench() {
    let stack = |item, name: &str| {
        let mut raw = Compound::new();
        raw.insert("id", Tag::String(name.into()));
        Slot::Stack(Stack::new(item, 64, raw))
    };
    let slots = [
        stack(Item::RAW_IRON, "minecraft:raw_iron"),
        stack(Item::COAL, "minecraft:coal"),
        Slot::Empty,
    ];
    for count in [8, 10_000] {
        let (mut game, _) = world(GameType::Survival, &[]);
        let chunks = &mut game.chunks;
        let at = |i: i32| [i % 32, 100 + i / 1024, i / 32 % 32];
        for i in 0..count {
            assert!(chunks.change_block(at(i), Block::FURNACE.default_state(), UPDATE_ALL));
            assert!(chunks.set_container(at(i), &slots));
        }
        chunks.tick_containers(|_| true);
        let start = Instant::now();
        for _ in 0..1000 {
            chunks.tick_containers(|_| true);
        }
        let tick = start.elapsed() / 1000;
        let mut written = std::time::Duration::ZERO;
        for _ in 0..20 {
            chunks.tick_containers(|_| true);
            let start = Instant::now();
            for (x, z) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                chunks.sync_containers(ChunkPos { x, z });
            }
            written += start.elapsed();
        }
        println!("{count} lit: tick {tick:?}, written {:?}", written / 20);
    }
}

/// The deepest stack a creative client may bring, in a shulker box in a barrel: the chunk is
/// written and read back. It was not, and the whole chunk was then generated anew.
#[test]
fn the_deepest_stack_of_a_client_leaves_its_chunk_readable() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let stick = Item::from_name("minecraft:stick").unwrap();
    // The deepest `custom_data` which the creative slot takes.
    let taken = (1..MAX_DEPTH).rev().find_map(|below| {
        let mut data = vec![10];
        for _ in 0..below {
            data.extend([10, 0, 0]);
        }
        data.resize(data.len() + below + 1, 0);
        let mut bytes = Vec::new();
        VarInt(DataComponentType::CUSTOM_DATA.id().into())
            .encode(&mut bytes)
            .unwrap();
        VarInt(data.len() as i32).encode(&mut bytes).unwrap();
        bytes.extend(data);
        let asked = creative_stack(&UntrustedStack {
            count: 1,
            item: stick,
            added: 1,
            removed: 0,
            components: &bytes,
        });
        let Ok(Creative::Set(Some(stack))) = asked else {
            return None;
        };
        let mut inventory = Inventory::read(&Compound::new());
        let mut originals = Originals::default();
        let set = inventory.creative_set(36, Some(stack.clone()), 0, &mut originals);
        set.then_some(stack)
    });
    let stack = taken.expect("a stack");
    // As a shulker box holds it.
    let mut slot = Compound::new();
    slot.insert("slot", Tag::Int(0));
    slot.insert("item", Tag::Compound(stack.entry()));
    let mut components = Compound::new();
    components.insert("minecraft:container", Tag::List(vec![Tag::Compound(slot)]));
    let mut shulker = Compound::new();
    shulker.insert("Slot", Tag::Byte(0));
    shulker.insert("id", Tag::String("minecraft:shulker_box".into()));
    shulker.insert("count", Tag::Int(1));
    shulker.insert("components", Tag::Compound(components));
    let chunks = &mut game.chunks;
    set(chunks, Block::BARREL);
    let mut entity = entry(chunks).unwrap().clone();
    entity.insert("Items", Tag::List(vec![Tag::Compound(shulker)]));
    chunks.fill_container(AT, entity);
    let written = chunks.take_changed(Instant::now());
    let barrel = written.iter().find(|c| c.chunk.pos() == POS).unwrap();
    let chunk = &barrel.chunk;
    let dimension = Dimension {
        min_y: chunk.min_y(),
        height: chunk.sections().len() as u16 * 16,
        sky_light: true,
        biomes: &blazerod_data::synced::WORLDGEN_BIOME.registry,
    };
    let mut bytes = Vec::new();
    write_named(&barrel.saved().unwrap().write(&dimension), &mut bytes);
    assert!(read_named(&bytes, u64::MAX).is_ok());
}
