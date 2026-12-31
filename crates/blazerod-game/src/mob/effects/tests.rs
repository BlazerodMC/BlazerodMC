use blazerod_nbt::{Compound, Tag};

use super::*;
use crate::collision::{BlockView, Collider};
use crate::mob::COW;

struct Air;

impl BlockView for Air {
    fn block_state(&self, _: i32, _: i32, _: i32) -> Option<blazerod_data::BlockState> {
        None
    }
}

fn cow() -> Mob {
    let mut mob = Mob::new(&COW, 1, 2, [0.5, 0.0, 0.5]);
    (mob.no_ai, mob.no_gravity) = (true, true);
    mob
}

/// The ticks, counted from 1, at which each harm of `ticks` ticks was noted.
fn harmed(mob: &mut Mob, ticks: u32) -> Vec<(u32, Harm)> {
    let mut collider = Collider::default();
    let mut noted = Vec::new();
    for tick in 1..=ticks {
        mob.tick(&Air, &mut collider, &[], -64);
        noted.extend(mob.harms.drain(..).map(|harm| (tick, harm)));
    }
    noted
}

#[test]
fn poison_and_wither_note_their_hits_by_time_and_strength() {
    let mut mob = cow();
    assert!(mob.add_effect(MobEffect::POISON, Instance::new(60, 0)));
    assert_eq!(
        harmed(&mut mob, 80),
        [(11, Harm::Magic(1.0)), (36, Harm::Magic(1.0))]
    );
    assert!(mob.effects.is_empty());

    mob.add_effect(MobEffect::WITHER, Instance::new(80, 1));
    let hits: Vec<_> = [1, 21, 41, 61].map(|tick| (tick, Harm::Wither)).to_vec();
    assert_eq!(harmed(&mut mob, 80), hits);

    // Poison does not kill.
    mob.health = 1.0;
    mob.add_effect(MobEffect::POISON, Instance::new(60, 0));
    assert!(harmed(&mut mob, 60).is_empty());
}

#[test]
fn regeneration_heals_and_an_endless_one_goes_by_the_age() {
    let mut mob = cow();
    mob.health = 4.0;
    mob.add_effect(MobEffect::REGENERATION, Instance::new(120, 0));
    harmed(&mut mob, 120);
    assert_eq!(mob.health, 6.0);
    mob.add_effect(MobEffect::REGENERATION, Instance::new(INFINITE, 0));
    harmed(&mut mob, 100);
    assert_eq!(mob.health, 8.0);
}

#[test]
fn speed_and_slowness_change_how_fast_it_walks_until_they_end() {
    let mut mob = cow();
    let base = COW.speed;
    mob.add_effect(MobEffect::SPEED, Instance::new(5, 1));
    let fast = base * (1.0 + f64::from(0.2_f32) * 2.0);
    assert_eq!(mob.movement_speed(), fast);
    assert_eq!(mob.harms, [Harm::Attributes]);
    mob.add_effect(MobEffect::SLOWNESS, Instance::new(50, 0));
    let both = fast * (1.0 - f64::from(0.15_f32));
    assert!(
        (mob.movement_speed() - both).abs() < 1.0e-12,
        "{}",
        mob.movement_speed()
    );
    assert_eq!(harmed(&mut mob, 5).last(), Some(&(5, Harm::Attributes)));
    assert!((mob.movement_speed() - base * (1.0 - f64::from(0.15_f32))).abs() < 1.0e-12);
    assert!(mob.remove_effect(MobEffect::SLOWNESS));
    assert!(!mob.remove_effect(MobEffect::SLOWNESS));
    assert_eq!(mob.movement_speed(), base);
}

#[test]
fn health_boost_raises_the_ten_of_a_cow_and_takes_it_back() {
    let mut mob = cow();
    mob.add_effect(MobEffect::HEALTH_BOOST, Instance::new(100, 0));
    assert_eq!(mob.max_health(), 14.0);
    mob.health = 14.0;
    mob.remove_effect(MobEffect::HEALTH_BOOST);
    assert_eq!((mob.max_health(), mob.health), (10.0, 10.0));
}

#[test]
fn what_is_spared_goes_by_the_tags() {
    assert!(immune(EntityType::ZOMBIE, MobEffect::POISON));
    assert!(immune(EntityType::ZOMBIE, MobEffect::REGENERATION));
    assert!(!immune(EntityType::ZOMBIE, MobEffect::SPEED));
    assert!(!immune(EntityType::COW, MobEffect::POISON));
    assert!(immune(EntityType::SNOW_GOLEM, MobEffect::FREEZING));
}

#[test]
fn effects_are_saved_read_back_and_forgotten_once_gone() {
    let mut mob = cow();
    assert!(mob.save().get("active_effects").is_none());
    mob.add_effect(MobEffect::SPEED, Instance::new(100, 0));
    let data = mob.save();
    let mut back = Mob::load(3, &data, 0).unwrap();
    assert_eq!(back.effects, mob.effects);
    assert_eq!(back.movement_speed(), mob.movement_speed());
    assert!(back.movement_speed() > COW.speed);
    back.remove_effect(MobEffect::SPEED);
    assert!(back.save().get("active_effects").is_none());

    // An unknown one and what is no effect are left out.
    let mut data = cow().save();
    let entry = |id: &str| {
        let mut tag = Compound::new();
        tag.insert("id", Tag::String(id.into()));
        tag.insert("duration", Tag::Int(i32::MAX));
        tag.insert("amplifier", Tag::Byte(-1));
        Tag::Compound(tag)
    };
    let list = vec![
        entry("minecraft:nothing"),
        entry("minecraft:speed"),
        Tag::Int(3),
    ];
    data.insert("active_effects", Tag::List(list));
    let mut hostile = Mob::load(3, &data, 0).unwrap();
    assert_eq!(hostile.effects.iter().count(), 1);
    harmed(&mut hostile, 2);
}

#[test]
fn a_swift_cow_walks_faster() {
    let push = |effect: Option<MobEffect>| {
        let mut mob = cow();
        if let Some(effect) = effect {
            mob.add_effect(effect, Instance::new(100, 1));
        }
        (mob.walk.modifier, mob.walk.wanted) = (1.0, Some([5.5, 0.0, 0.5]));
        mob.steer(&Air, false);
        mob.walk.speed
    };
    assert_eq!(push(None), COW.speed as f32);
    assert!(push(Some(MobEffect::SPEED)) > push(None));
    assert!(push(Some(MobEffect::SLOWNESS)) < push(None));
}

/// A cow which falls and drowns, unlike [`cow`].
fn free(height: f64, effect: MobEffect, amplifier: u8) -> Mob {
    let mut mob = Mob::new(&COW, 1, 2, [0.5, height, 0.5]);
    mob.add_effect(effect, Instance::new(1000, amplifier));
    mob
}

fn ticks(mob: &mut Mob, world: &impl BlockView, count: u32) {
    let mut collider = Collider::default();
    for _ in 0..count {
        mob.tick(world, &mut collider, &[], -64);
    }
}

#[test]
fn levitation_lifts_and_slow_falling_holds_back_without_a_fall_adding_up() {
    let mut mob = free(5.0, MobEffect::LEVITATION, 0);
    ticks(&mut mob, &Air, 1);
    assert_eq!(mob.velocity[1], 0.05 * 0.2 * f64::from(0.98_f32));
    ticks(&mut mob, &Air, 40);
    assert!(mob.position[1] > 5.0 && mob.fall_distance == 0.0);
    // A fall it was in ends.
    mob.body.fall_distance = 50.0;
    ticks(&mut mob, &Air, 1);
    assert_eq!(mob.fall_distance, 0.0);
    // The stronger, the faster.
    let mut strong = free(5.0, MobEffect::LEVITATION, 3);
    ticks(&mut strong, &Air, 41);
    assert!(strong.position[1] > mob.position[1]);

    let mut mob = free(5.0, MobEffect::SLOW_FALLING, 0);
    ticks(&mut mob, &Air, 1);
    assert_eq!(mob.velocity[1], -0.01 * f64::from(0.98_f32));
    ticks(&mut mob, &Air, 30);
    // What is left is the fall of the last tick alone.
    assert!(
        mob.fall_distance <= -mob.velocity[1] * 1.1,
        "{}",
        mob.fall_distance
    );
    // Going up, gravity is whole.
    mob.body.velocity[1] = 1.0;
    ticks(&mut mob, &Air, 1);
    assert_eq!(mob.velocity[1], (1.0 - 0.08) * f64::from(0.98_f32));
}

struct Water;

impl BlockView for Water {
    fn block_state(&self, _: i32, _: i32, _: i32) -> Option<blazerod_data::BlockState> {
        Some(blazerod_data::Block::WATER.default_state())
    }
}

#[test]
fn water_breathing_keeps_the_air_and_the_nautilus_does_not_give_it_back() {
    let air_after = |effects: &[MobEffect]| {
        let mut mob = Mob::new(&COW, 1, 2, [0.5, 0.0, 0.5]);
        (mob.no_ai, mob.no_gravity) = (true, true);
        mob.air = 100;
        for &effect in effects {
            mob.add_effect(effect, Instance::new(1000, 0));
        }
        ticks(&mut mob, &Water, 3);
        mob.air
    };
    assert_eq!(air_after(&[]), 97);
    assert_eq!(air_after(&[MobEffect::WATER_BREATHING]), 112);
    assert_eq!(air_after(&[MobEffect::CONDUIT_POWER]), 112);
    assert_eq!(air_after(&[MobEffect::BREATH_OF_THE_NAUTILUS]), 100);
    let both = [
        MobEffect::BREATH_OF_THE_NAUTILUS,
        MobEffect::WATER_BREATHING,
    ];
    assert_eq!(air_after(&both), 112);
}

/// A floor of stone under air, which counts the cells read.
#[derive(Default)]
struct Counting(std::cell::Cell<u64>);

impl BlockView for Counting {
    fn block_state(&self, _: i32, y: i32, _: i32) -> Option<blazerod_data::BlockState> {
        self.0.set(self.0.get() + 1);
        let block = match y < 0 {
            true => blazerod_data::Block::STONE,
            false => blazerod_data::Block::AIR,
        };
        Some(block.default_state())
    }
}

/// The attribute goes up to 1024, and a file gives a velocity up to 10: the collider moves nothing
/// by more than 64 blocks on an axis, which bounds what one movement reads.
#[test]
fn the_fastest_cow_reads_a_bounded_number_of_cells_in_a_tick() {
    let read = |speed: f64, velocity: f64| {
        let mut mob = Mob::new(&COW, 1, 2, [0.5, 0.0, 0.5]);
        mob.on_ground = true;
        mob.yaw = -45.0;
        mob.body.velocity = [velocity, -0.0784, velocity];
        (mob.walk.speed, mob.walk.forward) = (speed as f32, speed as f32);
        let world = Counting::default();
        mob.walk(&world, &mut Collider::default(), 0.08);
        (world.0.get(), mob.position[0] - 0.5)
    };
    // The longest movement which is made at all: the worst case.
    let (cells, moved) = read(90.0, 0.0);
    assert!(moved > 60.0 && cells < 5_000, "{moved} {cells}");
    // The largest value of the attribute: too long a movement, which is not made.
    let (cells, moved) = read(1024.0, 0.0);
    assert!(moved == 0.0 && cells < 100, "{moved} {cells}");
    // The largest velocity of a file.
    let (cells, _) = read(0.25, 10.0);
    assert!(cells < 2_000, "{cells}");
}

#[test]
fn each_tag_spares_its_own_effect() {
    for (kind, effect) in [
        (EntityType::SPIDER, MobEffect::POISON),
        (EntityType::WITHER_SKELETON, MobEffect::WITHER),
        (EntityType::PARCHED, MobEffect::WEAKNESS),
        (EntityType::SILVERFISH, MobEffect::INFESTED),
        (EntityType::SLIME, MobEffect::OOZING),
        (EntityType::POLAR_BEAR, MobEffect::FREEZING),
    ] {
        assert!(immune(kind, effect), "{effect:?}");
        assert!(!immune(EntityType::COW, effect), "{effect:?}");
    }
}

#[test]
fn instant_effects_double_by_level_and_a_spent_one_does_nothing() {
    let mut mob = cow();
    mob.add_effect(MobEffect::INSTANT_DAMAGE, Instance::new(1, 1));
    assert_eq!(harmed(&mut mob, 3), [(1, Harm::Magic(12.0))]);
    mob.health = 1.0;
    mob.add_effect(MobEffect::INSTANT_HEALTH, Instance::new(1, 1));
    harmed(&mut mob, 1);
    assert_eq!(mob.health, 9.0);
    mob.add_effect(MobEffect::INSTANT_DAMAGE, Instance::new(0, 0));
    mob.add_effect(MobEffect::POISON, Instance::new(0, 0));
    assert!(harmed(&mut mob, 2).is_empty());
}

#[test]
fn a_cow_whose_list_has_no_speed_keeps_its_own_base() {
    let mut mob = cow();
    mob.set_tag("attributes", Tag::List(Vec::new()));
    mob.add_effect(MobEffect::SPEED, Instance::new(100, 0));
    assert_eq!(mob.movement_speed(), COW.speed * (1.0 + f64::from(0.2_f32)));
}

#[test]
fn a_kind_which_is_spared_takes_no_effect() {
    static SPIDER: crate::mob::Species = crate::mob::Species {
        kind: EntityType::SPIDER,
        ..COW
    };
    let mut mob = Mob::new(&SPIDER, 1, 2, [0.5, 0.0, 0.5]);
    assert!(!mob.add_effect(MobEffect::POISON, Instance::new(100, 0)));
    assert!(mob.effects.is_empty());
    assert!(mob.add_effect(MobEffect::SPEED, Instance::new(100, 0)));
}

#[test]
fn slow_falling_gives_no_gravity_to_one_which_has_none() {
    let mut mob = free(5.0, MobEffect::SLOW_FALLING, 0);
    mob.no_gravity = true;
    ticks(&mut mob, &Air, 5);
    assert_eq!(mob.position[1], 5.0);
}

/// Air up to a ceiling of stone.
struct Ceiling;

impl BlockView for Ceiling {
    fn block_state(&self, _: i32, y: i32, _: i32) -> Option<blazerod_data::BlockState> {
        let block = match y >= 7 {
            true => blazerod_data::Block::STONE,
            false => blazerod_data::Block::AIR,
        };
        Some(block.default_state())
    }
}

/// The gravity is picked from the velocity which the move leaves.
#[test]
fn slow_falling_holds_one_which_has_just_hit_a_ceiling() {
    let mut mob = free(5.0, MobEffect::SLOW_FALLING, 0);
    mob.body.velocity[1] = 1.0;
    ticks(&mut mob, &Ceiling, 1);
    assert_eq!(mob.velocity[1], -0.01 * f64::from(0.98_f32));
}

/// An effect given with a duration acts the other way round on the undead too.
#[test]
fn instant_effects_are_the_reverse_for_the_undead() {
    let mut mob = Mob::new(&crate::mob::species::ZOMBIE, 1, 2, [0.5, 0.0, 0.5]);
    (mob.no_ai, mob.no_gravity, mob.health) = (true, true, 10.0);
    mob.add_effect(MobEffect::INSTANT_HEALTH, Instance::new(1, 1));
    assert_eq!(harmed(&mut mob, 1), [(1, Harm::Magic(12.0))]);
    mob.add_effect(MobEffect::INSTANT_DAMAGE, Instance::new(1, 0));
    assert!(harmed(&mut mob, 1).is_empty());
    assert_eq!(mob.health, 14.0);
}
