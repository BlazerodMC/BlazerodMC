//! What each harm of the world leaves of a cow's health, as players see it.

use blazerod_data::Block;

use blazerod_protocol::play::Clientbound as Packet;

use crate::game::entity_files::EntityJob;
use crate::game::tests::{advance, game, join};
use crate::game::{Game, Out};
use crate::mob::Mob;
use crate::world_change::UPDATE_ALL;

/// A game with a player far enough not to pick anything up.
fn ready() -> (Game, i32) {
    let mut game = game();
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    for job in game.take_entity_jobs() {
        let EntityJob::Read { pos, request } = job else {
            panic!("{job:?}");
        };
        game.entities_read(pos, request, Vec::new());
    }
    (game, player)
}

/// A cow standing still in the cell 4 4, after `blocks` have been put at these heights in it.
/// What it has after `ticks` ticks, with what the player was sent.
fn left(blocks: &[(i32, Block)], data: &str, ticks: u32) -> (Mob, Vec<String>) {
    let (mut game, player) = ready();
    let [_, floor, _] = game.players[&player].player.position;
    let floor = floor.floor() as i32;
    for &(up, block) in blocks {
        let at = [4, floor + up, 4];
        assert!(
            game.chunks
                .change_block(at, block.default_state(), UPDATE_ALL)
        );
    }
    let command = format!("summon cow 4.5 {floor} 4.5 {{NoAI:1b{data}}}");
    game.take_out(player);
    game.run_console(&command, true);
    for _ in 0..ticks {
        game.tick();
    }
    let out = game.take_out(player);
    let packets = out.iter().filter_map(|out| match out {
        Out::Packet(body) => Some(format!("{:?}", Packet::decode(body).unwrap())),
        _ => None,
    });
    let packets = packets.collect();
    let mob = game.mobs().iter().next().unwrap().clone();
    (mob, packets)
}

fn health(blocks: &[(i32, Block)], data: &str, ticks: u32) -> f32 {
    left(blocks, data, ticks).0.health
}

#[test]
fn lava_takes_four_points() {
    assert_eq!(health(&[(0, Block::LAVA)], "", 1), 6.0);
}

#[test]
fn drowning_takes_two_points_and_shows_bubbles() {
    let pool = [(0, Block::WATER), (1, Block::WATER), (2, Block::WATER)];
    let (mob, packets) = left(&pool, ",Air:-19", 1);
    assert_eq!(mob.health, 8.0);
    assert!(
        packets.iter().any(|p| p.contains("event: 67")),
        "{packets:?}"
    );
}

#[test]
fn a_fire_block_takes_one_point_and_soul_fire_two() {
    assert_eq!(health(&[(0, Block::FIRE)], "", 1), 9.0);
    assert_eq!(health(&[(0, Block::SOUL_FIRE)], "", 1), 8.0);
}

#[test]
fn burning_and_a_wall_take_one_point() {
    assert_eq!(health(&[], ",Fire:20s", 1), 9.0);
    assert_eq!(health(&[(1, Block::STONE)], "", 1), 9.0);
}

/// The flag of the flames is bit 0 of the first field.
#[test]
fn a_burning_cow_shows_flames() {
    let flames = "(0, Byte(1))";
    let (_, packets) = left(&[], ",Fire:100s", 5);
    assert!(packets.iter().any(|p| p.contains(flames)), "{packets:?}");
    let (_, packets) = left(&[], "", 5);
    assert!(!packets.iter().any(|p| p.contains(flames)), "{packets:?}");
}

/// The sound of the fall, that of the block landed on, then the voice.
#[test]
fn a_fall_is_heard_with_the_block_landed_on() {
    let (mut game, player) = ready();
    let [_, floor, _] = game.players[&player].player.position;
    game.take_out(player);
    game.run_console(&format!("summon cow 4.5 {} 4.5", floor + 10.0), true);
    // Its idle voice, far from due, is not counted with the fall.
    let id = game.mobs().iter().next().unwrap().id;
    game.entities.store.get_mut::<Mob>(id).unwrap().ambient_time = -10_000;
    // Those of the tick it lands in, which are more than it says or walks at once.
    let landing = (0..40).map(|_| {
        game.tick();
        let out = game.take_out(player);
        let sounds = out.iter().filter(|out| match out {
            Out::Packet(body) => matches!(Packet::decode(body), Ok(Packet::Sound(_))),
            _ => false,
        });
        sounds.count()
    });
    assert_eq!(landing.into_iter().find(|&sounds| sounds > 1), Some(3));
}

/// Magma under the feet, a cactus or a lit campfire in the cell.
#[test]
fn the_blocks_which_hurt_a_player_hurt_a_creature() {
    for (block, under, left) in [
        (Block::MAGMA_BLOCK, -1, 9.0),
        (Block::CACTUS, 0, 9.0),
        (Block::CAMPFIRE, 0, 9.0),
        (Block::SOUL_CAMPFIRE, 0, 8.0),
        (Block::LAVA_CAULDRON, 0, 6.0),
        (Block::STONE_SLAB, -1, 10.0),
    ] {
        // It falls onto what is below it for a few ticks: one hit, which the next ticks spare.
        let (mut game, _) = ready();
        let [_, floor, _] = game.players[&1].player.position;
        let floor = floor.floor() as i32;
        let at = [4, floor + under, 4];
        game.chunks
            .change_block(at, block.default_state(), UPDATE_ALL);
        game.run_console(&format!("summon cow 4.5 {floor} 4.5"), true);
        let mut lowest = 10.0_f32;
        for _ in 0..8 {
            game.tick();
            let cow = game.mobs().iter().next().unwrap();
            lowest = lowest.min(cow.health);
        }
        assert_eq!(lowest, left, "{}", block.name());
    }
}

#[test]
fn an_unlit_campfire_and_a_young_bush_spare_a_creature() {
    let unlit = Block::CAMPFIRE
        .default_state()
        .with_property("lit", "false");
    let grown = Block::SWEET_BERRY_BUSH
        .default_state()
        .with_property("age", "2");
    for (state, moves, left) in [
        (unlit.unwrap(), true, 10.0),
        (Block::SWEET_BERRY_BUSH.default_state(), true, 10.0),
        (grown.unwrap(), false, 10.0),
        (grown.unwrap(), true, 9.0),
    ] {
        let (mut game, player) = ready();
        let [_, floor, _] = game.players[&player].player.position;
        let floor = floor.floor() as i32;
        game.chunks.change_block([4, floor, 4], state, UPDATE_ALL);
        let still = u8::from(!moves);
        let command = format!("summon cow 4.5 {floor} 4.5 {{NoAI:{still}b}}");
        game.run_console(&command, true);
        let id = game.mobs().iter().next().unwrap().id;
        for _ in 0..3 {
            if moves {
                let cow = game.entities.store.get_mut::<Mob>(id).unwrap();
                cow.velocity = [0.1, 0.0, 0.0];
            }
            game.tick();
        }
        let health = game.mobs().get(id).unwrap().health;
        assert_eq!(health, left, "{state:?} {moves}");
    }
}

/// What a cow has left after a drop of ten blocks, with `data`.
fn dropped(data: &str, command: Option<&str>) -> f32 {
    let (mut game, player) = ready();
    let [_, floor, _] = game.players[&player].player.position;
    game.run_console(&format!("summon cow 4.5 {} 4.5 {data}", floor + 10.0), true);
    if let Some(command) = command {
        game.run_console(command, true);
    }
    for _ in 0..40 {
        game.tick();
    }
    game.mobs().iter().next().unwrap().health
}

/// Three blocks are free and one point goes for each further one, unless its attributes or
/// Jump Boost say otherwise.
#[test]
fn a_fall_is_reckoned_by_the_attributes_of_the_creature() {
    assert_eq!(dropped("{}", None), 3.0);
    let with = |name: &str, base: u8| {
        let data = format!("{{attributes:[{{id:\"minecraft:{name}\",base:{base}d}}]}}");
        dropped(&data, None)
    };
    assert_eq!(with("safe_fall_distance", 20), 10.0);
    assert_eq!(with("safe_fall_distance", 8), 8.0);
    assert_eq!(with("fall_damage_multiplier", 0), 10.0);
    // Two blocks too far, at twice the price.
    let both = "{attributes:[{id:\"minecraft:safe_fall_distance\",base:8d},\
        {id:\"minecraft:fall_damage_multiplier\",base:2d}]}";
    assert_eq!(dropped(both, None), 6.0);
    let boost = "effect give @e[type=cow] minecraft:jump_boost 60 3";
    assert_eq!(dropped("{}", Some(boost)), 7.0);
}
