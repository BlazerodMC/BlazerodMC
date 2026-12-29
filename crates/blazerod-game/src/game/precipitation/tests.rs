use std::sync::Arc;

use blazerod_data::{Block, BlockState, properties};
use blazerod_world::ChunkPos;
use blazerod_world::light::SectionLight;

use crate::collision::BlockView;
use crate::game::Game;
use crate::game::weather::tests::{land, pour};
use crate::world_change::UPDATE_ALL;

/// The column of the tests: the floor is at `TOP - 1`.
const TOP: i32 = -60;

fn set(game: &mut Game, pos: [i32; 3], state: BlockState) {
    assert!(game.chunks.change_block(pos, state, UPDATE_ALL));
}

fn get(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).expect("loaded")
}

fn snow(layers: u8) -> BlockState {
    let snow = Block::SNOW.default_state();
    snow.set(properties::LAYERS, layers).expect("layers")
}

#[test]
fn water_freezes_where_it_is_cold_unless_water_is_all_around() {
    let water = Block::WATER.default_state();
    for (biome, frozen) in [
        ("minecraft:snowy_plains", true),
        ("minecraft:plains", false),
    ] {
        let (mut game, _) = land(biome, false);
        set(&mut game, [3, TOP, 3], water);
        game.precipitate(3, 3);
        let found = get(&game, [3, TOP, 3]).block();
        assert_eq!(found == Block::ICE, frozen, "{biome}");
    }
    let (mut game, _) = land("minecraft:snowy_plains", false);
    for [x, z] in [[3, 3], [2, 3], [4, 3], [3, 2], [3, 4]] {
        set(&mut game, [x, TOP, z], water);
    }
    game.precipitate(3, 3);
    assert_eq!(get(&game, [3, TOP, 3]), water);
    // The edge of the same pool freezes.
    game.precipitate(2, 3);
    assert_eq!(get(&game, [2, TOP, 3]).block(), Block::ICE);
    // Flowing water does not.
    let flowing = water.set(properties::LEVEL, 2).expect("level");
    set(&mut game, [9, TOP, 9], flowing);
    game.precipitate(9, 9);
    assert_eq!(get(&game, [9, TOP, 9]), flowing);
}

#[test]
fn snow_falls_and_piles_up_to_the_height_of_the_game_rule() {
    let (mut game, _) = land("minecraft:snowy_plains", false);
    game.precipitate(3, 3);
    assert!(get(&game, [3, TOP, 3]).air(), "no snow without weather");
    pour(&mut game);
    game.precipitate(3, 3);
    assert_eq!(get(&game, [3, TOP, 3]), snow(1));
    game.precipitate(3, 3);
    assert_eq!(get(&game, [3, TOP, 3]), snow(1), "1 layer by default");
    game.set_max_snow_height(3);
    for _ in 0..5 {
        game.precipitate(3, 3);
    }
    assert_eq!(get(&game, [3, TOP, 3]), snow(3));
    game.set_max_snow_height(0);
    game.precipitate(5, 5);
    assert!(get(&game, [5, TOP, 5]).air());
}

#[test]
fn snow_stays_only_on_what_can_hold_it() {
    let (mut game, _) = land("minecraft:snowy_plains", false);
    pour(&mut game);
    let below = [3, TOP, 3];
    for (block, holds) in [
        (Block::STONE, true),
        (Block::SOUL_SAND, true),
        (Block::ICE, false),
        (Block::OAK_FENCE, false),
    ] {
        let above = [3, TOP + 1, 3];
        game.chunks
            .change_block(above, Block::AIR.default_state(), UPDATE_ALL);
        set(&mut game, below, block.default_state());
        game.precipitate(3, 3);
        assert_eq!(get(&game, above).block() == Block::SNOW, holds, "{block:?}");
    }
    // It goes with what held it.
    set(&mut game, below, Block::STONE.default_state());
    game.precipitate(3, 3);
    set(&mut game, below, Block::AIR.default_state());
    assert!(get(&game, [3, TOP + 1, 3]).air());
}

#[test]
fn cauldrons_fill_with_what_falls() {
    for (biome, full, other) in [
        (
            "minecraft:plains",
            Block::WATER_CAULDRON,
            Block::POWDER_SNOW_CAULDRON,
        ),
        (
            "minecraft:snowy_plains",
            Block::POWDER_SNOW_CAULDRON,
            Block::WATER_CAULDRON,
        ),
    ] {
        let (mut game, _) = land(biome, false);
        set(&mut game, [3, TOP, 3], Block::CAULDRON.default_state());
        set(&mut game, [5, TOP, 5], other.default_state());
        pour(&mut game);
        let level = |game: &Game, at| get(game, at).get(properties::LEVEL);
        let mut levels = Vec::new();
        for _ in 0..500 {
            game.precipitate(3, 3);
            game.precipitate(5, 5);
            levels.push(level(&game, [3, TOP, 3]));
        }
        levels.dedup();
        assert_eq!(levels, [None, Some(1), Some(2), Some(3)], "{biome}");
        assert_eq!(get(&game, [3, TOP, 3]).block(), full, "{biome}");
        // One of the other kind takes none.
        assert_eq!(get(&game, [5, TOP, 5]), other.default_state(), "{biome}");
    }
}

/// `tickChunk`: the columns are drawn as many times as the tick speed says.
#[test]
fn a_ticking_chunk_is_covered_by_the_snow() {
    let (mut game, _) = land("minecraft:snowy_plains", false);
    pour(&mut game);
    let covered = |game: &Game| {
        let columns = (0..256).filter(|i| get(game, [i % 16, TOP, i / 16]).block() == Block::SNOW);
        columns.count()
    };
    game.set_random_tick_speed(0);
    game.tick_random();
    assert_eq!(covered(&game), 0);
    game.set_random_tick_speed(3);
    for _ in 0..4000 {
        game.tick_random();
    }
    // 250 hits on 256 columns, on average: most are covered.
    assert!(covered(&game) > 100, "{}", covered(&game));
}

#[test]
fn the_ground_under_snow_turns_snowy_and_back() {
    let (mut game, _) = land("minecraft:snowy_plains", false);
    pour(&mut game);
    let (ground, over) = ([3, TOP, 3], [3, TOP + 1, 3]);
    let air = Block::AIR.default_state();
    for block in [Block::GRASS_BLOCK, Block::PODZOL, Block::MYCELIUM] {
        let snowy = |game: &Game| get(game, ground).get(properties::SNOWY);
        game.chunks.change_block(over, air, UPDATE_ALL);
        set(&mut game, ground, block.default_state());
        game.precipitate(3, 3);
        assert_eq!(get(&game, over), snow(1), "{block:?}");
        assert_eq!(snowy(&game), Some(true), "{block:?}");
        set(&mut game, over, air);
        assert_eq!(snowy(&game), Some(false), "{block:?}");
        set(&mut game, over, Block::SNOW_BLOCK.default_state());
        assert_eq!(snowy(&game), Some(true), "{block:?}");
    }
}

/// `Biome.shouldFreeze` and `shouldSnow`: a block light of 10 keeps both away.
#[test]
fn a_light_beside_keeps_water_water_and_the_snow_away() {
    for (light, cold) in [(9, true), (10, false)] {
        let (mut game, _) = land("minecraft:snowy_plains", false);
        pour(&mut game);
        let water = Block::WATER.default_state();
        set(&mut game, [3, TOP, 3], water);
        let pos = ChunkPos { x: 0, z: 0 };
        let mut relit = (**game.chunks.get(pos).expect("loaded")).clone();
        Arc::make_mut(&mut relit.light).block[1] = SectionLight::Uniform(light);
        game.chunks.lit(pos, Ok(Arc::new(relit)), true, false);
        game.precipitate(3, 3);
        game.precipitate(5, 5);
        let frozen = get(&game, [3, TOP, 3]).block() == Block::ICE;
        let snowed = get(&game, [5, TOP, 5]).block() == Block::SNOW;
        assert_eq!((frozen, snowed), (cold, cold), "{light}");
    }
}
