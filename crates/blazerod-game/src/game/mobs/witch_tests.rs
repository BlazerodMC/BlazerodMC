//! Witches: the potion thrown for each state of the target, the one drunk and what it costs,
//! and what magic does to one.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{EntityType, MobEffect};

use super::*;
use crate::effect::Instance;
use crate::game::Input;
use crate::game::tests::{advance, game, join, packets};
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
    flasks(game).into_iter().next()
}

/// All those in flight.
fn flasks(game: &Game) -> Vec<String> {
    let thrown = game.thrown().iter();
    let potions = thrown.filter(|thrown| thrown.kind == EntityType::SPLASH_POTION);
    potions.map(name_of).collect()
}

fn name_of(flask: &crate::thrown::Thrown) -> String {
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
    name.expect("one of the four").to_owned()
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
    packets(&mut game, player);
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
    let shown = packets(&mut game, player);
    assert!(shown.iter().any(|name| name == "SetEquipment"), "{shown:?}");
    let drinking = mob(&game, id);
    assert_eq!(drinking.movement_speed(), 0.0);
    let mut hasty = drinking.clone();
    hasty.add_effect(MobEffect::SPEED, Instance::new(100, 0));
    assert_eq!(hasty.movement_speed(), 0.0);
    assert!(drinking.tag("equipment").is_some());
    assert!(data(&drinking).iter().any(|field| field.0 == USING_ITEM));
    for _ in 0..34 {
        game.tick();
    }
    let done = mob(&game, id);
    assert!(done.health >= 14.0, "{}", done.health);
}

#[test]
fn magic_hardly_hurts_a_witch() {
    let (mut game, player) = ready();
    let id = witch(&mut game, player, 6.0);
    let magic = DAMAGE_TYPE.registry.id("minecraft:indirect_magic").unwrap();
    assert!(game.hurt_mob(id, magic, 10.0, None));
    assert!((mob(&game, id).health - 24.5).abs() < 1.0e-4);
    assert_eq!(mob(&game, id).species.kind, WITCH.kind);
}

#[test]
fn her_own_potion_does_not_hurt_a_witch() {
    let (mut game, player) = ready();
    for effect in [MobEffect::POISON, MobEffect::WEAKNESS] {
        game.add_effect(player, effect, Instance::new(10_000, 0));
    }
    // Near enough for the harming potion to reach both.
    let id = witch(&mut game, player, 2.0);
    game.throw_potion(id, player);
    assert_eq!(flask(&game).as_deref(), Some("minecraft:harming"));
    for _ in 0..40 {
        game.tick();
        if flask(&game).is_none() {
            break;
        }
    }
    assert!(flask(&game).is_none(), "still in flight");
    assert!(game.players[&player].player.health < 20.0);
    assert!((mob(&game, id).health - 26.0).abs() < 1.0e-4);
}

#[test]
fn a_witch_near_a_poisoned_player_sometimes_weakens_them() {
    let (mut game, player) = ready();
    game.add_effect(player, MobEffect::POISON, Instance::new(10_000, 0));
    let id = witch(&mut game, player, 2.0);
    for _ in 0..100 {
        game.throw_potion(id, player);
    }
    let thrown = flasks(&game);
    for wanted in ["minecraft:weakness", "minecraft:harming"] {
        assert!(thrown.iter().any(|name| name == wanted), "no {wanted}");
    }
}

#[test]
fn a_witch_which_sees_its_target_in_range_stands() {
    let (mut game, player) = ready();
    let id = witch(&mut game, player, 6.0);
    let settle = |game: &mut Game, ticks| {
        for _ in 0..ticks {
            game.tick();
            game.players.get_mut(&player).unwrap().player.health = 20.0;
        }
    };
    // A stroll begun before she saw them is finished first, as they are of one rank. Once
    // she throws, the attack holds her legs.
    let threw = (0..600).any(|_| {
        settle(&mut game, 1);
        flask(&game).is_some()
    });
    assert!(threw, "never threw");
    // Wherever that was, they are now 7 blocks from her.
    let [x, _, z] = mob(&game, id).position;
    let playing = &mut game.players.get_mut(&player).unwrap().player;
    playing.position = [x, playing.position[1], z - 7.0];
    settle(&mut game, 60);
    let [at_x, _, at_z] = mob(&game, id).position;
    let walked = (at_x - x).hypot(at_z - z);
    assert!(walked < 0.5, "walked {walked} blocks");

    // Further than she throws from: she comes, and stops as soon as she is near enough.
    // Swift already, so that she does not stop to drink for it.
    let hurried = game.entities.store.get_mut::<Mob>(id).unwrap();
    hurried.add_effect(MobEffect::SPEED, Instance::new(10_000, 0));
    let [x, y, z] = mob(&game, id).position;
    game.players.get_mut(&player).unwrap().player.position = [x, y, z - 14.0];
    settle(&mut game, 200);
    let [at_x, _, at_z] = mob(&game, id).position;
    let off = (at_x - x).hypot(at_z - (z - 14.0));
    assert!((7.0..=10.0).contains(&off), "stands {off} blocks off");
}

/// Whether the witch `id` comes to have `effect`, `keep` seeing to it at each tick that
/// she has a reason to.
fn drinks(game: &mut Game, id: i32, effect: MobEffect, keep: impl Fn(&mut Mob)) -> bool {
    (0..600).any(|_| {
        keep(game.entities.store.get_mut::<Mob>(id).unwrap());
        game.tick();
        for player in game.players.values_mut() {
            player.player.health = 20.0;
        }
        mob(game, id).effects.get(effect).is_some()
    })
}

#[test]
fn a_witch_which_was_burnt_drinks_against_fire() {
    let (mut game, player) = ready();
    let id = witch(&mut game, player, 6.0);
    let burnt = |mob: &mut Mob| mob.witch.scorched = Some(mob.ticks);
    assert!(drinks(&mut game, id, MobEffect::FIRE_RESISTANCE, burnt));
}

#[test]
fn a_witch_under_water_drinks_to_breathe() {
    let (mut game, player) = ready();
    let id = witch(&mut game, player, 6.0);
    let at = mob(&game, id).position;
    let [x, y, z] = at.map(|c| c.floor() as i32);
    for up in 0..3 {
        game.run_console(&format!("setblock {x} {} {z} water", y + up), true);
    }
    let held = move |mob: &mut Mob| mob.position = at;
    assert!(drinks(&mut game, id, MobEffect::WATER_BREATHING, held));
}

#[test]
fn a_witch_far_from_its_target_drinks_to_run() {
    let (mut game, player) = ready();
    let id = witch(&mut game, player, 14.0);
    // Held where she is: a stroll before she sees them could bring her too near.
    let at = mob(&game, id).position;
    let held = move |mob: &mut Mob| mob.position = at;
    assert!(drinks(&mut game, id, MobEffect::SPEED, held));
}
