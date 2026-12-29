//! The vectors come from the classes of the vanilla 26.4.1 server (`VarInt`, `VarLong`, `BlockPos`,
//! `Utf8String`, `Identifier`).

use std::fmt::Debug;

use blazerod_protocol::*;

fn encode(value: &impl Encode) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out).unwrap();
    out
}

fn decode<'a, T: Decode<'a>>(bytes: &'a [u8]) -> Result<T, Error> {
    let mut reader = Reader::new(bytes);
    let value = T::decode(&mut reader)?;
    assert_eq!(reader.remaining(), 0, "unread bytes");
    Ok(value)
}

fn vector<T: Encode + for<'a> Decode<'a> + PartialEq + Debug>(value: T, bytes: &[u8]) {
    assert_eq!(encode(&value), bytes, "{value:?}");
    assert_eq!(decode::<T>(bytes), Ok(value));
    for cut in 0..bytes.len() {
        assert_eq!(decode::<T>(&bytes[..cut]), Err(Error::UnexpectedEnd));
    }
}

fn prefixed(len: i32, data: &[u8]) -> Vec<u8> {
    let mut out = encode(&VarInt(len));
    out.extend_from_slice(data);
    out
}

#[test]
fn var_int_vectors() {
    vector(VarInt(0), &[0]);
    vector(VarInt(1), &[1]);
    vector(VarInt(127), &[0x7f]);
    vector(VarInt(128), &[0x80, 1]);
    vector(VarInt(255), &[0xff, 1]);
    vector(VarInt(25565), &[0xdd, 0xc7, 1]);
    vector(VarInt(2097151), &[0xff, 0xff, 0x7f]);
    vector(VarInt(2097152), &[0x80, 0x80, 0x80, 1]);
    vector(VarInt(i32::MAX), &[0xff, 0xff, 0xff, 0xff, 7]);
    vector(VarInt(-1), &[0xff, 0xff, 0xff, 0xff, 0x0f]);
    vector(VarInt(i32::MIN), &[0x80, 0x80, 0x80, 0x80, 8]);
    // Extra bits ignored, non-minimal form accepted, 6th byte rejected.
    assert_eq!(decode(&[0xff, 0xff, 0xff, 0xff, 0x7f]), Ok(VarInt(-1)));
    assert_eq!(decode(&[0x80, 0x80, 0x80, 0x80, 0x70]), Ok(VarInt(0)));
    let six = [0x80, 0x80, 0x80, 0x80, 0x80, 0];
    assert_eq!(decode::<VarInt>(&six), Err(Error::VarIntTooBig));
}

#[test]
fn var_long_vectors() {
    vector(VarLong(0), &[0]);
    vector(VarLong(128), &[0x80, 1]);
    vector(VarLong(i32::MAX.into()), &[0xff, 0xff, 0xff, 0xff, 7]);
    let mut max = [0xff; 9];
    max[8] = 0x7f;
    vector(VarLong(i64::MAX), &max);
    let mut minus_one = [0xff; 10];
    minus_one[9] = 1;
    vector(VarLong(-1), &minus_one);
    vector(
        VarLong(i32::MIN.into()),
        &[0x80, 0x80, 0x80, 0x80, 0xf8, 0xff, 0xff, 0xff, 0xff, 1],
    );
    let mut min = [0x80; 10];
    min[9] = 1;
    vector(VarLong(i64::MIN), &min);
    assert_eq!(decode::<VarLong>(&[0x80; 11]), Err(Error::VarIntTooBig));
}

#[test]
fn fixed_size_values() {
    vector(true, &[1]);
    assert_eq!(decode(&[2]), Ok(true));
    vector(-2i8, &[0xfe]);
    vector(0x1234u16, &[0x12, 0x34]);
    vector(i16::MIN, &[0x80, 0]);
    vector(-2i32, &[0xff, 0xff, 0xff, 0xfe]);
    vector(1i64, &[0, 0, 0, 0, 0, 0, 0, 1]);
    vector(1.0f32, &[0x3f, 0x80, 0, 0]);
    vector(-2.0f64, &[0xc0, 0, 0, 0, 0, 0, 0, 0]);
    let uuid = 0x0011_2233_4455_6677_8899_aabb_ccdd_eeff;
    vector(Uuid(uuid), &uuid.to_be_bytes());
    vector(Option::<u8>::None, &[0]);
    vector(Some(7u8), &[1, 7]);
}

#[test]
fn block_pos_vectors() {
    let cases: [(i32, i32, i32, i64); 6] = [
        (0, 0, 0, 0),
        (1, 2, 3, 274877919234),
        (-1, -1, -1, -1),
        (18357644, 831, -20882616, 5046110948485792575),
        (33554431, 2047, 33554431, 9223371899415820287),
        (-33554432, -2048, -33554432, -9223371899415820288),
    ];
    for (x, y, z, packed) in cases {
        vector(BlockPos { x, y, z }, &packed.to_be_bytes());
    }
    let out_of_range = BlockPos {
        x: 33554432,
        y: 2048,
        z: 0,
    };
    assert_eq!(
        encode(&out_of_range),
        (-9223372036854773760i64).to_be_bytes()
    );
}

#[test]
fn string_limits_count_utf16_units() {
    type S<'a> = McString<'a, 4>;
    // Two emojis: 4 UTF-16 units, 8 bytes.
    vector_str("😀😀");
    vector_str("abcd");
    // 4 units over 12 bytes: the byte limit is 3 per unit.
    vector_str("€€€€");
    for text in ["abcde", "😀😀a"] {
        let too_long = Err(Error::TooLong { len: 5, max: 4 });
        assert_eq!(
            decode::<S>(&prefixed(text.len() as i32, text.as_bytes())),
            too_long
        );
        let value: S = McString(text.into());
        assert_eq!(
            value.encode(&mut Vec::new()),
            Err(Error::TooLong { len: 5, max: 4 })
        );
    }
    // More than 12 bytes: rejected on the prefix, before reading the data.
    assert_eq!(
        decode::<S>(&prefixed(13, b"")),
        Err(Error::TooLong { len: 13, max: 12 })
    );
    assert_eq!(
        decode::<S>(&prefixed(-1, b"")),
        Err(Error::NegativeLength(-1))
    );
    // Vanilla's default limit, as literals.
    assert_eq!(MAX_STRING_LENGTH, 32767);
    let over = "a".repeat(32768);
    let too_long = Err(Error::TooLong {
        len: 32768,
        max: 32767,
    });
    let value: McString = McString(over.as_str().into());
    assert_eq!(value.encode(&mut Vec::new()), too_long);
    assert_eq!(
        decode::<McString>(&prefixed(32768, over.as_bytes())).map(|_| ()),
        too_long
    );
    let max = "a".repeat(32767);
    let bytes = encode(&McString::<MAX_STRING_LENGTH>(max.as_str().into()));
    assert_eq!(decode::<McString>(&bytes).unwrap().0, max);

    fn vector_str(text: &str) {
        let bytes = prefixed(text.len() as i32, text.as_bytes());
        assert_eq!(encode(&McString::<4>(text.into())), bytes);
        let decoded = decode::<McString<4>>(&bytes).unwrap().0;
        assert_eq!(decoded, text);
        assert!(matches!(decoded, std::borrow::Cow::Borrowed(_)));
    }
}

#[test]
fn invalid_utf8_is_replaced_like_java() {
    let cases: [(&[u8], &str); 14] = [
        (b"\x80", "\u{fffd}"),
        (b"\xc0\xaf", "\u{fffd}\u{fffd}"),
        (b"\xe2\x82a", "\u{fffd}a"),
        (b"\xed\xa0\x80", "\u{fffd}"),
        (b"\xed\xbf\xbf", "\u{fffd}"),
        (b"\xed\xa0", "\u{fffd}"),
        (b"\xed\xa0A", "\u{fffd}A"),
        (b"\xed\xa0\xc2\xa9", "\u{fffd}\u{a9}"),
        (b"\xedA", "\u{fffd}A"),
        (b"\xe0\x80", "\u{fffd}\u{fffd}"),
        (b"\xf0\x82\x82", "\u{fffd}\u{fffd}\u{fffd}"),
        (b"\xf4\x90\x80\x80", "\u{fffd}\u{fffd}\u{fffd}\u{fffd}"),
        (b"\xf0\x9f\x98", "\u{fffd}"),
        (b"a\xffb", "a\u{fffd}b"),
    ];
    for (bytes, expected) in cases {
        let wire = prefixed(bytes.len() as i32, bytes);
        assert_eq!(decode::<McString>(&wire).unwrap().0, expected, "{bytes:x?}");
    }
}

#[test]
fn identifiers() {
    for (input, expected) in [
        ("stone", "minecraft:stone"),
        ("minecraft:stone", "minecraft:stone"),
        (":stone", "minecraft:stone"),
        ("", "minecraft:"),
        (":", "minecraft:"),
        ("a:", "a:"),
        ("a:..", "a:.."),
        ("a.b-c_1:d/e.f-g_2", "a.b-c_1:d/e.f-g_2"),
    ] {
        let id: Identifier = decode(&prefixed(input.len() as i32, input.as_bytes())).unwrap();
        assert_eq!(id.as_str(), expected);
        vector(id, &prefixed(expected.len() as i32, expected.as_bytes()));
    }
    for input in ["..:a", "A:b", "a:B", "a:b:c", "a/b:c", "é", "a b"] {
        assert_eq!(Identifier::parse(input), Err(Error::InvalidIdentifier));
    }
    // The added namespace makes it exceed the limit on rewriting.
    let long = Identifier::parse(&"a".repeat(MAX_STRING_LENGTH)).unwrap();
    assert!(long.encode(&mut Vec::new()).is_err());
}

#[test]
fn arrays_and_lists_are_bounded() {
    type Bytes<'a> = ByteArray<'a, 3>;
    let wire = [3, 1, 2, 3];
    assert_eq!(decode::<Bytes>(&wire), Ok(ByteArray(&[1, 2, 3])));
    assert_eq!(encode(&ByteArray::<3>(&[1, 2, 3])), wire);
    let too_long = Error::TooLong { len: 4, max: 3 };
    assert_eq!(decode::<Bytes>(&[4]), Err(too_long.clone()));
    assert_eq!(
        ByteArray::<3>(&[0; 4]).encode(&mut Vec::new()),
        Err(too_long.clone())
    );
    vector(List::<u16, 3>(vec![1, 2, 3]), &[3, 0, 1, 0, 2, 0, 3]);
    assert_eq!(decode::<List<u8, 3>>(&[4]), Err(too_long.clone()));
    assert_eq!(
        List::<u8, 3>(vec![0; 4]).encode(&mut Vec::new()),
        Err(too_long)
    );
    let negative = prefixed(-1, b"");
    assert_eq!(decode::<Bytes>(&negative), Err(Error::NegativeLength(-1)));
    assert_eq!(
        decode::<List<u8>>(&negative),
        Err(Error::NegativeLength(-1))
    );
    // Huge lengths not followed by data fail without reserving.
    let huge = prefixed(i32::MAX, b"");
    assert_eq!(decode::<ByteArray>(&huge), Err(Error::UnexpectedEnd));
    assert_eq!(decode::<List<u128>>(&huge), Err(Error::UnexpectedEnd));
}

#[test]
fn rest_takes_all_remaining_bytes_within_its_bound() {
    let mut reader = Reader::new(&[1, 2]);
    assert_eq!(Rest::<2>::decode(&mut reader), Ok(Rest(&[1, 2])));
    assert_eq!(reader.remaining(), 0);
    let error = Error::TooLong { len: 3, max: 2 };
    let long = Rest::<2>::decode(&mut Reader::new(&[1, 2, 3]));
    assert_eq!(long, Err(error.clone()));
    assert_eq!(Rest::<2>(&[1, 2, 3]).encode(&mut Vec::new()), Err(error));
}
