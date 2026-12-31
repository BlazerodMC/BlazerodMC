use std::collections::HashMap;

use blazerod_data::{Block, BlockState};
use blazerod_nbt::{Compound, Tag};

use super::*;
use crate::game::{DOORS, FENCES};
use crate::item_entity::nbt::words;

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
    for x in -2..=2 {
        for z in -2..=2 {
            world.0.insert([x, -1, z], Block::STONE.default_state());
            for y in 0..depth {
                world.0.insert([x, y, z], block.default_state());
            }
        }
    }
    world
}

fn cow(height: f64) -> Mob {
    Mob::new(&COW, 1, 2, [0.5, height, 0.5])
}

fn ticks(mob: &mut Mob, world: &World, count: u32) {
    let mut collider = Collider::default();
    for _ in 0..count {
        mob.tick(world, &mut collider, &[], -64);
    }
}

#[test]
fn a_cow_falls_with_the_gravity_and_drag_of_the_living_and_lands() {
    let mut mob = cow(5.0);
    let air = World::default();
    ticks(&mut mob, &air, 2);
    // Gravity is taken after the movement: nothing in the first tick.
    let first = -0.08 * f64::from(0.98_f32);
    assert_eq!(mob.position[1], 5.0 + first);
    assert_eq!(mob.velocity[1], (first - 0.08) * f64::from(0.98_f32));
    let floor = world(Block::AIR, 0);
    ticks(&mut mob, &floor, 40);
    assert_eq!((mob.position[1], mob.on_ground), (0.0, true));
    assert_eq!(mob.fall_distance, 0.0);
}

#[test]
fn water_slows_the_fall_more_than_lava() {
    let fallen = |block| {
        let mut mob = cow(5.0);
        ticks(&mut mob, &world(block, 10), 10);
        5.0 - mob.position[1]
    };
    let (air, water, lava) = (
        fallen(Block::AIR),
        fallen(Block::WATER),
        fallen(Block::LAVA),
    );
    assert!(
        air > 2.0 && water < lava && lava < 0.5,
        "{air} {water} {lava}"
    );
}

#[test]
fn a_cow_without_ai_stays_where_it_is() {
    let mut mob = cow(5.0);
    mob.no_ai = true;
    ticks(&mut mob, &World::default(), 10);
    assert_eq!(mob.position[1], 5.0);
}

#[test]
fn a_baby_is_half_as_large_and_grows_up() {
    let mut mob = cow(0.0);
    mob.set_age(-2);
    assert_eq!(mob.bounds().max[1], f64::from(0.7_f32));
    ticks(&mut mob, &world(Block::AIR, 0), 1);
    assert!(mob.baby());
    ticks(&mut mob, &world(Block::AIR, 0), 1);
    assert_eq!((mob.age, mob.baby()), (0, false));
    assert_eq!(mob.bounds().max[1], f64::from(1.4_f32));
}

fn entry(pairs: &[(&str, Tag)]) -> Compound {
    let mut data = Compound::new();
    data.insert("id", Tag::String("minecraft:cow".into()));
    for (key, tag) in pairs {
        data.insert(*key, tag.clone());
    }
    data
}

fn doubles(numbers: [f64; 3]) -> Tag {
    Tag::List(numbers.map(Tag::Double).to_vec())
}

#[test]
fn a_cow_is_read_back_as_it_was_saved_with_what_is_not_known() {
    let mut mob = cow(3.0);
    (mob.health, mob.left_handed, mob.variant) = (4.5, true, 2);
    mob.set_age(-100);
    mob.velocity = [0.1, -0.2, 0.3];
    let mut saved = mob.save();
    saved.insert("SomethingElse", Tag::Int(7));
    let back = Mob::load(9, &saved, 0).unwrap();
    assert_eq!((back.id, back.uuid), (9, 2));
    assert_eq!(
        (back.health, back.left_handed, back.variant, back.age),
        (4.5, true, 2, -100)
    );
    assert_eq!(back.velocity, [0.1, -0.2, 0.3]);
    assert_eq!(back.save(), saved);
}

#[test]
fn a_hostile_entry_is_bounded_or_left_alone() {
    let nan = entry(&[("Pos", doubles([0.0, f64::NAN, 0.0]))]);
    assert!(Mob::load(1, &nan, 2).is_none());
    let short = entry(&[("Pos", Tag::List(vec![Tag::Double(1.0)]))]);
    assert!(Mob::load(1, &short, 2).is_none());
    let mut other = entry(&[]);
    other.insert("id", Tag::String("minecraft:wolf".into()));
    assert!(Mob::load(1, &other, 2).is_none());
    let wild = entry(&[
        ("Pos", doubles([1.0e300, 0.0, 0.0])),
        ("Motion", doubles([f64::INFINITY, 0.0, 0.0])),
        ("Health", Tag::Float(f32::NAN)),
        ("Age", Tag::Int(i32::MIN)),
        ("variant", Tag::String("minecraft:purple".into())),
        ("UUID", words(5)),
    ]);
    let mob = Mob::load(1, &wild, 2).unwrap();
    assert_eq!(mob.position[0], 3.000_051_2e7);
    assert_eq!(mob.velocity, [0.0; 3]);
    assert_eq!((mob.health, mob.uuid, mob.baby()), (10.0, 5, true));
    assert_eq!(mob.variant, cow(0.0).variant);
}

#[test]
fn the_variant_follows_the_climate_of_the_biome() {
    let registry = &blazerod_data::synced::WORLDGEN_BIOME.registry;
    let variants = &blazerod_data::synced::COW_VARIANT.registry;
    let chosen = |biome: &str| -> Vec<&str> {
        let found = COW.variants_for(registry.id(biome));
        let names = found
            .iter()
            .map(|&rank| variants.entries[usize::from(rank)]);
        names.collect()
    };
    assert_eq!(chosen("minecraft:plains"), ["minecraft:temperate"]);
    assert_eq!(chosen("minecraft:snowy_plains"), ["minecraft:cold"]);
    assert_eq!(chosen("minecraft:desert"), ["minecraft:warm"]);
}

#[test]
fn the_age_of_an_adult_counts_down_after_breeding() {
    let mut mob = cow(0.0);
    mob.set_age(5);
    ticks(&mut mob, &world(Block::AIR, 0), 2);
    assert_eq!(mob.age, 3);
}

#[test]
fn what_cannot_be_held_is_left_unread_and_what_is_not_known_is_kept() {
    let mounted = entry(&[("Passengers", Tag::List(vec![Tag::Compound(entry(&[]))]))]);
    assert!(Mob::load(1, &mounted, 2).is_none());
    let mut base = Compound::new();
    base.insert("id", Tag::String("minecraft:max_health".into()));
    base.insert("base", Tag::Double(40.0));
    let strong = entry(&[
        ("attributes", Tag::List(vec![Tag::Compound(base)])),
        ("Health", Tag::Float(35.0)),
        ("variant", Tag::String("mod:purple".into())),
    ]);
    let attributes = strong.get("attributes").unwrap().clone();
    let unhurt = entry(&[("attributes", attributes)]);
    assert_eq!(Mob::load(1, &unhurt, 2).unwrap().health, 40.0);
    let mob = Mob::load(1, &strong, 2).unwrap();
    let saved = mob.save();
    assert_eq!(saved.get("Health"), Some(&Tag::Float(35.0)));
    assert_eq!(saved.get("variant"), strong.get("variant"));
}

#[test]
fn only_a_stronger_hit_adds_damage_during_the_first_half_of_the_cooldown() {
    let mut mob = cow(0.0);
<<<<<<< HEAD
    assert_eq!(mob.hurt(2.0, false, false, 1.0), Some(true));
    assert_eq!(mob.hurt(2.0, false, false, 1.0), None);
    assert_eq!(mob.hurt(3.0, false, false, 1.0), Some(false));
    assert_eq!(mob.health, 7.0);
    ticks(&mut mob, &world(Block::AIR, 0), 10);
    assert_eq!(mob.hurt(1.0, false, false, 1.0), Some(true));
    assert_eq!(mob.hurt(0.5, false, false, 1.0), None);
    assert_eq!(mob.health, 6.0);
    // `NaN` is the largest of damages, as for vanilla.
    assert_eq!(mob.hurt(f32::NAN, false, false, 1.0), Some(false));
=======
    assert_eq!(mob.hurt(2.0, false, false, 0.0), Some(true));
    assert_eq!(mob.hurt(2.0, false, false, 0.0), None);
    assert_eq!(mob.hurt(3.0, false, false, 0.0), Some(false));
    assert_eq!(mob.health, 7.0);
    ticks(&mut mob, &world(Block::AIR, 0), 10);
    assert_eq!(mob.hurt(1.0, false, false, 0.0), Some(true));
    assert_eq!(mob.hurt(0.5, false, false, 0.0), None);
    assert_eq!(mob.health, 6.0);
    // `NaN` is the largest of damages, as for vanilla.
    assert_eq!(mob.hurt(f32::NAN, false, false, 0.0), Some(false));
>>>>>>> origin/main
    assert!(mob.dead());
}

#[test]
fn a_dead_cow_stays_twenty_ticks() {
    let mut mob = cow(0.0);
<<<<<<< HEAD
    assert_eq!(mob.hurt(100.0, false, false, 1.0), Some(true));
    assert!(mob.dead() && mob.hurt(1.0, false, false, 1.0).is_none());
=======
    assert_eq!(mob.hurt(100.0, false, false, 0.0), Some(true));
    assert!(mob.dead() && mob.hurt(1.0, false, false, 0.0).is_none());
>>>>>>> origin/main
    let floor = world(Block::AIR, 0);
    ticks(&mut mob, &floor, 19);
    assert!(!mob.removed);
    ticks(&mut mob, &floor, 1);
    assert!(mob.removed);
}

/// `DeathTime` is kept: a cow read while it dies only has the rest of its twenty ticks.
#[test]
fn a_dying_cow_read_back_goes_after_what_was_left() {
    let mut mob = cow(0.0);
<<<<<<< HEAD
    mob.hurt(100.0, false, false, 1.0);
=======
    mob.hurt(100.0, false, false, 0.0);
>>>>>>> origin/main
    ticks(&mut mob, &world(Block::AIR, 0), 15);
    let mut mob = Mob::load(1, &mob.save(), 2).unwrap();
    ticks(&mut mob, &world(Block::AIR, 0), 4);
    assert!(!mob.removed);
    ticks(&mut mob, &world(Block::AIR, 0), 1);
    assert!(mob.removed);
}

/// A body is not hurt again, even after the cooldown.
#[test]
fn a_dead_cow_takes_no_later_hit() {
    let mut mob = cow(0.0);
<<<<<<< HEAD
    mob.hurt(100.0, false, false, 1.0);
    ticks(&mut mob, &world(Block::AIR, 0), 15);
    assert_eq!(mob.hurt(5.0, false, false, 1.0), None);
=======
    mob.hurt(100.0, false, false, 0.0);
    ticks(&mut mob, &world(Block::AIR, 0), 15);
    assert_eq!(mob.hurt(5.0, false, false, 0.0), None);
>>>>>>> origin/main
}

/// What the world noted in each of `count` ticks, with the tick.
fn harmed(mob: &mut Mob, world: &World, count: u32) -> Vec<(u32, harm::Harm)> {
    let mut collider = Collider::default();
    let mut all = Vec::new();
    for tick in 1..=count {
        mob.tick(world, &mut collider, &[], -64);
        all.extend(
            std::mem::take(&mut mob.harms)
                .into_iter()
                .map(|h| (tick, h)),
        );
    }
    all
}

#[test]
fn a_landing_is_noted_with_its_height_and_the_block() {
    let mut mob = cow(8.0);
    let found = harmed(&mut mob, &world(Block::AIR, 0), 60);
    let &[(_, harm::Harm::Fall(distance, on))] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert!((distance - 8.0).abs() < 1.0e-6, "{distance}");
    assert_eq!(on.block(), Block::STONE);
}

#[test]
fn air_is_lost_under_water_and_drowning_starts_20_ticks_after_none() {
    let mut mob = cow(0.0);
    mob.no_ai = true;
    let pool = world(Block::WATER, 3);
    let found = harmed(&mut mob, &pool, 320);
    assert_eq!(found, [(320, harm::Harm::Drown)]);
    assert_eq!(mob.air, 0);
    assert_eq!(harmed(&mut mob, &pool, 20), [(20, harm::Harm::Drown)]);
    harmed(&mut mob, &World::default(), 3);
    assert_eq!(mob.air, 12);
}

#[test]
fn fire_sets_a_cow_alight_and_it_burns_once_a_second_until_water() {
    let mut mob = cow(0.0);
    mob.no_ai = true;
    harmed(&mut mob, &world(Block::FIRE, 1), 1);
    assert_eq!(mob.fire, 160);
    let found = harmed(&mut mob, &world(Block::AIR, 0), 41);
    let burnt: Vec<u32> = found.iter().map(|(tick, _)| *tick).collect();
    assert_eq!(burnt, [1, 21, 41]);
    harmed(&mut mob, &world(Block::WATER, 1), 1);
    assert_eq!(mob.fire, 0);
}

#[test]
fn lava_and_a_wall_over_the_eyes_are_noted() {
    let mut mob = cow(0.0);
    mob.no_ai = true;
    let found = harmed(&mut mob, &world(Block::LAVA, 1), 1);
    assert_eq!(found, [(1, harm::Harm::Lava)]);
    assert_eq!(mob.fire, 300);
    let mut mob = cow(0.0);
    mob.no_ai = true;
    let found = harmed(&mut mob, &world(Block::STONE, 2), 1);
    assert_eq!(found, [(1, harm::Harm::Wall)]);
}

/// `lastHurtByPlayerMemoryTime`: a hit counts for 100 ticks.
#[test]
fn a_hit_of_a_player_counts_for_100_ticks() {
    let mut mob = cow(0.0);
    mob.hurt_by_player();
    ticks(&mut mob, &world(Block::AIR, 0), 99);
    assert!(mob.player_kill());
    ticks(&mut mob, &world(Block::AIR, 0), 1);
    assert!(!mob.player_kill());
}

thread_local! {
    /// The tags looked up by name by this test.
    pub(super) static BY_NAME: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The blocks of the table are those of the tags, no more and no less.
#[test]
fn the_tags_of_walking_are_those_of_the_data() {
    let every = Block::REGISTRY.entries.iter();
    for block in every.filter_map(|name| Block::from_name(name)) {
        assert_eq!(climbable(block), tagged(block, "minecraft:climbable"));
        let shut = tagged(block, "minecraft:doors") || tagged(block, "minecraft:fences");
        assert_eq!(block_tagged(block, DOORS | FENCES), shut);
    }
    assert!(climbable(Block::LADDER) && !climbable(Block::STONE));
}

#[test]
fn the_particles_of_a_scaled_cow_are_spread_as_wide_as_it_is() {
    let mut plain = cow(0.0);
    // The same draws for both.
    let mut scaled = plain.clone();
    scaled.scale = 2.0;
    let [x, y, z] = plain.position;
    let [a, b] = [plain.somewhere(), scaled.somewhere()];
    for (offset, doubled) in [(a[0] - x, b[0] - x), (a[2] - z, b[2] - z)] {
        assert!((doubled - 2.0 * offset).abs() < 1e-9, "{a:?} {b:?}");
    }
    assert!(((b[1] - y - 0.5) - 2.0 * (a[1] - y - 0.5)).abs() < 1e-9);
}
