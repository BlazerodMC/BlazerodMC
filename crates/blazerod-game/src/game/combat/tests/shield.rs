//! Blocking with an item held up.

use super::*;

const SHIELD: &str = "{id:\"minecraft:shield\",count:1}";
const OFF_HAND: usize = 40;

/// The victim of a duel holding a shield up, facing the attacker.
fn guard() -> (Game, i32, i32) {
    let (mut game, attacker, victim) = duel();
    give(&mut game, victim, OFF_HAND, SHIELD);
    give(
        &mut game,
        attacker,
        0,
        "{id:\"minecraft:iron_sword\",count:1}",
    );
    raise(&mut game, victim);
    (game, attacker, victim)
}

/// The victim facing west, the shield up for longer than its delay.
fn raise(game: &mut Game, victim: i32) {
    place(game, victim, EAST, 90.0);
    let input = Input::UseItem {
        sequence: 1,
        offhand: true,
        rotation: [90.0, 0.0],
    };
    game.input(victim, input).unwrap();
    ticks(game, 30);
}

/// A charged hit on the victim facing `yaw`; returns what they receive.
fn strike(game: &mut Game, attacker: i32, victim: i32, yaw: f32) -> Vec<Clientbound<'static>> {
    heal(game, victim);
    place(game, victim, EAST, yaw);
    packets(game, attacker);
    packets(game, victim);
    attack(game, attacker, victim);
    packets(game, victim)
}

fn worn(game: &mut Game, id: i32, slot: usize) -> i32 {
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    match &inventory.slots[slot] {
        crate::inventory::Slot::Stack(stack) => stack.durability().map_or(0, |(damage, _)| damage),
        _ => -1,
    }
}

#[test]
fn a_raised_shield_stops_a_hit_from_the_front() {
    let (mut game, attacker, victim) = guard();
    let received = strike(&mut game, attacker, victim, 90.0);
    assert_eq!(health(&game, victim), 20.0);
    // No damage event, tilt or motion: the block, then the attacker's hit which did nothing.
    assert_eq!(order(&received), ["sound", "sound"]);
    let block = id_of(SoundEvent::ITEM_SHIELD_BLOCK);
    let nothing = id_of(SoundEvent::ENTITY_PLAYER_ATTACK_NODAMAGE);
    assert_eq!(sounds(&received), [block, nothing]);
    // `floor(1 + 6)`.
    assert_eq!(worn(&mut game, victim, OFF_HAND), 7);
}

#[test]
fn a_shield_stops_nothing_from_behind_or_before_its_delay() {
    let (mut game, attacker, victim) = guard();
    // Just past a right angle from the attacker, then just short of it.
    strike(&mut game, attacker, victim, 181.0);
    assert!(health(&game, victim) < 20.0);
    ticks(&mut game, 30);
    strike(&mut game, attacker, victim, 179.0);
    assert_eq!(health(&game, victim), 20.0);

    game.players.get_mut(&victim).unwrap().stop_using();
    ticks(&mut game, 30);
    heal(&mut game, victim);
    let input = Input::UseItem {
        sequence: 2,
        offhand: true,
        rotation: [90.0, 0.0],
    };
    game.input(victim, input).unwrap();
    // A quarter of a second is five ticks.
    ticks(&mut game, 3);
    strike(&mut game, attacker, victim, 90.0);
    assert!(health(&game, victim) < 20.0);
}

#[test]
fn the_cooldown_of_a_hit_blocked_pushes_neither_side() {
    let (mut game, attacker, victim) = guard();
    give(&mut game, attacker, 0, "{id:\"minecraft:air\",count:1}");
    ticks(&mut game, 30);
    // A bare hand stays under the threshold at which the shield wears.
    strike(&mut game, attacker, victim, 90.0);
    assert_eq!(health(&game, victim), 20.0);
    assert_eq!(worn(&mut game, victim, OFF_HAND), 0);
    assert_eq!(game.players[&victim].body.velocity[0], 0.0);
}

#[test]
fn an_axe_brings_the_shield_down_for_five_seconds() {
    let (mut game, attacker, victim) = guard();
    give(
        &mut game,
        attacker,
        0,
        "{id:\"minecraft:iron_axe\",count:1}",
    );
    ticks(&mut game, 30);
    let received = strike(&mut game, attacker, victim, 90.0);
    assert_eq!(health(&game, victim), 20.0);
    assert!(!game.players[&victim].is_using());
    let cooldown = received.iter().find_map(|p| match p {
        Clientbound::Cooldown(cooldown) => Some(cooldown.duration.0),
        _ => None,
    });
    assert_eq!(cooldown, Some(100));
    let disabled = id_of(SoundEvent::ITEM_SHIELD_BREAK);
    let block = id_of(SoundEvent::ITEM_SHIELD_BLOCK);
    let heard = sounds(&received);
    assert_eq!(
        heard
            .iter()
            .filter(|&&s| s == disabled || s == block)
            .collect::<Vec<_>>(),
        [&disabled, &block]
    );
    // It does not come up again while it cools down.
    raise(&mut game, victim);
    assert!(!game.players[&victim].is_using());
    ticks(&mut game, 80);
    raise(&mut game, victim);
    assert!(game.players[&victim].is_using());
}

#[test]
fn a_shield_which_breaks_under_a_hit_shows_the_hit_as_any_other() {
    let (mut game, attacker, victim) = guard();
    let nearly = "{id:\"minecraft:shield\",count:1,components:{\"minecraft:damage\":335}}";
    game.players.get_mut(&victim).unwrap().stop_using();
    give(&mut game, victim, OFF_HAND, nearly);
    raise(&mut game, victim);
    let received = strike(&mut game, attacker, victim, 90.0);
    assert_eq!(worn(&mut game, victim, OFF_HAND), -1);
    assert_eq!(health(&game, victim), 20.0);
    assert!(order(&received).contains(&"damage"), "{received:?}");
}

#[test]
fn what_gets_through_a_block_pushes_the_holder_towards_the_attacker() {
    let (mut game, attacker, victim) = guard();
    // Half of the hit, within 90 degrees.
    let half = concat!(
        "{id:\"minecraft:shield\",count:1,components:{\"minecraft:blocks_attacks\":",
        "{damage_reductions:[{base:0.0f,factor:0.5f}]}}}"
    );
    game.players.get_mut(&victim).unwrap().stop_using();
    give(&mut game, victim, OFF_HAND, half);
    raise(&mut game, victim);
    let received = strike(&mut game, attacker, victim, 90.0);
    assert_eq!(health(&game, victim), 17.0);
    // A damage event and a motion, but no tilt.
    let order = order(&received);
    assert!(
        order.contains(&"motion") && !order.contains(&"tilt"),
        "{order:?}"
    );
    // Its own `block_sound` is absent: nothing stands for the damage event.
    assert!(!order.contains(&"damage"), "{order:?}");
}

#[test]
fn a_damage_type_which_bypasses_shields_is_not_blocked() {
    let (mut game, _, victim) = guard();
    heal(&mut game, victim);
    game.hurt(victim, "minecraft:cactus", 1.0);
    assert_eq!(health(&game, victim), 19.0);
}

#[test]
fn a_stored_block_which_is_out_of_range_leaves_that_of_the_item() {
    for field in [
        "block_delay_seconds:-1.0f",
        "disable_cooldown_scale:-1.0f",
        "damage_reductions:[{base:1.0e39d,factor:0.0f}]",
        "item_damage:{threshold:-1.0f,base:0.0f,factor:1.0f}",
    ] {
        let (mut game, attacker, victim) = guard();
        let stored = format!(
            "{{id:\"minecraft:shield\",count:1,components:{{\"minecraft:blocks_attacks\":{{{field}}}}}}}"
        );
        game.players.get_mut(&victim).unwrap().stop_using();
        give(&mut game, victim, OFF_HAND, &stored);
        raise(&mut game, victim);
        strike(&mut game, attacker, victim, 90.0);
        assert_eq!(health(&game, victim), 20.0, "{field}");
    }
}
