mod tempt;

use std::collections::HashMap;

use blazerod_data::{Block, BlockState};

use super::*;
use crate::collision::Collider;
use crate::mob::{COW, Species};

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

/// Stone below height 0, `block` in the cells of heights 0 to `depth`.
fn world(block: Block, depth: i32) -> World {
    let mut world = World::default();
    for x in -2..=4 {
        for z in -2..=2 {
            world.0.insert([x, -1, z], Block::STONE.default_state());
            for y in 0..depth {
                world.0.insert([x, y, z], block.default_state());
            }
        }
    }
    world
}

/// A cow which strolls nowhere, so that only its looks are seen.
static STILL: Species = Species {
    lays: None,
    wool: false,
    goals: &[
        (0, Goal::Float),
        (6, Goal::LookAtPlayer(6.0)),
        (7, Goal::LookAround),
    ],
    ..COW
};

fn cow(height: f64) -> Mob {
    Mob::new(&STILL, 1, 2, [0.5, height, 0.5])
}

#[test]
fn a_cow_swims_up_and_stays_at_the_surface() {
    let pool = world(Block::WATER, 6);
    let mut collider = Collider::default();
    let (mut mob, mut still) = (cow(1.0), cow(1.0));
    still.no_ai = true;
    for _ in 0..200 {
        mob.tick(&pool, &mut collider, &[], -64);
        still.tick(&pool, &mut collider, &[], -64);
    }
    assert!(mob.position[1] > 4.0, "{:?}", mob.position);
    assert_eq!(still.position[1], 1.0);
}

fn player(east: f64) -> Follower {
    Follower {
        id: 9,
        position: [0.5 + east, 0.0, 0.5],
        eye_height: 1.62,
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
    }
}

/// The bits of the cow's goals which look.
const AT_PLAYER: u16 = 2;
const AROUND: u16 = 4;

/// The head of a cow and its goals in each of a minute of ticks, with a player `east` blocks to
/// the east.
fn looks(world: &World, east: f64) -> Vec<(f32, f32, u16)> {
    let mut mob = cow(0.0);
    let mut collider = Collider::default();
    (0..1200)
        .map(|_| {
            mob.tick(world, &mut collider, &[player(east)], -64);
            (mob.head_yaw, mob.pitch, mob.ai.running)
        })
        .collect()
}

/// How many ticks on end `goal` ran, each time it did and ended.
fn runs(seen: &[(f32, f32, u16)], goal: u16) -> Vec<usize> {
    let ran: Vec<bool> = seen
        .iter()
        .map(|&(.., running)| running & goal != 0)
        .collect();
    let mut lengths: Vec<usize> = ran.chunk_by(|a, b| a == b).map(<[bool]>::len).collect();
    lengths.pop();
    let first = usize::from(!ran[0]);
    lengths.into_iter().skip(first).step_by(2).collect()
}

/// How far `yaw`, which is not kept within a turn, is from `to`.
fn off(yaw: f32, to: f32) -> f32 {
    ((yaw - to).rem_euclid(360.0) + 180.0).rem_euclid(360.0) - 180.0
}

#[test]
fn a_cow_looks_at_a_player_it_sees_ten_degrees_a_tick() {
    let open = world(Block::AIR, 0);
    let near = looks(&open, 3.0);
    // 20 to 40 turns of the goal, each two ticks long.
    let looked = runs(&near, AT_PLAYER);
    assert!(looked.iter().all(|&n| n >= 40), "{looked:?}");
    assert!(looked.iter().any(|&n| n < 60), "{looked:?}");
    // To the east, and up to the eyes of the player, who stands higher.
    let at = near.iter().filter(|&&(yaw, pitch, running)| {
        running & AT_PLAYER != 0 && off(yaw, -90.0).abs() < 0.1 && pitch < -5.0
    });
    assert!(at.count() > 30);
    let turns = near.windows(2).map(|w| (w[1].0 - w[0].0).abs());
    assert!(turns.fold(0.0, f32::max) <= 10.001);
    // It takes the head from the goal which looks around, which cannot take it back.
    assert!(
        near.iter()
            .all(|&(.., running)| running != AT_PLAYER | AROUND)
    );
    let taken = |w: &[(f32, f32, u16)]| w[0].2 == AROUND && w[1].2 == AT_PLAYER;
    assert!(near.windows(2).any(taken));
    // Too far, then behind a wall.
    assert_eq!(runs(&looks(&open, 8.0), AT_PLAYER), Vec::<usize>::new());
    let mut walled = world(Block::AIR, 0);
    for y in 0..3 {
        for z in -2..=2 {
            walled.0.insert([2, y, z], Block::STONE.default_state());
        }
    }
    assert_eq!(runs(&looks(&walled, 3.0), AT_PLAYER), Vec::<usize>::new());
}

#[test]
fn a_cow_alone_looks_around() {
    let seen = looks(&world(Block::AIR, 0), 100.0);
    let away = seen.iter().filter(|s| off(s.0, 0.0).abs() > 30.0).count();
    assert!(away > 20, "{away}");
    // 20 to 39 ticks, counted every tick.
    let looked = runs(&seen, AROUND);
    assert!(looked.iter().all(|&n| n >= 20), "{looked:?}");
    assert!(looked.iter().any(|&n| n < 32), "{looked:?}");
}

#[test]
fn a_head_with_nothing_to_look_at_comes_back_to_the_body() {
    let mut mob = cow(0.0);
    (mob.head_yaw, mob.pitch) = (45.0, 30.0);
    mob.turn_head();
    assert_eq!((mob.head_yaw, mob.pitch), (35.0, 0.0));
}

#[test]
fn the_body_follows_the_head_then_faces_where_it_stays() {
    let mut mob = cow(0.0);
    mob.head_yaw = 90.0;
    mob.turn_body(false);
    assert_eq!(mob.control.body_yaw, 15.0);
    for _ in 0..10 {
        mob.turn_body(false);
    }
    assert_eq!(mob.control.body_yaw, 15.0);
    mob.turn_body(false);
    assert_eq!(mob.control.body_yaw, 22.5);
    for _ in 0..9 {
        mob.turn_body(false);
    }
    assert_eq!(mob.control.body_yaw, 90.0);
    // Walking, the body faces the way, and the head stays within 75 degrees of it.
    (mob.yaw, mob.head_yaw) = (10.0, 200.0);
    mob.turn_body(true);
    assert_eq!((mob.control.body_yaw, mob.head_yaw), (10.0, -65.0));
}

#[test]
fn a_cow_jumps_from_the_ground_and_not_again_for_ten_ticks() {
    let mut mob = cow(0.0);
    mob.on_ground = true;
    let up = |mob: &mut Mob, asked| {
        mob.body.velocity[1] = 0.0;
        mob.control.jump = asked;
        mob.jump((0.0, 0.0));
        mob.body.velocity[1]
    };
    assert_eq!(up(&mut mob, true), f64::from(0.42_f32));
    for _ in 0..9 {
        assert_eq!(up(&mut mob, true), 0.0);
    }
    assert_eq!(up(&mut mob, true), f64::from(0.42_f32));
    // Letting go ends the wait.
    assert_eq!(up(&mut mob, false), 0.0);
    assert_eq!(up(&mut mob, true), f64::from(0.42_f32));
}

#[test]
fn a_head_turned_by_a_command_is_left_for_one_tick() {
    let mut mob = cow(0.0);
    let mut collider = Collider::default();
    let open = world(Block::AIR, 0);
    mob.head_yaw = 60.0;
    mob.control.hold();
    mob.tick(&open, &mut collider, &[], -64);
    assert_eq!(mob.head_yaw, 60.0);
    mob.tick(&open, &mut collider, &[], -64);
    assert_eq!(mob.head_yaw, 50.0);
}

/// Ticks of a cow with `players` around, until it looks at one; the yaw of its head then.
fn first_look(mob: &mut Mob, world: &World, players: &[Follower]) -> Option<f32> {
    let mut collider = Collider::default();
    for _ in 0..1200 {
        mob.tick(world, &mut collider, players, -64);
        if mob.ai.running & AT_PLAYER != 0 {
            for _ in 0..20 {
                mob.tick(world, &mut collider, players, -64);
            }
            return Some(mob.head_yaw);
        }
    }
    None
}

/// The 6 blocks are counted from the feet, not from the eyes.
#[test]
fn the_edge_of_the_sight_is_measured_from_the_feet() {
    let open = world(Block::AIR, 0);
    let at = |position: [f64; 3]| {
        let player = Follower {
            position,
            ..player(0.0)
        };
        first_look(&mut cow(0.0), &open, &[player])
    };
    assert!(at([6.45, 0.0, 0.5]).is_some(), "5.95 away, level");
    assert!(at([6.55, 0.0, 0.5]).is_none(), "6.05 away");
    assert!(
        at([0.5, 6.5, 0.5]).is_none(),
        "6.5 above, 5.2 from the eyes"
    );
    assert!(at([0.5, 5.9, 0.5]).is_some(), "5.9 above");
}

#[test]
fn the_nearest_player_is_looked_at() {
    let far = Follower {
        id: 8,
        ..player(-5.0)
    };
    for players in [[far, player(3.0)], [player(3.0), far]] {
        let yaw = first_look(&mut cow(0.0), &world(Block::AIR, 0), &players).unwrap();
        assert!(off(yaw, -90.0).abs() < 0.1, "{yaw}");
    }
}

#[test]
fn a_dying_cow_decides_nothing() {
    let mut mob = cow(0.0);
    mob.health = 0.0;
    assert_eq!(
        first_look(&mut mob, &world(Block::AIR, 0), &[player(3.0)]),
        None
    );
}

#[test]
fn a_cow_swims_up_in_lava_too() {
    let pool = world(Block::LAVA, 6);
    let mut collider = Collider::default();
    let mut mob = cow(1.0);
    for _ in 0..300 {
        mob.tick(&pool, &mut collider, &[], -64);
    }
    assert!(mob.position[1] > 4.0, "{:?}", mob.position);
}

#[test]
fn a_cow_read_from_a_file_has_its_body_turned_as_it_is() {
    let mut saved = cow(0.0);
    saved.yaw = 90.0;
    let back = Mob::load(1, &saved.save(), 2).unwrap();
    assert_eq!(back.control.body_yaw, 90.0);
}

/// A chance in 60 each time it is asked, and nothing once nobody is near for five seconds.
#[test]
fn a_stroll_begins_one_time_in_sixty() {
    let mut ground = World::default();
    for x in -12..=12 {
        for z in -12..=12 {
            ground
                .0
                .insert([x, -1, z], Block::GRASS_BLOCK.default_state());
        }
    }
    let seen = Seen {
        world: &ground,
        players: &[],
        others: &[],
        kin: &[],
        fluids: (0.0, 0.0),
        min_y: -64,
    };
    let mut mob = cow(0.0);
    let begins = |mob: &mut Mob| {
        (0..6000)
            .filter(|_| mob.may_start(Goal::Stroll(1.0), &seen))
            .count()
    };
    let count = begins(&mut mob);
    // One in sixty of six thousand is a hundred, and about half of the draws of spots find one.
    assert!((20..130).contains(&count), "{count}");
    mob.idle = 100;
    assert_eq!(begins(&mut mob), 0);
}

#[test]
fn a_stroll_ends_with_its_way_and_takes_it_along() {
    let ground = world(Block::GRASS_BLOCK, 0);
    let seen = Seen {
        world: &ground,
        players: &[],
        others: &[],
        kin: &[],
        fluids: (0.0, 0.0),
        min_y: -64,
    };
    let mut mob = Mob::new(&COW, 1, 2, [0.5, 0.0, 0.5]);
    let stroll = Goal::Stroll(1.0);
    mob.walk.way = vec![[1, 0, 0]];
    assert!(mob.goes_on(stroll, &seen));
    let at = COW.goals.iter().position(|goal| goal.1 == stroll).unwrap();
    mob.stop(at);
    assert!(mob.walk.done() && !mob.goes_on(stroll, &seen));
}

/// Its number, 5, is lower than that of the two looks: it takes the legs from the one which
/// holds them.
#[test]
fn a_stroll_takes_the_legs_from_looking_around() {
    let mut ground = World::default();
    for x in -12..=12 {
        for z in -12..=12 {
            ground
                .0
                .insert([x, -1, z], Block::GRASS_BLOCK.default_state());
        }
    }
    let seen = Seen {
        world: &ground,
        players: &[],
        others: &[],
        kin: &[],
        fluids: (0.0, 0.0),
        min_y: -64,
    };
    let at = |goal| COW.goals.iter().position(|one| one.1 == goal).unwrap();
    let (stroll, around) = (at(Goal::Stroll(1.0)), at(Goal::LookAround));
    let mut mob = Mob::new(&COW, 1, 2, [0.5, 0.0, 0.5]);
    mob.on_ground = true;
    mob.ai.running = 1 << around;
    mob.ai.look_time = i32::MAX;
    let mut collider = Collider::default();
    for _ in 0..2000 {
        mob.ticks = 0;
        mob.tick_goals(&seen, &mut collider);
        if mob.runs(stroll) {
            break;
        }
    }
    assert!(mob.runs(stroll) && !mob.runs(around));
}
