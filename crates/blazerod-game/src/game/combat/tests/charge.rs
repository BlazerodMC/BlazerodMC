//! The charge of a spear held up.

use super::*;
use crate::game::combat::kinetic::Kinetic;
use crate::inventory::Stack;

/// The ticks an iron spear takes before it charges.
const DELAY: i32 = 12;

/// The attacker with an iron spear and the victim three blocks ahead.
fn lance() -> (Game, i32, i32, Stack) {
    let (mut game, attacker, victim) = duel();
    give(&mut game, attacker, 0, SPEAR);
    place(&mut game, victim, [3.5, FLOOR, 0.5], 0.0);
    let spear = game
        .players
        .get_mut(&attacker)
        .unwrap()
        .held(false)
        .unwrap();
    packets(&mut game, victim);
    (game, attacker, victim, spear)
}

/// One tick of the charge, `used` ticks after the spear was raised, the attacker running at
/// `run` and the victim at `fled` blocks a tick, both eastwards.
fn charge(game: &mut Game, of: (i32, i32, &Stack), used: i32, run: f64, fled: f64) {
    let (attacker, victim, spear) = of;
    game.players.get_mut(&attacker).unwrap().known_movement = [run, 0.0, 0.0];
    game.players.get_mut(&victim).unwrap().known_movement = [fled, 0.0, 0.0];
    let kinetic = Kinetic::of(spear).unwrap();
    game.charge_tick(attacker, false, &kinetic, used);
}

#[test]
fn a_charge_hurts_by_the_speed_between_the_two() {
    // `1 + floor(20 * run * 0.95)`, from 4.6 blocks a second.
    for (run, fled, left) in [
        (0.5, 0.0, 10.0),
        (0.75, 0.25, 10.0),
        (0.24, 0.0, 15.0),
        (0.2, 0.0, 20.0),
        (0.5, 0.5, 20.0),
    ] {
        let (mut game, attacker, victim, spear) = lance();
        charge(&mut game, (attacker, victim, &spear), DELAY, run, fled);
        assert_eq!(health(&game, victim), left, "{run} {fled}");
    }
}

#[test]
fn a_charge_waits_for_its_delay_and_ends_after_its_longest() {
    for (used, hit) in [
        (DELAY - 1, false),
        (DELAY, true),
        (DELAY + 225, true),
        (DELAY + 226, false),
    ] {
        let (mut game, attacker, victim, spear) = lance();
        charge(&mut game, (attacker, victim, &spear), used, 0.5, 0.0);
        assert_eq!(health(&game, victim) < 20.0, hit, "{used}");
    }
}

#[test]
fn a_target_is_met_again_only_after_the_contact_cooldown() {
    let (mut game, attacker, victim, spear) = lance();
    let of = (attacker, victim, &spear);
    charge(&mut game, of, DELAY, 0.5, 0.0);
    // The holder is told, and those who see them.
    let told = packets(&mut game, attacker);
    assert!(told.iter().any(|p| {
        matches!(p, Clientbound::EntityEvent(e) if e.entity_id == attacker && e.event == 2)
    }));
    for (after, hit) in [(9, false), (10, true)] {
        heal(&mut game, victim);
        charge(&mut game, of, DELAY + after, 0.5, 0.0);
        assert_eq!(health(&game, victim) < 20.0, hit, "{after}");
    }
}

#[test]
fn a_right_click_raises_a_spear_which_then_charges_each_tick() {
    // The first to join sees the second.
    let (mut game, watcher, raiser) = duel();
    give(&mut game, raiser, 0, SPEAR);
    place(&mut game, raiser, SPAWN, -90.0);
    place(&mut game, watcher, [3.5, FLOOR, 0.5], 0.0);
    packets(&mut game, watcher);
    let input = Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [-90.0, 0.0],
    };
    game.input(raiser, input).unwrap();
    assert!(game.players[&raiser].is_using());
    let raised = id_of(SoundEvent::ITEM_SPEAR_USE);
    assert!(sounds(&packets(&mut game, watcher)).contains(&raised));
    ticks(&mut game, DELAY as usize);
    assert!(game.players[&raiser].stabbed.is_empty());
    ticks(&mut game, 1);
    assert!(game.players[&raiser].stabbed.contains_key(&watcher));
}

#[test]
fn a_stored_charge_which_the_codec_refuses_leaves_that_of_the_item() {
    for field in [
        "delay_ticks:-1",
        "contact_cooldown_ticks:-5",
        "damage_multiplier:1.0e39d",
        "damage_conditions:{min_speed:1.0f}",
    ] {
        let (mut game, attacker, victim, _) = lance();
        let stored = format!(
            "{{id:\"minecraft:iron_spear\",count:1,components:{{\"minecraft:kinetic_weapon\":{{{field}}}}}}}"
        );
        give(&mut game, attacker, 0, &stored);
        place(&mut game, victim, [3.5, FLOOR, 0.5], 0.0);
        let spear = game
            .players
            .get_mut(&attacker)
            .unwrap()
            .held(false)
            .unwrap();
        charge(&mut game, (attacker, victim, &spear), DELAY, 0.5, 0.0);
        assert_eq!(health(&game, victim), 10.0, "{field}");
    }
}
