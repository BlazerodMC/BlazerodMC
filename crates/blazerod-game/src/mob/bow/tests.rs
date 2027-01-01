use std::collections::HashMap;

use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::Tag;

use super::*;
use blazerod_worldgen::random::LegacyRandom;

use crate::mob::species::{SKELETON, SpawnRule};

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
    for x in -30..=30 {
        for z in -30..=30 {
            world.0.insert([x, -1, z], Block::STONE.default_state());
        }
    }
    world
}

fn walled(mut world: World) -> World {
    for z in -3..=3 {
        for y in 0..4 {
            world.0.insert([2, y, z], Block::STONE.default_state());
        }
    }
    world
}

fn player(east: f64, south: f64) -> Follower {
    Follower {
        id: 7,
        position: [0.5 + east, 0.0, 0.5 + south],
        eye_height: 1.62,
        yaw: 0.0,
        height: 1.8,
        width: 0.6_f32.into(),
        alive: true,
        attackable: true,
        visibility: 1.0,
        hands: [Item::AIR; 2],
        crouching: false,
        gilded: false,
        uuid: 0,
    }
}

fn skeleton() -> Mob {
    let mut mob = Mob::new(&SKELETON, 1, 2, [0.5, 0.0, 0.5]);
    mob.on_ground = true;
    mob.hunt.target = Some(7);
    mob
}

/// One tick of the goal.
fn tick(mob: &mut Mob, world: &World, player: Follower) {
    let players = [player];
    let seen = Seen {
        world,
        players: &players,
        others: &[],
        kin: &[],
        fluids: (0.0, 0.0),
        min_y: -64,
    };
    mob.shoot_at_target(&seen, &mut Collider::default(), 1.0);
}

/// It walks up until it has seen its target for a second within 15 blocks, then strafes.
#[test]
fn it_comes_into_range_then_strafes() {
    let world = floor();
    let mut mob = skeleton();
    for _ in 0..19 {
        tick(&mut mob, &world, player(12.0, 0.0));
        assert!(!mob.walk.done() && mob.walk.strafe.is_none());
    }
    tick(&mut mob, &world, player(12.0, 0.0));
    assert!(mob.walk.done() && mob.walk.strafe.is_some());
    // Too far, however long it is seen.
    for far in [player(15.1, 0.0), player(-15.1, 0.0), player(0.0, 15.1)] {
        let mut mob = skeleton();
        for _ in 0..40 {
            tick(&mut mob, &world, far);
        }
        assert!(mob.walk.strafe.is_none());
    }
}

/// Nearer than half its range it goes back, past about 13 blocks it comes on.
#[test]
fn it_keeps_its_distance() {
    let world = floor();
    for (far, forward) in [(7.4, -0.5), (13.1, 0.5)] {
        for [east, south] in [[far, 0.0], [-far, 0.0], [0.0, far], [0.0, -far]] {
            let mut mob = skeleton();
            mob.bow.backwards = forward > 0.0;
            for _ in 0..20 {
                tick(&mut mob, &world, player(east, south));
            }
            assert_eq!(mob.walk.strafe.map(|s| s[0]), Some(forward), "{far}");
        }
    }
    // Between the two it goes on as it was.
    for backwards in [false, true] {
        let mut mob = skeleton();
        mob.bow.backwards = backwards;
        for _ in 0..20 {
            tick(&mut mob, &world, player(10.0, 0.0));
        }
        let ahead = if backwards { -0.5 } else { 0.5 };
        assert_eq!(mob.walk.strafe.map(|s| s[0]), Some(ahead));
    }
}

/// The body turns towards the target by 30 degrees at most, either way round.
#[test]
fn it_turns_to_its_target() {
    let world = floor();
    // East is -90 degrees, west 90.
    for (east, turned) in [(10.0, 330.0), (-10.0, 30.0)] {
        let mut mob = skeleton();
        for _ in 0..20 {
            mob.yaw = 0.0;
            tick(&mut mob, &world, player(east, 0.0));
        }
        assert_eq!(mob.yaw, turned);
    }
}

/// The ticks, from the first, at which an arrow leaves.
fn shots(mob: &mut Mob, world: &World, ticks: u32) -> Vec<u32> {
    let mut at = Vec::new();
    for n in 1..=ticks {
        tick(mob, world, player(10.0, 0.0));
        if mob.bow.shot.take() == Some(7) {
            at.push(n);
        }
    }
    at
}

/// It draws for a second, lets go, and waits two more.
#[test]
fn it_shoots_every_three_seconds() {
    let world = floor();
    assert_eq!(shots(&mut skeleton(), &world, 140), [21, 81]);
    // On hard the wait is half.
    let mut mob = skeleton();
    assert_eq!(shots(&mut mob, &world, 21), [21]);
    mob.hasten_bow();
    assert_eq!(shots(&mut mob, &world, 50), [40]);
}

/// A bow drawn at one who hides is held three seconds, then lowered; none is drawn after.
#[test]
fn it_gives_up_on_a_hidden_target() {
    let (open, hidden) = (floor(), walled(floor()));
    let mut mob = skeleton();
    for _ in 0..5 {
        tick(&mut mob, &open, player(10.0, 0.0));
    }
    assert!(mob.bow.drawn.is_some());
    for _ in 0..60 {
        tick(&mut mob, &hidden, player(10.0, 0.0));
    }
    assert!(mob.bow.drawn.is_some() && mob.bow.shot.is_none());
    for _ in 0..30 {
        tick(&mut mob, &hidden, player(10.0, 0.0));
        assert_eq!(mob.bow.shot, None);
    }
    assert_eq!(mob.bow.drawn, None);
}

/// Lowered, a bow forgets all but a shot which is on its way.
#[test]
fn a_lowered_bow_starts_anew() {
    let world = floor();
    let mut mob = skeleton();
    mob.hunt.aggressive = true;
    for _ in 0..25 {
        tick(&mut mob, &world, player(10.0, 0.0));
    }
    mob.lower_bow();
    assert_eq!(mob.bow.shot, Some(7));
    assert!(!mob.hunt.aggressive && mob.bow.drawn.is_none());
    assert_eq!(
        (mob.bow.seen_for, mob.bow.wait, mob.bow.strafing),
        (0, -1, -1)
    );
}

/// A strafe goes sideways as well as ahead or back, whichever way it faces, at a quarter of
/// the speed; where there is no walking it goes straight ahead.
#[test]
fn a_strafe_moves_sideways() {
    let world = floor();
    let pushed = |world: &World, yaw: f32, asked: [f32; 2]| {
        let mut mob = skeleton();
        mob.yaw = yaw;
        mob.walk.strafe = Some(asked);
        mob.steer(world, false);
        assert_eq!(mob.walk.speed, 0.0625);
        mob.step_forward(1.0);
        let [x, _, z] = mob.velocity;
        [(x * 100.0).round() as i32, (z * 100.0).round() as i32]
    };
    // Facing south, then west.
    assert_eq!(pushed(&world, 0.0, [0.0, 0.5]), [50, 0]);
    assert_eq!(pushed(&world, 0.0, [-0.5, 0.0]), [0, -49]);
    assert_eq!(pushed(&world, 90.0, [0.0, 0.5]), [0, 50]);
    assert_eq!(pushed(&world, 90.0, [0.0, -0.5]), [0, -50]);
    assert_eq!(pushed(&World::default(), 0.0, [-0.5, 0.5]), [0, 98]);
}

#[test]
fn a_skeleton_knows_its_bow() {
    let mut mob = skeleton();
    assert!(!mob.holds_bow());
    (SKELETON.spawn.unwrap())(
        &mut mob,
        &mut LegacyRandom::new(0),
        0.0,
        &mut crate::mob::Pack::default(),
    );
    assert!(mob.holds_bow());
}

/// Hurt, it goes for who did it without calling the others, as only a zombie does.
#[test]
fn a_skeleton_calls_nobody() {
    let world = floor();
    let mut mob = skeleton();
    mob.hunt.target = None;
    mob.hurt_by(7);
    let players = [player(5.0, 0.0)];
    let seen = Seen {
        world: &world,
        players: &players,
        others: &[],
        kin: &[],
        fluids: (0.0, 0.0),
        min_y: -64,
    };
    mob.choose_target(&seen);
    assert_eq!((mob.hunt.target, mob.hunt.alarm), (Some(7), None));
}

/// Now and then it turns round: both ways are seen, and both at the distances which leave the
/// choice.
#[test]
fn it_changes_its_way_of_strafing() {
    let world = floor();
    let mut mob = skeleton();
    let mut ways = std::collections::BTreeSet::new();
    for _ in 0..1000 {
        tick(&mut mob, &world, player(10.0, 0.0));
        if let Some([forward, right]) = mob.walk.strafe.take() {
            ways.insert((forward > 0.0, right > 0.0));
        }
    }
    assert_eq!(ways.len(), 4);
}

/// What is left of a strafe fades by a fiftieth each tick.
#[test]
fn a_strafe_fades() {
    let mut mob = skeleton();
    mob.walk.side = 0.5;
    mob.steer(&floor(), false);
    assert_eq!(mob.walk.side, 0.49);
}

#[test]
fn what_a_skeleton_is() {
    assert!(SKELETON.burns_in_day && !SKELETON.peaceful);
    assert_eq!(SKELETON.spawn_rule, Some(SpawnRule::Monster));
    assert_eq!((SKELETON.max_health, SKELETON.follow_range), (20.0, 16.0));
    assert_eq!((SKELETON.speed, SKELETON.attack_damage), (0.25, 2.0));
    // It picks things up by the chance of the difficulty.
    let picks_up = |special| {
        let mut mob = skeleton();
        (SKELETON.spawn.unwrap())(
            &mut mob,
            &mut LegacyRandom::new(0),
            special,
            &mut crate::mob::Pack::default(),
        );
        mob.tag("CanPickUpLoot").cloned()
    };
    assert_eq!(picks_up(0.0), Some(Tag::Byte(0)));
    assert_eq!(picks_up(2.0), Some(Tag::Byte(1)));
}

/// Seen again or lost, the count starts anew.
#[test]
fn a_change_of_sight_starts_the_count_anew() {
    let (open, hidden) = (floor(), walled(floor()));
    let mut mob = skeleton();
    for _ in 0..10 {
        tick(&mut mob, &open, player(10.0, 0.0));
    }
    tick(&mut mob, &hidden, player(10.0, 0.0));
    assert_eq!(mob.bow.seen_for, -1);
    tick(&mut mob, &open, player(10.0, 0.0));
    assert_eq!(mob.bow.seen_for, 1);
}

/// Between half and most of its range it goes on as it was, close to either end of that too.
#[test]
fn near_the_ends_of_the_middle_it_goes_on() {
    let world = floor();
    for far in [8.0, 12.5] {
        for backwards in [false, true] {
            let mut mob = skeleton();
            mob.bow.backwards = backwards;
            for _ in 0..20 {
                tick(&mut mob, &world, player(far, 0.0));
            }
            assert_eq!(mob.bow.backwards, backwards, "{far}");
        }
    }
}

/// Ahead and aside at once push no harder than ahead alone.
#[test]
fn a_full_push_both_ways_is_shortened() {
    let mut mob = skeleton();
    (mob.walk.forward, mob.walk.side) = (1.0, 1.0);
    mob.step_forward(1.0);
    let [x, _, z] = mob.velocity;
    assert!((x.hypot(z) - 1.0).abs() < 1e-3, "{x} {z}");
}

#[test]
fn only_a_bow_is_a_bow() {
    let mut mob = skeleton();
    let mut stick = blazerod_nbt::Compound::new();
    stick.insert("id", Tag::String("minecraft:stick".into()));
    let mut equipment = blazerod_nbt::Compound::new();
    equipment.insert("mainhand", Tag::Compound(stick));
    mob.set_tag("equipment", Tag::Compound(equipment));
    assert!(!mob.holds_bow());
}
