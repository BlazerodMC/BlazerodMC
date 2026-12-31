//! Zombies and villagers in a game.

use super::*;

/// A villager of `data` at `east`, `up` and `south` blocks from the player.
fn villager(game: &mut Game, player: i32, [east, up, south]: [f64; 3], data: &str) -> i32 {
    let [x, y, z] = game.players[&player].player.position;
    let line = format!(
        "summon villager {} {} {} {data}",
        x + east,
        y + up,
        z + south
    );
    run(game, &line);
    game.mobs().iter().last().unwrap().id
}

/// A game whose player no zombie wants.
fn unwatched() -> (Game, i32) {
    let (mut game, player) = ready();
    run(&mut game, "gamemode creative @a");
    (game, player)
}

fn ticks(game: &mut Game, count: u32) {
    for _ in 0..count {
        game.tick();
    }
}

const STILL: &str = "{NoAI:1b,PersistenceRequired:1b}";

#[test]
fn a_zombie_walks_up_to_a_villager_and_strikes_it() {
    let (mut game, player) = unwatched();
    let victim = villager(&mut game, player, [0.0, 0.0, 8.0], STILL);
    let id = summon(
        &mut game,
        player,
        [0.0, 0.0, 2.0],
        "{PersistenceRequired:1b}",
    );
    // The first blow: it would be dead after seven.
    let struck = (0..200).any(|_| {
        game.tick();
        mob(&game, victim).health < 20.0
    });
    assert!(struck, "{:?}", mob(&game, id).position);
    assert_eq!(mob(&game, id).hunt.target, Some(victim));
}

#[test]
fn the_blow_is_told_and_remembered() {
    let (mut game, player) = unwatched();
    let victim = villager(&mut game, player, [0.0, 0.0, 3.0], STILL);
    let id = summon(&mut game, player, [0.0, 0.0, 4.0], STILL);
    ticks(&mut game, 2);
    game.take_out(player);
    change(&mut game, id, |mob| mob.hunt.blow = Some(victim));
    game.mob_attacks();
    assert_eq!(mob(&game, victim).health, 17.0);
    let sent = packets(&mut game, player);
    assert!(
        sent.iter().any(|packet| packet.contains("SwingAnimation")),
        "{sent:?}"
    );
    // The villager knows who did it.
    assert_eq!(mob(&game, victim).attacker(), Some(id));
}

#[test]
fn a_burning_zombie_may_set_a_villager_alight() {
    let (mut game, player) = unwatched();
    run(&mut game, "difficulty hard");
    let victim = villager(&mut game, player, [0.0, 0.0, 3.0], STILL);
    let id = summon(&mut game, player, [0.0, 0.0, 4.0], STILL);
    ticks(&mut game, 2);
    let lit = (0..40).any(|_| {
        // Past the pause after a hit.
        ticks(&mut game, 11);
        change(&mut game, victim, |mob| mob.health = 20.0);
        change(&mut game, id, |mob| {
            mob.ignite(200);
            mob.hunt.blow = Some(victim);
        });
        game.mob_attacks();
        mob(&game, victim).fire > 0
    });
    assert!(lit);
}

#[test]
fn each_minds_the_other_kind_alone() {
    let (mut game, player) = unwatched();
    let one = villager(
        &mut game,
        player,
        [0.0, 0.0, 3.0],
        "{PersistenceRequired:1b}",
    );
    let two = villager(
        &mut game,
        player,
        [2.0, 0.0, 3.0],
        "{PersistenceRequired:1b}",
    );
    let id = summon(&mut game, player, [0.0, 0.0, 12.0], STILL);
    let other = summon(
        &mut game,
        player,
        [0.0, 0.0, 6.0],
        "{PersistenceRequired:1b}",
    );
    // Its villagers are looked for every ten ticks.
    ticks(&mut game, 11);
    let minded = |game: &Game, id| {
        let mut ids: Vec<_> = mob(game, id).others.iter().map(|one| one.id).collect();
        ids.sort_unstable();
        ids
    };
    // One without AI looks for nothing.
    assert!(minded(&game, id).is_empty());
    let zombies = minded(&game, one);
    assert!(
        zombies.contains(&other) && !zombies.contains(&two),
        "{zombies:?}"
    );
    let villagers = minded(&game, other);
    assert!(villagers.iter().all(|&found| found == one || found == two));
    assert!(!villagers.is_empty());
}

#[test]
fn a_villager_flees_a_zombie() {
    let (mut game, player) = unwatched();
    let one = villager(
        &mut game,
        player,
        [0.0, 0.0, 6.0],
        "{PersistenceRequired:1b}",
    );
    summon(&mut game, player, [0.0, 0.0, 3.0], STILL);
    let zombie = game.mobs().iter().last().unwrap().position;
    // Three blocks off at first; it gets past six while it panics, which no stroll is.
    let away = (0..200).any(|_| {
        game.tick();
        let them = mob(&game, one);
        let end = them.position;
        them.in_panic() && (end[0] - zombie[0]).hypot(end[2] - zombie[2]) > 6.0
    });
    assert!(away, "{zombie:?} {:?}", mob(&game, one).position);
}

#[test]
fn the_fire_aspect_of_its_weapon_sets_a_villager_alight() {
    let (mut game, player) = unwatched();
    let victim = villager(&mut game, player, [0.0, 0.0, 3.0], STILL);
    let sword = r#"{id:"minecraft:iron_sword",count:1,components:{"minecraft:enchantments":{"minecraft:fire_aspect":1}}}"#;
    let data = format!("{{NoAI:1b,PersistenceRequired:1b,equipment:{{mainhand:{sword}}}}}");
    let id = summon(&mut game, player, [0.0, 0.0, 4.0], &data);
    ticks(&mut game, 2);
    change(&mut game, id, |mob| mob.hunt.blow = Some(victim));
    game.mob_attacks();
    assert_eq!(mob(&game, victim).fire, 80);
}

#[test]
fn an_invulnerable_villager_is_left_alone() {
    let (mut game, player) = unwatched();
    let data = "{NoAI:1b,PersistenceRequired:1b,Invulnerable:1b}";
    villager(&mut game, player, [0.0, 0.0, 6.0], data);
    let id = summon(
        &mut game,
        player,
        [0.0, 0.0, 3.0],
        "{PersistenceRequired:1b}",
    );
    ticks(&mut game, 100);
    assert_eq!(mob(&game, id).hunt.target, None);
    assert!(mob(&game, id).others.is_empty());
}

#[test]
fn a_villager_minds_the_others_near_it() {
    let (mut game, player) = unwatched();
    let one = villager(
        &mut game,
        player,
        [0.0, 0.0, 3.0],
        "{PersistenceRequired:1b}",
    );
    let two = villager(&mut game, player, [2.0, 0.0, 3.0], STILL);
    let zombie = summon(&mut game, player, [0.0, 0.0, 9.0], STILL);
    ticks(&mut game, 25);
    let them = mob(&game, one);
    let friends: Vec<_> = them.kin.iter().map(|one| one.id).collect();
    assert_eq!(friends, [two]);
    // Filled again, not added to.
    let near: Vec<_> = them.others.iter().map(|one| one.id).collect();
    assert_eq!(near, [zombie]);
}
