//! The starts of nether fossils against what a 26.4.1 server saved in its chunks.

use std::{num::NonZeroUsize, path::Path};

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::{
    biome::BiomeSource,
    density::Registries,
    structure::{Structures, nbt::write_start},
    terrain::{Biome, Terrain},
};
use serde_json::json;

/// Of seed 899: the chunk, the fossil, how it is turned and where its corner is.
const FOSSILS: [([i32; 2], u8, &str, [i32; 3]); 8] = [
    ([0, -4], 4, "CLOCKWISE_180", [6, 95, -61]),
    ([-4, -2], 1, "NONE", [-51, 52, -29]),
    ([-2, -4], 5, "CLOCKWISE_180", [-32, 71, -55]),
    ([0, -6], 4, "CLOCKWISE_90", [1, 60, -93]),
    ([4, -2], 3, "CLOCKWISE_180", [66, 47, -17]),
    ([-4, -4], 7, "NONE", [-58, 34, -58]),
    ([-2, -10], 8, "COUNTERCLOCKWISE_90", [-19, 80, -153]),
    ([2, -8], 9, "CLOCKWISE_90", [46, 59, -114]),
];

#[test]
fn nether_fossils_start_as_vanillas_do() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join("datapack_entries.json"))
        .expect("run `cargo xtask vanilla`");
    let entries = serde_json::from_str(&text).unwrap();
    let registries = Registries::from_entries(&entries).unwrap();
    let biomes: Vec<Biome> = WORLDGEN_BIOME
        .registry
        .entries
        .iter()
        .map(|&name| Biome {
            name: name.to_owned(),
            temperature: 0.0,
            frozen: false,
        })
        .collect();
    let source = json!({"type": "minecraft:multi_noise", "preset": "minecraft:nether"});
    let source = BiomeSource::from_json(&registries, &source, &biomes).unwrap();
    let terrain = Terrain::new(&registries, "nether", 899, 0, 256).unwrap();
    let structures = Structures::load(&registries, &biomes).unwrap();
    let state = terrain.structures(structures, &source, [0, 0], NonZeroUsize::MIN);
    for (chunk, fossil, rotation, position) in FOSSILS {
        let starts = terrain.structure_starts(&state, &source, chunk);
        let start = starts
            .iter()
            .find(|start| {
                state.structures().structures[start.structure].name == "minecraft:nether_fossil"
            })
            .unwrap_or_else(|| panic!("{chunk:?}"));
        let mut held = Compound::new();
        write_start(&mut held, "minecraft:nether_fossil", start);
        let piece = piece(&held);
        let template = format!("minecraft:nether_fossils/fossil_{fossil}");
        assert_eq!(
            piece.get("Template"),
            Some(&Tag::String(template.as_str().into()))
        );
        assert_eq!(piece.get("Rot"), Some(&Tag::String(rotation.into())));
        for (key, at) in ["TPX", "TPY", "TPZ"].into_iter().zip(position) {
            assert_eq!(piece.get(key), Some(&Tag::Int(at)), "{chunk:?} {key}");
        }
    }
}

/// The only piece of the only start written.
fn piece(structures: &Compound) -> &Compound {
    let Some(Tag::Compound(starts)) = structures.get("starts") else {
        panic!("no starts");
    };
    let Some(Tag::Compound(start)) = starts.get("minecraft:nether_fossil") else {
        panic!("no fossil");
    };
    match start.get("Children") {
        Some(Tag::List(children)) => match children.as_slice() {
            [Tag::Compound(piece)] => piece,
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}
