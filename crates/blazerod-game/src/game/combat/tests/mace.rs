//! The smash of a mace.

use super::*;
use crate::game::combat::source_of_smash;
use crate::game::movement::tests::go;

const MACE: &str = "{id:\"minecraft:mace\",count:1}";

/// A duel whose attacker holds a mace, charged.
fn armed() -> (Game, i32, i32) {
    let (mut game, attacker, victim) = duel();
    give(&mut game, attacker, 0, MACE);
    ticks(&mut game, 40);
    (game, attacker, victim)
}

/// A hit of the attacker after a fall of `fallen`; returns what the victim receives.
fn drop_on(game: &mut Game, attacker: i32, victim: i32, fallen: f64) -> Vec<Clientbound<'static>> {
    heal(game, victim);
    packets(game, attacker);
    packets(game, victim);
    let playing = game.players.get_mut(&attacker).unwrap();
    playing.player.fall_distance = fallen;
    playing.player.on_ground = false;
    attack(game, attacker, victim);
    packets(game, victim)
}

#[test]
fn a_fall_adds_to_the_damage_less_and_less() {
    // `6 + bonus`, and the critical hit of a fall: 1.5 times that. Four a block up to 3, two up
    // to 8, then one.
    for (fallen, lost) in [
        (2.0, 21.0),
        (3.0, 27.0),
        (5.0, 33.0),
        (8.0, 42.0),
        (10.0, 45.0),
    ] {
        let (mut game, attacker, victim) = armed();
        sturdy(&mut game, victim);
        fall_on_it(&mut game, attacker, victim, fallen);
        assert_eq!(100.0 - health(&game, victim), lost, "{fallen}");
    }
}

/// The player with 100 health.
fn sturdy(game: &mut Game, id: i32) {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    (player.max_health, player.health) = (100.0, 100.0);
}

/// One hit of the attacker, `fallen` blocks into a fall.
fn fall_on_it(game: &mut Game, attacker: i32, victim: i32, fallen: f64) {
    let playing = game.players.get_mut(&attacker).unwrap();
    playing.player.fall_distance = fallen;
    playing.player.on_ground = false;
    attack(game, attacker, victim);
}

/// The player falls `height` blocks to the floor, in moves the server accepts.
fn fall_to_the_floor(game: &mut Game, id: i32, height: f64) {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.position = [SPAWN[0], FLOOR + height, SPAWN[2]];
    (player.on_ground, player.fall_distance) = (false, 0.0);
    if height > 8.0 {
        go(game, id, [SPAWN[0], FLOOR + height - 8.0, SPAWN[2]], false);
    }
    go(game, id, SPAWN, true);
}

/// A duel `up` blocks above the floor, in which the attacker has smashed.
fn smashed(up: f64) -> (Game, i32, i32) {
    let (mut game, attacker, victim) = armed();
    place(&mut game, attacker, [SPAWN[0], FLOOR + up, SPAWN[2]], -90.0);
    place(&mut game, victim, [EAST[0], FLOOR + up, EAST[2]], 0.0);
    drop_on(&mut game, attacker, victim, 2.0);
    (game, attacker, victim)
}

#[test]
fn a_landing_after_a_smash_counts_from_where_it_was() {
    // Ten blocks of fall: all free from the floor, two damage from 5 blocks up (5 - 3).
    for (up, left) in [(0.0, 20.0), (5.0, 18.0)] {
        let (mut game, attacker, _) = smashed(up);
        fall_to_the_floor(&mut game, attacker, 10.0);
        assert_eq!(health(&game, attacker), left, "{up}");
    }
}

#[test]
fn a_fall_which_hurts_forgets_the_smash() {
    let (mut game, attacker, _) = smashed(5.0);
    fall_to_the_floor(&mut game, attacker, 10.0);
    let damage = &game.players[&attacker].damage;
    assert_eq!((damage.impulse, damage.grace), (None, 0));
}

#[test]
fn a_smash_is_forgotten_at_rest_once_its_forty_ticks_are_over() {
    let (mut game, attacker, _) = smashed(0.0);
    ticks(&mut game, 39);
    go(&mut game, attacker, SPAWN, true);
    assert_eq!(game.players[&attacker].damage.grace, 1);
    assert_eq!(game.players[&attacker].damage.impulse, Some(SPAWN));
    ticks(&mut game, 1);
    go(&mut game, attacker, SPAWN, true);
    assert_eq!(game.players[&attacker].damage.impulse, None);
}

#[test]
fn a_move_through_a_wall_is_forgiven_during_the_grace_alone() {
    let wall = [([2, -60, 0], Block::STONE), ([2, -59, 0], Block::STONE)];
    let beyond = [3.5, FLOOR, 0.5];
    for (grace, at) in [(0, SPAWN), (1, beyond)] {
        let (mut game, id) = world(GameType::Survival, &wall);
        game.players.get_mut(&id).unwrap().damage.grace = grace;
        go(&mut game, id, beyond, true);
        assert_eq!(game.players[&id].player.position, at, "{grace}");
    }
}

#[test]
fn a_hit_which_does_not_land_does_not_smash() {
    // On a raised shield, then within the cooldown of a stronger hit.
    for shielded in [true, false] {
        let (mut game, attacker, victim) = armed();
        if shielded {
            give(&mut game, victim, 40, "{id:\"minecraft:shield\",count:1}");
            place(&mut game, victim, EAST, 90.0);
            let raise = Input::UseItem {
                sequence: 1,
                offhand: true,
                rotation: [90.0, 0.0],
            };
            game.input(victim, raise).unwrap();
            ticks(&mut game, 30);
        } else {
            sturdy(&mut game, victim);
            game.hurt(victim, "minecraft:generic", 40.0);
        }
        let near = arrive(&mut game, GameType::Survival, 3);
        place(&mut game, near, [3.5, FLOOR, 0.5], 0.0);
        let before = health(&game, victim);
        fall_on_it(&mut game, attacker, victim, 2.0);
        assert_eq!(health(&game, victim), before, "{shielded}");
        let playing = &game.players[&attacker];
        assert_eq!(playing.damage.impulse, None, "{shielded}");
        assert_eq!(playing.player.fall_distance, 2.0, "{shielded}");
        assert_eq!(game.players[&near].body.velocity[0], 0.0, "{shielded}");
    }
}

#[test]
fn the_sound_is_that_of_the_ground_the_height_and_the_air() {
    for (grounded, fallen, sound) in [
        (true, 5.0, SoundEvent::ITEM_MACE_SMASH_GROUND),
        (true, 5.5, SoundEvent::ITEM_MACE_SMASH_GROUND_HEAVY),
        (false, 5.5, SoundEvent::ITEM_MACE_SMASH_AIR),
    ] {
        let (mut game, attacker, victim) = armed();
        game.players.get_mut(&victim).unwrap().player.on_ground = grounded;
        let received = drop_on(&mut game, attacker, victim, fallen);
        assert!(sounds(&received).contains(&id_of(sound)), "{fallen}");
    }
}

#[test]
fn a_stack_without_its_damage_type_still_smashes_as_a_mace() {
    let item = blazerod_data::Item::from_name("minecraft:mace").unwrap();
    let mut components = Compound::new();
    components.insert("!minecraft:damage_type", Tag::Compound(Compound::new()));
    let mut raw = Compound::new();
    raw.insert("components", Tag::Compound(components));
    let stack = crate::inventory::Stack::new(item, 1, raw);
    let kind = blazerod_data::synced::DAMAGE_TYPE
        .registry
        .id("minecraft:mace_smash");
    assert_eq!(source_of_smash(Some(&stack)), kind);
}

#[test]
fn a_smash_holds_the_attacker_up_and_starts_the_fall_over() {
    let (mut game, attacker, victim) = armed();
    let received = drop_on(&mut game, attacker, victim, 2.0);
    let playing = &game.players[&attacker];
    assert_eq!(playing.player.fall_distance, 0.0);
    assert_eq!(playing.damage.impulse, Some(SPAWN));
    assert_eq!(playing.damage.grace, 40);
    assert!(sounds(&received).contains(&id_of(SoundEvent::ITEM_MACE_SMASH_GROUND)));
    let kind = blazerod_data::synced::DAMAGE_TYPE
        .registry
        .id("minecraft:mace_smash");
    let smash = received.iter().any(|p| {
        matches!(p, Clientbound::DamageEvent(e) if Some(e.source_type.0) == kind.map(i32::from))
    });
    assert!(smash, "{received:?}");
    assert!(
        received.iter().any(|p| {
            matches!(p, Clientbound::LevelEvent(e) if e.event == 2013 && e.data == 750)
        })
    );
}

#[test]
fn a_short_fall_or_another_weapon_does_not_smash() {
    for (weapon, fallen) in [(MACE, 1.5), (SWORD, 4.0)] {
        let (mut game, attacker, victim) = armed();
        give(&mut game, attacker, 0, weapon);
        ticks(&mut game, 40);
        let received = drop_on(&mut game, attacker, victim, fallen);
        assert_eq!(game.players[&attacker].damage.impulse, None, "{weapon}");
        assert!(!sounds(&received).contains(&id_of(SoundEvent::ITEM_MACE_SMASH_GROUND)));
    }
}

#[test]
fn those_around_the_target_are_pushed() {
    // `(3.5 - 1.5) * 0.7`, twice that past 5 blocks of fall.
    for (fallen, pushed) in [(5.0, 1.4), (5.5, 2.8)] {
        let (mut game, attacker, victim) = armed();
        let near = arrive(&mut game, GameType::Survival, 3);
        let far = arrive(&mut game, GameType::Survival, 4);
        let flying = arrive(&mut game, GameType::Creative, 5);
        let walking = arrive(&mut game, GameType::Creative, 6);
        ticks(&mut game, 30);
        place(&mut game, attacker, SPAWN, -90.0);
        place(&mut game, victim, EAST, 0.0);
        for id in [near, flying, walking] {
            place(&mut game, id, [3.5, FLOOR, 0.5], 0.0);
        }
        place(&mut game, far, [6.0, FLOOR, 0.5], 0.0);
        let playing = game.players.get_mut(&flying).unwrap();
        playing.player.abilities.flying = true;
        drop_on(&mut game, attacker, victim, fallen);
        let velocity = |id| game.players[&id].body.velocity;
        // Away from the target.
        for id in [near, walking] {
            assert!((velocity(id)[0] - pushed).abs() < 1.0e-6, "{fallen}");
            assert_eq!(velocity(id)[1], f64::from(0.7_f32));
        }
        assert_eq!(velocity(far)[0], 0.0);
        assert_eq!(velocity(flying)[0], 0.0);
    }
}

#[test]
fn a_fall_after_a_smash_counts_from_where_it_started() {
    let (mut game, attacker, victim) = armed();
    drop_on(&mut game, attacker, victim, 2.0);
    let playing = game.players.get_mut(&attacker).unwrap();
    // Back where the smash was: nothing to pay, and it is forgotten.
    assert_eq!(playing.damage.fallen(10.0, FLOOR), 0.0);
    assert_eq!(playing.damage.impulse, None);
    playing.damage.impulse = Some(SPAWN);
    // Four blocks under it, only those count.
    assert_eq!(playing.damage.fallen(10.0, FLOOR - 4.0), 4.0);
}

#[test]
fn a_smash_on_a_creature_holds_the_attacker_up_and_spares_the_fall() {
    let (mut game, attacker, victim) = armed();
    place(&mut game, victim, [-20.0, FLOOR, 0.5], 0.0);
    let cow = cow(&mut game, EAST);
    fall_on_it(&mut game, attacker, cow, 2.0);
    let playing = &game.players[&attacker];
    assert_eq!(playing.player.fall_distance, 0.0);
    assert_eq!(playing.damage.impulse, Some(SPAWN));
    assert_eq!(playing.body.velocity[1], f64::from(0.01_f32));
    fall_to_the_floor(&mut game, attacker, 10.0);
    assert_eq!(health(&game, attacker), 20.0);
}

#[test]
fn a_smash_on_a_creature_pushes_the_players_around_it() {
    let (mut game, attacker, victim) = armed();
    place(&mut game, victim, [3.5, FLOOR, 0.5], 0.0);
    let cow = cow(&mut game, EAST);
    fall_on_it(&mut game, attacker, cow, 2.0);
    let pushed = game.players[&victim].body.velocity;
    assert!((pushed[0] - 1.4).abs() < 1.0e-6, "{pushed:?}");
}

#[test]
fn a_smash_throws_the_creatures_around_the_target() {
    for on_a_creature in [false, true] {
        let (mut game, attacker, victim) = armed();
        let target = if on_a_creature {
            place(&mut game, victim, [-20.0, FLOOR, 0.5], 0.0);
            cow(&mut game, EAST)
        } else {
            victim
        };
        let near = cow(&mut game, [3.5, FLOOR, 0.5]);
        let far = cow(&mut game, [6.0, FLOOR, 0.5]);
        fall_on_it(&mut game, attacker, target, 2.0);
        let thrown = velocity(&game, near);
        assert!((thrown[0] - 1.4).abs() < 1.0e-6, "{thrown:?}");
        assert_eq!(thrown[1], f64::from(0.7_f32));
        assert_eq!(velocity(&game, far), [0.0; 3]);
        if on_a_creature {
            // The one smashed has the knockback of the hit alone.
            assert!(velocity(&game, target)[1] < f64::from(0.7_f32));
        }
    }
}

/// Density adds its half a block and a level to the smash, which the critical hit multiplies.
#[test]
fn density_adds_to_a_smash_for_each_block_fallen() {
    let (mut game, attacker, victim) = armed();
    give(
        &mut game,
        attacker,
        0,
        &blade("mace", "\"minecraft:density\":4"),
    );
    ticks(&mut game, 40);
    sturdy(&mut game, victim);
    fall_on_it(&mut game, attacker, victim, 5.0);
    // 33 without it, and 1.5 times 2 for each of the five blocks.
    assert_eq!(100.0 - health(&game, victim), 48.0);
}
