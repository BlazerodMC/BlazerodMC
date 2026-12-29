//! Bytes and rejections of `level_chunk_with_light` and `light_update`.

use std::borrow::Cow;

use blazerod_data::BlockEntityType;
use blazerod_data::packets::play::clientbound::{LEVEL_CHUNK_WITH_LIGHT, LIGHT_UPDATE};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::{
    BlockEntityInfo, ChunkData, Clientbound, LevelChunkWithLight, LightArray, LightData,
    LightUpdate, MAX_CHUNK_DATA,
};
use blazerod_protocol::{Encode, Error};

fn encoded(packet: &impl Encode) -> Vec<u8> {
    let mut out = Vec::new();
    packet.encode(&mut out).unwrap();
    out
}

fn chunk<'a>(sections: &'a [u8], words: &'a [u64]) -> LevelChunkWithLight<'a> {
    LevelChunkWithLight {
        x: 1,
        z: -1,
        chunk: ChunkData {
            heightmaps: vec![(4, Cow::Borrowed(words))],
            sections,
            block_entities: Cow::Owned(vec![BlockEntityInfo {
                packed_xz: 0x2f,
                y: -3,
                kind: BlockEntityType::CHEST,
                tag: Some(Tag::Compound(Compound::default())),
            }]),
        },
        light: LightData::from_sections(
            [Some(LightArray::Uniform(0)), Some(LightArray::Uniform(15))],
            [None, Some(LightArray::Uniform(0))],
        ),
    }
}

#[test]
fn chunk_packet_bytes_and_decoding() {
    // A section length on 2 bytes, placed afterwards.
    let sections = [7; 200];
    let packet = chunk(&sections, &[2]);
    let bytes = encoded(&Clientbound::LevelChunkWithLight(packet.clone()));
    let mut expected = vec![LEVEL_CHUNK_WITH_LIGHT as u8, 0, 0, 0, 1, 255, 255, 255, 255];
    expected.extend([1, 4, 1, 0, 0, 0, 0, 0, 0, 0, 2]);
    expected.extend([0xc8, 1]);
    expected.extend(sections);
    expected.extend([1, 0x2f, 255, 253, 1, 10, 0]);
    // Sky, block, empty sky, empty block masks; then the arrays.
    expected.extend([1, 2, 0, 1, 1, 1, 2, 1, 0x80, 0x10]);
    expected.extend([255; 2048]);
    expected.push(0);
    assert_eq!(bytes, expected);
    let Ok(Clientbound::LevelChunkWithLight(decoded)) = Clientbound::decode(&bytes) else {
        panic!("not decoded");
    };
    assert_eq!(decoded.chunk, packet.chunk);
    assert_eq!(decoded.light.sky, [LightArray::Bytes(&[255; 2048])]);
    assert_eq!(encoded(&Clientbound::LevelChunkWithLight(decoded)), bytes);
    // Truncated anywhere: rejected, without panic.
    for end in 0..bytes.len() {
        assert!(Clientbound::decode(&bytes[..end]).is_err(), "{end}");
    }
}

#[test]
fn light_update_uses_var_int_coordinates() {
    let data = [0x21; 2048];
    let light = LightData::from_sections([None; 0], [None, Some(LightArray::Bytes(&data))]);
    let packet = Clientbound::LightUpdate(LightUpdate { x: -1, z: 3, light });
    let bytes = encoded(&packet);
    let mut expected = vec![LIGHT_UPDATE as u8, 255, 255, 255, 255, 15, 3];
    expected.extend([0, 1, 2, 0, 0, 0, 1, 0x80, 0x10]);
    expected.extend(data);
    assert_eq!(bytes, expected);
    assert_eq!(Clientbound::decode(&bytes), Ok(packet));
}

#[test]
fn vanilla_limits() {
    let big = vec![0; MAX_CHUNK_DATA + 1];
    assert_eq!(
        chunk(&big, &[]).encode(&mut Vec::new()),
        Err(Error::TooLong {
            len: MAX_CHUNK_DATA + 1,
            max: MAX_CHUNK_DATA
        })
    );
    // `light_update` without a mask, with a sky array of 2,049 bytes.
    let mut long = vec![LIGHT_UPDATE as u8, 0, 0, 0, 0, 0, 0, 1, 0x81, 0x10];
    long.extend([0; 2049]);
    long.push(0);
    let too_long = Error::TooLong {
        len: 2049,
        max: 2048,
    };
    assert_eq!(Clientbound::decode(&long), Err(too_long));
    // Negative number of arrays.
    let negative = [LIGHT_UPDATE as u8, 0, 0, 0, 0, 0, 0, 255, 255, 255, 255, 15];
    assert_eq!(
        Clientbound::decode(&negative),
        Err(Error::NegativeLength(-1))
    );
    // Block entity: unknown type, then NBT that is not a compound.
    let head = [
        LEVEL_CHUNK_WITH_LIGHT as u8,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        1,
        0,
        0,
        0,
    ];
    let unknown = [&head[..], &[127]].concat();
    assert_eq!(
        Clientbound::decode(&unknown),
        Err(Error::UnknownRegistryId(127))
    );
    let byte_tag = [&head[..], &[1, 1, 5]].concat();
    assert_eq!(
        Clientbound::decode(&byte_tag),
        Err(Error::Nbt(blazerod_nbt::Error::NotCompound))
    );
}

#[test]
fn bounds_hold_in_both_directions() {
    // Sections: 2 MiB accepted, one byte more rejected on decoding too.
    let max = vec![0; MAX_CHUNK_DATA];
    let bytes = encoded(&Clientbound::LevelChunkWithLight(chunk(&max, &[])));
    assert!(Clientbound::decode(&bytes).is_ok());
    let mut long = vec![LEVEL_CHUNK_WITH_LIGHT as u8, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    long.extend([0x81, 0x80, 0x80, 0x01]);
    long.extend(vec![0; MAX_CHUNK_DATA + 1]);
    let too_long = Error::TooLong {
        len: MAX_CHUNK_DATA + 1,
        max: MAX_CHUNK_DATA,
    };
    assert_eq!(Clientbound::decode(&long), Err(too_long));

    // Light array on encoding.
    let encode = |len: usize| {
        let data = vec![0; len];
        let light = LightData::from_sections([Some(LightArray::Bytes(&data))], [None; 0]);
        LightUpdate { x: 0, z: 0, light }.encode(&mut Vec::new())
    };
    assert_eq!(encode(2048), Ok(()));
    let too_long = Error::TooLong {
        len: 2049,
        max: 2048,
    };
    assert_eq!(encode(2049), Err(too_long));
}

#[test]
fn block_entity_nbt_is_a_bounded_compound() {
    let entity = |tag| BlockEntityInfo {
        packed_xz: 0,
        y: 0,
        kind: BlockEntityType::CHEST,
        tag: Some(tag),
    };
    let not_compound = Error::Nbt(blazerod_nbt::Error::NotCompound);
    assert_eq!(
        entity(Tag::Byte(1)).encode(&mut Vec::new()),
        Err(not_compound)
    );
    // `{a: [B; n]}` counts 138 + n bytes (`NbtAccounter`), for a quota of 2 MiB.
    let decode = |len: usize| {
        let mut compound = Compound::default();
        compound.insert("a", Tag::ByteArray(vec![0; len]));
        let mut chunk = chunk(&[], &[]);
        chunk.chunk.block_entities = Cow::Owned(vec![entity(Tag::Compound(compound))]);
        let bytes = encoded(&Clientbound::LevelChunkWithLight(chunk));
        Clientbound::decode(&bytes).map(drop)
    };
    let fits = 2 * 1024 * 1024 - 138;
    assert_eq!(decode(fits), Ok(()));
    let too_big = Error::Nbt(blazerod_nbt::Error::TooBig);
    assert_eq!(decode(fits + 1), Err(too_big));
}

#[test]
fn a_negative_heightmap_count_is_zero() {
    let mut bytes = vec![LEVEL_CHUNK_WITH_LIGHT as u8, 0, 0, 0, 0, 0, 0, 0, 0];
    bytes.extend([255, 255, 255, 255, 15]);
    // No sections, no block entity, no light.
    bytes.extend([0; 8]);
    let Ok(Clientbound::LevelChunkWithLight(packet)) = Clientbound::decode(&bytes) else {
        panic!("not decoded");
    };
    assert!(packet.chunk.heightmaps.is_empty());
}
