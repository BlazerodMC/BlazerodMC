//! Where the daylight detectors of the loaded chunks are: nothing else asks them to look at
//! the sky.

use blazerod_data::Block;
use blazerod_world::ChunkPos;

use super::LoadedChunks;
use super::containers::chunk_of;
use crate::player::number;

impl LoadedChunks {
    /// Takes the detectors of a chunk which has arrived.
    pub(super) fn hold_detectors(&mut self, chunk: ChunkPos) {
        let Some(saved) = self.get(chunk).and_then(|loaded| loaded.saved()) else {
            return;
        };
        let found: Vec<[i32; 3]> = saved
            .block_entities()
            .filter_map(|entity| {
                let get = |key| number(entity.get(key)?).map(|c| c as i32);
                let (x, z) = (get("x")? & 15, get("z")? & 15);
                Some([chunk.x * 16 + x, get("y")?, chunk.z * 16 + z])
            })
            .collect();
        for pos in found {
            self.hold_detector(pos);
        }
    }

    /// Keeps the detector at `pos`, if there is one.
    pub(super) fn hold_detector(&mut self, pos @ [x, y, z]: [i32; 3]) {
        let Some(loaded) = self.get(chunk_of(pos)) else {
            return;
        };
        let height = loaded.chunk.sections().len() as i32 * 16;
        let min = loaded.chunk.min_y();
        if (min..min + height).contains(&y)
            && loaded.chunk.block(x, y, z).block() == Block::DAYLIGHT_DETECTOR
            && !self.detectors.contains(&pos)
        {
            self.detectors.push(pos);
        }
    }

    pub(super) fn forget_detector(&mut self, pos: [i32; 3]) {
        self.detectors.retain(|&held| held != pos);
    }

    pub(super) fn forget_detectors(&mut self, at: ChunkPos) {
        self.detectors.retain(|&pos| chunk_of(pos) != at);
    }

    /// Where the detectors are, in the order they came.
    pub(crate) fn detectors(&self) -> &[[i32; 3]] {
        &self.detectors
    }
}
