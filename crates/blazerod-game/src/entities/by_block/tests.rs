use std::collections::HashSet;

use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::Compound;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::*;
use crate::collision::{BlockView, Bounds, Collider};
use crate::experience_orb::Surroundings;
use crate::inventory::Stack;
use crate::item_entity::ItemEntity;
use crate::items::{meet, reached, reached_blocks};

/// Stone everywhere under `y = 14`, so that the piles lie across two sections.
struct Floor;

impl BlockView for Floor {
    fn block_state(&self, _: i32, y: i32, _: i32) -> Option<BlockState> {
        (y < 14).then(|| Block::STONE.default_state())
    }
}

fn pick(random: &mut LegacyRandom, of: usize) -> usize {
    random.next_int_bounded(of as i32) as usize
}

/// Some blocks across the borders of sections, on both sides of zero.
fn somewhere(random: &mut LegacyRandom) -> [f64; 3] {
    let mut within = |from: f64, width: f64| from + random.next_double() * width;
    [within(-8.0, 16.0), within(14.0, 4.0), within(8.0, 16.0)]
}

fn item(id: i32, random: &mut LegacyRandom) -> ItemEntity {
    let name = ["minecraft:stone", "minecraft:dirt"][pick(random, 2)];
    let count = [1, 16, 40, 64][pick(random, 4)];
    let stack = Stack::new(Item::from_name(name).unwrap(), count, Compound::new());
    let position = somewhere(random);
    let mut item = ItemEntity::new(id, id as u128 + 1, position, [0.0; 3], stack);
    item.velocity = [0, 1, 2].map(|_| random.next_double() * 0.6 - 0.3);
    item
}

/// Every item is in the block where it stands, once, and nothing else is.
fn assert_in_blocks(store: &Store) {
    let mut indexed = HashSet::new();
    if !store.blocks.kept {
        assert!(store.blocks.cells.is_empty());
        assert!(store.of::<ItemEntity>().len() < MANY);
        return;
    }
    for (&block, members) in &store.blocks.cells {
        assert!(!members.is_empty(), "{block:?}");
        for (slot, &at) in members.iter().enumerate() {
            let entry = &store.entries[at];
            assert!(!entry.gone);
            assert_eq!((entry.place.block, entry.place.slot), (block, slot));
            if entry.place.moved {
                assert!(store.blocks.moved.contains(&at), "{at}");
            } else {
                assert_eq!(block, cell(entry.entity.body().position));
            }
            assert!(indexed.insert(at), "{at}");
        }
    }
    let items = store.entries.iter().filter(|e| !e.gone);
    assert_eq!(indexed.len(), items.count());
}

/// The items near `area`, as the blocks give them and as the sections do.
fn both(store: &mut Store, area: Bounds, only: (Key, i32)) -> [Vec<usize>; 2] {
    let keep = |_, entity: &Entity| match entity {
        Entity::Item(item) => {
            !item.removed && item.stack.count <= only.1 && meet(item.bounds(), area)
        }
        _ => false,
    };
    let (mut by_blocks, mut by_sections) = (Vec::new(), Vec::new());
    let (low, high) = reached_blocks(area);
    store.find_in_blocks(low, high, only, keep, &mut by_blocks);
    let (low, high) = reached(area);
    store.find(low, high, Some(only), keep, &mut by_sections);
    [by_blocks, by_sections]
}

/// Items thrown, merging, moved, taken out and added for a few hundred ticks: the blocks always
/// give the list a plain search of the sections gives, in the same order.
#[test]
fn the_blocks_find_what_the_sections_find_in_the_same_order() {
    let mut random = LegacyRandom::new(818);
    let mut store = Store::default();
    let mut collider = Collider::default();
    let mut last = 0;
    let (mut found, mut merged, mut walked_by_blocks) = (0, 0, 0);
    let mut not_kept = 0;
    for tick in 0..400 {
        // A burst now and then, so that sections hold far more items than a search looks at.
        let added = if tick % 100 == 0 { 600 } else { 4 };
        for _ in 0..added {
            last += 1;
            store.insert(item(last, &mut random));
        }
        let around = Surroundings::alone(-64);
        let gone = store.tick(&Floor, &mut collider, &mut random, &around, |_| true);
        merged += gone.len();
        store.remove(&gone, |_| {});
        // Some are taken out, as an unload does, and some are put elsewhere.
        for _ in 0..3 {
            let id = 1 + pick(&mut random, last as usize) as i32;
            store.remove(&[id], |_| {});
            let id = 1 + pick(&mut random, last as usize) as i32;
            store.teleport(id, somewhere(&mut random));
        }
        // Nearly all go: too few are left to be kept by block, until the next burst.
        if tick == 250 {
            let ids = store.live().map(|entry| entry.entity.id());
            let ids: Vec<i32> = ids.filter(|id| id % 50 != 0).collect();
            store.remove(&ids, |_| {});
        }
        not_kept += usize::from(!store.blocks.kept);
        // In half of the ticks most go at once, which compacts the list.
        if tick % 97 == 96 {
            let ids = store.live().map(|entry| entry.entity.id());
            let ids: Vec<i32> = ids.filter(|id| id % 3 != 0).collect();
            store.remove(&ids, |_| {});
        }
        assert_in_blocks(&store);
        store.refresh_smallest();
        for _ in 0..60 {
            let at = somewhere(&mut random);
            let area = Bounds {
                min: [at[0] - 0.625, at[1], at[2] - 0.625],
                max: [at[0] + 0.625, at[1] + 0.25, at[2] + 0.625],
            };
            let name = ["minecraft:stone", "minecraft:dirt"][pick(&mut random, 2)];
            let key = Key::Item(Item::from_name(name).unwrap());
            let only = (key, [0, 24, 63][pick(&mut random, 3)]);
            let [by_blocks, by_sections] = both(&mut store, area, only);
            assert_eq!(by_blocks, by_sections, "tick {tick} {area:?}");
            found += by_blocks.len();
            let section = cell(area.min).map(|c| c >> 4);
            let held = store.groups(section, section);
            walked_by_blocks += usize::from(held.map(|(_, g)| g.members.len()).sum::<usize>() > 36);
        }
    }
    assert!(store.compactions > 0);
    assert!((1..200).contains(&not_kept), "{not_kept} ticks not kept");
    assert!(merged > 100, "{merged} merged");
    assert!(found > 1_000, "{found} found");
    assert!(
        walked_by_blocks > 1_000,
        "{walked_by_blocks} large sections"
    );
}

#[test]
fn an_empty_block_gives_its_memory_back() {
    let mut random = LegacyRandom::new(1);
    let mut store = Store::default();
    for id in 0..2000 {
        let mut item = item(id, &mut random);
        item.position = [f64::from(id), 20.0, 0.5];
        store.insert(item);
    }
    let taken = store.blocks.cells.capacity();
    let ids: Vec<i32> = (0..1800).collect();
    store.remove(&ids, |_| {});
    assert_eq!(store.blocks.cells.len(), 200);
    assert!(store.blocks.cells.capacity() < taken / 2);
    let ids: Vec<i32> = (1800..1999).collect();
    store.remove(&ids, |_| {});
    assert_eq!(store.blocks.cells.capacity(), 0);
}

/// `count` items at rest, spread over the floor of one section.
fn spread(store: &mut Store, first: i32, count: i32) {
    let mut random = LegacyRandom::new(2);
    for id in first..first + count {
        let mut item = item(id, &mut random);
        item.position = [
            f64::from(id % 16) + 0.5,
            20.0,
            f64::from(id / 16 % 16) + 0.5,
        ];
        item.velocity = [0.0; 3];
        store.insert(item);
    }
}

/// The items near `position`, of either kind, checked against the plain search.
fn near(store: &mut Store, position: [f64; 3]) -> Vec<usize> {
    let area = Bounds {
        min: [position[0] - 0.625, position[1], position[2] - 0.625],
        max: [position[0] + 0.625, position[1] + 0.25, position[2] + 0.625],
    };
    let mut all = Vec::new();
    for name in ["minecraft:stone", "minecraft:dirt"] {
        let key = Key::Item(Item::from_name(name).unwrap());
        let [by_blocks, by_sections] = both(store, area, (key, 64));
        assert_eq!(by_blocks, by_sections, "{position:?}");
        all.extend(by_blocks);
    }
    all
}

#[test]
fn a_search_among_many_reads_the_blocks_around_it_only() {
    let mut store = Store::default();
    spread(&mut store, 1, 1000);
    let section = [0, 1, 0];
    let looked = |store: &mut Store| {
        let before = store.blocks.looked;
        let (low, high) = ([4, 20, 4], [5, 20, 5]);
        let keys: Vec<Key> = store
            .groups(section, section)
            .map(|(&key, _)| key)
            .collect();
        for key in keys {
            store.find_in_blocks(low, high, (key, 64), |_, _| true, &mut Vec::new());
        }
        store.blocks.looked - before
    };
    // Four blocks of the 256, for each of the two kinds, with four items in each at most.
    let by_blocks = looked(&mut store);
    assert!((1..=40).contains(&by_blocks), "{by_blocks} looked at");
}

#[test]
fn the_blocks_are_taken_anew_when_there_come_to_be_many() {
    let mut store = Store::default();
    spread(&mut store, 1, MANY as i32 - 1);
    assert!(!store.blocks.kept);
    // They move while nothing follows their blocks.
    for id in 1..100 {
        store.teleport(id, [8.5, 21.0, 8.5]);
    }
    spread(&mut store, MANY as i32, 1);
    assert!(store.blocks.kept);
    assert_in_blocks(&store);
    assert!(near(&mut store, [8.5, 21.0, 8.5]).len() >= 99);
}

/// A search files anew what moved since the last one, and only then.
#[test]
fn what_moved_is_filed_anew_by_the_next_search() {
    let mut store = Store::default();
    spread(&mut store, 1, 1000);
    store.teleport(1, [8.5, 21.0, 8.5]);
    store.teleport(2, [8.5, 21.0, 8.5]);
    assert_eq!(store.blocks.moved.len(), 2);
    assert_eq!(near(&mut store, [8.5, 21.0, 8.5]).len(), 2);
    assert!(store.blocks.moved.is_empty());
    assert_in_blocks(&store);
}

/// A search which walks the list of one section and reads the blocks of the next files what
/// moved too.
#[test]
fn what_moved_is_filed_when_only_a_part_of_the_search_reads_blocks() {
    let mut store = Store::default();
    spread(&mut store, 1, 1000);
    // A pile in the section to the west, whose list is the walk to take.
    let mut random = LegacyRandom::new(3);
    for id in 2000..2100 {
        let mut pile = item(id, &mut random);
        pile.position = [-0.5, 20.0, 4.5];
        pile.velocity = [0.0; 3];
        store.insert(pile);
    }
    // One comes to the border, in the sparse section.
    store.teleport(1000, [0.5, 20.0, 4.5]);
    // Finds the same as the lists of the sections.
    near(&mut store, [0.2, 20.0, 4.5]);
}
