use blazerod_protocol::*;

/// Frame produced by `CompressionEncoder` (threshold 64) for the 64 bytes `i % 5`.
const VANILLA_BODY: &[u8] = &[
    0x40, 0x78, 0x9c, 0x63, 0x60, 0x64, 0x62, 0x66, 0x61, 0x20, 0x9f, 0x00, 0x00, 0x0f, 0xfe, 0x00,
    0x7f,
];

fn packet(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 5) as u8).collect()
}

fn frame(packet: &[u8], threshold: Option<usize>) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    FrameEncoder::default()
        .encode(packet, threshold, &mut out)
        .map(|()| out)
}

fn drain(decoder: &mut FrameDecoder, into: &mut Vec<Vec<u8>>) {
    while let Some(packet) = decoder.next_packet(None).unwrap() {
        into.push(packet.into_owned());
    }
}

fn first_packet(wire: &[u8], threshold: Option<usize>) -> Result<Vec<u8>, Error> {
    let mut decoder = FrameDecoder::default();
    decoder.push(wire);
    Ok(decoder.next_packet(threshold)?.unwrap().into_owned())
}

/// Passes a frame body to the decoder.
fn decode_body(body: &[u8], threshold: Option<usize>) -> Result<Vec<u8>, Error> {
    first_packet(&frame(body, None)?, threshold)
}

/// Body announcing `declared` bytes, with the zlib stream of `VANILLA_BODY`.
fn body(declared: i32, zlib: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    VarInt(declared).encode(&mut out).unwrap();
    out.extend_from_slice(zlib);
    out
}

#[test]
fn stream_cut_at_every_byte() {
    let packets = [packet(1), packet(200), packet(127), packet(128)];
    let stream: Vec<u8> = packets
        .iter()
        .flat_map(|p| frame(p, None).unwrap())
        .collect();
    for cut in 0..=stream.len() {
        let mut decoder = FrameDecoder::default();
        let mut got = Vec::new();
        for chunk in [&stream[..cut], &stream[cut..]] {
            decoder.push(chunk);
            drain(&mut decoder, &mut got);
        }
        assert_eq!(got, packets, "cut at {cut}");
    }
    let mut decoder = FrameDecoder::default();
    let mut got = Vec::new();
    for byte in &stream {
        decoder.push(std::slice::from_ref(byte));
        drain(&mut decoder, &mut got);
    }
    assert_eq!(got, packets);
}

#[test]
fn frame_length_limits() {
    let next = |bytes: &[u8]| {
        let mut decoder = FrameDecoder::default();
        decoder.push(bytes);
        decoder.next_packet(None).map(|p| p.map(|p| p.len()))
    };
    assert_eq!(next(&[0]), Err(Error::EmptyFrame));
    assert_eq!(next(&[0x80, 0x80, 0]), Err(Error::EmptyFrame));
    // Rejected from the third byte, without waiting for the fourth.
    assert_eq!(next(&[0x80, 0x80, 0x80]), Err(Error::FrameLengthTooWide));
    assert_eq!(next(&[0x81, 0, 9]), Ok(Some(1)));
    assert_eq!(next(&[0xff, 0xff, 0x7f]), Ok(None));

    // Vanilla's limits, as literals.
    assert_eq!(MAX_FRAME_LENGTH, 2_097_151);
    let largest = vec![0; 2_097_151];
    let wire = frame(&largest, None).unwrap();
    assert_eq!(wire[..3], [0xff, 0xff, 0x7f]);
    assert_eq!(next(&wire), Ok(Some(2_097_151)));
    let mut out = vec![9];
    assert_eq!(
        FrameEncoder::default().encode(&vec![0; 2_097_152], None, &mut out),
        Err(Error::TooLong {
            len: 2_097_152,
            max: 2_097_151
        })
    );
    assert_eq!(out, [9]);
    // Under the threshold, the 0 byte counts in the frame.
    assert!(frame(&largest[1..], Some(usize::MAX)).is_ok());
    assert!(frame(&largest, Some(usize::MAX)).is_err());
    assert_eq!(frame(&[], None), Err(Error::EmptyFrame));
}

#[test]
fn threshold_below_equal_above() {
    for (len, compressed) in [(63, false), (64, true), (65, true)] {
        let original = packet(len);
        let wire = frame(&original, Some(64)).unwrap();
        // Short frame: length on one byte, then the announced size.
        assert_eq!(wire[1] as usize, if compressed { len } else { 0 });
        assert_eq!(first_packet(&wire, Some(64)), Ok(original));
    }
    // Threshold 0: everything is compressed. An empty packet stays raw.
    for original in [packet(1), Vec::new()] {
        let wire = frame(&original, Some(0)).unwrap();
        assert_eq!(first_packet(&wire, Some(0)), Ok(original));
    }
}

/// The same encoder and the same decoder from one packet to the next, including after switching to
/// compression and with a reused output buffer.
#[test]
fn state_is_reset_between_packets() {
    let mut encoder = FrameEncoder::default();
    let mut decoder = FrameDecoder::default();
    let mut out = Vec::new();
    for (len, threshold) in [
        (10, None),
        (100_000, Some(64)),
        (10, Some(64)),
        (300, Some(64)),
        (2_000_000, Some(64)),
        (64, Some(64)),
    ] {
        let original = packet(len);
        out.clear();
        encoder.encode(&original, threshold, &mut out).unwrap();
        assert_eq!(out, frame(&original, threshold).unwrap(), "{len}");
        decoder.push(&out);
        assert_eq!(*decoder.next_packet(threshold).unwrap().unwrap(), original);
    }
}

#[test]
fn compression_matches_vanilla_checks() {
    let zlib = &VANILLA_BODY[1..];
    let ok = |declared, zlib: &[u8]| decode_body(&body(declared, zlib), Some(1));
    assert_eq!(*decode_body(VANILLA_BODY, Some(64)).unwrap(), packet(64));
    assert_eq!(
        decode_body(VANILLA_BODY, Some(65)),
        Err(Error::BelowThreshold(64))
    );
    assert_eq!(ok(-1, zlib), Err(Error::BelowThreshold(-1)));
    // Behaviors observed on `CompressionDecoder`.
    assert_eq!(ok(63, zlib), Ok(packet(63)));
    assert_eq!(
        ok(65, zlib),
        Err(Error::SizeMismatch {
            declared: 65,
            actual: 64
        })
    );
    let mut bad_check = zlib.to_vec();
    *bad_check.last_mut().unwrap() ^= 1;
    assert_eq!(ok(64, &bad_check), Err(Error::Zlib));
    // The checksum, after the announced size, is never read.
    assert_eq!(ok(63, &bad_check), Ok(packet(63)));
    assert_eq!(ok(64, &zlib[..zlib.len() - 4]), Ok(packet(64)));
    assert_eq!(ok(64, &[zlib, &[0; 3]].concat()), Ok(packet(64)));
    assert!(ok(64, &zlib[..zlib.len() - 6]).is_err());
    assert!(ok(64, b"not zlib").is_err());
    // A stream that requests a dictionary produces nothing, without being rejected.
    assert_eq!(
        ok(64, &[0x78, 0x20, 0, 0, 0, 1, 3, 0]),
        Err(Error::SizeMismatch {
            declared: 64,
            actual: 0
        })
    );
}

#[test]
fn uncompressed_size_limit() {
    // Vanilla's limit, as literals.
    assert_eq!(MAX_UNCOMPRESSED_LENGTH, 8_388_608);
    let largest = packet(8_388_608);
    let wire = frame(&largest, Some(256)).unwrap();
    assert_eq!(first_packet(&wire, Some(256)), Ok(largest));

    let too_long = Error::TooLong {
        len: 8_388_609,
        max: 8_388_608,
    };
    assert_eq!(frame(&packet(8_388_609), Some(256)), Err(too_long.clone()));
    assert_eq!(decode_body(&body(8_388_609, &[]), Some(256)), Err(too_long));
    // Bomb: far more data than the 256 announced bytes.
    let bomb = frame(&vec![0; 8_388_608], Some(0)).unwrap();
    let mut decoder = FrameDecoder::default();
    decoder.push(&bomb);
    let received = decoder.next_packet(None).unwrap().unwrap();
    let mut reader = Reader::new(&received);
    reader.var_int().unwrap();
    let cut = body(256, reader.rest());
    assert_eq!(decode_body(&cut, Some(256)).unwrap().len(), 256);
}
