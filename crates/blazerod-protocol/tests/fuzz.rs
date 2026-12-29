//! Deterministic fuzzing: no input must cause a panic.

use blazerod_data::packets::play::clientbound::{LEVEL_CHUNK_WITH_LIGHT, LIGHT_UPDATE};
use blazerod_protocol::*;

/// A packet number, on two bytes from 128.
fn packet_id(id: usize) -> Vec<u8> {
    let mut body = Vec::new();
    VarInt(id as i32).encode(&mut body).unwrap();
    body
}

/// xorshift64*: reproducible sequence without dependencies.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// Bytes biased toward continuation bits, UTF-8 and small lengths.
    fn bytes(&mut self, max: usize) -> Vec<u8> {
        const EDGES: [u8; 10] = [0, 1, 0x7f, 0x80, 0xff, 0xed, 0xa0, 0xf0, b':', b'a'];
        (0..self.below(max))
            .map(|_| match self.below(3) {
                0 => EDGES[self.below(EDGES.len())],
                1 => self.below(8) as u8,
                _ => self.next() as u8,
            })
            .collect()
    }
}

fn try_decode<'a, T: Decode<'a>>(bytes: &'a [u8]) {
    let _ = T::decode(&mut Reader::new(bytes));
}

#[test]
fn decoders_never_panic() {
    let mut rng = Rng(0x0123_4567_89ab_cdef);
    for _ in 0..100_000 {
        let data = rng.bytes(48);
        try_decode::<VarInt>(&data);
        try_decode::<VarLong>(&data);
        try_decode::<McString>(&data);
        try_decode::<McString<4>>(&data);
        try_decode::<Identifier>(&data);
        try_decode::<BlockPos>(&data);
        try_decode::<Uuid>(&data);
        try_decode::<f64>(&data);
        try_decode::<ByteArray<16>>(&data);
        try_decode::<Rest<16>>(&data);
        try_decode::<List<McString<8>>>(&data);
        try_decode::<List<List<Option<u64>>>>(&data);
        let _ = handshake::Serverbound::decode(&data);
        let _ = status::Serverbound::decode(&data);
        let _ = status::Clientbound::decode(&data);
        // `level_chunk_with_light` and `light_update`, ID then arbitrary bytes.
        for id in [LEVEL_CHUNK_WITH_LIGHT, LIGHT_UPDATE] {
            let _ = play::Clientbound::decode(&[&[id as u8], &data[..]].concat());
        }
        // Each ID of the login state, followed by arbitrary bytes.
        let mut body = vec![rng.below(8) as u8];
        body.extend_from_slice(&data);
        let _ = login::Serverbound::decode(&body);
        let _ = login::Clientbound::decode(&body);
        try_decode::<profile::GameProfile>(&data);
        let _ = legacy::LegacyPing::parse(&data);
        // Valid prefixes, to reach the fields.
        let mut prefixed = vec![0xfe, 1, 0xfa];
        prefixed.extend_from_slice(&data);
        let _ = legacy::LegacyPing::parse(&prefixed);
    }
}

/// Arbitrary bytes as the body of a compressed frame, on the same decoder.
#[test]
fn compressed_bodies_never_panic() {
    let mut rng = Rng(7);
    let mut encoder = FrameEncoder::default();
    let mut decoder = FrameDecoder::default();
    for _ in 0..50_000 {
        let body = rng.bytes(48);
        let mut wire = Vec::new();
        if encoder.encode(&body, None, &mut wire).is_ok() {
            decoder.push(&wire);
            let _ = decoder.next_packet(Some(rng.below(8)));
        }
    }
}

#[test]
fn frames_never_panic() {
    let mut rng = Rng(42);
    let mut valid = Vec::new();
    FrameEncoder::default()
        .encode(&[7; 300], Some(64), &mut valid)
        .unwrap();
    for _ in 0..20_000 {
        // Valid compressed frame with a few bytes modified.
        let mut data = valid.clone();
        for _ in 0..=rng.below(3) {
            let i = rng.below(data.len());
            data[i] = rng.next() as u8;
        }
        data.extend(rng.bytes(16));
        let mut decoder = FrameDecoder::default();
        for chunk in data.chunks(1 + rng.below(9)) {
            decoder.push(chunk);
            while let Ok(Some(packet)) = decoder.next_packet(Some(64)) {
                assert!(packet.len() <= MAX_UNCOMPRESSED_LENGTH);
            }
        }
    }
}

#[test]
fn common_decoders_never_panic() {
    use common::{clientbound as out, serverbound as sb};
    let mut rng = Rng(0x0304);
    for _ in 0..100_000 {
        let data = rng.bytes(64);
        try_decode::<sb::ClientInformation>(&data);
        try_decode::<sb::CustomPayload>(&data);
        try_decode::<sb::CustomClickAction>(&data);
        try_decode::<sb::ResourcePack>(&data);
        try_decode::<out::CustomPayload>(&data);
        try_decode::<out::CustomReportDetails>(&data);
        try_decode::<out::ResourcePackPush>(&data);
        try_decode::<out::ServerLinks>(&data);
        try_decode::<out::Transfer>(&data);
        try_decode::<out::UpdateTags>(&data);
        // A random NBT payload, to reach the jump.
        let mut click = vec![1, b'a', data.len() as u8, 9 + (rng.below(2) as u8)];
        click.extend_from_slice(&data);
        try_decode::<sb::CustomClickAction>(&click);
    }
}

#[test]
fn configuration_decoders_never_panic() {
    let mut rng = Rng(0x274);
    for _ in 0..200_000 {
        let mut body = vec![rng.below(23) as u8];
        body.extend(rng.bytes(64));
        let _ = configuration::Serverbound::decode(&body);
        let _ = configuration::Clientbound::decode(&body);
    }
}

#[test]
fn play_decoders_never_panic() {
    let mut rng = Rng(0x318);
    for _ in 0..200_000 {
        let mut body = packet_id(rng.below(146));
        body.extend(rng.bytes(64));
        let _ = play::Clientbound::decode(&body);
    }
}

#[test]
fn play_serverbound_decoders_never_panic() {
    let mut rng = Rng(0x3182);
    for _ in 0..200_000 {
        let mut body = packet_id(rng.below(70));
        body.extend(rng.bytes(64));
        let _ = play::Incoming::decode(&body);
    }
}

/// Each entity packet, arbitrary body biased toward small numbers.
#[test]
fn play_entity_decoders_never_panic() {
    use blazerod_data::packets::play::clientbound as id;
    let mut rng = Rng(0x3183);
    let ids = [
        id::ADD_ENTITY,
        id::ENTITY_POSITION_SYNC,
        id::MOVE_ENTITY_POS,
        id::MOVE_ENTITY_POS_ROT,
        id::PLAYER_INFO_UPDATE,
        id::SET_ENTITY_DATA,
        id::SET_ENTITY_MOTION,
        id::UPDATE_ATTRIBUTES,
        id::WAYPOINT,
    ];
    for _ in 0..200_000 {
        let mut body = packet_id(ids[rng.below(ids.len())] as usize);
        body.extend(rng.bytes(64));
        let _ = play::Clientbound::decode(&body);
    }
}

/// Command trees: nodes biased toward plausible ranks and types, then bytes modified or cut. An
/// accepted tree re-encodes and re-decodes.
#[test]
fn command_trees_never_panic() {
    use commands::Commands;
    let mut rng = Rng(0x307);
    let mut accepted = 0;
    for _ in 0..200_000 {
        let len = 1 + rng.below(6);
        let mut body = vec![len as u8];
        for node in 0..len {
            let flags = if node == 0 { 0 } else { rng.next() as u8 };
            body.push(flags);
            let children = rng.below(3);
            body.push(children as u8);
            body.extend((0..children).map(|_| rng.below(len + 1) as u8));
            if flags & 8 != 0 {
                body.push(rng.below(len + 1) as u8);
            }
            if flags & 3 == 1 || flags & 3 == 2 {
                body.extend([1, b'a']);
            }
            if flags & 3 == 2 {
                body.push(rng.below(64) as u8);
                body.extend(rng.bytes(12));
                if flags & 16 != 0 {
                    body.push(rng.below(6) as u8);
                }
            }
        }
        body.push(0);
        if rng.below(2) == 0 {
            let i = rng.below(body.len());
            body[i] = rng.next() as u8;
        }
        if rng.below(8) == 0 {
            body.truncate(rng.below(body.len()));
        }
        if let Ok(tree) = Commands::decode(&mut Reader::new(&body)) {
            let mut out = Vec::new();
            tree.encode(&mut out).unwrap();
            let again = Commands::decode(&mut Reader::new(&out)).unwrap();
            let mut twice = Vec::new();
            again.encode(&mut twice).unwrap();
            assert_eq!(out, twice);
            accepted += 1;
        }
    }
    assert!(accepted > 1000, "{accepted}");
}
