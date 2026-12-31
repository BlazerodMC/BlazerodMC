use std::collections::HashMap;

use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::Tag;

use super::*;
use crate::block::cases;

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

struct Range {
    world: World,
    collider: Collider,
    random: LegacyRandom,
}

impl Range {
    fn new() -> Self {
        Self {
            world: World::default(),
            collider: Collider::default(),
            random: LegacyRandom::new(1),
        }
    }

    fn set(&mut self, at: [i32; 3], block: Block) {
        self.world.0.insert(at, block.default_state());
    }

    fn tick(&mut self, arrow: &mut Arrow) {
        arrow.tick(&self.world, &mut self.collider, &mut self.random, -64, &[]);
    }
}

/// An arrow at the middle of the cell 0, 10, 0, flying at `velocity`.
fn flying(velocity: [f64; 3]) -> Arrow {
    let stack = Stack::plain(Item::ARROW, 1);
    let mut arrow = Arrow::new(1, 2, [0.5, 10.5, 0.5], stack);
    arrow.velocity = velocity;
    arrow
}

const DRAG: f64 = 0.99_f32 as f64;

#[test]
fn it_slows_and_falls_in_the_air_and_more_so_in_water() {
    let mut range = Range::new();
    let mut arrow = flying([2.0, 0.0, 0.0]);
    range.tick(&mut arrow);
    assert_eq!(arrow.position, [2.5, 10.5, 0.5]);
    assert_eq!(arrow.velocity, [2.0 * DRAG, -0.05, 0.0]);
    // A fifth of the way towards where it goes.
    assert_eq!(arrow.yaw, 18.0);
    for x in 0..8 {
        for y in 8..12 {
            range.set([x, y, 0], Block::WATER);
        }
    }
    let mut arrow = flying([1.0, 0.0, 0.0]);
    range.tick(&mut arrow);
    range.tick(&mut arrow);
    // Wet once it has flown a tick in the air: then 0.6, and no air drag.
    let water = f64::from(0.6_f32);
    assert_eq!(arrow.velocity[0], DRAG * water);
}

#[test]
fn it_stops_just_short_of_the_block_it_strikes_and_lasts_1200_ticks() {
    let mut range = Range::new();
    range.set([3, 10, 0], Block::STONE);
    let mut arrow = flying([5.0, 0.0, 0.0]);
    arrow.critical = true;
    range.tick(&mut arrow);
    assert_eq!(arrow.position, [3.0 - f64::from(0.05_f32), 10.5, 0.5]);
    assert_eq!((arrow.velocity, arrow.in_ground), ([0.0; 3], true));
    assert_eq!((arrow.shake, arrow.critical), (7, false));
    assert!(arrow.thud.is_some());
    for _ in 1..LIFETIME {
        range.tick(&mut arrow);
    }
    assert!(!arrow.removed);
    range.tick(&mut arrow);
    assert!(arrow.removed);
}

#[test]
fn it_falls_when_the_block_goes() {
    let mut range = Range::new();
    range.set([3, 10, 0], Block::STONE);
    let mut arrow = flying([5.0, 0.0, 0.0]);
    range.tick(&mut arrow);
    range.tick(&mut arrow);
    assert!(arrow.in_ground);
    range.world.0.clear();
    range.tick(&mut arrow);
    assert_eq!((arrow.in_ground, arrow.life), (false, 0));
    range.tick(&mut arrow);
    assert!(arrow.velocity[1] < 0.0);
}

#[test]
fn it_is_saved_and_read_back_and_wild_numbers_are_tamed() {
    let mut range = Range::new();
    range.set([3, 10, 0], Block::OAK_STAIRS);
    let mut arrow = flying([5.0, 0.0, 0.0]);
    arrow.pickup = Pickup::Allowed;
    arrow.owner = Some(7);
    range.tick(&mut arrow);
    let mut saved = arrow.save();
    let read = Arrow::load(9, &saved, 3).unwrap();
    assert_eq!((read.position, read.uuid), (arrow.position, 2));
    assert_eq!((read.in_ground, read.shake, read.life), (true, 7, 0));
    assert_eq!((read.pickup, read.owner), (Pickup::Allowed, Some(7)));
    assert_eq!(read.struck, arrow.struck);
    assert_eq!(read.save(), saved);
    saved.insert(
        "Motion",
        Tag::List([3.0e8, f64::NAN, 1.0].map(Tag::Double).to_vec()),
    );
    saved.insert("pickup", Tag::Byte(99));
    let read = Arrow::load(9, &saved, 3).unwrap();
    assert!(read.velocity.iter().all(|v| v.abs() <= 10.0));
    assert_eq!(read.pickup, Pickup::Disallowed);
    saved.insert(
        "Pos",
        Tag::List([f64::INFINITY, 0.0, 0.0].map(Tag::Double).to_vec()),
    );
    assert!(Arrow::load(9, &saved, 3).is_none());
}

/// Vanilla's `BowItem.getPowerForTime` and `Projectile.lerpRotation`, run on its classes outside
/// the repository: the bits of each answer.
#[test]
fn the_draw_and_the_turn_are_vanillas() {
    let mut lines: Vec<String> = (0..=40)
        .map(|ticks| format!("power {ticks} {:x}", power(ticks).to_bits()))
        .collect();
    for old in -6..=6 {
        for new in -6..=6 {
            let [a, b] = [old as f32 * 57.5, new as f32 * 29.75];
            let turned = lerp_rotation(a, b).to_bits();
            lines.push(format!(
                "lerp {:x} {:x} {turned:x}",
                a.to_bits(),
                b.to_bits()
            ));
        }
    }
    cases::check("arrow", &lines, lines.len(), &[0xe3ec_478e_249e_95e7]);
}

fn standing(id: i32, uuid: u128, x: f64, z: f64) -> Target {
    let position = [x, 9.0, z];
    Target {
        id,
        uuid,
        position,
        bounds: Bounds::player(position, 1.8),
        hittable: true,
        player: true,
        spared: false,
    }
}

fn fly_at(range: &mut Range, arrow: &mut Arrow, targets: &[Target]) -> Option<i32> {
    arrow.tick(
        &range.world,
        &mut range.collider,
        &mut range.random,
        -64,
        targets,
    );
    arrow.met.first().map(|met| met.0)
}

#[test]
fn the_nearest_on_the_way_is_met_and_the_shooter_only_once_left() {
    let mut range = Range::new();
    let targets = [standing(1, 10, 4.5, 0.5), standing(2, 20, 2.5, 0.5)];
    let mut arrow = flying([6.0, 0.0, 0.0]);
    assert_eq!(fly_at(&mut range, &mut arrow, &targets), Some(2));
    // Where it met the box, with its speed still whole.
    assert_eq!(arrow.position[0], 2.5 - f64::from(0.6_f32 / 2.0));
    assert_eq!(arrow.velocity, [6.0, 0.0, 0.0]);
    // Its shooter, not yet left, is passed through.
    let shooter = [standing(3, 7, 1.2, 0.5)];
    let mut arrow = flying([1.0, 0.0, 0.0]);
    arrow.owner = Some(7);
    assert_eq!(fly_at(&mut range, &mut arrow, &shooter), None);
    assert!(!arrow.left_owner);
    let mut arrow = flying([1.0, 0.0, 0.0]);
    arrow.owner = Some(8);
    assert_eq!(fly_at(&mut range, &mut arrow, &shooter), Some(3));
    // A line which starts inside a box does not enter it.
    let around = [standing(3, 7, 0.5, 0.5)];
    let mut arrow = flying([1.0, 0.0, 0.0]);
    arrow.owner = Some(8);
    assert_eq!(fly_at(&mut range, &mut arrow, &around), None);
    // Behind a wall there is nobody.
    range.set([1, 10, 0], Block::STONE);
    let mut arrow = flying([6.0, 0.0, 0.0]);
    assert_eq!(fly_at(&mut range, &mut arrow, &targets), None);
    assert!(arrow.in_ground);
}

#[test]
fn a_near_miss_counts_once_the_arrow_has_flown_a_while() {
    let mut range = Range::new();
    // The box ends 0.2 short of the line of flight.
    let targets = [standing(1, 10, 2.5, 1.0)];
    let mut arrow = flying([4.0, 0.0, 0.0]);
    assert_eq!(fly_at(&mut range, &mut arrow, &targets), None);
    let mut arrow = flying([4.0, 0.0, 0.0]);
    arrow.ticks = 20;
    assert_eq!(fly_at(&mut range, &mut arrow, &targets), Some(1));
    // It stays where it came within the margin, not on the box itself.
    let wide = 2.5 - f64::from(0.6_f32 / 2.0) - f64::from(0.3_f32);
    assert_eq!(arrow.position[0], wide);
}

#[test]
fn damage_comes_from_the_speed_and_a_critical_draw_adds_to_it() {
    let mut random = LegacyRandom::new(1);
    let mut arrow = flying([0.0, 0.0, 3.0]);
    assert_eq!(arrow.damage(arrow.base_damage, &mut random), 6);
    arrow.velocity = [0.0, 0.0, 1.01];
    assert_eq!(arrow.damage(arrow.base_damage, &mut random), 3);
    arrow.velocity = [0.0, 0.0, 3.0];
    arrow.critical = true;
    let drawn: std::collections::BTreeSet<i32> = (0..200)
        .map(|_| arrow.damage(arrow.base_damage, &mut random))
        .collect();
    assert_eq!(drawn.into_iter().collect::<Vec<_>>(), [6, 7, 8, 9, 10]);
    arrow.base_damage = f64::NAN;
    arrow.critical = false;
    assert_eq!(arrow.damage(arrow.base_damage, &mut random), 0);
    arrow.base_damage = 1.0e300;
    arrow.critical = true;
    assert_eq!(arrow.damage(arrow.base_damage, &mut random), i32::MAX);
}

/// A shot of `Projectile.shootFromRotation`, with vanilla's vector, sines and random source: the
/// spread, the turn and the movement of the shooter, on the ground or not.
#[test]
fn a_shot_is_spread_turned_and_carried_as_vanillas() {
    let turns: [[f32; 2]; 5] = [
        [0.0, 0.0],
        [90.0, -30.0],
        [-135.5, 45.0],
        [200.0, 89.5],
        [10.0, -90.0],
    ];
    let movements = [[0.0; 3], [0.2, -0.5, 0.1]];
    let mut lines = Vec::new();
    for seed in 1..=3 {
        for [yaw, pitch] in turns {
            for moved in movements {
                for ground in [false, true] {
                    let mut arrow = flying([0.0; 3]);
                    let random = &mut LegacyRandom::new(seed);
                    arrow.shoot([yaw, pitch], 3.0, 1.0, (moved, ground), random);
                    let [x, y, z] = arrow.velocity.map(f64::to_bits);
                    lines.push(format!(
                        "shot {seed} {:x} {:x} {:x} {} {x:x} {y:x} {z:x} {:x} {:x}",
                        yaw.to_bits(),
                        pitch.to_bits(),
                        moved[1].to_bits(),
                        u8::from(ground),
                        arrow.yaw.to_bits(),
                        arrow.pitch.to_bits(),
                    ));
                }
            }
        }
    }
    cases::check("arrow-shot", &lines, lines.len(), &[0x9e23_32ff_be20_337f]);
}

#[test]
fn a_saved_arrow_is_one_of_the_entities_of_its_chunk() {
    use crate::entities::Entity;
    let saved = flying([1.0, 0.0, 0.0]).save();
    let read = Entity::load(9, &saved, 3);
    assert!(matches!(read, Some(Entity::Arrow(_))), "{read:?}");
}

#[test]
fn the_spared_and_the_untouchable_are_flown_through() {
    let mut range = Range::new();
    let owner = standing(3, 7, -5.0, 0.5);
    let mut spared = standing(1, 10, 2.5, 0.5);
    spared.spared = true;
    let mut arrow = flying([6.0, 0.0, 0.0]);
    arrow.owner = Some(7);
    assert_eq!(fly_at(&mut range, &mut arrow, &[owner, spared]), None);
    // An arrow no player shot spares nobody.
    let mut arrow = flying([6.0, 0.0, 0.0]);
    assert_eq!(fly_at(&mut range, &mut arrow, &[spared]), Some(1));
    let mut gone = standing(1, 10, 2.5, 0.5);
    gone.hittable = false;
    let mut arrow = flying([6.0, 0.0, 0.0]);
    assert_eq!(fly_at(&mut range, &mut arrow, &[gone]), None);
}
