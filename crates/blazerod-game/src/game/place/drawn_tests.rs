use blazerod_data::{Block, BlockEntityType};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::{BlockEntityInfo, Clientbound};
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::tests::{builder, click};
use crate::chunk_packet::encode_level_chunk;
use crate::drawn;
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

/// The block entity which vanilla gives to the block of this name, of those drawn from it.
fn expected(name: &str) -> Option<&'static str> {
    let name = name.trim_start_matches("minecraft:");
    let skull = name.ends_with("_skull") || name.ends_with("_head") && name != "piston_head";
    Some(match name {
        _ if skull => "minecraft:skull",
        "campfire" | "soul_campfire" => "minecraft:campfire",
        "decorated_pot" => "minecraft:decorated_pot",
        "conduit" => "minecraft:conduit",
        _ if name.ends_with("copper_golem_statue") => "minecraft:copper_golem_statue",
        _ => return None,
    })
}

#[test]
fn a_block_drawn_from_its_block_entity_is_listed_while_it_is_there() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let mut count = 0;
    for block in (0..).map_while(Block::from_id) {
        let drawn = drawn::kind(block).map(BlockEntityType::name);
        assert_eq!(drawn, expected(block.name()), "{}", block.name());
        let Some(name) = drawn else {
            continue;
        };
        count += 1;
        game.chunks
            .change_block(AT, block.default_state(), UPDATE_CLIENTS);
        let [entity] = &listed(&game)[..] else {
            panic!("{}: {:?}", block.name(), listed(&game));
        };
        assert_eq!(entity.kind.name(), name);
        assert_eq!((entity.packed_xz, entity.y), (0x20, AT[1] as i16));
        let tag = (name == "minecraft:campfire").then(|| {
            let mut tag = Compound::new();
            tag.insert("Items", Tag::List(Vec::new()));
            Tag::Compound(tag)
        });
        assert_eq!(entity.tag, tag, "{}", block.name());
        game.chunks
            .change_block(AT, Block::AIR.default_state(), UPDATE_CLIENTS);
        assert!(listed(&game).is_empty(), "{}", block.name());
    }
    // 7 heads on the floor and on a wall, 2 fires, a pot, a conduit, 8 statues.
    assert_eq!(count, 26);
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
    for (block, fields, sent) in [
        (
            Block::PLAYER_HEAD,
            vec![("profile", text("a")), ("components", text("b"))],
            vec![("profile", text("a"))],
        ),
        (
            Block::DECORATED_POT,
            vec![("sherds", text("a")), ("item", text("b"))],
            vec![("sherds", text("a")), ("item", text("b"))],
        ),
        (
            Block::CAMPFIRE,
            vec![("Items", items.clone()), ("CookingTimes", text("a"))],
            vec![("Items", items.clone())],
        ),
        (
            Block::COPPER_GOLEM_STATUE,
            vec![("x_of_a_mod", text("a"))],
            vec![],
        ),
    ] {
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
    ] {
        let name = format!("minecraft:{item}");
        let kind = expected(&name).unwrap();
        let (mut game, id) = builder(GameType::Survival, &name, &[]);
        click(&mut game, id, [2, FLOOR as i32 - 1, 0], false);
        let by_hand = listed(&game);
        assert_eq!(by_hand.len(), 1, "{item}");
        assert_eq!(by_hand[0].kind.name(), kind);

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
