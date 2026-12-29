use std::collections::HashMap;

use super::*;

/// A made-up chunk: the decorations which wrote in it, in the order they did.
type Chunk = Vec<ChunkPos>;

fn at(x: i32, z: i32) -> ChunkPos {
    ChunkPos { x, z }
}

/// SplitMix64.
struct Draws(u64);

impl Draws {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % bound as u64) as usize
    }
}

/// The scheduler, its workers and their files.
#[derive(Default)]
struct World {
    scheduler: Scheduler<Chunk>,
    under_way: Vec<Job<Chunk>>,
    /// What was last committed: the chunk and whether it is decorated.
    files: HashMap<ChunkPos, (Chunk, bool)>,
    handed: HashMap<ChunkPos, Chunk>,
    decorations: Vec<ChunkPos>,
    /// Which chunks are sealed, and so decorated.
    sealed: Option<fn(ChunkPos) -> bool>,
    /// The requests not served yet.
    wanted: HashSet<ChunkPos>,
}

impl World {
    /// Takes a job, or ends one, until there is nothing left to do.
    fn step(&mut self, draws: &mut Draws, workers: usize) -> bool {
        if self.under_way.len() < workers
            && (self.under_way.is_empty() || draws.below(2) == 0)
            && let Some(job) = self.scheduler.next_job()
        {
            self.under_way.push(job);
            return true;
        }
        if self.under_way.is_empty() {
            return false;
        }
        let job = self
            .under_way
            .swap_remove(draws.below(self.under_way.len()));
        match job {
            Job::Obtain(pos) => {
                let (chunk, decorated) = self.files.get(&pos).cloned().unwrap_or_default();
                let sealed = self.sealed.is_some_and(|sealed| sealed(pos));
                let decorated = decorated || sealed;
                self.scheduler.obtained(pos, chunk, decorated, sealed);
            }
            Job::Decorate(pos, mut chunks) => {
                for chunk in chunks.iter_mut() {
                    chunk.push(pos);
                }
                self.decorations.push(pos);
                for near in self.scheduler.decorated(pos, *chunks) {
                    let (chunk, decorated) = self.scheduler.chunk(near).unwrap();
                    self.files.insert(near, (chunk.clone(), decorated));
                }
            }
        }
        self.hand();
        true
    }

    fn hand(&mut self) {
        for (pos, chunk) in self.scheduler.take_final() {
            self.wanted.remove(&pos);
            // Asked again, a final chunk has not changed; a sealed one is not kept.
            let before = self.handed.insert(pos, chunk.clone());
            let sealed = self.sealed.is_some_and(|sealed| sealed(pos));
            assert!(
                sealed || before.is_none_or(|before| before == chunk),
                "{pos:?}"
            );
        }
    }

    fn run(&mut self, draws: &mut Draws, workers: usize) {
        while self.step(draws, workers) {}
    }
}

/// The messages of a join, then of a flight: squares which overlap.
fn messages() -> Vec<Vec<ChunkPos>> {
    let square = |x0: i32, z0: i32, side: i32| {
        let mut square: Vec<ChunkPos> = (0..side)
            .flat_map(|z| (0..side).map(move |x| at(x0 + x, z0 + z)))
            .collect();
        square.sort_by_key(|p| {
            (
                (p.x - x0 - side / 2).abs() + (p.z - z0 - side / 2).abs(),
                p.x,
            )
        });
        square
    };
    vec![
        square(0, 0, 7),
        square(3, 1, 7),
        square(-12, -2, 4),
        square(5, 5, 8),
    ]
}

/// Sends the messages at any time of the work, in order.
fn play(seed: u64, workers: usize) -> World {
    let mut draws = Draws(seed);
    let mut world = World::default();
    for message in messages() {
        world.scheduler.request(&message);
        for _ in 0..draws.below(300) {
            world.step(&mut draws, workers);
        }
    }
    world.run(&mut draws, workers);
    world
}

#[test]
fn the_blocks_do_not_depend_on_the_workers() {
    let alone = {
        let mut world = World::default();
        for message in messages() {
            world.scheduler.request(&message);
        }
        world.run(&mut Draws(0), 1);
        world
    };
    let asked: HashSet<ChunkPos> = messages().into_iter().flatten().collect();
    assert_eq!(alone.handed.len(), asked.len());
    for seed in 1..40 {
        let world = play(seed, 1 + seed as usize % 12);
        assert_eq!(world.handed, alone.handed, "seed {seed}");
        assert_eq!(world.files, alone.files, "seed {seed}");
    }
}

#[test]
fn a_final_chunk_has_the_nine_decorations_around_it_once_each() {
    let world = play(7, 6);
    for (&pos, chunk) in &world.handed {
        let mut got: Vec<_> = chunk.iter().map(|p| (p.z, p.x)).collect();
        got.sort_unstable();
        let expected: Vec<_> = around(pos, 1).map(|p| (p.z, p.x)).collect();
        assert_eq!(got, expected, "{pos:?}");
    }
    let once: HashSet<_> = world.decorations.iter().collect();
    assert_eq!(once.len(), world.decorations.len());
}

#[test]
fn one_chunk_takes_a_three_by_three_of_decorations_and_a_five_by_five_of_terrain() {
    let mut world = World::default();
    world.scheduler.request(&[at(0, 0)]);
    world.run(&mut Draws(3), 4);
    assert_eq!(world.decorations.len(), 9);
    assert_eq!(world.scheduler.chunks.len(), 25);
    assert_eq!(world.handed.keys().collect::<Vec<_>>(), [&at(0, 0)]);
    // Asked again, its neighbours are known to be decorated.
    world.handed.clear();
    world.scheduler.request(&[at(0, 0)]);
    world.run(&mut Draws(3), 4);
    assert_eq!(world.decorations.len(), 9);
    assert_eq!(world.handed.len(), 1);
}

#[test]
fn a_request_given_up_takes_what_only_it_needed() {
    let mut scheduler = Scheduler::<Chunk>::default();
    scheduler.request(&[at(0, 0), at(1, 0)]);
    assert_eq!(scheduler.decorations.len(), 12);
    scheduler.cancel(at(1, 0));
    assert_eq!(scheduler.decorations.len(), 9);
    scheduler.cancel(at(0, 0));
    scheduler.cancel(at(0, 0));
    assert!(scheduler.decorations.is_empty() && scheduler.fetch.is_empty());
    assert!(scheduler.ready.is_empty() && scheduler.needed.is_empty());
    assert!(scheduler.next_job().is_none());
}

/// Dropped chunks come back from the files, or as the same terrain.
#[test]
fn trimming_changes_nothing() {
    let play = |trim: bool| {
        let mut world = World::default();
        for message in messages() {
            world.scheduler.request(&message);
            world.run(&mut Draws(5), 3);
            if trim {
                world.scheduler.trim(0);
                assert!(world.scheduler.is_empty());
            }
        }
        world
    };
    let (kept, trimmed) = (play(false), play(true));
    assert_eq!(kept.handed, trimmed.handed);
    assert_eq!(kept.files, trimmed.files);
    // Once each all the same: only chunks far apart changed places.
    let set = |world: &World| world.decorations.iter().copied().collect::<HashSet<_>>();
    assert_eq!(set(&kept), set(&trimmed));
    assert_eq!(kept.decorations.len(), trimmed.decorations.len());
    let mut bounded = play(false).scheduler;
    bounded.trim(10);
    assert_eq!(bounded.len(), 10);
}

#[test]
fn a_sealed_chunk_is_not_committed() {
    let mut world = World::default();
    let scheduler = &mut world.scheduler;
    scheduler.request(&[at(0, 0)]);
    let changed = loop {
        match scheduler.next_job().unwrap() {
            Job::Obtain(pos) => scheduler.obtained(pos, Vec::new(), false, pos == at(1, 0)),
            Job::Decorate(pos, chunks) if pos == at(0, 0) => {
                break scheduler.decorated(pos, *chunks);
            }
            Job::Decorate(pos, chunks) => {
                scheduler.decorated(pos, *chunks);
            }
        }
    };
    assert_eq!(changed.len(), 8);
    assert!(!changed.contains(&at(1, 0)));
}

#[test]
fn what_is_still_needed_is_not_trimmed() {
    let mut scheduler = Scheduler::<Chunk>::default();
    scheduler.request(&[at(0, 0)]);
    while scheduler.len() < 9 {
        match scheduler.next_job().unwrap() {
            Job::Obtain(pos) => scheduler.obtained(pos, Vec::new(), false, false),
            Job::Decorate(..) => break,
        }
    }
    let held = scheduler.len();
    scheduler.trim(0);
    assert_eq!(scheduler.len(), held);
    scheduler.cancel(at(0, 0));
    scheduler.trim(0);
    assert!(scheduler.is_empty());
}

#[test]
fn a_sealed_chunk_waits_for_nobody() {
    let mut scheduler = Scheduler::<Chunk>::default();
    scheduler.request(&[at(0, 0)]);
    let mut handed = 0;
    while handed == 0 {
        let Some(Job::Obtain(pos)) = scheduler.next_job() else {
            panic!("nothing to fetch");
        };
        let sealed = pos == at(0, 0);
        scheduler.obtained(pos, Vec::new(), sealed, sealed);
        handed = scheduler.take_final().len();
    }
    assert!(scheduler.decorations.is_empty() && scheduler.fetch.is_empty());
}

/// No job tells of it: `take_final` is to be called after a request too.
#[test]
fn a_chunk_held_may_be_final_as_soon_as_asked() {
    let mut world = World::default();
    world.scheduler.request(&[at(0, 0), at(2, 0)]);
    world.run(&mut Draws(1), 3);
    world.scheduler.request(&[at(1, 0)]);
    assert!(world.scheduler.next_job().is_none());
    assert_eq!(world.scheduler.take_final().len(), 1);
    world.scheduler.trim(0);
    assert!(world.scheduler.chunks.is_empty());
}

/// Time in the scheduler for a join of players far apart, jobs taking none and 12 under
/// way: `cargo test --release -p blazerod-game cost_of_a_join -- --ignored --nocapture`.
#[test]
#[ignore = "a measure"]
fn cost_of_a_join() {
    use std::collections::VecDeque;
    use std::time::{Duration, Instant};

    for (players, view) in [(1, 10), (1, 32), (10, 10), (4, 32)] {
        let mut scheduler = Scheduler::<()>::default();
        let (mut spent, mut longest, mut calls) = (Duration::ZERO, Duration::ZERO, 0_u32);
        let mut request = Duration::ZERO;
        macro_rules! timed {
            ($call:expr) => {{
                let start = Instant::now();
                let out = $call;
                let took = start.elapsed();
                spent += took;
                longest = longest.max(took);
                calls += 1;
                out
            }};
        }
        // The view and the ring of light around it, nearest first.
        let side = 2 * view + 3;
        let centers: Vec<_> = (0..players)
            .map(|player| at(player * 1000 + side / 2, side / 2))
            .collect();
        scheduler.set_centers(&centers);
        for player in 0..players {
            let mut square: Vec<_> = (0..side * side)
                .map(|i| at(player * 1000 + i % side, i / side))
                .collect();
            let center = at(player * 1000 + side / 2, side / 2);
            square.sort_by_key(|p| (p.x - center.x).abs().max((p.z - center.z).abs()));
            let start = Instant::now();
            scheduler.request(&square);
            request = request.max(start.elapsed());
        }
        // All of them a chunk further, with everything pending.
        let moved: Vec<_> = centers.iter().map(|c| at(c.x + 1, c.z)).collect();
        let start = Instant::now();
        scheduler.set_centers(&moved);
        scheduler.reorder();
        let reorder = start.elapsed();
        let mut under_way = VecDeque::new();
        let (mut decorations, mut handed) = (0, 0);
        loop {
            while under_way.len() < 12 {
                let Some(job) = timed!(scheduler.next_job()) else {
                    break;
                };
                under_way.push_back(job);
            }
            match under_way.pop_front() {
                Some(Job::Obtain(pos)) => timed!(scheduler.obtained(pos, (), false, false)),
                Some(Job::Decorate(pos, chunks)) => {
                    decorations += 1;
                    timed!(scheduler.decorated(pos, *chunks));
                }
                None => break,
            }
            handed += timed!(scheduler.take_final()).len();
        }
        assert_eq!(handed, (players * side * side) as usize);
        println!(
            "{players} players, view {view}: {decorations} decorations, {:.3} s in the \
             scheduler's jobs and results, {:.1} us a call, {:.1} ms the longest; {:.1} ms to take \
             the requests of a player; {:.1} ms to reorder all of them",
            spent.as_secs_f64(),
            spent.as_secs_f64() * 1e6 / f64::from(calls),
            longest.as_secs_f64() * 1e3,
            request.as_secs_f64() * 1e3,
            reorder.as_secs_f64() * 1e3,
        );
    }
}

/// A sealed chunk leaves while the decorations of another request still need it.
#[test]
fn a_sealed_chunk_which_has_left_is_fetched_again() {
    let mut scheduler = Scheduler::<Chunk>::default();
    scheduler.request(&[at(1, 0)]);
    let mut under_way = Vec::new();
    while let Some(job) = scheduler.next_job() {
        match job {
            Job::Obtain(pos) => {
                let sealed = pos == at(0, 0);
                scheduler.obtained(pos, Vec::new(), sealed, sealed);
            }
            Job::Decorate(pos, chunks) => under_way.push((pos, chunks)),
        }
    }
    assert!(!under_way.is_empty());
    for (pos, chunks) in under_way {
        scheduler.decorated(pos, *chunks);
    }
    scheduler.request(&[at(0, 0)]);
    let mut handed: Vec<_> = scheduler.take_final().into_iter().map(|c| c.0).collect();
    while let Some(job) = scheduler.next_job() {
        match job {
            Job::Obtain(pos) => {
                scheduler.obtained(pos, Vec::new(), pos == at(0, 0), pos == at(0, 0))
            }
            Job::Decorate(pos, chunks) => {
                scheduler.decorated(pos, *chunks);
            }
        }
        handed.extend(scheduler.take_final().into_iter().map(|c| c.0));
    }
    handed.sort_unstable_by_key(|pos| pos.x);
    assert_eq!(handed, [at(0, 0), at(1, 0)]);
}

#[test]
fn every_request_is_served_with_sealed_chunks_whatever_the_order() {
    for seed in 0..500 {
        let mut draws = Draws(seed);
        let sealed: [fn(ChunkPos) -> bool; 3] = [
            |pos| (pos.x + 2 * pos.z).rem_euclid(5) == 0,
            |pos| pos.x < 2,
            |pos| (pos.x ^ pos.z) & 1 == 0,
        ];
        let mut world = World {
            sealed: Some(sealed[seed as usize % 3]),
            ..World::default()
        };
        let workers = 1 + draws.below(12);
        for _ in 0..1 + draws.below(30) {
            let pos = at(draws.below(8) as i32, draws.below(8) as i32);
            match draws.below(9) {
                8 => {
                    world.wanted.insert(pos);
                    world.scheduler.hurry(pos);
                    world.hand();
                }
                0 => {
                    world.scheduler.cancel(pos);
                    world.wanted.remove(&pos);
                }
                1 => world.scheduler.trim(draws.below(20)),
                _ => {
                    world.wanted.insert(pos);
                    world.scheduler.request(&[pos]);
                    world.hand();
                }
            }
            for _ in 0..draws.below(60) {
                world.step(&mut draws, workers);
            }
        }
        world.run(&mut draws, workers);
        assert!(world.wanted.is_empty(), "seed {seed}: {:?}", world.wanted);
        assert!(world.scheduler.decorations.is_empty(), "seed {seed}");
    }
}

/// The jobs before the chunk at the origin is final, asked behind a long flight of another.
fn jobs_until_served(ask: impl FnOnce(&mut Scheduler<Chunk>)) -> usize {
    let mut scheduler = Scheduler::<Chunk>::default();
    let line: Vec<_> = (100..400).map(|x| at(x, 0)).collect();
    scheduler.request(&line);
    ask(&mut scheduler);
    let mut jobs = 0;
    while let Some(job) = scheduler.next_job() {
        jobs += 1;
        match job {
            Job::Obtain(pos) => scheduler.obtained(pos, Vec::new(), false, false),
            Job::Decorate(pos, chunks) => {
                scheduler.decorated(pos, *chunks);
            }
        }
        if scheduler.take_final().iter().any(|c| c.0 == at(0, 0)) {
            return jobs;
        }
    }
    panic!("never served");
}

#[test]
fn a_hurried_chunk_does_not_wait_for_the_backlog() {
    // Its 25 chunks and 9 decorations.
    let hurried = jobs_until_served(|s| s.hurry(at(0, 0)));
    assert!(hurried <= 34, "{hurried}");
    // Asked first as any other, then waited for.
    let after = jobs_until_served(|s| {
        s.request(&[at(0, 0)]);
        s.hurry(at(0, 0));
    });
    assert!(after <= 34, "{after}");
}

/// Where the players are changes the order of the jobs, and nothing of what they make.
#[test]
fn the_blocks_do_not_depend_on_where_the_players_are() {
    let mut alone = World::default();
    for message in messages() {
        alone.scheduler.request(&message);
    }
    alone.run(&mut Draws(0), 1);
    for seed in 1..40 {
        let mut draws = Draws(seed);
        let workers = 1 + seed as usize % 12;
        let mut world = World::default();
        let walk = |world: &mut World, draws: &mut Draws| {
            let centers: Vec<_> = (0..=draws.below(3))
                .map(|_| at(draws.below(40) as i32 - 16, draws.below(20) as i32 - 6))
                .collect();
            world.scheduler.set_centers(&centers);
            // Not every move is followed at once.
            if draws.below(3) > 0 {
                world.scheduler.reorder();
            }
        };
        for message in messages() {
            walk(&mut world, &mut draws);
            world.scheduler.request(&message);
            for _ in 0..draws.below(300) {
                if draws.below(20) == 0 {
                    walk(&mut world, &mut draws);
                }
                world.step(&mut draws, workers);
            }
        }
        world.run(&mut draws, workers);
        assert_eq!(world.handed, alone.handed, "seed {seed}");
        assert_eq!(world.files, alone.files, "seed {seed}");
    }
}

/// The players move, and what is pending follows.
fn players_at(scheduler: &mut Scheduler<Chunk>, centers: &[ChunkPos]) {
    scheduler.set_centers(centers);
    scheduler.reorder();
}

/// The jobs one worker runs until all of `wanted` are handed over.
fn jobs_until(world: &mut World, wanted: &[ChunkPos]) -> usize {
    let mut jobs = 0;
    while !wanted.iter().all(|pos| world.handed.contains_key(pos)) {
        world.under_way.extend(world.scheduler.next_job());
        assert!(!world.under_way.is_empty(), "nothing left to do");
        jobs += 1;
        world.step(&mut Draws(0), 1);
    }
    jobs
}

fn square_at(x0: i32, z0: i32, side: i32) -> Vec<ChunkPos> {
    (0..side * side)
        .map(|i| at(x0 + i % side, z0 + i / side))
        .collect()
}

/// A player who joins behind a backlog of more than 1,000 chunks gets those beside them
/// first.
#[test]
fn the_chunks_beside_a_player_come_before_a_backlog() {
    let mut backlog = square_at(100, 0, 34);
    // Asked as the server does, from their player outwards.
    backlog.sort_by_key(|p| p.x.abs_diff(116).max(p.z.abs_diff(16)));
    assert!(backlog.len() > 1000);
    let beside = square_at(-1, -1, 3);
    let mut world = World::default();
    players_at(&mut world.scheduler, &[at(116, 16)]);
    world.scheduler.request(&backlog);
    players_at(&mut world.scheduler, &[at(0, 0), at(116, 16)]);
    world.scheduler.request(&beside);
    // Their 5 x 5 to decorate and the 7 x 7 to fetch for it, and as much of what is as
    // near to the other player.
    let jobs = jobs_until(&mut world, &beside);
    assert!(jobs <= 2 * (25 + 49), "{jobs} jobs");
    let handed = |pos: &&ChunkPos| world.handed.contains_key(pos);
    assert!(backlog.iter().filter(handed).count() <= 30);
}

/// What one player asks near themselves does not keep another from what is farther.
#[test]
fn players_take_turns_however_near_the_work_of_one_is() {
    let mut near = square_at(-16, -16, 33);
    near.sort_by_key(|p| p.x.abs().max(p.z.abs()));
    let far = square_at(1030, -1, 3);
    let mut world = World::default();
    players_at(&mut world.scheduler, &[at(0, 0), at(1000, 0)]);
    world.scheduler.request(&near);
    world.scheduler.request(&far);
    let jobs = jobs_until(&mut world, &far);
    assert!(jobs <= 2 * (25 + 49), "{jobs} jobs");
}

/// A chunk which waits for older decorations, asked long before from farther away, does
/// not wait for what its player is nearer to meanwhile: they are as urgent as it is.
#[test]
fn what_a_near_chunk_waits_for_is_as_urgent_as_it() {
    let line: Vec<_> = (0..31).map(|x| at(x, 0)).collect();
    // Beside the line, and touching none of it.
    let aside = square_at(20, 6, 20);
    let mut world = World::default();
    // Each decoration of the line waits for the two before it.
    players_at(&mut world.scheduler, &[at(0, 0)]);
    world.scheduler.request(&line);
    world.scheduler.request(&aside);
    players_at(&mut world.scheduler, &[at(30, 0)]);
    let jobs = jobs_until(&mut world, &line[30..]);
    assert!(jobs < 400, "{jobs} jobs");
}
