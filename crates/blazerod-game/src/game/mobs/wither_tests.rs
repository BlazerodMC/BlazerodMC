//! Wither skeletons.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, Item, MobEffect};

use super::husk_tests::{beside, ready, run, set, summon};
use super::*;
use crate::mob::WITHER_SKELETON;

#[test]
fn it_comes_with_a_stone_sword_and_strikes_twice_as_hard() {
    let (mut game, player) = ready("midnight", "spectator");
    let there = beside(&game, player, 0, 6);
    let id = summon(&mut game, "wither_skeleton", there, "");
    let mob = game.mobs().get(id).unwrap();
    assert_eq!(
        mob.equipped("mainhand").unwrap().kind.item,
        Item::STONE_SWORD
    );
    assert_eq!(mob.attack_damage(), 4.0);
    assert!(mob.species.fire_immune());
    assert!((mob.dimensions()[1] - 2.4).abs() < 1.0e-5);
}

#[test]
fn its_blow_withers_the_player_it_comes_for() {
    let (mut game, player) = ready("midnight", "survival");
    let there = beside(&game, player, 0, 4);
    summon(&mut game, "wither_skeleton", there, "");
    let withered = (0..400).any(|_| {
        game.tick();
        let playing = &game.players[&player].player;
        playing.effects.get(MobEffect::WITHER).is_some()
    });
    assert!(withered);
}

#[test]
fn neither_fire_nor_wither_takes_hold_of_it() {
    let (mut game, player) = ready("midnight", "spectator");
    let there = beside(&game, player, 0, 6);
    let id = summon(&mut game, "wither_skeleton", there, "{NoAI:1b}");
    let fire = DAMAGE_TYPE.registry.id("minecraft:in_fire").unwrap();
    assert!(!game.hurt_mob(id, fire, 1.0, None));
    run(
        &mut game,
        "effect give @e[type=wither_skeleton] minecraft:wither 30",
    );
    let mob = game.mobs().get(id).unwrap();
    assert!(mob.effects.get(MobEffect::WITHER).is_none());
}

#[test]
fn it_goes_after_a_piglin() {
    let (mut game, player) = ready("midnight", "spectator");
    let there = beside(&game, player, 0, 8);
    let id = summon(
        &mut game,
        "wither_skeleton",
        there,
        "{PersistenceRequired:1b}",
    );
    let other = [there[0] + 5, there[1], there[2]];
    let piglin = summon(
        &mut game,
        "piglin",
        other,
        "{NoAI:1b,PersistenceRequired:1b}",
    );
    let hunted = (0..200).any(|_| {
        game.tick();
        game.mobs().get(id).and_then(|mob| mob.hunt.target) == Some(piglin)
    });
    assert!(hunted);
}

/// Its skull falls one time in forty by a player, never without one.
#[test]
fn a_player_may_get_its_skull() {
    let (mut game, player) = ready("midnight", "creative");
    let there = beside(&game, player, 0, 6);
    let skulls = |game: &Game| {
        let items = game.items().iter();
        items
            .filter(|item| item.stack.kind.item == Item::WITHER_SKELETON_SKULL)
            .count()
    };
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    for _ in 0..40 {
        let id = summon(&mut game, "wither_skeleton", there, "");
        game.kill_mob(id);
    }
    assert_eq!(skulls(&game), 0);
    for _ in 0..600 {
        let id = summon(&mut game, "wither_skeleton", there, "");
        game.hurt_mob(id, kind, 1000.0, Some(player));
    }
    // 15 expected.
    assert!((3..=40).contains(&skulls(&game)), "{}", skulls(&game));
}

/// Two cells and a half tall: a way under a beam two cells up is none for it.
#[test]
fn it_needs_three_cells_to_walk_through() {
    let (mut game, player) = ready("midnight", "spectator");
    let at = beside(&game, player, 0, 6);
    set(&mut game, [at[0], at[1] + 2, at[2]], Block::STONE);
    let low = [
        f64::from(at[0]) + 0.5,
        f64::from(at[1]),
        f64::from(at[2]) + 0.5,
    ];
    assert!(game.hemmed(&WITHER_SKELETON, low));
    let size = [0.35, 2.4];
    let kind = crate::mob::path_kind_for_body(&game.chunks, at, size);
    assert!(kind < 0.0, "{kind}");
}
