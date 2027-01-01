use blazerod_data::Block;
use blazerod_world::save::GameType;

use crate::game::Game;
use crate::game::movement::tests::{FLOOR, world};
use crate::mob::Mob;

/// A block three above the floor, and a cow at each of `east` blocks on it.
fn on_a_block(east: &[f64]) -> (Game, Vec<i32>) {
    let block = [5, FLOOR as i32 + 3, 0];
    let (mut game, _) = world(GameType::Creative, &[(block, Block::STONE)]);
    game.game_rules.values.spawn_mobs = false;
    for x in east {
        let line = format!("summon cow {x} {} 0.5", FLOOR + 4.0);
        game.run_console(&line, true);
    }
    let cows = game.mobs().iter().map(|cow| cow.id).collect();
    (game, cows)
}

fn lowest(game: &Game, cows: &[i32]) -> f64 {
    let y = |&id: &i32| game.mobs().get(id).map(|cow: &Mob| cow.position[1]);
    cows.iter().filter_map(y).fold(f64::MAX, f64::min)
}

#[test]
fn one_pushed_over_a_ledge_falls() {
    let (mut alone, cow) = on_a_block(&[6.3]);
    let (mut crowded, cows) = on_a_block(&[5.8, 6.3]);
    for _ in 0..30 {
        alone.tick();
        crowded.tick();
    }
    assert_eq!(lowest(&alone, &cow), FLOOR + 4.0);
    assert!(lowest(&crowded, &cows) < FLOOR + 3.0);
}

#[test]
fn the_rule_of_cramming_is_read_and_hurts() {
    for (rule, hurt) in [(2, true), (0, false)] {
        let (mut game, cows) = on_a_block(&[5.5, 5.5, 5.5]);
        game.run_console(&format!("gamerule max_entity_cramming {rule}"), true);
        let health = |game: &Game| -> f32 {
            let of = |&id: &i32| game.mobs().get(id).map_or(0.0, |cow: &Mob| cow.health);
            cows.iter().map(of).sum()
        };
        let before = health(&game);
        for _ in 0..20 {
            game.tick();
        }
        assert_eq!(health(&game) < before, hurt, "{rule}");
    }
}
