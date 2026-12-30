use std::sync::Arc;

use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_text::english_message;

use super::*;
use crate::game::Out;
use crate::game::commands::CommandRules;
use crate::game::movement::tests::world;
use crate::inventory::Slot;
use crate::world_change::UPDATE_ALL;
use blazerod_world::save::GameType;

/// The flat world of the tests has stone up to -61.
const Y: i32 = -60;

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

fn said(key: &str, args: &[&str]) -> Vec<String> {
    vec![format!("System chat: {}", english_message(key, args))]
}

fn placed(at: [i32; 3]) -> Vec<String> {
    let [x, y, z] = at.map(|c| c.to_string());
    said("commands.setblock.success", &[&x, &y, &z])
}

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).unwrap()
}

fn shown(state: BlockState) -> String {
    let properties: Vec<String> = state
        .properties()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    format!("{}[{}]", state.block().name(), properties.join(","))
}

/// What lies on the ground, by name with its count.
fn lying(game: &Game) -> Vec<(&'static str, i32)> {
    let items = game.items().iter();
    let mut all: Vec<_> = items
        .map(|item| (item.stack.kind.item.name(), item.stack.count))
        .collect();
    all.sort_unstable();
    all
}

fn flat() -> Game {
    world(GameType::Creative, &[]).0
}

/// A chest at `at` with two diamonds in it.
fn chest(game: &mut Game, at: [i32; 3], content: Option<Slot>) {
    game.chunks
        .change_block(at, Block::CHEST.default_state(), UPDATE_ALL);
    let mut slots = vec![Slot::Empty; 27];
    let diamond = Item::from_name("minecraft:diamond").unwrap();
    slots[0] = content.unwrap_or_else(|| Slot::Stack(crate::crafting::stack(diamond, 2, None)));
    assert!(game.chunks.set_container(at, &slots));
}

#[test]
fn a_block_is_written_where_it_was_asked_for() {
    let mut game = flat();
    let at = [2, Y, 3];
    assert_eq!(run(&mut game, "setblock 2 -60 3 stone"), placed(at));
    assert_eq!(state(&game, at), Block::STONE.default_state());
    // What is there already is not written again.
    assert_eq!(
        run(&mut game, "setblock 2 -60 3 stone"),
        said("commands.setblock.failed", &[])
    );
    let lines = run(&mut game, "setblock 2 -60 3 oak_log[axis=x] replace");
    assert_eq!(lines, placed(at));
    assert_eq!(shown(state(&game, at)), "minecraft:oak_log[axis=x]");
    assert_eq!(lying(&game), []);
    // Relative to the spawn point for the console, each coordinate floored.
    let spawn = game.rules.spawn.pos;
    run(&mut game, "setblock ~1.9 ~ ~-0.5 dirt");
    let there = [spawn[0] + 1, spawn[1], spawn[2] - 1];
    assert_eq!(state(&game, there), Block::DIRT.default_state());
}

#[test]
fn keep_writes_only_into_air() {
    let mut game = flat();
    assert_eq!(
        run(&mut game, "setblock 2 -61 3 dirt keep"),
        said("commands.setblock.failed", &[])
    );
    assert_eq!(state(&game, [2, Y - 1, 3]), Block::STONE.default_state());
    let lines = run(&mut game, "setblock 2 -60 3 dirt keep");
    assert_eq!(lines, placed([2, Y, 3]));
    assert_eq!(state(&game, [2, Y, 3]), Block::DIRT.default_state());
}

#[test]
fn a_place_out_of_reach_is_refused() {
    let mut game = flat();
    for (line, key) in [
        ("setblock 100000 -60 0 stone", "argument.pos.unloaded"),
        ("setblock 2147483647 -60 0 stone", "argument.pos.unloaded"),
        ("setblock ~3000000000 -60 0 stone", "argument.pos.unloaded"),
        ("setblock 0 320 0 stone", "argument.pos.outofworld"),
        ("setblock 0 -65 0 stone", "argument.pos.outofworld"),
    ] {
        assert_eq!(run(&mut game, line), said(key, &[]), "{line}");
    }
    assert_eq!(
        run(&mut game, "setblock 0 319 0 stone"),
        placed([0, 319, 0])
    );
    assert_eq!(run(&mut game, "setblock 0 -64 0 dirt"), placed([0, -64, 0]));
}

#[test]
fn a_player_needs_level_2_and_relative_places_are_theirs() {
    let (mut game, id) = world(GameType::Creative, &[]);
    let at = game.players[&id].player.position.map(|c| c.floor() as i32);
    game.input(
        id,
        crate::game::Input::ChatCommand("setblock ~ ~3 ~ stone".into()),
    )
    .unwrap();
    assert!(state(&game, [at[0], at[1] + 3, at[2]]).air());
    game.set_command_rules(CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
    game.input(
        id,
        crate::game::Input::ChatCommand("setblock ~ ~3 ~ stone".into()),
    )
    .unwrap();
    assert_eq!(
        state(&game, [at[0], at[1] + 3, at[2]]),
        Block::STONE.default_state()
    );
}

#[test]
fn a_block_takes_its_shape_from_those_around_and_keeps_what_was_given() {
    let mut game = flat();
    run(&mut game, "setblock 2 -60 3 oak_fence");
    run(&mut game, "setblock 3 -60 3 oak_fence");
    let fence = |game: &Game, x, property: &str| shown(state(game, [x, Y, 3])).contains(property);
    assert!(
        fence(&game, 3, "west=true"),
        "{}",
        shown(state(&game, [3, Y, 3]))
    );
    assert!(
        fence(&game, 2, "east=true"),
        "{}",
        shown(state(&game, [2, Y, 3]))
    );
    // What the line says stays, whatever the neighbours say.
    run(&mut game, "setblock 8 -60 3 oak_fence[north=true]");
    assert!(fence(&game, 8, "north=true"));
    // Strict: nothing is shaped, neither the block nor those around.
    run(&mut game, "setblock 5 -60 3 oak_fence");
    run(&mut game, "setblock 6 -60 3 oak_fence strict");
    assert!(fence(&game, 6, "west=false"));
    assert!(fence(&game, 5, "east=false"));
}

#[test]
fn a_write_tells_the_neighbours_unless_it_is_strict() {
    for (mode, lit) in [("", "lit=true"), (" strict", "lit=false")] {
        let mut game = flat();
        run(&mut game, "setblock 2 -60 3 redstone_lamp");
        run(&mut game, &format!("setblock 3 -60 3 redstone_block{mode}"));
        let lamp = shown(state(&game, [2, Y, 3]));
        assert!(lamp.contains(lit), "{mode}: {lamp}");
    }
}

#[test]
fn a_block_placed_beside_one_which_stays_as_it_is_reaches_for_it() {
    let mut game = flat();
    run(&mut game, "setblock 2 -60 3 stone");
    run(&mut game, "setblock 3 -60 3 oak_fence");
    let fence = shown(state(&game, [3, Y, 3]));
    assert!(fence.contains("west=true"), "{fence}");
}

#[test]
fn a_block_without_support_goes_with_its_drops_unless_the_write_is_strict() {
    for (mode, stays) in [("", false), (" strict", true)] {
        let mut game = flat();
        run(&mut game, "setblock 2 -60 3 stone");
        run(&mut game, "setblock 2 -59 3 torch");
        run(&mut game, &format!("setblock 2 -60 3 air{mode}"));
        game.tick();
        let torch = state(&game, [2, Y + 1, 3]).block() == Block::TORCH;
        assert_eq!(torch, stays, "{mode}");
        let drops: &[_] = match stays {
            true => &[],
            false => &[("minecraft:torch", 1)],
        };
        assert_eq!(lying(&game), drops, "{mode}");
    }
}

#[test]
fn a_strict_write_does_nothing_about_being_there() {
    for (mode, dry) in [("", true), (" strict", false)] {
        let mut game = flat();
        run(&mut game, "setblock 3 -60 3 water strict");
        run(&mut game, &format!("setblock 2 -60 3 sponge{mode}"));
        assert_eq!(state(&game, [3, Y, 3]).air(), dry, "{mode}");
        let wet = state(&game, [2, Y, 3]).block() == Block::WET_SPONGE;
        assert_eq!(wet, dry, "{mode}");
    }
}

#[test]
fn replace_loses_what_a_container_held_and_destroy_lets_it_out() {
    let mut game = flat();
    chest(&mut game, [2, Y, 3], None);
    run(&mut game, "setblock 2 -60 3 stone");
    game.tick();
    assert_eq!(lying(&game), []);

    chest(&mut game, [2, Y, 3], None);
    let lines = run(&mut game, "setblock 2 -60 3 stone destroy");
    assert_eq!(lines, placed([2, Y, 3]));
    // At once, not with what goes at the end of the tick.
    assert_eq!(
        lying(&game),
        [("minecraft:chest", 1), ("minecraft:diamond", 2)]
    );
    assert_eq!(state(&game, [2, Y, 3]), Block::STONE.default_state());
}

#[test]
fn destroy_rolls_the_loot_of_a_container_before_letting_it_out() {
    let mut game = flat();
    let at = [2, Y, 3];
    game.chunks
        .change_block(at, Block::CHEST.default_state(), UPDATE_ALL);
    let mut entity = game.chunks.block_entity(at).cloned().unwrap_or_default();
    let table = "minecraft:chests/simple_dungeon";
    entity.insert("LootTable", Tag::String(table.into()));
    game.chunks.fill_container(at, entity);
    let lines = run(&mut game, "setblock 2 -60 3 stone destroy");
    assert_eq!(lines, placed(at));
    assert_eq!(state(&game, at), Block::STONE.default_state());
    // The chest, and something of the dungeon's.
    assert!(lying(&game).len() > 1, "{:?}", lying(&game));
}

/// `BlockInput.place` keeps the state given when its neighbours would leave air.
#[test]
fn a_block_without_support_is_written_as_asked() {
    let mut game = flat();
    let at = [2, Y + 3, 3];
    assert_eq!(run(&mut game, "setblock 2 -57 3 torch"), placed(at));
    assert_eq!(state(&game, at).block(), Block::TORCH);
}

#[test]
fn destroy_keeps_what_cannot_be_read() {
    let mut game = flat();
    let unknown = Slot::Unreadable(Arc::new(Tag::Compound(Compound::new())));
    chest(&mut game, [2, Y, 3], Some(unknown));
    assert_eq!(
        run(&mut game, "setblock 2 -60 3 stone destroy"),
        said("commands.setblock.failed", &[])
    );
    assert_eq!(state(&game, [2, Y, 3]).block(), Block::CHEST);
    assert_eq!(lying(&game), []);
}

#[test]
fn destroy_shows_the_block_breaking_and_leaves_its_fluid() {
    let (mut game, id) = world(GameType::Creative, &[]);
    let at = game.players[&id].player.position.map(|c| c.floor() as i32);
    let [x, y, z] = [at[0] + 2, at[1], at[2]];
    let line = |block: &str| format!("setblock {x} {y} {z} {block}");
    run(&mut game, &line("stone"));
    game.tick();
    game.take_out(id);
    run(&mut game, &line("air destroy"));
    let out = game.take_out(id);
    let events: Vec<(i32, i32)> = out
        .iter()
        .filter_map(|out| {
            let Out::Packet(bytes) = out else {
                return None;
            };
            match Packet::decode(bytes) {
                Ok(Packet::LevelEvent(event)) => Some((event.event, event.data)),
                _ => None,
            }
        })
        .collect();
    let stone = i32::from(Block::STONE.default_state().id());
    assert_eq!(events, [(2001, stone)]);
    assert_eq!(lying(&game), [("minecraft:cobblestone", 1)]);
    assert!(state(&game, [x, y, z]).air());
    // Air where air is: nothing to destroy or to write, and no failure.
    let lines = run(&mut game, &line("air destroy"));
    assert_eq!(lines, placed([x, y, z]));
    // Water left behind by what held some: air is still to be written over it.
    run(&mut game, &line("oak_slab[waterlogged=true]"));
    run(&mut game, &line("air destroy"));
    assert!(state(&game, [x, y, z]).air());
    run(&mut game, &line("oak_slab[waterlogged=true]"));
    run(&mut game, &line("dirt destroy"));
    assert_eq!(state(&game, [x, y, z]), Block::DIRT.default_state());
}

#[test]
fn a_block_is_completed_by_the_tree() {
    let values = |line: &str| {
        let found = super::super::TREE.parse(line, 0, 2);
        found.suggestions(line.len()).values
    };
    assert_eq!(
        values("setblock 0 0 0 pale_oak_lo"),
        ["minecraft:pale_oak_log", "minecraft:stripped_pale_oak_log"]
    );
    // Numbers in the order of numbers.
    let layers = values("setblock 0 0 0 snow[layers=");
    assert_eq!(layers, ["1", "2", "3", "4", "5", "6", "7", "8"]);
    let power = values("setblock 0 0 0 redstone_wire[power=");
    assert_eq!(power[9..11], ["9".to_owned(), "10".to_owned()]);
}

#[test]
fn a_comparator_hears_of_a_composter_put_or_filled_behind_it() {
    let mut game = flat();
    let comparator = Block::COMPARATOR.default_state();
    let comparator = comparator.with_property("facing", "west").unwrap();
    let at = [2, Y, 3];
    game.chunks.change_block(at, comparator, UPDATE_ALL);
    let waits = |game: &Game| game.chunks.awaits_tick(at, Block::COMPARATOR);
    for (line, level) in [
        ("setblock 1 -60 3 composter[level=4]", 4),
        // The same block: only what it shows has changed.
        ("setblock 1 -60 3 composter[level=2]", 2),
    ] {
        run(&mut game, line);
        assert!(waits(&game), "{line}");
        for _ in 0..3 {
            game.tick();
        }
        assert_eq!(game.chunks.output_of(at), level, "{line}");
    }
}

#[test]
fn a_block_put_behind_a_conductor_reaches_the_comparator_through_it() {
    let mut game = flat();
    let comparator = Block::COMPARATOR.default_state();
    let comparator = comparator.with_property("facing", "west").unwrap();
    let at = [2, Y, 3];
    game.chunks.change_block(at, comparator, UPDATE_ALL);
    run(&mut game, "setblock 1 -60 3 stone");
    run(&mut game, "setblock 0 -60 3 composter[level=3]");
    for _ in 0..3 {
        game.tick();
    }
    assert_eq!(game.chunks.output_of(at), 3);
}
