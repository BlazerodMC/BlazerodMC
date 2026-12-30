//! `block_blob`: a boulder of three lumps, set down where something holds it.

use blazerod_data::BlockState;
use serde_json::Value;

use super::{
    Level, Loader, offset_by,
    predicate::{Predicate, block_state},
    walk_down,
};
use crate::{density::LoadError, random::RandomSource, region::Region};

/// The most blocks a world is high, and so the longest way down.
const HIGHEST_WORLD: u64 = 4064;

/// How far above the world the way down may start: further than a test reads from its
/// position. A `height_range` which holds only higher than that is not found.
const ABOVE: i32 = 64;

#[derive(Debug)]
pub struct Blob {
    state: BlockState,
    on: Predicate,
}

impl Blob {
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Self, LoadError> {
        Ok(Self {
            state: block_state(&json["state"])?,
            on: Predicate::from_json(&json["can_place_on"], loader)?,
        })
    }

    /// The way down, then three lumps of at most 27 blocks.
    pub(super) fn cost(&self) -> u64 {
        let down = self.on.cost().saturating_add(1);
        down.saturating_mul(HIGHEST_WORLD + u64::from(ABOVE.unsigned_abs()))
            .saturating_add(3 * 27)
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        mut origin: [i32; 3],
    ) -> bool {
        let lowest = region.min_y() + 3;
        let stands = |y: i32| {
            self.on
                .test(region, offset_by([origin[0], y, origin[2]], [0, -1, 0]))
        };
        let top = region.max_y() + ABOVE;
        origin[1] = if origin[1] > top && stands(origin[1]) {
            // Out of the world, where it writes nothing and draws the same from anywhere.
            top
        } else {
            walk_down(region, origin[1], ABOVE, lowest, |y| !stands(y))
        };
        if origin[1] <= lowest {
            return false;
        }
        for _ in 0..3 {
            let [a, b, c] = std::array::from_fn(|_| random.next_int_bounded(2));
            let radius = (a + b + c) as f32 * 0.333 + 0.5;
            let reach = f64::from(radius * radius);
            // `BlockPos.betweenClosed`: x first, then y, then z.
            for z in -c..=c {
                for y in -b..=b {
                    for x in -a..=a {
                        if f64::from(x * x + y * y + z * z) <= reach {
                            region.set_block(offset_by(origin, [x, y, z]), self.state, 3);
                        }
                    }
                }
            }
            let dx = -1 + random.next_int_bounded(2);
            let dy = -random.next_int_bounded(2);
            let dz = -1 + random.next_int_bounded(2);
            origin = offset_by(origin, [dx, dy, dz]);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use blazerod_data::Block;
    use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};

    use super::*;
    use crate::{random::LegacyRandom, region::ProtoChunk};

    /// Ground both in the world and far over it, asked from higher still: the way down
    /// starts near the world, and so finds the one in the world.
    #[test]
    fn the_way_down_starts_near_the_world() {
        let air = Block::AIR.default_state().id();
        let mut chunks = std::array::from_fn(|i| {
            let pos = ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            let sections = (0..4).map(|_| Arc::new(Section::new(air, 1)));
            ProtoChunk::new(Chunk::new(pos, 0, sections.collect()))
        });
        let mut region = Region::new(&mut chunks);
        // A state which asks for an update of what is over it, as the writes allow.
        let magma = Block::MAGMA_BLOCK.default_state();
        let heights = [[0, 40], [1000, 2000]].map(Predicate::HeightRange);
        let blob = Blob {
            state: magma,
            on: Predicate::AnyOf(heights.into()),
        };
        let mut random = LegacyRandom::new(1);
        assert!(blob.place(&mut region, &mut random, [0, 5000, 0]));
        // From 64 over the highest block, down to the first height over ground.
        assert_eq!(region.block([0, 41, 0]), magma);
        drop(region);
        assert!(!chunks[4].post_processing.is_empty());
    }

    /// A boulder whose ground is found out of the world is nowhere, and still one built:
    /// the way down, which starts far lower, does not lose it.
    #[test]
    fn ground_found_above_the_world_is_kept() {
        let air = Block::AIR.default_state().id();
        let mut chunks = std::array::from_fn(|i| {
            let pos = ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            let sections = (0..4).map(|_| Arc::new(Section::new(air, 1)));
            ProtoChunk::new(Chunk::new(pos, 0, sections.collect()))
        });
        let mut region = Region::new(&mut chunks);
        let blob = Blob {
            state: Block::STONE.default_state(),
            on: Predicate::HeightRange([1000, 2000]),
        };
        let mut random = LegacyRandom::new(1);
        assert!(blob.place(&mut region, &mut random, [0, 1500, 0]));
        assert!(!blob.place(&mut region, &mut random, [0, 900, 0]));
        // The one difference: vanilla walks down to 2001, and says it has built there,
        // out of the world.
        assert!(!blob.place(&mut region, &mut random, [0, 2500, 0]));
    }

    /// The predicate is asked at every block of the way down.
    #[test]
    fn the_way_down_is_counted() {
        let blob = Blob {
            state: Block::STONE.default_state(),
            on: Predicate::AllOf(vec![Predicate::True, Predicate::True]),
        };
        assert_eq!(blob.cost(), (3 + 1) * (4064 + 64) + 81);
    }
}
