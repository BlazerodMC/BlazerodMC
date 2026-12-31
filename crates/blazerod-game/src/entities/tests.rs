use crate::experience_orb::Surroundings;
use std::collections::HashSet;

use blazerod_data::{Block, BlockState, Item};
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::collision::{BlockView, Bounds, Collider};
use crate::inventory::Stack;

/// Stone everywhere under `y = 1`.
struct Floor;

impl BlockView for Floor {
    fn block_state(&self, _: i32, y: i32, _: i32) -> Option<BlockState> {
        (y < 1).then(|| Block::STONE.default_state())
    }
}

fn item(id: i32, position: [f64; 3], count: i32) -> ItemEntity {
    let stone = Item::from_name("minecraft:stone").unwrap();
    let stack = Stack::new(stone, count, Compound::new());
    ItemEntity::new(id, id as u128, position, [0.0; 3], stack)
}

/// Each entity is in the part of the section it stands in, once, and nothing else is indexed.
fn assert_indexed(store: &Store) {
    let mut indexed: Vec<usize> = Vec::new();
    for (&[x, z], column) in &store.columns {
        assert!(!column.sections.is_empty(), "{x} {z}");
        for (&y, groups) in &column.sections {
            assert!(!groups.is_empty(), "{x} {y} {z}");
            for (key, group) in groups {
                assert!(!group.members.is_empty(), "{key:?}");
                for &at in &group.members {
                    let entity = &store.entries[at].entity;
                    assert_eq!(section(entity.body().position), [x, y as i32, z]);
                    assert_eq!(entity.key(), *key);
                }
                indexed.extend(&group.members);
            }
        }
    }
    indexed.sort_unstable();
    let present: Vec<usize> = (0..store.entries.len())
        .filter(|&at| !store.entries[at].gone)
        .collect();
    assert_eq!(indexed, present);
    let uuids = store.live().map(|entry| entry.entity.uuid());
    let held: HashSet<_> = store.uuids.keys().copied().collect();
    assert_eq!(uuids.collect::<HashSet<_>>(), held);
}

#[test]
fn one_index_follows_the_moves_and_removals_of_all_kinds() {
    let mut store = Store::default();
    // Two that merge before the others move, and two across a section border.
    store.insert(item(1, [2.5, 1.0, 2.5], 1));
    store.insert(item(2, [2.5, 1.0, 2.5], 1));
    store.insert(item(3, [15.5, 1.0, 2.5], 64));
    store.insert(ExperienceOrb::new(4, 4, [3.5, 1.0, 3.5], 7));
    store.insert(item(5, [-0.5, 1.0, 2.5], 64));
    for at in [2, 4] {
        store.at_mut::<ItemEntity>(at).unwrap().velocity = [0.9, 0.0, 0.0];
    }
    let (mut collider, mut random) = (Collider::default(), LegacyRandom::new(1));
    for _ in 0..40 {
        store.tick(
            &Floor,
            &mut collider,
            &mut random,
            &Surroundings::alone(-64),
            |_| true,
        );
        let mut gone = 0;
        store.sweep(|_| gone += 1);
        assert_indexed(&store);
    }
    let items = store.of::<ItemEntity>();
    assert_eq!((items.len(), store.of::<ExperienceOrb>().len()), (3, 1));
    let crossed = items.iter().filter(|item| item.position[0] >= 16.0);
    assert_eq!(crossed.count(), 1);
    assert!(items.get(5).unwrap().position[0] > 0.0);
    assert!(items.get(4).is_none(), "an orb is not an item");
}

/// `EntitySection` holds all kinds in one list: what looks at all kinds, or at several keys,
/// finds them in the order they arrived.
#[test]
fn a_section_gives_its_entities_by_arrival() {
    let mut store = Store::default();
    let dirt = Item::from_name("minecraft:dirt").unwrap();
    for id in 0..20 {
        let mut entity = item(id, [0.5, 1.0, 0.5], 1);
        if id % 3 == 0 {
            entity.stack = Stack::new(dirt, 1, Compound::new());
        }
        store.insert(entity);
    }
    // One leaves the section and comes back: it is the last.
    store.teleport(4, [20.5, 1.0, 0.5]);
    store.teleport(4, [0.5, 1.0, 0.5]);
    let area = Bounds {
        min: [0.0, 0.0, 0.0],
        max: [1.0, 2.0, 1.0],
    };
    let mut expected: Vec<i32> = (0..20).filter(|&id| id != 4).collect();
    expected.push(4);
    assert_eq!(store.items_within(area, |_| true), expected);
}

/// `vectors.txt`: the order of `EntityTickList` under vanilla's `PersistentEntitySectionManager`,
/// run on its classes outside the repository, as entities come, move from chunk to chunk and go
/// and as chunks start and stop to tick, also during a tick of the list.
#[test]
fn entities_tick_in_the_order_of_vanillas_list() {
    let mut store = Store::default();
    let mut ticking = HashSet::new();
    // The list as it was when the tick of the list began.
    let mut running = Vec::new().into_iter();
    let ids = |store: &Store| -> Vec<i32> {
        let order = store.tick_order().into_iter();
        order.map(|at| store.entries[at].entity.id()).collect()
    };
    let mut compared = 0;
    for (line, text) in include_str!("vectors.txt").lines().enumerate() {
        let (op, rest) = text.split_once(' ').unwrap_or((text, ""));
        let numbers: Vec<i32> = rest.split(' ').filter_map(|n| n.parse().ok()).collect();
        match op {
            "scenario" => {
                store = Store::default();
                ticking.clear();
            }
            "chunk" => {
                let at = [numbers[0], numbers[1]];
                if numbers[2] == 1 {
                    ticking.insert(at);
                } else {
                    ticking.remove(&at);
                }
                store.follow(|chunk| ticking.contains(&chunk));
            }
            "spawn" => {
                let position = [1, 2, 3].map(|a| f64::from(numbers[a]));
                let mut entity = item(numbers[0], position, 1);
                // A section holds several kinds, which have no order of their own.
                if numbers[0] % 3 == 0 {
                    let dirt = Item::from_name("minecraft:dirt").unwrap();
                    entity.stack = Stack::new(dirt, 1, Compound::new());
                }
                store.add(entity, |chunk| ticking.contains(&chunk));
            }
            "move" => {
                let at = store.index(numbers[0]).unwrap();
                let position = [1, 2, 3].map(|a| f64::from(numbers[a]));
                store.entries[at].entity.body_mut().position = position;
                store.reindex(at, &|chunk| ticking.contains(&chunk));
            }
            "remove" => {
                let at = store.index(numbers[0]).unwrap();
                store.entries[at].entity.remove();
                store.sweep(|_| {});
            }
            "loop" => running = ids(&store).into_iter(),
            // Those gone since the loop began are passed over.
            "visit" => {
                let visited = running.find(|&id| store.index(id).is_some());
                assert_eq!(visited, Some(numbers[0]), "line {}", line + 1);
                compared += 1;
            }
            "end" => {
                let left = running.find(|&id| store.index(id).is_some());
                assert_eq!(left, None, "line {}", line + 1);
            }
            "list" => {
                assert_eq!(ids(&store), numbers, "line {}", line + 1);
                compared += numbers.len();
            }
            _ => panic!("{text}"),
        }
    }
    assert!(compared > 3000, "{compared} compared");
}

/// Those taken out leave their places until they are half of the list.
#[test]
fn the_places_of_those_gone_are_closed_once_they_are_half() {
    let mut store = Store::default();
    for id in 0..10 {
        store.insert(item(id, [0.5, 1.0, 0.5], 64));
    }
    store.remove(&[2, 3, 4, 5, 6], |_| {});
    assert_eq!((store.places(), store.compactions), (10, 0));
    assert_eq!((store.index(3), store.holds(3)), (None, false));
    assert_eq!(store.of::<ItemEntity>().len(), 5);
    assert_indexed(&store);
    // One already gone is passed over.
    let mut told = 0;
    store.remove(&[3, 7], |_| told += 1);
    assert_eq!((told, store.places(), store.compactions), (1, 4, 1));
    assert_eq!((store.index(8), store.holds(8)), (Some(2), true));
    assert_indexed(&store);
}

#[test]
fn chunks_which_start_to_tick_together_enter_the_list_by_x_then_z() {
    let mut store = Store::default();
    let chunks: [[i8; 2]; 8] = [
        [3, 0],
        [-2, 5],
        [0, 0],
        [3, -4],
        [-2, -1],
        [1, 1],
        [0, -7],
        [2, 2],
    ];
    for (id, chunk) in (0..).zip(chunks) {
        let [x, z] = chunk.map(|c| f64::from(c) * 16.0 + 0.5);
        store.add(item(id, [x, 1.0, z], 1), |_| false);
    }
    store.follow(|_| true);
    let order = store.tick_order().into_iter();
    let order: Vec<i32> = order.map(|at| store.entries[at].entity.id()).collect();
    assert_eq!(order, [4, 1, 6, 2, 5, 7, 3, 0]);
}

/// `scanForMerges` discards those it takes as the section gives them: by arrival.
#[test]
fn orbs_taken_by_a_merge_go_in_the_order_they_arrived() {
    let mut store = Store::default();
    // Of one group: their IDs are 40 apart.
    for id in [0, 40, 80, 120] {
        store.insert(ExperienceOrb::new(id, id as u128, [0.5, 1.0, 0.5], 7));
    }
    // One leaves the section and comes back: it is the last.
    store.teleport(40, [20.5, 1.0, 0.5]);
    store.teleport(40, [0.5, 1.0, 0.5]);
    let gone = store.tick(
        &Floor,
        &mut Collider::default(),
        &mut LegacyRandom::new(1),
        &Surroundings::alone(-64),
        |_| true,
    );
    assert_eq!(gone, [80, 120, 40]);
}

/// Whoever removes during a pass, what it has still to reach stays where it was.
#[test]
fn a_removal_during_a_pass_moves_nothing() {
    let mut store = Store::default();
    for id in 1..=8 {
        store.insert(item(id, [f64::from(id) * 3.0, 1.0, 2.5], 1));
    }
    let (mut collider, mut random) = (Collider::default(), LegacyRandom::new(1));
    let mut pass = store.begin_tick();
    store.remove(&[1, 2, 3, 4, 5, 6], |_| {});
    assert_eq!(store.compactions, 0);
    let around = Surroundings::alone(-64);
    let stop = store.resume(
        &mut pass,
        &Floor,
        &mut collider,
        &mut random,
        &around,
        |_| true,
    );
    assert_eq!(stop, None);
    let left = store.of::<ItemEntity>();
    assert_eq!(left.len(), 2);
    assert!(left.iter().all(|item| item.ticks == 1));
    assert_indexed(&store);
    // Nor is one which went while it was out for its own tick filed again.
    store.entries[0].entity.body_mut().position = [100.0, 1.0, 2.5];
    store.settled(&mut pass, 0, |_| true);
    assert_indexed(&store);
    // The removal which follows the pass closes the gaps.
    store.remove(&[], |_| {});
    assert_eq!(store.compactions, 1);
    assert_indexed(&store);
}
