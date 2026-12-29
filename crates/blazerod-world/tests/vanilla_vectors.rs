//! Bytes and counters produced by the vanilla 26.4.1 classes (`PalettedContainer.write` and `pack`,
//! `LevelChunkSection.write`) for the same writes. The large outputs are summarized by their
//! length, their start and their FNV-1a sum.

use blazerod_data::{Block, BlockState};
use blazerod_world::Error;
use blazerod_world::section::{Biomes, Blocks, Container, Counts, NoiseBiomes, Section};

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

#[track_caller]
fn assert_bytes(bytes: &[u8], start: &[u8], len: usize, sum: u64) {
    assert_eq!((&bytes[..start.len()], bytes.len()), (start, len));
    assert_eq!(fnv(bytes), sum);
}

/// The bytes are vanilla's, and reading them yields the same content.
#[track_caller]
fn assert_network<const LEN: usize, const MIN: u8, const MAX: u8>(
    container: &Container<LEN, MIN, MAX>,
    registry: u16,
    start: &[u8],
    len: usize,
    sum: u64,
) {
    let mut bytes = Vec::new();
    container.write(&mut bytes);
    assert_bytes(&bytes, start, len, sum);
    let read = Container::<LEN, MIN, MAX>::read(&mut bytes.as_slice(), registry).unwrap();
    for index in 0..LEN {
        assert_eq!(read.get(index), container.get(index), "entry {index}");
    }
}

/// `to_packed` yields `pack()`, and rereading it gives the network bytes of `unpack()`.
#[track_caller]
fn assert_saved<const LEN: usize, const MIN: u8, const MAX: u8>(
    container: &Container<LEN, MIN, MAX>,
    registry: u16,
    palette_start: &[u16],
    (words, words_sum): (usize, u64),
    (start, len, sum): (&[u8], usize, u64),
) {
    let (palette, packed) = container.to_packed();
    assert_eq!(&palette[..palette_start.len()], palette_start);
    let bytes: Vec<u8> = packed.iter().flat_map(|w| w.to_be_bytes()).collect();
    assert_eq!((packed.len(), fnv(&bytes)), (words, words_sum));
    let loaded = Container::<LEN, MIN, MAX>::from_packed(&palette, &packed, registry).unwrap();
    assert_network(&loaded, registry, start, len, sum);
}

fn blocks(writes: impl IntoIterator<Item = (usize, u16)>) -> Blocks {
    let mut blocks = Blocks::new(0, BlockState::COUNT);
    for (index, value) in writes {
        blocks.set(index, value);
    }
    blocks
}

#[test]
fn linear_palette() {
    let one = blocks([(0, 1)]);
    let mut expected = vec![4, 2, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1];
    expected.resize(2052, 0);
    assert_network(
        &one,
        BlockState::COUNT,
        &expected,
        2052,
        0xcb35_b85c_3af4_5bfb,
    );
}

/// The palette keeps the write order, the saved form that of appearance.
#[test]
fn palette_order() {
    let order = blocks([(5, 9), (1, 2)]);
    let start = [4, 3, 0, 9, 2, 0, 0, 0, 0, 0, 0x10, 0, 0x20, 0];
    assert_network(
        &order,
        BlockState::COUNT,
        &start,
        2053,
        0x8c68_4b44_486d_18cb,
    );
    let loaded = [4, 3, 0, 2, 9, 0, 0, 0, 0, 0, 0x20, 0, 0x10, 0];
    assert_saved(
        &order,
        BlockState::COUNT,
        &[0, 2, 9],
        (256, 0x90da_712e_922b_41b5),
        (&loaded, 2053, 0x7a0b_7b35_0d34_011d),
    );
}

/// Widening to 5 bits removes the dead entry; saving goes back to 4 bits.
#[test]
fn widening_drops_dead_entries() {
    let writes = (1..=15).map(|i| (200 - usize::from(i), i));
    let widened = blocks(writes.chain([(197, 0), (1000, 20)]));
    let start = [5, 16, 0, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 2, 1, 20];
    assert_network(
        &widened,
        BlockState::COUNT,
        &start,
        2754,
        0x271f_7933_912b_f40d,
    );
    let loaded = [4, 16, 0, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 2, 1, 20];
    assert_saved(
        &widened,
        BlockState::COUNT,
        &[0, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 2, 1, 20],
        (256, 0x5408_9cfe_fd83_3627),
        (&loaded, 2066, 0xe743_342b_be5c_db0c),
    );
}

#[test]
fn hashed_palette() {
    let hashed = blocks((0..4096).map(|i| (i, (i * 7 % 200) as u16)));
    let start = [8, 0xc8, 1, 0, 7, 14, 21, 28];
    let sum = 0x68de_48be_f5b9_336c;
    assert_network(&hashed, BlockState::COUNT, &start, 4371, sum);
    assert_saved(
        &hashed,
        BlockState::COUNT,
        &[0, 7, 14, 21],
        (512, 0xb2c4_d683_f34f_7da5),
        (&start, 4371, sum),
    );
}

#[test]
fn direct_values() {
    let direct = blocks((0..4096).map(|i| (i, (i * 13 % 3000) as u16)));
    let start = [16, 0, 0x27, 0, 0x1a, 0, 0x0d, 0, 0, 0, 0x5b, 0, 0x4e];
    let sum = 0x2478_0d0f_655e_7c8a;
    assert_network(&direct, BlockState::COUNT, &start, 8193, sum);
    // On disk, 3000 palette entries fit in 12 bits.
    assert_saved(
        &direct,
        BlockState::COUNT,
        &[0, 13, 26, 39],
        (820, 0xc152_b6c9_06c2_54aa),
        (&start, 8193, sum),
    );
}

#[test]
fn biomes() {
    let mut one_bit = Biomes::new(0, 66);
    one_bit.set(1, 5);
    let start = [1, 2, 0, 5, 0, 0, 0, 0, 0, 0, 0, 2];
    assert_network(&one_bit, 66, &start, 516, 0xc322_b803_22da_74fb);

    let mut direct = Biomes::new(0, 300);
    for i in 0..4096 {
        direct.set(i, (i % 300) as u16);
    }
    let start = [9, 1, 0x80, 0xa0, 0x40, 0x18, 8, 2, 0];
    let sum = 0xc7b2_ef2d_aa20_d48d;
    assert_network(&direct, 300, &start, 4689, sum);
    assert_saved(
        &direct,
        300,
        &[0, 1, 2, 3],
        (586, 0x82d2_0065_4a4e_0928),
        (&start, 4689, sum),
    );
}

#[test]
fn from_palette_takes_vanilla_widths() {
    let two = std::array::from_fn(|i| (i % 2) as u16);
    let two = Blocks::from_palette(&[0, 1], &two, BlockState::COUNT).unwrap();
    let start = [4, 2, 0, 1, 0x10, 0x10, 0x10];
    assert_network(&two, BlockState::COUNT, &start, 2052, 0x5c32_6ea1_8ee7_22a8);

    let palette: Vec<u16> = (1..=256).collect();
    let indices = std::array::from_fn(|i| (i % 256) as u16);
    let full = Blocks::from_palette(&palette, &indices, BlockState::COUNT).unwrap();
    let start = [8, 0x80, 2, 1, 2, 3, 4];
    assert_network(
        &full,
        BlockState::COUNT,
        &start,
        4484,
        0xcd0c_6316_33e0_9eb5,
    );

    let palette: Vec<u16> = (10..18).collect();
    let indices = std::array::from_fn(|i| (i % 8) as u16);
    let noise = NoiseBiomes::from_palette(&palette, &indices, 66).unwrap();
    let start = [3, 8, 10, 11, 12, 13, 14, 15, 16, 17, 0x46, 0x88];
    assert_network(&noise, 66, &start, 42, 0x7f7f_7132_1189_8874);
}

/// Vanilla does not write fewer than 4 bits for blocks, but reads 1 to 3 bits as 4.
#[test]
fn a_width_below_the_minimum_is_read_as_the_minimum() {
    let mut bytes = vec![0; 4 + 2048];
    bytes[..2].copy_from_slice(&[2, 2]);
    bytes[3] = 1;
    bytes[11] = 0x10;
    let read = Blocks::read(&mut bytes.as_slice(), BlockState::COUNT).unwrap();
    assert_eq!((read.get(0), read.get(1)), (0, 1));
}

#[test]
fn from_packed_rejects_invalid_data() {
    let load = |palette: &[u16], words: &[u64]| Blocks::from_packed(palette, words, 100);
    let corrupt = |result| matches!(result, Err(Error::Corrupt(_)));
    assert!(load(&[0, 1], &[0; 256]).is_ok());
    assert!(corrupt(load(&[], &[])));
    assert!(corrupt(load(&[0, 1], &[0; 255])));
    assert!(corrupt(load(&[0, 100], &[0; 256])));
    assert!(corrupt(load(&[0, 1], &[2; 256])));
    // More entries than the registry: vanilla would read the duplicates, nothing is corrupted.
    assert!(load(&[0; 100], &[0; 456]).is_ok());
    assert!(matches!(
        load(&[0; 101], &[0; 456]),
        Err(Error::Unsupported(_))
    ));
    for len in [32_769, 40_000, 70_000] {
        assert!(matches!(
            Biomes::from_packed(&vec![0; len], &[], 66),
            Err(Error::Unsupported(_))
        ));
    }
}

/// Beyond 32,768 entries, the indices have 16 bits.
#[test]
fn from_packed_reads_sixteen_bit_indices() {
    let palette: Vec<u16> = (1..=32_769).collect();
    let mut words = [0; 1024];
    words[0] = 32_768 | 1 << 16 | 2 << 32 | 3 << 48;
    let loaded = Blocks::from_packed(&palette, &words, BlockState::COUNT).unwrap();
    let first: Vec<u16> = (0..5).map(|index| loaded.get(index)).collect();
    assert_eq!(first, [32_769, 2, 3, 4, 1]);
    words[0] = 32_769;
    assert!(matches!(
        Blocks::from_packed(&palette, &words, BlockState::COUNT),
        Err(Error::Corrupt(_))
    ));
}

fn state(name: &str) -> BlockState {
    Block::from_name(&format!("minecraft:{name}"))
        .unwrap()
        .default_state()
}

/// Vanilla's counters: non-empty, fluids, randomly ticking blocks and fluids.
#[test]
fn counters_and_section_bytes() {
    let slab = state("oak_slab")
        .with_property("waterlogged", "true")
        .unwrap();
    let table = [
        (state("stone"), [1, 0, 0, 0]),
        (state("water"), [1, 1, 0, 0]),
        (state("lava"), [1, 1, 1, 1]),
        (slab, [1, 1, 0, 0]),
        (state("wheat"), [1, 0, 1, 0]),
        (state("cave_air"), [0, 0, 0, 0]),
    ];
    let counts = |[non_empty, fluids, ticking_blocks, ticking_fluids]: [u16; 4]| Counts {
        non_empty,
        fluids,
        ticking_blocks,
        ticking_fluids,
    };
    let mut mix = Section::new(40, 66);
    for (z, &(state, expected)) in table.iter().enumerate() {
        let mut alone = Section::new(40, 66);
        alone.set_block(0, 0, 0, state);
        assert_eq!(alone.counts(), counts(expected), "{state:?}");
        for x in 0..=z {
            mix.set_block(x, 0, z, state);
        }
    }
    assert_eq!(mix.counts(), counts([15, 9, 8, 3]));
    let mut bytes = Vec::new();
    mix.write(&mut bytes);
    assert_bytes(&bytes, &[0, 15, 0, 9, 4, 7], 2067, 0xdb5f_e75b_00b1_cd56);
    let read = Section::read(&mut bytes.as_slice(), 66).unwrap();
    assert_eq!(read.counts(), mix.counts());
}
