use std::collections::HashSet;
use std::sync::Arc;

use super::*;

/// What vanilla's `LevelTicks` does with random schedules, runs, saves and loads: written by a
/// program calling `LevelTicks` and `LevelChunkTicks`. `E` starts over; `S x y z type delay
/// priority`; `T now max ticking-chunks` then `R` and what ran; `U chunk` and what is saved; `L
/// chunk` loads that again, `K chunk` unpacks it, long after if at all, and `P chunk` saves it
/// while it stays.
const VECTORS: &str = include_str!("vectors.txt");

fn numbers(word: &str) -> Vec<i64> {
    word.split(',').map(|n| n.parse().unwrap()).collect()
}

#[test]
fn vanilla_vectors() {
    let blocks = [Block::STONE, Block::CACTUS, Block::SUGAR_CANE];
    let id = |block| blocks.iter().position(|&b| b == block).unwrap();
    let mut level = LevelTicks::default();
    let mut stored: HashMap<ChunkPos, Arc<[SavedTick]>> = HashMap::new();
    let mut ran = String::new();
    let mut runs = 0;
    for line in VECTORS.lines() {
        let words: Vec<_> = line.split(' ').collect();
        let number = |i: usize| words[i].parse::<i64>().unwrap();
        let chunk = || ChunkPos {
            x: number(1) as i32,
            z: number(2) as i32,
        };
        match words[0] {
            "E" => {
                level = LevelTicks::default();
                level.set_time(100);
                stored.clear();
            }
            "S" => {
                let [x, y, z] = [1, 2, 3].map(|i| number(i) as i32);
                let at = ChunkPos {
                    x: x >> 4,
                    z: z >> 4,
                };
                let block = blocks[number(4) as usize];
                level.schedule(at, [x, y, z], block, number(5) as i32, number(6) as i8);
            }
            "T" => {
                level.set_time(number(1));
                let ticking: HashSet<_> = words[3..].iter().map(|word| numbers(word)).collect();
                let ticking = |at: ChunkPos| ticking.contains(&vec![at.x.into(), at.z.into()]);
                ran = String::from("R");
                for (_, tick) in level.take_due(number(2) as usize, ticking) {
                    let [x, y, z] = tick.pos;
                    ran += &format!(" {x},{y},{z},{}", id(tick.kind));
                }
            }
            "R" => {
                assert_eq!(ran, line);
                runs += 1;
            }
            "U" | "P" => {
                let saved = match words[0] {
                    "U" => level.unload(chunk()),
                    _ => level.saved(chunk()),
                };
                let mut said = format!("{} {} {}", words[0], words[1], words[2]);
                for tick in saved.iter() {
                    let [x, y, z] = tick.pos;
                    let (block, delay) = (id(tick.kind), tick.delay);
                    said += &format!(" {x},{y},{z},{block},{delay},{}", tick.priority);
                }
                assert_eq!(said, line);
                if words[0] == "U" {
                    stored.insert(chunk(), saved);
                }
            }
            "L" => {
                let saved = stored.get(&chunk()).cloned().unwrap_or_default();
                level.load(chunk(), saved);
            }
            "K" => level.unpack(|at| at == chunk()),
            other => panic!("unknown line {other}"),
        }
    }
    assert!(runs > 500, "{runs}");
}

#[test]
fn the_ticks_of_a_file_run_before_those_scheduled_since() {
    let [first, second] = [0, 1].map(|x| ChunkPos { x, z: 0 });
    let mut level = LevelTicks::default();
    level.schedule(first, [0, 0, 0], Block::STONE, 0, NORMAL_PRIORITY);
    let tick = SavedTick {
        kind: Block::STONE,
        pos: [16, 0, 0],
        delay: 0,
        priority: NORMAL_PRIORITY,
    };
    level.load(second, Arc::new([tick]));
    level.unpack(|_| true);
    let due = level.take_due(10, |_| true);
    assert_eq!(
        due.iter().map(|due| due.0).collect::<Vec<_>>(),
        [second, first]
    );
}

/// Two files give equal ages: the chunk being taken from goes on, as vanilla's `LevelTicks`.
#[test]
fn on_a_tie_the_chunk_being_taken_from_goes_on() {
    let mut level = LevelTicks::default();
    for x in [0, 1] {
        let tick = |i: i32| SavedTick {
            kind: Block::STONE,
            pos: [x * 16 + i, 0, 0],
            delay: 0,
            priority: NORMAL_PRIORITY,
        };
        level.load(ChunkPos { x, z: 0 }, Arc::new([tick(0), tick(1), tick(2)]));
    }
    level.unpack(|_| true);
    let ran = level.take_due(10, |_| true);
    let ran: Vec<_> = ran.iter().map(|(_, tick)| tick.pos[0]).collect();
    assert_eq!(ran, [0, 16, 17, 1, 2, 18]);
}

#[test]
fn a_chunk_gives_every_copy_of_its_file_and_a_parked_tick_stays_in_it() {
    let at = ChunkPos { x: 0, z: 0 };
    let tick = SavedTick {
        kind: Block::STONE,
        pos: [1, 2, 3],
        delay: -4,
        priority: NORMAL_PRIORITY,
    };
    let mut level = LevelTicks::default();
    level.load(at, Arc::new([tick, tick]));
    // Not unpacked, it does not run, and its delay stays.
    assert!(!level.schedule(at, tick.pos, tick.kind, 0, NORMAL_PRIORITY));
    level.set_time(1000);
    assert!(level.take_due(10, |_| true).is_empty());
    assert_eq!(*level.saved(at), [tick, tick]);
    level.set_time(0);
    level.unpack(|_| true);
    let due = level.take_due(10, |_| true);
    assert_eq!(due.len(), 2);
    level.park(at, due[0].1);
    level.park(at, due[1].1);
    level.set_time(6);
    // One is kept for the two.
    assert_eq!(*level.saved(at), [SavedTick { delay: -10, ..tick }]);
    // Parked, it runs no more.
    assert!(level.take_due(10, |_| true).is_empty());
    assert_eq!(level.unload(at).len(), 1);
    assert!(level.saved(at).is_empty());
}

#[test]
fn a_copied_area_keeps_the_delays_priorities_and_order_of_its_ticks() {
    let here = ChunkPos { x: 0, z: 0 };
    let there = ChunkPos { x: -1, z: 0 };
    let mut level = LevelTicks::default();
    level.set_time(10);
    let saved = SavedTick {
        kind: Block::STONE,
        pos: [1, 0, 0],
        delay: 3,
        priority: 0,
    };
    level.load(here, Arc::from([saved]));
    level.schedule(here, [2, 0, 0], Block::CACTUS, 3, 0);
    level.schedule(here, [3, 0, 0], Block::STONE, 7, -1);
    // Just past the box, and in a chunk which is not loaded once moved.
    level.schedule(here, [4, 0, 0], Block::STONE, 1, 0);
    // Where one already waits, it stays.
    level.schedule(there, [-14, 0, 0], Block::CACTUS, 50, 0);
    let changed = level.copy_area([1, 0, 0], [3, 0, 0], [-16, 0, 0], |at| at == there);
    assert_eq!(changed, [there]);
    let tick = |x, kind, delay, priority| SavedTick {
        kind,
        pos: [x, 0, 0],
        delay,
        priority,
    };
    let copied: Vec<_> = level.saved(there).iter().copied().collect();
    let wanted = [
        tick(-14, Block::CACTUS, 50, 0),
        tick(-15, Block::STONE, 3, 0),
        tick(-13, Block::STONE, 7, -1),
    ];
    assert_eq!(copied.len(), 3, "{copied:?}");
    assert!(wanted.iter().all(|t| copied.contains(t)), "{copied:?}");
    // The one of the file still runs first among those of its time.
    level.schedule(there, [-12, 0, 0], Block::STONE, 3, 0);
    level.set_time(13);
    let due = level.take_due(10, |_| true);
    let order: Vec<_> = due.iter().map(|(_, tick)| tick.pos[0]).collect();
    assert!(
        order.iter().position(|&x| x == -15) < order.iter().position(|&x| x == -12),
        "{order:?}"
    );
}

thread_local! {
    /// How many ticks a copy has looked at.
    pub(super) static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn a_copy_only_looks_at_the_ticks_of_the_chunks_of_the_box() {
    let mut ticks = LevelTicks::default();
    for x in 0..1000 {
        let at = ChunkPos { x, z: 0 };
        ticks.schedule(at, [x * 16, 0, 0], Block::STONE, 1, NORMAL_PRIORITY);
    }
    LOOKED.with(|looked| looked.set(0));
    ticks.copy_area([0, 0, 0], [31, 0, 15], [0, 1, 0], |_| true);
    assert_eq!(LOOKED.with(std::cell::Cell::get), 2);
}
