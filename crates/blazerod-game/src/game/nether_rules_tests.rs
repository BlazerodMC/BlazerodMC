//! What the dimensions other than the Overworld change in the blocks a player meets.

use std::collections::HashMap;

use blazerod_data::Block;
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::level::tests::load;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::place::tests::give;
use crate::game::window::tests::use_block;
use crate::game::{CommandRules, Game, Input};
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS, UPDATE_KNOWN_SHAPE};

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

const NETHER: &str = "minecraft:the_nether";

/// A player who has gone to the Nether by command, its chunk at the origin loaded.
fn in_the_nether() -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.set_command_rules(CommandRules {
        operators: HashMap::from([(1, 4)]),
        ..CommandRules::default()
    });
    assert!(game.open_dimension(NETHER));
    assert!(game.in_dimension(NETHER, load).is_some());
    let command = format!("execute in {NETHER} run tp @s 2.5 {Y} 2.5");
    game.input(id, Input::ChatCommand(command)).unwrap();
    game.tick();
    // Their client answers the move and says it has loaded what is around them.
    let moved = packets(&mut game, id)
        .into_iter()
        .find_map(|packet| match packet {
            Clientbound::PlayerPosition(moved) => Some(moved.teleport_id),
            _ => None,
        });
    let accept = Input::AcceptTeleport {
        id: moved.unwrap().0,
        position: [2.5, f64::from(Y), 2.5],
        rotation: [0.0; 2],
    };
    game.input(id, accept).unwrap();
    game.input(id, Input::Loaded).unwrap();
    packets(&mut game, id);
    (game, id)
}

/// A bed with somebody in it and claimed by a villager, used by a player of the Nether.
#[test]
fn in_the_nether_a_slept_in_and_claimed_bed_blows_up() {
    let (mut game, id) = in_the_nether();
    let head = [4, Y, 2];
    game.in_dimension(NETHER, |nether| {
        for (pos, part) in [([3, Y, 2], "foot"), (head, "head")] {
            let bed = Block::RED_BED.default_state();
            let bed = [("facing", "east"), ("part", part), ("occupied", "true")]
                .iter()
                .fold(bed, |bed, (name, value)| {
                    bed.with_property(name, value).unwrap()
                });
            nether
                .chunks
                .change_block(pos, bed, UPDATE_KNOWN_SHAPE | UPDATE_CLIENTS);
        }
        let taken = nether.chunks.take_point(head, 0, |_| true, |_, _| true);
        assert_eq!(taken, Some(head));
        packets(nether, id);
        use_block(nether, id, [3, Y, 2], false);
        assert_ne!(at(nether, head), Block::RED_BED);
        assert!(nether.chunks.point_at(head).is_none());
        let sent = packets(nether, id);
        assert!(sent.iter().any(|p| matches!(p, Clientbound::Explode(_))));
    })
    .unwrap();
}

/// Water poured by a player leaves smoke, and lava runs seven blocks.
#[test]
fn in_the_nether_water_smokes_away_and_lava_runs_far() {
    let (mut game, id) = in_the_nether();
    game.in_dimension(NETHER, |nether| {
        give(nether, id, 0, "minecraft:water_bucket", 1, Vec::new());
        let used = Input::UseItem {
            offhand: false,
            sequence: 1,
            rotation: [0.0, 60.0],
        };
        nether.input(id, used).unwrap();
        let sent = packets(nether, id);
        let smoke = sent
            .iter()
            .any(|packet| matches!(packet, Clientbound::LevelParticles(p) if p.count.0 == 8));
        assert!(smoke, "{sent:?}");
        let lava = Block::LAVA.default_state();
        nether.chunks.change_block([8, Y, 8], lava, UPDATE_ALL);
    })
    .unwrap();
    for _ in 0..200 {
        game.tick();
    }
    let far = game.in_dimension(NETHER, |nether| {
        [at(nether, [15, Y, 8]), at(nether, [8, Y, 1])]
    });
    assert_eq!(far, Some([Block::LAVA; 2]));
}
