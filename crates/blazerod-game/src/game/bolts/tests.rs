use blazerod_data::{Block, EntityType};
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::{Difficulty, GameType};

use crate::bolt::Bolt;
use crate::collision::BlockView;
use crate::entities::Of;
use crate::game::Game;
use crate::game::movement::tests::{FLOOR, advance, packets, world};
use crate::mob::Mob;

fn bolts(game: &Game) -> usize {
    let bolts: Of<'_, Bolt> = game.entities.store.of();
    bolts.len()
}

fn fires(game: &Game, [x, y, z]: [i32; 3]) -> usize {
    let near = (x - 1..=x + 1).flat_map(|x| (z - 1..=z + 1).map(move |z| [x, z]));
    let near = near.flat_map(|[x, z]| (y - 1..=y + 1).map(move |y| [x, y, z]));
    near.filter(|&[x, y, z]| {
        let state = game.chunks.block_state(x, y, z);
        state.is_some_and(|state| state.block() == Block::FIRE)
    })
    .count()
}

/// A survival player at the origin, and a bolt summoned `away` blocks to the south.
fn struck(difficulty: Difficulty, away: f64) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    game.rules.difficulty = difficulty;
    game.players.get_mut(&id).unwrap().loading = 0;
    packets(&mut game, id);
    game.run_console(
        &format!("summon lightning_bolt 0.5 {FLOOR} {}", 0.5 + away),
        true,
    );
    assert_eq!(bolts(&game), 1);
    (game, id)
}

#[test]
fn a_bolt_is_seen_harms_those_around_and_goes() {
    let (mut game, id) = struck(Difficulty::Easy, 2.0);
    let at = game.players[&id].player.position;
    game.run_console(&format!("summon cow 1.5 {} 3.5", at[1]), true);
    let cow = game.mobs().iter().next().unwrap().id;
    let whole = game.mobs().get(cow).unwrap().health;
    let (mut seen, mut least) = (0, 20.0_f32);
    for _ in 0..80 {
        advance(&mut game, &[]);
        // It heals between the strikes, or does not.
        least = least.min(game.players[&id].player.health);
        seen += packets(&mut game, id)
            .into_iter()
            .filter(|packet| {
                matches!(packet, Clientbound::AddEntity(added)
                    if added.kind.0 == EntityType::LIGHTNING_BOLT)
            })
            .count();
    }
    assert_eq!((seen, bolts(&game)), (1, 0));
    // Five, and what it burns after that.
    assert!(least <= 15.0);
    assert!(
        game.mobs()
            .get(cow)
            .is_none_or(|cow| cow.health <= whole - 5.0)
    );
}

#[test]
fn a_bolt_far_off_harms_nobody_and_lights_no_fire_on_easy() {
    let (mut game, id) = struck(Difficulty::Easy, 8.0);
    for _ in 0..40 {
        advance(&mut game, &[]);
    }
    assert_eq!(game.players[&id].player.health, 20.0);
    // Easy has the fire of a new flash alone, at its spot.
    let at = [0, FLOOR as i32, 8];
    assert!(fires(&game, at) <= 1);
}

#[test]
fn a_bolt_lights_fires_on_normal_unless_the_rule_forbids() {
    for (radius, lit) in [(-1, true), (0, false)] {
        let (mut game, _) = struck(Difficulty::Normal, 8.0);
        game.set_fire_spread_radius(radius);
        advance(&mut game, &[]);
        let at = [0, FLOOR as i32, 8];
        assert_eq!(fires(&game, at) > 0, lit, "{radius}");
    }
}

/// `thunderHit`: a tick more of fire, and eight seconds for whom that brings to none.
#[test]
fn a_creature_struck_may_catch_fire() {
    let (mut game, id) = struck(Difficulty::Easy, 2.0);
    let at = game.players[&id].player.position;
    game.run_console(&format!("summon cow 1.5 {} 3.5", at[1]), true);
    let cow = game.mobs().iter().next().unwrap().id;
    game.entities.store.get_mut::<Mob>(cow).unwrap().fire = -1;
    advance(&mut game, &[]);
    let burns = game.mobs().get(cow).unwrap().fire;
    assert!(burns > 100, "{burns}");
}
