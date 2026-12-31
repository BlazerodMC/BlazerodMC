use blazerod_data::{Block, BlockState};
use blazerod_nbt::Tag;

use super::*;
use crate::collision::{BlockView, Collider};
use crate::mob::{CHICKEN, COW};

struct Floor;

impl BlockView for Floor {
    fn block_state(&self, _: i32, y: i32, _: i32) -> Option<BlockState> {
        let block = if y < 0 { Block::STONE } else { Block::AIR };
        Some(block.default_state())
    }
}

fn chicken(id: u128) -> Mob {
    let mut mob = Mob::new(&CHICKEN, 1, id, [0.5, 0.0, 0.5]);
    mob.on_ground = true;
    mob
}

#[test]
fn an_egg_is_waited_for_between_six_and_twelve_thousand_ticks() {
    let waits: Vec<i32> = (0..500).map(|id| chicken(id).egg_time).collect();
    let (least, most) = (waits.iter().min().unwrap(), waits.iter().max().unwrap());
    assert!((6000..6100).contains(least), "{least}");
    assert!((11_900..12_000).contains(most), "{most}");
    assert_eq!(Mob::new(&COW, 1, 2, [0.0; 3]).egg_time, 0);
}

#[test]
fn a_grown_one_lays_when_its_wait_is_over_a_chick_and_a_jockey_never() {
    let due = |change: &dyn Fn(&mut Mob)| {
        let mut mob = chicken(3);
        mob.egg_time = 2;
        change(&mut mob);
        let mut collider = Collider::default();
        (0..3)
            .map(|_| {
                mob.tick(&Floor, &mut collider, &[], -64);
                mob.due_to_lay()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(due(&|_| ()), [false, true, true]);
    assert_eq!(due(&|mob| mob.no_ai = true), [false, true, true]);
    assert_eq!(due(&|mob| mob.set_age(-24_000)), [false; 3]);
    assert_eq!(due(&|mob| mob.health = 0.0), [false; 3]);
    let jockey = |mob: &mut Mob| mob.set_tag("IsChickenJockey", Tag::Byte(1));
    assert_eq!(due(&jockey), [false; 3]);
    let not = |mob: &mut Mob| mob.set_tag("IsChickenJockey", Tag::Byte(0));
    assert_eq!(due(&not), [false, true, true]);
}

#[test]
fn a_bird_falls_slower_and_a_cow_does_not() {
    let speed = |species: &'static crate::mob::Species| {
        let mut mob = Mob::new(species, 1, 2, [0.5, 100.0, 0.5]);
        let mut collider = Collider::default();
        for _ in 0..40 {
            mob.tick(&Floor, &mut collider, &[], -64);
        }
        -mob.velocity[1]
    };
    // Each tick takes the gravity and the drag, then six tenths of it are kept.
    let (chicken, cow) = (speed(&CHICKEN), speed(&COW));
    assert!((0.1..0.12).contains(&chicken), "{chicken}");
    assert!(cow > 1.0, "{cow}");
    let mut walking = chicken_on_floor();
    walking.velocity = [0.0, -0.5, 0.0];
    walking.flutter();
    assert_eq!(walking.velocity[1], -0.5);
}

fn chicken_on_floor() -> Mob {
    chicken(9)
}

/// A file may say it is due: a chick, a jockey and the dead still lay nothing, and the dead
/// count no more.
#[test]
fn an_egg_due_by_its_file_is_not_laid_by_a_chick_or_a_jockey() {
    let mut mob = chicken(3);
    mob.egg_time = 0;
    assert!(mob.due_to_lay());
    mob.set_age(-24_000);
    assert!(!mob.due_to_lay());
    mob.set_age(0);
    mob.set_tag("IsChickenJockey", Tag::Byte(1));
    assert!(!mob.due_to_lay());
    let mut dead = chicken(3);
    (dead.health, dead.egg_time) = (0.0, 100);
    dead.tick(&Floor, &mut Collider::default(), &[], -64);
    assert_eq!(dead.egg_time, 100);
}
