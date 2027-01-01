use std::sync::Arc;

use blazerod_data::Block;
use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_protocol::play::Clientbound;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::{Game, LEVELS};
use crate::loaded_chunks::LoadedChunk;

const Y: i32 = FLOOR as i32;
const NETHER: &str = "minecraft:the_nether";

/// A player of `mode` standing in a lit portal of the overworld, the Nether open.
fn standing(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    assert!(game.open_dimension(NETHER));
    for command in [
        format!("fill 1 {} 0 4 {} 0 obsidian", Y - 1, Y + 3),
        format!("fill 2 {Y} 0 3 {} 0 air", Y + 2),
        format!("setblock 2 {Y} 0 fire"),
    ] {
        game.run_console(&command, true);
    }
    game.players.get_mut(&id).unwrap().player.position = [3.0, FLOOR, 0.5];
    packets(&mut game, id);
    (game, id)
}

/// A tick, with what the server does for the chunks and the records asked.
fn serve(game: &mut Game) {
    game.tick();
    for search in game.take_portal_searches(8) {
        game.portals_read(search.request, Vec::new());
    }
    for name in LEVELS {
        game.in_dimension(name, |level| {
            let biomes = WORLDGEN_BIOME.registry.entries.len() as u16;
            let layers = vec![Layer {
                height: 4,
                block: Block::STONE,
            }];
            let generator = FlatSettings { layers, biome: 0 }.generator(-64, 384, biomes);
            let light = Arc::new(generator.light(true));
            for (pos, wanted) in level.take_chunk_requests() {
                if wanted {
                    let chunk = LoadedChunk::new(generator.generate(pos), light.clone());
                    level.chunk_loaded(pos, Ok(Arc::new(chunk)));
                }
            }
        });
    }
}

fn serve_for(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        serve(game);
    }
}

/// The dimension of the player, by its rank.
fn dimension(game: &Game, id: i32) -> usize {
    game.elsewhere(id).unwrap_or(game.dimension)
}

#[test]
fn a_player_goes_through_after_eighty_ticks_and_at_once_in_creative_mode() {
    let (mut game, id) = standing(GameType::Survival);
    serve_for(&mut game, 80);
    assert_eq!(dimension(&game, id), 0);
    serve_for(&mut game, 20);
    assert_eq!(dimension(&game, id), 1);
    let (mut game, id) = standing(GameType::Creative);
    serve_for(&mut game, 20);
    assert_eq!(dimension(&game, id), 1);
}

#[test]
fn they_arrive_in_a_portal_keep_their_motion_and_hear_it_and_do_not_bounce() {
    let (mut game, id) = standing(GameType::Creative);
    serve_for(&mut game, 20);
    let sent = packets(&mut game, id);
    let turned = sent
        .iter()
        .any(|packet| matches!(packet, Clientbound::PlayerPosition(p) if p.relatives.0 == 0x1F8));
    assert!(turned);
    assert!(
        sent.iter().any(|packet| {
            matches!(packet, Clientbound::LevelEvent(event) if event.event == 1032)
        })
    );
    // Standing where they came out, they stay.
    serve_for(&mut game, 100);
    assert_eq!(dimension(&game, id), 1);
    let inside = game.in_dimension(NETHER, |nether| {
        let [x, y, z] = nether.players[&id]
            .player
            .position
            .map(|c| c.floor() as i32);
        let state = nether.chunks.block_state(x, y, z).unwrap();
        (state.block(), nether.players[&id].player.portal_cooldown)
    });
    assert_eq!(inside, Some((Block::NETHER_PORTAL, 10)));
}

#[test]
fn walking_out_gives_the_crossing_up_and_the_time_runs_back() {
    let (mut game, id) = standing(GameType::Survival);
    serve_for(&mut game, 60);
    game.players.get_mut(&id).unwrap().player.position = [3.0, FLOOR, 4.5];
    serve_for(&mut game, 10);
    game.players.get_mut(&id).unwrap().player.position = [3.0, FLOOR, 0.5];
    // 60 less 40: 60 more are needed.
    serve_for(&mut game, 55);
    assert_eq!(dimension(&game, id), 0);
    serve_for(&mut game, 20);
    assert_eq!(dimension(&game, id), 1);
}

#[test]
fn a_portal_does_nothing_where_the_rule_or_the_server_keeps_the_nether_shut() {
    let (mut game, id) = standing(GameType::Creative);
    game.run_console("gamerule allow_entering_nether_using_portals false", true);
    packets(&mut game, id);
    serve_for(&mut game, 100);
    assert_eq!(dimension(&game, id), 0);
    // Nothing is said, once or again.
    let said = packets(&mut game, id)
        .iter()
        .any(|packet| matches!(packet, Clientbound::SystemChat(_)));
    assert!(!said);
    let (mut game, id) = standing(GameType::Creative);
    game.others.clear();
    serve_for(&mut game, 100);
    assert_eq!(dimension(&game, id), 0);
}

#[test]
fn the_delay_is_that_of_the_game_rule() {
    let (mut game, id) = standing(GameType::Survival);
    game.run_console("gamerule players_nether_portal_default_delay 5", true);
    serve_for(&mut game, 20);
    assert_eq!(dimension(&game, id), 1);
}
