//! Witches: the potion thrown for each state of the target, the one drunk and what it costs,
//! and what magic does to one.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{EntityType, MobEffect};

use super::*;
use crate::effect::Instance;
use crate::game::Input;
use crate::game::tests::{advance, game, join};
use crate::mob::WITCH;

/// A game at midnight with a loaded player in survival.
fn ready() -> (Game, i32) {
    let mut game = game();
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..80 {
        game.tick();
    }
    game.run_console("time set midnight", true);
    game.run_console("gamemode survival @a", true);
    game.game_rules.values.spawn_mobs = false;
    (game, player)
}

fn witch(game: &mut Game, player: i32, south: f64) -> i32 {
    let [x, y, z] = game.players[&player].player.position;
    game.run_console(&format!("summon witch {x} {y} {}", z + south), true);
    game.mobs().iter().last().unwrap().id
}

fn mob(game: &Game, id: i32) -> Mob {
    game.mobs().get(id).unwrap().clone()
}

/// The splash potion in flight, by name.
fn flask(game: &Game) -> Option<String> {
    let flask = game
        .thrown()
        .iter()
        .find(|thrown| thrown.kind == EntityType::SPLASH_POTION)?;
    let contents = crate::game::potions::potion_contents(&flask.stack);
    let names = [
        "minecraft:slowness",
        "minecraft:poison",
        "minecraft:weakness",
        "minecraft:harming",
    ];
    let potion = contents.potion.expect("a potion");
    let name = names
        .into_iter()
        .find(|name| blazerod_data::Potion::from_name(name) == Some(potion));
    Some(name.expect("one of the four").to_owned())
}

/// What a witch standing `south` blocks from a player under `already` throws at them.
fn thrown_at(south: f64, already: &[MobEffect]) -> String {
    let (mut game, player) = ready();
    for &effect in already {
        game.add_effect(player, effect, Instance::new(10_000, 0));
    }
    // Asked for the throw itself: one which walks first has closed an unknown distance.
    let id = witch(&mut game, player, south);
    game.throw_potion(id, player);
    flask(&game).expect("a potion in flight")
}

#[test]
fn a_witch_throws_what_its_target_lacks() {
    assert_eq!(thrown_at(9.0, &[]), "minecraft:slowness");
    assert_eq!(thrown_at(6.0, &[]), "minecraft:poison");
    let poisoned = [MobEffect::POISON];
    assert_eq!(thrown_at(6.0, &poisoned), "minecraft:harming");
}

#[test]
fn a_witch_goes_for_a_player_and_throws() {
    let (mut game, player) = ready();
    witch(&mut game, player, 6.0);
    let thrown = (0..400).any(|_| {
        game.tick();
        game.players.get_mut(&player).unwrap().player.health = 20.0;
        flask(&game).is_some()
    });
    assert!(thrown);
}

#[test]
fn a_hurt_witch_drinks_stands_still_and_heals() {
    let (mut game, player) = ready();
    game.run_console("gamemode creative @a", true);
    let id = witch(&mut game, player, 6.0);
    game.entities
        .store
        .get_mut::<Mob>(id)
        .unwrap()
        .set_health(10.0);
    let speed = mob(&game, id).movement_speed();
    assert!(speed > 0.0);
    let mut started = false;
    for _ in 0..600 {
        game.tick();
        started = mob(&game, id).drinks();
        if started {
            break;
        }
    }
    assert!(started, "never drank");
    let drinking = mob(&game, id);
    assert_eq!(drinking.movement_speed(), 0.0);
    assert!(drinking.tag("equipment").is_some());
    assert!(data(&drinking).iter().any(|field| field.0 == USING_ITEM));
    for _ in 0..34 {
        game.tick();
    }
    let done = mob(&game, id);
    assert!(!done.drinks() || done.health > 10.0, "{}", done.health);
    assert!(done.health >= 14.0, "{}", done.health);
}

#[test]
fn magic_hardly_hurts_a_witch_and_its_own_potion_not_at_all() {
    let (mut game, player) = ready();
    let id = witch(&mut game, player, 6.0);
    let magic = DAMAGE_TYPE.registry.id("minecraft:indirect_magic").unwrap();
    assert!(game.hurt_mob(id, magic, 10.0, None));
    assert!((mob(&game, id).health - 24.5).abs() < 1.0e-4);
    let hit = game.entities.store.get_mut::<Mob>(id).unwrap();
    hit.cooldown = 0;
    hit.witch.own_hit = true;
    game.hurt_mob(id, magic, 10.0, None);
    assert!((mob(&game, id).health - 24.5).abs() < 1.0e-4);
    assert_eq!(mob(&game, id).species.kind, WITCH.kind);
}
