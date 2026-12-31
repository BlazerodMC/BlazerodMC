use blazerod_data::{Block, BlockState};

use super::*;
use crate::collision::Collider;
use crate::mob::SHEEP;

/// A floor of `block` under the sheep.
struct Floor(Block);

impl BlockView for Floor {
    fn block_state(&self, _: i32, y: i32, _: i32) -> Option<BlockState> {
        let block = if y < 0 { self.0 } else { Block::AIR };
        Some(block.default_state())
    }
}

fn sheep(age: i32) -> Mob {
    let mut mob = Mob::new(&SHEEP, 1, 2, [0.5, 0.0, 0.5]);
    mob.on_ground = true;
    mob.set_age(age);
    mob
}

/// How many ticks of a long life began a meal, and the ticks from each to its bite.
fn meals(floor: Block, age: i32) -> (u32, std::collections::BTreeSet<u32>) {
    let mut mob = sheep(age);
    let mut collider = Collider::default();
    let (mut begun, mut since, mut waits) = (0, None, std::collections::BTreeSet::new());
    for tick in 0..100_000 {
        mob.age = age;
        mob.tick(&Floor(floor), &mut collider, &[], -64);
        match mob.graze.take() {
            Some(Graze::Started) => (begun, since) = (begun + 1, Some(tick)),
            Some(Graze::Bite) => {
                waits.insert(tick - since.take().unwrap());
            }
            None => {}
        }
    }
    (begun, waits)
}

#[test]
fn a_sheep_on_grass_eats_now_and_then_a_lamb_far_more_often() {
    // Asked every other tick, one chance in five hundred: about a hundred meals.
    let (grown, waits) = meals(Block::GRASS_BLOCK, 0);
    assert!((60..140).contains(&grown), "{grown}");
    // The bite is taken 34 ticks after the head goes down: its first turn is that same tick.
    assert_eq!(waits.into_iter().collect::<Vec<_>>(), [34]);
    let (young, _) = meals(Block::GRASS_BLOCK, -24_000);
    assert!((900..1400).contains(&young), "{young}");
    assert_eq!(meals(Block::STONE, 0).0, 0);
}

#[test]
fn a_meal_stops_the_walk_and_ends() {
    let mut mob = sheep(0);
    mob.start_grazing();
    assert_eq!((mob.ai.bite, mob.graze), (20, Some(Graze::Started)));
    mob.graze = None;
    for left in (0..20).rev() {
        mob.go_on_grazing();
        assert_eq!(mob.ai.bite, left);
        assert_eq!(mob.graze.take(), (left == 2).then_some(Graze::Bite));
    }
}

#[test]
fn a_meal_stops_a_walk_under_way() {
    let mut mob = sheep(0);
    mob.walk.way = vec![[5, 0, 0]];
    assert!(!mob.walk.done());
    mob.start_grazing();
    assert!(mob.walk.done());
}

#[test]
fn the_byte_holds_the_color_and_the_shearing() {
    let mut mob = sheep(0);
    mob.set_color(14);
    mob.set_shorn(true);
    assert_eq!((mob.wool_byte(), mob.color(), mob.shorn()), (30, 14, true));
    mob.set_color(3);
    assert_eq!((mob.wool_byte(), mob.shorn()), (19, true));
    mob.set_shorn(false);
    assert_eq!(mob.wool_byte(), 3);
}
