use blazerod_data::Item;

use super::*;

/// Grass below height 0, and a cow standing at its middle.
fn meadow() -> (World, Mob) {
    let mut world = World::default();
    for x in -16..=16 {
        for z in -16..=16 {
            world
                .0
                .insert([x, -1, z], Block::GRASS_BLOCK.default_state());
        }
    }
    let mut mob = Mob::new(&COW, 1, 2, [0.5, 0.0, 0.5]);
    mob.on_ground = true;
    (world, mob)
}

/// A player `east` blocks away with `hands`.
fn holding(east: f64, hands: [Item; 2]) -> Follower {
    Follower {
        hands,
        ..player(east)
    }
}

const WHEAT: [Item; 2] = [Item::WHEAT, Item::AIR];

fn seen<'a>(world: &'a World, players: &'a [Follower]) -> Seen<'a, World> {
    Seen {
        world,
        players,
        others: &[],
        kin: &[],
        fluids: (0.0, 0.0),
        min_y: -64,
    }
}

fn follows(player: Follower) -> bool {
    let (world, mut mob) = meadow();
    mob.may_start(Goal::Tempt(1.25), &seen(&world, &[player]))
}

#[test]
fn wheat_in_either_hand_is_followed_and_nothing_else() {
    assert!(follows(holding(5.0, WHEAT)));
    assert!(follows(holding(5.0, [Item::AIR, Item::WHEAT])));
    assert!(!follows(holding(5.0, [Item::STICK, Item::AIR])));
    let dead = Follower {
        alive: false,
        ..holding(5.0, WHEAT)
    };
    assert!(!follows(dead));
}

#[test]
fn food_is_seen_from_ten_blocks_and_from_eight_on_a_player_who_crouches() {
    assert!(follows(holding(10.0, WHEAT)));
    assert!(!follows(holding(10.1, WHEAT)));
    let crouched = |east| Follower {
        crouching: true,
        gilded: false,
        uuid: 0,
        ..holding(east, WHEAT)
    };
    assert!(follows(crouched(8.0)));
    assert!(!follows(crouched(8.1)));
}

#[test]
fn the_nearest_player_with_food_is_the_one_followed() {
    let (world, mut mob) = meadow();
    let other = |id, east| Follower {
        id,
        ..holding(east, WHEAT)
    };
    let players = [other(1, 6.0), other(2, -4.0), other(3, 8.0)];
    assert!(mob.may_start(Goal::Tempt(1.25), &seen(&world, &players)));
    assert_eq!(mob.ai.tempter, Some(2));
}

#[test]
fn a_cow_walks_to_the_food_and_stops_short_of_it() {
    let (world, mut mob) = meadow();
    let players = [holding(8.0, WHEAT)];
    let mut collider = Collider::default();
    for _ in 0..200 {
        mob.tick(&world, &mut collider, &players, -64);
    }
    let away = (mob.position[0] - 8.5).hypot(mob.position[2] - 0.5);
    assert!((1.8..2.5).contains(&away), "{away}");
    assert!(mob.walk.done());
    // It looks at whom it follows.
    assert!(
        (mob.head_yaw.rem_euclid(360.0) - 270.0).abs() < 10.0,
        "{}",
        mob.head_yaw
    );
}

/// The way is not looked for again while the player stays in the same block.
#[test]
fn a_way_to_the_same_block_is_kept() {
    let (world, mut mob) = meadow();
    let mut collider = Collider::default();
    let sight = seen(&world, &[]);
    mob.walk_to(&sight, &mut collider, [8.2, 0.0, 0.5], 1.25);
    mob.walk.next = 2;
    let way = mob.walk.way.clone();
    mob.on_ground = true;
    mob.body.position[2] = 3.5;
    mob.walk_to(&sight, &mut collider, [8.8, 0.0, 0.5], 1.25);
    assert_eq!((&mob.walk.way, mob.walk.next), (&way, 2));
    mob.walk_to(&sight, &mut collider, [9.2, 0.0, 0.5], 1.25);
    assert_ne!(mob.walk.way, way);
}

/// `calmDown`: asked fifty times before it looks again.
#[test]
fn after_the_food_is_gone_the_cow_waits_before_it_follows_again() {
    let (world, mut mob) = meadow();
    let players = [holding(5.0, WHEAT)];
    let sight = seen(&world, &players);
    let at = COW
        .goals
        .iter()
        .position(|goal| goal.1 == Goal::Tempt(1.25))
        .unwrap();
    assert!(mob.may_start(Goal::Tempt(1.25), &sight));
    mob.walk.way = vec![[1, 0, 0]];
    mob.stop(at);
    assert!(mob.walk.done() && mob.ai.tempter.is_none());
    let asked = (1..100)
        .find(|_| mob.may_start(Goal::Tempt(1.25), &sight))
        .unwrap();
    assert_eq!(asked, 51);
}

/// The goal of a lower number takes the legs, and a fright is before food.
#[test]
fn food_takes_the_legs_from_a_stroll_and_a_fright_from_food() {
    let (world, mut mob) = meadow();
    let players = [holding(8.0, WHEAT)];
    let sight = seen(&world, &players);
    let at = |goal| COW.goals.iter().position(|one| one.1 == goal).unwrap();
    let (tempt, stroll) = (at(Goal::Tempt(1.25)), at(Goal::Stroll(1.0)));
    let mut collider = Collider::default();
    mob.walk.way = vec![[1, 0, 0]];
    // It takes the eyes too.
    let around = at(Goal::LookAround);
    mob.ai.running = 1 << stroll | 1 << around;
    mob.ticks = 0;
    mob.tick_goals(&sight, &mut collider);
    assert!(mob.runs(tempt) && !mob.runs(stroll) && !mob.runs(around));
    assert!(COW.goals[at(Goal::Panic(2.0))].0 < COW.goals[tempt].0);
}

/// `canUpdatePath`: no way is asked from the air, and the one walked goes on.
#[test]
fn a_cow_in_the_air_keeps_its_way() {
    let (world, mut mob) = meadow();
    let mut collider = Collider::default();
    let sight = seen(&world, &[]);
    mob.walk_to(&sight, &mut collider, [8.2, 0.0, 0.5], 1.25);
    let way = mob.walk.way.clone();
    mob.on_ground = false;
    mob.walk_to(&sight, &mut collider, [-8.2, 0.0, 0.5], 2.0);
    assert_eq!((&mob.walk.way, mob.walk.modifier), (&way, 1.25));
    assert!(!mob.walk.done());
}
/// `getMaxHeadYRot() + 20`: the head turns to the food by 95 degrees a tick, not by 10.
#[test]
fn the_head_turns_fast_to_the_food() {
    let (world, mut mob) = meadow();
    let players = [holding(8.0, WHEAT)];
    let mut collider = Collider::default();
    (mob.head_yaw, mob.control.body_yaw, mob.ticks) = (90.0, 90.0, 0);
    mob.tick_goals(&seen(&world, &players), &mut collider);
    mob.walk.stop();
    mob.turn_head();
    let turned = (mob.head_yaw - 90.0).abs();
    assert!((turned - 95.0).abs() < 0.1, "{turned}");
}

#[test]
fn a_tempted_cow_walks_faster_than_it_strolls() {
    let (world, mut mob) = meadow();
    let players = [holding(8.0, WHEAT)];
    let mut collider = Collider::default();
    mob.ticks = 0;
    mob.tick_goals(&seen(&world, &players), &mut collider);
    assert_eq!(mob.walk.modifier, 1.25);
}

/// A way kept takes the speed asked now, and one walked to its end is looked for again.
#[test]
fn a_kept_way_takes_the_new_speed_and_a_finished_one_is_not_kept() {
    let (world, mut mob) = meadow();
    let mut collider = Collider::default();
    let sight = seen(&world, &[]);
    mob.walk_to(&sight, &mut collider, [8.2, 0.0, 0.5], 1.25);
    mob.walk_to(&sight, &mut collider, [8.8, 0.0, 0.5], 2.0);
    assert_eq!(mob.walk.modifier, 2.0);
    mob.walk.next = mob.walk.way.len();
    mob.body.position[2] = 3.5;
    mob.walk_to(&sight, &mut collider, [8.2, 0.0, 0.5], 1.25);
    assert!(!mob.walk.done());
}

/// The looks at a player see a discreet one from as much less far.
#[test]
fn a_crouching_player_is_looked_at_from_less_far() {
    let (world, mob) = meadow();
    let looked = |east: f64, crouching| {
        let players = [Follower {
            crouching,
            gilded: false,
            uuid: 0,
            ..player(east)
        }];
        mob.nearest(6.0, &seen(&world, &players)).is_some()
    };
    assert!(looked(6.0, false) && !looked(6.1, false));
    assert!(looked(4.8, true) && !looked(4.9, true));
}

/// Tick after tick: it goes to the one with the food, looks at their eyes, and stops following
/// when the food is put away.
#[test]
fn a_cow_follows_the_one_with_food_until_it_is_put_away() {
    let (world, mut mob) = meadow();
    let empty = Follower {
        id: 1,
        ..holding(-3.0, [Item::AIR; 2])
    };
    let mut players = [empty, holding(8.0, WHEAT)];
    let mut collider = Collider::default();
    for _ in 0..200 {
        mob.tick(&world, &mut collider, &players, -64);
    }
    assert!(mob.position[0] > 5.0, "{:?}", mob.position);
    assert!(mob.pitch < -3.0, "{}", mob.pitch);
    players[1].hands = [Item::AIR; 2];
    players[1].position[0] = -7.5;
    for _ in 0..4 {
        mob.tick(&world, &mut collider, &players, -64);
    }
    assert_eq!(mob.ai.tempter, None);
}

/// Following takes the eyes as well as the legs: who looks at a player stops.
#[test]
fn food_takes_the_eyes_from_a_look_at_a_player() {
    let (world, mut mob) = meadow();
    let players = [holding(5.0, WHEAT)];
    let at = |goal| COW.goals.iter().position(|one| one.1 == goal).unwrap();
    let looking = at(Goal::LookAtPlayer(6.0));
    let mut collider = Collider::default();
    mob.ai.running = 1 << looking;
    mob.ai.look_at = Some(9);
    mob.ai.look_time = 100;
    mob.ticks = 0;
    mob.tick_goals(&seen(&world, &players), &mut collider);
    assert!(mob.runs(at(Goal::Tempt(1.25))) && !mob.runs(looking));
}
