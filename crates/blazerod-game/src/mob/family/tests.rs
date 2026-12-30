use std::collections::HashMap;

use blazerod_data::{Block, BlockState};

use super::*;
use crate::mob::COW;

struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

fn meadow() -> World {
    let mut world = World(HashMap::new());
    for x in -24..=24 {
        for z in -24..=24 {
            world
                .0
                .insert([x, -1, z], Block::GRASS_BLOCK.default_state());
        }
    }
    world
}

fn cow(age: i32, love: i32) -> Mob {
    let mut mob = Mob::new(&COW, 1, 2, [0.5, 0.0, 0.5]);
    mob.set_age(age);
    mob.love = love;
    mob.on_ground = true;
    mob
}

/// Another cow of this `id`, `east` blocks away.
fn other(id: i32, east: f64, change: impl Fn(&mut Kin)) -> Kin {
    let mut kin = Kin::of(&Mob::new(&COW, id, 3, [0.5 + east, 0.0, 0.5]));
    kin.in_love = true;
    change(&mut kin);
    kin
}

fn seen<'a>(world: &'a World, kin: &'a [Kin]) -> Seen<'a, World> {
    Seen {
        world,
        players: &[],
        kin,
        fluids: (0.0, 0.0),
        min_y: -64,
    }
}

fn partner(love: i32, kin: &[Kin]) -> Option<i32> {
    let world = meadow();
    let mut mob = cow(0, love);
    let found = mob.finds_partner(&seen(&world, kin));
    assert_eq!(found, mob.ai.mate.is_some());
    mob.ai.mate
}

#[test]
fn the_partner_is_the_nearest_in_love_within_eight_blocks_which_does_not_flee() {
    let near = |id, east| other(id, east, |_| {});
    assert_eq!(partner(600, &[near(5, 6.0), near(6, 3.0)]), Some(6));
    assert_eq!(partner(600, &[near(5, 8.0)]), Some(5));
    assert_eq!(partner(600, &[near(5, 8.1)]), None);
    assert_eq!(partner(0, &[near(5, 3.0)]), None);
    assert_eq!(partner(600, &[other(5, 3.0, |k| k.in_love = false)]), None);
    assert_eq!(partner(600, &[other(5, 3.0, |k| k.panicking = true)]), None);
}

#[test]
fn courting_goes_on_for_sixty_askings_while_the_partner_loves_and_does_not_flee() {
    let world = meadow();
    let goes_on = |courting, change: &dyn Fn(&mut Kin)| {
        let mut mob = cow(0, 0);
        (mob.ai.mate, mob.ai.courting) = (Some(5), courting);
        let mut kin = other(5, 30.0, |_| {});
        change(&mut kin);
        mob.goes_on_courting(&seen(&world, &[kin]))
    };
    assert!(goes_on(59, &|_| {}));
    assert!(!goes_on(60, &|_| {}));
    assert!(!goes_on(0, &|k| k.in_love = false));
    assert!(!goes_on(0, &|k| k.panicking = true));
    assert!(!goes_on(0, &|k| k.id = 6));
}

#[test]
fn a_birth_is_asked_after_thirty_askings_within_three_blocks() {
    let world = meadow();
    let asked = |courting, east| {
        let mut mob = cow(0, 600);
        (mob.ai.mate, mob.ai.courting) = (Some(5), courting);
        let kin = [other(5, east, |_| {})];
        mob.court(&seen(&world, &kin), &mut Collider::default(), 1.0);
        assert_eq!(mob.ai.courting, courting + 1);
        mob.bred_with
    };
    assert_eq!(asked(29, 2.9), Some(5));
    assert_eq!(asked(28, 2.9), None);
    assert_eq!(asked(29, 3.0), None);
}

#[test]
fn a_calf_follows_the_nearest_grown_one_of_its_box_from_three_blocks() {
    let world = meadow();
    let parent = |age, kin: &[Kin]| {
        let mut mob = cow(age, 0);
        mob.finds_parent(&seen(&world, kin));
        mob.ai.mate
    };
    let at = |id, east| other(id, east, |_| {});
    let calf = -24_000;
    assert_eq!(parent(calf, &[at(5, 7.0), at(6, 4.0)]), Some(6));
    assert_eq!(parent(0, &[at(5, 4.0)]), None);
    assert_eq!(parent(calf, &[other(5, 4.0, |k| k.grown = false)]), None);
    assert_eq!(parent(calf, &[at(5, 3.0)]), Some(5));
    assert_eq!(parent(calf, &[at(5, 2.9)]), None);
    // A grown one too near keeps a farther one from being chosen.
    assert_eq!(parent(calf, &[at(5, 2.0), at(6, 5.0)]), None);
    // Eight blocks beyond both boxes, a quarter and 0.45 of a block, across.
    assert_eq!(parent(calf, &[at(5, 8.6)]), Some(5));
    assert_eq!(parent(calf, &[at(5, 8.7)]), None);
    assert_eq!(parent(calf, &[at(5, -8.6)]), Some(5));
    assert_eq!(parent(calf, &[at(5, -8.7)]), None);
    let south = |z: f64| other(5, 0.0, |k| k.position[2] = 0.5 + z);
    assert_eq!(parent(calf, &[south(8.6)]), Some(5));
    assert_eq!(parent(calf, &[south(8.7)]), None);
    assert_eq!(parent(calf, &[south(-8.7)]), None);
    // Four blocks above the calf's head (0.7) and below its feet.
    let up = |y: f64| other(5, 4.0, |k| k.position[1] = y);
    assert_eq!(parent(calf, &[up(4.6)]), Some(5));
    assert_eq!(parent(calf, &[up(4.8)]), None);
    assert_eq!(parent(calf, &[up(-5.3)]), Some(5));
    assert_eq!(parent(calf, &[up(-5.5)]), None);
}

#[test]
fn a_calf_goes_on_following_between_three_and_sixteen_blocks() {
    let world = meadow();
    let goes_on = |age, east| {
        let mut mob = cow(age, 0);
        mob.ai.mate = Some(5);
        mob.goes_on_following(&seen(&world, &[other(5, east, |_| {})]))
    };
    assert!(goes_on(-100, 3.0));
    assert!(goes_on(-100, 16.0));
    assert!(!goes_on(-100, 2.9));
    assert!(!goes_on(-100, 16.1));
    assert!(!goes_on(0, 5.0));
}

#[test]
fn the_way_to_the_parent_is_looked_for_every_fifth_asking() {
    let world = meadow();
    let mut mob = cow(-24_000, 0);
    mob.ai.mate = Some(5);
    let mut ways = Vec::new();
    for asking in 0..11 {
        mob.walk.stop();
        let kin = [other(5, 6.0, |_| {})];
        mob.follow_parent(&seen(&world, &kin), &mut Collider::default(), 1.25);
        if !mob.walk.done() {
            ways.push(asking);
        }
    }
    assert_eq!(ways, [0, 5, 10]);
}
