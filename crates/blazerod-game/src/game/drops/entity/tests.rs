use blazerod_data::{Block, BlockState, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;
use blazerod_world::save::GameType;

use super::*;
use crate::game::breaking::tests::{AT, dig, mine};
use crate::loot::{Broken, COPIED, Cause, LootTables, RandomSequences, Tool};
use crate::world_change::UPDATE_ALL;
use blazerod_data::Item;
use blazerod_worldgen::random::LegacyRandom;

fn compound(entries: &[(&str, Tag)]) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(*key, value.clone());
    }
    compound
}

fn tag(entries: &[(&str, Tag)]) -> Tag {
    Tag::Compound(compound(entries))
}

fn text(text: &str) -> Tag {
    Tag::String(text.into())
}

fn item(id: &str, count: i32) -> Tag {
    tag(&[("id", text(id)), ("count", Tag::Int(count))])
}

fn items(entries: &[(i8, &str, i32)]) -> Tag {
    let entry = |&(slot, id, count): &(i8, &str, i32)| {
        let slot = ("Slot", Tag::Byte(slot));
        tag(&[slot, ("id", text(id)), ("count", Tag::Int(count))])
    };
    Tag::List(entries.iter().map(entry).collect())
}

fn block(name: &str) -> Block {
    Block::from_name(name).unwrap()
}

/// A game where `name` is at `AT` with `entity`, and a player in `mode` in front of it.
fn holding(mode: GameType, name: &str, entity: &[(&str, Tag)]) -> (Game, i32) {
    let (mut game, miner, watcher) = mine(mode, block(name));
    keep(&mut game, AT, entity);
    // Too far to pick up what comes out without a delay.
    for (id, away) in [(miner, 2.0), (watcher, 8.0)] {
        game.players.get_mut(&id).unwrap().player.position[0] -= away;
    }
    (game, miner)
}

fn keep(game: &mut Game, pos: BlockPos, entity: &[(&str, Tag)]) {
    let mut entity = compound(entity);
    for (key, value) in [("x", pos.x), ("y", pos.y), ("z", pos.z)] {
        entity.insert(key, Tag::Int(value));
    }
    game.chunks.keep_block_entity([pos.x, pos.y, pos.z], entity);
}

/// Breaks the block at `AT`, and stops as it goes: later, the miner would pick things up.
fn go(game: &mut Game, miner: i32) {
    let before = game.state_at(AT).block();
    dig(game, miner, Kind::StartDestroyBlock, AT, 1);
    dig(game, miner, Kind::StopDestroyBlock, AT, 2);
    for _ in 0..400 {
        if game.state_at(AT).block() != before {
            break;
        }
        game.tick();
    }
}

/// The items on the ground: name, count, components and delay before pickup.
fn lying(game: &Game) -> Vec<(&'static str, i32, Compound, i32)> {
    let items = game.items().iter();
    let mut lying: Vec<_> = items
        .map(|item| {
            let components = match item.stack.kind.raw.get("components") {
                Some(Tag::Compound(components)) => components.clone(),
                _ => Compound::new(),
            };
            let name = item.stack.kind.item.name();
            (name, item.stack.count, components, item.pickup_delay)
        })
        .collect();
    lying.sort_by_key(|item| (item.0, item.1));
    lying
}

fn named() -> (&'static str, Tag) {
    ("CustomName", text("Mine"))
}

#[test]
fn a_chest_gives_itself_with_its_name_and_lets_out_what_it_holds() {
    let holds = items(&[(0, "minecraft:dirt", 64), (26, "minecraft:stick", 3)]);
    let entity = [named(), ("Items", holds)];
    let (mut game, miner) = holding(GameType::Survival, "minecraft:chest", &entity);
    go(&mut game, miner);
    let lying = lying(&game);
    let chest = compound(&[("minecraft:custom_name", text("Mine"))]);
    assert_eq!(lying[0], ("minecraft:chest", 1, chest, 9));
    // By 10 to 30, without a delay.
    let dirt: Vec<i32> = lying
        .iter()
        .filter(|i| i.0 == "minecraft:dirt")
        .map(|i| i.1)
        .collect();
    assert_eq!(dirt.iter().sum::<i32>(), 64);
    assert!(
        dirt.len() > 2 && dirt.iter().all(|&count| count <= 30),
        "{dirt:?}"
    );
    assert_eq!(
        lying.last().unwrap(),
        &("minecraft:stick", 3, Compound::new(), 0)
    );
    for item in game.items().iter() {
        if item.stack.count != 1 {
            let [x, y, z] = item.position;
            let inside = |at: f64, block: i32| (0.0..1.0).contains(&(at - f64::from(block)));
            // They have ticked once. `dropItemStack`: at most 0.875 of x and z and
            // 0.1149 more in that tick, still inside the block; but 0.75 of y and then
            // 0.2 + 0.1149 upwards, less the 0.04 of gravity, which can be above it.
            assert!(inside(x, AT.x) && inside(z, AT.z));
            let top = 0.75 + 0.2 + 0.114_850_001_711_398_36 - 0.04;
            assert!((0.0..=top).contains(&(y - f64::from(AT.y))), "{y}");
            assert!(item.velocity.iter().all(|speed| speed.abs() < 0.32));
        }
    }
    assert!(game.chunks.block_entity([AT.x, AT.y, AT.z]).is_none());
}

#[test]
fn contents_come_out_in_creative_and_without_block_drops() {
    let holds = items(&[(0, "minecraft:stick", 3)]);
    for (mode, rule) in [(GameType::Creative, true), (GameType::Survival, false)] {
        let entity = [named(), ("Items", holds.clone())];
        let (mut game, miner) = holding(mode, "minecraft:barrel", &entity);
        game.set_block_drops(rule);
        go(&mut game, miner);
        let names: Vec<&str> = lying(&game).iter().map(|item| item.0).collect();
        assert_eq!(names, ["minecraft:stick"], "{mode:?}");
    }
}

/// Without an entry in the chunk, the plain item.
#[test]
fn a_block_without_a_block_entity_gives_the_plain_item() {
    for name in [
        "minecraft:chest",
        "minecraft:enchanting_table",
        "minecraft:player_head",
    ] {
        let (mut game, miner, _) = mine(GameType::Survival, block(name));
        // Both of these need a pickaxe to give anything.
        crate::game::breaking::tests::hold(&mut game, miner, 0, "minecraft:iron_pickaxe", None);
        go(&mut game, miner);
        assert_eq!(lying(&game), [(name, 1, Compound::new(), 9)]);
    }
}

#[test]
fn a_block_which_would_lose_something_stays() {
    // A table the server does not have, as one it refuses.
    let table = ("LootTable", text("minecraft:chests/x"));
    let unknown = ("Items", items(&[(0, "other:thing", 1)]));
    for held in [table, unknown] {
        for mode in [GameType::Survival, GameType::Creative] {
            let entity = [held.clone()];
            let (mut game, miner) = holding(mode, "minecraft:chest", &entity);
            go(&mut game, miner);
            assert_eq!(
                game.state_at(AT).block(),
                block("minecraft:chest"),
                "{mode:?}"
            );
            assert!(game.items().is_empty());
            assert!(game.chunks.block_entity([AT.x, AT.y, AT.z]).is_some());
        }
    }
}

#[test]
fn a_shulker_box_keeps_what_it_holds() {
    let entity = [
        ("Items", items(&[(5, "minecraft:stick", 3)])),
        ("LootTable", text("minecraft:chests/simple_dungeon")),
        ("LootTableSeed", Tag::Long(7)),
    ];
    let slot = [("slot", Tag::Int(5)), ("item", item("minecraft:stick", 3))];
    let loot = [("loot_table", entity[1].1.clone()), ("seed", Tag::Long(7))];
    let expected = compound(&[
        ("minecraft:container", Tag::List(vec![tag(&slot)])),
        ("minecraft:container_loot", tag(&loot)),
    ]);
    for mode in [GameType::Survival, GameType::Creative] {
        let (mut game, miner) = holding(mode, "minecraft:shulker_box", &entity);
        go(&mut game, miner);
        let delay = if mode == GameType::Creative { 10 } else { 9 };
        let shulker = ("minecraft:shulker_box", 1, expected.clone(), delay);
        assert_eq!(lying(&game), [shulker], "{mode:?}");
    }
    // Empty, creative mode gets nothing.
    let (mut game, miner) = holding(GameType::Creative, "minecraft:shulker_box", &[named()]);
    go(&mut game, miner);
    assert!(game.items().is_empty());
}

fn copied(state: BlockState, entity: &[(&str, Tag)]) -> Compound {
    components(&compound(entity), (1 << COPIED.len()) - 1, state)
}

#[test]
fn the_fields_of_a_block_entity_become_components() {
    let hive = block("minecraft:beehive");
    let full = hive
        .states()
        .find(|s| s.properties().any(|p| p == ("honey_level", "5")))
        .unwrap();
    let bees = Tag::List(vec![tag(&[("ticks_in_hive", Tag::Int(1))])]);
    let honey = tag(&[("honey_level", text("5"))]);
    let expected = compound(&[
        ("minecraft:bees", bees.clone()),
        ("minecraft:pot_decorations", tag(&[])),
        ("minecraft:block_state", honey),
    ]);
    assert_eq!(copied(full, &[("bees", bees)]), expected);
    // What the item already has is left out: an empty list, a default state, four bricks.
    let empty = Tag::List(Vec::new());
    let nothing = [
        ("bees", empty.clone()),
        ("patterns", empty),
        ("lock", tag(&[])),
    ];
    let brick = item("minecraft:brick", 1);
    let bricks = tag(&SIDES.map(|side| (side, brick.clone())));
    let mut plain = nothing.to_vec();
    plain.push(("sherds", bricks));
    assert_eq!(copied(hive.default_state(), &plain), Compound::new());
    // A pot without sherds is not a pot of bricks.
    let none = compound(&[("minecraft:pot_decorations", tag(&[]))]);
    assert_eq!(copied(Block::STONE.default_state(), &[]), none);
    let patterns = Tag::List(vec![tag(&[("color", text("red"))])]);
    let lock = tag(&[("count", Tag::Int(1))]);
    let extra = tag(&[
        ("minecraft:item_name", text("Ominous")),
        ("minecraft:rarity", text("uncommon")),
        ("minecraft:custom_data", tag(&[])),
    ]);
    let entity = [
        ("patterns", patterns.clone()),
        ("lock", lock.clone()),
        ("profile", text("Alex")),
        ("note_block_sound", text("minecraft:entity.pig.ambient")),
        (
            "sherds",
            tag(&[("back", item("minecraft:angler_pottery_sherd", 1))]),
        ),
        ("components", extra),
    ];
    let components = copied(Block::STONE.default_state(), &entity);
    let expected = compound(&[
        ("minecraft:item_name", text("Ominous")),
        ("minecraft:rarity", text("uncommon")),
        ("minecraft:banner_patterns", patterns),
        ("minecraft:lock", lock),
        ("minecraft:profile", text("Alex")),
        (
            "minecraft:note_block_sound",
            text("minecraft:entity.pig.ambient"),
        ),
        ("minecraft:pot_decorations", entity[4].1.clone()),
    ]);
    assert_eq!(components, expected);
}

#[test]
fn a_book_a_record_and_sherds_come_out() {
    let record = ("RecordItem", item("minecraft:music_disc_13", 1));
    let (mut game, miner) = holding(GameType::Creative, "minecraft:jukebox", &[record]);
    go(&mut game, miner);
    let disc = game.items().iter().next().unwrap();
    let [x, y, z] = disc.position;
    let near = |at: f64, block: i32| (at - f64::from(block) - 0.5).abs() <= 0.35;
    assert!(near(x, AT.x) && near(z, AT.z) && y == f64::from(AT.y) + f64::from(1.01_f32));
    assert_eq!(disc.pickup_delay, 10);
    let book = ("Book", item("minecraft:written_book", 1));
    let (mut game, miner) = holding(GameType::Creative, "minecraft:lectern", &[book]);
    go(&mut game, miner);
    let book = game.items().iter().next().unwrap();
    // The default lectern faces north.
    let expected = [
        f64::from(AT.x) + 0.5,
        f64::from(AT.y) + 1.0,
        f64::from(AT.z) + 0.25,
    ];
    assert_eq!((book.position, book.pickup_delay), (expected, 10));
    let pot = block("minecraft:decorated_pot");
    let cracked = pot
        .states()
        .find(|s| {
            let has = |wanted| s.properties().any(|p| p == wanted);
            has(("cracked", "true")) && has(("waterlogged", "false"))
        })
        .unwrap();
    let sherds = tag(&[("back", item("minecraft:angler_pottery_sherd", 1))]);
    let (mut game, miner, _) = mine(GameType::Survival, Block::STONE);
    game.chunks
        .change_block([AT.x, AT.y, AT.z], cracked, UPDATE_ALL);
    keep(&mut game, AT, &[("sherds", sherds)]);
    go(&mut game, miner);
    let names: Vec<&str> = lying(&game).iter().map(|item| item.0).collect();
    assert_eq!(names, ["minecraft:angler_pottery_sherd"]);
}

/// `vectors.txt`: `block;properties;entity;stack`, both in binary NBT. The stack is what vanilla
/// 26.4.1 encodes once its own block entity, loaded from `entity`, has given its components
/// (`collectComponents`, then the filter of the table's `copy_components` and `copy_state`).
#[test]
fn the_components_are_those_of_vanilla() {
    let nbt = |hex: &str| {
        let byte = |at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
        let bytes: Vec<u8> = (0..hex.len()).step_by(2).map(byte).collect();
        blazerod_nbt::read_named(&bytes, u64::MAX).unwrap().0
    };
    let tool = Tool {
        item: Item::from_name("minecraft:iron_pickaxe").unwrap(),
        enchantments: &[("minecraft:silk_touch", 1)],
    };
    let tables = LootTables::vanilla();
    let mut cases = 0;
    for line in include_str!("vectors.txt").lines() {
        let [name, properties, entity, stack] = line.split(';').collect::<Vec<_>>()[..] else {
            panic!("{line}");
        };
        let mut state = block(&format!("minecraft:{name}")).default_state();
        for pair in properties.split(',').filter(|pair| !pair.is_empty()) {
            let (key, value) = pair.split_once('=').unwrap();
            let is_wanted = |s: &BlockState| {
                let others = state.properties().filter(|p| p.0 != key);
                s.properties().any(|p| p == (key, value))
                    && others.into_iter().all(|p| s.properties().any(|q| p == q))
            };
            state = state.block().states().find(is_wanted).unwrap();
        }
        let broken = Broken {
            state,
            cause: Cause::Player(tool),
            correct_tool: true,
            above: None,
            below: None,
        };
        let mut level = LegacyRandom::new(1);
        let mut sequences = RandomSequences::default();
        let drops = tables
            .block_drops(&broken, &mut sequences, 1, &mut level)
            .unwrap();
        let [ref drop] = drops.stacks[..] else {
            panic!("{line}");
        };
        let expected = nbt(stack);
        assert_eq!(
            expected.get("id"),
            Some(&Tag::String(drop.item.name().into()))
        );
        let ours = components(&nbt(entity), drop.copied, state);
        let theirs = match expected.get("components") {
            Some(Tag::Compound(components)) => components.clone(),
            _ => Compound::new(),
        };
        assert_eq!(ours, theirs, "{name} {properties}");
        cases += 1;
    }
    assert_eq!(cases, 15);
}

fn silk_touch() -> Option<Compound> {
    let levels = tag(&[("minecraft:silk_touch", Tag::Int(1))]);
    Some(compound(&[("minecraft:enchantments", levels)]))
}

fn hive(honey: &str) -> BlockState {
    let states = block("minecraft:beehive").states();
    let mut states = states.filter(|s| s.properties().any(|p| p == ("honey_level", honey)));
    states.next().unwrap()
}

/// A game where `state` is at `AT` with `entity`.
fn placed(mode: GameType, state: BlockState, entity: &[(&str, Tag)]) -> (Game, i32) {
    let (mut game, miner) = holding(mode, "minecraft:stone", &[]);
    game.chunks
        .change_block([AT.x, AT.y, AT.z], state, UPDATE_ALL);
    // Changing the block dropped the empty entry of `holding`.
    keep(&mut game, AT, entity);
    (game, miner)
}

fn bees() -> (&'static str, Tag) {
    let bee = tag(&[("ticks_in_hive", Tag::Int(1))]);
    ("bees", Tag::List(vec![bee]))
}

#[test]
fn creative_mode_does_not_lose_bees_or_honey() {
    let components = tag(&[("minecraft:custom_name", text("Home"))]);
    for (honey, entity) in [("0", bees()), ("3", ("bees", Tag::List(Vec::new())))] {
        let entity = [entity, ("components", components.clone())];
        let (mut game, miner) = placed(GameType::Creative, hive(honey), &entity);
        go(&mut game, miner);
        let mut expected = compound(&[("minecraft:custom_name", text("Home"))]);
        if honey == "3" {
            let level = tag(&[("honey_level", text("3"))]);
            expected.insert("minecraft:block_state", level);
        } else {
            expected.insert("minecraft:bees", entity[0].1.clone());
        }
        assert_eq!(lying(&game), [("minecraft:beehive", 1, expected, 10)]);
        // At the corner of the block.
        let dropped = game.items().iter().next().unwrap();
        assert_eq!(dropped.position, [AT.x, AT.y, AT.z].map(f64::from));
    }
    // An empty hive, or without block drops, nothing.
    for (entity, rule) in [(None, true), (Some(bees()), false)] {
        let entity: Vec<_> = entity.into_iter().collect();
        let (mut game, miner) = placed(GameType::Creative, hive("0"), &entity);
        game.set_block_drops(rule);
        go(&mut game, miner);
        assert!(game.items().is_empty() && game.state_at(AT).air());
    }
}

#[test]
fn a_hive_with_bees_is_only_broken_with_silk_touch_in_survival() {
    let (mut game, miner) = placed(GameType::Survival, hive("0"), &[bees()]);
    go(&mut game, miner);
    assert_eq!(game.state_at(AT), hive("0"));
    assert!(game.items().is_empty());
    let pickaxe = "minecraft:iron_pickaxe";
    crate::game::breaking::tests::hold(&mut game, miner, 0, pickaxe, silk_touch());
    go(&mut game, miner);
    let expected = compound(&[("minecraft:bees", bees().1)]);
    assert_eq!(lying(&game), [("minecraft:beehive", 1, expected, 9)]);
}

#[test]
fn a_shulker_box_with_a_table_alone_is_not_lost_in_creative_mode() {
    let table = text("minecraft:chests/simple_dungeon");
    let entity = [("LootTable", table.clone())];
    let (mut game, miner) = holding(GameType::Creative, "minecraft:shulker_box", &entity);
    go(&mut game, miner);
    let loot = tag(&[("loot_table", table)]);
    let expected = compound(&[("minecraft:container_loot", loot)]);
    assert_eq!(lying(&game), [("minecraft:shulker_box", 1, expected, 10)]);
    // What cannot be read stays in the item, so the box can go.
    let unknown = [("Items", items(&[(0, "other:thing", 1)]))];
    let state = block("minecraft:shulker_box").default_state();
    assert_eq!(kept_back(state, &compound(&unknown), true), None);
}

#[test]
fn each_slot_of_a_container_holds_its_last_entry() {
    let counted = |slot: i8, id: &str, count: i32| (slot, id.to_owned(), count);
    let mut entries = vec![
        (0, "minecraft:dirt", 5),
        (0, "minecraft:stone", 7),
        (27, "minecraft:dirt", 1),
        (100, "minecraft:dirt", 1),
        (-1, "minecraft:dirt", 1),
        // Unreadable, it takes no place; outside, it keeps nothing back.
        (0, "other:thing", 1),
        (90, "other:thing", 1),
        (1, "minecraft:stick", 0),
        (2, "minecraft:stick", 200),
    ];
    let slots = |entity: &Compound| -> Vec<(i8, String, i32)> {
        let listed = listed(block("minecraft:chest"), entity).into_iter();
        listed
            .filter_map(|(slot, read, _)| match read {
                Slot::Stack(stack) => {
                    Some(counted(slot as i8, stack.kind.item.name(), stack.count))
                }
                _ => None,
            })
            .collect()
    };
    let entity = compound(&[("Items", items(&entries))]);
    let expected = [
        counted(0, "minecraft:stone", 7),
        counted(1, "minecraft:stick", 1),
        counted(2, "minecraft:stick", 1),
    ];
    assert_eq!(slots(&entity), expected);
    let chest = block("minecraft:chest").default_state();
    assert_eq!(kept_back(chest, &entity, true), None);
    // A count out of range is 1 in the component of a shulker box too.
    let box_block = block("minecraft:shulker_box");
    let slot = |index, item| tag(&[("slot", Tag::Int(index)), ("item", item)]);
    let one = |id: &str| tag(&[("id", text(id))]);
    let in_box = Tag::List(vec![
        slot(0, item("minecraft:stone", 7)),
        slot(1, one("minecraft:stick")),
        slot(2, one("minecraft:stick")),
    ]);
    assert_eq!(container(box_block, &entity), Some(in_box));
    // A furnace has three slots; an entry without `Slot` is in the first.
    entries = vec![(3, "minecraft:dirt", 1), (2, "minecraft:coal", 1)];
    let mut listed_items = match items(&entries) {
        Tag::List(list) => list,
        _ => unreachable!(),
    };
    listed_items.push(item("minecraft:iron_ore", 1));
    let entity = compound(&[("Items", Tag::List(listed_items))]);
    let names: Vec<_> = contents(block("minecraft:furnace"), &entity)
        .into_iter()
        .filter_map(|read| match read {
            Slot::Stack(stack) => Some(stack.kind.item.name()),
            _ => None,
        })
        .collect();
    assert_eq!(names, ["minecraft:iron_ore", "minecraft:coal"]);
}

#[test]
fn a_block_lets_out_only_what_it_has_a_place_for() {
    let single = |name, key| {
        let entity = compound(&[(key, item("minecraft:stick", 1))]);
        contents(block(name), &entity).len()
    };
    assert_eq!(single("minecraft:decorated_pot", "item"), 1);
    // Buried in sand, vanilla loses it; a chest has no such field.
    assert_eq!(single("minecraft:suspicious_sand", "item"), 0);
    assert_eq!(single("minecraft:chest", "item"), 0);
    let holds = [("item", item("minecraft:stick", 3))];
    let (mut game, miner) = holding(GameType::Creative, "minecraft:decorated_pot", &holds);
    go(&mut game, miner);
    let stick = ("minecraft:stick", 3, Compound::new(), 0);
    assert_eq!(lying(&game), [stick]);
    // What comes out of a container goes up.
    let up = game.items().iter().next().unwrap().velocity[1];
    assert!((0.085..0.315).contains(&up), "{up}");
}

#[test]
fn a_tool_cracks_a_pot_which_then_lets_its_sherds_go() {
    let pot = block("minecraft:decorated_pot").default_state();
    let sherd = item("minecraft:angler_pottery_sherd", 1);
    let sherds = [("sherds", tag(&[("back", sherd.clone())]))];
    let broken = |mode, components: Option<Compound>, rule| {
        let (mut game, miner) = placed(mode, pot, &sherds);
        game.set_block_drops(rule);
        let pickaxe = "minecraft:iron_pickaxe";
        crate::game::breaking::tests::hold(&mut game, miner, 0, pickaxe, components);
        go(&mut game, miner);
        lying(&game).iter().map(|item| item.0).collect::<Vec<_>>()
    };
    let cracked = broken(GameType::Survival, None, true);
    assert_eq!(cracked, ["minecraft:angler_pottery_sherd"]);
    let whole = broken(GameType::Survival, silk_touch(), true);
    assert_eq!(whole, ["minecraft:decorated_pot"]);
    assert!(broken(GameType::Survival, None, false).is_empty());
    assert!(broken(GameType::Creative, None, true).is_empty());
    let stick = Item::from_name("minecraft:stick").unwrap();
    assert_eq!(shattered(pot, stick, false), pot);
    // A sherd which cannot be read keeps a cracked pot, not a whole one.
    let unknown = [("back", item("other:sherd", 1))];
    let entity = compound(&[("sherds", tag(&unknown))]);
    let pickaxe = Item::from_name("minecraft:iron_pickaxe").unwrap();
    assert!(kept_back(shattered(pot, pickaxe, false), &entity, false).is_some());
    assert_eq!(kept_back(pot, &entity, false), None);
}

/// `cargo test --release -p blazerod-game --lib cost_of_contents -- --ignored --nocapture`.
#[test]
#[ignore = "benchmark"]
fn cost_of_contents() {
    let data = |slot: usize| {
        let floats = vec![Tag::Float(slot as f32); 1000];
        tag(&[("minecraft:custom_data", tag(&[("f", Tag::List(floats))]))])
    };
    // 27 slots of 99, each its own component: nothing merges between slots.
    let entry = |slot: usize, id: &str| {
        tag(&[
            ("Slot", Tag::Byte(slot as i8)),
            ("id", text(id)),
            ("count", Tag::Int(99)),
            ("components", data(slot)),
        ])
    };
    let full = || Tag::List((0..27).map(|slot| entry(slot, "minecraft:stone")).collect());
    let repeated = Tag::List(
        (0..10_000)
            .map(|i| {
                tag(&[
                    ("Slot", Tag::Byte((i % 27) as i8)),
                    ("id", text("minecraft:stone")),
                    ("count", Tag::Int(99)),
                ])
            })
            .collect(),
    );
    let plain = Tag::List(
        (0..27)
            .map(|slot| {
                let slot = ("Slot", Tag::Byte(slot));
                tag(&[
                    slot,
                    ("id", text("minecraft:stone")),
                    ("count", Tag::Int(99)),
                ])
            })
            .collect(),
    );
    // Shulker boxes with 27 items each, in a chest.
    let nested = Tag::List(
        (0..27)
            .map(|slot| {
                let held = (0..27).map(|i| {
                    let item = tag(&[("id", text("minecraft:stone")), ("components", data(i))]);
                    tag(&[("slot", Tag::Int(i as i32)), ("item", item)])
                });
                let held = Tag::List(held.collect());
                let components = tag(&[("minecraft:container", held)]);
                tag(&[
                    ("Slot", Tag::Byte(slot)),
                    ("id", text("minecraft:shulker_box")),
                    ("components", components),
                ])
            })
            .collect(),
    );
    let cases = [
        ("plain", plain.clone(), 1),
        ("plain", plain, 50),
        ("full", full(), 1),
        ("10,000 entries", repeated, 1),
        ("nested", nested, 1),
        ("full", full(), 10),
        ("full", full(), 50),
    ];
    for (name, holds, chests) in cases {
        let (mut game, miner) = holding(GameType::Creative, "minecraft:chest", &[]);
        let at: Vec<BlockPos> = (0..chests)
            .map(|i| BlockPos {
                x: 1 + i % 5,
                y: AT.y + i / 25,
                z: (i / 5) % 5 - 2,
            })
            .collect();
        let chest = block("minecraft:chest").default_state();
        // Drops the empty entry which `holding` left at `AT`.
        let air = Block::AIR.default_state();
        game.chunks
            .change_block([AT.x, AT.y, AT.z], air, UPDATE_ALL);
        for &pos in &at {
            game.chunks
                .change_block([pos.x, pos.y, pos.z], chest, UPDATE_ALL);
            keep(&mut game, pos, &[("Items", holds.clone())]);
        }
        let start = std::time::Instant::now();
        for (sequence, &pos) in at.iter().enumerate() {
            dig(
                &mut game,
                miner,
                Kind::StartDestroyBlock,
                pos,
                sequence as i32 + 1,
            );
        }
        let breaking = start.elapsed();
        let items = game.items().len();
        let mut ticks = Vec::new();
        for _ in 0..3 {
            let start = std::time::Instant::now();
            game.tick();
            ticks.push(start.elapsed());
        }
        let broken = at.iter().filter(|&&pos| game.state_at(pos).air()).count();
        println!(
            "{name}, {broken} chests: break {breaking:?}, {items} items, then {} items, ticks {ticks:?}",
            game.items().len()
        );
    }
}

/// What is in a barrel in use is not yet in the entry of its chunk when it breaks.
#[test]
fn what_was_just_put_in_a_barrel_comes_out_of_it() {
    let (mut game, miner) = holding(GameType::Survival, "minecraft:barrel", &[]);
    let at = [AT.x, AT.y, AT.z];
    let stick =
        crate::inventory::Stack::new(Item::STICK, 2, compound(&[("id", text("minecraft:stick"))]));
    let mut slots = game.chunks.container(at).unwrap().to_vec();
    slots[0] = Slot::Stack(stick);
    game.chunks.set_container(at, &slots);
    go(&mut game, miner);
    let names: Vec<_> = lying(&game).iter().map(|item| (item.0, item.1)).collect();
    assert_eq!(names, [("minecraft:barrel", 1), ("minecraft:stick", 2)]);
}

/// What the blocks of these tests hold, and the state with which they hold it.
fn filled_blocks() -> [(BlockState, &'static str, Tag); 5] {
    let sticks = || items(&[(0, "minecraft:stick", 3)]);
    let state = |name: &str| block(name).default_state();
    let lectern = state("minecraft:lectern");
    let lectern = lectern.set(properties::HAS_BOOK, true).expect("book");
    [
        (state("minecraft:chest"), "Items", sticks()),
        (state("minecraft:barrel"), "Items", sticks()),
        (state("minecraft:furnace"), "Items", sticks()),
        (state("minecraft:oak_shelf"), "Items", sticks()),
        (lectern, "Book", item("minecraft:stick", 3)),
    ]
}

/// The breaking path lets the content out itself and the end of the tick must find no more.
#[test]
fn breaking_a_filled_block_lets_its_content_out_once() {
    let recipe = "minecraft:iron_ingot_from_smelting_raw_iron";
    for (state, field, held) in filled_blocks() {
        for mode in [GameType::Survival, GameType::Creative] {
            let used = ("RecipesUsed", tag(&[(recipe, Tag::Int(10))]));
            let (mut game, miner) = placed(mode, state, &[(field, held.clone()), used]);
            let pickaxe = "minecraft:iron_pickaxe";
            crate::game::breaking::tests::hold(&mut game, miner, 0, pickaxe, None);
            go(&mut game, miner);
            let furnace = state.block() == block("minecraft:furnace");
            let points = |game: &Game| {
                let orbs = game.orbs().iter();
                orbs.map(|orb| orb.value * orb.count).sum::<i32>()
            };
            let mut expected = vec![("minecraft:stick", 3)];
            if mode == GameType::Survival {
                expected.push((state.block().name(), 1));
            }
            expected.sort_unstable();
            for _ in 0..3 {
                let found = lying(&game);
                let found: Vec<_> = found.iter().map(|item| (item.0, item.1)).collect();
                assert_eq!(found, expected, "{state:?} {mode:?}");
                assert_eq!(points(&game), if furnace { 7 } else { 0 }, "{mode:?}");
                game.tick();
            }
        }
    }
}

/// `ShulkerBoxBlockEntity.preRemoveSideEffects` does nothing, and a hive holds no item.
#[test]
fn what_keeps_its_content_spills_nothing_as_it_goes() {
    let sticks = items(&[(0, "minecraft:stick", 3)]);
    for (state, held) in [
        (
            block("minecraft:shulker_box").default_state(),
            ("Items", sticks),
        ),
        (hive("5"), bees()),
    ] {
        let (mut game, _) = placed(GameType::Survival, state, &[held]);
        let air = Block::AIR.default_state();
        game.chunks
            .change_block([AT.x, AT.y, AT.z], air, UPDATE_ALL);
        game.tick();
        assert!(lying(&game).is_empty(), "{state:?}");
    }
}

#[test]
fn a_new_state_of_the_same_block_keeps_the_content() {
    let [chest, barrel, furnace, shelf, _] = filled_blocks();
    let set = |state: BlockState, name: &str, value: &str| {
        let mut states = state.block().states();
        let new = states.find(|other| {
            other.properties().all(|(key, v)| {
                let old = state.properties().find(|p| p.0 == key);
                if key == name {
                    v == value
                } else {
                    old == Some((key, v))
                }
            })
        });
        new.expect("state")
    };
    for (old, name, value) in [
        (chest, "type", "left"),
        (barrel, "open", "true"),
        (furnace, "lit", "true"),
        (shelf, "waterlogged", "true"),
    ] {
        let (state, field, held) = old;
        let (mut game, _) = placed(GameType::Survival, state, &[(field, held)]);
        let at = [AT.x, AT.y, AT.z];
        game.chunks.change_block(at, set(state, name, value), 0);
        game.tick();
        assert!(lying(&game).is_empty(), "{name}");
        let entry = game.chunks.block_entity(at).expect("entry");
        assert!(entry.get(field).is_some(), "{name}");
    }
}

/// The item of a new pot holds four bricks: placed by hand and broken it is that item again,
/// while one put by a command holds no decorations at all.
#[test]
fn a_plain_pot_placed_by_hand_drops_as_the_item_it_was() {
    let pot = "minecraft:decorated_pot";
    let dropped = |by_hand: bool| {
        let (mut game, miner, _) = mine(GameType::Survival, Block::STONE);
        let air = Block::AIR.default_state();
        game.chunks
            .change_block([AT.x, AT.y, AT.z], air, UPDATE_ALL);
        if by_hand {
            crate::game::breaking::tests::hold(&mut game, miner, 0, pot, None);
            let input = crate::game::Input::UseItemOn {
                position: BlockPos { y: AT.y - 1, ..AT },
                face: blazerod_protocol::play::serverbound::Direction::Up,
                cursor: [0.5, 1.0, 0.5],
                sequence: 1,
                offhand: false,
            };
            game.input(miner, input).unwrap();
        } else {
            let state = block(pot).default_state();
            game.chunks
                .change_block([AT.x, AT.y, AT.z], state, UPDATE_ALL);
        }
        assert_eq!(game.state_at(AT).block().name(), pot);
        go(&mut game, miner);
        let items = lying(&game);
        assert_eq!(items.len(), 1, "{items:?}");
        items[0].2.clone()
    };
    assert_eq!(dropped(true), Compound::new());
    let mut bare = Compound::new();
    bare.insert("minecraft:pot_decorations", Tag::Compound(Compound::new()));
    assert_eq!(dropped(false), bare);
}
