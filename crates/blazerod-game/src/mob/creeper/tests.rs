use std::collections::HashMap;

use blazerod_data::{Block, BlockState, Item};

use super::*;
use crate::experience_orb::Follower;
use crate::mob::species::{CREEPER, SpawnRule};

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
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

fn creeper() -> Mob {
    let mut mob = Mob::new(&CREEPER, 1, 2, [0.5, 0.0, 0.5]);
    mob.hunt.target = Some(7);
    mob
}

/// The ticks, from the first, at which it hisses and at which it blows, within `ticks`.
fn fuse(mob: &mut Mob, ticks: u32) -> (Vec<u32>, Option<u32>) {
    let mut hisses = Vec::new();
    for n in 1..=ticks {
        mob.tick_fuse();
        if std::mem::take(&mut mob.fuse.primed) {
            hisses.push(n);
        }
        if mob.fuse.blown {
            return (hisses, Some(n));
        }
    }
    (hisses, None)
}

#[test]
fn a_fuse_hisses_once_and_blows_after_thirty_ticks() {
    let mut mob = creeper();
    mob.fuse.dir = 1;
    assert_eq!(fuse(&mut mob, 100), (vec![1], Some(30)));
    // Its own length, as a file or a command says.
    let mut mob = creeper();
    mob.set_tag("Fuse", Tag::Short(3));
    mob.fuse.dir = 1;
    assert_eq!(fuse(&mut mob, 100), (vec![1], Some(3)));
}

/// Going down, it never goes below nothing, and hisses again when it starts anew.
#[test]
fn a_fuse_goes_down_again() {
    let mut mob = creeper();
    mob.fuse.dir = 1;
    assert_eq!(fuse(&mut mob, 10), (vec![1], None));
    mob.fuse.dir = -1;
    fuse(&mut mob, 15);
    assert_eq!(mob.fuse.swell, 0);
    mob.fuse.dir = 1;
    assert_eq!(fuse(&mut mob, 10), (vec![1], None));
}

#[test]
fn a_lit_one_cannot_be_stopped() {
    let mut mob = creeper();
    mob.set_tag("ignited", Tag::Byte(1));
    assert_eq!(fuse(&mut mob, 100), (vec![1], Some(30)));
}

#[test]
fn the_blast_is_twice_as_wide_when_charged() {
    let mut mob = creeper();
    assert_eq!(mob.blast_power(), 3.0);
    mob.set_tag("powered", Tag::Byte(1));
    assert_eq!(mob.blast_power(), 6.0);
    mob.set_tag("ExplosionRadius", Tag::Byte(5));
    assert_eq!(mob.blast_power(), 10.0);
    mob.set_tag("ExplosionRadius", Tag::Byte(-1));
    assert_eq!(mob.blast_power(), 0.0);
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

/// It starts within three blocks, whichever way, and goes on up to seven while it sees.
#[test]
fn it_swells_near_its_target() {
    let world = World::default();
    let mob = creeper();
    for (far, starts) in [(2.9, true), (3.1, false)] {
        for (east, south) in [(far, 0.0), (-far, 0.0), (0.0, far), (0.0, -far)] {
            let players = [player(east, south)];
            assert_eq!(mob.swells(&seen(&world, &players)), starts, "{far}");
        }
    }
    for (far, dir) in [(6.9, 1), (7.1, -1)] {
        let mut mob = creeper();
        mob.fuse.dir = 1;
        let players = [player(far, 0.0)];
        assert!(mob.swells(&seen(&world, &players)));
        mob.swell(&seen(&world, &players));
        assert_eq!(mob.fuse.dir, dir, "{far}");
    }
}

#[test]
fn it_goes_down_for_a_target_it_cannot_see_or_has_lost() {
    let mut wall = World::default();
    for z in -3..=3 {
        for y in 0..4 {
            wall.0.insert([2, y, z], Block::STONE.default_state());
        }
    }
    let players = [player(4.0, 0.0)];
    let mut mob = creeper();
    mob.fuse.dir = 1;
    mob.swell(&seen(&wall, &players));
    assert_eq!(mob.fuse.dir, -1);
    mob.fuse.dir = 1;
    mob.hunt.target = None;
    mob.swell(&seen(&World::default(), &players));
    assert_eq!(mob.fuse.dir, -1);
}

#[test]
fn what_a_creeper_is() {
    assert!(!CREEPER.burns_in_day && !CREEPER.peaceful);
    assert_eq!(CREEPER.spawn_rule, Some(SpawnRule::Monster));
    assert_eq!((CREEPER.max_health, CREEPER.follow_range), (20.0, 16.0));
    assert_eq!(CREEPER.speed, 0.25);
    assert_eq!(creeper().voice().and_then(|voice| voice.ambient), None);
}
