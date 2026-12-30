use std::collections::HashMap;

use blazerod_data::{Block, BlockState, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_worldgen::random::RandomSource;

use crate::collision::{BlockView, Collider};
use crate::mob::{COW, Mob, PIG, ZOMBIE};

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

/// `blocks`, over the whole of each of their heights.
fn world(blocks: &[(i32, Block)]) -> World {
    let mut world = World::default();
    for &(y, block) in blocks {
        for x in -20..=20 {
            for z in -2..=2 {
                world.0.insert([x, y, z], block.default_state());
            }
        }
    }
    world
}

fn floor() -> World {
    world(&[(-1, Block::STONE)])
}

fn standing(height: f64) -> Mob {
    let mut mob = Mob::new(&COW, 1, 2, [0.5, height, 0.5]);
    mob.on_ground = true;
    mob
}

/// Walks `mob` by `by` to where it is, and tells what was heard.
fn walked(mob: &mut Mob, world: &World, by: [f64; 3]) -> Vec<(SoundEvent, f32, f32)> {
    let from = [0, 1, 2].map(|a| mob.position[a] - by[a]);
    mob.footfall(world, from);
    let noises = mob.noises.drain(..);
    noises
        .map(|one| (one.sound, one.volume, one.pitch))
        .collect()
}

const STEP: (SoundEvent, f32, f32) = (SoundEvent::ENTITY_COW_STEP, 0.15, 1.0);

#[test]
fn a_step_is_heard_for_each_block_and_two_thirds_walked() {
    let (mut mob, world) = (standing(0.0), floor());
    // Six tenths of each block count: 0.9, then 1.2 which passes 1, then 1.8, then 2.4.
    assert_eq!(walked(&mut mob, &world, [1.5, 0.0, 0.0]), []);
    assert_eq!(walked(&mut mob, &world, [0.0, 0.0, 0.5]), [STEP]);
    assert_eq!(walked(&mut mob, &world, [1.0, 0.0, 0.0]), []);
    assert_eq!(walked(&mut mob, &world, [1.0, 0.0, 0.0]), [STEP]);
    // Up and down do not count where there is nothing to climb.
    assert_eq!(walked(&mut mob, &world, [0.0, 9.0, 0.0]), []);
    // Both ways along the ground do.
    assert_eq!(walked(&mut mob, &world, [0.9, 0.0, 1.2]), [STEP]);
}

#[test]
fn each_kind_and_voice_has_its_own_step() {
    let step = |species, sound: u16, age| {
        let mut mob = Mob::new(species, 1, 2, [0.5, 0.0, 0.5]);
        (mob.on_ground, mob.sound) = (true, sound);
        mob.set_age(age);
        let heard = walked(&mut mob, &floor(), [2.0, 0.0, 0.0]);
        assert_eq!((heard.len(), heard[0].1, heard[0].2), (1, 0.15, 1.0));
        heard[0].0
    };
    assert_eq!(step(&COW, 0, 0), SoundEvent::ENTITY_COW_STEP);
    assert_eq!(step(&COW, 1, 0), SoundEvent::ENTITY_COW_MOODY_STEP);
    assert_eq!(step(&COW, 0, -100), SoundEvent::ENTITY_COW_STEP);
    assert_eq!(step(&PIG, 0, 0), SoundEvent::ENTITY_PIG_STEP);
    assert_eq!(step(&PIG, 2, 0), SoundEvent::ENTITY_PIG_STEP);
    assert_eq!(step(&PIG, 1, -100), SoundEvent::ENTITY_BABY_PIG_STEP);
    assert_eq!(step(&ZOMBIE, 0, 0), SoundEvent::ENTITY_ZOMBIE_STEP);
}

#[test]
fn nothing_is_stepped_on_in_the_air_or_above_the_ground() {
    // No block under the feet: the distance is kept for the landing.
    let mut mob = standing(5.0);
    assert_eq!(walked(&mut mob, &floor(), [2.0, 0.0, 0.0]), []);
    mob.position[1] = 0.0;
    assert_eq!(walked(&mut mob, &floor(), [0.0; 3]), [STEP]);
    // A block is right under, but it is in the middle of a jump.
    let mut mob = standing(0.0);
    mob.on_ground = false;
    assert_eq!(walked(&mut mob, &floor(), [2.0, 0.0, 0.0]), []);
    mob.on_ground = true;
    assert_eq!(walked(&mut mob, &floor(), [0.0; 3]), [STEP]);
}

#[test]
fn a_step_on_the_edge_of_a_thin_block_over_nothing_is_taken_unheard() {
    let world = world(&[(0, Block::WHITE_CARPET)]);
    let mut mob = standing(0.0625);
    // What the feet are in is air, two tenths down.
    assert_eq!(walked(&mut mob, &world, [2.0, 0.0, 0.0]), []);
    // It counted: the next is a whole step further.
    mob.position[1] = 0.0;
    assert_eq!(walked(&mut mob, &floor(), [0.0; 3]), []);
}

#[test]
fn a_climber_counts_its_height() {
    for block in [Block::LADDER, Block::POWDER_SNOW] {
        let mut mob = standing(2.0);
        mob.on_ground = false;
        let world = world(&[(1, block)]);
        assert_eq!(
            walked(&mut mob, &world, [0.0, 2.0, 0.0]),
            [STEP],
            "{block:?}"
        );
    }
}

#[test]
fn a_silent_one_walks_unheard_and_as_far() {
    let (mut mob, world) = (standing(0.0), floor());
    mob.set_tag("Silent", Tag::Byte(1));
    assert_eq!(walked(&mut mob, &world, [2.0, 0.0, 0.0]), []);
    mob.set_tag("Silent", Tag::Byte(0));
    assert_eq!(walked(&mut mob, &world, [0.0; 3]), []);
}

#[test]
fn it_swims_where_it_takes_no_step() {
    let water = world(&[(-1, Block::WATER), (0, Block::WATER)]);
    let mut mob = standing(0.0);
    mob.on_ground = false;
    let mut random = mob.ai.random.clone();
    let drawn = 1.0 + (random.next_float() - random.next_float()) * 0.4;
    let [(sound, volume, pitch)] = walked(&mut mob, &water, [2.0, 0.0, 0.0])[..] else {
        panic!("one stroke");
    };
    assert_eq!(sound, SoundEvent::ENTITY_GENERIC_SWIM);
    // The speed, the height counting five times the rest, and 0.35 of it.
    assert_eq!(volume, (4.0 * f64::from(0.2_f32)).sqrt() as f32 * 0.35);
    assert_eq!(pitch, drawn);
    // The next one is a whole step further, like a step.
    assert_eq!(walked(&mut mob, &water, [0.1, 0.0, 0.0]), []);
    // Up and down weigh in whole, and no stroke is louder than 1.
    let heard = walked(&mut mob, &water, [2.0, 1.0, 1.0]);
    let speed = (5.0 * f64::from(0.2_f32) + 1.0).sqrt() as f32;
    assert_eq!(heard[0].1, speed * 0.35);
    assert_eq!(walked(&mut mob, &water, [30.0, 0.0, 0.0])[0].1, 1.0);
    // A zombie swims as a hostile one.
    let mut zombie = Mob::new(&ZOMBIE, 1, 2, [0.5, 0.0, 0.5]);
    let heard = walked(&mut zombie, &water, [2.0, 0.0, 0.0]);
    assert_eq!(heard[0].0, SoundEvent::ENTITY_HOSTILE_SWIM);
    // Nothing right under it: neither, however wet.
    let above = world(&[(0, Block::WATER)]);
    let mut mob = standing(0.0);
    mob.on_ground = false;
    assert_eq!(walked(&mut mob, &above, [2.0, 0.0, 0.0]), []);
    // On the bottom it steps.
    let shallow = world(&[(-1, Block::STONE), (0, Block::WATER)]);
    assert_eq!(
        walked(&mut standing(0.0), &shallow, [2.0, 0.0, 0.0]),
        [STEP]
    );
}

fn spoken(mob: &mut Mob) -> Vec<(SoundEvent, f32, f32)> {
    mob.speak();
    let noises = mob.noises.drain(..);
    noises
        .map(|one| (one.sound, one.volume, one.pitch))
        .collect()
}

#[test]
fn the_longer_it_is_quiet_the_likelier_it_speaks() {
    let mut mob = standing(0.0);
    let draw = mob.ai.random.clone().next_int_bounded(1000);
    // Not at the number drawn, only above it; each tick of quiet adds one.
    mob.ambient_time = draw;
    assert_eq!(spoken(&mut mob), []);
    assert_eq!(mob.ambient_time, draw + 1);
    let draw = mob.ai.random.clone().next_int_bounded(1000);
    mob.ambient_time = draw + 1;
    let mut random = mob.ai.random.clone();
    random.next_int_bounded(1000);
    let pitch = (random.next_float() - random.next_float()) * 0.2 + 1.0;
    let ambient = (SoundEvent::ENTITY_COW_AMBIENT, 0.4, pitch);
    assert_eq!(spoken(&mut mob), [ambient]);
    // An animal is then quiet for longer than a monster.
    assert_eq!(mob.ambient_time, -120);
    let mut zombie = Mob::new(&ZOMBIE, 1, 2, [0.5, 0.0, 0.5]);
    zombie.ambient_time = 2000;
    assert_eq!(spoken(&mut zombie)[0].0, SoundEvent::ENTITY_ZOMBIE_AMBIENT);
    assert_eq!(zombie.ambient_time, -80);
}

#[test]
fn a_young_or_silent_one_speaks_its_way() {
    let mut piglet = Mob::new(&PIG, 1, 2, [0.5, 0.0, 0.5]);
    piglet.set_age(-100);
    piglet.ambient_time = 2000;
    let heard = spoken(&mut piglet);
    assert_eq!(heard[0].0, SoundEvent::ENTITY_BABY_PIG_AMBIENT);
    assert!((1.3..=1.7).contains(&heard[0].2), "{heard:?}");
    let mut mob = standing(0.0);
    mob.set_tag("Silent", Tag::Byte(1));
    mob.ambient_time = 2000;
    let mut random = mob.ai.random.clone();
    random.next_int_bounded(1000);
    random.next_float();
    random.next_float();
    assert_eq!(spoken(&mut mob), []);
    // It draws all the same, and starts over.
    assert_eq!(mob.ambient_time, -120);
    let next = random.next_int_bounded(1000);
    assert_eq!(mob.ai.random.next_int_bounded(1000), next);
}

/// A fence, a wall or a gate is higher than its cell: who stands on one has air in the cell
/// under its feet and still steps on it, whether the block is carried by stone or by nothing.
#[test]
fn a_step_is_heard_on_what_is_higher_than_its_cell() {
    for block in [
        Block::OAK_FENCE,
        Block::COBBLESTONE_WALL,
        Block::OAK_FENCE_GATE,
    ] {
        let world = world(&[(-1, block)]);
        let mut mob = Mob::new(&COW, 1, 2, [0.5, 0.7, 0.5]);
        let mut collider = Collider::default();
        for _ in 0..10 {
            mob.walk(&world, &mut collider, 0.08);
        }
        assert!(mob.on_ground, "{block:?}");
        assert_eq!(mob.position[1], 0.5, "{block:?}");
        mob.noises.clear();
        assert_eq!(
            walked(&mut mob, &world, [2.0, 0.0, 0.0]),
            [STEP],
            "{block:?}"
        );
    }
}

/// What is heard is where the creature is.
#[test]
fn a_noise_is_at_the_creature() {
    let mut mob = standing(0.0);
    mob.position = [3.25, 0.0, -1.5];
    mob.footfall(&floor(), [1.25, 0.0, -1.5]);
    assert_eq!(mob.noises[0].at, [3.25, 0.0, -1.5]);
}
