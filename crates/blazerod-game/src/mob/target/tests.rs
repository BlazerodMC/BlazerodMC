use std::collections::HashMap;

use blazerod_data::{Block, BlockState, Item};

use super::*;
use crate::collision::Collider;
use crate::mob::{BREEZE, ZOMBIE};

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

fn zombie() -> Mob {
    Mob::new(&ZOMBIE, 1, 2, [0.5, 0.0, 0.5])
}

/// A player `east` blocks east and `south` blocks south of the zombie.
fn player(id: i32, east: f64, south: f64) -> Follower {
    Follower {
        id,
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

/// Whom the zombie wants after many askings, one in five of which looks around.
fn wanted(world: &World, players: &[Follower]) -> Option<i32> {
    let mut mob = zombie();
    for _ in 0..200 {
        mob.choose_target(&seen(world, players));
    }
    mob.hunt.target
}

#[test]
fn the_nearest_player_in_follow_range_is_wanted() {
    let world = floor();
    let two = [player(7, 20.0, 0.0), player(8, 0.0, -10.0)];
    assert_eq!(wanted(&world, &two), Some(8));
    let two = [player(7, -9.0, 0.0), player(8, 0.0, 10.0)];
    assert_eq!(wanted(&world, &two), Some(7));
    for (far, found) in [(34.9, Some(7)), (35.1, None)] {
        for (east, south) in [(far, 0.0), (-far, 0.0), (0.0, far), (0.0, -far)] {
            assert_eq!(wanted(&world, &[player(7, east, south)]), found, "{far}");
        }
    }
}

#[test]
fn one_who_cannot_be_hurt_is_not_wanted() {
    let spared = Follower {
        attackable: false,
        ..player(7, 3.0, 0.0)
    };
    assert_eq!(wanted(&floor(), &[spared]), None);
}

/// Sneaking and invisible ones are noticed from less far, and never missed within 2 blocks.
#[test]
fn visibility_shortens_the_range_down_to_two_blocks() {
    let world = floor();
    let at = |visibility, east| {
        let one = Follower {
            visibility,
            ..player(7, east, 0.0)
        };
        wanted(&world, &[one])
    };
    assert_eq!(at(0.8, 27.9), Some(7));
    assert_eq!(at(0.8, 28.1), None);
    assert_eq!(at(0.01, 1.9), Some(7));
    assert_eq!(at(0.01, 2.1), None);
}

fn wall(mut world: World) -> World {
    for z in -3..=3 {
        for y in 0..4 {
            world.0.insert([3, y, z], Block::STONE.default_state());
        }
    }
    world
}

#[test]
fn a_wall_hides_a_player() {
    assert_eq!(wanted(&wall(floor()), &[player(7, 6.0, 0.0)]), None);
}

/// A target out of sight is kept 60 ticks, one who struck first 300: one asking every other tick.
#[test]
fn an_unseen_target_is_kept_for_a_while() {
    let (open, hidden) = (floor(), wall(floor()));
    let players = [player(7, 6.0, 0.0)];
    let kept = |avenging: bool| {
        let mut mob = zombie();
        mob.hunt.target = Some(7);
        mob.hunt.avenging = avenging;
        let mut askings = 0;
        while mob.hunt.target.is_some() {
            mob.choose_target(&seen(&hidden, &players));
            askings += 1;
        }
        askings
    };
    assert_eq!(kept(false), 31);
    assert_eq!(kept(true), 151);
    // Seeing it starts the count again.
    let mut mob = zombie();
    mob.hunt.target = Some(7);
    for world in [&hidden, &open, &hidden] {
        for _ in 0..20 {
            mob.choose_target(&seen(world, &players));
        }
    }
    assert_eq!(mob.hunt.target, Some(7));
}

#[test]
fn a_target_which_left_or_cannot_be_hurt_is_dropped() {
    let world = floor();
    let after = |players: &[Follower]| {
        let mut mob = zombie();
        mob.hunt.target = Some(7);
        mob.hunt.avenging = true;
        mob.choose_target(&seen(&world, players));
        (mob.hunt.target, mob.hunt.avenging)
    };
    assert_eq!(after(&[player(7, 34.0, 0.0)]), (Some(7), true));
    assert_eq!(after(&[player(7, 36.0, 0.0)]), (None, false));
    assert_eq!(after(&[]), (None, false));
    let spared = Follower {
        attackable: false,
        ..player(7, 3.0, 0.0)
    };
    assert_eq!(after(&[spared]), (None, false));
}

/// The one who hurt it is taken at once, seen or not, over the one it had, and the others are
/// called; once for each hit, and not after 100 ticks.
#[test]
fn the_one_who_hurt_it_is_taken() {
    let hidden = wall(floor());
    let players = [player(7, -3.0, 0.0), player(8, 6.0, 0.0)];
    let mut mob = zombie();
    mob.hunt.target = Some(7);
    mob.hurt_by(8);
    mob.choose_target(&seen(&hidden, &players));
    assert_eq!((mob.hunt.target, mob.hunt.alarm), (Some(8), Some(8)));
    mob.hunt.alarm = None;
    mob.forget();
    mob.choose_target(&seen(&hidden, &players));
    assert_eq!(mob.hunt.alarm, None);
    for (late, taken) in [(100, Some(8)), (101, None)] {
        let mut mob = zombie();
        mob.hurt_by(8);
        mob.ticks = late;
        mob.choose_target(&seen(&hidden, &players));
        assert_eq!(mob.hunt.alarm, taken, "{late}");
    }
}

/// Its box grown by 0.83 sideways, not up or down, must meet that of the player.
#[test]
fn a_blow_reaches_from_box_to_box() {
    let mob = zombie();
    let within = |x: f64, y: f64, z: f64| {
        let one = Follower {
            position: [0.5 + x, y, 0.5 + z],
            ..player(7, 0.0, 0.0)
        };
        mob.within_reach(&one)
    };
    for side in [1.42, -1.42] {
        assert!(within(side, 0.0, 0.0) && within(0.0, 0.0, side));
        assert!(within(side, 0.0, side));
    }
    for side in [1.44, -1.44] {
        assert!(!within(side, 0.0, 0.0) && !within(0.0, 0.0, side));
    }
    assert!(within(0.0, 1.94, 0.0) && !within(0.0, 1.96, 0.0));
    assert!(within(0.0, -1.79, 0.0) && !within(0.0, -1.81, 0.0));
}

/// A blow every 20 ticks of the goal, its arms up half way to the next.
#[test]
fn it_strikes_once_a_second_and_raises_its_arms() {
    let world = floor();
    let players = [player(7, 1.0, 0.0)];
    let mut mob = zombie();
    mob.hunt.target = Some(7);
    let mut collider = Collider::default();
    let mut blows = Vec::new();
    let mut raised = Vec::new();
    for tick in 0..41 {
        mob.attack(&seen(&world, &players), &mut collider, 1.0, false);
        if mob.hunt.blow.take().is_some() {
            blows.push(tick);
        }
        raised.push(mob.hunt.aggressive);
    }
    assert_eq!(blows, [0, 20, 40]);
    // Ten ticks after a blow the next one is nearer than the last.
    assert!(!raised[10] && raised[11], "{raised:?}");
    assert!(!raised[20] && !raised[30] && raised[31], "{raised:?}");
}

/// Out of reach or behind a wall: no blow.
#[test]
fn no_blow_from_afar_or_through_a_wall() {
    let mut glass = floor();
    for y in 0..3 {
        glass.0.insert([1, y, 0], Block::STONE.default_state());
    }
    for (world, east) in [(floor(), 3.0), (glass, 1.4)] {
        let players = [player(7, east, 0.0)];
        let mut mob = zombie();
        mob.hunt.target = Some(7);
        mob.attack(
            &seen(&world, &players),
            &mut Collider::default(),
            1.0,
            false,
        );
        assert_eq!(mob.hunt.blow, None, "{east}");
    }
}

/// It walks to its target and stops by it, striking; a thousand ticks of the goals, not of one.
#[test]
fn a_zombie_walks_to_a_player_and_strikes() {
    let world = floor();
    let players = [player(7, 8.0, -6.0)];
    let mut mob = zombie();
    let mut collider = Collider::default();
    mob.on_ground = true;
    let struck = (0..600).any(|_| {
        mob.tick(&world, &mut collider, &players, -64);
        mob.hunt.blow.is_some()
    });
    assert!(struck, "{:?}", mob.position);
    let [x, _, z] = mob.position;
    assert!((x - 8.5).abs() < 2.0 && (z + 5.5).abs() < 2.0, "{x} {z}");
}

/// The shortest and the longest wait, in ticks of the goal, before the next way, for a player
/// `east` blocks away.
fn waits(east: f64, on_ground: bool) -> (i32, i32) {
    let world = floor();
    let players = [player(7, east, 0.0)];
    let mut collider = Collider::default();
    let drawn = (0..300).map(|seed| {
        let mut mob = Mob::new(&ZOMBIE, 1, seed, [0.5, 0.0, 0.5]);
        mob.on_ground = on_ground;
        mob.hunt.target = Some(7);
        mob.attack(&seen(&world, &players), &mut collider, 1.0, false);
        mob.hunt.recalc
    });
    let drawn: Vec<i32> = drawn.collect();
    (*drawn.iter().min().unwrap(), *drawn.iter().max().unwrap())
}

/// What bounds the ways searched: 4 to 10 ticks between two, 5 more past 16 blocks, 10 more
/// past 32, and 15 more when none was to be had.
#[test]
fn a_way_is_not_searched_again_at_once() {
    assert_eq!(waits(3.0, true), (4, 10));
    assert_eq!(waits(16.0, true), (4, 10));
    assert_eq!(waits(16.1, true), (9, 15));
    assert_eq!(waits(32.0, true), (9, 15));
    assert_eq!(waits(32.1, true), (14, 20));
    assert_eq!(waits(3.0, false), (19, 25));
}

/// A player who does not move: the way is looked at again by chance only, and the one walked
/// still counts as a way.
#[test]
fn the_way_to_the_same_cell_is_kept() {
    let world = floor();
    let players = [player(7, 8.0, 0.0)];
    let mut collider = Collider::default();
    let mut mob = zombie();
    mob.on_ground = true;
    mob.hunt.target = Some(7);
    let (mut searched, mut longest) = (0, 0);
    for _ in 0..2000 {
        let before = mob.hunt.recalc;
        mob.attack(&seen(&world, &players), &mut collider, 1.0, false);
        if mob.hunt.recalc > before {
            searched += 1;
            longest = longest.max(mob.hunt.recalc);
        }
    }
    assert!((10..150).contains(&searched), "{searched}");
    assert!(longest <= 10, "{longest}");
}

/// A player who runs about: a search every 4 to 10 ticks, never more often.
#[test]
fn a_moving_target_costs_a_search_every_few_ticks() {
    let world = floor();
    let mut collider = Collider::default();
    let mut mob = zombie();
    mob.on_ground = true;
    mob.hunt.target = Some(7);
    let mut searched = 0;
    for tick in 0..1000 {
        let players = [player(7, 8.0, if tick % 2 == 0 { 2.0 } else { -2.0 })];
        let before = mob.hunt.recalc;
        mob.attack(&seen(&world, &players), &mut collider, 1.0, false);
        searched += i32::from(mob.hunt.recalc > before);
    }
    assert!((100..=250).contains(&searched), "{searched}");
}

#[test]
fn one_who_cannot_be_hurt_is_not_answered() {
    let spared = Follower {
        attackable: false,
        ..player(7, 3.0, 0.0)
    };
    let mut mob = zombie();
    mob.hurt_by(7);
    mob.choose_target(&seen(&floor(), &[spared]));
    assert_eq!((mob.hunt.target, mob.hunt.alarm), (None, None));
}

/// `HurtByTargetGoal` runs on: a second attacker does not take it from the first.
#[test]
fn it_stays_on_the_first_who_hurt_it() {
    let world = floor();
    let players = [player(7, 3.0, 0.0), player(8, -3.0, 0.0)];
    let mut mob = zombie();
    mob.hurt_by(7);
    mob.choose_target(&seen(&world, &players));
    mob.ticks += 1;
    mob.hurt_by(8);
    mob.choose_target(&seen(&world, &players));
    assert_eq!(mob.hunt.target, Some(7));
}

/// One asking in five looks around.
#[test]
fn it_looks_around_now_and_then() {
    let world = floor();
    let players = [player(7, 3.0, 0.0)];
    let found = (0..500).filter(|&seed| {
        let mut mob = Mob::new(&ZOMBIE, 1, seed, [0.5, 0.0, 0.5]);
        mob.choose_target(&seen(&world, &players));
        mob.hunt.target.is_some()
    });
    let found = found.count();
    assert!((60..150).contains(&found), "{found}");
}

#[test]
fn no_way_is_searched_to_one_out_of_sight() {
    let hidden = wall(floor());
    let players = [player(7, 6.0, 0.0)];
    let mut mob = zombie();
    mob.on_ground = true;
    mob.hunt.target = Some(7);
    mob.attack(
        &seen(&hidden, &players),
        &mut Collider::default(),
        1.0,
        false,
    );
    assert_eq!((mob.hunt.pathed, mob.hunt.recalc), (None, 0));
}

/// Out of reach, nothing holds the arms down but the first ticks.
#[test]
fn the_arms_wait_five_ticks() {
    let world = floor();
    let players = [player(7, 6.0, 0.0)];
    let mut mob = zombie();
    mob.hunt.target = Some(7);
    let raised: Vec<bool> = (0..6)
        .map(|_| {
            mob.attack(
                &seen(&world, &players),
                &mut Collider::default(),
                1.0,
                false,
            );
            mob.hunt.aggressive
        })
        .collect();
    assert_eq!(raised, [false, false, false, false, true, true]);
}

#[test]
fn the_arms_come_down_when_it_gives_up() {
    let world = floor();
    let players = [player(7, 6.0, 0.0)];
    let mut mob = zombie();
    let mut collider = Collider::default();
    mob.on_ground = true;
    mob.hunt.target = Some(7);
    let up = (0..100).any(|_| {
        mob.tick(&world, &mut collider, &players, -64);
        mob.hunt.aggressive
    });
    assert!(up);
    for _ in 0..4 {
        mob.tick(&world, &mut collider, &[], -64);
    }
    assert!(!mob.hunt.aggressive);
}

/// `MeleeAttackGoal.canUse` answers once a second at most.
#[test]
fn the_attack_is_not_asked_again_at_once() {
    let world = floor();
    let players = [player(7, 6.0, 0.0)];
    let mut mob = zombie();
    let mut collider = Collider::default();
    mob.on_ground = true;
    mob.tick(&world, &mut collider, &[], -64);
    assert!(mob.hunt.asked.is_some());
    mob.hunt.target = Some(7);
    for _ in 0..15 {
        mob.tick(&world, &mut collider, &players, -64);
    }
    assert_eq!(mob.hunt.raising, 0);
    for _ in 0..10 {
        mob.tick(&world, &mut collider, &players, -64);
    }
    assert!(mob.hunt.raising > 0);
}

/// One who was called has no goal holding its target: it keeps coming, however long it does
/// not see the player and however far it is.
#[test]
fn a_called_zombie_keeps_coming() {
    let hidden = wall(floor());
    for players in [[player(7, 6.0, 0.0)], [player(7, 60.0, 0.0)]] {
        let mut mob = zombie();
        mob.call(7);
        for _ in 0..1000 {
            mob.choose_target(&seen(&hidden, &players));
        }
        assert_eq!(mob.hunt.target, Some(7));
    }
    let spared = Follower {
        attackable: false,
        ..player(7, 3.0, 0.0)
    };
    for players in [&[spared][..], &[]] {
        let mut mob = zombie();
        mob.call(7);
        mob.choose_target(&seen(&hidden, players));
        assert_eq!(mob.hunt.target, None);
    }
}

/// The nearest player it sees takes over, and is then forgotten as any other.
#[test]
fn what_a_called_zombie_sees_takes_over() {
    let (open, hidden) = (floor(), wall(floor()));
    let players = [player(7, 6.0, 0.0), player(8, -3.0, 0.0)];
    let mut mob = zombie();
    mob.call(7);
    for _ in 0..200 {
        mob.choose_target(&seen(&open, &players));
    }
    assert_eq!(mob.hunt.target, Some(8));
    let away = [player(8, 6.0, 0.0)];
    for _ in 0..31 {
        mob.choose_target(&seen(&hidden, &away));
    }
    assert_eq!(mob.hunt.target, None);
}

#[test]
fn it_looks_at_its_target() {
    let world = floor();
    let players = [player(7, 6.0, -2.0)];
    let mut mob = zombie();
    mob.hunt.target = Some(7);
    mob.attack(
        &seen(&world, &players),
        &mut Collider::default(),
        1.0,
        false,
    );
    let eyes = [6.5, 1.62, -1.5];
    assert_eq!(mob.control.looks_at(), (eyes, Some(30.0)));
}

/// The boxes as they are: a giant player is reached from farther, a tiny one from nearer.
#[test]
fn the_reach_goes_by_the_size_of_the_player() {
    let mob = zombie();
    let within = |width: f64, east: f64| {
        let one = Follower {
            width,
            ..player(7, east, 0.0)
        };
        mob.within_reach(&one)
    };
    // 0.3 of the zombie, 0.828 of its reach, half the player.
    assert!(within(4.8, 3.5) && !within(4.8, 3.55));
    assert!(within(0.06, 1.15) && !within(0.06, 1.17));
}

/// A breeze keeps one it does not see, or out of its range, for 100 ticks: 50 askings, however
/// it came to want them.
#[test]
fn a_breeze_keeps_a_target_for_a_hundred_ticks() {
    let (open, hidden) = (floor(), wall(floor()));
    for (world, east) in [(&hidden, 6.0), (&open, 30.0)] {
        for avenging in [false, true] {
            let players = [player(7, east, 0.0)];
            let mut mob = Mob::new(&BREEZE, 1, 2, [0.5, 0.0, 0.5]);
            mob.hunt.target = Some(7);
            mob.hunt.avenging = avenging;
            let mut askings = 0;
            while mob.hunt.target.is_some() && askings < 300 {
                mob.choose_target(&seen(world, &players));
                askings += 1;
            }
            assert_eq!(askings, 51, "{east} {avenging}");
        }
    }
}
