//! The `block_entity_data` of a placed item.

use blazerod_data::{Block, Item};
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;

use super::tests::{builder, click, give, held};
use crate::block_data;
use crate::collision::BlockView;
use crate::game::Game;
use crate::game::commands::CommandRules;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::tests::unread_component;
use crate::inventory::Slot;

const UNDER: [i32; 3] = [2, FLOOR as i32 - 1, 0];
const CELL: [i32; 3] = [2, FLOOR as i32, 0];

fn parse(text: &str) -> Tag {
    let units: Vec<u16> = text.encode_utf16().collect();
    snbt::parse_argument(&units, 0).unwrap().0
}

fn compound(text: &str) -> Compound {
    match parse(text) {
        Tag::Compound(found) => found,
        other => panic!("{other:?}"),
    }
}

fn level(game: &mut Game, id: i32, level: u8) {
    let uuid = game.players[&id].uuid;
    game.set_command_rules(CommandRules {
        operators: [(uuid, level)].into_iter().collect(),
        ..CommandRules::default()
    });
}

/// A player of this level places `item`, given `data` as its `block_entity_data`.
fn place(mode: GameType, op: u8, item: &str, data: &str) -> (Game, i32) {
    let (mut game, id) = builder(mode, item, &[]);
    give(
        &mut game,
        id,
        0,
        item,
        3,
        vec![("minecraft:block_entity_data", parse(data))],
    );
    level(&mut game, id, op);
    packets(&mut game, id);
    click(&mut game, id, UNDER, false);
    game.tick();
    (game, id)
}

fn entry(game: &mut Game) -> Compound {
    let entry = game.chunks.synced_block_entity(CELL).unwrap();
    block_data::without(entry, &["id", "x", "y", "z", "keepPacked"])
}

fn has(game: &mut Game, wanted: &str) {
    let entry = entry(game);
    for (key, value) in compound(wanted).iter() {
        let key = key.to_string_lossy();
        assert_eq!(entry.get(&key), Some(value), "{key} of {entry:?}");
    }
}

#[test]
fn a_placed_container_takes_the_data_but_what_its_item_says() {
    let data = "{id:'minecraft:chest',LootTable:'minecraft:chests/simple_dungeon',\
                CustomName:'no',lock:{items:'stick'}}";
    let (mut game, id) = place(GameType::Survival, 0, "minecraft:chest", data);
    assert_eq!(held(&game, id, 0), 2);
    assert_eq!(
        entry(&mut game),
        compound("{LootTable:'minecraft:chests/simple_dungeon'}")
    );

    // The items come from the item's `container`, which is empty here.
    let data = "{id:'chest',Items:[{id:'dirt'}]}";
    let (mut game, _) = place(GameType::Survival, 0, "minecraft:chest", data);
    assert_eq!(entry(&mut game), compound("{Items:[]}"));

    // What a furnace counts is no component.
    let data = "{id:'furnace',lit_total_time:5,Items:[{id:'dirt'}]}";
    let (mut game, _) = place(GameType::Survival, 0, "minecraft:furnace", data);
    has(&mut game, "{lit_total_time:5,Items:[]}");
    let held = game.chunks.container(CELL).unwrap();
    assert!(held.iter().all(|slot| *slot == Slot::Empty));
}

#[test]
fn the_components_of_the_item_win() {
    let (mut game, id) = builder(GameType::Creative, "minecraft:chest", &[]);
    let data = parse("{id:'chest',CustomName:'data'}");
    let name = Tag::String("item".into());
    let components = vec![
        ("minecraft:block_entity_data", data),
        ("minecraft:custom_name", name),
    ];
    give(&mut game, id, 0, "minecraft:chest", 1, components);
    click(&mut game, id, UNDER, false);
    has(&mut game, "{CustomName:'item'}");
}

#[test]
fn a_banner_and_a_campfire_lose_what_their_items_carry() {
    let data = "{id:'banner',patterns:[{pattern:'minecraft:cross',color:'red'}],CustomName:'x'}";
    let (mut game, _) = place(GameType::Creative, 0, "minecraft:white_banner", data);
    assert_eq!(entry(&mut game), compound("{}"));
    let data = "{id:'campfire',Items:[{id:'beef'}],CookingTotalTimes:[I;9]}";
    let (mut game, _) = place(GameType::Creative, 0, "minecraft:campfire", data);
    has(&mut game, "{Items:[],CookingTotalTimes:[I;9,0,0,0]}");
    let data = "{id:'enchanting_table',CustomName:'x'}";
    let (mut game, _) = place(GameType::Creative, 0, "minecraft:enchanting_table", data);
    assert_eq!(entry(&mut game), compound("{}"));
}

#[test]
fn a_spawner_takes_the_data_of_an_operator_in_creative_alone() {
    let data = "{id:'mob_spawner',SpawnData:{entity:{id:'zombie'}},Delay:300}";
    for (mode, op, taken) in [
        (GameType::Creative, 2, true),
        (GameType::Creative, 4, true),
        (GameType::Creative, 1, false),
        (GameType::Survival, 4, false),
    ] {
        let (mut game, _) = place(mode, op, "minecraft:spawner", data);
        assert_eq!(game.chunks.spawners().len(), 1, "{mode:?} {op}");
        let delay = game.chunks.spawners()[0].spawner.delay;
        assert_eq!(delay > 290, taken, "{mode:?} {op}");
        assert_eq!(entry(&mut game).get("SpawnData").is_some(), taken);
    }
}

/// The texts of the data give way to those of the item, which has none: the editor opens.
#[test]
fn a_sign_placed_from_an_item_with_data_is_blank_and_opened() {
    let data = "{id:'sign',front_text:{messages:['a','','','']},is_waxed:1b}";
    let blank = place(GameType::Creative, 0, "minecraft:oak_sign", "{id:'sign'}").0;
    for op in [2, 0] {
        let (mut game, id) = place(GameType::Creative, op, "minecraft:oak_sign", data);
        let editors = packets(&mut game, id)
            .into_iter()
            .filter(|packet| matches!(packet, Clientbound::OpenSignEditor(_)))
            .count();
        assert_eq!(editors, 1, "{op}");
        let mut blank = entry_of(&blank);
        assert_eq!(entry(&mut game), std::mem::take(&mut blank), "{op}");
    }
}

/// The blank entry is that of a sign placed without any text.
fn entry_of(game: &Game) -> Compound {
    let entry = game.chunks.block_entity(CELL).unwrap();
    block_data::without(entry, &["id", "x", "y", "z", "keepPacked"])
}

#[test]
fn a_chiseled_bookshelf_loses_the_books_of_the_data() {
    let data = "{id:'chiseled_bookshelf',Items:[{Slot:0b,id:'book'}],last_interacted_slot:3}";
    let (mut game, _) = place(GameType::Survival, 0, "minecraft:chiseled_bookshelf", data);
    has(&mut game, "{Items:[],last_interacted_slot:3}");
}

#[test]
fn a_jukebox_with_a_record_in_its_data_says_so() {
    let has_record = |game: &Game| {
        let state = game.chunks.block_state(2, CELL[1], 0).unwrap();
        state.with_property("has_record", "true") == Some(state)
    };
    let data = "{id:'jukebox',RecordItem:{id:'music_disc_cat',count:1}}";
    let (mut game, _) = place(GameType::Survival, 0, "minecraft:jukebox", data);
    assert!(has_record(&game));
    has(
        &mut game,
        "{RecordItem:{id:'minecraft:music_disc_cat',count:1}}",
    );
    let (game, _) = place(GameType::Survival, 0, "minecraft:jukebox", "{id:'jukebox'}");
    assert!(!has_record(&game));
}

#[test]
fn data_of_another_type_is_left_and_data_not_read_keeps_the_item() {
    let data = "{id:'furnace',cooking_time_spent:5}";
    let (mut game, _) = place(GameType::Creative, 2, "minecraft:chest", data);
    assert_eq!(entry(&mut game), compound("{Items:[]}"));
    // Its own type, which this server does not read: nothing is placed. An operator in
    // creative for a type which is theirs alone, anyone for the others.
    for (mode, op, item, kind) in [
        (
            GameType::Creative,
            2,
            "minecraft:command_block",
            "command_block",
        ),
        (GameType::Survival, 0, "minecraft:conduit", "conduit"),
    ] {
        let data = format!("{{id:'{kind}',a:1}}");
        let (game, id) = place(mode, op, item, &data);
        assert_eq!(held(&game, id, 0), 3, "{item}");
        assert!(
            game.chunks.block_state(2, CELL[1], 0).unwrap().air(),
            "{item}"
        );
    }
}

#[test]
fn data_without_a_type_keeps_the_item() {
    let (game, id) = place(GameType::Survival, 0, "minecraft:chest", "{Lock:'a'}");
    assert_eq!(held(&game, id, 0), 3);
    assert!(game.chunks.block_state(2, CELL[1], 0).unwrap().air());
}

#[test]
fn a_dispenser_gives_a_shulker_box_its_data() {
    let (mut game, id) = world(GameType::Creative, &[]);
    let data = parse("{id:'shulker_box',LootTable:'minecraft:chests/simple_dungeon'}");
    give(
        &mut game,
        id,
        0,
        "minecraft:shulker_box",
        1,
        vec![("minecraft:block_entity_data", data)],
    );
    let stack = game.players[&id].player.inventory().slots[0].clone();
    let Slot::Stack(stack) = stack else {
        panic!("no box");
    };
    assert_eq!(
        stack.kind.item,
        Item::from_name("minecraft:shulker_box").unwrap()
    );
    assert!(game.place_dispensed(CELL, crate::block::Direction::Up, &stack));
    has(&mut game, "{LootTable:'minecraft:chests/simple_dungeon'}");
}

#[test]
fn an_item_given_with_data_places_it() {
    let (mut game, id) = world(GameType::Creative, &[]);
    level(&mut game, id, 2);
    let line = "give @a spawner[block_entity_data={id:'mob_spawner',Delay:9}]";
    let lines = game.run_console(line, true).lines.join("\n");
    assert!(lines.contains("Gave 1"), "{lines}");
    click(&mut game, id, UNDER, false);
    assert_eq!(game.chunks.spawners()[0].spawner.delay, 9);
}

#[test]
fn give_refuses_data_which_is_not_read() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let unsupported = "The value of minecraft:block_entity_data is not supported yet";
    let unread = unread_component();
    let chest = format!("{{id:'chest',Items:[{{id:'stick',components:{{'{unread}':{{}}}}}}]}}");
    for data in ["{id:'command_block'}", chest.as_str()] {
        let line = format!("give @a stick[block_entity_data={data}]");
        let lines = game.run_console(&line, true).lines.join("\n");
        assert!(lines.contains(unsupported), "{lines}");
    }
    let line = "give @a stick[block_entity_data={id:'chest'}]";
    let lines = game.run_console(line, true).lines.join("\n");
    assert!(lines.contains("Gave 1"), "{lines}");
}

#[test]
fn data_merges_into_what_the_entry_holds() {
    let entry = compound(
        "{id:'minecraft:sign',x:2,y:3,z:4,keepPacked:0b,\
         front_text:{messages:['a','b','c','d'],color:'red'},components:{a:1}}",
    );
    let block = Block::from_name("minecraft:oak_sign").unwrap();
    let data = compound("{front_text:{has_glowing_text:true},components:{b:2}}");
    let merged = block_data::merge(block, [2, 3, 4], &entry, &data).unwrap();
    let front = compound("{a:{messages:['a','b','c','d'],color:'red',has_glowing_text:1b}}");
    assert_eq!(merged.get("front_text"), front.get("a"));
    assert_eq!(merged.get("components"), compound("{a:{a:1}}").get("a"));
}
