//! What the dimensions other than the Overworld change in the blocks a player meets.

use blazerod_data::Block;
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::window::tests::use_block;

const Y: i32 = FLOOR as i32;

fn run(game: &mut Game, command: &str) {
    game.run_console(command, true);
}

fn at(game: &Game, [x, y, z]: [i32; 3]) -> Block {
    game.chunks.block_state(x, y, z).unwrap().block()
}

#[test]
fn water_evaporates_and_lava_is_fast_in_the_nether_alone() {
    let (mut game, _) = world(GameType::Creative, &[]);
    for (name, nether) in [("minecraft:the_nether", true), ("minecraft:the_end", false)] {
        assert!(game.open_dimension(name));
        let rules = game.in_dimension(name, |there| {
            let rules = there.chunks.fluid_rules;
            (rules.fast_lava, rules.water_evaporates)
        });
        assert_eq!(rules, Some((nether, nether)), "{name}");
    }
    assert!(!game.chunks.fluid_rules.fast_lava);
}

/// A bed with its head at `[3, Y, 0]`, clicked in the dimension of rank `dimension`.
fn slept_in(bed: &str, dimension: usize) -> (Game, i32) {
    let (mut game, id) = world(GameType::Creative, &[]);
    run(
        &mut game,
        &format!("setblock 2 {Y} 0 {bed}[facing=east,part=foot]"),
    );
    run(
        &mut game,
        &format!("setblock 3 {Y} 0 {bed}[facing=east,part=head]"),
    );
    packets(&mut game, id);
    game.dimension = dimension;
    use_block(&mut game, id, [2, Y, 0], false);
    (game, id)
}

#[test]
fn a_bed_blows_up_in_the_nether_and_in_the_end() {
    for dimension in [1, 2] {
        let (mut game, id) = slept_in("red_bed", dimension);
        for x in [2, 3] {
            assert_ne!(at(&game, [x, Y, 0]), Block::RED_BED);
        }
        let sent = packets(&mut game, id);
        assert!(sent.iter().any(|p| matches!(p, Clientbound::Explode(_))));
        assert!(game.players[&id].player.respawn.is_none());
    }
    let (mut game, id) = slept_in("red_bed", 0);
    assert_eq!(at(&game, [2, Y, 0]), Block::RED_BED);
    let sent = packets(&mut game, id);
    assert!(!sent.iter().any(|p| matches!(p, Clientbound::Explode(_))));
}

#[test]
fn a_straw_bed_only_falls_apart_there() {
    let (mut game, id) = slept_in("straw_bed", 1);
    for x in [2, 3] {
        assert_eq!(at(&game, [x, Y, 0]), Block::AIR, "{x}");
    }
    let sent = packets(&mut game, id);
    assert!(!sent.iter().any(|p| matches!(p, Clientbound::Explode(_))));
    // The floor is whole.
    assert_ne!(at(&game, [2, Y - 1, 0]), Block::AIR);
}

#[test]
fn fire_stays_on_netherrack_everywhere_and_on_bedrock_in_the_end_alone() {
    for (floor, end, stays) in [
        ("netherrack", false, true),
        ("bedrock", false, false),
        ("bedrock", true, true),
    ] {
        let (mut game, _) = world(GameType::Creative, &[]);
        game.chunks.no_portals = end;
        run(&mut game, &format!("setblock 3 {} 3 {floor}", Y - 1));
        assert!(game.set_fire([3, Y, 3]));
        for _ in 0..3000 {
            game.tick();
        }
        let there = at(&game, [3, Y, 3]) == Block::FIRE;
        assert_eq!(there, stays, "{floor} {end}");
    }
}
