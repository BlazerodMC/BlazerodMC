//! The structures of a noise world: the `structures` of each chunk as its terrain is
//! made (`ChunkGenerator.createStructures`, `createReferences`), and their blocks when a
//! chunk is decorated (`applyBiomeDecoration`).

use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;
use blazerod_worldgen::random::WorldgenRandom;
use blazerod_worldgen::region::Region;
use blazerod_worldgen::structure::{Start, StructureState, Structures, nbt};

use super::{Held, NoiseGenerator};

/// How many chunks past the one it starts in a structure written here reaches, to the
/// east and to the south: none is wider than 32 blocks, from the corner of its chunk.
const REACH: i32 = 1;

/// The structures of a dimension whose sets may start something written here.
pub(super) fn state(mut structures: Structures) -> Structures {
    for set in &mut structures.sets {
        let written = |entry: &blazerod_worldgen::structure::Entry| {
            structures.structures[entry.structure].kind.is_written()
        };
        // A set of which nothing is written never starts: no rings to compute for it,
        // and the indices of the others stay.
        if !set.entries.iter().any(written) {
            set.entries.clear();
        }
    }
    structures
}

/// A start which reaches the chunk decorated.
pub(super) struct Referenced {
    /// The chunk it starts in, among the nine.
    at: usize,
    start: Start,
    /// As the file of that chunk had it.
    before: Start,
}

impl NoiseGenerator {
    /// The `structures` of a chunk just made: the starts in it, and the chunks whose
    /// start reaches it. Empty if neither.
    pub(super) fn new_structures(&self, pos: ChunkPos) -> Compound {
        let mut found = Compound::new();
        let Some(state) = &self.structures else {
            return found;
        };
        for dx in -REACH..=0 {
            for dz in -REACH..=0 {
                let source = [pos.x.wrapping_add(dx), pos.z.wrapping_add(dz)];
                for start in self.terrain.structure_starts(state, &self.source, source) {
                    let reaches = start.bounds();
                    if !reaches.is_some_and(|bounds| bounds.touches_chunk([pos.x, pos.z])) {
                        continue;
                    }
                    if found.is_empty() {
                        for key in ["starts", "References"] {
                            found.insert(key, Tag::Compound(Compound::new()));
                        }
                    }
                    let name = &state.structures().structures[start.structure].name;
                    if (dx, dz) == (0, 0) {
                        nbt::write_start(&mut found, name, &start);
                    }
                    nbt::add_reference(&mut found, name, source);
                }
            }
        }
        found
    }

    /// The starts which the middle chunk of `chunks` refers to, as the files of their
    /// chunks have them.
    pub(super) fn referenced(&self, chunks: &[Held; 9]) -> Vec<Referenced> {
        let Some(state) = &self.structures else {
            return Vec::new();
        };
        let center = chunks[4].saved.chunk().pos();
        let Some(held) = chunks[4].saved.structures() else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for (index, structure) in state.structures().structures.iter().enumerate() {
            if !structure.kind.is_written() {
                continue;
            }
            let name = &structure.name;
            for source in nbt::references(held, name, [center.x, center.z]) {
                let [dx, dz] = [source[0] - center.x, source[1] - center.z];
                // Further than what is written here reaches, the file is not believed.
                if dx.abs() > REACH || dz.abs() > REACH {
                    continue;
                }
                let at = (4 + dz * 3 + dx) as usize;
                let structures = chunks[at].saved.structures();
                let start = structures
                    .and_then(|s| nbt::read_start(s, name, index, structure.kind, source));
                if let Some(start) = start {
                    let before = start.clone();
                    found.push(Referenced { at, start, before });
                }
            }
        }
        found
    }

    /// Writes what of the structures of this step is in the middle chunk of `region`,
    /// each structure with its own seed, in the order of the registry.
    pub(super) fn place_structures(
        &self,
        state: &StructureState,
        starts: &mut [Referenced],
        step: usize,
        region: &mut Region,
        random: &mut WorldgenRandom,
        decoration: i64,
    ) {
        let structures = state.structures().structures.iter().enumerate();
        let of_step = structures.filter(|(_, structure)| structure.step == step);
        for (index_in_step, (index, _)) in of_step.enumerate() {
            let mut starts = starts
                .iter_mut()
                .filter(|referenced| referenced.start.structure == index)
                .peekable();
            if starts.peek().is_none() {
                continue;
            }
            random.set_feature_seed(decoration, index_in_step as i32, step as i32);
            for referenced in starts {
                referenced.start.place(&self.terrain, region, random);
            }
        }
    }

    /// Puts back in its chunk each start which has found something while it was placed.
    pub(super) fn keep_starts(&self, chunks: &mut [Held; 9], starts: Vec<Referenced>) {
        let Some(state) = &self.structures else {
            return;
        };
        for Referenced { at, start, before } in starts {
            let held = &mut chunks[at];
            if held.sealed || start == before {
                continue;
            }
            let mut structures = held.saved.structures().cloned().unwrap_or_default();
            let name = &state.structures().structures[start.structure].name;
            nbt::write_start(&mut structures, name, &start);
            held.saved.set_structures(structures);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overworld() -> NoiseGenerator {
        let compound = |entries: &[(&str, Tag)]| {
            let mut compound = Compound::new();
            for (key, value) in entries {
                compound.insert(*key, value.clone());
            }
            Tag::Compound(compound)
        };
        let text = |text: &str| Tag::String(text.into());
        let source = compound(&[
            ("type", text("minecraft:multi_noise")),
            ("preset", text("minecraft:overworld")),
        ]);
        let generator = compound(&[
            ("type", text("minecraft:noise")),
            ("settings", text("minecraft:overworld")),
            ("biome_source", source),
        ]);
        let Tag::Compound(stem) = compound(&[
            ("type", text("minecraft:overworld")),
            ("generator", generator),
        ]) else {
            unreachable!()
        };
        NoiseGenerator::new(&stem, 1, -64, 384).unwrap()
    }

    /// The column answered is in a chunk which the terrain starts the structure in.
    #[test]
    fn a_located_structure_is_started_by_the_chunk_it_is_in() {
        let generator = overworld();
        for name in [
            "minecraft:buried_treasure",
            "minecraft:swamp_hut",
            "minecraft:desert_pyramid",
        ] {
            let found = generator.closest_structure([0, 64, 0], &[name]);
            let ([x, _, z], what) = found.unwrap();
            assert_eq!(what, name);
            let pos = ChunkPos {
                x: x >> 4,
                z: z >> 4,
            };
            let held = generator.new_structures(pos);
            let Some(Tag::Compound(starts)) = held.get("starts") else {
                panic!("{name} at {x} {z}: no start");
            };
            assert!(starts.get(name).is_some(), "{name} at {x} {z}");
        }
        let origin = [0, 64, 0];
        assert_eq!(
            generator.closest_structure(origin, &["minecraft:igloo"]),
            None
        );
        let treasure = ["minecraft:buried_treasure"];
        let without = generator.without_structures();
        assert_eq!(without.closest_structure(origin, &treasure), None);
    }
}
