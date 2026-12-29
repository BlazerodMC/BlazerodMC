use std::sync::Arc;

use blazerod_data::{Block, BlockState};
use blazerod_world::ChunkPos;
use blazerod_world::light::SectionLight;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::world_of;

/// The first air above the stone of the flat world.
const Y: i32 = -60;

/// Ice or snow at `8,Y,8` with block light 14 all over its section, as the light thread would
/// give it back beside a lamp.
fn lit(block: Block) -> (Game, BlockState) {
    let state = block.default_state();
    let mut game = world_of(GameType::Creative, &[([8, Y, 8], state)]).0;
    game.set_random_tick_speed(0);
    let pos = ChunkPos { x: 0, z: 0 };
    let mut relit = (**game.chunks.get(pos).expect("loaded")).clone();
    Arc::make_mut(&mut relit.light).block[1] = SectionLight::Uniform(14);
    game.chunks.lit(pos, Ok(Arc::new(relit)), true, false);
    (game, state)
}

fn there(game: &Game) -> BlockState {
    game.chunks.block_state(8, Y, 8).expect("loaded")
}

#[test]
fn a_light_beside_melts_ice_into_water_and_snow_away() {
    let (mut game, ice) = lit(Block::ICE);
    assert_eq!(game.chunks.block_light(8, Y, 8), 14);
    game.random_tick([8, Y, 8], ice);
    assert_eq!(there(&game).block(), Block::WATER);
    let (mut game, snow) = lit(Block::SNOW);
    game.random_tick([8, Y, 8], snow);
    assert_eq!(there(&game).block(), Block::AIR);
}

#[test]
fn ice_melts_into_nothing_where_water_evaporates() {
    let (mut game, ice) = lit(Block::ICE);
    game.chunks.fluid_rules.water_evaporates = true;
    game.random_tick([8, Y, 8], ice);
    assert_eq!(there(&game).block(), Block::AIR);
}

/// The sky is not the light of a block: ice and snow stay in full day.
#[test]
fn the_sky_alone_melts_nothing() {
    for block in [Block::ICE, Block::SNOW] {
        let state = block.default_state();
        let mut game = world_of(GameType::Creative, &[([8, Y, 8], state)]).0;
        assert_eq!(game.chunks.brightness(8, Y, 8), 15);
        game.random_tick([8, Y, 8], state);
        assert_eq!(there(&game), state);
    }
}
