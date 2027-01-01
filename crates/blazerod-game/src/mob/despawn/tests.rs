use blazerod_data::Item;
use blazerod_nbt::Tag;

use blazerod_worldgen::random::RandomSource;

use super::*;
use crate::mob::{COW, Category, Species, ZOMBIE};

/// A cow which goes as a monster does.
static WILD: Species = Species {
    category: Category::Monster,
    despawns_far: true,
    peaceful: false,
    ..COW
};

fn at(species: &'static Species) -> Mob {
    Mob::new(species, 1, 2, [0.0, 64.0, 0.0])
}

/// A player this far to the east.
fn player(distance: f64) -> Follower {
    Follower {
        id: 7,
        position: [distance, 64.0, 0.0],
        eye_height: 1.62,
        yaw: 0.0,
        alive: true,
        height: 1.8,
        width: 0.6_f32.into(),
        attackable: true,
        visibility: 1.0,
        hands: [Item::AIR; 2],
        crouching: false,
        gilded: false,
        uuid: 0,
    }
}

fn gone(species: &'static Species, distance: f64) -> bool {
    at(species).check_despawn(&[player(distance)])
}

#[test]
fn beyond_the_distance_of_its_kind_a_creature_is_gone_at_once() {
    assert!(!gone(&WILD, 128.0));
    assert!(gone(&WILD, 128.1));
    // The nearest player counts, and none at all keeps it.
    assert!(!at(&WILD).check_despawn(&[player(500.0), player(100.0)]));
    assert!(!at(&WILD).check_despawn(&[]));
    // An animal never goes by distance.
    assert!(!gone(&COW, 500.0));
}

#[test]
fn what_is_persistent_stays() {
    let mut kept = at(&WILD);
    kept.persistent = true;
    kept.idle = 100_000;
    for _ in 0..10_000 {
        assert!(!kept.check_despawn(&[player(500.0)]));
    }
}

#[test]
fn an_idle_creature_goes_by_chance_between_the_two_distances() {
    let goes = |distance: f64, idle| {
        let mut mob = at(&WILD);
        (0..20_000).position(|_| {
            mob.idle = idle;
            mob.check_despawn(&[player(distance)])
        })
    };
    assert_eq!(goes(100.0, 600), None);
    // 1 in 800: far from never, and not at once every time.
    assert!(goes(100.0, 601).is_some());
    assert_eq!(goes(32.0, 601), None);
    // Within the near distance, the idle time starts anew; at it, it does not.
    for (distance, idle) in [(31.9, 0), (32.0, 50)] {
        let mut mob = at(&WILD);
        mob.idle = 50;
        mob.check_despawn(&[player(distance)]);
        assert_eq!(mob.idle, idle);
    }
}

#[test]
fn peaceful_removes_the_kinds_it_does_not_allow() {
    for (species, goes) in [(&WILD, true), (&COW, false)] {
        let mut mob = at(species);
        mob.peaceful = true;
        assert_eq!(mob.check_despawn(&[]), goes);
    }
}

/// A cow past its idle time draws one in 800 whether or not its kind goes: the draws which
/// follow are those after it.
#[test]
fn a_kind_which_never_goes_draws_all_the_same() {
    let mut idle = at(&COW);
    idle.idle = 601;
    assert!(!idle.check_despawn(&[player(100.0)]));
    let mut drawn = at(&COW);
    drawn.ai.random.next_int_bounded(800);
    assert_eq!(idle.ai.random.next_int(), drawn.ai.random.next_int());
    // Without the draw the next value is another.
    let mut fresh = at(&COW);
    let mut after = at(&COW);
    after.ai.random.next_int_bounded(800);
    assert_ne!(fresh.ai.random.next_int(), after.ai.random.next_int());
}

/// `removeWhenFarAway` of a monster: a zombie goes, named or not, unless it must be kept.
#[test]
fn a_zombie_leaves_far_from_the_players_and_in_peaceful() {
    let far = Category::Monster.despawn_distance();
    assert!(!gone(&ZOMBIE, far - 1.0));
    assert!(gone(&ZOMBIE, far + 1.0));
    let mut named = at(&ZOMBIE);
    named.data.insert("CustomName", Tag::String("Bob".into()));
    assert!(named.check_despawn(&[player(far + 1.0)]));
    let mut kept = at(&ZOMBIE);
    kept.persistent = true;
    assert!(!kept.check_despawn(&[player(far + 1.0)]));
    kept.peaceful = true;
    assert!(kept.check_despawn(&[player(1.0)]));
}
