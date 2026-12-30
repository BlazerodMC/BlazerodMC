//! What a tick of many entities and the files of one chunk cost. To be run in release:
//! `cargo test --release -p blazerod-game entity_bench -- --ignored --nocapture`

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use blazerod_data::Item;
use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::LegacyRandom;

use super::movement::tests::world;
use super::tests::{advance, game_with, join};
use super::{EntityJob, Game, Out};
use crate::experience_orb::ExperienceOrb;
use crate::inventory::Stack;
use crate::item_entity::ItemEntity;

/// Items, and as many orbs.
const EACH: usize = 2500;
/// Apart enough that nothing merges, and far enough from the player that no orb follows it.
const SPACING: f64 = 1.5;

/// A grid of items and one of orbs resting on the floor, on both sides of the player, whose
/// chunks have been read.
fn crowded() -> Game {
    let mut game = game_with(|rules| rules.view_distance = 12);
    join(&mut game, 1);
    // The orbs come from the files, so that they lie still and none meets another.
    let grid = |at: usize| ((at % 50) as f64 * SPACING, (at / 50) as f64 * SPACING);
    let mut orbs: HashMap<ChunkPos, Vec<Compound>> = HashMap::new();
    for at in 0..EACH {
        let (x, z) = grid(at);
        let position = [-12.5 - x, -60.0, z - 37.0];
        let pos = ChunkPos {
            x: (position[0].floor() as i32) >> 4,
            z: (position[2].floor() as i32) >> 4,
        };
        let orb = ExperienceOrb::new(0, at as u128 + 1, position, 1);
        orbs.entry(pos).or_default().push(orb.save());
    }
    for _ in 0..40 {
        advance(&mut game);
        for job in game.take_entity_jobs() {
            if let EntityJob::Read { pos, request } = job {
                let stored = orbs.remove(&pos).unwrap_or_default();
                game.entities_read(pos, request, stored);
            }
        }
    }
    assert!(orbs.is_empty(), "all chunks of the orbs are asked for");
    let stone = Item::from_name("minecraft:stone").unwrap();
    for at in 0..EACH {
        let (x, z) = grid(at);
        let id = game.spawn_item(
            [12.5 + x, -60.0, z - 37.0],
            Stack::new(stone, 64, Compound::new()),
        );
        assert!(game.items().get(id).is_some());
    }
    // They land.
    for _ in 0..100 {
        game.tick_entities();
    }
    assert_eq!((game.items().len(), game.orbs().len()), (EACH, EACH));
    assert!(game.items().iter().all(|item| item.age >= 100), "all tick");
    game
}

fn report(what: &str, mut times: Vec<Duration>) {
    times.sort_unstable();
    let micros = |at: usize| times[at].as_secs_f64() * 1e6;
    let n = times.len();
    println!(
        "{what}: median {:.1} us, p95 {:.1} us, {n} runs",
        micros(n / 2),
        micros(n * 95 / 100),
    );
}

#[test]
#[ignore = "a measurement"]
fn entity_bench() {
    let mut game = crowded();
    let ticks = (0..600).map(|_| {
        game.take_out(1);
        let start = Instant::now();
        game.tick_entities();
        start.elapsed()
    });
    report("tick of 2500 items and 2500 orbs", ticks.collect());

    // The chunk east of the player's, with a part of the items; the rest stays in the world.
    let pos = ChunkPos { x: 1, z: 0 };
    let (mut stores, mut loads) = (Vec::new(), Vec::new());
    let mut held = 0;
    for _ in 0..300 {
        let start = Instant::now();
        game.follow_entities(&[(pos, false)]);
        stores.push(start.elapsed());
        let entities = game
            .take_entity_jobs()
            .into_iter()
            .find_map(|job| match job {
                EntityJob::Write { entities, .. } => Some(entities),
                EntityJob::Read { .. } => None,
            });
        let entities = entities.expect("the chunk holds items");
        held = entities.len();
        game.follow_entities(&[(pos, true)]);
        let Some(&EntityJob::Read { request, .. }) = game.take_entity_jobs().first() else {
            panic!("the chunk is read again");
        };
        let start = Instant::now();
        game.entities_read(pos, request, entities);
        loads.push(start.elapsed());
    }
    println!("the chunk holds {held} entities among {}", 2 * EACH);
    report("storing that chunk", stores);
    report("loading that chunk", loads);
}

/// The 40 ticks after `/fill` breaks a box of dirt, with one player: the time of each tick, and a
/// digest of the packets sent and of the items left, which a change of speed must not change.
fn broken(to: &str) -> (usize, usize, Vec<f64>, u64) {
    let (mut game, player) = world(GameType::Creative, &[]);
    game.entities.random = LegacyRandom::new(818);
    for block in ["dirt", "air destroy"] {
        game.run_console(&format!("fill -16 -60 -16 {to} {block}"), true);
    }
    game.take_out(player);
    let thrown = game.items().len();
    let mut digest = DefaultHasher::new();
    let mut times = Vec::new();
    for _ in 0..40 {
        let start = Instant::now();
        game.tick_entities();
        times.push(start.elapsed().as_secs_f64() * 1e3);
        for out in game.take_out(player) {
            if let Out::Packet(bytes) = out {
                bytes.hash(&mut digest);
            }
        }
    }
    for item in game.items().iter() {
        let motion = [item.position, item.velocity].map(|v| v.map(f64::to_bits));
        (item.id, motion, item.stack.count, item.age).hash(&mut digest);
    }
    (thrown, game.items().len(), times, digest.finish())
}

#[test]
#[ignore = "a measurement"]
fn falling_items_bench() {
    let (thrown, left, times, digest) = broken("15 -29 15");
    let worst = times.iter().copied().fold(0.0, f64::max);
    println!(
        "{thrown} items, {left} left: 40 ticks {:.0} ms, worst {worst:.1} ms, digest {digest:x}",
        times.iter().sum::<f64>(),
    );
    println!(
        "each tick, ms: {:?}",
        times.iter().map(|t| *t as u32).collect::<Vec<_>>()
    );

    // A handful, many times over.
    let (mut sums, mut digests) = (Vec::new(), std::collections::HashSet::new());
    let mut held = (0, 0);
    for _ in 0..200 {
        let (thrown, left, times, digest) = broken("-7 -60 -7");
        sums.push(Duration::from_secs_f64(times.iter().sum::<f64>() / 40e3));
        digests.insert(digest);
        held = (thrown, left);
    }
    assert_eq!(digests.len(), 1);
    report(
        &format!(
            "{} items, {} left, mean tick of 40, digest {digests:x?}",
            held.0, held.1
        ),
        sums,
    );
}

/// One item of `kind`, which merges with none of another `at`.
fn distinct(kind: Item, at: i32) -> Stack {
    let mut data = Compound::new();
    data.insert("at", Tag::Int(at));
    let mut components = Compound::new();
    components.insert("minecraft:custom_data", Tag::Compound(data));
    let mut raw = Compound::new();
    raw.insert("components", Tag::Compound(components));
    Stack::new(kind, 1, raw)
}

/// #460: stacks which differ by their components, in one block, all of which look for each other.
#[test]
#[ignore = "a measurement"]
fn distinct_stacks_in_one_block_bench() {
    let mut game = game_with(|_| {});
    join(&mut game, 1);
    for _ in 0..40 {
        advance(&mut game);
    }
    let stone = Item::from_name("minecraft:stone").unwrap();
    for at in 0..10_000 {
        game.spawn_item([0.5, -60.0, 0.5], distinct(stone, at));
    }
    let worst = (0..40).map(|_| {
        let start = Instant::now();
        game.tick_entities();
        start.elapsed().as_secs_f64() * 1e3
    });
    let worst = worst.fold(0.0, f64::max);
    println!(
        "{} distinct stacks left, worst tick {worst:.0} ms",
        game.items().len()
    );
}

/// A pile of full stacks, which merge with nothing, resting at one point then falling; alone,
/// then with 50 single ones among them, which differ by their components: they look for a
/// neighbour as they fall, and find none.
#[test]
#[ignore = "a measurement"]
fn falling_pile_bench() {
    for (full, single) in [(2000, 0), (10_000, 0), (20_000, 0), (20_000, 50)] {
        let mut game = game_with(|_| {});
        game.entities.random = LegacyRandom::new(818);
        join(&mut game, 1);
        for _ in 0..40 {
            advance(&mut game);
        }
        let stone = Item::from_name("minecraft:stone").unwrap();
        for at in 0..full + single {
            let stack = if at < full {
                Stack::new(stone, 64, Compound::new())
            } else {
                distinct(stone, at)
            };
            let id = game.spawn_item([0.5, 40.0, 0.5], stack);
            let item = game.entities.store.get_mut::<ItemEntity>(id).unwrap();
            item.velocity = [0.0; 3];
        }
        let times: Vec<f64> = (0..40)
            .map(|_| {
                let start = Instant::now();
                game.tick_entities();
                start.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        println!(
            "pile of {full} full and {single} single stacks, {} left: 40 ticks {:.0} ms, worst {:.0} ms",
            game.items().len(),
            times.iter().sum::<f64>(),
            times.iter().copied().fold(0.0, f64::max),
        );
    }
}

/// What a player costs who looks for the orbs they touch, among many items and few orbs.
#[test]
#[ignore = "a measurement"]
fn orbs_touching_bench() {
    for (items, orbs) in [(10_000, 100), (2500, 2500), (0, 2500)] {
        for around in [10, orbs / 4] {
            let mut store = crate::entities::Store::default();
            for id in 0..items + orbs {
                // The orbs come last, the first `around` of them by the player.
                let x = if (items..items + around).contains(&id) {
                    0.5
                } else {
                    100.0 + f64::from(id % 200) * 2.0
                };
                let position = [x, -60.0, 0.5];
                let uuid = id as u128 + 1;
                if id < items {
                    let stack = Stack::new(
                        Item::from_name("minecraft:stone").unwrap(),
                        1,
                        Compound::new(),
                    );
                    store.insert(crate::item_entity::ItemEntity::new(
                        id, uuid, position, [0.0; 3], stack,
                    ));
                } else {
                    store.insert(ExperienceOrb::new(id, uuid, position, 1));
                }
            }
            let area = crate::collision::Bounds {
                min: [-1.0, -60.5, -1.0],
                max: [2.0, -58.0, 2.0],
            };
            let times = (0..2000).map(|_| {
                let start = Instant::now();
                let found = store.orbs_touching(std::hint::black_box(area));
                let time = start.elapsed();
                assert_eq!(found.len(), around as usize);
                time
            });
            report(
                &format!("{items} items, {orbs} orbs, {around} around"),
                times.collect(),
            );
        }
    }
}
