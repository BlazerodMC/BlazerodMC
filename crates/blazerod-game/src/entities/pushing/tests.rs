use blazerod_data::{Block, BlockState};

use blazerod_worldgen::random::RandomSource;

use super::*;
use crate::mob::{COW, Species};

/// Air, and a ladder in one cell.
struct World(Option<[i32; 3]>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        let ladder = self.0 == Some([x, y, z]);
        Some(if ladder { Block::LADDER } else { Block::AIR }.default_state())
    }
}

/// A store with one creature of `species` at each of `at`, and their places.
fn with(species: &'static Species, at: &[[f64; 3]]) -> (Store, Vec<usize>) {
    let mut store = Store::default();
    let places = (1..)
        .zip(at)
        .map(|(id, &at)| store.insert(Mob::new(species, id, id as u128, at)))
        .collect();
    (store, places)
}

fn velocity(store: &Store, id: i32) -> [f64; 3] {
    store.get::<Mob>(id).unwrap().velocity
}

fn mob(store: &mut Store, id: i32) -> &mut Mob {
    store.get_mut::<Mob>(id).unwrap()
}

fn push(store: &mut Store, at: usize) {
    store.push_neighbours(at, &World(None), &Surroundings::alone(-64));
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|axis| (a[axis] - b[axis]).abs() < 1.0e-9)
}

const PAIR: [[f64; 3]; 2] = [[0.5, 1.0, 0.5], [1.0, 1.0, 0.5]];

#[test]
fn two_which_overlap_part_by_the_numbers_of_the_game_in_every_direction() {
    // `0.05f / sqrt(0.5) * 0.5`.
    let step = 0.5 / 0.5_f64.sqrt() * f64::from(0.05_f32);
    for [x, z] in [[0.5, 0.0], [-0.5, 0.0], [0.0, 0.5], [0.0, -0.5]] {
        let other = [0.5 + x, 1.0, 0.5 + z];
        let (mut store, places) = with(&COW, &[[0.5, 1.0, 0.5], other]);
        push(&mut store, places[0]);
        let mine = [-2.0 * x * step, 0.0, -2.0 * z * step];
        assert!(close(velocity(&store, 1), mine), "{x} {z}");
        assert!(close(velocity(&store, 2), mine.map(|c| -c)), "{x} {z}");
        assert!(mob(&mut store, 2).needs_sync);
    }
}

#[test]
fn the_push_is_full_from_one_block_and_none_on_one_spot() {
    let from = [0.0; 3];
    let full = f64::from(0.05_f32);
    for x in [1.0, 2.0, 4.0] {
        let [push, _] = impulse(from, [x, 0.0, 0.0]).unwrap();
        assert!((push - full).abs() < 1.0e-12, "{x}");
    }
    let near = f64::from(0.01_f32);
    assert!(impulse(from, [near, 0.0, 0.0]).is_some());
    assert!(impulse(from, [near - 1.0e-6, 0.0, 0.0]).is_none());
    assert!(impulse(from, [0.0; 3]).is_none());
}

#[test]
fn boxes_which_only_touch_do_not_push() {
    let wide = f64::from(COW.size[0][0]);
    for apart in [wide, 2.5] {
        let (mut store, places) = with(&COW, &[[0.0, 1.0, 0.5], [apart, 1.0, 0.5]]);
        push(&mut store, places[0]);
        assert_eq!(velocity(&store, 2), [0.0; 3], "{apart}");
    }
}

#[test]
fn a_ridden_pair_does_not_push_itself_and_what_carries_is_not_moved() {
    let three = [PAIR[0], PAIR[1], [0.75, 1.0, 0.9]];
    let (mut store, places) = with(&COW, &three);
    mob(&mut store, 1).vehicle = Some(2);
    mob(&mut store, 2).riders = vec![1];
    // The pair alone: neither moves.
    let (mut pair, both) = with(&COW, &PAIR);
    mob(&mut pair, 1).vehicle = Some(2);
    mob(&mut pair, 2).riders = vec![1];
    push(&mut pair, both[0]);
    push(&mut pair, both[1]);
    assert_eq!(velocity(&pair, 1), [0.0; 3]);
    assert_eq!(velocity(&pair, 2), [0.0; 3]);
    push(&mut store, places[0]);
    push(&mut store, places[1]);
    assert_eq!(velocity(&store, 2), [0.0; 3]);
    assert_ne!(velocity(&store, 3), [0.0; 3]);
    // Nor does the third move the one which carries.
    push(&mut store, places[2]);
    assert_eq!(velocity(&store, 2), [0.0; 3]);
    // The rider is pushed by the third, and by it alone.
    assert!(velocity(&store, 1)[2] < 0.0);
}

#[test]
fn who_sleeps_is_dead_or_does_not_move_is_not_pushed() {
    for case in ["asleep", "dead", "still"] {
        let (mut store, places) = with(&COW, &PAIR);
        match case {
            "asleep" => mob(&mut store, 2).asleep = Some([0; 3]),
            "dead" => mob(&mut store, 2).set_health(0.0),
            _ => mob(&mut store, 2).no_ai = true,
        }
        push(&mut store, places[0]);
        assert_eq!(velocity(&store, 2), [0.0; 3], "{case}");
        // The one which does not move still pushes back.
        let pushed = velocity(&store, 1)[0] < 0.0;
        assert_eq!(pushed, case == "still", "{case}");
    }
}

#[test]
fn who_is_on_a_ladder_or_beyond_the_simulation_is_not_pushed() {
    let (mut store, places) = with(&COW, &PAIR);
    let around = Surroundings::alone(-64);
    store.push_neighbours(places[0], &World(Some([1, 1, 0])), &around);
    assert_eq!(velocity(&store, 2), [0.0; 3]);
    let mut far = Surroundings::alone(-64);
    far.simulated = &|_| false;
    store.push_neighbours(places[0], &World(None), &far);
    assert_eq!(velocity(&store, 2), [0.0; 3]);
}

/// Whether the first of `count` creatures in one place is ever hurt of it with this rule.
fn crowds(count: usize, limit: i32, riders: usize) -> usize {
    let (mut store, places) = with(&COW, &vec![PAIR[0]; count]);
    for id in 0..riders {
        mob(&mut store, count as i32 - id as i32).vehicle = Some(1000);
    }
    let mut around = Surroundings::alone(-64);
    around.cramming = limit;
    for _ in 0..400 {
        store.push_neighbours(places[0], &World(None), &around);
    }
    mob(&mut store, 1).harms.len()
}

#[test]
fn as_many_as_the_rule_beside_it_hurt_one_time_in_four() {
    // Two beside it reach a rule of 2, one does not.
    let hurt = crowds(3, 2, 0);
    assert!((60..140).contains(&hurt), "{hurt}");
    assert_eq!(crowds(2, 2, 0), 0);
    assert_eq!(crowds(3, 0, 0), 0);
    assert_eq!(crowds(3, -1, 0), 0);
    // Riders do not count.
    assert_eq!(crowds(3, 2, 1), 0);
}

#[test]
fn nothing_is_drawn_while_the_crowd_is_under_the_rule() {
    let (mut store, places) = with(&COW, &PAIR);
    let mut around = Surroundings::alone(-64);
    around.cramming = 2;
    let mut untouched = mob(&mut store, 1).ai.random.clone();
    store.push_neighbours(places[0], &World(None), &around);
    let next = mob(&mut store, 1).ai.random.next_long();
    assert_eq!(next, untouched.next_long());
}
