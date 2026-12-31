//! Slimes: their size and what it makes of them, their hops, their blows and what a large one
//! leaves behind.

use blazerod_data::Item;

use super::*;
use crate::game::Input;
use crate::game::tests::{advance, game, join};
use crate::mob::SLIME;

/// A game with a loaded player in survival, where nothing appears by itself.
fn ready() -> (Game, i32) {
    let mut game = game();
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..80 {
        game.tick();
    }
    game.run_console("gamemode survival @a", true);
    (game, player)
}

/// A slime of the size written `size` in its data, `south` blocks from the player.
fn slime(game: &mut Game, player: i32, south: f64, size: i32) -> i32 {
    let [x, y, z] = game.players[&player].player.position;
    let z = z + south;
    game.run_console(&format!("summon slime {x} {y} {z} {{Size:{size}}}"), true);
    game.mobs().iter().last().unwrap().id
}

fn slimes(game: &Game) -> Vec<Mob> {
    let mobs = game.mobs().iter();
    let found = mobs.filter(|mob| mob.species.kind == SLIME.kind);
    found.cloned().collect()
}

#[test]
fn a_slime_is_as_large_as_its_size_says() {
    let (mut game, player) = ready();
    let id = slime(&mut game, player, 10.0, 3);
    let mob = game.mobs().get(id).unwrap();
    assert_eq!(mob.cube_size(), Some(4));
    assert_eq!((mob.health, mob.max_health()), (16.0, 16.0));
    assert_eq!(mob.attack_damage(), 4.0);
    assert!((mob.dimensions()[0] - 2.08).abs() < 1.0e-5);
    assert!(data(mob).iter().any(|field| field.0 == SIZE));
    let kept = mob.save();
    let read = Mob::load(1, &kept, 2).expect("a slime");
    assert_eq!((read.cube_size(), read.health), (Some(4), 16.0));
}

#[test]
fn a_new_slime_is_of_one_of_three_sizes() {
    let (mut game, _) = ready();
    let mut sizes: Vec<_> = (0..60)
        .map(|_| game.new_mob(&SLIME, [0.5, -60.0, 0.5]).cube_size().unwrap())
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    assert_eq!(sizes, [1, 2, 4]);
}

#[test]
fn a_slime_goes_by_hopping() {
    let (mut game, player) = ready();
    game.run_console("gamemode creative @a", true);
    let id = slime(&mut game, player, 8.0, 1);
    let from = game.mobs().get(id).unwrap().position;
    let (mut highest, mut farthest) = (from[1], 0.0_f64);
    for _ in 0..200 {
        game.tick();
        let [x, y, z] = game.mobs().get(id).unwrap().position;
        highest = highest.max(y);
        farthest = farthest.max((x - from[0]).hypot(z - from[2]));
    }
    assert!(highest > from[1] + 0.5, "{highest}");
    assert!(farthest > 1.0, "{farthest}");
}

#[test]
fn a_slime_against_a_player_hurts_them_unless_it_is_tiny() {
    for (size, hurts) in [(0, false), (1, true)] {
        let (mut game, player) = ready();
        slime(&mut game, player, 0.9, size);
        for _ in 0..20 {
            game.tick();
        }
        let health = game.players[&player].player.health;
        assert_eq!(health < 20.0, hurts, "size {size}: {health}");
    }
}

#[test]
fn a_large_slime_leaves_two_to_four_of_half_its_size() {
    let (mut game, player) = ready();
    game.run_console("gamemode creative @a", true);
    let id = slime(&mut game, player, 8.0, 3);
    game.kill_mob(id);
    for _ in 0..25 {
        game.tick();
    }
    let left = slimes(&game);
    assert!((2..=4).contains(&left.len()), "{}", left.len());
    for one in left {
        assert_eq!((one.cube_size(), one.health), (Some(2), 4.0));
    }
}

#[test]
fn the_tiny_ones_alone_drop_slime_balls_and_leave_nothing_behind() {
    let (mut game, player) = ready();
    game.run_console("gamemode creative @a", true);
    let dropped = |game: &Game| {
        let items = game.items().iter();
        items
            .filter(|item| item.stack.kind.item == Item::SLIME_BALL)
            .count()
    };
    let large = slime(&mut game, player, 8.0, 1);
    game.kill_mob(large);
    assert_eq!(dropped(&game), 0);
    for _ in 0..25 {
        game.tick();
    }
    for one in slimes(&game) {
        game.kill_mob(one.id);
    }
    for _ in 0..25 {
        game.tick();
    }
    assert!(slimes(&game).is_empty());
    // Nothing to two each: of twenty more, some.
    for _ in 0..20 {
        let tiny = slime(&mut game, player, 8.0, 0);
        game.kill_mob(tiny);
    }
    assert!(dropped(&game) > 0);
}
