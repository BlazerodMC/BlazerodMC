use std::sync::Arc;

use blazerod_data::Block;

use super::*;
use crate::section::Section;

/// North and west of the origin: the positions are negative.
const POS: ChunkPos = ChunkPos { x: -3, z: -2 };

fn state(block: Block) -> BlockState {
    block.default_state()
}

fn kind(name: &str) -> &'static PoiKind {
    PoiKind::from_name(name).unwrap()
}

fn half_of_a_bed(part: &str) -> BlockState {
    state(Block::RED_BED).with_property("part", part).unwrap()
}

/// Two sections from `y = -16`, air but for `blocks`.
fn chunk(blocks: &[([i32; 3], BlockState)]) -> Chunk {
    let air = Arc::new(Section::from_layers(&[], 0, 1));
    let mut chunk = Chunk::new(POS, -16, vec![air.clone(), air]);
    for &([x, y, z], block) in blocks {
        chunk.set_block(x, y, z, block).unwrap();
    }
    chunk
}

/// A block of each corner of the chunk, below and above zero.
const BELL: [i32; 3] = [-48, -16, -32];
const BED: [i32; 3] = [-33, 15, -17];

fn village() -> Chunk {
    chunk(&[
        (BELL, state(Block::BELL)),
        (BED, half_of_a_bed("head")),
        ([-40, 3, -20], half_of_a_bed("foot")),
        ([-40, 4, -20], state(Block::STONE)),
    ])
}

fn record(name: &str, free_tickets: i32) -> PoiRecord {
    PoiRecord {
        kind: kind(name),
        free_tickets,
    }
}

fn all(pois: &ChunkPois) -> Vec<([i32; 3], PoiRecord)> {
    (-2..2).flat_map(|y| pois.section(POS, y)).collect()
}

#[test]
fn the_kinds_are_those_of_vanilla() {
    let of = |block: Block| PoiKind::of(state(block)).map(|kind| kind.name);
    assert_eq!(blazerod_data::POI_KINDS.len(), 21);
    assert_eq!(of(Block::COMPOSTER), Some("minecraft:farmer"));
    assert_eq!(
        of(Block::POWDER_SNOW_CAULDRON),
        Some("minecraft:leatherworker")
    );
    assert_eq!(of(Block::STONE), None);
    assert_eq!(of(Block::AIR), None);
    assert_eq!(PoiKind::of(half_of_a_bed("foot")), None);
    assert_eq!(
        PoiKind::of(half_of_a_bed("head")),
        Some(kind("minecraft:home"))
    );
    let bell = kind("minecraft:meeting");
    assert_eq!((bell.max_tickets, bell.valid_range), (32, 6));
    assert_eq!(kind("minecraft:home").max_tickets, 1);
    assert_eq!(kind("minecraft:lightning_rod").max_tickets, 0);
    assert_eq!(PoiKind::from_name("minecraft:nothing"), None);
}

#[test]
fn a_scan_finds_each_point_of_interest() {
    let pois = ChunkPois::scan(&village());
    assert_eq!(
        all(&pois),
        [
            (BELL, record("minecraft:meeting", 32)),
            (BED, record("minecraft:home", 1)),
        ]
    );
    assert_eq!(pois.get(BED), Some(record("minecraft:home", 1)));
    assert_eq!(pois.get([-40, 3, -20]), None);
    assert!(ChunkPois::scan(&chunk(&[])).is_empty());
}

#[test]
fn a_change_of_block_is_followed() {
    let mut pois = ChunkPois::default();
    let at = [-34, -1, -19];
    let (air, cauldron) = (state(Block::AIR), state(Block::CAULDRON));
    pois.block_changed(at, air, cauldron);
    assert_eq!(pois.get(at), Some(record("minecraft:leatherworker", 1)));

    // Claimed, then filled with water: the same kind keeps its entry and its tickets.
    let mut claimed = chunk(&[(at, cauldron)]);
    let root = file(&[("-1", true, vec![entry(at, "minecraft:leatherworker", None)])]);
    pois.restore(&claimed, &root);
    let water = state(Block::WATER_CAULDRON);
    claimed.set_block(at[0], at[1], at[2], water).unwrap();
    pois.block_changed(at, cauldron, water);
    assert_eq!(pois.get(at), Some(record("minecraft:leatherworker", 0)));

    pois.block_changed(at, water, state(Block::COMPOSTER));
    assert_eq!(pois.get(at), Some(record("minecraft:farmer", 1)));
    pois.block_changed(at, state(Block::COMPOSTER), air);
    assert!(pois.is_empty());
    // What was never there is not missed.
    pois.block_changed(at, state(Block::BELL), air);
    assert!(pois.is_empty());
}

fn section<'a>(root: &'a Compound, key: &str) -> Option<&'a Compound> {
    let Some(Tag::Compound(sections)) = root.get("Sections") else {
        return None;
    };
    match sections.get(key) {
        Some(Tag::Compound(section)) => Some(section),
        _ => None,
    }
}

fn entry(at: [i32; 3], name: &str, free: Option<i32>) -> Tag {
    let mut entry = Compound::new();
    entry.insert("pos", Tag::IntArray(at.to_vec()));
    entry.insert("type", Tag::String(name.into()));
    if let Some(free) = free {
        entry.insert("free_tickets", Tag::Int(free));
    }
    Tag::Compound(entry)
}

fn file(sections: &[(&str, bool, Vec<Tag>)]) -> Compound {
    let mut all = Compound::new();
    for (key, valid, records) in sections {
        let mut section = Compound::new();
        if *valid {
            section.insert("Valid", Tag::Byte(1));
        }
        section.insert("Records", Tag::List(records.clone()));
        all.insert(*key, Tag::Compound(section));
    }
    let mut root = Compound::new();
    root.insert("Sections", Tag::Compound(all));
    root.insert("DataVersion", Tag::Int(DATA_VERSION));
    root
}

#[test]
fn the_file_is_written_as_vanilla_writes_it_and_read_back() {
    let chunk = village();
    let mut pois = ChunkPois::scan(&chunk);
    let mut root = Compound::new();
    assert!(pois.write(&chunk, &mut root, true));
    let written = file(&[
        ("-1", true, vec![entry(BELL, "minecraft:meeting", Some(32))]),
        ("0", true, vec![entry(BED, "minecraft:home", Some(1))]),
    ]);
    assert_eq!(root, written);
    // Written again, nothing changes.
    assert!(!pois.write(&chunk, &mut root, true));

    // A bed which is taken has no field of tickets, and is read back as taken.
    let taken = file(&[("0", true, vec![entry(BED, "minecraft:home", None)])]);
    assert!(!pois.restore(&chunk, &taken));
    assert_eq!(pois.get(BED), Some(record("minecraft:home", 0)));
    let mut root = Compound::new();
    pois.write(&chunk, &mut root, false);
    assert_eq!(section(&root, "0").unwrap().get("Valid"), None);
    assert_eq!(
        section(&root, "0"),
        section(
            &file(&[("0", false, vec![entry(BED, "minecraft:home", None)])]),
            "0"
        )
    );
}

#[test]
fn a_valid_section_is_believed_and_another_read_again() {
    let chunk = village();
    let gone = [-41, 5, -21];
    let records = vec![
        entry(BED, "minecraft:farmer", Some(0)),
        entry(gone, "minecraft:farmer", Some(0)),
    ];

    let mut pois = ChunkPois::scan(&chunk);
    assert!(!pois.restore(&chunk, &file(&[("0", true, records.clone())])));
    assert_eq!(pois.get(BED), Some(record("minecraft:farmer", 0)));
    assert_eq!(pois.get(gone), Some(record("minecraft:farmer", 0)));
    // The section the file does not hold is what the blocks say.
    assert_eq!(pois.get(BELL), Some(record("minecraft:meeting", 32)));

    // Read again: the entry of a block which is still a point of interest stays as it was,
    // that of another goes.
    let mut pois = ChunkPois::scan(&chunk);
    assert!(pois.restore(&chunk, &file(&[("0", false, records)])));
    assert_eq!(pois.get(BED), Some(record("minecraft:farmer", 0)));
    assert_eq!(pois.get(gone), None);

    // A valid section without an entry empties ours.
    let mut pois = ChunkPois::scan(&chunk);
    assert!(!pois.restore(&chunk, &file(&[("-1", true, Vec::new())])));
    assert_eq!(pois.get(BELL), None);
}

#[test]
fn a_section_emptied_stays_in_the_file_without_records() {
    let chunk = village();
    let mut root = Compound::new();
    ChunkPois::scan(&chunk).write(&chunk, &mut root, true);
    assert!(ChunkPois::default().write(&chunk, &mut root, true));
    assert_eq!(
        root,
        file(&[("-1", true, Vec::new()), ("0", true, Vec::new())])
    );
    assert!(!ChunkPois::default().write(&chunk, &mut root, true));
    let mut nothing = Compound::new();
    assert!(!ChunkPois::default().write(&chunk, &mut nothing, true));
    assert_eq!(nothing, Compound::new());
}

#[test]
fn the_order_of_a_list_is_no_change() {
    let second = [-47, -16, -32];
    let chunk = chunk(&[(BELL, state(Block::BELL)), (second, state(Block::LOOM))]);
    let mut root = file(&[(
        "-1",
        true,
        vec![
            entry(second, "minecraft:shepherd", Some(1)),
            entry(BELL, "minecraft:meeting", Some(32)),
        ],
    )]);
    let before = root.clone();
    assert!(!ChunkPois::scan(&chunk).write(&chunk, &mut root, true));
    assert_eq!(root, before);
}

#[test]
fn what_a_file_holds_beside_the_chunk_is_neither_read_nor_lost() {
    let chunk = village();
    let outside = entry([0, 0, 0], "minecraft:farmer", Some(1));
    let hostile = [
        outside,
        entry([i32::MIN, i32::MAX, i32::MIN], "minecraft:farmer", Some(1)),
        // One past each side of the section.
        entry([-49, 0, -32], "minecraft:farmer", Some(1)),
        entry([-32, 0, -32], "minecraft:farmer", Some(1)),
        entry([-48, 16, -32], "minecraft:farmer", Some(1)),
        entry([-48, -1, -32], "minecraft:farmer", Some(1)),
        entry([-48, 0, -33], "minecraft:farmer", Some(1)),
        entry([-48, 0, -16], "minecraft:farmer", Some(1)),
        entry(BED, "minecraft:unheard_of", Some(1)),
        Tag::Int(3),
    ];
    for bad in hostile {
        let mut pois = ChunkPois::scan(&chunk);
        let root = file(&[("0", true, vec![bad.clone()])]);
        // A list which cannot be read whole is not believed.
        assert!(pois.restore(&chunk, &root), "{bad:?}");
        assert_eq!(all(&pois), all(&ChunkPois::scan(&chunk)), "{bad:?}");
    }

    let mut root = file(&[
        ("-2", false, vec![Tag::Int(1)]),
        ("1", true, Vec::new()),
        ("2147483647", false, Vec::new()),
    ]);
    root.insert("mod:data", Tag::Int(7));
    let mut pois = ChunkPois::scan(&chunk);
    assert!(!pois.restore(&chunk, &root));
    let before = root.clone();
    assert!(pois.write(&chunk, &mut root, true));
    for key in ["-2", "1", "2147483647"] {
        assert_eq!(section(&root, key), section(&before, key), "{key}");
    }
    assert_eq!(root.get("mod:data"), Some(&Tag::Int(7)));
}

#[test]
fn claims_are_taken_and_given_back_between_none_and_all() {
    let mut pois = ChunkPois::scan(&village());
    for _ in 0..32 {
        assert!(pois.take(BELL));
    }
    assert!(!pois.take(BELL));
    assert_eq!(pois.get(BELL), Some(record("minecraft:meeting", 0)));
    for _ in 0..32 {
        assert!(pois.release(BELL));
    }
    assert!(!pois.release(BELL));
    assert_eq!(pois.get(BELL), Some(record("minecraft:meeting", 32)));
    // Where there is nothing.
    assert!(!pois.take([-40, 4, -20]));
    assert!(!pois.release([-40, 4, -20]));
}

/// A chunk which is not loaded is read from its file as it is, `Valid` or not.
#[test]
fn the_records_of_a_file_are_read_whether_valid_or_not() {
    let root = file(&[
        ("-1", false, vec![entry(BELL, "minecraft:meeting", None)]),
        (
            "0",
            true,
            vec![entry(BED, "minecraft:home", Some(1)), Tag::Int(1)],
        ),
        ("1", true, Vec::new()),
    ]);
    let read: Vec<_> = stored(&root, POS, -1..2).collect();
    assert_eq!(
        read,
        [
            (BELL, record("minecraft:meeting", 0)),
            (BED, record("minecraft:home", 1)),
        ]
    );
    // Only the heights asked for.
    assert_eq!(stored(&root, POS, 0..2).count(), 1);
    assert_eq!(stored(&root, POS, -1..0).count(), 1);
    assert_eq!(stored(&Compound::new(), POS, -1..2).count(), 0);
}
