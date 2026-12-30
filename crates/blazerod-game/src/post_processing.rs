//! What is left to do to a chunk once it and those around it are there
//! (`LevelChunk.postProcessGeneration`): water and lava flow, bubble columns rise, and the
//! blocks generation marked take the shape their neighbours give them.

use blazerod_data::Block;
use blazerod_world::ChunkPos;
use blazerod_worldgen::random::RandomSource;

use crate::block::bubble;
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::{
    UPDATE_CLIENTS, UPDATE_KNOWN_SHAPE, UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS,
};

/// How many marks a game tick does at most: the others wait for the next ones.
pub(crate) const MARKS_A_TICK: usize = 4096;

/// The squared distance, in chunks, from `at` to the nearest of `players`: 0 without any.
pub(crate) fn distance_to_nearest(players: &[ChunkPos], at: ChunkPos) -> i64 {
    let squared = |player: &ChunkPos| {
        let [x, z] = [(at.x, player.x), (at.z, player.z)].map(|(a, b)| i64::from(a - b));
        x * x + z * z
    };
    players.iter().map(squared).min().unwrap_or(0)
}

impl LoadedChunks {
    /// Each block of `marks`, in their order.
    pub(crate) fn post_process(&mut self, marks: &[[i32; 3]], random: &mut impl RandomSource) {
        for &pos in marks {
            let [x, y, z] = pos;
            let Some(state) = self.block_state(x, y, z) else {
                continue;
            };
            // Nothing where there is no fluid.
            self.tick_fluid(pos, state.fluid(), random);
            if matches!(state.block(), Block::WATER | Block::LAVA) {
                if bubble::is_source(state) {
                    self.update_bubble_column(pos);
                }
                continue;
            }
            let shaped = self.shaped_by_neighbors(pos, state);
            // Nothing for the same state. Vanilla does not send it: it has not sent the
            // chunk yet.
            let flags = UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE | UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS;
            self.change_block(pos, shaped, flags);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;
    use std::time::Instant;

    use blazerod_data::{BlockState, properties};
    use blazerod_nbt::Compound;
    use blazerod_world::chunk::Chunk;
    use blazerod_world::light::{ChunkLight, SectionLight};
    use blazerod_world::saved_chunk::{self, Dimension, SavedChunk, Unfinished};
    use blazerod_world::section::Section;
    use blazerod_world::ticks::NORMAL_PRIORITY;
    use blazerod_worldgen::random::LegacyRandom;

    use super::*;
    use crate::fluid::tests::{chunks_to, put};
    use crate::loaded_chunks::LoadedChunk;
    use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

    fn stone() -> BlockState {
        Block::STONE.default_state()
    }

    fn water() -> BlockState {
        Block::WATER.default_state()
    }

    fn state(chunks: &LoadedChunks, [x, y, z]: [i32; 3]) -> BlockState {
        chunks.block_state(x, y, z).expect("loaded")
    }

    /// A shaft of still water `height` high over `floor`, in stone, with a mark over the
    /// floor left by the generation.
    fn shaft(chunks: &mut LoadedChunks, floor: Block, height: i32) -> [i32; 3] {
        put(chunks, [8, 0, 8], floor.default_state());
        for y in 1..=height {
            put(chunks, [8, y, 8], water());
            for [x, z] in [[7, 8], [9, 8], [8, 7], [8, 9]] {
                put(chunks, [x, y, z], stone());
            }
        }
        [8, 1, 8]
    }

    fn drags_down(state: BlockState) -> Option<bool> {
        let column = state.block() == Block::BUBBLE_COLUMN;
        column.then(|| state.get(properties::DRAG)).flatten()
    }

    /// `ticks` game ticks of the block ticks, after `time`.
    fn run(chunks: &mut LoadedChunks, time: &mut i64, ticks: i64) {
        for _ in 0..ticks {
            *time += 1;
            chunks.set_tick_time(*time);
            for (at, tick) in chunks.due_ticks(*time, |_| true, |_| true) {
                chunks.tick_block(at, tick);
            }
        }
    }

    /// [`run`], with the ticks of the fluids too.
    fn run_all(chunks: &mut LoadedChunks, time: &mut i64, ticks: i64) {
        for _ in 0..ticks {
            run(chunks, time, 1);
            for (_, tick) in chunks.due_fluid_ticks(|_| true) {
                chunks.tick_fluid(tick.pos, tick.kind, &mut LegacyRandom::new(0));
            }
        }
    }

    #[test]
    fn a_marked_water_over_magma_or_soul_sand_rises_to_the_top() {
        for (floor, down) in [(Block::MAGMA_BLOCK, true), (Block::SOUL_SAND, false)] {
            let mut chunks = chunks_to(2);
            let mark = shaft(&mut chunks, floor, 4);
            // Water which flows is left as it is.
            let flowing = water().set(properties::LEVEL, 1).expect("a level");
            put(&mut chunks, [8, 5, 8], flowing);
            chunks.post_process(&[mark], &mut LegacyRandom::new(0));
            for y in 1..=4 {
                assert_eq!(drags_down(state(&chunks, [8, y, 8])), Some(down), "{y}");
            }
            assert_eq!(state(&chunks, [8, 5, 8]), flowing);
        }
    }

    #[test]
    fn a_marked_block_takes_the_shape_of_its_neighbours() {
        let mut chunks = chunks_to(2);
        let fence = Block::OAK_FENCE.default_state();
        put(&mut chunks, [8, 1, 8], fence);
        put(&mut chunks, [9, 1, 8], stone());
        chunks.post_process(&[[8, 1, 8]], &mut LegacyRandom::new(0));
        let shaped = state(&chunks, [8, 1, 8]);
        assert_eq!(Some(shaped), fence.with_property("east", "true"));
    }

    #[test]
    fn a_column_rises_when_water_comes_and_falls_with_its_floor() {
        let mut chunks = chunks_to(2);
        let mut time = 0;
        let floor = [8, 0, 8];
        shaft(&mut chunks, Block::SOUL_SAND, 3);
        // Water placed tells itself to rise, a moment later.
        chunks.change_block([8, 3, 8], stone(), UPDATE_ALL);
        chunks.change_block([8, 1, 8], stone(), UPDATE_ALL);
        chunks.change_block([8, 1, 8], water(), UPDATE_ALL);
        run(&mut chunks, &mut time, 19);
        assert_eq!(state(&chunks, [8, 1, 8]), water());
        run(&mut chunks, &mut time, 1);
        assert_eq!(drags_down(state(&chunks, [8, 1, 8])), Some(false));
        assert_eq!(drags_down(state(&chunks, [8, 2, 8])), Some(false));
        // Water on top joins it.
        chunks.change_block([8, 3, 8], water(), UPDATE_ALL);
        run(&mut chunks, &mut time, 30);
        assert_eq!(drags_down(state(&chunks, [8, 3, 8])), Some(false));
        chunks.change_block(floor, stone(), UPDATE_ALL);
        run(&mut chunks, &mut time, 30);
        for y in 1..=3 {
            assert_eq!(state(&chunks, [8, y, 8]), water(), "{y}");
        }
    }

    fn fluid_ticks_due(chunks: &mut LoadedChunks) -> usize {
        chunks.due_ticks(10_000, |_| true, |_| true);
        chunks.due_fluid_ticks(|_| true).len()
    }

    #[test]
    fn a_marked_liquid_shut_in_asks_for_nothing() {
        for liquid in [Block::WATER, Block::LAVA] {
            let mut chunks = chunks_to(2);
            let mark = shaft(&mut chunks, Block::STONE, 1);
            put(&mut chunks, mark, liquid.default_state());
            put(&mut chunks, [8, 2, 8], stone());
            chunks.post_process(&[mark], &mut LegacyRandom::new(0));
            assert_eq!(state(&chunks, mark), liquid.default_state());
            assert_eq!(fluid_ticks_due(&mut chunks), 0, "{liquid:?}");
        }
    }

    #[test]
    fn a_marked_water_flows() {
        let mut chunks = chunks_to(2);
        put(&mut chunks, [8, 0, 8], stone());
        put(&mut chunks, [8, 1, 8], water());
        chunks.post_process(&[[8, 1, 8]], &mut LegacyRandom::new(0));
        assert_eq!(state(&chunks, [9, 1, 8]).block(), Block::WATER);
    }

    #[test]
    fn a_column_stops_at_the_part_which_is_there() {
        let mut chunks = chunks_to(2);
        let mark = shaft(&mut chunks, Block::SOUL_SAND, 3);
        let column = Block::BUBBLE_COLUMN.default_state();
        let up = column.set(properties::DRAG, false).expect("a column");
        put(&mut chunks, [8, 1, 8], up);
        put(&mut chunks, [8, 2, 8], up);
        chunks.post_process(&[mark], &mut LegacyRandom::new(0));
        chunks.update_bubble_column(mark);
        assert_eq!(state(&chunks, [8, 3, 8]), water());
    }

    #[test]
    fn a_marked_block_alone_is_shaped_and_told_to_those_who_watch() {
        let mut chunks = chunks_to(2);
        let fence = Block::OAK_FENCE.default_state();
        put(&mut chunks, [8, 1, 8], fence);
        put(&mut chunks, [9, 1, 8], fence);
        put(&mut chunks, [7, 1, 8], water());
        chunks.post_process(&[[8, 1, 8]], &mut LegacyRandom::new(0));
        assert_eq!(chunks.block_changes, [[8, 1, 8]]);
        // Neither the shape of the neighbour nor the water beside is told.
        assert_eq!(state(&chunks, [9, 1, 8]), fence);
        assert_eq!(fluid_ticks_due(&mut chunks), 0);
    }

    #[test]
    fn a_floor_which_comes_without_an_update_of_neighbours_still_raises_a_column() {
        let mut chunks = chunks_to(2);
        let mut time = 0;
        shaft(&mut chunks, Block::STONE, 1);
        let floor = Block::SOUL_SAND.default_state();
        chunks.change_block([8, 0, 8], floor, UPDATE_CLIENTS);
        run(&mut chunks, &mut time, 19);
        assert_eq!(state(&chunks, [8, 1, 8]), water());
        run(&mut chunks, &mut time, 1);
        assert_eq!(drags_down(state(&chunks, [8, 1, 8])), Some(false));
        // Gone the same way: the column is checked five ticks later.
        chunks.change_block([8, 0, 8], stone(), UPDATE_CLIENTS);
        run(&mut chunks, &mut time, 4);
        assert_eq!(drags_down(state(&chunks, [8, 1, 8])), Some(false));
        run(&mut chunks, &mut time, 1);
        assert_eq!(state(&chunks, [8, 1, 8]), water());
    }

    #[test]
    fn water_which_flows_by_the_tick_is_left() {
        let mut chunks = chunks_to(2);
        let mut time = 0;
        shaft(&mut chunks, Block::MAGMA_BLOCK, 1);
        chunks.change_block([8, 1, 8], stone(), UPDATE_ALL);
        chunks.change_block([8, 1, 8], water(), UPDATE_ALL);
        let flowing = water().set(properties::LEVEL, 1).expect("a level");
        put(&mut chunks, [8, 1, 8], flowing);
        run(&mut chunks, &mut time, 20);
        assert_eq!(state(&chunks, [8, 1, 8]), flowing);
    }

    #[test]
    fn only_a_source_over_a_floor_of_columns_asks_to_rise() {
        let flowing = water().set(properties::LEVEL, 1).expect("a level");
        for (floor, liquid, asks) in [
            (Block::MAGMA_BLOCK, water(), true),
            (Block::STONE, water(), false),
            (Block::MAGMA_BLOCK, flowing, false),
        ] {
            let mut chunks = chunks_to(2);
            shaft(&mut chunks, floor, 1);
            chunks.change_block([8, 1, 8], stone(), UPDATE_ALL);
            chunks.change_block([8, 1, 8], liquid, UPDATE_ALL);
            assert_eq!(
                chunks.awaits_tick([8, 1, 8], Block::WATER),
                asks,
                "{floor:?}"
            );
        }
    }

    #[test]
    fn a_marked_chunk_from_a_file_is_written_again_and_one_without_is_not() {
        let pos = ChunkPos { x: 0, z: 0 };
        let mut chunks = chunks_to(2);
        let marked = generated(pos);
        let saved = SavedChunk::unfinished(
            marked.chunk.clone(),
            (*marked.light).clone(),
            marked.unfinished().expect("generated"),
        );
        let stored = Arc::new(LoadedChunk::stored(saved, marked.light.clone()));
        replace(&mut chunks, pos, stored.clone());
        chunks.take_changed(Instant::now());
        assert_eq!(
            chunks.take_post_processing(|_| true, |_| 0, usize::MAX),
            [[0, -59, 0]]
        );
        assert_eq!(chunks.take_changed(Instant::now()).len(), 1);
        // Once is all: the next tick finds nothing and writes nothing.
        assert!(
            chunks
                .take_post_processing(|_| true, |_| 0, usize::MAX)
                .is_empty()
        );
        assert!(chunks.take_changed(Instant::now()).is_empty());

        // Given up before its turn, then back without marks: nothing to do to it.
        replace(&mut chunks, pos, stored);
        let mut bare = (*marked).clone();
        bare.saved_mut().take_post_processing(usize::MAX);
        replace(&mut chunks, pos, Arc::new(bare));
        chunks.take_changed(Instant::now());
        assert!(
            chunks
                .take_post_processing(|_| true, |_| 0, usize::MAX)
                .is_empty()
        );
        assert!(chunks.take_changed(Instant::now()).is_empty());

        // The same for a chunk which generation left nothing to do in.
        let left = Unfinished {
            noise_biomes: Vec::new(),
            post_processing: vec![Vec::new(); 24],
            structures: Compound::new(),
        };
        let none = LoadedChunk::generated(
            marked.chunk.clone(),
            marked.light.clone(),
            Some(Arc::new(left)),
        );
        replace(&mut chunks, pos, Arc::new(none));
        chunks.take_changed(Instant::now());
        assert!(
            chunks
                .take_post_processing(|_| true, |_| 0, usize::MAX)
                .is_empty()
        );
        assert!(chunks.take_changed(Instant::now()).is_empty());
    }

    /// A chunk fresh from generation at `pos`, with `blocks` and `marks` in their order,
    /// each by its place in the chunk.
    pub(crate) fn with_marks(
        pos: ChunkPos,
        blocks: &[([i32; 3], BlockState)],
        marks: &[[i32; 3]],
    ) -> Arc<LoadedChunk> {
        let air = Block::AIR.default_state().id();
        let empty = Arc::new(Section::new(air, 1));
        let sections = std::iter::repeat_n(empty, 24).collect();
        let mut chunk = Chunk::new(pos, -64, sections);
        for &([x, y, z], state) in blocks {
            chunk.set_block(x, y, z, state);
        }
        let layers = || vec![SectionLight::Absent; 26].into_boxed_slice();
        let light = Arc::new(ChunkLight {
            sky: layers(),
            block: layers(),
        });
        let mut post_processing = vec![Vec::new(); 24];
        for &[x, y, z] in marks {
            let section = usize::try_from((y + 64) >> 4).expect("a height");
            let offset = x | (y & 15) << 4 | z << 8;
            post_processing[section].push(i16::try_from(offset).expect("an offset"));
        }
        let unfinished = Unfinished {
            noise_biomes: Vec::new(),
            post_processing,
            structures: Compound::new(),
        };
        let unfinished = Some(Arc::new(unfinished));
        Arc::new(LoadedChunk::generated(chunk, light, unfinished))
    }

    /// A marked water over magma.
    pub(crate) fn generated(pos: ChunkPos) -> Arc<LoadedChunk> {
        let magma = Block::MAGMA_BLOCK.default_state();
        let blocks = [([0, -60, 0], magma), ([0, -59, 0], water())];
        with_marks(pos, &blocks, &[[0, -59, 0]])
    }

    fn replace(chunks: &mut LoadedChunks, pos: ChunkPos, chunk: Arc<LoadedChunk>) {
        chunks.want(pos, false);
        chunks.want(pos, true);
        chunks.insert(pos, Ok(chunk));
    }

    /// Water over magma, two fences, water and lava on stone, and water a section above.
    fn scene() -> Arc<LoadedChunk> {
        let fence = Block::OAK_FENCE.default_state();
        let mut blocks = vec![
            ([2, -60, 2], Block::MAGMA_BLOCK.default_state()),
            ([5, -59, 5], fence),
            ([6, -59, 5], fence),
            ([8, -60, 8], stone()),
            ([8, -59, 8], water()),
            ([12, -60, 12], stone()),
            ([12, -59, 12], Block::LAVA.default_state()),
            ([4, -41, 12], stone()),
            ([4, -40, 12], water()),
        ];
        blocks.extend((-59..=-55).map(|y| ([2, y, 2], water())));
        let marks = [
            [2, -59, 2],
            [5, -59, 5],
            [8, -59, 8],
            [12, -59, 12],
            [6, -59, 5],
            [4, -40, 12],
        ];
        with_marks(ChunkPos { x: 0, z: 0 }, &blocks, &marks)
    }

    #[test]
    fn a_chunk_is_the_same_wherever_its_marks_are_cut() {
        let finished = |most| {
            let mut chunks = chunks_to(2);
            replace(&mut chunks, ChunkPos { x: 0, z: 0 }, scene());
            let (mut time, mut random) = (0, LegacyRandom::new(0));
            // Six marks: a chunk which kept one would give it for ever.
            for cut in 0.. {
                let marks = chunks.take_post_processing(|_| true, |_| 0, most);
                if marks.is_empty() {
                    break;
                }
                assert!(marks.len() <= most);
                assert!(cut < 6, "cut at {most}: the marks are not forgotten");
                chunks.post_process(&marks, &mut random);
                run_all(&mut chunks, &mut time, 1);
            }
            run_all(&mut chunks, &mut time, 200);
            let around = (-16..32).flat_map(|x| (-16..32).map(move |z| (x, z)));
            let blocks = around.flat_map(|(x, z)| (-64..-32).map(move |y| [x, y, z]));
            blocks.map(|at| state(&chunks, at)).collect::<Vec<_>>()
        };
        let whole = finished(usize::MAX);
        for most in 1..=6 {
            assert!(finished(most) == whole, "cut at {most}");
        }
    }

    #[test]
    fn a_chunk_left_with_marks_runs_none_of_its_ticks() {
        let mut chunks = chunks_to(2);
        replace(&mut chunks, ChunkPos { x: 0, z: 0 }, scene());
        let (mut time, mut random) = (0, LegacyRandom::new(0));
        // The water on stone is the third mark: it flows one block at once, and would fall
        // from there at its first tick.
        let marks = chunks.take_post_processing(|_| true, |_| 0, 3);
        chunks.post_process(&marks, &mut random);
        // A water over magma which nothing marked, asking by a tick of its own to rise.
        let asking = [14, -59, 14];
        put(
            &mut chunks,
            [14, -60, 14],
            Block::MAGMA_BLOCK.default_state(),
        );
        put(&mut chunks, asking, water());
        chunks.schedule_tick(asking, Block::WATER, 1, NORMAL_PRIORITY);
        run_all(&mut chunks, &mut time, 100);
        assert_eq!(state(&chunks, [9, -59, 8]).block(), Block::WATER);
        assert_eq!(state(&chunks, [9, -60, 8]), Block::AIR.default_state());
        assert_eq!(state(&chunks, asking), water());

        let marks = chunks.take_post_processing(|_| true, |_| 0, usize::MAX);
        assert_eq!(marks.len(), 3);
        chunks.post_process(&marks, &mut random);
        run_all(&mut chunks, &mut time, 20);
        assert_eq!(state(&chunks, [9, -60, 8]).block(), Block::WATER);
        assert_eq!(state(&chunks, asking).block(), Block::BUBBLE_COLUMN);
    }

    #[test]
    fn the_distance_is_that_to_the_nearest_player_both_ways() {
        let at = |x, z| ChunkPos { x, z };
        let players = [at(10, 10), at(-1, 2)];
        assert_eq!(distance_to_nearest(&players, at(2, 4)), 13);
        assert_eq!(distance_to_nearest(&players, at(9, 13)), 10);
        assert_eq!(distance_to_nearest(&[], at(9, 13)), 0);
    }

    #[test]
    fn the_nearest_chunk_is_done_first_then_the_one_which_came_first() {
        let mut chunks = chunks_to(4);
        for x in [1, -1, 0] {
            let pos = ChunkPos { x, z: 0 };
            replace(&mut chunks, pos, generated(pos));
        }
        let near = |at: ChunkPos| i64::from(at.x * at.x);
        let mut next = |most| {
            let marks = chunks.take_post_processing(|_| true, near, most);
            marks.iter().map(|mark| mark[0] >> 4).collect::<Vec<_>>()
        };
        assert_eq!(next(0), [0; 0]);
        assert_eq!(next(2), [0, 1]);
        assert_eq!(next(2), [-1]);
    }

    #[test]
    fn what_one_chunk_leaves_of_the_bound_is_all_the_next_one_gets() {
        let mut chunks = chunks_to(2);
        for x in [0, -1] {
            let pos = ChunkPos { x, z: 0 };
            let marks = [[1, -59, 1], [2, -59, 2], [3, -59, 3]];
            replace(&mut chunks, pos, with_marks(pos, &[], &marks));
        }
        let mut next = |most| chunks.take_post_processing(|_| true, |_| 0, most).len();
        assert_eq!(next(4), 4);
        assert_eq!(next(4), 2);
    }

    #[test]
    fn a_stop_between_two_cuts_loses_no_mark() {
        let pos = ChunkPos { x: 0, z: 0 };
        let mut chunks = chunks_to(2);
        replace(&mut chunks, pos, scene());
        let first = chunks.take_post_processing(|_| true, |_| 0, 2);
        assert_eq!(first, [[2, -59, 2], [5, -59, 5]]);

        // Written and read back, as when the server stops here.
        let dimension = Dimension {
            min_y: -64,
            height: 384,
            sky_light: true,
            biomes: &blazerod_data::synced::WORLDGEN_BIOME.registry,
        };
        let saved = chunks
            .get(pos)
            .and_then(|chunk| chunk.saved())
            .expect("saved");
        let mut read = saved_chunk::read(&saved.write(&dimension), pos, &dimension).expect("read");
        assert_eq!(
            read.take_post_processing(usize::MAX),
            [[8, -59, 8], [12, -59, 12], [6, -59, 5], [4, -40, 12]]
        );
        assert!(!read.awaits_post_processing());
    }

    #[test]
    fn the_marks_wait_for_the_neighbours_and_are_given_once() {
        let pos = ChunkPos { x: 5, z: 5 };
        let mut chunks = chunks_to(2);
        chunks.want(pos, true);
        chunks.insert(pos, Ok(generated(pos)));
        assert!(
            chunks
                .take_post_processing(|_| true, |_| 0, usize::MAX)
                .is_empty()
        );
        for x in 4..=6 {
            for z in 4..=6 {
                let around = ChunkPos { x, z };
                if around != pos {
                    chunks.want(around, true);
                    chunks.insert(around, Ok(generated(around)));
                }
            }
        }
        // Only the chunk in the middle has its eight neighbours.
        assert!(
            chunks
                .take_post_processing(|_| false, |_| 0, usize::MAX)
                .is_empty()
        );
        let marks = chunks.take_post_processing(|_| true, |_| 0, usize::MAX);
        assert_eq!(marks, [[80, -59, 80]]);
        assert!(
            chunks
                .take_post_processing(|_| true, |_| 0, usize::MAX)
                .is_empty()
        );
        let chunk = chunks.get(pos).expect("loaded");
        assert!(
            chunk
                .saved()
                .expect("to be written")
                .post_processing()
                .is_empty()
        );
        assert!(chunk.is_unsaved());
    }
}
