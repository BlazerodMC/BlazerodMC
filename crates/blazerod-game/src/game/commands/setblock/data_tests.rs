use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use crate::block_data::{READS, without};
use crate::collision::BlockView;
use crate::game::movement::tests::world;
use crate::game::tests::unread_component;
use crate::game::{Game, Out};
use crate::inventory::Slot;

/// The flat world of the tests has stone up to -61.
const AT: [i32; 3] = [2, -60, 3];

fn flat() -> Game {
    world(GameType::Creative, &[]).0
}

fn run(game: &mut Game, line: &str) -> String {
    game.run_console(line, true).lines.join("\n")
}

fn said(key: &str, args: &[&str]) -> String {
    format!("System chat: {}", english_message(key, args))
}

fn placed() -> String {
    said("commands.setblock.success", &["2", "-60", "3"])
}

/// `setblock` of `block` at [`AT`], which succeeds.
fn set(game: &mut Game, block: &str) {
    let line = format!("setblock 2 -60 3 {block}");
    assert_eq!(run(game, &line), placed(), "{block}");
}

fn compound(text: &str) -> Compound {
    let units: Vec<u16> = text.encode_utf16().collect();
    match snbt::parse_argument(&units, 0) {
        Ok((Tag::Compound(found), _)) => found,
        other => panic!("{text}: {other:?}"),
    }
}

/// The entry at [`AT`], its place left out.
fn entry(game: &mut Game) -> Compound {
    let entry = game.chunks.synced_block_entity(AT).unwrap();
    without(entry, &["id", "x", "y", "z", "keepPacked"])
}

fn has(game: &mut Game, wanted: &str) {
    let entry = entry(game);
    for (key, value) in compound(wanted).iter() {
        let key = key.to_string_lossy();
        assert_eq!(entry.get(&key), Some(value), "{key} of {entry:?}");
    }
}

fn slots(game: &mut Game) -> Vec<(usize, &'static str, i32)> {
    let held = game.chunks.container(AT).unwrap();
    let kept = held.iter().enumerate().filter_map(|(at, slot)| match slot {
        Slot::Stack(stack) => Some((at, stack.kind.item.name(), stack.count)),
        _ => None,
    });
    kept.collect()
}

#[test]
fn a_chest_takes_its_items_name_and_lock() {
    let mut game = flat();
    set(
        &mut game,
        "chest{Items:[{Slot:26b,id:'minecraft:stick',count:64},{id:'dirt'},\
         {Slot:3b,id:'stone',count:100},{Slot:4b,id:'stone',count:0},{Slot:5b,id:'no_such'},\
         {Slot:27b,id:'stone'},{Slot:6b,id:'air'},7,\
         {Slot:1b,id:'diamond_sword',count:99,components:{'minecraft:damage':3}}],\
         CustomName:'Loot',lock:{items:'stick'},Nonsense:1}",
    );
    let held = [
        (0, "minecraft:dirt", 1),
        (1, "minecraft:diamond_sword", 99),
        (26, "minecraft:stick", 64),
    ];
    assert_eq!(slots(&mut game), held);
    has(&mut game, "{CustomName:'Loot',lock:{items:'stick'}}");
    assert_eq!(entry(&mut game).get("Nonsense"), None);
    let Slot::Stack(sword) = game.chunks.container(AT).unwrap()[1].clone() else {
        panic!("no sword");
    };
    assert_eq!(sword.component("damage"), Some(&Tag::Int(3)));
    // What is not written is gone: the block entity reads the data, not adds it.
    set(&mut game, "chest{}");
    assert_eq!(slots(&mut game), []);
    assert_eq!(entry(&mut game).get("CustomName"), None);
}

#[test]
fn data_which_changes_nothing_is_a_failed_command() {
    let mut game = flat();
    let line = "setblock 2 -60 3 chest{Items:[{id:'dirt'}]}";
    assert_eq!(run(&mut game, line), placed());
    assert_eq!(run(&mut game, line), said("commands.setblock.failed", &[]));
    // The same block with other data.
    set(&mut game, "chest{Items:[{id:'stone'}]}");
    assert_eq!(slots(&mut game), [(0, "minecraft:stone", 1)]);
    set(&mut game, "stone");
    for block in ["chest", "vault", "trial_spawner", "spawner", "oak_sign"] {
        set(&mut game, block);
        let again = run(&mut game, &format!("setblock 2 -60 3 {block}{{}}"));
        assert_eq!(again, said("commands.setblock.failed", &[]), "{block}");
    }
}

#[test]
fn an_item_which_cannot_be_kept_refuses_the_line() {
    let mut game = flat();
    set(&mut game, "chest");
    let unread = unread_component();
    let lines = run(
        &mut game,
        &format!("setblock 2 -60 3 chest{{Items:[{{id:'stick',components:{{'{unread}':'a'}}}}]}}"),
    );
    assert!(
        lines.contains("The data of a block is not supported yet"),
        "{lines}"
    );
    assert_eq!(slots(&mut game), []);
    for components in [
        "{'minecraft:damage':'x'}",
        "{'minecraft:no_such':1}",
        "{'minecraft:damage':1,'minecraft:no_such':1}",
    ] {
        let block = format!("chest{{Items:[{{id:'stick',components:{components}}}]}}");
        let lines = run(&mut game, &format!("setblock 2 -60 3 {block}"));
        assert!(lines.contains("not supported yet"), "{lines}");
    }
    // A removal is kept.
    set(
        &mut game,
        "chest{Items:[{Slot:2b,id:'stick',components:{'!minecraft:max_stack_size':{}}}]}",
    );
    assert_eq!(slots(&mut game), [(2, "minecraft:stick", 1)]);
    has(
        &mut game,
        "{Items:[{Slot:2b,id:'minecraft:stick',count:1,\
         components:{'!minecraft:max_stack_size':{}}}]}",
    );
}

#[test]
fn what_is_not_read_is_refused_and_data_of_a_plain_block_forgotten() {
    let mut game = flat();
    for block in ["command_block", "conduit", "moving_piston"] {
        let lines = run(&mut game, &format!("setblock 2 -60 3 {block}{{a:1}}"));
        assert!(
            lines.contains("The data of a block is not supported yet"),
            "{lines}"
        );
    }
    set(&mut game, "stone{Items:[{id:'dirt'}]}");
    assert_eq!(game.chunks.block_entity(AT), None);
    // Sixty-four deep at most.
    let nested = |depth: usize| format!("chest{}{}{}", "{a:".repeat(depth), 1, "}".repeat(depth));
    set(&mut game, &nested(64));
    let lines = run(&mut game, &format!("setblock 2 -59 3 {}", nested(65)));
    assert!(!lines.contains("success"), "{lines}");
}

#[test]
fn a_loot_table_takes_the_place_of_the_items() {
    let mut game = flat();
    let table = "LootTable:'minecraft:chests/simple_dungeon'";
    set(
        &mut game,
        &format!("chest{{{table},LootTableSeed:5,Items:[{{id:'dirt'}}]}}"),
    );
    has(&mut game, &format!("{{{table},LootTableSeed:5L}}"));
    assert_eq!(entry(&mut game).get("Items"), None);
    assert!(game.chunks.container(AT).is_none());
    set(&mut game, &format!("barrel{{{table},LootTableSeed:0}}"));
    assert_eq!(entry(&mut game).get("LootTableSeed"), None);
    // A furnace takes none.
    set(
        &mut game,
        &format!("furnace{{{table},Items:[{{id:'dirt'}}]}}"),
    );
    assert_eq!(entry(&mut game).get("LootTable"), None);
    assert_eq!(slots(&mut game), [(0, "minecraft:dirt", 1)]);
}

#[test]
fn a_furnace_runs_on_what_was_written() {
    let mut game = flat();
    set(
        &mut game,
        "furnace{Items:[{Slot:0b,id:'raw_iron'},{Slot:1b,id:'coal'}],\
         cooking_time_spent:195,cooking_total_time:200,lit_time_remaining:100,\
         lit_total_time:1600,RecipesUsed:{'minecraft:iron_ingot_from_smelting_raw_iron':2}}",
    );
    has(
        &mut game,
        "{cooking_time_spent:195,lit_total_time:1600,speed_multiplier:1.0f,\
         RecipesUsed:{'minecraft:iron_ingot_from_smelting_raw_iron':2}}",
    );
    for _ in 0..6 {
        game.tick();
    }
    let held = slots(&mut game);
    assert!(held.contains(&(2, "minecraft:iron_ingot", 1)), "{held:?}");
}

#[test]
fn the_counters_of_the_other_containers_are_written() {
    let mut game = flat();
    set(
        &mut game,
        "brewing_stand{BrewTime:30,total_brew_time:200,Fuel:7,total_fuel:9}",
    );
    assert_eq!(game.chunks.container_data(AT), Some([30, 7, 200, 9]));
    set(&mut game, "hopper{TransferCooldown:40}");
    assert_eq!(game.chunks.hopper(AT).unwrap().cooldown, 40);
    set(&mut game, "hopper{Items:[{id:'dirt'}]}");
    has(&mut game, "{TransferCooldown:-1}");
    set(
        &mut game,
        "crafter{disabled_slots:[I;1,4],Items:[{Slot:4b,id:'dirt'}],\
         crafting_ticks_remaining:3,triggered:1}",
    );
    assert_eq!(game.chunks.disabled_slots(AT), 1 << 1);
    has(&mut game, "{crafting_ticks_remaining:3,triggered:1}");
    set(
        &mut game,
        "chiseled_bookshelf{Items:[{Slot:5b,id:'book'}],last_interacted_slot:5}",
    );
    has(
        &mut game,
        "{last_interacted_slot:5,Items:[{Slot:5b,id:'minecraft:book',count:1}]}",
    );
    set(&mut game, "comparator{OutputSignal:9}");
    has(&mut game, "{OutputSignal:9}");
    set(
        &mut game,
        "jukebox{RecordItem:{id:'music_disc_cat'},ticks_since_song_started:1}",
    );
    has(
        &mut game,
        "{RecordItem:{id:'minecraft:music_disc_cat',count:1}}",
    );
}

#[test]
fn a_campfire_and_a_shelf_hold_what_was_written() {
    let mut game = flat();
    set(
        &mut game,
        "campfire{Items:[{Slot:1b,id:'beef'}],CookingTimes:[I;0,598],\
         CookingTotalTimes:[I;0,600]}",
    );
    has(
        &mut game,
        "{CookingTimes:[I;0,598,0,0],CookingTotalTimes:[I;0,600,0,0]}",
    );
    for _ in 0..3 {
        game.tick();
    }
    has(&mut game, "{Items:[]}");
    assert!(!game.items().is_empty());
    set(
        &mut game,
        "oak_shelf{Items:[{Slot:2b,id:'dirt'}],align_items_to_bottom:true}",
    );
    has(
        &mut game,
        "{align_items_to_bottom:true,Items:[{Slot:2b,id:'minecraft:dirt',count:1}]}",
    );
}

#[test]
fn a_sign_says_what_was_written_and_its_watchers_are_told() {
    let (mut game, id) = world(GameType::Creative, &[]);
    set(&mut game, "oak_sign");
    game.tick();
    game.players.get_mut(&id).unwrap().out.clear();
    set(
        &mut game,
        "oak_sign{front_text:{messages:['a','b','c','d'],color:'red'},is_waxed:true,\
         allow_op_features:true}",
    );
    has(&mut game, "{is_waxed:true,allow_op_features:true}");
    has(
        &mut game,
        "{front_text:{messages:['a','b','c','d'],color:'red',has_glowing_text:false}}",
    );
    game.tick();
    let sent = game.players[&id].out.iter().filter(|out| {
        let Out::Packet(bytes) = out else {
            return false;
        };
        matches!(Packet::decode(bytes), Ok(Packet::BlockEntityData(_)))
    });
    assert_eq!(sent.count(), 1);
}

#[test]
fn a_spawner_runs_on_what_was_written() {
    let mut game = flat();
    set(
        &mut game,
        "spawner{SpawnData:{entity:{id:'zombie'}},Delay:7,SpawnCount:2}",
    );
    let held = |game: &Game| {
        let all = game.chunks.spawners();
        assert_eq!(all.len(), 1);
        (all[0].spawner.delay, all[0].spawner.count)
    };
    assert_eq!(held(&game), (7, 2));
    // What it was to make stays, what is not written goes back to its default.
    set(&mut game, "spawner{Delay:9}");
    assert_eq!(held(&game), (9, 4));
    has(&mut game, "{SpawnData:{entity:{id:'zombie'}}}");
}

#[test]
fn a_trial_spawner_and_a_vault_keep_their_configs() {
    let mut game = flat();
    set(
        &mut game,
        "trial_spawner{normal_config:'minecraft:trial_chamber/breeze/normal',\
         ominous_config:{total_mobs:3},required_player_range:128,target_cooldown_length:0,\
         total_mobs_spawned:2,cooldown_ends_at:50L}",
    );
    has(
        &mut game,
        "{normal_config:'minecraft:trial_chamber/breeze/normal',ominous_config:{total_mobs:3},\
         required_player_range:128,target_cooldown_length:0,total_mobs_spawned:2,\
         cooldown_ends_at:50L}",
    );
    set(
        &mut game,
        "trial_spawner{required_player_range:129,target_cooldown_length:-1}",
    );
    assert_eq!(entry(&mut game), compound("{}"));
    set(
        &mut game,
        "vault{config:{key_item:{id:'stick'}},server_data:{total_ejections_needed:4}}",
    );
    has(
        &mut game,
        "{config:{key_item:{id:'stick'}},server_data:{total_ejections_needed:4}}",
    );
    // What is not written again stays.
    set(&mut game, "vault{config:{activation_range:6.0d}}");
    has(&mut game, "{server_data:{total_ejections_needed:4}}");
    for bad in ["config:{key_item:", "server_data:{items_to_eject:["] {
        let close = if bad.starts_with("config") { "}" } else { "]}" };
        let item = format!("{{id:'stick',components:{{'{}':'a'}}}}", unread_component());
        let line = format!("setblock 2 -60 3 vault{{{bad}{item}{close}}}");
        assert!(
            run(&mut game, &line).contains("not supported yet"),
            "{line}"
        );
    }
}

#[test]
fn names_patterns_and_components_are_kept() {
    let mut game = flat();
    set(
        &mut game,
        "white_banner{CustomName:'B',patterns:[{pattern:'minecraft:cross',color:'red'}],\
         components:{'minecraft:custom_data':{a:1}}}",
    );
    has(
        &mut game,
        "{CustomName:'B',patterns:[{pattern:'minecraft:cross',color:'red'}],\
         components:{'minecraft:custom_data':{a:1}}}",
    );
    set(&mut game, "white_banner{patterns:[],components:{}}");
    assert_eq!(entry(&mut game), compound("{}"));
    for data in [
        "{components:{'minecraft:no_such':1}}",
        "{components:{'!minecraft:damage':{}}}",
        "{CustomName:{nothing:1}}",
    ] {
        let lines = run(&mut game, &format!("setblock 2 -60 3 white_banner{data}"));
        assert!(lines.contains("not supported yet"), "{lines}");
    }
    set(
        &mut game,
        "enchanting_table{CustomName:'E',patterns:[{pattern:'cross',color:'red'}]}",
    );
    assert_eq!(entry(&mut game), compound("{CustomName:'E'}"));
}

#[test]
fn a_fill_writes_the_data_in_each_block() {
    let mut game = flat();
    let lines = run(&mut game, "fill 2 -60 3 4 -60 3 chest{Items:[{id:'dirt'}]}");
    assert_eq!(lines, said("commands.fill.success", &["3"]));
    for x in 2..=4 {
        let held = game.chunks.container([x, -60, 3]).unwrap();
        assert_ne!(held[0], Slot::Empty, "{x}");
    }
    // Only those whose data changes are counted.
    run(&mut game, "setblock 3 -60 3 chest{}");
    let lines = run(&mut game, "fill 2 -60 3 4 -60 3 chest{Items:[{id:'dirt'}]}");
    assert_eq!(lines, said("commands.fill.success", &["1"]));
    assert_eq!(
        game.chunks.block_state(2, -60, 3).unwrap().block(),
        Block::CHEST
    );
}

#[test]
fn those_who_look_into_a_chest_still_do() {
    let mut game = flat();
    set(&mut game, "chest");
    *game.chunks.openers(AT).unwrap() = 1;
    set(&mut game, "chest{Items:[{id:'dirt'}]}");
    assert_eq!(game.chunks.openers(AT).map(|count| *count), Some(1));
}

/// How many block entities are read while `line` runs.
fn reads(game: &mut Game, line: &str) -> usize {
    READS.with(|reads| reads.set(0));
    run(game, line);
    READS.with(std::cell::Cell::get)
}

#[test]
fn a_fill_reads_its_data_once_for_all_its_blocks() {
    let mut game = flat();
    let fill = |of: &str| format!("fill 0 -60 0 3 -60 3 {of}");
    // Once for the line, once for the sixteen blocks.
    assert_eq!(reads(&mut game, &fill("chest{Items:[{id:'dirt'}]}")), 2);
    let last = game
        .chunks
        .synced_block_entity([3, -60, 3])
        .unwrap()
        .clone();
    assert_eq!(last.get("x"), Some(&Tag::Int(3)));
    assert_eq!(last.get("z"), Some(&Tag::Int(3)));
    // The same again: nothing is read of what is there.
    let line = fill("chest{Items:[{id:'dirt'}]}");
    assert_eq!(reads(&mut game, &line), 2);
    assert!(run(&mut game, &line).contains("No blocks were filled"));
    // Other data: what is there is read to be compared, block by block.
    assert_eq!(reads(&mut game, &fill("chest{Items:[{id:'stone'}]}")), 18);
    // A block which changes has nothing to compare.
    assert_eq!(reads(&mut game, &fill("barrel{Items:[{id:'stone'}]}")), 2);
    // A vault keeps its records: read for each.
    assert_eq!(reads(&mut game, &fill("vault{config:{}}")), 17);
}

#[test]
fn a_spawner_is_compared_with_what_it_runs_on() {
    let mut game = world(GameType::Creative, &[]).0;
    let id = *game.players.keys().next().unwrap();
    let line = "spawner{Delay:100,SpawnData:{entity:{id:'zombie'}}}";
    set(&mut game, line);
    for _ in 0..5 {
        game.tick();
    }
    assert!(game.players.contains_key(&id));
    // It has counted down since: the same data is a change again.
    set(&mut game, line);
}

#[test]
fn spawners_filled_without_a_creature_each_keep_their_own() {
    let mut game = flat();
    for (x, creature) in [(2, "zombie"), (3, "skeleton")] {
        let line =
            format!("setblock {x} -60 3 spawner{{SpawnData:{{entity:{{id:'{creature}'}}}}}}");
        run(&mut game, &line);
    }
    run(&mut game, "fill 2 -60 3 3 -60 3 spawner{Delay:100}");
    for (x, creature) in [(2, "zombie"), (3, "skeleton")] {
        let entry = game.chunks.synced_block_entity([x, -60, 3]).unwrap();
        let data = entry.get("SpawnData").cloned();
        let wanted = compound(&format!("{{a:{{entity:{{id:'{creature}'}}}}}}"));
        assert_eq!(data.as_ref(), wanted.get("a"), "{entry:?}");
        assert_eq!(entry.get("Delay"), Some(&Tag::Short(100)));
    }
}
