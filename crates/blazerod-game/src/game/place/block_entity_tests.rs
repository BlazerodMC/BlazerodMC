use std::collections::HashSet;

use blazerod_data::{Block, BlockEntityType};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::{BlockEntityInfo, Clientbound};
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::tests::{builder, click};
use crate::block_entity;
use crate::chunk_packet::encode_level_chunk;
use crate::container;
use crate::game::Game;
use crate::game::movement::tests::{FLOOR, world};
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

const AT: [i32; 3] = [2, FLOOR as i32, 0];

/// What the packet of the chunk of [`AT`] lists.
fn listed(game: &Game) -> Vec<BlockEntityInfo> {
    let loaded = game.chunks.get(ChunkPos { x: 0, z: 0 }).unwrap();
    let mut body = Vec::new();
    encode_level_chunk(&loaded.chunk, &loaded.light, loaded.saved(), &mut body).unwrap();
    let Ok(Clientbound::LevelChunkWithLight(packet)) = Clientbound::decode(&body) else {
        panic!("not a chunk");
    };
    packet.chunk.block_entities.into_owned()
}

/// The kinds whose blocks get no entry from the placement of a block.
const ELSEWHERE: &[(&str, &str)] = &[("piston", "a moving piston is made and held by the pistons")];

/// Each block entity of vanilla with its blocks (`xtask/java/BlockEntities.java`).
fn vanilla() -> impl Iterator<Item = (&'static str, Vec<Block>)> {
    let lines = include_str!("../../block_entity/vanilla.txt").lines();
    lines.filter(|line| !line.starts_with('#')).map(|line| {
        let mut words = line.split(' ');
        let kind = words.next().unwrap();
        let block = |name| Block::from_name(&format!("minecraft:{name}")).unwrap();
        (kind, words.map(block).collect())
    })
}

#[test]
fn every_block_entity_of_vanilla_is_made_and_listed_while_its_block_is_there() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let kinds: Vec<_> = vanilla().collect();
    let registry: Vec<_> = (0..).map_while(BlockEntityType::from_id).collect();
    assert_eq!(kinds.len(), registry.len());
    let mut with_one = HashSet::new();
    for (kind, blocks) in kinds {
        assert!(!blocks.is_empty(), "{kind}");
        for block in blocks {
            with_one.insert(block);
            game.chunks
                .change_block(AT, block.default_state(), UPDATE_CLIENTS);
            let list = listed(&game);
            if ELSEWHERE.iter().any(|left| left.0 == kind) {
                assert!(list.is_empty(), "{} is listed now", block.name());
            } else {
                let [entity] = &list[..] else {
                    panic!("{}: {list:?}", block.name());
                };
                let name = entity.kind.name().trim_start_matches("minecraft:");
                assert_eq!(name, kind, "{}", block.name());
                assert_eq!((entity.packed_xz, entity.y), (0x20, AT[1] as i16));
                let tag = matches!(kind, "campfire" | "shelf").then(|| {
                    let mut tag = Compound::new();
                    tag.insert("Items", Tag::List(Vec::new()));
                    Tag::Compound(tag)
                });
                // A trial spawner just placed shows no creature yet: it is sent an empty one.
                let tag = tag
                    .or_else(|| (kind == "trial_spawner").then(|| Tag::Compound(Compound::new())));
                // A spawner is sent what it turns in its cage.
                // A sign is sent its two empty faces.
                if !matches!(kind, "mob_spawner" | "sign" | "hanging_sign") {
                    assert_eq!(entity.tag, tag, "{}", block.name());
                }
            }
            game.chunks
                .change_block(AT, Block::AIR.default_state(), UPDATE_CLIENTS);
            assert!(listed(&game).is_empty(), "{}", block.name());
        }
    }
    // And no other block has one.
    for block in (0..).map_while(Block::from_id) {
        if !with_one.contains(&block) {
            assert_eq!(block_entity::kind(block), None, "{}", block.name());
        }
    }
}

/// The entry is that of a vanilla file: what is saved is what is read back.
#[test]
fn the_entry_of_a_new_one_is_saved_as_vanilla_writes_it() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let skull = Block::SKELETON_SKULL.default_state();
    game.chunks.change_block(AT, skull, UPDATE_ALL);
    let entity = game.chunks.block_entity(AT).unwrap();
    for (key, value) in [
        ("id", Tag::String("minecraft:skull".into())),
        ("x", Tag::Int(AT[0])),
        ("y", Tag::Int(AT[1])),
        ("z", Tag::Int(AT[2])),
        ("keepPacked", Tag::Byte(0)),
    ] {
        assert_eq!(entity.get(key), Some(&value), "{key}");
    }
    assert_eq!(entity.len(), 5);
}

#[test]
fn a_client_is_sent_what_an_entry_saves_of_its_own() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let text = |value: &str| Tag::String(value.into());
    let items = Tag::List(vec![Tag::Compound(Compound::new())]);
    let all = [("a", text("1")), ("components", text("2"))];
    let parts = [
        ("Items", items.clone()),
        ("align_items_to_bottom", text("1")),
        ("item", text("2")),
        ("hit_direction", text("3")),
        ("shared_data", text("4")),
        ("other", text("5")),
    ];
    let of = |keys: &[&str]| {
        let found = |key: &&str| parts.iter().find(|part| part.0 == *key).unwrap().clone();
        keys.iter().map(found).collect::<Vec<_>>()
    };
    let mut cases = vec![
        (Block::WHITE_BANNER, all.to_vec(), all.to_vec()),
        (Block::CAMPFIRE, parts.to_vec(), of(&["Items"])),
        (
            Block::OAK_SHELF,
            parts.to_vec(),
            of(&["Items", "align_items_to_bottom"]),
        ),
        (
            Block::SUSPICIOUS_SAND,
            parts.to_vec(),
            of(&["item", "hit_direction"]),
        ),
        (Block::VAULT, parts.to_vec(), of(&["shared_data"])),
        (Block::COPPER_GOLEM_STATUE, parts.to_vec(), vec![]),
        (Block::SHULKER_BOX, parts.to_vec(), vec![]),
        (Block::ENDER_CHEST, parts.to_vec(), vec![]),
    ];
    for custom in [
        Block::PLAYER_HEAD,
        Block::DECORATED_POT,
        Block::CONDUIT,
        Block::CREAKING_HEART,
        Block::BEACON,
        Block::END_GATEWAY,
        Block::JIGSAW,
        Block::STRUCTURE_BLOCK,
        Block::TEST_BLOCK,
        Block::TEST_INSTANCE_BLOCK,
    ] {
        cases.push((custom, all.to_vec(), all[..1].to_vec()));
    }
    for (block, fields, sent) in cases {
        let state = block.default_state();
        game.chunks
            .change_block(AT, Block::AIR.default_state(), UPDATE_CLIENTS);
        game.chunks.change_block(AT, state, UPDATE_CLIENTS);
        let mut entity = game.chunks.block_entity(AT).unwrap().clone();
        for (key, value) in fields {
            entity.insert(key, value);
        }
        game.chunks.keep_block_entity(AT, entity);
        let sent = (!sent.is_empty()).then(|| {
            let mut tag = Compound::new();
            for (key, value) in sent {
                tag.insert(key, value);
            }
            Tag::Compound(tag)
        });
        assert_eq!(listed(&game)[0].tag, sent, "{}", block.name());
    }
}

/// By hand and by command, as far as the chunk's packet.
#[test]
fn a_block_put_down_is_in_the_packet_of_its_chunk() {
    for item in [
        "skeleton_skull",
        "player_head",
        "campfire",
        "soul_campfire",
        "decorated_pot",
        "conduit",
        "copper_golem_statue",
        "ender_chest",
        "shulker_box",
        "beacon",
    ] {
        let name = format!("minecraft:{item}");
        let block = Block::from_name(&name).unwrap();
        let kind = block_entity::kind(block).map(BlockEntityType::name);
        let kind = kind.or_else(|| container::kind(block).map(BlockEntityType::name));
        let kind = kind.unwrap();
        let (mut game, id) = builder(GameType::Survival, &name, &[]);
        click(&mut game, id, [2, FLOOR as i32 - 1, 0], false);
        let by_hand = listed(&game);
        assert_eq!(by_hand.len(), 1, "{item}");
        assert_eq!(by_hand[0].kind.name(), kind);
        // Only a pot's item brings something with it.
        let entry = game.chunks.block_entity(AT).unwrap();
        assert_eq!(
            entry.get("sherds").is_some(),
            item == "decorated_pot",
            "{item}"
        );

        let (mut game, _) = world(GameType::Creative, &[]);
        let [x, y, z] = AT;
        game.run_console(&format!("setblock {x} {y} {z} {name}"), true);
        let by_command = listed(&game);
        assert_eq!(by_command.len(), 1, "{item}");
        assert_eq!(by_command[0].kind.name(), kind);
    }
}

/// A statue which turns into another one stays itself (`shouldChangedStateKeepBlockEntity`).
#[test]
fn a_statue_keeps_its_entry_as_it_turns_into_another() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let statue = Block::COPPER_GOLEM_STATUE.default_state();
    game.chunks.change_block(AT, statue, UPDATE_CLIENTS);
    let mut entity = game.chunks.block_entity(AT).unwrap().clone();
    entity.insert("CustomName", Tag::String("a".into()));
    game.chunks.keep_block_entity(AT, entity.clone());
    let waxed = Block::WAXED_COPPER_GOLEM_STATUE.default_state();
    game.chunks.change_block(AT, waxed, UPDATE_CLIENTS);
    assert_eq!(game.chunks.block_entity(AT), Some(&entity));
}
