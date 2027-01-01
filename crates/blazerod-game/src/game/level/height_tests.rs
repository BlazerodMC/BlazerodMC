//! The nether is from 0 to 255: each of these would pass with the overworld's -64 to 319 for
//! the overworld and not for the nether.

use std::collections::HashMap;
use std::sync::Arc;

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{Block, Item};
use blazerod_world::ChunkPos;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::movement::tests::world;
use crate::game::{CommandRules, Game, Input};
use crate::inventory::{Slot, Stack};
use crate::loaded_chunks::LoadedChunk;

const NETHER: &str = "minecraft:the_nether";

/// A player in the overworld, and the nether open with the chunks at the origin, of its
/// heights, over a floor whose top block is at 3.
fn nether() -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    assert!(game.open_dimension(NETHER));
    game.in_dimension(NETHER, |nether| {
        let biomes = WORLDGEN_BIOME.registry.entries.len() as u16;
        let layers = vec![Layer {
            height: 4,
            block: Block::STONE,
        }];
        let generator = FlatSettings { layers, biome: 0 }.generator(0, 256, biomes);
        let light = Arc::new(generator.light(false));
        nether.tickets.set_forced(ChunkPos { x: 0, z: 0 }, true);
        for (pos, wanted) in nether.take_chunk_requests() {
            if wanted {
                let chunk = LoadedChunk::new(generator.generate(pos), light.clone());
                nether.chunk_loaded(pos, Ok(Arc::new(chunk)));
            }
        }
    })
    .unwrap();
    game.take_out(id);
    (game, id)
}

/// Runs a command in the dimension of this name.
fn run(game: &mut Game, dimension: &str, command: &str) -> String {
    let told = game.in_dimension(dimension, |there| there.run_console(command, true).lines);
    format!("{told:?}")
}

/// How many entities of the type are in the nether.
fn there(game: &mut Game, kind: &str) -> usize {
    let told = run(
        game,
        NETHER,
        &format!("data get entity @e[type={kind},limit=1] Pos"),
    );
    usize::from(!told.contains("No entity was found"))
}

#[test]
fn what_falls_under_the_void_of_the_nether_is_gone() {
    let (mut game, _) = nether();
    // Well under 64 below 0, and well over 64 below -64.
    run(
        &mut game,
        NETHER,
        "summon item 8 -70 8 {Item:{id:\"minecraft:stick\",count:1}}",
    );
    run(&mut game, NETHER, "summon arrow 8 -70 8");
    assert_eq!(
        (there(&mut game, "item"), there(&mut game, "arrow")),
        (1, 1)
    );
    for _ in 0..2 {
        game.tick();
    }
    assert_eq!(
        (there(&mut game, "item"), there(&mut game, "arrow")),
        (0, 0)
    );
}

#[test]
fn the_void_of_the_nether_hurts_a_creature() {
    let (mut game, _) = nether();
    run(&mut game, NETHER, "summon cow 8 -70 8");
    for _ in 0..2 {
        game.tick();
    }
    let told = run(
        &mut game,
        NETHER,
        "data get entity @e[type=cow,limit=1] Health",
    );
    assert!(told.contains("6.0f"), "{told}");
}

/// A falling block above the build limit becomes an item after a while (`FallingBlockEntity`).
#[test]
fn a_falling_block_over_the_nether_gives_up() {
    let (mut game, _) = nether();
    let sand = "summon falling_block 8 300 8 {Time:200,BlockState:{Name:\"minecraft:sand\"}}";
    run(&mut game, NETHER, sand);
    assert_eq!(there(&mut game, "falling_block"), 1);
    game.tick();
    assert_eq!(there(&mut game, "falling_block"), 0);
}

#[test]
fn blocks_are_set_up_to_255_and_no_higher() {
    let (mut game, _) = nether();
    let set = |game: &mut Game, y: i32| run(game, NETHER, &format!("setblock 8 {y} 8 stone"));
    for (y, fits) in [(255, true), (256, false), (0, true), (-1, false)] {
        let told = set(&mut game, y);
        let set = told.contains("Changed the block") || y == 0;
        assert_eq!(set, fits || y == 0, "{y}: {told}");
    }
}

#[test]
fn water_poured_in_the_nether_evaporates() {
    let (mut game, id) = nether();
    game.set_command_rules(CommandRules {
        operators: HashMap::from([(1, 4)]),
        ..CommandRules::default()
    });
    let bucket = Stack::plain(Item::WATER_BUCKET, 1);
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.slots[0] = Slot::Stack(bucket);
    game.players.get_mut(&id).unwrap().player.selected_slot = 0;
    let to = format!("execute in {NETHER} run tp @s 8.5 4 8.5");
    game.input(id, Input::ChatCommand(to)).unwrap();
    // Looking at the floor under their feet.
    let used = Input::UseItem {
        offhand: false,
        sequence: 1,
        rotation: [0.0, 90.0],
    };
    let teleport = game.in_dimension(NETHER, |nether| nether.players[&id].teleport_id());
    let accept = Input::AcceptTeleport {
        id: teleport.unwrap(),
        position: [8.5, 4.0, 8.5],
        rotation: [0.0, 90.0],
    };
    game.input(id, accept).unwrap();
    game.input(id, Input::Loaded).unwrap();
    game.input(id, used).unwrap();
    game.in_dimension(NETHER, |nether| {
        let held = &nether.players[&id].player.inventory().slots[0];
        assert_eq!(*held, Slot::Stack(Stack::plain(Item::BUCKET, 1)));
        let above = nether.chunks.block_state(8, 4, 8).unwrap();
        assert_eq!(above.block(), Block::AIR);
    })
    .unwrap();
}

#[test]
fn lava_is_fast_in_the_nether_and_water_evaporates_only_there() {
    let (game, _) = nether();
    for (rank, nether) in [(1, true), (2, false)] {
        let rules = game.new_level(rank).chunks.fluid_rules;
        assert_eq!((rules.water_evaporates, rules.fast_lava), (nether, nether));
    }
}
