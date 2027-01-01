//! Magma cubes: what sets them apart from slimes.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, Item};

use super::husk_tests::{beside, ready, run, set, summon};
use super::*;
use crate::mob::{MAGMA_CUBE, ZOMBIE};

fn only(game: &Game, id: i32) -> Mob {
    game.mobs().get(id).unwrap().clone()
}

#[test]
fn a_magma_cube_is_armoured_by_its_size_and_saved_with_it() {
    let (mut game, player) = ready("midnight", "spectator");
    let there = beside(&game, player, 0, 6);
    let id = summon(&mut game, "magma_cube", there, "{Size:3}");
    let mob = only(&game, id);
    assert_eq!(mob.cube_size(), Some(4));
    assert_eq!((mob.health, mob.attack_damage()), (16.0, 4.0));
    assert_eq!(mob.value("minecraft:armor", 0.0, [0.0, 30.0]), 12.0);
    let read = Mob::load(1, &mob.save(), 2).expect("a magma cube");
    assert_eq!((read.cube_size(), read.health), (Some(4), 16.0));
}

#[test]
fn neither_fire_nor_lava_nor_a_fall_hurts_it() {
    let (mut game, player) = ready("midnight", "spectator");
    let there = beside(&game, player, 0, 6);
    set(&mut game, there, Block::LAVA);
    let high = [there[0], there[1] + 20, there[2]];
    let id = summon(
        &mut game,
        "magma_cube",
        high,
        "{Size:1,PersistenceRequired:1b}",
    );
    for _ in 0..80 {
        game.tick();
        let mob = only(&game, id);
        assert_eq!(
            (mob.health, mob.fire.max(0)),
            (4.0, 0),
            "{:?}",
            mob.position
        );
    }
    let fire = DAMAGE_TYPE.registry.id("minecraft:in_fire").unwrap();
    assert!(!game.hurt_mob(id, fire, 1.0, None));
}

/// Its blow is two more than its size, and even the smallest has one.
#[test]
fn a_tiny_magma_cube_hurts_by_two_more_than_its_size() {
    let (mut game, player) = ready("midnight", "survival");
    run(&mut game, "difficulty normal");
    let there = beside(&game, player, 0, 0);
    summon(&mut game, "magma_cube", there, "{Size:0}");
    for _ in 0..5 {
        game.tick();
    }
    let health = game.players[&player].player.health;
    assert_eq!(health, 17.0);
}

/// The highest it rises in 200 ticks, and the ticks on the ground between its first hops.
fn hops(kind: &str) -> (f64, u32) {
    let (mut game, player) = ready("midnight", "creative");
    let there = beside(&game, player, 0, 8);
    let id = summon(&mut game, kind, there, "{Size:3,PersistenceRequired:1b}");
    let floor = f64::from(there[1]);
    let (mut high, mut down, mut rests) = (0.0_f64, 0, Vec::new());
    for _ in 0..600 {
        game.tick();
        let mob = only(&game, id);
        high = high.max(mob.position[1] - floor);
        if mob.on_ground {
            down += 1;
        } else if down > 0 {
            rests.push(std::mem::take(&mut down));
        }
    }
    rests.remove(0);
    (high, rests.into_iter().min().unwrap())
}

/// A hop of size 4 leaves the ground at 0.42 and 0.4 more, and the rests are four times a
/// slime's.
#[test]
fn it_leaps_higher_than_a_slime_and_less_often() {
    let (slime, magma) = (hops("slime"), hops("magma_cube"));
    assert!(magma.0 > slime.0 + 1.5, "{magma:?} {slime:?}");
    // The hop is asked for every other tick: 80 and up against 20 and up.
    assert!(magma.1 >= 80 && slime.1 < 80, "{magma:?} {slime:?}");
}

#[test]
fn it_splits_and_only_the_larger_ones_drop_cream() {
    let (mut game, player) = ready("midnight", "creative");
    // The small ones all stand in one place: none is to die of the crowd before the count.
    run(&mut game, "gamerule max_entity_cramming 0");
    let there = beside(&game, player, 0, 8);
    let cream = |game: &Game| {
        let items = game.items().iter();
        items
            .filter(|item| item.stack.kind.item == Item::MAGMA_CREAM)
            .count()
    };
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    for _ in 0..10 {
        let id = summon(&mut game, "magma_cube", there, "{Size:0}");
        game.hurt_mob(id, kind, 100.0, Some(player));
    }
    assert_eq!(cream(&game), 0);
    // A quarter of the larger ones leave one.
    for _ in 0..40 {
        let id = summon(&mut game, "magma_cube", there, "{Size:1}");
        game.hurt_mob(id, kind, 100.0, Some(player));
    }
    assert!(cream(&game) > 0);
    for _ in 0..25 {
        game.tick();
    }
    let left = game.mobs().iter().filter(|mob| !mob.dead());
    let sizes: Vec<_> = left
        .map(|mob| (mob.species.kind, mob.cube_size()))
        .collect();
    assert!(sizes.len() >= 80);
    let small = (MAGMA_CUBE.kind, Some(1));
    assert!(sizes.iter().all(|&one| one == small), "{sizes:?}");
}

#[test]
fn it_appears_by_any_light_where_there_is_room() {
    let (mut game, player) = ready("noon", "spectator");
    let at = beside(&game, player, 0, 12);
    assert!(game.rule_holds(&MAGMA_CUBE, at));
    assert!(!game.hemmed(&MAGMA_CUBE, [f64::from(at[0]) + 0.5, f64::from(at[1]), 0.5]));
    set(&mut game, [at[0] + 1, at[1], at[2]], Block::STONE);
    let middle = at.map(f64::from);
    assert!(game.hemmed(&MAGMA_CUBE, [middle[0] + 0.5, middle[1], middle[2] + 0.5]));
}

/// Even the smallest is hurried when it chases: a third of the rest.
#[test]
fn the_smallest_chases_as_hastily_as_the_others() {
    let (mut game, player) = ready("midnight", "survival");
    run(&mut game, "effect give @a minecraft:resistance infinite 4");
    let there = beside(&game, player, 0, 12);
    let id = summon(
        &mut game,
        "magma_cube",
        there,
        "{Size:0,PersistenceRequired:1b}",
    );
    let (mut down, mut shortest) = (0, u32::MAX);
    let mut hops = 0;
    for _ in 0..600 {
        game.tick();
        if only(&game, id).on_ground {
            down += 1;
        } else if down > 0 {
            hops += 1;
            // The first may have been drawn before it saw anybody.
            if hops > 2 {
                shortest = shortest.min(down);
            }
            down = 0;
        }
    }
    // Unhurried, no rest is under 80 ticks.
    assert!(shortest < 80, "{shortest}");
}

#[test]
fn a_magma_block_takes_it_and_not_a_zombie() {
    let (mut game, player) = ready("midnight", "spectator");
    let at = beside(&game, player, 0, 12);
    set(&mut game, [at[0], at[1] - 1, at[2]], Block::MAGMA_BLOCK);
    assert!(game.on_ground(&MAGMA_CUBE, at));
    assert!(!game.on_ground(&ZOMBIE, at));
}
