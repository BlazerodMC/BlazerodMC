//! The nether is from 0 to 255: each of these would pass with the overworld's -64 to 319 for
//! the overworld and not for the nether.

use std::collections::HashMap;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{Block, Item};
use blazerod_world::ChunkPos;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::light::SectionLight;
use blazerod_world::save::GameType;
use blazerod_world::saved_chunk::{self, Dimension, SavedChunk};

use crate::collision::BlockView;
use crate::game::movement::View;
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

/// The nether has no light of the sky, read anywhere: loaded or not, it is block light alone.
#[test]
fn a_dimension_without_a_sky_has_no_light_of_it() {
    let (mut game, _) = nether();
    game.in_dimension(NETHER, |nether| {
        let far = 10_000;
        for [x, y, z] in [
            [8, 4, 8],
            [8, 200, 8],
            [far, 4, far],
            [8, 300, 8],
            [8, -1, 8],
        ] {
            assert_eq!(nether.chunks.sky_light(x, y, z), 0, "{x} {y} {z}");
            assert_eq!(nether.chunks.brightness(x, y, z), 0, "{x} {y} {z}");
        }
        let seen = View::new(&nether.chunks);
        assert!(!seen.sees_sky([8, 200, 8]) && !seen.sees_sky([far, 4, far]));
    })
    .unwrap();
    // The overworld is as it was: the full sky over its floor and where nothing is loaded.
    for [x, y, z] in [[0, -50, 0], [10_000, 4, 10_000]] {
        assert_eq!(game.chunks.sky_light(x, y, z), 15);
        assert_eq!(game.chunks.brightness(x, y, z), 15);
        assert!(View::new(&game.chunks).sees_sky([x, y, z]));
    }
    // The end has a sky, as its type says.
    assert!(!game.new_level(2).chunks.no_sky);
    assert!(game.new_level(1).chunks.no_sky);
}

/// A chunk of the nether as its file has it, without a `SkyLight` tag: read back, it has no
/// sky light either, and the light of its blocks.
#[test]
fn a_chunk_of_the_nether_read_from_its_file_has_no_sky() {
    let (mut game, _) = world(GameType::Survival, &[]);
    assert!(game.open_dimension(NETHER));
    game.in_dimension(NETHER, |nether| {
        let pos = ChunkPos { x: 0, z: 0 };
        let dimension = Dimension {
            min_y: 0,
            height: 256,
            sky_light: false,
            biomes: &WORLDGEN_BIOME.registry,
        };
        let biomes = WORLDGEN_BIOME.registry.entries.len() as u16;
        let layers = vec![Layer {
            height: 4,
            block: Block::STONE,
        }];
        let generator = FlatSettings { layers, biome: 0 }.generator(0, 256, biomes);
        let chunk = generator.generate(pos);
        nether.tickets.set_forced(pos, true);
        assert!(!nether.take_chunk_requests().is_empty());
        let mut light = generator.light(false);
        // A lit cell, kept with the chunk.
        let mut layer = [0; 2048];
        layer[0] = 12;
        light.block[1] = SectionLight::Data(layer.into());
        let mut saved = SavedChunk::new(chunk, light);
        saved.light_correct = true;
        let nbt = saved.write(&dimension);
        let read = saved_chunk::read(&nbt, pos, &dimension).unwrap();
        let light = Arc::new(read.saved_light().expect("light").clone());
        nether.chunk_loaded(pos, Ok(Arc::new(LoadedChunk::stored(read, light))));
        assert_eq!(nether.chunks.sky_light(0, 0, 0), 0);
        assert_eq!(nether.chunks.brightness(0, 0, 0), 12);
        assert_eq!(nether.chunks.brightness(1, 0, 0), 0);
    })
    .unwrap();
}

/// `cargo test --release -p blazerod-game --lib -- --ignored cost_of_the_light --nocapture`
#[test]
#[ignore = "benchmark"]
fn cost_of_the_light_of_a_position() {
    let (game, _) = world(GameType::Survival, &[]);
    // As it was read before a dimension could have no sky.
    let before = |x: i32, y: i32, z: i32| {
        let pos = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        let Some(chunk) = game.chunks.get(pos) else {
            return 15;
        };
        let Ok(section) = usize::try_from(((y - chunk.chunk.min_y()) >> 4) + 1) else {
            return 15;
        };
        let cell = (y & 15) << 8 | (z & 15) << 4 | (x & 15);
        chunk.light.brightness(section, cell as usize)
    };
    let read = |light: &dyn Fn(i32, i32, i32) -> u8| {
        let start = Instant::now();
        let mut sum = 0_u64;
        for i in 0..20_000_000_i32 {
            let at = black_box([i & 15, -60 + (i & 31), i >> 4 & 15]);
            sum += u64::from(light(at[0], at[1], at[2]));
        }
        (black_box(sum), start.elapsed().as_nanos() as f64 / 2e7)
    };
    for _ in 0..3 {
        let old = read(&before);
        let new = read(&|x, y, z| game.chunks.brightness(x, y, z));
        assert_eq!(old.0, new.0);
        println!("before {:.2} ns, after {:.2} ns", old.1, new.1);
    }
}
