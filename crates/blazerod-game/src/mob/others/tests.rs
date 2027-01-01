use std::collections::HashMap;

use blazerod_data::{Block, BlockState, Item};

use super::*;
use crate::mob::{VILLAGER, ZOMBIE};

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

/// A stone floor below height 0.
fn floor() -> World {
    let mut world = World::default();
    for x in -40..=40 {
        for z in -40..=40 {
            world.0.insert([x, -1, z], Block::STONE.default_state());
        }
    }
    world
}

/// A wall across the east of the middle, too high to see over.
fn walled() -> World {
    let mut world = floor();
    for y in 0..5 {
        for z in -40..=40 {
            world.0.insert([2, y, z], Block::STONE.default_state());
        }
    }
    world
}

fn seen<'a>(world: &'a World, players: &'a [Follower], others: &'a [Follower]) -> Seen<'a, World> {
    Seen {
        world,
        players,
        others,
        kin: &[],
        fluids: (0.0, 0.0),
        min_y: -64,
    }
}

/// Someone `east` and `south` blocks from the middle.
fn one(id: i32, east: f64, south: f64) -> Follower {
    Follower {
        id,
        position: [0.5 + east, 0.0, 0.5 + south],
        eye_height: 1.62,
        yaw: 0.0,
        height: 1.95,
        width: 0.6,
        alive: true,
        attackable: true,
        visibility: 1.0,
        hands: [Item::AIR; 2],
        crouching: false,
        gilded: false,
        uuid: 0,
    }
}

fn zombie() -> Mob {
    Mob::new(&ZOMBIE, 1, 2, [0.5, 0.0, 0.5])
}

fn villager() -> Mob {
    Mob::new(&VILLAGER, 1, 2, [0.5, 0.0, 0.5])
}

/// Many askings, one in five of which looks around.
fn ask(mob: &mut Mob, seen: &Seen<World>) -> Option<i32> {
    for _ in 0..200 {
        mob.choose_target(seen);
    }
    mob.hunt.target
}

#[test]
fn a_zombie_wants_the_nearest_villager_in_range_which_it_sees() {
    let world = floor();
    let two = [one(7, 0.0, -20.0), one(8, -10.0, 0.0)];
    assert_eq!(ask(&mut zombie(), &seen(&world, &[], &two)), Some(8));
    let far = [one(7, 36.0, 0.0)];
    assert_eq!(ask(&mut zombie(), &seen(&world, &[], &far)), None);
    let near = [one(7, 34.0, 0.0)];
    assert_eq!(ask(&mut zombie(), &seen(&world, &[], &near)), Some(7));
    let hidden = [one(7, 5.0, 0.0)];
    assert_eq!(ask(&mut zombie(), &seen(&walled(), &[], &hidden)), None);
}

#[test]
fn a_player_comes_before_a_villager() {
    let world = floor();
    let villagers = [one(7, 3.0, 0.0)];
    let players = [one(9, 0.0, 20.0)];
    let both = seen(&world, &players, &villagers);
    assert_eq!(ask(&mut zombie(), &both), Some(9));
    let mut mob = zombie();
    assert_eq!(ask(&mut mob, &seen(&world, &[], &villagers)), Some(7));
    assert_eq!(ask(&mut mob, &both), Some(9));
    // And a player is not left for a villager.
    assert_eq!(ask(&mut mob, &both), Some(9));
}

/// `mustSee` is false for a villager: once wanted, a wall does not hide it.
#[test]
fn a_villager_is_kept_out_of_sight_and_lost_out_of_range() {
    let mut mob = zombie();
    let near = [one(7, 5.0, 0.0)];
    assert_eq!(ask(&mut mob, &seen(&floor(), &[], &near)), Some(7));
    assert_eq!(ask(&mut mob, &seen(&walled(), &[], &near)), Some(7));
    let far = [one(7, 36.0, 0.0)];
    assert_eq!(ask(&mut mob, &seen(&floor(), &[], &far)), None);
}

/// Where it runs to, from the middle, over many draws.
fn flights(mob: &Mob, seen: &Seen<World>) -> Vec<[f64; 2]> {
    let mut mob = mob.clone();
    let spots = (0..100).filter_map(|_| mob.flight(seen));
    spots.map(|[x, _, z]| [x - 0.5, z - 0.5]).collect()
}

#[test]
fn a_villager_runs_away_from_a_zombie_close_by() {
    let world = floor();
    for [east, south] in [[4.0, 0.0], [-4.0, 0.0], [0.0, 4.0], [0.0, -4.0]] {
        let zombies = [one(7, east, south)];
        let spots = flights(&villager(), &seen(&world, &[], &zombies));
        assert!(spots.len() > 90, "{}", spots.len());
        // Never towards it, and far.
        let away = |[x, z]: &[f64; 2]| x * east + z * south <= 0.0;
        assert!(spots.iter().all(away), "{east} {south}: {spots:?}");
        assert!(spots.iter().any(|[x, z]| x.hypot(*z) > 8.0));
    }
}

#[test]
fn a_zombie_further_away_only_makes_it_shift() {
    let world = floor();
    let short = |spots: &[[f64; 2]]| spots.iter().all(|[x, z]| x.abs() <= 2.0 && z.abs() <= 2.0);
    // Past six blocks but within eight: a few steps.
    let zombies = [one(7, 7.0, 0.0)];
    let spots = flights(&villager(), &seen(&world, &[], &zombies));
    assert!(!spots.is_empty() && short(&spots), "{spots:?}");
    assert!(spots.iter().any(|[x, _]| *x > 0.0));
    // Past eight, or behind a wall: it does not care.
    let zombies = [one(7, 8.5, 0.0)];
    assert!(flights(&villager(), &seen(&world, &[], &zombies)).is_empty());
    let zombies = [one(7, 4.0, 0.0)];
    assert!(flights(&villager(), &seen(&walled(), &[], &zombies)).is_empty());
}

#[test]
fn a_hurt_villager_runs_from_who_hurt_it() {
    let world = floor();
    let players = [one(9, 0.0, -3.0)];
    let mut mob = villager();
    assert!(flights(&mob, &seen(&world, &players, &[])).is_empty());
    mob.remember_hit(true);
    mob.hurt_by(9);
    mob.brain.hurt_by.set(9);
    let spots = flights(&mob, &seen(&world, &players, &[]));
    assert!(spots.iter().all(|[_, z]| *z >= 0.0), "{spots:?}");
    assert!(spots.iter().any(|[x, z]| x.hypot(*z) > 8.0));
    // Hurt by nothing which is seen: a few steps.
    let spots = flights(&mob, &seen(&world, &[], &[]));
    assert!(!spots.is_empty());
    assert!(spots.iter().all(|[x, z]| x.abs() <= 2.0 && z.abs() <= 2.0));
}

/// `VillagerPanicTrigger` takes any hurt, a wall around the head too.
#[test]
fn a_villager_is_frightened_by_what_frightens_no_cow() {
    let mut mob = villager();
    mob.remember_hit(false);
    assert!(mob.frightened());
}
