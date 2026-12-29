//! The smash of a mace.

use super::*;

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
    // `6 + bonus`, and the critical hit of a fall: 1.5 times that.
    for (fallen, lost) in [(2.0, 21.0), (5.0, 33.0)] {
        let (mut game, attacker, victim) = armed();
        game.players.get_mut(&victim).unwrap().player.health = 20.0;
        let playing = game.players.get_mut(&victim).unwrap();
        playing.player.max_health = 100.0;
        heal(&mut game, victim);
        game.players.get_mut(&victim).unwrap().player.health = 100.0;
        let playing = game.players.get_mut(&attacker).unwrap();
        playing.player.fall_distance = fallen;
        playing.player.on_ground = false;
        attack(&mut game, attacker, victim);
        assert_eq!(100.0 - health(&game, victim), lost, "{fallen}");
    }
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
    let (mut game, attacker, victim) = armed();
    let near = arrive(&mut game, GameType::Survival, 3);
    let far = arrive(&mut game, GameType::Survival, 4);
    ticks(&mut game, 30);
    place(&mut game, attacker, SPAWN, -90.0);
    place(&mut game, victim, EAST, 0.0);
    place(&mut game, near, [3.5, FLOOR, 0.5], 0.0);
    place(&mut game, far, [6.0, FLOOR, 0.5], 0.0);
    drop_on(&mut game, attacker, victim, 2.0);
    let velocity = game.players[&near].body.velocity;
    // `(3.5 - 1.5) * 0.7`, away from the target.
    assert!((velocity[0] - 1.4).abs() < 1.0e-6, "{velocity:?}");
    assert_eq!(velocity[1], f64::from(0.7_f32));
    assert_eq!(game.players[&far].body.velocity[0], 0.0);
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
