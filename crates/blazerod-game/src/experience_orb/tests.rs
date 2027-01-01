//! `vectors.txt`: trajectories of vanilla's `ExperienceOrb.tick`, run on its classes outside the
//! repository with a level made of the listed blocks and players, and one generator (seed 42).
//! Doubles as their bits in hexadecimal.
//!
//! `block x y z state`, `orb id position velocity value age`, `player id position`, `tick n`
//! (ticks 0 to 3, then every tenth), `is id position velocity on_ground age count` for each orb
//! still there.

use std::collections::HashMap;

use blazerod_data::{Block, BlockState};
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::collision::Bounds;
use crate::entities::{Kind, Store};

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

#[derive(Default)]
struct Scenario {
    name: String,
    world: World,
    orbs: Store,
    followers: Vec<Follower>,
    collider: Collider,
    ticked: i64,
}

fn triple(words: &[&str]) -> [f64; 3] {
    [0, 1, 2].map(|a| f64::from_bits(u64::from_str_radix(words[a], 16).unwrap()))
}

fn number<T: std::str::FromStr<Err: std::fmt::Debug>>(word: &str) -> T {
    word.parse().unwrap()
}

type Seen = (i32, [u64; 3], [u64; 3], bool, i32, i32);

fn tick(scenario: &mut Scenario, random: &mut LegacyRandom) {
    let around = Surroundings {
        followers: &scenario.followers,
        min_y: -64,
        max_y: 319,
        game_time: 0,
        targets: &Default::default(),
        darken: 0,
        sea_level: 63,
        fast_lava: false,
        griefing: true,
        cramming: 24,
        peaceful: false,
        difficulty: 2,
        simulated: &|_| true,
    };
    let Scenario {
        world,
        orbs,
        collider,
        ..
    } = scenario;
    orbs.tick(world, collider, random, &around, |_| true);
    orbs.sweep(|_| {});
    scenario.ticked += 1;
}

#[test]
fn orbs_move_follow_and_merge_as_in_vanilla() {
    let mut scenario = Scenario::default();
    let mut random = LegacyRandom::new(42);
    let mut expected: Vec<Seen> = Vec::new();
    let mut compared = 0;
    let lines = include_str!("vectors.txt").lines().chain(["scenario end"]);
    for line in lines {
        let words: Vec<&str> = line.split(' ').collect();
        if matches!(words[0], "scenario" | "tick") && !expected.is_empty() {
            let found: Vec<Seen> = scenario
                .orbs
                .of::<ExperienceOrb>()
                .iter()
                .map(|orb| {
                    let position = orb.position.map(f64::to_bits);
                    let velocity = orb.velocity.map(f64::to_bits);
                    (
                        orb.id,
                        position,
                        velocity,
                        orb.on_ground,
                        orb.age,
                        orb.count,
                    )
                })
                .collect();
            let at = (&scenario.name, scenario.ticked - 1);
            assert_eq!(found, expected, "scenario and tick {at:?}");
            compared += expected.len();
            expected.clear();
        }
        match words[0] {
            "scenario" => {
                scenario = Scenario {
                    name: words[1].to_owned(),
                    ..Scenario::default()
                };
                random = LegacyRandom::new(42);
            }
            "block" => {
                let at = [1, 2, 3].map(|a| number(words[a]));
                let state = BlockState::from_id(number(words[4])).unwrap();
                scenario.world.0.insert(at, state);
            }
            "orb" => {
                let position = triple(&words[2..]);
                let mut orb = ExperienceOrb::new(number(words[1]), 0, position, number(words[8]));
                orb.velocity = triple(&words[5..]);
                orb.age = number(words[9]);
                scenario.orbs.insert(orb);
            }
            "player" => scenario.followers.push(Follower {
                id: number(words[1]),
                position: triple(&words[2..]),
                eye_height: f64::from(1.62_f32),
                yaw: 0.0,
                alive: true,
                height: 1.8,
                width: 0.6_f32.into(),
                attackable: true,
                visibility: 1.0,
                hands: [blazerod_data::Item::AIR; 2],
                crouching: false,
                gilded: false,
                uuid: 0,
            }),
            "tick" => {
                while scenario.ticked <= number(words[1]) {
                    tick(&mut scenario, &mut random);
                }
            }
            "is" => expected.push((
                number(words[1]),
                triple(&words[2..]).map(f64::to_bits),
                triple(&words[5..]).map(f64::to_bits),
                words[8] == "1",
                number(words[9]),
                number(words[10]),
            )),
            _ => {}
        }
    }
    assert!(compared > 1_000, "{compared} states compared");
}

/// `getExperienceValue`, and the orbs an amount makes.
#[test]
fn an_amount_is_cut_into_the_standard_values() {
    let cut: Vec<i32> = shares(5_000).collect();
    assert_eq!(cut, [2477, 2477, 37, 7, 1, 1]);
    assert_eq!([1, 3, 6, 7, 2476].map(value_of), [1, 3, 3, 7, 1237]);
    assert_eq!(shares(0).count() + shares(-5).count(), 0);
}

#[test]
fn a_new_orb_goes_up_and_to_the_side_asked_for() {
    let mut random = LegacyRandom::new(1);
    for id in 0..200 {
        let towards = [1.0, 0.0, 0.0];
        let orb = ExperienceOrb::thrown(id, 0, [0.0; 3], towards, 7, &mut random);
        let [x, y, z] = orb.velocity;
        assert!(
            x >= 0.0 && z.abs() <= 0.2 && y.abs() <= 0.4,
            "{:?}",
            orb.velocity
        );
        assert_eq!(orb.position, [0.25, 0.0, 0.0]);
        assert!((0.0..360.0).contains(&orb.yaw));
    }
}

/// `tryMergeToExisting`: one of the forty groups, the same value, within half a block.
#[test]
fn a_new_orb_joins_one_of_the_group_drawn() {
    let mut orbs = Store::default();
    for id in 0..40 {
        orbs.insert(ExperienceOrb::new(id, 0, [0.5; 3], 7));
    }
    let mut random = LegacyRandom::new(5);
    for _ in 0..100 {
        assert!(orbs.join_orb([0.5; 3], 7, &mut random));
    }
    assert_eq!(
        orbs.of::<ExperienceOrb>()
            .iter()
            .map(|orb| orb.count)
            .sum::<i32>(),
        140
    );
    assert!(!orbs.join_orb([0.5; 3], 3, &mut random));
    assert!(!orbs.join_orb([2.0, 0.5, 0.5], 7, &mut random));
}

#[test]
fn lava_throws_an_orb_up() {
    let mut scenario = Scenario::default();
    let lava = Block::LAVA.default_state();
    scenario.world.0.insert([0; 3], lava);
    scenario.orbs.insert(ExperienceOrb::new(1, 9, [0.5; 3], 7));
    tick(&mut scenario, &mut LegacyRandom::new(1));
    let orb = scenario.orbs.of::<ExperienceOrb>().iter().next().unwrap();
    assert!(orb.velocity[1] > 0.1 && orb.position[1] > 0.6, "{orb:?}");
}

#[test]
fn an_orb_keeps_what_its_file_says() {
    let mut orb = ExperienceOrb::new(1, 77, [1.5, 2.0, -3.5], 37);
    (orb.count, orb.age, orb.health) = (12, 300, 2);
    orb.velocity = [0.1, -0.2, 0.3];
    let mut data = orb.save();
    data.insert("CustomName", Tag::String("kept".into()));
    let read = ExperienceOrb::load(2, &data, 0).unwrap();
    assert_eq!((read.uuid, read.value, read.count), (77, 37, 12));
    assert_eq!((read.age, read.health), (300, 2));
    assert_eq!(read.position, orb.position);
    assert_eq!(read.velocity, orb.velocity);
    assert_eq!(read.save(), data);
    // Vanilla's defaults for what is missing, and what cannot be an orb.
    let mut bare = Compound::new();
    bare.insert("id", Tag::String("minecraft:experience_orb".into()));
    assert!(ExperienceOrb::load(1, &bare, 0).is_none());
    bare.insert("Pos", Tag::List(vec![Tag::Double(0.0); 3]));
    bare.insert("Count", Tag::Int(-3));
    let read = ExperienceOrb::load(1, &bare, 5).unwrap();
    assert_eq!(
        (read.uuid, read.value, read.count, read.health),
        (5, 0, 1, 5)
    );
    bare.insert("id", Tag::String("minecraft:item".into()));
    assert!(ExperienceOrb::load(1, &bare, 0).is_none());
}

#[test]
fn a_dead_player_who_is_nearest_keeps_the_others_from_being_followed() {
    let mut scenario = Scenario::default();
    scenario.orbs.insert(ExperienceOrb::new(1, 9, [0.5; 3], 7));
    scenario.followers = [(2, 2.0, false), (3, 4.0, true)]
        .map(|(id, x, alive)| Follower {
            id,
            position: [x, 0.0, 0.5],
            eye_height: 1.62,
            yaw: 0.0,
            alive,
            height: 1.8,
            width: 0.6_f32.into(),
            attackable: true,
            visibility: 1.0,
            hands: [blazerod_data::Item::AIR; 2],
            crouching: false,
            gilded: false,
            uuid: 0,
        })
        .to_vec();
    tick(&mut scenario, &mut LegacyRandom::new(1));
    assert_eq!(
        scenario
            .orbs
            .of::<ExperienceOrb>()
            .iter()
            .next()
            .unwrap()
            .following,
        None
    );
    scenario.followers[0].alive = true;
    tick(&mut scenario, &mut LegacyRandom::new(1));
    assert_eq!(
        scenario
            .orbs
            .of::<ExperienceOrb>()
            .iter()
            .next()
            .unwrap()
            .following,
        Some(2)
    );
}

/// `merge`: the younger age stays.
#[test]
fn merged_orbs_take_the_younger_age() {
    let mut scenario = Scenario::default();
    for (id, age) in [(1, 500), (41, 100)] {
        let mut orb = ExperienceOrb::new(id, 0, [0.5; 3], 7);
        orb.age = age;
        scenario.orbs.insert(orb);
    }
    // They look for each other every 20 ticks.
    for _ in 0..20 {
        tick(&mut scenario, &mut LegacyRandom::new(1));
    }
    let left: Vec<_> = scenario
        .orbs
        .of::<ExperienceOrb>()
        .iter()
        .map(|o| (o.count, o.age))
        .collect();
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(left[0].0 == 2 && left[0].1 < 130, "{left:?}");
}

/// Vanilla's order of the sections, then that of arrival in one.
#[test]
fn the_orb_joined_is_the_first_vanilla_would_find() {
    let joined = |at: [f64; 3], positions: [[f64; 3]; 2]| {
        let mut orbs = Store::default();
        // Both of the group of 0.
        for (id, position) in [0, 40].into_iter().zip(positions) {
            orbs.insert(ExperienceOrb::new(id, 0, position, 7));
        }
        let mut random = LegacyRandom::new(5);
        while !orbs.join_orb(at, 7, &mut random) {}
        orbs.of::<ExperienceOrb>()
            .iter()
            .map(|orb| orb.count)
            .collect::<Vec<_>>()
    };
    // What is not negative in z, and in y, comes before what is.
    let z = [[0.5, 0.5, -0.2], [0.5, 0.5, 0.2]];
    assert_eq!(joined([0.5, 0.5, 0.0], z), [1, 2]);
    let y = [[0.5, -0.4, 0.5], [0.5, 0.1, 0.5]];
    assert_eq!(joined([0.5, 0.0, 0.5], y), [1, 2]);
    // x in increasing order.
    let x = [[0.2, 0.5, 0.5], [-0.2, 0.5, 0.5]];
    assert_eq!(joined([0.0, 0.5, 0.5], x), [1, 2]);
}

/// An orb which has come into a section last stays behind those there, sweeps included.
#[test]
fn a_sweep_keeps_the_order_of_arrival() {
    let mut scenario = Scenario::default();
    // Both of the group of 0, the first one comes into the section of the second.
    let mut first = ExperienceOrb::new(0, 0, [16.05, 0.5, 0.5], 7);
    first.velocity = [-0.1, 0.0, 0.0];
    first.no_gravity = true;
    let mut second = ExperienceOrb::new(40, 0, [15.5, 0.5, 0.5], 7);
    second.no_gravity = true;
    for orb in [first, second, ExperienceOrb::new(80, 0, [100.0; 3], 3)] {
        scenario.orbs.insert(orb);
    }
    // Before they would look for each other.
    for at in 0..3 {
        scenario.orbs.at_mut::<ExperienceOrb>(at).unwrap().ticks = 1;
    }
    tick(&mut scenario, &mut LegacyRandom::new(1));
    scenario.orbs.get_mut::<ExperienceOrb>(80).unwrap().removed = true;
    scenario.orbs.sweep(|_| {});
    let mut random = LegacyRandom::new(5);
    while !scenario.orbs.join_orb([15.8, 0.5, 0.5], 7, &mut random) {}
    let counts: Vec<_> = scenario
        .orbs
        .of::<ExperienceOrb>()
        .iter()
        .map(|orb| orb.count)
        .collect();
    assert_eq!(counts, [1, 2]);
}

#[test]
fn an_orb_without_gravity_floats() {
    let mut data = ExperienceOrb::new(1, 9, [0.5, 8.0, 0.5], 7).save();
    data.insert("NoGravity", Tag::Byte(1));
    let mut scenario = Scenario::default();
    scenario
        .orbs
        .insert(ExperienceOrb::load(1, &data, 0).unwrap());
    for _ in 0..40 {
        tick(&mut scenario, &mut LegacyRandom::new(1));
    }
    let orb = scenario.orbs.of::<ExperienceOrb>().iter().next().unwrap();
    assert_eq!((orb.position, orb.velocity), ([0.5, 8.0, 0.5], [0.0; 3]));
    assert_eq!(orb.save().get("NoGravity"), Some(&Tag::Byte(1)));
}

/// What a file holds cannot make an orb stay NaN, or be refused at the next reading.
#[test]
fn a_velocity_or_a_rotation_which_is_not_finite_is_zero() {
    let list = |v: &[f64]| Tag::List(v.iter().copied().map(Tag::Double).collect());
    let mut data = ExperienceOrb::new(1, 9, [0.5; 3], 7).save();
    data.insert("Motion", list(&[0.5, f64::NAN, 0.5]));
    data.insert("Rotation", list(&[1.0e300, 1.0e300]));
    let orb = ExperienceOrb::load(1, &data, 0).unwrap();
    assert_eq!((orb.velocity, orb.yaw), ([0.0; 3], 0.0));
    let again = ExperienceOrb::load(2, &orb.save(), 0).unwrap();
    assert_eq!(
        again.save().get("Rotation"),
        Some(&Tag::List(vec![Tag::Float(0.0); 2]))
    );
}

/// The sections looked at against a walk of all the orbs, with orbs on and across the borders,
/// moving, merging, removed and swept.
#[test]
fn what_an_area_touches_is_what_a_walk_of_all_orbs_finds() {
    let mut random = LegacyRandom::new(7);
    // Within a block of a section border, from -32 to 32.
    let near_border = |random: &mut LegacyRandom| {
        [0; 3].map(|_| {
            let border = f64::from(random.next_int_bounded(3) - 1) * 16.0;
            border + f64::from(random.next_int_bounded(9) - 4) * 0.25
        })
    };
    let mut scenario = Scenario::default();
    let mut id = 0;
    let mut touched = 0;
    for step in 0..300 {
        for _ in 0..8 {
            id += 1;
            let value = [1, 3, 7][random.next_int_bounded(3) as usize];
            let mut orb = ExperienceOrb::new(id, 0, near_border(&mut random), value);
            orb.velocity = [0; 3].map(|_| f64::from(random.next_float()) - 0.5);
            orb.no_gravity = random.next_int_bounded(2) == 0;
            scenario.orbs.insert(orb);
        }
        // Some are removed and still in the list, and swept only now and then.
        for entry in scenario.orbs.live_mut() {
            let Some(orb) = ExperienceOrb::of_mut(&mut entry.entity) else {
                continue;
            };
            orb.removed |= random.next_int_bounded(40) == 0;
        }
        if step % 3 == 0 {
            scenario.orbs.sweep(|_| {});
        }
        let around = Surroundings {
            followers: &[],
            min_y: -64,
            max_y: 319,
            game_time: step,
            targets: &Default::default(),
            darken: 0,
            sea_level: 63,
            fast_lava: false,
            griefing: true,
            cramming: 24,
            peaceful: false,
            difficulty: 2,
            simulated: &|_| true,
        };
        let Scenario {
            world,
            orbs,
            collider,
            ..
        } = &mut scenario;
        orbs.tick(world, collider, &mut random, &around, |_| true);
        for _ in 0..20 {
            let min = near_border(&mut random);
            let max = min.map(|c| c + f64::from(random.next_int_bounded(16)) * 0.25);
            let area = Bounds { min, max };
            let walked: Vec<i32> = orbs
                .of::<ExperienceOrb>()
                .iter()
                .filter(|orb| {
                    let bounds = orb.bounds();
                    let meet = (0..3).all(|a| bounds.min[a] < max[a] && bounds.max[a] > min[a]);
                    !orb.removed && meet
                })
                .map(|orb| orb.id)
                .collect();
            assert_eq!(
                orbs.orbs_touching(area),
                walked,
                "step {step}: {min:?} {max:?}"
            );
            touched += walked.len();
        }
    }
    assert!(touched > 1_000, "{touched} orbs found");
}
