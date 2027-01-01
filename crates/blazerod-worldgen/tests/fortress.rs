//! Where the parts of a nether fortress are, against vanilla 26.4.1: the mode
//! `fortress-layout` of `xtask/java/StructureVectors.java` lays them with vanilla's own
//! `NetherFortressStructure`. `data/fortress_layout.txt`: seed, chunk, how many parts and
//! the digest of the lines the program printed, one a part as it is saved.

use std::{fmt::Write as _, num::NonZeroUsize, path::Path};

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::{
    biome::BiomeSource,
    density::Registries,
    structure::{
        FortressPart, PieceKind, Start, StructureType, Structures, fortress,
        nbt::{read_start, write_start},
    },
    terrain::{Biome, Terrain},
};

const CASES: &str = include_str!("data/fortress_layout.txt");
const NAME: &str = "test:hold";

fn started(seed: i64, chunk: [i32; 2]) -> Start {
    Start {
        structure: 0,
        chunk,
        references: 0,
        pieces: fortress(seed, chunk),
    }
}

fn cases() -> impl Iterator<Item = (i64, [i32; 2], usize, &'static str)> {
    CASES.lines().map(|line| {
        let words: Vec<&str> = line.split(' ').collect();
        let number = |i: usize| words[i].parse::<i64>().unwrap();
        let chunk = [number(1) as i32, number(2) as i32];
        (number(0), chunk, number(3) as usize, words[4])
    })
}

fn compound<'a>(of: &'a Compound, key: &str) -> &'a Compound {
    match of.get(key) {
        Some(Tag::Compound(found)) => found,
        _ => panic!("{key}"),
    }
}

/// The parts as the file of their chunk holds them.
fn children(held: &Compound) -> &[Tag] {
    let started = compound(compound(held, "starts"), NAME);
    let Some(Tag::List(children)) = started.get("Children") else {
        panic!("no children");
    };
    children.as_slice()
}

/// A saved part in the words of the Java program.
fn line(child: &Tag) -> String {
    let Tag::Compound(piece) = child else {
        panic!("no part");
    };
    let text = |key: &str| match piece.get(key) {
        Some(Tag::String(value)) => value.to_string_lossy().to_string(),
        Some(Tag::Byte(value)) => format!("{value}b"),
        Some(Tag::Int(value)) => value.to_string(),
        _ => panic!("{key}"),
    };
    let Some(Tag::IntArray(bounds)) = piece.get("BB") else {
        panic!("no box");
    };
    let mut line = text("id").replace("minecraft:", "");
    for value in bounds {
        let _ = write!(line, " {value}");
    }
    let _ = write!(line, " {} {}", text("O"), text("GD"));
    let mut keys: Vec<String> = piece
        .iter()
        .map(|(key, _)| key.to_string_lossy().to_string())
        .filter(|key| !["id", "BB", "O", "GD"].contains(&key.as_str()))
        .collect();
    keys.sort_unstable();
    for key in keys {
        let _ = write!(line, " {key}={}", text(&key));
    }
    line
}

/// Every part of many fortresses, and what is saved of it reads back.
#[test]
fn fortresses_are_laid_and_saved_as_vanilla_does() {
    for (seed, chunk, count, digest) in cases() {
        let start = started(seed, chunk);
        assert_eq!(start.pieces.len(), count, "{seed} {chunk:?}");
        let mut held = Compound::new();
        write_start(&mut held, NAME, &start);
        let text: String = children(&held)
            .iter()
            .map(|child| line(child) + "\n")
            .collect();
        let found = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        });
        assert_eq!(format!("{found:016x}"), digest, "{seed} {chunk:?}");
        let read = read_start(&held, NAME, 0, StructureType::Fortress, chunk);
        assert_eq!(read, Some(start), "{seed} {chunk:?}");
    }
}

/// What a part has made already, or has still to make, is what is read of it.
#[test]
fn what_a_part_has_made_is_read_back() {
    let mut seen = [0; 2];
    for (seed, chunk, ..) in cases().take(20) {
        let mut start = started(seed, chunk);
        for piece in &mut start.pieces {
            match &mut piece.kind {
                PieceKind::Fortress(FortressPart::MonsterThrone { spawner }) => {
                    *spawner = true;
                    seen[0] += 1;
                }
                PieceKind::Fortress(
                    FortressPart::RightTurn { chest } | FortressPart::LeftTurn { chest },
                ) => {
                    *chest = !*chest;
                    seen[1] += 1;
                }
                _ => {}
            }
        }
        let mut held = Compound::new();
        write_start(&mut held, NAME, &start);
        let read = read_start(&held, NAME, 0, StructureType::Fortress, chunk);
        assert_eq!(read, Some(start), "{seed} {chunk:?}");
    }
    assert!(seen[0] > 0 && seen[1] > 0, "{seen:?}");
}

/// The five fortresses of a world of seed 899 which vanilla 26.4.1 made and saved:
/// `data/fortress_world.txt` holds the chunk of each start, how many parts it has and the
/// digest of their lines, `Mob` and `Chest` left out, as what is made changes them.
#[test]
fn the_fortresses_of_a_vanilla_world_are_laid_the_same() {
    for line_of_world in include_str!("data/fortress_world.txt").lines() {
        let words: Vec<&str> = line_of_world.split(' ').collect();
        let number = |i: usize| words[i].parse::<i32>().unwrap();
        let chunk = [number(0), number(1)];
        let mut held = Compound::new();
        write_start(&mut held, NAME, &started(899, chunk));
        let text: String = children(&held)
            .iter()
            .map(|child| {
                let words = line(child);
                let kept = words.split(' ');
                let kept = kept.filter(|w| !w.starts_with("Mob=") && !w.starts_with("Chest="));
                kept.collect::<Vec<_>>().join(" ") + "\n"
            })
            .collect();
        let found = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        });
        assert_eq!(text.lines().count(), number(2) as usize, "{chunk:?}");
        assert_eq!(format!("{found:016x}"), words[3], "{chunk:?}");
    }
}

/// A file whose parts are not those of a fortress of its chunk is not built.
#[test]
fn a_broken_fortress_of_a_file_is_not_built() {
    let (seed, chunk, ..) = cases().next().unwrap();
    let mut held = Compound::new();
    write_start(&mut held, NAME, &started(seed, chunk));
    let good = children(&held).to_vec();
    let read = |children: Vec<Tag>, chunk: [i32; 2]| {
        let mut started = compound(compound(&held, "starts"), NAME).clone();
        started.insert("Children", Tag::List(children));
        started.insert("ChunkX", Tag::Int(chunk[0]));
        started.insert("ChunkZ", Tag::Int(chunk[1]));
        let mut starts = Compound::new();
        starts.insert(NAME, Tag::Compound(started));
        let mut all = Compound::new();
        all.insert("starts", Tag::Compound(starts));
        read_start(&all, NAME, 0, StructureType::Fortress, chunk)
    };
    assert!(read(good.clone(), chunk).is_some());
    // The first part is not the start, or is not where the chunk puts it.
    let mut second_first = good.clone();
    second_first.swap(0, 1);
    assert_eq!(read(second_first, chunk), None);
    assert_eq!(read(good.clone(), [chunk[0] + 1, chunk[1]]), None);
    let changed = |key: &str, value: Tag| {
        let mut parts = good.clone();
        let Tag::Compound(part) = &mut parts[1] else {
            panic!();
        };
        part.insert(key, value);
        parts
    };
    let Tag::Compound(second) = &good[1] else {
        panic!();
    };
    let Some(Tag::IntArray(bounds)) = second.get("BB") else {
        panic!();
    };
    // A size which is not the part's, and a part far from its start.
    let mut taller = bounds.clone();
    taller[4] += 1;
    assert_eq!(read(changed("BB", Tag::IntArray(taller)), chunk), None);
    let mut far = bounds.clone();
    far[0] += 1600;
    far[3] += 1600;
    assert_eq!(read(changed("BB", Tag::IntArray(far)), chunk), None);
    assert_eq!(read(changed("O", Tag::Int(4)), chunk), None);
    let unknown = Tag::String("minecraft:nothing".into());
    assert_eq!(read(changed("id", unknown), chunk), None);
    assert_eq!(read(vec![good[0].clone(); 3000], chunk), None);
}

/// A fortress starts where its set puts it, with the parts of its chunk.
#[test]
fn a_fortress_starts() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join("datapack_entries.json"))
        .expect("run `cargo xtask vanilla`");
    let mut entries: serde_json::Value = serde_json::from_str(&text).unwrap();
    let set = serde_json::json!({
        "structures": [{"structure": "minecraft:fortress", "weight": 1}],
        "placement": {"type": "minecraft:random_spread",
            "salt": 0, "spacing": 1, "separation": 0},
    });
    entries["worldgen/structure_set"] = serde_json::json!({"test:fortress": set.to_string()});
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
    let terrain = Terrain::new(&registries, "nether", 7, 0, 256).unwrap();
    let source = serde_json::json!({"type": "minecraft:fixed",
        "biome": "minecraft:nether_wastes"});
    let source = BiomeSource::from_json(&registries, &source, &biomes).unwrap();
    let structures = Structures::load(&registries, &biomes).unwrap();
    let state = terrain.structures(structures, &source, [0, 0], NonZeroUsize::MIN);
    let found = terrain.structure_starts(&state, &source, [3, -4]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].pieces, fortress(7, [3, -4]));
    let first = found[0].pieces[0].kind.clone();
    assert_eq!(first, PieceKind::Fortress(FortressPart::BridgeCrossing));
}
