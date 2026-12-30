//! The vectors come from vanilla 26.4.1, called by a program outside the repository: its
//! `FlowingFluid`, `LiquidBlock` and `LevelTicks` on a world in memory, with the flags and the
//! neighbour updater of `Level.setBlock`.
//!
//! - `what_each_state_holds_and_asks_is_vanillas` pins by digests a byte for each state which
//!   holds a fluid or is a container;
//! - `walls.txt`: two states and, by `Direction`, the bits where `canPassThroughWall`;
//! - `flows.txt`: whole flows in a box of 9 by 9 closed in bedrock. `E name water lava fast ticks`
//!   starts one, `B` is a block of the start, `A tick` one set before that tick; then what
//!   happened, at which game time: `L` a block written, `D` one washed away, `V` a level event,
//!   `P` a sound.
//!
//! `BLAZEROD_FLOWS` names another file of flows.

use std::sync::Arc;
use std::time::{Duration, Instant};

use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::light::{ChunkLight, SectionLight};
use blazerod_world::section::Section;
use blazerod_worldgen::random::LegacyRandom;

use super::bucket::User;
use super::*;
use crate::loaded_chunks::LoadedChunk;

/// Empty chunks from -2 to 1 on both axes, with the heights of the overworld.
fn chunks() -> LoadedChunks {
    chunks_to(2)
}

/// The same up to `end`, not included.
pub(crate) fn chunks_to(end: i32) -> LoadedChunks {
    let empty = Arc::new(Section::new(0, 1));
    let layers = || vec![SectionLight::Absent; 26].into_boxed_slice();
    let light = Arc::new(ChunkLight {
        sky: layers(),
        block: layers(),
    });
    let mut chunks = LoadedChunks::default();
    for x in -2..end {
        for z in -2..end {
            let pos = ChunkPos { x, z };
            let chunk = Chunk::new(pos, -64, vec![empty.clone(); 24]);
            chunks.want(pos, true);
            chunks.insert(pos, Ok(Arc::new(LoadedChunk::new(chunk, light.clone()))));
        }
    }
    chunks
}

pub(crate) fn put(chunks: &mut LoadedChunks, [x, y, z]: [i32; 3], state: BlockState) {
    let pos = ChunkPos {
        x: x >> 4,
        z: z >> 4,
    };
    chunks.set_block(pos, (x & 15, y, z & 15), state);
}

fn state(id: i64) -> BlockState {
    BlockState::from_id(id as u16).expect("state")
}

/// Whether a state is a `LiquidBlockContainer` (128), takes source water (64), and by
/// `Direction` the sides towards which `updateShape` between stone asks for a fluid tick.
fn held_and_asked(state: BlockState) -> u8 {
    use Direction::{Down, East, North, South, Up, West};
    let stone = Block::STONE.default_state();
    let water = Block::WATER.default_state();
    let takes = container(state) && holds(state, Liquid::of(water));
    let asks = [Down, Up, North, South, West, East];
    let asks = asks
        .into_iter()
        .enumerate()
        .map(|(bit, towards)| u8::from(asked_by_shape(state, towards, stone).is_some()) << bit);
    let mut code = u8::from(container(state)) * 128 + u8::from(takes) * 64 + asks.sum::<u8>();
    // Between stone a dripleaf goes without a word, and the water it leaves asks instead.
    if state.block() == Block::BIG_DRIPLEAF && Liquid::of(state).is_some() {
        code &= !1;
    }
    code
}

/// The states which hold a fluid or are a container, in id order.
fn wet_states() -> impl Iterator<Item = BlockState> {
    let states = (0..=u16::MAX).map_while(BlockState::from_id);
    states.filter(|&state| container(state) || Liquid::of(state).is_some())
}

/// Every such state, against the digests of vanilla 26.4.1's answers.
#[test]
fn what_each_state_holds_and_asks_is_vanillas() {
    let slab = Block::OAK_SLAB.default_state();
    let wet_slab = slab.set(properties::WATERLOGGED, true).expect("wet");
    let double_slab = slab.set(properties::TYPE, properties::Type::Double);
    let double_slab = double_slab.expect("double");
    for (state, code) in [
        (Block::WATER.default_state(), 0b0011_1111),
        (Block::LAVA.default_state(), 0b0011_1111),
        (slab, 0b1100_0000),
        (wet_slab, 0b1111_1111),
        (double_slab, 0b1000_0000),
    ] {
        assert_eq!(held_and_asked(state), code, "{state:?}");
    }
    // Beside a source, every liquid block asks.
    let water = Block::WATER.default_state();
    let liquids = wet_states().filter(|s| matches!(s.block(), Block::WATER | Block::LAVA));
    for state in liquids {
        assert!(asked_by_shape(state, Direction::North, water).is_some());
    }
    let lines: Vec<String> = wet_states()
        .map(|state| format!("{} {:02x}", state.id(), held_and_asked(state)))
        .collect();
    crate::block::cases::check(
        "fluid_states",
        &lines,
        2048,
        &[
            0x6b5d_7470_dba1_c374,
            0xdd3c_3977_911d_029d,
            0xb7d2_09d3_c820_f6eb,
            0xdc48_befe_fd91_7710,
            0x10a1_e218_b006_5996,
            0x44e1_159b_0d68_21a5,
            0x674e_c5c7_cd63_e00c,
            0xcc57_de7a_3c2f_dbf2,
            0x1f4a_c8ed_da7a_963c,
            0x7f21_ca84_dc52_24d2,
            0xaa34_dd36_ee80_a8d7,
            0x2dd8_cdf5_a6e4_814b,
            0x1c12_eba7_704d_793b,
            0x3ea7_4590_832b_e589,
            0x9eb8_e8cd_fdfd_efee,
        ],
    );
}

#[test]
fn shapes_let_through_as_vanillas() {
    for line in include_str!("walls.txt").lines() {
        let mut words = line.split(' ').map(|word| word.parse().expect("number"));
        let [from, to, mask] = [(); 3].map(|()| words.next().expect("three"));
        let pos = [3, 1, 5];
        use Direction::{Down, East, North, South, Up, West};
        let ours = [Down, Up, North, South, West, East].into_iter().enumerate();
        let ours = ours.map(|(bit, towards)| {
            i64::from(passes(
                pos,
                state(from),
                towards,
                towards.from(pos),
                state(to),
            )) << bit
        });
        assert_eq!(ours.sum::<i64>(), mask, "{line}");
    }
}

/// One flow of the file, being replayed.
struct Flow {
    name: String,
    chunks: LoadedChunks,
    actions: Vec<(i64, [i32; 3], BlockState)>,
    ticks: i64,
    expected: Vec<String>,
}

/// Runs the game ticks of a flow and gives what happened, as the file words it.
fn run(flow: &mut Flow) -> Vec<String> {
    let chunks = &mut flow.chunks;
    let mut random = LegacyRandom::new(0);
    let mut log = Vec::new();
    let mut note = |chunks: &mut LoadedChunks, time: i64| {
        for ([x, y, z], state) in chunks.take_written() {
            log.push(format!("L {time} {x} {y} {z} {}", state.id()));
        }
        for ([x, y, z], state) in chunks.destroyed.drain(..) {
            log.push(format!("D {time} {x} {y} {z} {}", state.id()));
        }
        for ([x, y, z], effect) in chunks.fluid_effects.drain(..) {
            log.push(match effect {
                FluidEffect::Fizz => format!("V {time} 1501 {x} {y} {z}"),
                FluidEffect::Sound(sound) => format!("P {time} {} {x} {y} {z}", sound.id()),
                FluidEffect::Dried => format!("V {time} 2009 {x} {y} {z}"),
            });
        }
    };
    chunks.take_written();
    chunks.due_ticks(100, |_| true, |_| true);
    for tick in 0..flow.ticks {
        for &(at, pos, state) in &flow.actions {
            if at == tick {
                chunks.change_block(pos, state, UPDATE_ALL);
            }
        }
        note(chunks, 100 + tick);
        let time = 101 + tick;
        for (at, due) in chunks.due_ticks(time, |_| true, |_| true) {
            // The records hold the ticks of fluids alone: a column of a sponge flow, which
            // stands on nothing, would turn back to water here.
            if due.kind != Block::BUBBLE_COLUMN {
                chunks.tick_block(at, due);
            }
        }
        for (_, due) in chunks.due_fluid_ticks(|_| true) {
            chunks.tick_fluid(due.pos, due.kind, &mut random);
        }
        note(chunks, time);
    }
    log
}

fn flows(text: &str) -> Vec<Flow> {
    let mut all: Vec<Flow> = Vec::new();
    for line in text.lines() {
        let words: Vec<_> = line.split(' ').collect();
        let number = |i: usize| words[i].parse::<i64>().expect("number");
        let pos = |i: usize| [i, i + 1, i + 2].map(|i| number(i) as i32);
        if words[0] == "E" {
            let mut chunks = chunks();
            chunks.fluid_rules = FluidRules {
                water_sources: number(2) == 1,
                lava_sources: number(3) == 1,
                fast_lava: number(4) == 1,
                water_evaporates: false,
            };
            // A last number limits the chained updates.
            chunks.max_chained = words.get(6).map(|limit| limit.parse().expect("limit"));
            let bedrock = Block::BEDROCK.default_state();
            for x in -1..=9 {
                for z in -1..=9 {
                    put(&mut chunks, [x, -1, z], bedrock);
                    for y in (0..=5).filter(|_| x == -1 || x == 9 || z == -1 || z == 9) {
                        put(&mut chunks, [x, y, z], bedrock);
                    }
                }
            }
            all.push(Flow {
                name: words[1].to_owned(),
                chunks,
                actions: Vec::new(),
                ticks: number(5),
                expected: Vec::new(),
            });
            continue;
        }
        let flow = all.last_mut().expect("a flow");
        match words[0] {
            "B" => put(&mut flow.chunks, pos(1), state(number(4))),
            "A" => flow.actions.push((number(1), pos(2), state(number(5)))),
            _ => flow.expected.push(line.to_owned()),
        }
    }
    all
}

/// `sponges.txt`, in the form of `flows.txt`: sponges placed and reached by water among sources,
/// flows and waterlogged blocks. `BLAZEROD_SPONGES` names another file.
#[test]
fn sponges_drink_as_vanillas_do() {
    let other = std::env::var("BLAZEROD_SPONGES").ok();
    let text = match &other {
        Some(path) => std::fs::read_to_string(path).expect("sponges"),
        None => include_str!("sponges.txt").to_owned(),
    };
    compare(&text);
}

#[test]
fn whole_flows_are_vanillas_step_by_step() {
    let other = std::env::var("BLAZEROD_FLOWS").ok();
    let text = match &other {
        Some(path) => std::fs::read_to_string(path).expect("flows"),
        None => include_str!("flows.txt").to_owned(),
    };
    compare(&text);
}

fn compare(text: &str) {
    let flows = flows(text);
    assert!(flows.len() > 20);
    for mut flow in flows {
        let ours = run(&mut flow);
        // Each kind in its order: what is washed away is noted apart from what is written.
        for kind in ["L", "D", "V", "P"] {
            let of = |lines: &[String]| {
                let lines = lines.iter().filter(|line| line.starts_with(kind));
                let mut lines = lines.cloned().collect::<Vec<_>>();
                // Those of one tick in any order: vanilla hisses once the updates of the new
                // block have run.
                if kind == "V" {
                    lines.sort_unstable();
                }
                lines
            };
            let (ours, vanilla) = (of(&ours), of(&flow.expected));
            let at = ours.iter().zip(&vanilla).position(|(a, b)| a != b);
            let at = at.unwrap_or(ours.len().min(vanilla.len()));
            assert!(
                ours == vanilla,
                "{}: {:?} and not {:?}, at {at}",
                flow.name,
                ours.get(at),
                vanilla.get(at)
            );
        }
    }
}

/// `cargo test --release -p blazerod-game -- --ignored --nocapture a_lake_falls`
#[test]
#[ignore = "a measurement"]
fn a_lake_falls() {
    for _ in 0..5 {
        let mut chunks = chunks_to(9);
        for x in 0..130 {
            for z in 0..130 {
                put(&mut chunks, [x, 0, z], Block::STONE.default_state());
            }
        }
        chunks.take_written();
        chunks.due_ticks(100, |_| true, |_| true);
        for x in 15..115 {
            for z in 15..115 {
                put(&mut chunks, [x, 10, z], Block::WATER.default_state());
                chunks.schedule_fluid_tick([x, 10, z], Fluid::WATER, 5);
            }
        }
        let mut random = LegacyRandom::new(0);
        let (mut worst, mut total) = (Duration::ZERO, Duration::ZERO);
        for time in 101..401 {
            let start = Instant::now();
            chunks.due_ticks(time, |_| true, |_| true);
            for (_, due) in chunks.due_fluid_ticks(|_| true) {
                chunks.tick_fluid(due.pos, due.kind, &mut random);
            }
            worst = worst.max(start.elapsed());
            total += start.elapsed();
            chunks.take_written();
            chunks.block_changes.clear();
        }
        println!("worst {worst:?}, total {total:?}");
    }
}

/// Each block which hardens has its neighbours look again: the chain of a whole sheet of lava
/// does not nest calls.
#[test]
fn a_sheet_of_lava_under_water_hardens_in_one_chain() {
    let mut chunks = chunks_to(9);
    let sheet = || (15..115).flat_map(|x| (15..115).map(move |z| [x, 1, z]));
    for [x, y, z] in sheet() {
        put(&mut chunks, [x, y, z], Block::LAVA.default_state());
        put(&mut chunks, [x, y + 1, z], Block::WATER.default_state());
    }
    chunks.change_block([14, 1, 15], Block::STONE.default_state(), UPDATE_ALL);
    let hard = |pos| at(&chunks, pos).block() == Block::OBSIDIAN;
    assert!(sheet().all(hard));
    assert_eq!(chunks.fluid_effects.len(), 10_000);
}

/// `buckets.txt`: three hexadecimal digits by state, in id order: what `emptyContents` of water then of lava and then
/// `pickupBlock` make of each state among stone, air above, without a player.
#[test]
fn buckets_pour_and_take_as_vanillas() {
    let at_pos = [4, 2, 4];
    let user = User {
        sneaking: false,
        creative: false,
    };
    // One world for all: laid out again for each use of a bucket.
    let around = |chunks: &mut LoadedChunks, state| {
        use Direction::{Down, East, North, South, Up, West};
        for direction in [Down, Up, North, South, West, East] {
            let beside = if direction == Direction::Up {
                Block::AIR
            } else {
                Block::STONE
            };
            put(chunks, direction.from(at_pos), beside.default_state());
        }
        put(chunks, at_pos, state);
        chunks.destroyed.clear();
        chunks.fluid_effects.clear();
        chunks.block_changes.clear();
    };
    let mut chunks = chunks();
    let text: String = include_str!("buckets.txt").split_whitespace().collect();
    let mut id = 0;
    for digits in text.as_bytes().chunks(3) {
        let digits = std::str::from_utf8(digits).expect("text");
        let code = u16::from_str_radix(digits, 16).expect("code");
        {
            let state = BlockState::from_id(id).expect("state");
            id += 1;
            let mut ours = 0;
            for (bit, fluid) in [Fluid::WATER, Fluid::LAVA].into_iter().enumerate() {
                around(&mut chunks, state);
                let done = chunks.empty_bucket(at_pos, None, fluid, user);
                let after = at(&chunks, at_pos);
                let poured = if bit == 0 { Block::WATER } else { Block::LAVA };
                let what = match done {
                    None => 0,
                    Some(_) if after == poured.default_state() => 1,
                    Some(_) if after == state => 2,
                    Some(_) if after.get(properties::WATERLOGGED) == Some(true) => 3,
                    Some(_) => 4,
                };
                ours |= what << (bit * 3);
            }
            around(&mut chunks, state);
            if let Some(taken) = chunks.pick_up(at_pos, user) {
                let item = match taken.item {
                    "minecraft:water_bucket" => 1,
                    "minecraft:lava_bucket" => 2,
                    _ => 3,
                };
                let after = at(&chunks, at_pos);
                let left = match after.get(properties::WATERLOGGED) {
                    _ if after.air() => 1,
                    Some(false) => 2,
                    _ => 3,
                };
                ours |= item << 6 | left << 8;
            }
            // These leave with their water in vanilla if their support is gone, a rule which is
            // not implemented: here they stay.
            let name = state.block().name();
            let unruled = [
                "_hanging_sign",
                "_amethyst_bud",
                "amethyst_cluster",
                "icicle",
                "spike",
            ]
            .iter()
            .chain(&[
                "dripstone",
                "resin_clump",
                "glow_lichen",
                "sculk_vein",
                "big_dripleaf",
            ])
            .chain(&["big_dripleaf_stem", "ice_crystal", "hanging_roots"])
            .any(|part| name.ends_with(part));
            let left_out = if unruled { 0b11 << 8 } else { 0 };
            assert_eq!(ours & !left_out, code & !left_out, "{state:?}");
        }
    }
    assert!(BlockState::from_id(id).is_none());
}

/// What fluids meet, the most usual first.
fn terrain() -> Vec<BlockState> {
    let of = |block: Block| block.default_state();
    let liquid = |block: Block, level: u8| {
        let state = block.default_state().set(properties::LEVEL, level);
        state.expect("a level")
    };
    let wet = |block: Block| {
        let state = block.default_state().set(properties::WATERLOGGED, true);
        state.expect("waterlogged")
    };
    let slab = |kind| {
        let state = Block::OAK_SLAB.default_state().set(properties::TYPE, kind);
        state.expect("a slab")
    };
    let top_stairs = Block::OAK_STAIRS
        .default_state()
        .set(properties::HALF, properties::Half::Top);
    let mut states = vec![of(Block::AIR), of(Block::STONE)];
    for level in [0, 1, 2, 4, 6, 7, 8] {
        states.push(liquid(Block::WATER, level));
        states.push(liquid(Block::LAVA, level));
    }
    states.extend([
        slab(properties::Type::Bottom),
        slab(properties::Type::Top),
        slab(properties::Type::Double),
        wet(Block::OAK_SLAB),
        of(Block::OAK_STAIRS),
        top_stairs.expect("stairs"),
        wet(Block::OAK_STAIRS),
        of(Block::OAK_FENCE),
        of(Block::OAK_DOOR),
        of(Block::KELP),
        of(Block::SEAGRASS),
        of(Block::TORCH),
        of(Block::POPPY),
        of(Block::SNOW),
        of(Block::LADDER),
        of(Block::BARRIER),
    ]);
    states
}

/// Lays a random floor and a random layer around `[0, 64, 0]`, as far as the search for a hole
/// goes, and gives the rules and the fluid drawn for it.
fn scatter(chunks: &mut LoadedChunks, states: &[BlockState], random: &mut LegacyRandom) -> Fluid {
    chunks.fluid_rules = FluidRules {
        water_sources: random.next_int_bounded(2) == 0,
        lava_sources: random.next_int_bounded(2) == 0,
        fast_lava: random.next_int_bounded(4) == 0,
        water_evaporates: false,
    };
    let fluid = [Fluid::WATER, Fluid::WATER, Fluid::LAVA][random.next_int_bounded(3) as usize];
    // How much of each layer is stone or air rather than anything.
    let holes = [2, 6, 20, 80][random.next_int_bounded(4) as usize];
    let open = random.next_int_bounded(11);
    let closed = random.next_int_bounded(11);
    for x in -6..=6 {
        for z in -6..=6 {
            for y in [63, 64, 65] {
                let any = states[random.next_int_bounded(states.len() as i32) as usize];
                let block = match y {
                    63 if random.next_int_bounded(holes) != 0 => states[1],
                    63 => any,
                    _ if random.next_int_bounded(10) >= open => any,
                    _ if random.next_int_bounded(10) < closed => any,
                    _ => states[0],
                };
                put(chunks, [x, y, z], block);
            }
        }
    }
    fluid
}

#[test]
fn a_fluid_picks_the_same_sides_over_random_neighbourhoods() {
    let states = terrain();
    let mut random = LegacyRandom::new(346);
    let mut chunks = chunks();
    let mut lines = Vec::new();
    let mut counts = [0; 5];
    for _ in 0..4_000 {
        let fluid = scatter(&mut chunks, &states, &mut random);
        // The centre and the cells beside it: the neighbourhood is asked from five places.
        for [x, z] in [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1]] {
            let pos = [x, 64, z];
            let to = spread_to_which(&chunks, fluid, pos, at(&chunks, pos));
            counts[to.iter().flatten().count()] += 1;
            let to = to.map(|new| new.map(|l| (l.fluid.id(), l.amount, l.falling)));
            lines.push(format!("{to:?}"));
        }
    }
    assert!(counts.iter().all(|&count| count > 50), "{counts:?}");
    crate::block::cases::check(
        "fluid_spread",
        &lines,
        2_000,
        &[
            0x7853e1fdb61c9f98,
            0x729d905d1f3ef90d,
            0x76958a67b2642622,
            0x1c6e891fb3c6584e,
            0x7711417cbdb11d7c,
            0x17d378a586524ab6,
            0x51a190a533d95f3,
            0xffad938abb45ece2,
            0xc7bcda8ac48c1b10,
            0xaf024a675685eb17,
        ],
    );
}

/// `cargo test --release -p blazerod-game -- --ignored --nocapture a_slope_is_searched`
#[test]
#[ignore = "a measurement"]
fn a_slope_is_searched() {
    let states = terrain();
    let mut random = LegacyRandom::new(1);
    let worlds: Vec<_> = (0..64)
        .map(|_| {
            let mut chunks = chunks();
            let fluid = scatter(&mut chunks, &states, &mut random);
            (chunks, fluid)
        })
        .collect();
    // Flat ground and no hole: the whole search, from every side.
    let mut flat = chunks();
    for x in -6..=6 {
        for z in -6..=6 {
            put(&mut flat, [x, 63, z], states[1]);
        }
    }
    for (name, worlds, rounds) in [
        ("flat", vec![(flat, Fluid::WATER)], 20_000),
        ("random", worlds, 1_000),
    ] {
        let start = Instant::now();
        for _ in 0..rounds {
            for (chunks, fluid) in &worlds {
                let pos = [0, 64, 0];
                let state = at(chunks, pos);
                let chunks = std::hint::black_box(chunks);
                std::hint::black_box(spread_to_which(chunks, *fluid, pos, state));
            }
        }
        let calls = rounds * worlds.len();
        let each = start.elapsed().as_nanos() / calls as u128;
        println!("{name}: {each} ns a call over {calls} calls");
    }
}
