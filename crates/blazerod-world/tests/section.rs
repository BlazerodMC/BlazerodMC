use blazerod_data::{Block, BlockState};
use blazerod_world::section::{Biomes, Blocks, Container, NoiseBiomes, Section, index};

struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }
}

/// Random writes compared with an array, with network and palette read-back.
fn random_writes<const LEN: usize, const MIN: u8, const MAX: u8>(registry: u16, distinct: usize) {
    let mut random = Random(0x9E37_79B9 + distinct as u64);
    let values: Vec<u16> = (0..distinct)
        .map(|_| random.below(usize::from(registry)) as u16)
        .collect();
    let mut container = Container::<LEN, MIN, MAX>::new(values[0], registry);
    let mut expected = [values[0]; LEN];
    for step in 0..3 * LEN {
        let at = random.below(LEN);
        let value = values[random.below(distinct)];
        assert_eq!(container.set(at, value), expected[at]);
        expected[at] = value;
        if step % (LEN / 3 + 1) != 0 {
            continue;
        }
        let mut bytes = Vec::new();
        container.write(&mut bytes);
        let mut input = bytes.as_slice();
        let read = Container::<LEN, MIN, MAX>::read(&mut input, registry).unwrap();
        assert!(input.is_empty());
        let mut again = Vec::new();
        read.write(&mut again);
        assert_eq!(again, bytes);

        let (palette, indices) = container.to_palette();
        let rebuilt = Container::<LEN, MIN, MAX>::from_palette(&palette, &indices, registry);
        let rebuilt = rebuilt.unwrap();
        let (palette, words) = container.to_packed();
        let loaded = Container::<LEN, MIN, MAX>::from_packed(&palette, &words, registry).unwrap();
        for (at, &value) in expected.iter().enumerate() {
            assert_eq!(container.get(at), value);
            assert_eq!(read.get(at), value);
            assert_eq!(rebuilt.get(at), value);
            assert_eq!(loaded.get(at), value);
        }
        let mut counts = std::collections::BTreeMap::new();
        container.count(|value, n| *counts.entry(value).or_insert(0) += i32::from(n));
        expected
            .iter()
            .for_each(|value| *counts.entry(*value).or_insert(0) -= 1);
        assert!(counts.values().all(|&n| n == 0));
    }
}

#[test]
fn containers_keep_their_content_in_every_representation() {
    for distinct in [1, 2, 3, 16, 17, 33, 200, 257, 2000] {
        random_writes::<4096, 4, 8>(BlockState::COUNT, distinct);
    }
    for distinct in [1, 2, 3, 5, 9, 17, 65] {
        random_writes::<4096, 1, 8>(66, distinct);
        random_writes::<64, 1, 3>(66, distinct);
    }
    random_writes::<4096, 1, 8>(300, 299);
}

#[test]
fn counters_follow_writes() {
    let states: Vec<BlockState> = [
        "air",
        "cave_air",
        "void_air",
        "stone",
        "water",
        "lava",
        "wheat",
        "oak_leaves",
        "seagrass",
    ]
    .map(|name| {
        Block::from_name(&format!("minecraft:{name}"))
            .unwrap()
            .default_state()
    })
    .to_vec();
    let mut random = Random(42);
    let mut section = Section::new(0, 66);
    for _ in 0..20_000 {
        let (x, y, z) = (random.below(16), random.below(16), random.below(16));
        section.set_block(x, y, z, states[random.below(states.len())]);
    }
    let recalculated = Section::from_parts(section.blocks().clone(), section.biomes().clone());
    assert_eq!(section.counts(), recalculated.counts());
}

#[test]
fn air_section_bytes() {
    let mut bytes = Vec::new();
    Section::new(40, 66).write(&mut bytes);
    // Counters, uniform blocks (air), uniform biomes.
    assert_eq!(bytes, [0, 0, 0, 0, 0, 0, 0, 40]);
    assert_eq!(index(1, 2, 3), 2 * 256 + 3 * 16 + 1);
}

#[test]
fn hostile_input_is_rejected() {
    let blocks = |bytes: &[u8]| {
        let error = Blocks::read(&mut { bytes }, BlockState::COUNT).unwrap_err();
        error.to_string().replace("corrupt data: section: ", "")
    };
    let value = "value outside the registry";
    assert_eq!(blocks(&[]), "truncated");
    assert_eq!(blocks(&[0, 0xff, 0xff, 0x7f]), value);
    assert_eq!(
        blocks(&[0, 0xff, 0xff, 0xff, 0xff, 0xff]),
        "VarInt too long"
    );
    assert_eq!(blocks(&[4, 0]), "impossible palette size");
    // Huge announced length: nothing is allocated based on it.
    assert_eq!(
        blocks(&[8, 0xff, 0xff, 0xff, 0xff, 0x07]),
        "impossible palette size"
    );
    assert_eq!(blocks(&[4, 17]), "impossible palette size");
    let mut index_out_of_palette = vec![4, 1, 0];
    index_out_of_palette.extend([0xff; 2048]);
    assert_eq!(blocks(&index_out_of_palette), "index outside the palette");
    let mut value_out_of_registry = vec![16];
    value_out_of_registry.extend([0xff; 8192]);
    assert_eq!(blocks(&value_out_of_registry), value);
    // Exactly at the limits: the registry size, then 65,536 which would be 0 as `u16`.
    let count = BlockState::COUNT;
    let [low, high] = [count as u8 | 0x80, (count >> 7) as u8 | 0x80];
    assert_eq!(blocks(&[0, low, high, (count >> 14) as u8]), value);
    assert_eq!(blocks(&[0, 0x80, 0x80, 0x04]), value);
    let mut index_at_palette_size = vec![4, 2, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2];
    index_at_palette_size.resize(4 + 2048, 0);
    assert_eq!(blocks(&index_at_palette_size), "index outside the palette");
    let mut value_at_registry_size = vec![16, 0, 0, 0, 0, 0, 0];
    value_at_registry_size.extend(count.to_be_bytes());
    value_at_registry_size.resize(1 + 8192, 0);
    assert_eq!(blocks(&value_at_registry_size), value);
    // A registry of 8 biomes never reaches the direct form.
    let error = NoiseBiomes::read(&mut [4].as_slice(), 8).unwrap_err();
    assert!(error.to_string().ends_with("impossible entry width"));
    assert!(Biomes::from_palette(&[], &[0; 4096], 66).is_none());
    assert!(Biomes::from_palette(&[66], &[0; 4096], 66).is_none());
    assert!(Biomes::from_palette(&[1], &[1; 4096], 66).is_none());
}

#[test]
fn random_and_truncated_bytes_never_panic() {
    let mut random = Random(7);
    let mut section = Section::new(3, 66);
    for at in 0..300 {
        let state = BlockState::from_id(at).unwrap();
        section.set_block(usize::from(at) % 16, usize::from(at) / 256, 5, state);
    }
    let mut bytes = Vec::new();
    section.write(&mut bytes);
    for len in (0..bytes.len()).step_by(7) {
        assert!(Section::read(&mut &bytes[..len], 66).is_err());
    }
    for _ in 0..3000 {
        let mut copy = bytes.clone();
        for _ in 0..4 {
            let at = random.below(copy.len());
            copy[at] = random.below(256) as u8;
        }
        let _ = Section::read(&mut copy.as_slice(), 66);
        let noise: Vec<u8> = (0..random.below(64))
            .map(|_| random.below(256) as u8)
            .collect();
        let _ = Section::read(&mut noise.as_slice(), 66);
    }
}

#[test]
#[should_panic(expected = "block registry")]
fn a_section_rejects_a_smaller_block_registry() {
    let _ = Section::from_parts(Blocks::new(0, 2), Biomes::new(0, 1));
}
