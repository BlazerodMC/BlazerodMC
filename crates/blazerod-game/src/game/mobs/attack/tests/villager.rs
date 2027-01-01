//! Zombies and villagers in a game.

use super::*;
use crate::collision::BlockView;
use crate::mob::Ask;
use crate::world_change::UPDATE_CLIENTS;
use blazerod_data::{Block, properties};
use blazerod_nbt::{Compound, Tag};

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

/// A wall too long to go around across the way south of the player, with a door of `door` in its middle.
fn wall_with(game: &mut Game, player: i32, door: &str) -> [i32; 3] {
    let [x, y, z] = game.players[&player]
        .player
        .position
        .map(|c| c.floor() as i32);
    let z = z + 6;
    run(
        game,
        &format!("fill {} {y} {z} {} {} {z} stone", x - 30, x + 30, y + 3),
    );
    run(
        game,
        &format!("setblock {x} {y} {z} {door}[half=lower,facing=south]"),
    );
    run(
        game,
        &format!("setblock {x} {} {z} {door}[half=upper,facing=south]", y + 1),
    );
    [x, y, z]
}

fn is_open(game: &Game, [x, y, z]: [i32; 3]) -> bool {
    let state = game.chunks.block_state(x, y, z).unwrap();
    state.get(blazerod_data::properties::OPEN) == Some(true)
}

/// A villager at `from` blocks south of the player, sent to `to` blocks south.
fn walks(door: &str, from: f64, to: f64) -> (bool, bool, f64) {
    let (mut game, player) = unwatched();
    let at = wall_with(&mut game, player, door);
    let id = villager(
        &mut game,
        player,
        [0.0, 0.0, from],
        "{PersistenceRequired:1b}",
    );
    ticks(&mut game, 5);
    let [x, y, z] = game.players[&player].player.position;
    let (mut opened, mut shut_after) = (false, false);
    for _ in 0..300 {
        change(&mut game, id, |mob| mob.send_to([x, y, z + to]));
        game.tick();
        opened |= is_open(&game, at);
        shut_after = opened && !is_open(&game, at);
    }
    (opened, shut_after, mob(&game, id).position[2] - z)
}

#[test]
fn a_villager_opens_a_door_goes_through_and_shuts_it() {
    for (door, from, to) in [
        ("oak_door", 3.0, 11.0),
        ("oak_door", 9.0, 1.0),
        ("waxed_oxidized_copper_door", 3.0, 11.0),
    ] {
        let (opened, shut, z) = walks(door, from, to);
        assert!(opened && shut, "{from} {to}: {opened} {shut} {z}");
        assert!((z - to).abs() < 2.0, "{from} {to}: {z}");
    }
}

#[test]
fn an_iron_door_stays_shut_and_stops_it() {
    let (opened, _, z) = walks("iron_door", 3.0, 11.0);
    assert!(!opened && z < 6.0, "{opened} {z}");
}

#[test]
fn a_zombie_notices_a_villager_far_off() {
    let (mut game, player) = unwatched();
    let victim = villager(&mut game, player, [0.0, 0.0, 24.0], STILL);
    let id = summon(
        &mut game,
        player,
        [0.0, 0.0, 2.0],
        "{PersistenceRequired:1b}",
    );
    // One chance in a few at each look: long enough that no seed misses them all.
    let noticed = (0..600).any(|_| {
        game.tick();
        mob(&game, id).hunt.target == Some(victim)
    });
    assert!(noticed);
    // It then looks for that one alone.
    let other = villager(&mut game, player, [2.0, 0.0, 2.0], STILL);
    ticks(&mut game, 20);
    let minded: Vec<_> = mob(&game, id).others.iter().map(|one| one.id).collect();
    assert_eq!(minded, [victim], "not {other}");
}

#[test]
fn a_dying_villager_is_not_minded() {
    let (mut game, player) = unwatched();
    let dying = villager(&mut game, player, [0.0, 0.0, 6.0], STILL);
    change(&mut game, dying, |mob| mob.health = 0.0);
    let id = summon(
        &mut game,
        player,
        [0.0, 0.0, 3.0],
        "{PersistenceRequired:1b}",
    );
    ticks(&mut game, 11);
    assert!(mob(&game, id).others.is_empty());
}

#[test]
fn a_burning_zombie_with_a_sword_passes_no_fire_on() {
    let (mut game, player) = unwatched();
    run(&mut game, "difficulty hard");
    let victim = villager(&mut game, player, [0.0, 0.0, 3.0], STILL);
    let sword = r#"{id:"minecraft:wooden_sword",count:1}"#;
    let data = format!("{{NoAI:1b,PersistenceRequired:1b,equipment:{{mainhand:{sword}}}}}");
    let id = summon(&mut game, player, [0.0, 0.0, 4.0], &data);
    ticks(&mut game, 2);
    for _ in 0..20 {
        ticks(&mut game, 11);
        change(&mut game, victim, |mob| mob.health = 20.0);
        change(&mut game, id, |mob| {
            mob.ignite(200);
            mob.hunt.blow = Some(victim);
        });
        game.mob_attacks();
        assert_eq!(mob(&game, victim).fire, 0);
    }
}

#[test]
fn a_villager_lives_by_the_hour_of_the_game() {
    let (mut game, player) = unwatched();
    let grown = villager(&mut game, player, [0.0, 0.0, 6.0], STILL);
    let grown_one = villager(
        &mut game,
        player,
        [2.0, 0.0, 6.0],
        "{PersistenceRequired:1b}",
    );
    let child = villager(
        &mut game,
        player,
        [-2.0, 0.0, 6.0],
        "{PersistenceRequired:1b,Age:-24000}",
    );
    ticks(&mut game, 30);
    assert!(mob(&game, grown_one).resting() && mob(&game, child).resting());
    run(&mut game, "time set 3000");
    ticks(&mut game, 30);
    assert!(!mob(&game, grown_one).resting() && !mob(&game, grown_one).playing());
    assert!(mob(&game, child).playing(), "{grown}");
}

#[test]
fn the_sky_is_seen_as_the_light_has_it() {
    let (mut game, player) = unwatched();
    let [x, y, z] = game.players[&player]
        .player
        .position
        .map(|c| c.floor() as i32);
    let sees = |game: &Game| crate::game::movement::View::new(&game.chunks).sees_sky([x, y, z]);
    assert!(sees(&game));
    let at = blazerod_world::ChunkPos {
        x: x >> 4,
        z: z >> 4,
    };
    let mut dark = (**game.chunks.get(at).unwrap()).clone();
    let light = std::sync::Arc::make_mut(&mut dark.light);
    light
        .sky
        .fill(blazerod_world::light::SectionLight::Uniform(14));
    game.chunks
        .lit(at, Ok(std::sync::Arc::new(dark)), true, false);
    assert!(!sees(&game));
}

#[test]
fn a_door_asked_for_twice_is_opened_once_and_heard() {
    let (mut game, player) = unwatched();
    let at = wall_with(&mut game, player, "oak_door");
    let id = villager(&mut game, player, [0.0, 0.0, 3.0], STILL);
    game.take_out(player);
    change(&mut game, id, |mob| mob.ask_for(at, 2));
    game.mob_attacks();
    assert!(is_open(&game, at));
    let sounds = |packet: &&String| packet.starts_with("Sound(");
    assert_eq!(packets(&mut game, player).iter().filter(sounds).count(), 1);
}

/// A villager saved asleep in a bed `east` blocks from the player, and where the bed is.
fn asleep_in_a_bed(game: &mut Game, player: i32, east: i32) -> (i32, [i32; 3]) {
    let [x, y, z] = game.players[&player]
        .player
        .position
        .map(|c| c.floor() as i32);
    let head = [x + east, y, z + 6];
    let state = Block::RED_BED.default_state();
    let state = state.set(properties::PART, properties::Part::Head).unwrap();
    let state = state.set(properties::OCCUPIED, true).unwrap();
    game.chunks.change_block(head, state, UPDATE_CLIENTS);
    let data = format!(
        "{{PersistenceRequired:1b,sleeping_pos:[I;{},{},{}]}}",
        head[0], head[1], head[2]
    );
    let at = [f64::from(east), 0.6875, 6.0];
    (villager(game, player, at, &data), head)
}

fn occupied(game: &Game, [x, y, z]: [i32; 3]) -> Option<bool> {
    game.chunks
        .block_state(x, y, z)
        .and_then(|state| state.get(properties::OCCUPIED))
}

#[test]
fn a_bed_is_free_again_once_its_sleeper_is_up() {
    let (mut game, player) = unwatched();
    run(&mut game, "time set 13000");
    let (id, head) = asleep_in_a_bed(&mut game, player, 3);
    ticks(&mut game, 30);
    assert_eq!(occupied(&game, head), Some(true));
    run(&mut game, "time set 1000");
    // Looked at as it gets up, before it walks anywhere.
    for _ in 0..30 {
        game.tick();
        if occupied(&game, head) == Some(false) {
            break;
        }
    }
    assert_eq!(occupied(&game, head), Some(false));
    assert!(mob(&game, id).asleep.is_none());
    // Beside the bed, not on it.
    let at = mob(&game, id).position;
    assert!(at.map(|c| c.floor() as i32) != head, "{at:?} {head:?}");
}

#[test]
fn a_bed_is_free_again_once_its_sleeper_dies() {
    let (mut game, player) = unwatched();
    run(&mut game, "time set 13000");
    let (_, head) = asleep_in_a_bed(&mut game, player, -3);
    ticks(&mut game, 2);
    assert_eq!(occupied(&game, head), Some(true));
    run(&mut game, "kill @e[type=villager]");
    assert_eq!(occupied(&game, head), Some(false));
}

/// A bed whose head is `east` blocks from the player, placed as a command would.
fn bed(game: &mut Game, player: i32, east: i32) -> [i32; 3] {
    let [x, y, z] = game.players[&player]
        .player
        .position
        .map(|c| c.floor() as i32);
    let head = [x + east, y, z + 6];
    run(
        game,
        &format!(
            "setblock {} {y} {} red_bed[part=foot,facing=east]",
            head[0] - 1,
            head[2]
        ),
    );
    run(
        game,
        &format!(
            "setblock {} {y} {} red_bed[part=head,facing=east]",
            head[0], head[2]
        ),
    );
    head
}

fn claimed(game: &Game, head: [i32; 3]) -> Option<bool> {
    let record = game.chunks.point_at(head)?;
    Some(record.free_tickets == 0)
}

fn home(game: &Game, id: i32) -> Option<[i32; 3]> {
    mob(game, id).brain.home
}

const AWAKE: &str = "{PersistenceRequired:1b}";

#[test]
fn a_villager_takes_a_bed_sleeps_in_it_and_gets_up_in_the_morning() {
    let (mut game, player) = unwatched();
    run(&mut game, "time set 1000");
    let head = bed(&mut game, player, 3);
    let id = villager(&mut game, player, [0.0, 0.0, 6.0], AWAKE);
    let mut heard = Vec::new();
    for _ in 0..80 {
        game.tick();
        heard.extend(packets(&mut game, player));
    }
    assert_eq!(home(&game, id), Some(head));
    assert_eq!(claimed(&game, head), Some(true));
    let happy = heard
        .iter()
        .filter(|one| one.contains("EntityEvent") && one.contains("event: 14"));
    assert_eq!(happy.count(), 1, "{heard:?}");
    // Nobody else gets it.
    let late = "{PersistenceRequired:1b,Tags:[late]}";
    let other = villager(&mut game, player, [0.0, 0.0, 8.0], late);
    ticks(&mut game, 80);
    assert_eq!(home(&game, other), None);
    run(&mut game, "kill @e[tag=late]");
    ticks(&mut game, 30);
    run(&mut game, "time set 13000");
    for _ in 0..600 {
        game.tick();
        if mob(&game, id).asleep.is_some() {
            break;
        }
    }
    assert_eq!(mob(&game, id).asleep, Some(head));
    assert_eq!(occupied(&game, head), Some(true));
    let asleep_at = mob(&game, id).position;
    assert_eq!(asleep_at[1], f64::from(head[1]) + 0.6875);
    // Small, and shown lying in that bed.
    assert_eq!(mob(&game, id).dimensions(), [0.2; 3]);
    let shown = format!("{:?}", crate::game::mobs::data(&mob(&game, id)));
    assert!(
        shown.contains("Sleeping") && shown.contains("OptionalBlockPos(Some"),
        "{shown}"
    );
    ticks(&mut game, 100);
    assert_eq!(mob(&game, id).asleep, Some(head), "it stays");
    run(&mut game, "time set 1000");
    for _ in 0..40 {
        game.tick();
        if mob(&game, id).asleep.is_none() {
            break;
        }
    }
    assert!(mob(&game, id).asleep.is_none());
    assert_eq!(occupied(&game, head), Some(false));
    // The bed stays its own.
    assert_eq!(home(&game, id), Some(head));
    assert_eq!(claimed(&game, head), Some(true));
}

#[test]
fn the_bed_of_a_dead_villager_is_free_for_another() {
    let (mut game, player) = unwatched();
    run(&mut game, "time set 1000");
    let head = bed(&mut game, player, 3);
    let id = villager(&mut game, player, [0.0, 0.0, 6.0], AWAKE);
    ticks(&mut game, 80);
    assert_eq!(home(&game, id), Some(head));
    run(&mut game, "kill @e[type=villager]");
    assert_eq!(claimed(&game, head), Some(false));
}

#[test]
fn a_bed_which_is_broken_is_forgotten_and_its_sleeper_gets_up() {
    let (mut game, player) = unwatched();
    run(&mut game, "time set 13000");
    let head = bed(&mut game, player, 3);
    let id = villager(&mut game, player, [1.0, 0.0, 6.0], AWAKE);
    for _ in 0..600 {
        game.tick();
        if mob(&game, id).asleep.is_some() {
            break;
        }
    }
    assert_eq!(mob(&game, id).asleep, Some(head));
    let [x, y, z] = head;
    run(&mut game, &format!("setblock {x} {y} {z} air"));
    ticks(&mut game, 5);
    assert!(mob(&game, id).asleep.is_none());
    assert_eq!(home(&game, id), None);
}

#[test]
fn the_bed_and_the_sleep_are_saved_with_the_villager() {
    let (mut game, player) = unwatched();
    run(&mut game, "time set 13000");
    let head = bed(&mut game, player, 3);
    let id = villager(&mut game, player, [1.0, 0.0, 6.0], AWAKE);
    for _ in 0..600 {
        game.tick();
        if mob(&game, id).asleep.is_some() {
            break;
        }
    }
    let saved = mob(&game, id).save();
    let back = Mob::load(99, &saved, 1).unwrap();
    assert_eq!(back.asleep, Some(head));
    assert_eq!(back.brain.home, Some(head));
    // One who has neither writes neither.
    let other = villager(&mut game, player, [0.0, 0.0, 9.0], STILL);
    let saved = mob(&game, other).save();
    assert!(saved.get("sleeping_pos").is_none());
    assert!(home_memory(&saved).is_none());
}

#[test]
fn a_hit_wakes_a_sleeper_which_stays_up_a_while() {
    let (mut game, player) = unwatched();
    run(&mut game, "time set 13000");
    let (id, head) = asleep_in_a_bed(&mut game, player, 3);
    ticks(&mut game, 2);
    game.entities.store.get_mut::<Mob>(id).unwrap().brain.home = Some(head);
    assert_eq!(mob(&game, id).asleep, Some(head));
    run(
        &mut game,
        "damage @e[type=villager,limit=1] 1 minecraft:generic",
    );
    assert!(mob(&game, id).asleep.is_none());
    assert_eq!(occupied(&game, head), Some(false));
    for _ in 0..90 {
        game.tick();
        assert!(mob(&game, id).asleep.is_none());
    }
}

/// `Brain.memories."minecraft:home".value`, as saved.
fn home_memory(saved: &Compound) -> Option<&Compound> {
    ["Brain", "memories", "minecraft:home", "value"]
        .into_iter()
        .try_fold(saved, |data, key| match data.get(key) {
            Some(Tag::Compound(next)) => Some(next),
            _ => None,
        })
}

#[test]
fn a_home_of_another_dimension_is_written_back_as_one() {
    let (mut game, player) = unwatched();
    let id = villager(&mut game, player, [0.0, 0.0, 6.0], STILL);
    let kept = game.entities.store.get_mut::<Mob>(id).unwrap();
    (kept.brain.home, kept.brain.home_in) = (Some([1, 2, 3]), 1);
    let saved = mob(&game, id).save();
    let memory = home_memory(&saved).unwrap();
    assert_eq!(memory.get("pos"), Some(&Tag::IntArray(vec![1, 2, 3])));
    let nether = Tag::String("minecraft:the_nether".into());
    assert_eq!(memory.get("dimension"), Some(&nether));
    let back = Mob::load(99, &saved, 1).unwrap();
    assert_eq!((back.brain.home, back.brain.home_in), (Some([1, 2, 3]), 1));
}

#[test]
fn one_who_lies_down_behind_a_door_shuts_it() {
    let (mut game, player) = unwatched();
    run(&mut game, "time set 13000");
    let door = wall_with(&mut game, player, "oak_door");
    let [x, y, z] = door;
    let head = [x, y, z + 1];
    for (part, z) in [("head", z + 1), ("foot", z + 2)] {
        run(
            &mut game,
            &format!("setblock {x} {y} {z} red_bed[part={part},facing=north]"),
        );
    }
    let id = villager(&mut game, player, [0.0, 0.0, 3.0], AWAKE);
    let mut opened = false;
    for _ in 0..600 {
        game.tick();
        opened |= is_open(&game, door);
        if mob(&game, id).asleep.is_some() {
            break;
        }
    }
    assert_eq!(mob(&game, id).asleep, Some(head));
    assert!(opened);
    ticks(&mut game, 3);
    assert!(!is_open(&game, door));
}

#[test]
fn a_bed_somebody_sleeps_in_keeps_its_claim_and_takes_no_second() {
    let (mut game, player) = unwatched();
    run(&mut game, "time set 13000");
    let (sleeper, head) = asleep_in_a_bed(&mut game, player, 3);
    let taken = game
        .chunks
        .take_point(head, 0, |_| true, |_, at| at == head);
    let other = villager(&mut game, player, [1.0, 0.0, 6.0], STILL);
    assert_eq!(taken, Some(head));
    game.mob_bed(other, Ask::Lie(head));
    assert!(mob(&game, other).asleep.is_none());
    assert_eq!(mob(&game, sleeper).asleep, Some(head));
    // Another gives it up: it stays claimed while somebody sleeps there.
    game.mob_bed(other, Ask::Forsake(head));
    assert_eq!(claimed(&game, head), Some(true));
    assert!(game.kick_sleeper(head));
    assert!(!game.kick_sleeper(head));
    game.mob_bed(other, Ask::Forsake(head));
    assert_eq!(claimed(&game, head), Some(false));
}

fn job_of(game: &Game, id: i32) -> &'static str {
    mob(game, id).profession()
}

#[test]
fn a_villager_takes_the_job_of_a_block_and_loses_it_with_the_block() {
    let (mut game, player) = unwatched();
    run(&mut game, "time set 1000");
    let [x, y, z] = game.players[&player]
        .player
        .position
        .map(|c| c.floor() as i32);
    let site = [x + 3, y, z + 6];
    let block = format!("setblock {} {y} {} composter", site[0], site[2]);
    run(&mut game, &block);
    let id = villager(&mut game, player, [-2.0, 0.0, 6.0], AWAKE);
    let mut heard = Vec::new();
    for _ in 0..400 {
        game.tick();
        heard.extend(packets(&mut game, player));
        if mob(&game, id).brain.job.is_some() {
            break;
        }
    }
    assert_eq!(mob(&game, id).brain.job, Some(site));
    assert_eq!(job_of(&game, id), "farmer");
    assert_eq!(claimed(&game, site), Some(true));
    let happy = |one: &&String| one.contains("EntityEvent") && one.contains("event: 14");
    assert_eq!(heard.iter().filter(happy).count(), 1, "{heard:?}");
    // Saved with it.
    let back = Mob::load(99, &mob(&game, id).save(), 1).unwrap();
    assert_eq!(back.brain.job, Some(site));
    assert_eq!(back.profession(), "farmer");
    // A claimed site is not offered, nor given to one who asks all the same.
    let free = crate::game::movement::View::new(&game.chunks).job_sites(site, 4, None);
    assert!(free.is_empty(), "{free:?}");
    let late = villager(&mut game, player, [0.0, 0.0, 9.0], STILL);
    game.mob_bed(late, Ask::ClaimJob(site));
    assert_eq!(mob(&game, late).brain.potential, None);
    // Nobody else takes the site.
    let other = villager(&mut game, player, [-2.0, 0.0, 8.0], AWAKE);
    ticks(&mut game, 100);
    assert_eq!(job_of(&game, other), "none");
    run(
        &mut game,
        &format!("setblock {} {y} {} air", site[0], site[2]),
    );
    ticks(&mut game, 10);
    assert_eq!(mob(&game, id).brain.job, None);
    assert_eq!(job_of(&game, id), "none");
}

#[test]
fn the_job_site_of_a_dead_villager_is_free_for_another() {
    let (mut game, player) = unwatched();
    run(&mut game, "time set 1000");
    let [x, y, z] = game.players[&player]
        .player
        .position
        .map(|c| c.floor() as i32);
    let site = [x + 2, y, z + 6];
    run(
        &mut game,
        &format!("setblock {} {y} {} lectern", site[0], site[2]),
    );
    let id = villager(&mut game, player, [0.0, 0.0, 6.0], AWAKE);
    for _ in 0..400 {
        game.tick();
        if mob(&game, id).brain.job.is_some() {
            break;
        }
    }
    assert_eq!(job_of(&game, id), "librarian");
    game.mob_bed(id, Ask::Release(site));
    assert_eq!(claimed(&game, site), Some(false));
    game.mob_bed(id, Ask::ClaimJob(site));
    assert_eq!(claimed(&game, site), Some(true));
    run(&mut game, "kill @e[type=villager]");
    assert_eq!(claimed(&game, site), Some(false));
}

#[test]
fn a_dead_villager_frees_no_bed_which_stands_where_its_job_was() {
    let (mut game, player) = unwatched();
    run(&mut game, "time set 1000");
    let head = bed(&mut game, player, 3);
    let taken = game
        .chunks
        .take_point(head, 0, |_| true, |_, at| at == head);
    assert_eq!(taken, Some(head));
    let id = villager(&mut game, player, [0.0, 0.0, 9.0], STILL);
    let dead = game.entities.store.get_mut::<Mob>(id).unwrap();
    (dead.brain.job, dead.brain.potential) = (Some(head), Some(head));
    run(&mut game, "kill @e[type=villager]");
    assert_eq!(claimed(&game, head), Some(true));
}
