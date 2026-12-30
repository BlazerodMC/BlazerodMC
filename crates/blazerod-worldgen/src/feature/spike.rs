//! `spike`: a pointed column of one block, such as the ice spikes, sometimes far up on a
//! thin pillar.

use blazerod_data::BlockState;
use serde_json::Value;

use super::{
    Level, Loader, offset_by,
    predicate::{Predicate, block_state},
    walk_down,
};
use crate::{density::LoadError, random::RandomSource, region::Region};

/// The most blocks a world is high: the longest way down, to the ground and to the foot.
const HIGHEST_WORLD: u64 = 4064;

/// The pillar goes no lower, whatever is there.
const FOOT: i32 = 50;

#[derive(Debug)]
pub struct Spike {
    state: BlockState,
    on: Predicate,
    replace: Predicate,
}

impl Spike {
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Self, LoadError> {
        Ok(Self {
            state: block_state(&json["state"])?,
            on: Predicate::from_json(&json["can_place_on"], loader)?,
            replace: Predicate::from_json(&json["can_replace"], loader)?,
        })
    }

    /// The way down to the ground, at most ten layers of seven blocks by seven above and
    /// below the middle, and nine columns as deep as the world.
    pub(super) fn cost(&self) -> u64 {
        let each = self.replace.cost().saturating_add(1);
        let body = each.saturating_mul(2 * 10 * 7 * 7);
        let pillar = each.saturating_mul(9 * HIGHEST_WORLD);
        let down = HIGHEST_WORLD.saturating_add(self.on.cost());
        down.saturating_add(body).saturating_add(pillar)
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        mut origin: [i32; 3],
    ) -> bool {
        let [x, y, z] = origin;
        // From the first block above the world, which is air like all above it.
        origin[1] = walk_down(region, y, 1, region.min_y() + 2, |y| {
            region.block([x, y, z]).air()
        });
        if !self.on.test(region, origin) {
            return false;
        }
        origin[1] += random.next_int_bounded(4);
        let height = random.next_int_bounded(4) + 7;
        let width = height / 4 + random.next_int_bounded(2);
        if width > 1 && random.next_int_bounded(60) == 0 {
            origin[1] += 10 + random.next_int_bounded(30);
        }
        self.body(region, random, origin, [height, width]);
        self.pillar(region, random, origin, (width - 1).clamp(0, 1));
        true
    }

    /// Layers which narrow upwards, ragged at their edges, each wide one with its mirror
    /// below the origin.
    fn body(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
        [height, width]: [i32; 2],
    ) {
        for up in 0..height {
            let scale = (1.0 - up as f32 / height as f32) * width as f32;
            let reach = scale.ceil() as i32;
            for x in -reach..=reach {
                let dx = x.abs() as f32 - 0.25;
                for z in -reach..=reach {
                    let dz = z.abs() as f32 - 0.25;
                    if (x, z) != (0, 0) && dx * dx + dz * dz > scale * scale {
                        continue;
                    }
                    // Only a block of the edge is drawn for.
                    let edge = x.abs() == reach || z.abs() == reach;
                    if edge && random.next_float() > 0.75 {
                        continue;
                    }
                    self.put(region, offset_by(origin, [x, up, z]));
                    if up != 0 && reach > 1 {
                        self.put(region, offset_by(origin, [x, -up, z]));
                    }
                }
            }
        }
    }

    fn put(&self, region: &mut Region<'_>, pos: [i32; 3]) {
        if region.block(pos).air() || self.replace.test(region, pos) {
            region.set_block(pos, self.state, 3);
        }
    }

    /// The columns under the origin, broken by gaps below their first fifty blocks; those
    /// at the corners break off sooner.
    fn pillar(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
        width: i32,
    ) {
        for x in -width..=width {
            for z in -width..=width {
                let mut pos = offset_by(origin, [x, -1, z]);
                let mut run = 50;
                if x.abs() == 1 && z.abs() == 1 {
                    run = random.next_int_bounded(5);
                }
                while pos[1] > FOOT {
                    let state = region.block(pos);
                    if !state.air() && !self.replace.test(region, pos) && state != self.state {
                        break;
                    }
                    region.set_block(pos, self.state, 3);
                    pos[1] -= 1;
                    run -= 1;
                    if run <= 0 {
                        pos[1] -= random.next_int_bounded(5) + 1;
                        run = random.next_int_bounded(5);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use blazerod_data::Block;
    use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};

    use super::*;
    use crate::feature::STEPS;
    use crate::{random::LegacyRandom, region::ProtoChunk};

    /// The way down ends two blocks above the bottom of the world: ground below that is
    /// not found.
    #[test]
    fn the_way_down_stops_two_blocks_above_the_bottom() {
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
        let stone = Block::STONE.default_state();
        // Ground is whatever is not air.
        let air = Predicate::MatchingBlocks([0; 3], vec![Block::AIR.id()]);
        let spike = Spike {
            state: Block::PACKED_ICE.default_state(),
            on: Predicate::Not(Box::new(air)),
            replace: Predicate::True,
        };
        let mut random = LegacyRandom::new(1);
        region.set_block([0, 1, 0], stone, 2);
        assert!(!spike.place(&mut region, &mut random, [0, 20, 0]));
        region.set_block([0, 2, 0], stone, 2);
        assert!(spike.place(&mut region, &mut random, [0, 20, 0]));
        // Wherever the data starts it, the way is no longer than the world is high.
        let mut steps = 0;
        let y = walk_down(&region, i32::MAX, 1, 2, |_| {
            steps += 1;
            true
        });
        assert_eq!((y, steps), (2, 64 - 2));
        region.set_block([8, 2, 8], stone, 2);
        STEPS.set(0);
        assert!(spike.place(&mut region, &mut random, [8, i32::MAX, 8]));
        // From the block over the highest, 64, to the ground.
        assert_eq!(STEPS.get(), 64 - 2);
    }

    /// The predicates are asked at every block of the layers and of the nine columns.
    #[test]
    fn the_layers_and_the_pillar_are_counted() {
        let two = || Predicate::AllOf(vec![Predicate::True, Predicate::True]);
        let spike = Spike {
            state: Block::PACKED_ICE.default_state(),
            on: two(),
            replace: two(),
        };
        assert_eq!(spike.cost(), 4064 + 3 + 4 * (980 + 9 * 4064));
    }

    /// A block which asks for an update of what is over it asks once for each write,
    /// in the layers and in the pillar: the lowest layer is written once, not mirrored.
    #[test]
    fn every_write_asks_for_its_updates_and_the_middle_layer_is_written_once() {
        let air = Block::AIR.default_state().id();
        let mut chunks = std::array::from_fn(|i| {
            let pos = ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            let sections = (0..16).map(|_| Arc::new(Section::new(air, 1)));
            ProtoChunk::new(Chunk::new(pos, 0, sections.collect()))
        });
        let mut region = Region::new(&mut chunks);
        let magma = Block::MAGMA_BLOCK.default_state();
        let air = Predicate::MatchingBlocks([0; 3], vec![Block::AIR.id()]);
        let spike = Spike {
            state: magma,
            on: Predicate::Not(Box::new(air)),
            replace: Predicate::AllOf(Vec::new()),
        };
        region.set_block([0, 150, 0], Block::STONE.default_state(), 2);
        // A spike draws how far over the ground its middle is, its height and its width.
        // One two wide at least, whose lowest layer could be mirrored, which does not jump.
        let draws = |seed| {
            let mut random = LegacyRandom::new(seed);
            let rise = random.next_int_bounded(4);
            let height = random.next_int_bounded(4) + 7;
            let width = height / 4 + random.next_int_bounded(2);
            (width > 1 && random.next_int_bounded(60) != 0).then_some(rise)
        };
        let (seed, rise) = (1..)
            .find_map(|seed| Some((seed, draws(seed)?)))
            .expect("a seed");
        let middle = 150 + rise;
        assert!(spike.place(&mut region, &mut LegacyRandom::new(seed), [0, 160, 0]));
        let layer: Vec<_> = (-5..=5)
            .flat_map(|x| (-5..=5).map(move |z| [x, middle, z]))
            .filter(|&at| region.block(at) == magma)
            .collect();
        drop(region);
        let marks: Vec<[i32; 3]> = chunks
            .iter()
            .flat_map(|chunk| chunk.post_processing.clone())
            .collect();
        let mut over: Vec<_> = marks.iter().filter(|at| at[1] == middle + 1).collect();
        over.sort_unstable();
        let mut expected: Vec<_> = layer.iter().map(|&[x, y, z]| [x, y + 1, z]).collect();
        expected.sort_unstable();
        assert!(!expected.is_empty());
        assert!(over.iter().copied().eq(&expected));
        // Far below the layers, the pillar.
        assert!(marks.contains(&[0, 112, 0]));
    }
}
