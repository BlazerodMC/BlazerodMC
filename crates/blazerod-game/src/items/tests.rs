use crate::experience_orb::Surroundings;
use std::time::Instant;

use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::{Compound, Tag};

use super::*;
use crate::inventory::Stack;

/// Stone everywhere under `y = 1`.
struct Floor;

impl BlockView for Floor {
    fn block_state(&self, _: i32, y: i32, _: i32) -> Option<BlockState> {
        (y < 1).then(|| Block::STONE.default_state())
    }
}

fn stone(count: i32, name: Option<usize>) -> Stack {
    let mut raw = Compound::new();
    if let Some(name) = name {
        let mut components = Compound::new();
        components.insert(
            "minecraft:custom_name",
            Tag::String(name.to_string().as_str().into()),
        );
        raw.insert("components", Tag::Compound(components));
    }
    Stack::new(Item::from_name("minecraft:stone").unwrap(), count, raw)
}

struct Run {
    items: Store,
    collider: Collider,
    random: LegacyRandom,
}

impl Run {
    fn new(items: impl IntoIterator<Item = ([f64; 3], Stack)>) -> Self {
        let mut run = Self {
            items: Store::default(),
            collider: Collider::default(),
            random: LegacyRandom::new(1),
        };
        for (id, (position, stack)) in items.into_iter().enumerate() {
            let item = ItemEntity::new(id as i32 + 1, 0, position, [0.0; 3], stack);
            run.items.insert(item);
        }
        run
    }

    fn tick(&mut self) {
        self.items.tick(
            &Floor,
            &mut self.collider,
            &mut self.random,
            &Surroundings::alone(-64),
            |_| true,
        );
        self.items.sweep(|_| {});
    }
}

#[test]
fn only_stacks_with_the_same_components_merge() {
    let at = [0.5, 1.0, 0.5];
    let mut run = Run::new([
        (at, stone(10, Some(1))),
        (at, stone(10, Some(2))),
        (at, stone(10, None)),
        (at, stone(10, Some(1))),
    ]);
    for _ in 0..40 {
        run.tick();
    }
    let left: Vec<(i32, i32)> = run
        .items
        .of::<ItemEntity>()
        .iter()
        .map(|i| (i.id, i.stack.count))
        .collect();
    // Equal counts: the one found absorbs the one that looks.
    assert_eq!(left, [(2, 10), (3, 10), (4, 20)]);
}

#[test]
fn only_stacks_reserved_for_the_same_player_merge() {
    let at = [0.5, 1.0, 0.5];
    let mut run = Run::new([
        (at, stone(10, None)),
        (at, stone(10, None)),
        (at, stone(10, None)),
    ]);
    run.items.at_mut::<ItemEntity>(0).unwrap().target = Some(7);
    run.items.at_mut::<ItemEntity>(2).unwrap().target = Some(7);
    for _ in 0..40 {
        run.tick();
    }
    let left: Vec<(i32, i32)> = run
        .items
        .of::<ItemEntity>()
        .iter()
        .map(|i| (i.id, i.stack.count))
        .collect();
    assert_eq!(left, [(2, 10), (3, 20)]);
}

/// The one that looks comes after the newcomer in the same tick, and the newcomer does not look.
#[test]
fn an_item_entering_a_section_is_found_in_the_same_tick() {
    let mut run = Run::new([
        ([15.9, 1.0, 0.5], stone(1, None)),
        ([15.6, 1.0, 0.5], stone(2, None)),
    ]);
    run.items.at_mut::<ItemEntity>(0).unwrap().velocity = [0.3, 0.0, 0.0];
    run.items.at_mut::<ItemEntity>(1).unwrap().ticks = 39;
    run.tick();
    let left: Vec<(i32, i32)> = run
        .items
        .of::<ItemEntity>()
        .iter()
        .map(|i| (i.id, i.stack.count))
        .collect();
    assert_eq!(left, [(2, 3)]);
}

/// Above 64, a merge gives items back: one that did not fit then does.
#[test]
fn a_stack_over_64_looks_at_all_its_neighbours() {
    let large = |count| {
        let mut components = Compound::new();
        components.insert("minecraft:max_stack_size", Tag::Int(99));
        let mut raw = Compound::new();
        raw.insert("components", Tag::Compound(components));
        Stack::new(Item::from_name("minecraft:stone").unwrap(), count, raw)
    };
    let at = [0.5, 1.0, 0.5];
    let mut run = Run::new([(at, large(70)), (at, large(20)), (at, large(30))]);
    run.items.at_mut::<ItemEntity>(2).unwrap().pickup_delay = 100;
    for _ in 0..40 {
        run.tick();
    }
    // The first leaves 64 and takes nothing from the third but its longer delay, then at 61.
    let first = run.items.get::<ItemEntity>(1).unwrap();
    assert_eq!((first.stack.count, first.pickup_delay), (64, 61));
}

/// Cost of a pile in one block: `cargo test --release -p blazerod-game --lib cost_of_a_pile --
/// --ignored --nocapture`.
#[test]
#[ignore = "measurement"]
fn cost_of_a_pile() {
    for (name, count, named) in [
        ("stacks of 33", 33, false),
        ("full stacks", 64, false),
        ("stacks of 33, all named apart", 33, true),
        ("stacks of 10, all named apart", 10, true),
    ] {
        for number in [1_000, 10_000] {
            let mut run =
                Run::new((0..number).map(|n| ([0.5, 1.0, 0.5], stone(count, named.then_some(n)))));
            let mut times: Vec<f64> = (0..40)
                .map(|_| {
                    let start = Instant::now();
                    run.tick();
                    start.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            times.sort_by(f64::total_cmp);
            println!(
                "{name}, {number}: median {:.3} ms, worst {:.1} ms",
                times[20], times[39]
            );
        }
    }
}
