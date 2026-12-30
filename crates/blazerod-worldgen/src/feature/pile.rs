//! `block_pile`: a heap of hay, melons, pumpkins, snow or ice, two blocks high at most.

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::state::StateProvider;
use super::survival::sturdy;
use super::{Level, Loader};
use crate::density::LoadError;
use crate::random::RandomSource;
use crate::region::Region;

/// Vanilla writes it without updating shapes of its own accord nor marking the block.
const FLAGS: u32 = 260;
/// The most places of a pile: seven by two by seven.
const PLACES: u64 = 98;

#[derive(Debug)]
pub struct BlockPile(StateProvider);

impl BlockPile {
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Self, LoadError> {
        StateProvider::from_json(&json["state_provider"], loader).map(Self)
    }

    pub(super) fn cost(&self) -> u64 {
        PLACES.saturating_mul(self.0.cost().saturating_add(2))
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        if origin[1] < region.min_y() + 5 {
            return false;
        }
        let reach = [
            2 + random.next_int_bounded(2),
            2 + random.next_int_bounded(2),
        ];
        let [x, y, z] = origin;
        for dz in -reach[1]..=reach[1] {
            for dy in 0..2 {
                for dx in -reach[0]..=reach[0] {
                    let far = (dx * dx + dz * dz) as f32;
                    // The two draws are always made, the third only when they fail.
                    let near = random.next_float() * 10.0;
                    let near = near - random.next_float() * 6.0;
                    if far <= near || f64::from(random.next_float()) < 0.031 {
                        let pos = [x.wrapping_add(dx), y.wrapping_add(dy), z.wrapping_add(dz)];
                        self.put(region, random, pos);
                    }
                }
            }
        }
        true
    }

    /// On a face which holds it, and one time in two on a path.
    fn put(&self, region: &mut Region<'_>, random: &mut impl RandomSource, pos: [i32; 3]) {
        if !region.block(pos).air() {
            return;
        }
        let below: BlockState = region.block([pos[0], pos[1].wrapping_sub(1), pos[2]]);
        let holds = if below.block() == Block::DIRT_PATH {
            random.next_bool()
        } else {
            // Its upper face, whole.
            sturdy(below, 1, 0)
        };
        if holds {
            let state = self.0.state(region, random, pos);
            region.set_block(pos, state, FLAGS);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use blazerod_world::{
        ChunkPos,
        chunk::Chunk,
        section::{Biomes, Blocks, Section},
    };

    use super::*;
    use crate::random::LegacyRandom;
    use crate::region::ProtoChunk;

    fn air() -> [ProtoChunk; 9] {
        std::array::from_fn(|i| {
            let pos = ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            let sections = (0..24).map(|_| {
                let air = Block::AIR.default_state().id();
                let blocks = Blocks::new(air, BlockState::COUNT);
                Arc::new(Section::from_parts(blocks, Biomes::new(0, 1)))
            });
            ProtoChunk::new(Chunk::new(pos, -64, sections.collect()))
        })
    }

    #[test]
    fn a_pile_needs_five_blocks_of_room_below_and_costs_its_places() {
        let hay = StateProvider::Simple(Block::HAY_BLOCK.default_state());
        let pile = BlockPile(hay);
        // Seven by two by seven places, each with its draw and two blocks looked at.
        assert_eq!(pile.cost(), 98 * 3);
        let mut protos = air();
        let region = &mut Region::new(&mut protos);
        let mut random = LegacyRandom::new(0);
        assert!(!pile.place(region, &mut random, [8, -60, 8]));
        assert!(pile.place(region, &mut random, [8, -59, 8]));
    }
}
