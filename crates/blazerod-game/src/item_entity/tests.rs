//! `vectors.txt`: trajectories of vanilla's `ItemEntity.tick`, run on its classes outside the
//! repository with a level made of the listed blocks, its entity sections, and one generator
//! (seed 42) for all items. Doubles as their bits in hexadecimal.
//!
//! `block x y z state`, `item id position velocity name count age delay`, `tick n` (ticks 0 to 3,
//! then every tenth), `is id position velocity on_ground age delay count` for each item still there.

use crate::experience_orb::Surroundings;
use std::collections::HashMap;

use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::entities::Store;

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

#[derive(Default)]
struct Scenario {
    name: String,
    world: World,
    items: Store,
    collider: Collider,
    ticked: i64,
}

fn double(word: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(word, 16).unwrap())
}

fn triple(words: &[&str]) -> [f64; 3] {
    [0, 1, 2].map(|a| double(words[a]))
}

fn number<T: std::str::FromStr<Err: std::fmt::Debug>>(word: &str) -> T {
    word.parse().unwrap()
}

type Seen = (i32, [u64; 3], [u64; 3], bool, i32, i32, i32);

fn bits(values: [f64; 3]) -> [u64; 3] {
    // Java prints every NaN alike; none is expected, and both zeros count as different.
    values.map(f64::to_bits)
}

#[test]
fn items_move_and_merge_as_in_vanilla() {
    let mut scenario = Scenario::default();
    let mut random = LegacyRandom::new(42);
    let mut expected: Vec<Seen> = Vec::new();
    let mut compared = 0;
    let lines = include_str!("vectors.txt").lines().chain(["scenario end"]);
    for line in lines {
        let words: Vec<&str> = line.split(' ').collect();
        if matches!(words[0], "scenario" | "tick") && !expected.is_empty() {
            let found: Vec<Seen> = scenario
                .items
                .of::<ItemEntity>()
                .iter()
                .map(|i| {
                    let (position, velocity) = (bits(i.position), bits(i.velocity));
                    let delay = i.pickup_delay;
                    (
                        i.id,
                        position,
                        velocity,
                        i.on_ground,
                        i.age,
                        delay,
                        i.stack.count,
                    )
                })
                .collect();
            let at = (&scenario.name, scenario.ticked - 1);
            assert_eq!(found, expected, "scenario and tick {at:?}");
            compared += expected.len();
            expected.clear();
        }
        match words[0] {
            "scenario" => {
                scenario = Scenario {
                    name: words[1].to_owned(),
                    ..Scenario::default()
                };
                random = LegacyRandom::new(42);
            }
            "block" => {
                let at = [1, 2, 3].map(|a| number(words[a]));
                let state = BlockState::from_id(number(words[4])).unwrap();
                scenario.world.0.insert(at, state);
            }
            "item" => {
                let item = Item::from_name(words[8]).unwrap();
                let stack = Stack::new(item, number(words[9]), Compound::new());
                let (position, velocity) = (triple(&words[2..]), triple(&words[5..]));
                let mut entity = ItemEntity::new(number(words[1]), 0, position, velocity, stack);
                entity.age = number(words[10]);
                entity.pickup_delay = number(words[11]);
                scenario.items.insert(entity);
            }
            "tick" => {
                while scenario.ticked <= number(words[1]) {
                    let Scenario {
                        world,
                        items,
                        collider,
                        ticked,
                        ..
                    } = &mut scenario;
                    items.tick(
                        world,
                        collider,
                        &mut random,
                        &Surroundings::alone(-64),
                        |_| true,
                    );
                    items.sweep(|_| {});
                    *ticked += 1;
                }
            }
            "is" => expected.push((
                number(words[1]),
                bits(triple(&words[2..])),
                bits(triple(&words[5..])),
                words[8] == "1",
                number(words[9]),
                number(words[10]),
                number(words[11]),
            )),
            _ => {}
        }
    }
    assert!(compared > 1_000, "{compared} states compared");
}

#[test]
fn a_merge_stops_at_64_and_the_rest_stays_where_it_was() {
    let mut components = Compound::new();
    components.insert("minecraft:max_stack_size", Tag::Int(99));
    let mut raw = Compound::new();
    raw.insert("components", Tag::Compound(components));
    let stack = |count| {
        Stack::new(
            Item::from_name("minecraft:stone").unwrap(),
            count,
            raw.clone(),
        )
    };
    let item = |id, count| ItemEntity::new(id, 0, [0.0; 3], [0.0; 3], stack(count));
    let (mut large, mut small) = (item(1, 60), item(2, 20));
    small.merge(&mut large);
    assert_eq!((large.stack.count, small.stack.count), (64, 16));
    assert!(large.dirty && !small.dirty && !small.removed);
}

#[test]
fn an_item_read_without_gravity_stays_in_the_air() {
    let mut raw = Compound::new();
    raw.insert("id", Tag::String("minecraft:stone".into()));
    let stack = Stack::new(Item::from_name("minecraft:stone").unwrap(), 1, raw);
    let mut entry = ItemEntity::new(1, 2, [8.5, 100.0, 8.5], [0.0; 3], stack).save();
    entry.insert("NoGravity", Tag::Byte(1));
    let item = ItemEntity::load(1, &entry, 2).unwrap();
    assert_eq!(item.save().get("NoGravity"), Some(&Tag::Byte(1)));

    let (world, mut items) = (World::default(), Store::default());
    items.insert(item);
    let mut random = LegacyRandom::new(1);
    let mut collider = Collider::default();
    for _ in 0..100 {
        items.tick(
            &world,
            &mut collider,
            &mut random,
            &Surroundings::alone(-64),
            |_| true,
        );
    }
    assert_eq!(
        items.of::<ItemEntity>().iter().next().unwrap().position,
        [8.5, 100.0, 8.5]
    );
}

/// What vanilla 26.4.1 gave for one `tick step` of these items over a slime block at y=99: a fast
/// fall, then one no faster than gravity, which an item with gravity would not bounce from.
#[test]
fn an_item_without_gravity_bounces_as_in_vanilla() {
    for (y, vy, bounced) in [
        (100.2, -0.5, 0.388_864_016_353_607_34),
        (100.02, -0.03, 0.023_206_401_096_534_806),
    ] {
        let mut raw = Compound::new();
        raw.insert("id", Tag::String("minecraft:stone".into()));
        let stack = Stack::new(Item::from_name("minecraft:stone").unwrap(), 1, raw);
        let mut item = ItemEntity::new(1, 2, [8.5, y, 8.5], [0.0, vy, 0.0], stack);
        item.no_gravity = true;

        let slime = Block::SLIME_BLOCK.default_state();
        let world = World(HashMap::from([([8, 99, 8], slime)]));
        let mut items = Store::default();
        items.insert(item);
        let mut random = LegacyRandom::new(1);
        let mut collider = Collider::default();
        items.tick(
            &world,
            &mut collider,
            &mut random,
            &Surroundings::alone(-64),
            |_| true,
        );
        let item = items.of::<ItemEntity>().iter().next().unwrap();
        assert_eq!(item.position, [8.5, 100.0, 8.5]);
        assert_eq!(item.velocity, [0.0, bounced, 0.0]);
    }
}
