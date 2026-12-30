//! What is left to do to a chunk once it and those around it are there
//! (`LevelChunk.postProcessGeneration`): water and lava flow, bubble columns rise, and the
//! blocks generation marked take the shape their neighbours give them.

use blazerod_data::{Block, Fluid};
use blazerod_worldgen::random::RandomSource;

use crate::block::bubble;
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::{
    UPDATE_CLIENTS, UPDATE_KNOWN_SHAPE, UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS,
};

impl LoadedChunks {
    /// Each block of `marks`, in their order.
    pub(crate) fn post_process(&mut self, marks: &[[i32; 3]], random: &mut impl RandomSource) {
        for &pos in marks {
            let [x, y, z] = pos;
            let Some(state) = self.block_state(x, y, z) else {
                continue;
            };
            if state.fluid() != Fluid::EMPTY {
                self.tick_fluid(pos, state.fluid(), random);
            }
            if matches!(state.block(), Block::WATER | Block::LAVA) {
                if bubble::is_source(state) {
                    self.update_bubble_column(pos);
                }
                continue;
            }
            let shaped = self.shaped_by_neighbors(pos, state);
            if shaped != state {
                // Vanilla does not send it: it has not sent the chunk yet.
                let flags =
                    UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE | UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS;
                self.change_block(pos, shaped, flags);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use blazerod_data::{BlockState, properties};
    use blazerod_nbt::Compound;
    use blazerod_world::ChunkPos;
    use blazerod_world::chunk::Chunk;
    use blazerod_world::light::{ChunkLight, SectionLight};
    use blazerod_world::saved_chunk::Unfinished;
    use blazerod_world::section::Section;
    use blazerod_worldgen::random::LegacyRandom;

    use super::*;
    use crate::fluid::tests::{chunks_to, put};
    use crate::game::movement::tests::{advance, world};
    use crate::loaded_chunks::LoadedChunk;
    use crate::player::GameType;
    use crate::world_change::UPDATE_ALL;

    const STONE: BlockState = Block::STONE.default_state();
    const WATER: BlockState = Block::WATER.default_state();

    fn state(chunks: &LoadedChunks, [x, y, z]: [i32; 3]) -> BlockState {
        chunks.block_state(x, y, z).expect("loaded")
    }

    /// A shaft of still water `height` high over `floor`, in stone, with a mark over the
    /// floor left by the generation.
    fn shaft(chunks: &mut LoadedChunks, floor: Block, height: i32) -> [i32; 3] {
        put(chunks, [8, 0, 8], floor.default_state());
        for y in 1..=height {
            put(chunks, [8, y, 8], WATER);
            for [x, z] in [[7, 8], [9, 8], [8, 7], [8, 9]] {
                put(chunks, [x, y, z], STONE);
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

    #[test]
    fn a_marked_water_over_magma_or_soul_sand_rises_to_the_top() {
        for (floor, down) in [(Block::MAGMA_BLOCK, true), (Block::SOUL_SAND, false)] {
            let mut chunks = chunks_to(2);
            let mark = shaft(&mut chunks, floor, 4);
            // Water which flows is left as it is.
            let flowing = WATER.set(properties::LEVEL, 1).expect("a level");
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
        put(&mut chunks, [9, 1, 8], STONE);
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
        chunks.change_block([8, 3, 8], STONE, UPDATE_ALL);
        chunks.change_block([8, 1, 8], STONE, UPDATE_ALL);
        chunks.change_block([8, 1, 8], WATER, UPDATE_ALL);
        run(&mut chunks, &mut time, 19);
        assert_eq!(state(&chunks, [8, 1, 8]), WATER);
        run(&mut chunks, &mut time, 1);
        assert_eq!(drags_down(state(&chunks, [8, 1, 8])), Some(false));
        assert_eq!(drags_down(state(&chunks, [8, 2, 8])), Some(false));
        // Water on top joins it.
        chunks.change_block([8, 3, 8], WATER, UPDATE_ALL);
        run(&mut chunks, &mut time, 30);
        assert_eq!(drags_down(state(&chunks, [8, 3, 8])), Some(false));
        chunks.change_block(floor, STONE, UPDATE_ALL);
        run(&mut chunks, &mut time, 30);
        for y in 1..=3 {
            assert_eq!(state(&chunks, [8, y, 8]), WATER, "{y}");
        }
    }

    /// A chunk fresh from generation, with water over magma and the mark of it.
    fn generated(pos: ChunkPos) -> Arc<LoadedChunk> {
        let air = Block::AIR.default_state().id();
        let sections = vec![Arc::new(Section::new(air, 1)); 24];
        let mut chunk = Chunk::new(pos, -64, sections);
        chunk.set_block(0, -60, 0, Block::MAGMA_BLOCK.default_state());
        chunk.set_block(0, -59, 0, WATER);
        let layers = || vec![SectionLight::Absent; 26].into_boxed_slice();
        let light = Arc::new(ChunkLight {
            sky: layers(),
            block: layers(),
        });
        let mut post_processing = vec![Vec::new(); 24];
        // `y` -59 is 5 above the bottom of the first section.
        post_processing[0].push(5 << 4);
        let unfinished = Unfinished {
            noise_biomes: Vec::new(),
            post_processing,
            structures: Compound::new(),
        };
        let unfinished = Some(Arc::new(unfinished));
        Arc::new(LoadedChunk::generated(chunk, light, unfinished))
    }

    #[test]
    fn the_marks_wait_for_the_neighbours_and_are_given_once() {
        let pos = ChunkPos { x: 5, z: 5 };
        let mut chunks = chunks_to(2);
        chunks.want(pos, true);
        chunks.insert(pos, Ok(generated(pos)));
        assert!(chunks.take_post_processing(|_| true).is_empty());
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
        assert!(chunks.take_post_processing(|_| false).is_empty());
        let marks = chunks.take_post_processing(|_| true);
        assert_eq!(marks, [[80, -59, 80]]);
        assert!(chunks.take_post_processing(|_| true).is_empty());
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

    #[test]
    fn a_game_tick_processes_the_chunks_which_tick() {
        let (mut game, _) = world(GameType::Creative, &[]);
        let pos = ChunkPos { x: 0, z: 0 };
        game.chunks.want(pos, false);
        game.chunks.want(pos, true);
        game.chunk_loaded(pos, Ok(generated(pos)));
        advance(&mut game, &[]);
        let at = game.chunks.block_state(0, -59, 0).expect("loaded");
        assert_eq!(drags_down(at), Some(true));
    }
}
