//! The charge of a spear held up.

use super::*;
use crate::game::combat::kinetic::Kinetic;
use crate::inventory::Stack;
use crate::mob::Mob;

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

#[test]
fn a_charge_pushes_by_the_speed_of_the_holder_until_its_longest() {
    // Fled from faster than the holder runs: no damage, but a push from 5.1 blocks a second.
    let (mut game, attacker, victim, spear) = lance();
    charge(&mut game, (attacker, victim, &spear), DELAY, 0.3, 0.4);
    assert_eq!(health(&game, victim), 20.0);
    // A push without a hit is not told to the player: only the server holds it.
    assert!(game.players[&victim].body.velocity[0] > 0.0);

    // Under 4.6 between the two and under 5.1 for the holder: nothing at all.
    let (mut game, attacker, victim, spear) = lance();
    charge(&mut game, (attacker, victim, &spear), DELAY, 0.2, 0.0);
    assert_eq!(game.players[&victim].body.velocity[0], 0.0);

    // The damage of a spear pushes nobody by itself. A hit is told its push while the holder
    // runs from 5.1 blocks a second and the knockback lasts: 135 ticks past the delay.
    for (used, run, told) in [
        (DELAY, 0.24, false),
        (DELAY, 0.3, true),
        (DELAY + 135, 0.5, true),
        (DELAY + 136, 0.5, false),
    ] {
        let (mut game, attacker, victim, spear) = lance();
        charge(&mut game, (attacker, victim, &spear), used, run, 0.0);
        assert!(health(&game, victim) < 20.0, "{used} {run}");
        let received = packets(&mut game, victim);
        let pushed = received.iter().any(|p| {
            matches!(p, Clientbound::SetEntityMotion(m) if m.entity_id.0 == victim && m.movement.x > 0.0)
        });
        assert_eq!(pushed, told, "{used} {run}");
    }
}

#[test]
fn the_speed_is_that_along_the_look_up_and_down_too() {
    let (mut game, attacker, victim, spear) = lance();
    place(&mut game, attacker, [0.5, FLOOR + 10.0, 0.5], -90.0);
    place(&mut game, victim, [0.5, FLOOR + 6.0, 0.5], 0.0);
    let playing = game.players.get_mut(&attacker).unwrap();
    playing.player.pitch = 90.0;
    playing.known_movement = [0.0, -0.5, 0.0];
    let kinetic = Kinetic::of(&spear).unwrap();
    game.charge_tick(attacker, false, &kinetic, DELAY);
    assert_eq!(health(&game, victim), 10.0);
}

/// The stack of the slot `slot`, and the points it has worn.
fn worn(game: &Game, id: i32, slot: usize) -> i32 {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => stack.durability().unwrap().0,
        _ => -1,
    }
}

#[test]
fn a_spear_of_the_off_hand_hits_and_wears_from_there() {
    let (mut game, attacker, victim, _) = lance();
    give(&mut game, attacker, 0, SWORD);
    give(&mut game, attacker, 40, SPEAR);
    place(&mut game, victim, [3.5, FLOOR, 0.5], 0.0);
    let spear = game.players.get_mut(&attacker).unwrap().held(true).unwrap();
    game.players.get_mut(&attacker).unwrap().known_movement = [0.5, 0.0, 0.0];
    let kinetic = Kinetic::of(&spear).unwrap();
    packets(&mut game, victim);
    game.charge_tick(attacker, true, &kinetic, DELAY);
    assert_eq!(health(&game, victim), 10.0);
    // The damage of a spear, not that of the sword in the main hand.
    let spear = blazerod_data::synced::DAMAGE_TYPE
        .registry
        .id("minecraft:spear");
    let of_a_spear = packets(&mut game, victim).iter().any(|p| {
        matches!(p, Clientbound::DamageEvent(d) if Some(d.source_type.0) == spear.map(i32::from))
    });
    assert!(of_a_spear);
    assert_eq!(
        (worn(&game, attacker, 40), worn(&game, attacker, 0)),
        (1, 0)
    );
}

#[test]
fn a_stored_charge_replaces_that_of_the_item_and_a_removed_one_is_none() {
    // Its own: no delay, half the speed as damage.
    let own = concat!(
        "{id:\"minecraft:iron_spear\",count:1,components:{\"minecraft:kinetic_weapon\":",
        "{damage_conditions:{max_duration_ticks:100},damage_multiplier:0.5f}}}"
    );
    let (mut game, attacker, victim, _) = lance();
    give(&mut game, attacker, 0, own);
    place(&mut game, victim, [3.5, FLOOR, 0.5], 0.0);
    let spear = game
        .players
        .get_mut(&attacker)
        .unwrap()
        .held(false)
        .unwrap();
    charge(&mut game, (attacker, victim, &spear), 0, 0.5, 0.0);
    // `1 + floor(10 * 0.5)`.
    assert_eq!(health(&game, victim), 14.0);

    let removed =
        "{id:\"minecraft:iron_spear\",count:1,components:{\"!minecraft:kinetic_weapon\":{}}}";
    give(&mut game, attacker, 0, removed);
    let spear = game
        .players
        .get_mut(&attacker)
        .unwrap()
        .held(false)
        .unwrap();
    assert!(Kinetic::of(&spear).is_none());
    raise(&mut game, attacker);
    assert!(!game.players[&attacker].is_using());
}

fn raise(game: &mut Game, id: i32) {
    let input = Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [-90.0, 0.0],
    };
    game.input(id, input).unwrap();
}

#[test]
fn a_spear_raised_again_meets_the_same_target_at_once() {
    let (mut game, attacker, victim, spear) = lance();
    raise(&mut game, attacker);
    charge(&mut game, (attacker, victim, &spear), DELAY, 0.5, 0.0);
    game.players.get_mut(&attacker).unwrap().stop_using();
    raise(&mut game, attacker);
    heal(&mut game, victim);
    charge(&mut game, (attacker, victim, &spear), DELAY + 1, 0.5, 0.0);
    assert_eq!(health(&game, victim), 10.0);
}

#[test]
fn a_jab_while_the_spear_is_raised_has_its_full_weight() {
    let mut lost = Vec::new();
    for raised in [false, true] {
        let (mut game, attacker, victim, _) = lance();
        ticks(&mut game, 30);
        place(&mut game, victim, [3.5, FLOOR, 0.5], 0.0);
        if raised {
            raise(&mut game, attacker);
        }
        // Enough for a jab, with the leeway of the packet, not for its full weight.
        game.players.get_mut(&attacker).unwrap().charge.ticks = 17;
        jab(&mut game, attacker);
        lost.push(20.0 - health(&game, victim));
    }
    assert!(lost[1] > lost[0], "{lost:?}");
}

fn cow_health(game: &Game, cow: i32) -> f32 {
    game.mobs().get(cow).unwrap().health
}

/// The cow `cow` of a `lance`, the player out of the way.
fn in_front(game: &mut Game, attacker: i32, victim: i32) -> i32 {
    place(game, victim, [-20.0, FLOOR, 0.5], 0.0);
    // A cow is lower than the eyes.
    game.players.get_mut(&attacker).unwrap().player.pitch = 20.0;
    cow(game, [3.5, FLOOR, 0.5])
}

/// The hearts flying off someone, as `id` is told: how many each time.
fn hearts(game: &mut Game, id: i32) -> Vec<i32> {
    let shown = particles(&packets(game, id));
    let hearts = shown
        .iter()
        .filter(|one| one.0 == ParticleType::DAMAGE_INDICATOR.id());
    hearts.map(|one| one.1).collect()
}

#[test]
fn a_jab_and_a_charge_hurt_a_creature() {
    let (mut game, attacker, victim, _) = lance();
    ticks(&mut game, 30);
    let target = in_front(&mut game, attacker, victim);
    packets(&mut game, attacker);
    jab(&mut game, attacker);
    assert_eq!(cow_health(&game, target), 7.0);
    assert_eq!(hearts(&mut game, attacker), [1]);

    let (mut game, attacker, victim, spear) = lance();
    let target = in_front(&mut game, attacker, victim);
    game.players.get_mut(&attacker).unwrap().known_movement = [0.25, 0.0, 0.0];
    let kinetic = Kinetic::of(&spear).unwrap();
    packets(&mut game, attacker);
    game.charge_tick(attacker, false, &kinetic, DELAY);
    // `1 + floor(5 * 0.95)` of its 10.
    assert_eq!(cow_health(&game, target), 5.0);
    assert_eq!(hearts(&mut game, attacker), [2]);

    // One which flees takes its speed off: under 4.6 blocks a second between the two.
    let (mut game, attacker, victim, spear) = lance();
    let target = in_front(&mut game, attacker, victim);
    game.players.get_mut(&attacker).unwrap().known_movement = [0.25, 0.0, 0.0];
    let mob = game.entities.store.get_mut::<Mob>(target).unwrap();
    mob.body.velocity = [0.1, 0.0, 0.0];
    let kinetic = Kinetic::of(&spear).unwrap();
    game.charge_tick(attacker, false, &kinetic, DELAY);
    assert_eq!(cow_health(&game, target), 10.0);
}

#[test]
fn a_spear_passes_an_invulnerable_creature() {
    let (mut game, attacker, victim, spear) = lance();
    let target = in_front(&mut game, attacker, victim);
    game.run_console("kill @e[type=cow]", true);
    assert!(game.in_line(attacker, &spear).is_empty());
    game.run_console("summon cow 3.5 -60.0 0.5 {NoAI:1b,Invulnerable:1b}", true);
    assert_eq!(game.mobs().iter().filter(|mob| mob.id != target).count(), 1);
    assert!(game.in_line(attacker, &spear).is_empty());
}

#[test]
fn a_spear_raised_in_the_off_hand_charges_from_there_as_the_game_ticks() {
    let (mut game, attacker, victim, _) = lance();
    give(&mut game, attacker, 0, SWORD);
    give(&mut game, attacker, 40, SPEAR);
    place(&mut game, victim, [3.5, FLOOR, 0.5], 0.0);
    let raised = Input::UseItem {
        sequence: 1,
        offhand: true,
        rotation: [-90.0, 0.0],
    };
    game.input(attacker, raised).unwrap();
    packets(&mut game, victim);
    for _ in 0..=DELAY {
        game.players.get_mut(&attacker).unwrap().known_movement = [0.5, 0.0, 0.0];
        ticks(&mut game, 1);
    }
    let spear = blazerod_data::synced::DAMAGE_TYPE
        .registry
        .id("minecraft:spear");
    let of_a_spear = packets(&mut game, victim).iter().any(|p| {
        matches!(p, Clientbound::DamageEvent(d) if Some(d.source_type.0) == spear.map(i32::from))
    });
    assert!(of_a_spear);
    assert_eq!(
        (worn(&game, attacker, 40), worn(&game, attacker, 0)),
        (1, 0)
    );
}
