//! From the flat world to the packet: the bytes compared with vanilla 26.4.1 outside the
//! repository, reread here field by field.

use blazerod_data::Block;
use blazerod_game::chunk_packet::{encode_level_chunk, encode_light_update};
use blazerod_protocol::play::{Clientbound, LightArray};
use blazerod_world::ChunkPos;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::light::{ChunkLight, SectionLight};
use blazerod_world::section::Section;

#[test]
fn default_flat_chunk() {
    let generator = FlatSettings::default_with(40).generator(-64, 384, 66);
    let chunk = generator.generate(ChunkPos { x: 3, z: -7 });
    let light = generator.light(true);
    let mut bytes = Vec::new();
    encode_level_chunk(&chunk, &light, None, &mut bytes).unwrap();
    let Ok(Clientbound::LevelChunkWithLight(packet)) = Clientbound::decode(&bytes) else {
        panic!("not decoded");
    };
    assert_eq!((packet.x, packet.z), (3, -7));
    let kinds: Vec<i32> = packet.chunk.heightmaps.iter().map(|m| m.0).collect();
    assert_eq!(kinds, [1, 4, 5]);
    assert!(packet.chunk.heightmaps.iter().all(|m| m.1.len() == 37));
    let mut input = packet.chunk.sections;
    for section in chunk.sections() {
        let read = Section::read(&mut input, 66).unwrap();
        assert_eq!(read.counts().non_empty, section.counts().non_empty);
    }
    assert!(input.is_empty() && packet.chunk.block_entities.is_empty());
    let masks = &packet.light;
    assert_eq!(masks.sky_mask, [0b110]);
    assert_eq!(masks.empty_sky_mask, [0b001]);
    assert!(masks.block_mask.is_empty() && masks.block.is_empty());
    assert_eq!(masks.empty_block_mask, [0b111]);
    let [LightArray::Bytes(ground), LightArray::Bytes(above)] = masks.sky[..] else {
        panic!("{:?}", masks.sky);
    };
    assert!(ground[..512].iter().all(|&b| b == 0) && ground[512..].iter().all(|&b| b == 255));
    assert!(above.iter().all(|&b| b == 255));

    let mut update = Vec::new();
    encode_light_update(chunk.pos(), &light, None, None, &mut update).unwrap();
    let Ok(Clientbound::LightUpdate(update)) = Clientbound::decode(&update) else {
        panic!("not decoded");
    };
    assert_eq!((update.x, update.z), (3, -7));
    assert_eq!(update.light, packet.light);
}

/// Values of the vanilla constructor on the same world.
#[test]
fn each_heightmap_carries_its_own_values() {
    let layers = [Block::STONE, Block::OAK_LEAVES, Block::SHORT_GRASS];
    let settings = FlatSettings {
        layers: layers.map(|block| Layer { height: 1, block }).into(),
        biome: 40,
    };
    let generator = settings.generator(-64, 384, 66);
    let chunk = generator.generate(ChunkPos { x: 0, z: 0 });
    let mut bytes = Vec::new();
    encode_level_chunk(&chunk, &generator.light(true), None, &mut bytes).unwrap();
    let Ok(Clientbound::LevelChunkWithLight(packet)) = Clientbound::decode(&bytes) else {
        panic!("not decoded");
    };
    let maps = packet.chunk.heightmaps.iter();
    // 9 bits per column, the same everywhere.
    let heights: Vec<(i32, u64)> = maps
        .map(|(kind, words)| (*kind, words[0] & 0x1ff))
        .collect();
    assert_eq!(heights, [(1, 3), (4, 2), (5, 1)]);
    for (_, words) in &packet.chunk.heightmaps {
        let height = words[0] & 0x1ff;
        let columns = (0..256).map(|i| words[i / 7] >> (i % 7 * 9) & 0x1ff);
        assert!(columns.into_iter().all(|value| value == height));
    }
}

#[test]
fn light_update_keeps_only_the_masked_sections() {
    let generator = FlatSettings::default_with(40).generator(-64, 384, 66);
    let light = generator.light(true);
    let mut bytes = Vec::new();
    let pos = ChunkPos { x: 0, z: 0 };
    // Sky: sections 0 and 2. Block: none.
    encode_light_update(pos, &light, Some(&[0b101]), Some(&[]), &mut bytes).unwrap();
    let Ok(Clientbound::LightUpdate(update)) = Clientbound::decode(&bytes) else {
        panic!("not decoded");
    };
    let data = update.light;
    assert_eq!((data.sky_mask, data.empty_sky_mask), (vec![4], vec![1]));
    assert_eq!(data.sky, [LightArray::Bytes(&[255; 2048])]);
    assert!(data.block_mask.is_empty() && data.empty_block_mask.is_empty());

    // Section 9 is in the second byte of the mask.
    let light = ChunkLight {
        sky: vec![SectionLight::Uniform(15); 26].into(),
        block: vec![SectionLight::Absent; 26].into(),
    };
    let mut bytes = Vec::new();
    encode_light_update(pos, &light, Some(&[0, 0b10]), None, &mut bytes).unwrap();
    let Ok(Clientbound::LightUpdate(update)) = Clientbound::decode(&bytes) else {
        panic!("not decoded");
    };
    assert_eq!(update.light.sky_mask, [0, 0b10]);
}

#[test]
fn light_waiting_for_its_section_is_sent() {
    let mut light = ChunkLight::absent(24);
    light.sky[1] = SectionLight::Waiting([0x21; 2048].into());
    light.block[2] = SectionLight::Waiting([0x43; 2048].into());
    let mut bytes = Vec::new();
    encode_light_update(ChunkPos { x: 0, z: 0 }, &light, None, None, &mut bytes).unwrap();
    let Ok(Clientbound::LightUpdate(update)) = Clientbound::decode(&bytes) else {
        panic!("not decoded");
    };
    let data = update.light;
    assert_eq!((data.sky_mask, data.block_mask), (vec![2], vec![4]));
    assert_eq!(data.sky, [LightArray::Bytes(&[0x21; 2048])]);
    assert_eq!(data.block, [LightArray::Bytes(&[0x43; 2048])]);
}
