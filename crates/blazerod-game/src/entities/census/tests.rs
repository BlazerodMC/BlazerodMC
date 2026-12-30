use std::collections::HashMap;

use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::super::Store;
use super::Counts;
use crate::mob::{COW, Category, Mob, Species};

static WILD: Species = Species {
    category: Category::Monster,
    ..COW
};

/// The counts by this test's own rule: every creature not kept for good, where it stands.
fn counted(store: &Store) -> HashMap<[i32; 2], Counts> {
    let mut chunks = HashMap::<[i32; 2], Counts>::new();
    for mob in store.of::<Mob>().iter().filter(|mob| !mob.persistent) {
        let at = [0, 2].map(|axis| (mob.position[axis] / 16.0).floor() as i32);
        chunks.entry(at).or_default()[mob.species.category.index()] += 1;
    }
    chunks
}

/// Random comings, goings, moves between chunks and creatures kept for good: the kept counts
/// are at every step those made anew.
#[test]
fn the_kept_counts_are_those_of_a_count_made_anew() {
    let mut random = LegacyRandom::new(902);
    let mut store = Store::default();
    let mut next = 0;
    let mut present: Vec<i32> = Vec::new();
    for step in 0..5_000 {
        let at = random.next_int_bounded(present.len().max(1) as i32) as usize;
        match random.next_int_bounded(5) {
            // Two comings for one going: the store fills.
            0 | 4 => {
                next += 1;
                let species = [&COW, &WILD][random.next_int_bounded(2) as usize];
                let x = f64::from(random.next_int_bounded(64) - 32);
                let mob = Mob::new(species, next, next as u128, [x, 64.0, 8.0]);
                store.insert(mob);
                present.push(next);
            }
            1 if !present.is_empty() => {
                let z = f64::from(random.next_int_bounded(64) - 32);
                store.teleport(present[at], [8.0, 64.0, z]);
            }
            2 if !present.is_empty() => {
                let at = store.index(present[at]).unwrap();
                let mob: &mut Mob = store.at_mut(at).unwrap();
                mob.persistent = !mob.persistent;
                store.reindex(at, &|_| true);
            }
            3 if !present.is_empty() => store.remove(&[present.swap_remove(at)], |_| {}),
            _ => {}
        }
        assert!(store.census_is_exact(), "step {step}");
        assert_eq!(store.census().chunks, counted(&store), "step {step}");
    }
    let total: u32 = store.census().total.iter().sum();
    assert!(total > 100, "{total}");
    assert!(store.census().chunks.len() > 3);
    store.remove(&present, |_| {});
    assert_eq!(store.census().total, [0; Category::COUNT]);
    assert!(store.census().chunks.is_empty());
}
