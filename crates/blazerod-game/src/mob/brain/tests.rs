use std::collections::HashMap;

use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_nbt::Tag;

use super::villager::{KIND, SCAN, scheduled};
use super::*;
use crate::experience_orb::Follower;
use crate::mob::VILLAGER;
use crate::mob::family::Kin;

/// The slots of the villager's idle choices and of its looking about.
const IDLE: usize = 8;
const LOOK: usize = 13;

impl Mob {
    /// Keeps it from choosing anything to do while idle.
    fn rest(&mut self) {
        self.brain.running.resize(KIND.behaviours.len(), None);
        self.brain.running[IDLE] = Some(u32::MAX);
    }

    /// Keeps it from choosing anyone to look at.
    fn stare(&mut self) {
        self.brain.running.resize(KIND.behaviours.len(), None);
        // Idle, in panic, at rest and at play.
        for slot in [LOOK, LOOK + 1, LOOK + 3, LOOK + 4] {
            self.brain.running[slot] = Some(u32::MAX);
        }
    }
}

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }

    /// Under no block.
    fn sees_sky(&self, [x, y, z]: [i32; 3]) -> bool {
        !(y + 1..y + 20).any(|y| self.0.contains_key(&[x, y, z]))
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

fn villager() -> Mob {
    let mut mob = Mob::new(&VILLAGER, 1, 2, [0.5, 0.0, 0.5]);
    mob.on_ground = true;
    mob.day_time = 1000;
    mob
}

struct Around {
    world: World,
    players: Vec<Follower>,
    zombies: Vec<Follower>,
    kin: Vec<Kin>,
}

impl Around {
    fn new() -> Self {
        Self {
            world: floor(),
            players: Vec::new(),
            zombies: Vec::new(),
            kin: Vec::new(),
        }
    }

    fn seen(&self) -> Seen<'_, World> {
        Seen {
            world: &self.world,
            players: &self.players,
            others: &self.zombies,
            kin: &self.kin,
            fluids: (0.0, 0.0),
            min_y: -64,
        }
    }

    /// The brain alone for `ticks`: the body does not move.
    fn think(&self, mob: &mut Mob, ticks: u32) {
        let mut collider = Collider::default();
        for _ in 0..ticks {
            mob.ticks += 1;
            mob.tick_brain(&self.seen(), &mut collider);
        }
    }
}

/// A wall two blocks east, too high to see over.
fn wall(world: &mut World) {
    for y in 0..5 {
        for z in -8..=8 {
            world.0.insert([2, y, z], Block::STONE.default_state());
        }
    }
}

#[test]
fn a_zombie_in_sight_makes_it_panic_and_walk_away() {
    let mut around = Around::new();
    around.zombies = vec![one(7, 4.0, 0.0)];
    let mut mob = villager();
    around.think(&mut mob, SCAN);
    assert_eq!(mob.brain.activity, Activity::Panic);
    let to = mob.brain.walk_target.get().expect("a way out");
    let Aim::Spot([x, ..]) = to.aim else {
        panic!("{to:?}");
    };
    assert!(x <= 0.5 && to.speed == 0.75, "{x}");
    // Gone: calm again at the next reading.
    around.zombies.clear();
    around.think(&mut mob, SCAN);
    assert_eq!(mob.brain.activity, Activity::Idle);
}

#[test]
fn a_zombie_past_eight_blocks_or_hidden_leaves_it_calm() {
    let mut around = Around::new();
    around.zombies = vec![one(7, 8.5, 0.0)];
    let mut mob = villager();
    around.think(&mut mob, 3 * SCAN);
    assert_eq!(mob.brain.activity, Activity::Idle);
    around.zombies = vec![one(7, 4.0, 0.0)];
    wall(&mut around.world);
    around.think(&mut mob, 3 * SCAN);
    assert_eq!(mob.brain.activity, Activity::Idle);
}

/// One hit by the player `south` blocks off, after the hit itself has been forgotten.
fn hit_long_ago(around: &mut Around, south: f64) -> Mob {
    around.players = vec![one(9, 0.0, south)];
    let mut mob = villager();
    mob.remember_hit(true);
    mob.hurt_by(9);
    around.think(&mut mob, SCAN);
    assert_eq!(mob.brain.activity, Activity::Panic);
    mob.fear = 0;
    around.think(&mut mob, 10 * SCAN);
    mob
}

#[test]
fn it_stays_in_panic_while_the_one_who_hurt_it_is_within_six_blocks() {
    let mut around = Around::new();
    let mut mob = hit_long_ago(&mut around, 3.0);
    assert_eq!(mob.brain.activity, Activity::Panic);
    // It runs from them still.
    mob.brain.walk_target.erase();
    around.think(&mut mob, 1);
    let to = mob.brain.walk_target.get().expect("a way out");
    assert!(matches!(to.aim, Aim::Spot([_, _, z]) if z <= 0.5), "{to:?}");
    around.players = vec![one(9, 0.0, 7.0)];
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.activity, Activity::Idle);
    // And they are forgotten with the calm.
    assert_eq!(mob.brain.hurt_by.get(), None);
    around.players = vec![one(9, 0.0, 3.0)];
    around.think(&mut mob, 3 * SCAN);
    assert_eq!(mob.brain.activity, Activity::Idle);
}

#[test]
fn a_dead_or_gone_attacker_is_forgotten() {
    let mut around = Around::new();
    let mut mob = hit_long_ago(&mut around, 3.0);
    around.players[0].alive = false;
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.activity, Activity::Idle);
    let mut mob = hit_long_ago(&mut around, 3.0);
    around.players.clear();
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.activity, Activity::Idle);
}

#[test]
fn what_is_looked_at_is_dropped_out_of_sight() {
    let mut around = Around::new();
    around.players = vec![one(9, 4.0, 0.0)];
    let mut mob = villager();
    mob.stare();
    mob.brain.look_target.set(Aim::Body(9));
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.look_target.get(), Some(Aim::Body(9)));
    wall(&mut around.world);
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.look_target.get(), None);
}

#[test]
fn a_calm_one_strolls_and_rests_by_turns() {
    let around = Around::new();
    let mut mob = villager();
    let (mut strolled, mut rested) = (false, false);
    for _ in 0..600 {
        around.think(&mut mob, 1);
        match mob.brain.walk_target.get() {
            Some(target) => {
                assert!(matches!(target.aim, Aim::Spot(_)) && target.speed == 0.5);
                strolled = true;
                mob.brain.walk_target.erase();
            }
            None => rested |= mob.brain.running.get(IDLE).is_some_and(Option::is_some),
        }
    }
    assert!(strolled && rested);
}

#[test]
fn it_looks_at_those_near_and_no_further() {
    let mut around = Around::new();
    let mut mob = villager();
    let mut looked = |around: &Around| {
        let mut any = None;
        for _ in 0..600 {
            around.think(&mut mob, 1);
            any = any.or(mob.brain.look_target.get());
        }
        any
    };
    around.players = vec![one(9, 0.0, 9.0)];
    assert_eq!(looked(&around), None);
    around.players = vec![one(9, 0.0, 6.0)];
    assert_eq!(looked(&around), Some(Aim::Body(9)));
}

#[test]
fn it_walks_up_to_another_villager_and_stops_two_blocks_off() {
    let mut around = Around::new();
    let friend = Mob::new(&VILLAGER, 5, 3, [6.5, 0.0, 0.5]);
    around.kin = vec![Kin::of(&friend)];
    let mut mob = villager();
    let mut visits = false;
    for _ in 0..200 {
        around.think(&mut mob, 1);
        let to = mob
            .brain
            .walk_target
            .get()
            .filter(|to| to.aim == Aim::Body(5));
        // By either choice.
        assert!(to.is_none_or(|to| to.close == 2), "{to:?}");
        visits |= to.is_some();
    }
    assert!(visits);
    mob.position = [4.5, 0.0, 0.5];
    mob.rest();
    mob.walk_at(Aim::Body(5), 0.5, 2);
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.walk_target.get(), None);
}

#[test]
fn a_target_is_looked_at_for_a_while_only() {
    let mut around = Around::new();
    around.players = vec![one(9, 0.0, 6.0)];
    let mut mob = villager();
    mob.brain.look_target.set(Aim::Body(9));
    mob.stare();
    around.think(&mut mob, 44);
    assert_eq!(mob.brain.look_target.get(), Some(Aim::Body(9)));
    around.think(&mut mob, 48);
    assert_eq!(mob.brain.look_target.get(), None);
}

#[test]
fn one_saved_asleep_stays_until_something_frightens_it() {
    let mut around = Around::new();
    around.players = vec![one(9, 0.0, 3.0)];
    let mut mob = villager();
    mob.set_tag("VillagerXp", Tag::Int(3));
    lie(&mut around, &mut mob);
    mob.day_time = 13_000;
    around.think(&mut mob, 200);
    assert!(mob.brain.walk_target.get().is_none() && mob.brain.look_target.get().is_none());
    assert!(mob.brain.asks.is_empty());
    around.zombies = vec![one(7, 4.0, 0.0)];
    around.think(&mut mob, SCAN);
    assert_eq!(mob.brain.asks.first(), Some(&Ask::Rise([0, 0, 0])));
    assert_eq!(mob.tag("VillagerXp"), Some(&Tag::Int(3)));
    assert_eq!(mob.brain.activity, Activity::Panic);
}

#[test]
fn the_start_of_a_panic_drops_what_it_was_at() {
    let mut around = Around::new();
    around.players = vec![one(9, 0.0, 3.0)];
    let mut mob = villager();
    mob.brain.sense_in = vec![Some(1); 2];
    mob.stare();
    mob.rest();
    // Off the middle of any cell, so that nothing it chooses afterwards is the same.
    let spot = Aim::Spot([9.25, 0.0, 0.5]);
    mob.walk_at(spot, 0.5, 0);
    mob.brain.look_target.set(spot);
    mob.fear = 40;
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.activity, Activity::Panic);
    assert_ne!(mob.brain.look_target.get(), Some(spot));
    assert!(mob.brain.walk_target.get().is_none_or(|to| to.aim != spot));
}

#[test]
fn the_nearest_in_sight_is_the_one_looked_at_and_the_head_turns() {
    let mut around = Around::new();
    around.players = vec![one(8, 0.0, 6.0), one(9, 4.0, 0.0), one(10, 0.0, -5.0)];
    let mut mob = villager();
    let players = |around: &Around, mob: &Mob| {
        let all = around.players.iter();
        let all = all.map(|one| (one.id, one.position, one.eye_height));
        mob.nearest_of(&around.seen(), all)
    };
    assert_eq!(players(&around, &mob), Some(9));
    wall(&mut around.world);
    assert_eq!(players(&around, &mob), Some(10));
    mob.brain.look_target.set(Aim::Body(10));
    mob.stare();
    around.think(&mut mob, 1);
    assert_eq!(mob.control.looks_at().0, [0.5, 1.62, -4.5]);
}

#[test]
fn it_looks_away_and_back_by_turns() {
    let mut around = Around::new();
    around.players = vec![one(9, 0.0, 3.0)];
    let mut mob = villager();
    let mut stared = false;
    for _ in 0..600 {
        around.think(&mut mob, 1);
        stared |= mob.brain.running.get(LOOK).is_some_and(Option::is_some);
    }
    assert!(stared);
}

#[test]
fn a_memory_with_a_time_to_live_is_forgotten_at_its_end() {
    let mut memory = Memory::default();
    memory.set_for(7, 2);
    for left in [Some(7), Some(7), None] {
        memory.forget();
        assert_eq!(memory.get(), left);
    }
    memory.set_for(7, 0);
    memory.set(8);
    memory.forget();
    assert_eq!(memory.get(), Some(8));
}

#[test]
fn the_behaviours_of_a_kind_are_by_priority() {
    assert_eq!(KIND.sensors.len(), 2);
    assert!(KIND.behaviours.is_sorted_by_key(|&(priority, ..)| priority));
    assert!(matches!(
        KIND.behaviours[IDLE],
        (2, Activity::Idle, Behaviour::RunOne(_))
    ));
    assert!(matches!(
        KIND.behaviours[LOOK],
        (5, Activity::Idle, Behaviour::RunOne(_))
    ));
}

#[test]
fn every_choice_of_a_full_run_one_is_tried() {
    const FULL: &[(Behaviour, u8)] = &[(Behaviour::DoNothing(1, 1), 1); CHOICES];
    let mut mob = villager();
    let Behaviour::RunOne(choices) = one_of(FULL) else {
        panic!();
    };
    assert_eq!(mob.shuffled(choices).iter().flatten().count(), CHOICES);
}

/// An open door of `block` two blocks east.
fn doorway(world: &mut World, block: Block) -> [i32; 3] {
    let open = block.default_state().set(properties::OPEN, true).unwrap();
    world.0.insert([2, 0, 0], open);
    [2, 0, 0]
}

#[test]
fn a_door_behind_it_is_shut_unless_another_comes_through() {
    let mut around = Around::new();
    let at = doorway(&mut around.world, Block::OAK_DOOR);
    let mut mob = villager();
    let mind = |mob: &mut Mob, around: &Around, x: f64| {
        mob.position = [x, 0.0, 0.5];
        mob.walk_along(&[[3, 0, 0], [4, 0, 0]]);
        mob.brain.opened = vec![at];
        mob.brain.doors.clear();
        mob.mind_doors(&around.seen());
        assert!(mob.brain.opened.is_empty());
        mob.brain.doors.clone()
    };
    assert_eq!(mind(&mut mob, &around, 4.5), [(at, false)]);
    // Too far to matter.
    assert_eq!(mind(&mut mob, &around, 6.5), []);
    // Held by one who goes through it, not by one who only stands there.
    let mut other = Mob::new(&VILLAGER, 5, 3, [1.5, 0.0, 0.5]);
    around.kin = vec![Kin::of(&other)];
    assert_eq!(mind(&mut mob, &around, 4.5), [(at, false)]);
    other.walk_along(&[[1, 0, 0], at]);
    around.kin = vec![Kin::of(&other)];
    assert_eq!(mind(&mut mob, &around, 4.5), []);
    // Its way through shut: it opens it.
    around.kin.clear();
    let shut = Block::OAK_DOOR.default_state();
    around.world.0.insert(at, shut);
    mob.walk_along(&[[1, 0, 0], at]);
    mob.brain.doors.clear();
    mob.mind_doors(&around.seen());
    assert_eq!(mob.brain.doors, [(at, true)]);
    assert_eq!(mob.brain.opened, [at]);
}

#[test]
fn what_is_new_is_noticed_at_the_next_reading_only() {
    let mut around = Around::new();
    let mut mob = villager();
    mob.brain.sense_in = vec![Some(SCAN); 2];
    around.zombies = vec![one(7, 0.0, 3.0)];
    around.think(&mut mob, SCAN - 1);
    assert_eq!(mob.brain.activity, Activity::Idle);
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.activity, Activity::Panic);
}

#[test]
fn the_heavier_choices_mostly_come_first() {
    const LIGHT: Behaviour = Behaviour::DoNothing(1, 1);
    const HEAVY: Behaviour = Behaviour::DoNothing(2, 2);
    let mut mob = villager();
    let first = (0..200)
        .filter(|_| {
            let drawn = mob.shuffled(&[(LIGHT, 1), (HEAVY, 50)]);
            matches!(drawn[0], Some(Behaviour::DoNothing(2, 2)))
        })
        .count();
    assert!(first > 150, "{first}");
}

#[test]
fn a_way_is_dropped_once_walked_and_taken_again_as_the_target_moves() {
    let mut around = Around::new();
    let mut friend = Mob::new(&VILLAGER, 5, 3, [8.5, 0.0, 0.5]);
    around.kin = vec![Kin::of(&friend)];
    let mut mob = villager();
    mob.brain.sense_in = vec![Some(u32::MAX); 2];
    mob.rest();
    mob.stare();
    mob.walk_at(Aim::Body(5), 0.5, 2);
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.led, Some([8.5, 0.0, 0.5]));
    friend.position = [0.5, 0.0, 8.5];
    around.kin = vec![Kin::of(&friend)];
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.led, Some([0.5, 0.0, 8.5]));
    // Walked out: the target goes, and the way with it.
    mob.walk.stop();
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.walk_target.get(), None);
    // Reached before it is walked out: it stops.
    mob.walk_at(Aim::Body(5), 0.5, 2);
    around.think(&mut mob, 1);
    assert!(mob.walk.going().is_some());
    mob.position = [0.5, 0.0, 7.5];
    around.think(&mut mob, 1);
    assert_eq!(mob.walk.going(), None);
}

#[test]
fn a_flight_under_way_is_not_drawn_again() {
    let mut around = Around::new();
    around.zombies = vec![one(7, 0.0, 3.0)];
    let mut mob = villager();
    around.think(&mut mob, SCAN);
    assert_eq!(mob.brain.activity, Activity::Panic);
    let spot = Aim::Spot([9.25, 0.0, 0.5]);
    mob.walk_at(spot, 0.75, 0);
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.walk_target.get().map(|to| to.aim), Some(spot));
}

#[test]
fn an_open_door_ahead_is_not_its_to_shut() {
    let mut around = Around::new();
    let at = doorway(&mut around.world, Block::OAK_DOOR);
    let mut mob = villager();
    mob.walk_along(&[[1, 0, 0], at]);
    mob.mind_doors(&around.seen());
    assert!(mob.brain.opened.is_empty() && mob.brain.doors.is_empty());
    // The one it leaves is, open as it was.
    mob.walk_along(&[at, [3, 0, 0]]);
    mob.mind_doors(&around.seen());
    assert_eq!(mob.brain.opened, [at]);
}

#[test]
fn the_schedule_of_the_grown_and_of_children() {
    use Activity::{Idle, Meet, Play, Rest, Work};
    for (time, grown, child) in [
        (-1, Rest, Rest),
        (0, Rest, Rest),
        (9, Rest, Rest),
        (10, Idle, Idle),
        (1999, Idle, Idle),
        (2000, Work, Idle),
        (2999, Work, Idle),
        (3000, Work, Play),
        (5999, Work, Play),
        (6000, Work, Idle),
        (8999, Work, Idle),
        (9000, Meet, Idle),
        (9999, Meet, Idle),
        (10_000, Meet, Play),
        (10_999, Meet, Play),
        (11_000, Idle, Play),
        (11_999, Idle, Play),
        (12_000, Rest, Rest),
        (23_999, Rest, Rest),
        (24_010, Idle, Idle),
    ] {
        assert_eq!(scheduled(false, time), grown, "{time}");
        assert_eq!(scheduled(true, time), child, "{time}");
    }
}

#[test]
fn a_new_hour_is_read_after_a_second() {
    let around = Around::new();
    let mut mob = villager();
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.activity, Activity::Idle);
    mob.day_time = 12_000;
    around.think(&mut mob, 20);
    assert_eq!(mob.brain.activity, Activity::Idle);
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.activity, Activity::Rest);
    // Work and the meeting are idle to one with neither.
    for time in [2000, 9000] {
        mob.day_time = time;
        around.think(&mut mob, 21);
        assert_eq!(mob.brain.activity, Activity::Idle);
    }
}

/// How long a walk to a spot lasts, for one which never gets there.
fn walks_for(mob: &mut Mob, around: &Around) -> u32 {
    mob.rest();
    mob.brain.running.resize(KIND.behaviours.len(), None);
    mob.brain.running[LOOK + 5] = Some(u32::MAX);
    around.think(mob, 1);
    mob.walk_at(Aim::Spot([20.5, 0.0, 0.5]), 0.5, 0);
    let mut ticks = 0;
    while mob.brain.walk_target.is_set() && ticks < 300 {
        around.think(mob, 1);
        ticks += 1;
    }
    ticks
}

#[test]
fn a_child_at_play_gives_a_walk_up_sooner() {
    let around = Around::new();
    let grown = walks_for(&mut villager(), &around);
    assert!((150..=252).contains(&grown), "{grown}");
    let mut child = villager();
    child.set_age(-24_000);
    child.day_time = 3000;
    let played = walks_for(&mut child, &around);
    assert_eq!(child.brain.activity, Activity::Play);
    assert!((80..=122).contains(&played), "{played}");
}

/// Puts `mob` to sleep in a bed at the middle.
fn lie(around: &mut Around, mob: &mut Mob) {
    let bed = Block::RED_BED.default_state();
    around.world.0.insert([0, 0, 0], bed);
    mob.asleep = Some([0, 0, 0]);
    mob.position = [0.5, 0.6875, 0.5];
}

/// `PATH` absent: the sink of play and that of all day never run for one walk, whichever came
/// first.
#[test]
fn one_walk_runs_at_a_time() {
    let around = Around::new();
    let sinks = |mob: &Mob| {
        let all = villager::KIND.behaviours.iter().zip(&mob.brain.running);
        all.filter(|(one, on)| matches!(one.2, Behaviour::MoveToTarget(..)) && on.is_some())
            .count()
    };
    let mut child = villager();
    child.set_age(-24_000);
    child.day_time = 3000;
    child.walk_at(Aim::Spot([9.5, 0.0, 0.5]), 0.5, 0);
    around.think(&mut child, 1);
    assert_eq!(child.brain.activity, Activity::Play);
    assert_eq!(sinks(&child), 1);
    // One begun before the hour of play keeps its own time.
    let mut early = villager();
    early.set_age(-24_000);
    early.walk_at(Aim::Spot([30.5, 0.0, 0.5]), 0.01, 0);
    around.think(&mut early, 1);
    early.day_time = 3000;
    around.think(&mut early, 40);
    assert_eq!(early.brain.activity, Activity::Play);
    assert_eq!(sinks(&early), 1);
    let kept = KIND
        .behaviours
        .iter()
        .position(|one| matches!(one, (1, Activity::Core, Behaviour::MoveToTarget(..))));
    assert!(early.brain.running[kept.unwrap()].is_some());
}

/// Where it sets out to at night, over many ticks.
fn night_walks(around: &Around) -> Vec<[f64; 3]> {
    let mut mob = villager();
    mob.day_time = 13_000;
    let mut spots = Vec::new();
    for _ in 0..3000 {
        around.think(&mut mob, 1);
        if let Some(WalkTarget {
            aim: Aim::Spot(at),
            speed,
            ..
        }) = mob.brain.walk_target.get()
        {
            assert_eq!(speed, 0.5);
            spots.push(at);
            mob.brain.walk_target.erase();
        }
    }
    assert_eq!(mob.brain.activity, Activity::Rest);
    spots
}

#[test]
fn at_night_it_keeps_under_its_roof() {
    let mut around = Around::new();
    assert_eq!(night_walks(&around), Vec::<[f64; 3]>::new());
    // A roof from its own column east.
    for x in 0..=3 {
        for z in -3..=3 {
            around
                .world
                .0
                .insert([x, 3, z], Block::STONE.default_state());
        }
    }
    let spots = night_walks(&around);
    let near = spots
        .iter()
        .all(|&[x, y, z]| (x == 0.5 || x == 1.5) && y == -1.0 && [-0.5, 0.5, 1.5].contains(&z));
    assert!(near, "{spots:?}");
    for side in [[0.5, -0.5], [0.5, 1.5], [1.5, 0.5]] {
        assert!(spots.iter().any(|&[x, _, z]| [x, z] == side), "{side:?}");
    }
}

#[test]
fn a_panic_at_night_ends_in_rest() {
    let mut around = Around::new();
    around.zombies = vec![one(7, 4.0, 0.0)];
    let mut mob = villager();
    mob.day_time = 13_000;
    around.think(&mut mob, 3 * SCAN);
    assert_eq!(mob.brain.activity, Activity::Panic);
    around.zombies.clear();
    around.think(&mut mob, SCAN);
    assert_eq!(mob.brain.activity, Activity::Rest);
}

#[test]
fn one_saved_asleep_wakes_with_the_day() {
    let mut around = Around::new();
    let mut mob = villager();
    lie(&mut around, &mut mob);
    mob.day_time = 13_000;
    around.think(&mut mob, 100);
    assert!(mob.brain.asks.is_empty());
    mob.day_time = 1000;
    around.think(&mut mob, 21);
    assert_eq!(mob.brain.asks.first(), Some(&Ask::Rise([0, 0, 0])));
}

#[test]
fn a_door_on_its_step_is_asked_for_once_and_only_when_it_needs_it() {
    let mut around = Around::new();
    let shut = Block::OAK_DOOR.default_state();
    let at = [2, 0, 0];
    around.world.0.insert(at, shut);
    let mut mob = villager();
    mob.walk_along(&[at, [3, 0, 0]]);
    mob.mind_doors(&around.seen());
    mob.mind_doors(&around.seen());
    assert_eq!(mob.brain.doors, [(at, true)]);
    assert_eq!(mob.brain.opened, [at]);
    // Standing still, it minds none.
    let mut mob = villager();
    mob.rest();
    mob.walk_along(&[at, [3, 0, 0]]);
    around.think(&mut mob, 1);
    assert!(mob.brain.doors.is_empty());
    // Past a door shut already, nothing is asked.
    mob.walk_along(&[[3, 0, 0], [4, 0, 0]]);
    mob.position = [4.5, 0.0, 0.5];
    mob.brain.opened = vec![at];
    mob.mind_doors(&around.seen());
    assert!(mob.brain.doors.is_empty());
    // An open one is left so; a gate is no door.
    around
        .world
        .0
        .insert(at, shut.set(properties::OPEN, true).unwrap());
    mob.walk_along(&[at, [3, 0, 0]]);
    mob.mind_doors(&around.seen());
    assert!(mob.brain.doors.is_empty());
    around
        .world
        .0
        .insert(at, Block::OAK_FENCE_GATE.default_state());
    mob.brain.opened.clear();
    mob.walk_along(&[at, [3, 0, 0]]);
    mob.mind_doors(&around.seen());
    assert!(mob.brain.doors.is_empty() && mob.brain.opened.is_empty());
}

#[test]
fn a_door_is_not_held_from_far_and_only_villagers_open_them() {
    let mut around = Around::new();
    let at = doorway(&mut around.world, Block::OAK_DOOR);
    let mut other = Mob::new(&VILLAGER, 5, 3, [5.2, 0.0, 0.5]);
    other.walk_along(&[[1, 0, 0], at]);
    around.kin = vec![Kin::of(&other)];
    let mut mob = villager();
    mob.position = [4.5, 0.0, 0.5];
    mob.walk_along(&[[3, 0, 0], [4, 0, 0]]);
    mob.brain.opened = vec![at];
    mob.mind_doors(&around.seen());
    assert_eq!(mob.brain.doors, [(at, false)]);
    assert!(mob.gait().doors);
    let zombie = Mob::new(&crate::mob::ZOMBIE, 6, 4, [0.5, 0.0, 0.5]);
    assert!(!zombie.gait().doors);
}

#[test]
fn the_hour_is_read_before_anything_starts() {
    let around = Around::new();
    for seed in 0..40 {
        let mut mob = Mob::new(&VILLAGER, 1, seed, [0.5, 0.0, 0.5]);
        (mob.on_ground, mob.day_time) = (true, 13_000);
        around.think(&mut mob, 1);
        let running = &mob.brain.running;
        assert!(running[IDLE].is_none() && running[LOOK].is_none(), "{seed}");
    }
}

#[test]
fn calming_down_goes_straight_to_what_the_hour_asks_for() {
    let around = Around::new();
    let mut collider = Collider::default();
    let mut mob = villager();
    (mob.day_time, mob.ticks) = (13_000, 100);
    mob.brain.activity = Activity::Panic;
    mob.brain.scheduled_at = Some(0);
    let calm = villager::Behaviour::CalmDown;
    assert!(mob.villager_start(calm, &around.seen(), &mut collider));
    assert_eq!(mob.brain.activity, Activity::Rest);
}

#[test]
fn it_looks_for_a_roof_only_from_under_one_and_when_still() {
    let mut around = Around::new();
    let mut collider = Collider::default();
    let shelter = villager::Behaviour::Shelter;
    // A roof beside it only.
    around
        .world
        .0
        .insert([1, 3, 0], Block::STONE.default_state());
    let mut mob = villager();
    assert!(!mob.villager_start(shelter, &around.seen(), &mut collider));
    assert!(!mob.brain.walk_target.is_set());
    around
        .world
        .0
        .insert([0, 3, 0], Block::STONE.default_state());
    let spot = Aim::Spot([9.5, 0.0, 0.5]);
    mob.walk_at(spot, 0.5, 0);
    assert!(!mob.villager_start(shelter, &around.seen(), &mut collider));
    assert_eq!(mob.brain.walk_target.get().map(|to| to.aim), Some(spot));
    mob.brain.walk_target.erase();
    assert!(mob.villager_start(shelter, &around.seen(), &mut collider));
    assert!(mob.brain.walk_target.is_set());
}

#[test]
fn a_child_at_play_finds_things_to_do() {
    let around = Around::new();
    let mut child = villager();
    child.set_age(-24_000);
    child.day_time = 3000;
    let mut walks = 0;
    for _ in 0..1000 {
        around.think(&mut child, 1);
        walks += u32::from(child.brain.walk_target.is_set());
    }
    assert_eq!(child.brain.activity, Activity::Play);
    assert!(walks > 0);
}

#[test]
fn it_stands_by_the_one_who_trades_with_it() {
    let mut around = Around::new();
    around.players = vec![one(9, 0.0, 3.5)];
    let mut mob = villager();
    mob.customer = Some(9);
    around.think(&mut mob, 1);
    let target = mob.brain.walk_target.get().unwrap();
    assert_eq!(
        (target.aim, target.speed, target.close),
        (Aim::Body(9), 0.5, 2)
    );
    assert_eq!(mob.brain.look_target.get(), Some(Aim::Body(9)));
    // Through all the idle hour, nothing else takes it away.
    for _ in 0..600 {
        around.think(&mut mob, 1);
        assert_eq!(mob.brain.walk_target.get().unwrap().aim, Aim::Body(9));
    }
    mob.customer = None;
    around.think(&mut mob, 1);
    let aim = mob.brain.walk_target.get().map(|target| target.aim);
    assert_ne!(aim, Some(Aim::Body(9)));
}

#[test]
fn a_customer_is_followed_from_four_blocks_by_one_neither_hurt_nor_wet() {
    let mut around = Around::new();
    let follows = |around: &Around, hurt: u32, wet: f64| {
        let mut mob = villager();
        mob.customer = Some(9);
        mob.hurt_time = hurt;
        let mut seen = around.seen();
        seen.fluids.0 = wet;
        let mut collider = Collider::default();
        mob.ticks += 1;
        mob.tick_brain(&seen, &mut collider);
        let aim = mob.brain.walk_target.get().map(|target| target.aim);
        aim == Some(Aim::Body(9))
    };
    around.players = vec![one(9, 0.0, 4.0)];
    assert!(follows(&around, 0, 0.0));
    assert!(!follows(&around, 1, 0.0));
    assert!(!follows(&around, 0, 0.5));
    around.players = vec![one(9, 0.0, 4.1)];
    assert!(!follows(&around, 0, 0.0));
    around.players = vec![one(8, 0.0, 2.0)];
    assert!(!follows(&around, 0, 0.0));
}
