//! The structures of a noise world: the `structures` of each chunk as its terrain is
//! made (`ChunkGenerator.createStructures`, `createReferences`), and their blocks when a
//! chunk is decorated (`applyBiomeDecoration`).

use std::sync::PoisonError;

use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;
use blazerod_worldgen::random::WorldgenRandom;
use blazerod_worldgen::region::Region;
use blazerod_worldgen::structure::{
    PieceKind, Shaft, Start, Structure, StructureState, StructureType, Structures,
    TerrainAdjustment, ground::Ground, nbt,
};

use super::{Held, NoiseGenerator, Stored, templates::connect};

/// How far around a chunk the starts are which may reach it (`createReferences`), which
/// only the mineshaft and the jigsaw structures need.
const FAR: i32 = 8;

/// Whether a start of this kind `[dx, dz]` chunks away may write in a chunk.
fn reaches(kind: StructureType, [dx, dz]: [i32; 2]) -> bool {
    let away = dx.abs().max(dz.abs());
    match kind {
        // A village grows 80 blocks every way and shapes the ground 12 further.
        // A stronghold goes 112 blocks from its stairs: what is further than eight chunks
        // from them is never written. A fortress goes as far from its first crossing.
        StructureType::Mineshaft
        | StructureType::Jigsaw
        | StructureType::Stronghold
        | StructureType::Fortress => away <= FAR,
        // The basement of an igloo can reach north, and so can a fossil turned back.
        StructureType::Igloo | StructureType::NetherFossil => away <= 1,
        // The small ruins of a cluster lie up to two chunks around the large one.
        StructureType::OceanRuin => away <= 3,
        // A mirrored portal reaches the chunk next to its own.
        StructureType::RuinedPortal => away <= 1,
        // None of these is wider than 32 blocks, a turned template begins no further than
        // a chunk west, and none reaches north.
        StructureType::BuriedTreasure
        | StructureType::DesertPyramid
        | StructureType::JungleTemple
        | StructureType::Shipwreck
        | StructureType::SwampHut => dx.abs() <= 1 && (-1..=0).contains(&dz),
        // Not written: nothing of theirs starts. Who writes one says here how far it
        // goes, and no arm takes what is not named.
        StructureType::EndCity | StructureType::OceanMonument | StructureType::WoodlandMansion => {
            dx.abs() <= 1 && (-1..=0).contains(&dz)
        }
    }
}

/// Whether a start of the set, by its index, may write that far.
fn set_reaches(state: &StructureState, set: usize, offset: [i32; 2]) -> bool {
    let structures = state.structures();
    let mut entries = structures.sets[set].entries.iter();
    entries.any(|entry| reaches(structures.structures[entry.structure].kind, offset))
}

/// Whether a start of another chunk is not there to be built: land saved before its
/// structure was written has none, and vanilla lays none over it (`createReferences` reads
/// the starts which the chunks hold). Villages, strongholds, trail ruins and fortresses came
/// to worlds which had land.
fn never_started(structure: &Structure, start: &Start, pos: ChunkPos, stored: Stored<'_>) -> bool {
    let [x, z] = start.chunk;
    let there = ChunkPos { x, z };
    let came_late = matches!(
        structure.kind,
        StructureType::Jigsaw | StructureType::Stronghold | StructureType::Fortress
    );
    if !came_late || there == pos {
        return false;
    }
    stored(there).is_some_and(|held| !nbt::has_start(&held, &structure.name))
}

/// The structures of a dimension whose sets may start something written here.
pub(super) fn state(mut structures: Structures) -> Structures {
    for set in &mut structures.sets {
        let written = |entry: &blazerod_worldgen::structure::Entry| {
            structures.structures[entry.structure].written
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
    /// The chunk it starts in, among the nine; `None` for one further away, which is
    /// laid out again from the seed.
    at: Option<usize>,
    source: ChunkPos,
    start: Start,
    /// As the file of that chunk had it.
    before: Start,
}

impl NoiseGenerator {
    /// The `structures` of a chunk just made: the starts in it, and the chunks whose
    /// start reaches it. Empty if neither.
    pub(super) fn new_structures(&self, pos: ChunkPos, stored: Stored<'_>) -> Compound {
        let mut found = Compound::new();
        let Some(state) = &self.structures else {
            return found;
        };
        for dx in -FAR..=FAR {
            for dz in -FAR..=FAR {
                let source = [pos.x.wrapping_add(dx), pos.z.wrapping_add(dz)];
                let wanted = |set| set_reaches(state, set, [dx, dz]);
                let starts = self
                    .terrain
                    .structure_starts_of(state, &self.source, source, wanted);
                for mut start in starts {
                    // A chunk keeps what starts in it, even a mirrored portal which lies
                    // wholly beside it, and refers to what reaches it.
                    let structure = &state.structures().structures[start.structure];
                    let bounds = start.reach(structure.terrain_adaptation);
                    let reaches = bounds.is_some_and(|bounds| bounds.touches_chunk([pos.x, pos.z]));
                    let own = (dx, dz) == (0, 0);
                    if !reaches && !own || never_started(structure, &start, pos, stored) {
                        continue;
                    }
                    if found.is_empty() {
                        for key in ["starts", "References"] {
                            found.insert(key, Tag::Compound(Compound::new()));
                        }
                    }
                    let name = &structure.name;
                    if own {
                        self.spawned_already(&mut start);
                        nbt::write_start(&mut found, name, &start);
                    }
                    if reaches {
                        nbt::add_reference(&mut found, name, source);
                    }
                }
            }
        }
        found
    }

    /// What the structures around shape of the ground of the chunk at `pos`, while its
    /// terrain is filled.
    pub(super) fn ground(&self, pos: ChunkPos, stored: Stored<'_>) -> Option<Ground> {
        let state = self.structures.as_ref()?;
        let structures = state.structures();
        let shapes = |structure: &Structure| {
            structure.written && structure.terrain_adaptation != TerrainAdjustment::None
        };
        // Most dimensions and packs have none: no chunk around is asked.
        if !structures.structures.iter().any(shapes) {
            return None;
        }
        let mut starts = Vec::new();
        for dx in -FAR..=FAR {
            for dz in -FAR..=FAR {
                let source = [pos.x.wrapping_add(dx), pos.z.wrapping_add(dz)];
                let wanted = |set: usize| {
                    let mut entries = structures.sets[set].entries.iter();
                    // Not `set_reaches`, how far it writes: it shapes 12 blocks further.
                    entries.any(|entry| shapes(&structures.structures[entry.structure]))
                };
                starts.extend(self.terrain.structure_starts_of(
                    state,
                    &self.source,
                    source,
                    wanted,
                ));
            }
        }
        starts.retain(|start| {
            let structure = &structures.structures[start.structure];
            // Asked of those which come here only: a saved chunk is read for it.
            let bounds = start.reach(structure.terrain_adaptation);
            !bounds.is_some_and(|bounds| bounds.touches_chunk([pos.x, pos.z]))
                || !never_started(structure, start, pos, stored)
        });
        let starts = starts.iter().map(|start| {
            let structure = &structures.structures[start.structure];
            (start, structure.terrain_adaptation)
        });
        Ground::new(starts, [pos.x, pos.z])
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
            if !structure.written {
                continue;
            }
            let name = &structure.name;
            // Further than what is written here reaches, the file is not believed.
            for source in nbt::references(held, name, [center.x, center.z]) {
                let [dx, dz] = [source[0] - center.x, source[1] - center.z];
                if !reaches(structure.kind, [dx, dz]) {
                    continue;
                }
                let at = (dx.abs() <= 1 && dz.abs() <= 1).then(|| (4 + dz * 3 + dx) as usize);
                let start = match at {
                    Some(at) => chunks[at]
                        .saved
                        .structures()
                        .and_then(|s| nbt::read_start(s, name, index, structure.kind, source)),
                    None => {
                        let wanted = |set| set_reaches(state, set, [dx, dz]);
                        let starts =
                            self.terrain
                                .structure_starts_of(state, &self.source, source, wanted);
                        starts.into_iter().find(|start| start.structure == index)
                    }
                };
                if let Some(mut start) = start {
                    let before = start.clone();
                    self.spawned_already(&mut start);
                    let source = ChunkPos {
                        x: source[0],
                        z: source[1],
                    };
                    found.push(Referenced {
                        at,
                        source,
                        start,
                        before,
                    });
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
                let pools = Some((&state.structures().pools, &self.features));
                referenced
                    .start
                    .place_from(pools, &self.terrain, region, random, &connect);
            }
        }
    }

    /// Puts back in its chunk each start which has found something while it was placed.
    pub(super) fn keep_starts(&self, chunks: &mut [Held; 9], starts: Vec<Referenced>) {
        let Some(state) = &self.structures else {
            return;
        };
        for referenced in starts {
            let Referenced {
                at,
                source,
                start,
                before,
            } = referenced;
            self.remember_spawners(&start);
            if start == before {
                continue;
            }
            let name = &state.structures().structures[start.structure].name;
            let Some(held) = at.map(|at| &mut chunks[at]).filter(|held| !held.sealed) else {
                self.made.keep(source, name, &before, &start);
                continue;
            };
            let mut structures = held.saved.structures().cloned().unwrap_or_default();
            nbt::write_start(&mut structures, name, &start);
            held.saved.set_structures(structures);
        }
    }

    /// Marks the corridors of `start` whose spawner has been set.
    fn spawned_already(&self, start: &mut Start) {
        let spawned = self.spawned.lock().unwrap_or_else(PoisonError::into_inner);
        for piece in &mut start.pieces {
            let at = [piece.bounds.min, piece.bounds.max];
            if let PieceKind::Mineshaft {
                part: Shaft::Corridor { spawner, .. },
                ..
            } = &mut piece.kind
            {
                *spawner |= spawned.contains(&at);
            }
        }
    }

    fn remember_spawners(&self, start: &Start) {
        let mut spawned = self.spawned.lock().unwrap_or_else(PoisonError::into_inner);
        let set = start.pieces.iter().filter(|piece| {
            matches!(
                piece.kind,
                PieceKind::Mineshaft {
                    part: Shaft::Corridor { spawner: true, .. },
                    ..
                }
            )
        });
        spawned.extend(set.map(|piece| [piece.bounds.min, piece.bounds.max]));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use blazerod_worldgen::biome::{hash_seed, zoom};

    use super::*;
    use crate::generation::Generator as _;
    use blazerod_data::Block;
    use blazerod_worldgen::structure::Room;

    fn overworld() -> NoiseGenerator {
        overworld_with(|_| {})
    }

    /// The overworld of seed 1 whose jigsaw structures are the villages alone: trial
    /// chambers and trail ruins lie under and beside them, with references and ground of
    /// their own.
    fn villages_alone() -> NoiseGenerator {
        overworld_with(|structures| {
            for structure in &mut structures.structures {
                let beside = ["minecraft:trail_ruins", "minecraft:trial_chambers"];
                structure.written &= !beside.contains(&structure.name.as_str());
            }
        })
    }

    /// The overworld of seed 1, its structures changed by `adjust`.
    fn overworld_with(adjust: fn(&mut Structures)) -> NoiseGenerator {
        seeded_with(1, adjust)
    }

    fn seeded_with(seed: i64, adjust: fn(&mut Structures)) -> NoiseGenerator {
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
        NoiseGenerator::adjusted(&stem, seed, -64, 384, adjust).unwrap()
    }

    /// `/locate` finds a village, its chunk keeps its pieces, and a chunk its far end is
    /// in refers to it, unless the village's chunk is saved without it.
    #[test]
    fn a_village_is_located_saved_and_referred_to() {
        const NAME: &str = "minecraft:village_plains";
        let origin = [0, 64, 0];
        let generator = villages_alone();
        let ([x, y, z], name) = generator.closest_structure(origin, &[NAME]).unwrap();
        assert_eq!((name, x % 16, y, z % 16), (NAME, 0, 0, 0));
        let source = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        let held = generator.new_structures(source, &|_| None);
        let start =
            nbt::read_start(&held, NAME, 0, StructureType::Jigsaw, [source.x, source.z]).unwrap();
        assert!(start.pieces.len() > 20, "{}", start.pieces.len());
        let bounds = start.bounds().unwrap();
        let far = ChunkPos {
            x: (bounds.max[0] + 12) >> 4,
            z: source.z,
        };
        assert!(far.x - source.x >= 2, "{bounds:?}");
        let refers = |stored: Stored<'_>| {
            let held = generator.new_structures(far, stored);
            nbt::references(&held, NAME, [far.x, far.z]).contains(&[source.x, source.z])
        };
        assert!(refers(&|_| None));
        // Saved with its start, and saved before villages came to the world.
        let own = generator.new_structures(source, &|_| None);
        assert!(refers(&|at| (at == source).then(|| own.clone())));
        assert!(!refers(&|at| (at == source).then(Compound::new)));
        // `/locate` asks a saved chunk, not the seed.
        let found = generator.closest_structure(origin, &[NAME]);
        let locate = |radius, stored: Stored<'_>| {
            generator.closest_structure_within(origin, &[NAME], radius, stored)
        };
        assert_eq!(
            locate(100, &|at| (at == source).then(|| own.clone())),
            found
        );
        assert_ne!(locate(100, &|at| (at == source).then(Compound::new)), found);
        assert_eq!(locate(3, &|_| Some(Compound::new())), None);
        // Nor does its own saved chunk, when its terrain is what is missing.
        let kept = generator.new_structures(source, &|_| Some(Compound::new()));
        assert_eq!(kept, own);
        // What another chunk holds says nothing of this village.
        assert!(refers(&|at| (at != source).then(Compound::new)));
    }

    /// The ground of the chunk a village starts in is shaped, that of one which only
    /// refers to it too, and that of no chunk far from it. Nor beside a chunk saved
    /// before villages came to the world.
    #[test]
    fn the_ground_of_a_village_is_shaped() {
        const NAME: &str = "minecraft:village_plains";
        let [plain, shaped] = [without_villages(), villages_alone()];
        let ([x, _, z], _) = shaped.closest_structure([0, 64, 0], &[NAME]).unwrap();
        let start = [x >> 4, z >> 4];
        let beside = ChunkPos {
            x: start[0] + 1,
            z: start[1],
        };
        let own = ChunkPos {
            x: start[0],
            z: start[1],
        };
        let old = |at| (at == own).then(Compound::new);
        assert!(shaped.ground(beside, &|_| None).is_some());
        assert!(shaped.ground(beside, &old).is_none());
        let changed = |dx: i32| {
            let pos = ChunkPos {
                x: start[0] + dx,
                z: start[1],
            };
            let [with, without] = [&shaped, &plain].map(|generator| generator.generate(pos).0);
            let columns = (0..16).flat_map(|x| (0..16).map(move |z| [x, z]));
            let blocks = columns.flat_map(|[x, z]| (-64..320).map(move |y| [x, y, z]));
            blocks
                .filter(|&[x, y, z]| with.block(x, y, z) != without.block(x, y, z))
                .count()
        };
        assert!(changed(0) > 0);
        assert!(changed(1) > 0);
        assert_eq!(changed(12), 0);
    }

    /// The creatures of four villages of seed 899 are finished as those of vanilla 26.4.1
    /// were seen to be: its pigs warm, a cat persian, a horse of coat and markings 772,
    /// its sheep black.
    #[test]
    fn the_creatures_of_a_village_are_finished_as_vanillas() {
        let shaped = seeded_with(899, |structures| {
            for structure in &mut structures.structures {
                structure.written |= structure.jigsaw.is_some();
            }
        });
        // The creatures of `kind` in the chunk of the column, each as `keys` of it say.
        let found = |[x, z]: [i32; 2], kind: &str, keys: &[&str]| {
            let mut nine: [Held; 9] = std::array::from_fn(|i| {
                shaped.held(ChunkPos {
                    x: (x >> 4) + i as i32 % 3 - 1,
                    z: (z >> 4) + i as i32 / 3 - 1,
                })
            });
            shaped.decorate(&mut nine).unwrap();
            let Some(Tag::List(all)) = nine[4].saved.kept.get("entities") else {
                panic!("no entity at {x} {z}");
            };
            let id = Tag::String(format!("minecraft:{kind}").as_str().into());
            let of_kind = all.iter().filter_map(|entity| match entity {
                Tag::Compound(entity) if entity.get("id") == Some(&id) => Some(entity),
                _ => None,
            });
            // What vanilla no longer reads is not written.
            for entity in all {
                if let Tag::Compound(entity) = entity {
                    assert_eq!(entity.get("ArmorItems"), None);
                }
            }
            of_kind
                .map(|entity| keys.iter().map(|key| entity.get(key).cloned()).collect())
                .collect::<Vec<Vec<_>>>()
        };
        let text = |text: &str| Some(Tag::String(text.into()));
        let pigs = found([-9659, -1927], "pig", &["variant", "sound_variant"]);
        let warm = |voice| vec![text("minecraft:warm"), text(voice)];
        assert_eq!(pigs, [warm("minecraft:mini"), warm("minecraft:big")]);
        let cats = found([-1082, -808], "cat", &["variant"]);
        assert_eq!(cats[0], [text("minecraft:persian")]);
        let horses = found([-9679, -1927], "horse", &["Variant"]);
        assert_eq!(horses, [[Some(Tag::Int(772))]]);
        let sheep = found([224, 1490], "sheep", &["Color", "Health"]);
        let black = [Some(Tag::Byte(15)), Some(Tag::Float(8.0))];
        assert_eq!(sheep, [black.clone(), black]);
    }

    /// The streets and the walls of a village stand once its chunk is decorated.
    #[test]
    fn a_village_is_written_when_its_chunk_is_decorated() {
        let shaped = overworld();
        let ([x, _, z], _) = shaped
            .closest_structure([0, 64, 0], &["minecraft:village_plains"])
            .unwrap();
        let built = |generator: &NoiseGenerator| {
            let mut nine: [Held; 9] = std::array::from_fn(|i| {
                generator.held(ChunkPos {
                    x: (x >> 4) + i as i32 % 3 - 1,
                    z: (z >> 4) + i as i32 / 3 - 1,
                })
            });
            generator.decorate(&mut nine).unwrap();
            let chunk = nine[4].saved.chunk();
            let columns = (0..16).flat_map(|x| (0..16).map(move |z| [x, z]));
            let blocks = columns.flat_map(|[x, z]| (-64..320).map(move |y| [x, y, z]));
            let states = blocks.map(|[x, y, z]| chunk.block(x, y, z).block());
            let village = [Block::DIRT_PATH, Block::COBBLESTONE_WALL, Block::BELL];
            states.filter(|block| village.contains(block)).count()
        };
        assert_eq!(built(&without_villages()), 0);
        assert!(built(&shaped) > 0);
    }

    fn without_villages() -> NoiseGenerator {
        overworld_with(|structures| {
            for structure in &mut structures.structures {
                structure.written &= structure.jigsaw.is_none();
            }
        })
    }

    /// A data pack may have any structure shape the ground, which goes further than what
    /// it writes: the pyramid writes in its chunk and the next one, and shapes all around.
    #[test]
    fn a_structure_shapes_further_than_it_writes() {
        const NAME: &str = "minecraft:desert_pyramid";
        let shaped = overworld_with(|structures| {
            for structure in &mut structures.structures {
                if structure.name == "minecraft:desert_pyramid" {
                    structure.terrain_adaptation = TerrainAdjustment::BeardThin;
                }
            }
        });
        let ([x, _, z], _) = shaped.closest_structure([0, 64, 0], &[NAME]).unwrap();
        let ground = |[dx, dz]: [i32; 2]| {
            let pos = ChunkPos {
                x: (x >> 4) + dx,
                z: (z >> 4) + dz,
            };
            shaped.ground(pos, &|_| None).is_some()
        };
        for near in [[0, 0], [-1, 0], [0, -1], [2, 0], [0, 2]] {
            assert!(ground(near), "{near:?}");
        }
        for far in [[-2, 0], [0, -2], [3, 0], [0, 3]] {
            assert!(!ground(far), "{far:?}");
        }
    }

    #[test]
    #[ignore = "a measure"]
    fn cost_of_the_ground() {
        use std::time::Instant;
        const NAME: &str = "minecraft:village_plains";
        let [plain, shaped] = [without_villages(), overworld()];
        let ([x, _, z], _) = shaped.closest_structure([0, 64, 0], &[NAME]).unwrap();
        // The village's own chunk, and one which no village is near.
        for (label, [x, z]) in [("near", [x >> 4, z >> 4]), ("far", [x >> 4, (z >> 4) + 17])] {
            let pos = ChunkPos { x, z };
            let shape = shaped.ground(pos, &|_| None).is_some();
            let time = |run: &dyn Fn()| {
                run();
                let mut times: Vec<f64> = (0..31)
                    .map(|_| {
                        let start = Instant::now();
                        run();
                        start.elapsed().as_secs_f64() * 1e3
                    })
                    .collect();
                times.sort_by(f64::total_cmp);
                times[times.len() / 2]
            };
            let search = time(&|| drop(std::hint::black_box(shaped.ground(pos, &|_| None))));
            let off = time(&|| drop(std::hint::black_box(plain.generate(pos))));
            let on = time(&|| drop(std::hint::black_box(shaped.generate(pos))));
            println!(
                "{label} shaped={shape}: search {search:.3} ms, chunk off {off:.2} ms, on {on:.2} ms"
            );
        }
    }

    /// The column answered is in a chunk which the terrain starts the structure in.
    #[test]
    fn a_wreck_reaches_six_chunks_and_a_ruin_cluster_further() {
        let count = |kind| {
            let offsets = (-FAR..=FAR).flat_map(|dx| (-FAR..=FAR).map(move |dz| [dx, dz]));
            offsets.filter(|&offset| reaches(kind, offset)).count()
        };
        assert_eq!(count(StructureType::Shipwreck), 6);
        assert_eq!(count(StructureType::OceanRuin), 49);
        // Turned, a fossil begins north or west of the corner drawn in its chunk.
        assert_eq!(count(StructureType::NetherFossil), 9);
        assert_eq!(count(StructureType::Mineshaft), 289);
        // A start north of the chunk, at `dz` -1, reaches south into it.
        assert!(reaches(StructureType::Shipwreck, [0, -1]));
        assert!(!reaches(StructureType::Shipwreck, [0, 1]));
    }

    /// A part of a fortress lies up to eight chunks from the start, every way.
    #[test]
    fn a_fortress_reaches_eight_chunks_every_way() {
        for [dx, dz] in [[8, 0], [-8, 0], [0, 8], [0, -8], [8, -8]] {
            assert!(reaches(StructureType::Fortress, [dx, dz]), "{dx} {dz}");
        }
        for offset in [[9, 0], [-9, 0], [0, 9], [0, -9]] {
            assert!(!reaches(StructureType::Fortress, offset), "{offset:?}");
        }
    }

    /// Every chunk a part of a fortress lies in refers to its start, out to the farthest,
    /// and the farthest is written there.
    #[test]
    fn a_fortress_is_built_in_every_chunk_of_its_parts() {
        const NAME: &str = "minecraft:fortress";
        let generator = nether(899);
        let ([x, _, z], _) = generator.closest_structure([0, 64, 0], &[NAME]).unwrap();
        let source = [x >> 4, z >> 4];
        let at = ChunkPos {
            x: source[0],
            z: source[1],
        };
        let held = generator.new_structures(at, &|_| None);
        let start = nbt::read_start(&held, NAME, 0, StructureType::Fortress, source).unwrap();
        let mut farthest = (0, at, start.pieces[0].bounds);
        for piece in &start.pieces {
            let bounds = piece.bounds;
            for x in bounds.min[0] >> 4..=bounds.max[0] >> 4 {
                for z in bounds.min[2] >> 4..=bounds.max[2] >> 4 {
                    let pos = ChunkPos { x, z };
                    let held = generator.new_structures(pos, &|_| None);
                    let referred = nbt::references(&held, NAME, [x, z]).contains(&source);
                    assert!(referred, "{pos:?} {bounds:?}");
                    let away = (x - source[0]).abs().max((z - source[1]).abs());
                    if away > farthest.0 {
                        farthest = (away, pos, bounds);
                    }
                }
            }
        }
        let (away, pos, bounds) = farthest;
        assert!(away >= 5, "{away} {}", start.pieces.len());
        let mut nine: [Held; 9] = std::array::from_fn(|i| {
            generator.held(ChunkPos {
                x: pos.x + i as i32 % 3 - 1,
                z: pos.z + i as i32 / 3 - 1,
            })
        });
        generator.decorate(&mut nine).unwrap();
        let chunk = nine[4].saved.chunk();
        let within =
            |axis: usize, c: i32| bounds.min[axis].max(c * 16)..=bounds.max[axis].min(c * 16 + 15);
        let mut bricks = 0;
        for x in within(0, pos.x) {
            for z in within(2, pos.z) {
                for y in bounds.min[1]..=bounds.max[1] {
                    let block = chunk.block(x & 15, y, z & 15).block();
                    bricks += usize::from(block == Block::NETHER_BRICKS);
                }
            }
        }
        assert!(bricks > 0, "{pos:?} {bounds:?}");
    }

    const STRONGHOLD: &str = "minecraft:stronghold";

    /// The chunks of the rings, from the one set which has them.
    fn rings(generator: &NoiseGenerator) -> Vec<[i32; 2]> {
        let state = generator.structures.as_ref().unwrap();
        let rings = state.possible_sets().iter();
        rings
            .filter_map(|&set| state.ring_positions(set))
            .flatten()
            .copied()
            .collect()
    }

    fn started(generator: &NoiseGenerator, [x, z]: [i32; 2]) -> Option<Start> {
        let held = generator.new_structures(ChunkPos { x, z }, &|_| None);
        nbt::read_start(&held, STRONGHOLD, 0, StructureType::Stronghold, [x, z])
    }

    /// `/locate` gives the nearest chunk of the rings, from any side of the world, past a
    /// chunk saved without its stronghold, and against what a grid places.
    #[test]
    fn a_stronghold_is_located_by_its_rings() {
        let generator = overworld();
        let rings = rings(&generator);
        assert_eq!(rings.len(), 128);
        let nearest = |origin: [i32; 3], skipped: Option<[i32; 2]>| {
            let away = |&[x, z]: &[i32; 2]| {
                let [x, z] = [(x, 0), (z, 2)].map(|(c, a)| i64::from(c * 16 + 8 - origin[a]));
                x * x + z * z
            };
            let others = rings.iter().filter(|&&chunk| Some(chunk) != skipped);
            *others.min_by_key(|chunk| away(chunk)).unwrap()
        };
        for origin in [
            [0, 64, 0],
            [6000, 0, 0],
            [-6000, 0, 0],
            [0, 0, 6000],
            [0, 0, -6000],
        ] {
            let [x, z] = nearest(origin, None);
            let found = generator.closest_structure(origin, &[STRONGHOLD]);
            assert_eq!(found, Some(([x * 16, 0, z * 16], STRONGHOLD)), "{origin:?}");
            assert!(started(&generator, [x, z]).is_some(), "{origin:?}");
        }
        // A chunk saved without it has none.
        let [x, z] = nearest([0, 64, 0], None);
        let lost = ChunkPos { x, z };
        let stored = move |at: ChunkPos| (at == lost).then(Compound::new);
        let next = nearest([0, 64, 0], Some([x, z]));
        let found = generator.closest_structure_within([0, 64, 0], &[STRONGHOLD], 100, &stored);
        assert_eq!(found, Some(([next[0] * 16, 0, next[1] * 16], STRONGHOLD)));
        // With a structure of a grid, the nearer of the two, whichever it is.
        let both = [STRONGHOLD, "minecraft:swamp_hut"];
        let hut = [3184, 0, 1888];
        let at_hut = generator.closest_structure(hut, &both);
        assert_eq!(at_hut, Some((hut, "minecraft:swamp_hut")));
        let ring = [x * 16, 0, z * 16];
        let at_ring = generator.closest_structure(ring, &both);
        assert_eq!(at_ring, Some((ring, STRONGHOLD)));
    }

    /// Nothing is searched for when the world is opened, nor for chunks far from where a
    /// ring was drawn; around a stronghold, its place alone, and it is laid once.
    #[test]
    fn rings_are_searched_where_asked_and_a_stronghold_is_laid_once() {
        let generator = overworld();
        let state = generator.structures.as_ref().unwrap();
        assert_eq!(state.work_done(), [0, 0]);
        generator.new_structures(ChunkPos { x: 0, z: 0 }, &|_| None);
        assert_eq!(state.work_done(), [0, 0]);
        // Another generator says where one is: asking this one would search them all.
        let ([x, _, z], _) = overworld()
            .closest_structure([0, 64, 0], &[STRONGHOLD])
            .unwrap();
        for dx in -8..=8 {
            let at = ChunkPos {
                x: (x >> 4) + dx,
                z: z >> 4,
            };
            generator.new_structures(at, &|_| None);
            generator.ground(at, &|_| None);
        }
        assert_eq!(state.work_done(), [1, 1]);
        assert_eq!(rings(&generator).len(), 128);
        assert_eq!(state.work_done(), [128, 1]);
    }

    /// The chunk of the rings keeps the pieces, chunks around refer to it, unless it is
    /// saved without it, and the portal room is written when its chunk is decorated.
    #[test]
    fn a_stronghold_is_saved_referred_to_and_written() {
        let generator = overworld();
        let ([x, _, z], _) = generator
            .closest_structure([0, 64, 0], &[STRONGHOLD])
            .unwrap();
        let source = [x >> 4, z >> 4];
        let start = started(&generator, source).unwrap();
        assert!(start.pieces.len() > 5);
        // The frame of the portal furthest from the chunk of the start, within reach.
        let portal = start.pieces.iter().find_map(|piece| {
            matches!(piece.kind, PieceKind::Stronghold(Room::PortalRoom { .. }))
                .then_some(piece.bounds)
        });
        let portal = portal.unwrap();
        let middle = [0, 2].map(|a| (portal.min[a] + portal.max[a]) >> 5);
        assert!((0..2).all(|a| (middle[a] - source[a]).abs() <= 8));
        let bounds = start.bounds().unwrap();
        let far = ChunkPos {
            x: (bounds.max[0] >> 4).min(source[0] + 8),
            z: source[1],
        };
        assert!(far.x - source[0] >= 2, "{bounds:?}");
        let refers = |stored: Stored<'_>| {
            let held = generator.new_structures(far, stored);
            nbt::references(&held, STRONGHOLD, [far.x, far.z]).contains(&source)
        };
        assert!(refers(&|_| None));
        let at = ChunkPos {
            x: source[0],
            z: source[1],
        };
        assert!(!refers(&|asked| (asked == at).then(Compound::new)));

        // The twelve frames lie in up to four chunks: count them all.
        let mut frames = 0;
        for x in portal.min[0] >> 4..=portal.max[0] >> 4 {
            for z in portal.min[2] >> 4..=portal.max[2] >> 4 {
                let mut nine: [Held; 9] = std::array::from_fn(|i| {
                    generator.held(ChunkPos {
                        x: x + i as i32 % 3 - 1,
                        z: z + i as i32 / 3 - 1,
                    })
                });
                generator.decorate(&mut nine).unwrap();
                let chunk = nine[4].saved.chunk();
                for bx in x * 16..x * 16 + 16 {
                    for bz in z * 16..z * 16 + 16 {
                        for y in portal.min[1]..=portal.max[1] {
                            let block = chunk.block(bx & 15, y, bz & 15).block();
                            frames += usize::from(block == Block::END_PORTAL_FRAME);
                        }
                    }
                }
            }
        }
        assert_eq!(frames, 12);
    }

    /// `/locate` gives the chunk of a jungle temple, which keeps its one piece.
    #[test]
    fn a_jungle_temple_is_located_and_saved() {
        const NAME: &str = "minecraft:jungle_pyramid";
        let origin = [0, 64, 0];
        let generator = overworld();
        let ([x, _, z], _) = generator.closest_structure(origin, &[NAME]).unwrap();
        let chunk = [x >> 4, z >> 4];
        let at = ChunkPos {
            x: chunk[0],
            z: chunk[1],
        };
        let held = generator.new_structures(at, &|_| None);
        let start = nbt::read_start(&held, NAME, 0, StructureType::JungleTemple, chunk);
        assert_eq!(start.unwrap().pieces.len(), 1);
    }

    /// A chest of the ancient city of seed 899 which five worlds of a 26.4.1 server save
    /// with the same table and seed.
    #[test]
    fn a_chest_of_an_ancient_city_is_written_with_vanillas_seed() {
        let generator = seeded_with(899, |_| {});
        let [x, y, z] = [492, -49, -1856];
        let mut nine: [Held; 9] = std::array::from_fn(|i| {
            generator.held(ChunkPos {
                x: (x >> 4) + i as i32 % 3 - 1,
                z: (z >> 4) + i as i32 / 3 - 1,
            })
        });
        generator.decorate(&mut nine).unwrap();
        let chest = nine[4].saved.block_entity(x, y, z).expect("the chest");
        let table = Tag::String("minecraft:chests/ancient_city".into());
        assert_eq!(chest.get("LootTable"), Some(&table));
        let seed = Tag::Long(7_478_318_012_831_227_167);
        assert_eq!(chest.get("LootTableSeed"), Some(&seed));
    }

    #[test]
    fn a_located_structure_is_started_by_the_chunk_it_is_in() {
        let generator = overworld();
        for name in [
            "minecraft:buried_treasure",
            "minecraft:swamp_hut",
            "minecraft:desert_pyramid",
            "minecraft:igloo",
        ] {
            let found = generator.closest_structure([0, 64, 0], &[name]);
            let ([x, _, z], what) = found.unwrap();
            assert_eq!(what, name);
            let pos = ChunkPos {
                x: x >> 4,
                z: z >> 4,
            };
            let held = generator.new_structures(pos, &|_| None);
            let Some(Tag::Compound(starts)) = held.get("starts") else {
                panic!("{name} at {x} {z}: no start");
            };
            assert!(starts.get(name).is_some(), "{name} at {x} {z}");
        }
        let origin = [0, 64, 0];
        assert_eq!(
            generator.closest_structure(origin, &["minecraft:monument"]),
            None
        );
        let treasure = ["minecraft:buried_treasure"];
        let without = generator.without_structures();
        assert_eq!(without.closest_structure(origin, &treasure), None);
    }

    /// What vanilla 26.4.1 answers in the world of seed 1 to `locate structure` run at
    /// `0 64 0`: the column of each, and no dark wood mineshaft near enough.
    #[test]
    fn structures_are_located_where_vanilla_locates_them() {
        let generator = overworld();
        for (name, x, z) in [
            ("minecraft:buried_treasure", -439, -343),
            ("minecraft:swamp_hut", 3184, 1888),
            ("minecraft:desert_pyramid", 272, 9552),
            ("minecraft:mineshaft", -64, 0),
        ] {
            let found = generator.closest_structure([0, 64, 0], &[name]);
            assert_eq!(found, Some(([x, 0, z], name)));
        }
        let dark = ["minecraft:mineshaft_mesa"];
        assert_eq!(generator.closest_structure([0, 64, 0], &dark), None);
    }

    /// A map looks no further than its radius, and draws what is around the centre of
    /// its own grid.
    #[test]
    fn an_exploration_map_looks_within_its_radius_and_draws_its_surroundings() {
        let generator = overworld();
        let treasure = ["minecraft:buried_treasure"];
        // The treasure of seed 1 is 28 chunks west of the origin.
        let near = generator.closest_structure_within([0, 64, 0], &treasure, 27, &|_| None);
        assert_eq!(near, None);
        let found = generator.closest_structure_within([0, 64, 0], &treasure, 28, &|_| None);
        assert_eq!(found, Some(([-439, 0, -343], treasure[0])));

        let colors = generator.preview_map([-439, -343], 1);
        // The grid of this scale: the same map for any target on it.
        assert_eq!(colors, generator.preview_map([-448, -448], 1));
        assert_ne!(colors, generator.preview_map([-439, -343], 0));
        // A beach: land, sea and the waves of the open sea or their blank rows.
        let has = |color: u8| colors.iter().any(|&c| c >> 2 == color);
        assert!(has(15) && has(26) && has(0));
        let coloured = colors.iter().filter(|&&color| color != 0).count();
        assert!((500..12_000).contains(&coloured), "{coloured}");
    }

    /// The biomes of the preview are those of the chunks at the zoomed quarts, on both sides
    /// of zero and at several heights.
    #[test]
    fn the_biomes_of_blocks_are_those_of_their_zoomed_quarts() {
        let generator = overworld();
        let seed = hash_seed(generator.seed);
        let mut by_quarts = generator.terrain.block_biomes(&generator.source, seed);
        let mut chunks = HashMap::new();
        let mut kinds = HashSet::new();
        let mut asked = HashSet::new();
        // A chunk with a cave, where the biome changes with height, and the quart height of it.
        let (cave, deep) = (0..60)
            .flat_map(|x| (0..60).map(move |z| [x - 30, z - 30]))
            .find_map(|[x, z]| {
                let chunk = generator.terrain.noise_biomes(&generator.source, x, z);
                let above = chunk.get(0, 16, 0);
                let deep = (-14..8).find(|&y| chunk.get(0, y, 0) != above)?;
                Some(([x, z], deep * 4 + 1))
            })
            .unwrap();
        for [from_x, from_z] in [[-70, -70], cave.map(|c| c * 16 - 8)] {
            for x in (from_x..from_x + 40).step_by(3) {
                for z in (from_z..from_z + 40).step_by(3) {
                    for y in [deep, -3, 2, 66] {
                        let [qx, qy, qz] = zoom(seed, x, y, z);
                        asked.insert([qx, qy, qz]);
                        let chunk = chunks.entry([qx >> 2, qz >> 2]).or_insert_with(|| {
                            let terrain = &generator.terrain;
                            terrain.noise_biomes(&generator.source, qx >> 2, qz >> 2)
                        });
                        let expected = chunk.get(qx, qy, qz);
                        assert_eq!(by_quarts.get([x, y, z]), Some(expected), "{x} {y} {z}");
                        kinds.insert(expected);
                    }
                }
            }
        }
        assert!(kinds.len() > 2, "{kinds:?}");
        // Each quart which was asked for, once, and no other.
        assert_eq!(by_quarts.computed(), asked.len());
    }

    /// What the overworld has no biome for is not searched at all, alone or in a tag.
    #[test]
    fn a_structure_of_another_dimension_is_not_searched() {
        let generator = overworld();
        for name in [
            "minecraft:ruined_portal_nether",
            "minecraft:fortress",
            "minecraft:end_city",
        ] {
            let mut tried = 0;
            let found = generator.search_structure([0, 64, 0], &[name], 100, &|_| None, &mut tried);
            assert_eq!((found, tried), (None, 0), "{name}");
        }
        let both = ["minecraft:ruined_portal_nether", "minecraft:ruined_portal"];
        let mut tried = 0;
        let found = generator.search_structure([0, 64, 0], &both, 100, &|_| None, &mut tried);
        let alone = generator.closest_structure([0, 64, 0], &both[1..]);
        assert_eq!(found, alone);
        assert!(found.is_some() && tried > 0);
    }

    /// Of several sets the closest of the first radius to hold one answers
    /// (`findNearestMapStructure`), whichever set it is of.
    #[test]
    fn the_first_radius_then_the_distance_choose_between_sets() {
        let generator = overworld();
        let treasure = ("minecraft:buried_treasure", [-439, 0, -343]);
        let shaft = "minecraft:mineshaft";
        let both = [treasure.0, shaft];
        // The treasure and a mineshaft are on the same square of both origins.
        let found = generator.closest_structure([-393, 64, -435], &both);
        assert_eq!(found, Some((treasure.1, treasure.0)));
        let found = generator.closest_structure([-462, 64, -389], &both);
        assert_eq!(found, Some(([-512, 0, -384], shaft)));
        // The square of the treasure itself is the first one looked at.
        let [x, _, z] = treasure.1;
        let found = generator.closest_structure([x, 64, z], &[treasure.0]);
        assert_eq!(found, Some((treasure.1, treasure.0)));
        // Of the mineshafts of one square the first in vanilla's order, `x` then `z`:
        // there is another closer than this one.
        let found = generator.closest_structure([0, 64, -1600], &[shaft]);
        assert_eq!(found, Some(([-144, 0, -1616], shaft)));
        // A hut far away on a square of 32 chunks is found before a treasure close by
        // on a square of one.
        let tag = [treasure.0, "minecraft:swamp_hut"];
        let found = generator.closest_structure([0, 64, 0], &tag);
        assert_eq!(found, Some(([3184, 0, 1888], "minecraft:swamp_hut")));
    }

    fn nether(seed: i64) -> NoiseGenerator {
        let compound = |entries: &[(&str, &str)]| {
            let mut compound = Compound::new();
            for &(key, value) in entries {
                compound.insert(key, Tag::String(value.into()));
            }
            compound
        };
        let source = compound(&[
            ("type", "minecraft:multi_noise"),
            ("preset", "minecraft:nether"),
        ]);
        let mut generator = compound(&[
            ("type", "minecraft:noise"),
            ("settings", "minecraft:nether"),
        ]);
        generator.insert("biome_source", Tag::Compound(source));
        let mut stem = compound(&[("type", "minecraft:the_nether")]);
        stem.insert("generator", Tag::Compound(generator));
        NoiseGenerator::new(&stem, seed, 0, 256).unwrap()
    }

    /// `data/nether_starts.txt`: what vanilla 26.4.1 started in each of 1,076 cells of
    /// `nether_complexes` of the Nethers of five seeds, fortress or bastion, with where its
    /// first part lies: seed, chunk, kind, template and turn of a bastion or `-` and way
    /// of a fortress, and the corner.
    #[test]
    fn fortresses_and_bastions_start_where_vanilla_starts_them() {
        let mut generator: Option<(i64, NoiseGenerator)> = None;
        let mut wrong = Vec::new();
        let mut kinds = [0; 2];
        for row in include_str!("data/nether_starts.txt").lines() {
            let words: Vec<&str> = row.split(' ').collect();
            let number = |i: usize| words[i].parse::<i32>().unwrap();
            let seed = i64::from(number(0));
            if generator.as_ref().is_none_or(|(of, _)| *of != seed) {
                generator = Some((seed, nether(seed)));
            }
            let (_, generator) = generator.as_ref().unwrap();
            let state = generator.structures.as_ref().unwrap();
            let chunk = [number(1), number(2)];
            let found: Vec<String> = (generator.terrain)
                .structure_starts(state, &generator.source, chunk)
                .iter()
                .filter_map(|start| {
                    let name = &state.structures().structures[start.structure].name;
                    let kind = match name.as_str() {
                        "minecraft:fortress" => "fortress",
                        "minecraft:bastion_remnant" => "bastion",
                        _ => return None,
                    };
                    kinds[usize::from(kind == "bastion")] += 1;
                    let mut held = Compound::new();
                    nbt::write_start(&mut held, name, start);
                    Some(format!("{kind} {}", first_part(&held, name)))
                })
                .collect();
            let expected = words[3..].join(" ");
            if found != [expected.clone()] {
                wrong.push(format!("seed {seed} {chunk:?}: {found:?}, not {expected}"));
            }
        }
        assert!(
            wrong.is_empty(),
            "{}: {:#?}",
            wrong.len(),
            &wrong[..wrong.len().min(8)]
        );
        assert!(kinds[0] > 300 && kinds[1] > 300, "{kinds:?}");
    }

    /// The template, turn and corner of the first part of the start of `name` in `held`.
    fn first_part(held: &Compound, name: &str) -> String {
        let compound = |of: &Compound, key: &str| match of.get(key) {
            Some(Tag::Compound(found)) => found.clone(),
            _ => panic!("no {key}"),
        };
        let start = compound(&compound(held, "starts"), name);
        let Some(Tag::List(children)) = start.get("Children") else {
            panic!("no parts");
        };
        let Some(Tag::Compound(first)) = children.first() else {
            panic!("no first part");
        };
        let word = |of: &Compound, key: &str| match of.get(key) {
            Some(Tag::String(text)) => text.to_string_lossy().to_string(),
            Some(&Tag::Int(number)) => number.to_string(),
            _ => panic!("no {key} in {of:?}"),
        };
        if name == "minecraft:fortress" {
            let Some(Tag::IntArray(bounds)) = first.get("BB") else {
                panic!("no box");
            };
            let way = word(first, "O");
            return format!("- {way} {} {} {}", bounds[0], bounds[1], bounds[2]);
        }
        let element = compound(first, "pool_element");
        let template = word(&element, "location").replace("minecraft:bastion/", "");
        let [x, y, z] = ["PosX", "PosY", "PosZ"].map(|key| word(first, key));
        format!("{template} {} {x} {y} {z}", word(first, "rotation"))
    }

    /// The five ruined portals which vanilla 26.4.1 started in the Nether of a world of seed
    /// 899, read from its region files: height, template, turn and mirror are those.
    #[test]
    fn the_ruined_portals_of_the_nether_start_where_vanilla_starts_them() {
        const NAME: &str = "minecraft:ruined_portal_nether";
        use Rotation::{Half, Quarter, ThreeQuarters};
        use blazerod_worldgen::structure::{PieceKind, template::Rotation};
        let found = [
            ([-26, 17], [-416, 28, 272], 5, Quarter, false),
            ([-36, -39], [-576, 27, -624], 6, Quarter, true),
            ([6, -30], [96, 27, -480], 6, ThreeQuarters, true),
            ([17, 4], [272, 66, 64], 3, Half, true),
            ([47, -28], [752, 31, -448], 9, ThreeQuarters, false),
        ];
        let generator = nether(899);
        for ([x, z], position, template, rotation, mirrored) in found {
            let held = generator.new_structures(ChunkPos { x, z }, &|_| None);
            let start = nbt::read_start(&held, NAME, 0, StructureType::RuinedPortal, [x, z]);
            let pieces = start.unwrap_or_else(|| panic!("none in {x} {z}")).pieces;
            let PieceKind::RuinedPortal(portal) = &pieces[0].kind else {
                panic!("{:?}", pieces[0].kind);
            };
            assert_eq!(portal.position, position, "{x} {z}");
            let name = format!("minecraft:ruined_portal/portal_{template}");
            assert_eq!(
                (portal.template, portal.rotation),
                (&*name, rotation),
                "{x} {z}"
            );
            assert_eq!(portal.mirrored, mirrored, "{x} {z}");
            assert!(portal.blackstone && !portal.cold && !portal.air_pocket);
            assert!(!portal.vines && !portal.overgrown && portal.mossiness == 0.0);
        }
        // And `/locate` answers with the nearest of them.
        let (at, name) = generator.closest_structure([280, 70, 70], &[NAME]).unwrap();
        assert_eq!((at, name), ([272, 0, 64], NAME));
    }
}
