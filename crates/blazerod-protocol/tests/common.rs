//! Bodies of the common packets. Reference bytes from the vanilla 26.4.1 codecs
//! (`ConfigurationProtocols`), run by a Java program outside the repository.

use blazerod_protocol::common::{clientbound as out, serverbound as sb};
use blazerod_protocol::*;
use std::fmt::Debug;

fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn bytes(value: &impl Encode) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out).unwrap();
    out
}

fn decode<'a, T: Decode<'a>>(body: &'a [u8]) -> Result<T, Error> {
    let mut reader = Reader::new(body);
    let value = T::decode(&mut reader)?;
    match reader.remaining() {
        0 => Ok(value),
        extra => Err(Error::TrailingBytes(extra)),
    }
}

fn check<'a, T: Encode + Decode<'a> + PartialEq + Debug>(body: &'a [u8], value: T) {
    assert_eq!(bytes(&value), body);
    assert_eq!(decode(body), Ok(value));
}

fn text<const MAX: usize>(value: &str) -> McString<'_, MAX> {
    McString(value.into())
}

fn id(value: &str) -> Identifier {
    Identifier::parse(value).unwrap()
}

/// VarInt prefix then `len` bytes "a".
fn string(len: usize) -> Vec<u8> {
    let mut out = bytes(&VarInt(len as i32));
    out.resize(out.len() + len, b'a');
    out
}

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

#[test]
fn serverbound_bodies_match_vanilla() {
    let information = sb::ClientInformation {
        language: text("fr_fr"),
        view_distance: -1,
        chat_visibility: sb::ChatVisibility::Hidden,
        chat_colors: true,
        model_customisation: 0x7f,
        main_hand: sb::MainHand::Right,
        text_filtering: false,
        allows_listing: true,
        particle_status: sb::ParticleStatus::Minimal,
    };
    check(&unhex("0566725f6672ff02017f01000102"), information);
    check(
        &unhex("0102030405060708"),
        sb::KeepAlive {
            id: 0x0102_0304_0506_0708,
        },
    );
    check(&unhex("fffffffe"), sb::Pong { id: -2 });
    check(
        &unhex("000102030405060708090a0b0c0d0e0f07"),
        sb::ResourcePack {
            id: Uuid(0x0001_0203_0405_0607_0809_0a0b_0c0d_0e0f),
            action: sb::ResourcePackAction::Discarded,
        },
    );
    check(
        &unhex("0f6d696e6563726166743a6272616e640776616e696c6c61"),
        sb::CustomPayload::Brand(text("vanilla")),
    );
    let mods = List(vec![sb::ModEntry {
        id: BoundedIdentifier(id("a:m")),
        properties: List(vec![(BoundedIdentifier(id("v")), text("1"))]),
    }]);
    check(
        &unhex("126d696e6563726166743a6d6f645f6c6973740103613a6d010b6d696e6563726166743a760131"),
        sb::CustomPayload::ModList(mods),
    );
    check(
        &unhex("03613a62010203"),
        sb::CustomPayload::Discarded {
            channel: id("a:b"),
            data: Rest(&[1, 2, 3]),
        },
    );
    let tag = unhex("08000161");
    check(
        &unhex("03613a620408000161"),
        sb::CustomClickAction {
            id: id("a:b"),
            payload: Some(&tag),
        },
    );
    check(
        &unhex("03613a620100"),
        sb::CustomClickAction {
            id: id("a:b"),
            payload: None,
        },
    );
}

#[test]
fn clientbound_bodies_match_vanilla() {
    // Text component reduced to an NBT string: "hi".
    let hi = unhex("0800026869");
    let reason = || RawNbt(&hi);
    check(&hi, out::Disconnect { reason: reason() });
    check(
        &unhex("0f6d696e6563726166743a6272616e640776616e696c6c61"),
        out::CustomPayload::Brand(text("vanilla")),
    );
    check(
        &unhex("03613a62010203"),
        out::CustomPayload::Discarded {
            channel: id("a:b"),
            data: Rest(&[1, 2, 3]),
        },
    );
    check(&unhex("016b0176"), (text::<128>("k"), text::<4096>("v")));
    check(
        &unhex("01016b0176"),
        out::CustomReportDetails {
            details: List(vec![(text("k"), text("v"))]),
        },
    );
    check(&unhex("0000000000000009"), out::KeepAlive { id: 9 });
    check(&unhex("00000009"), out::Ping { id: 9 });
    check(
        &unhex("010b6d696e6563726166743a70"),
        out::PostEffects {
            post_effects: List(vec![id("p")]),
        },
    );
    check(&unhex("00"), out::ResourcePackPop { id: None });
    check(
        &unhex("00000000000000000000000000000001017502616201010800026869"),
        out::ResourcePackPush {
            id: Uuid(1),
            url: text("u"),
            hash: text("ab"),
            required: true,
            prompt: Some(reason()),
        },
    );
    check(
        &unhex("02010900000800026869017a"),
        List::<_>(vec![
            (
                out::LinkLabel::Known(out::KnownLinkType::Announcements),
                text::<32767>(""),
            ),
            (out::LinkLabel::Custom(reason()), text("z")),
        ]),
    );
    check(
        &unhex("03613a62020102"),
        out::StoreCookie {
            key: id("a:b"),
            payload: ByteArray(&[1, 2]),
        },
    );
    check(
        &unhex("0168dec701010161 0162".replace(' ', "").as_str()),
        out::Transfer {
            host: text("h"),
            port: VarInt(25566),
            properties: List(vec![(text("a"), text("b"))]),
        },
    );
    check(
        &unhex("010372 3a72 010374 3a74 0200ac02".replace(' ', "").as_str()),
        out::UpdateTags {
            registries: List(vec![out::RegistryTags {
                registry: id("r:r"),
                tags: List(vec![(id("t:t"), List(vec![VarInt(0), VarInt(300)]))]),
            }]),
        },
    );
    check(&[], out::ClearDialog {});
}

/// Like `ByIdMap`: `WRAP` or `ZERO` out of range, `readEnum` rejects.
#[test]
fn out_of_range_enums_behave_like_vanilla() {
    // Empty language, then the three enumerations at positions 3, 6 and 9.
    let body = |chat: i32, hand: i32, particles: i32| {
        cat(&[
            &[0, 2],
            &bytes(&VarInt(chat)),
            &[1, 0],
            &bytes(&VarInt(hand)),
            &[0, 0],
            &bytes(&VarInt(particles)),
        ])
    };
    for (chat, hand, particles, expected) in [
        (3, 2, 4, (0, 0, 1)),
        (-1, -1, -1, (2, 0, 2)),
        (i32::MIN, i32::MAX, i32::MAX, (1, 0, 1)),
    ] {
        let data = body(chat, hand, particles);
        let got: sb::ClientInformation = decode(&data).unwrap();
        let got = (
            got.chat_visibility as i32,
            got.main_hand as i32,
            got.particle_status as i32,
        );
        assert_eq!(got, expected);
    }
    for value in [-1, 10] {
        let known = cat(&[&[1], &bytes(&VarInt(value))]);
        assert_eq!(
            decode(&known),
            Ok(out::LinkLabel::Known(out::KnownLinkType::BugReport))
        );
    }
    for value in [-1, 8] {
        let pack = cat(&[&[0; 16], &bytes(&VarInt(value))]);
        assert_eq!(
            decode::<sb::ResourcePack>(&pack),
            Err(Error::UnknownVariant(value))
        );
    }
}

/// `body(n)` is accepted at `max` and rejected at `max + 1`.
fn limit<'a, T: Decode<'a> + Debug>(max: usize, at: &'a [u8], over: &'a [u8]) {
    decode::<T>(at).unwrap();
    assert_eq!(
        decode::<T>(over).unwrap_err(),
        Error::TooLong { len: max + 1, max }
    );
}

fn check_limit<'a, T: Decode<'a> + Debug>(
    max: usize,
    bodies: &'a mut Vec<[Vec<u8>; 2]>,
    body: impl Fn(usize) -> Vec<u8>,
) {
    bodies.push([body(max), body(max + 1)]);
    let [at, over] = bodies.last().unwrap();
    limit::<T>(max, at, over);
}

#[test]
fn length_limits_match_vanilla() {
    let entries = |count: usize, entry: &dyn Fn(usize) -> Vec<u8>| {
        let mut body = bytes(&VarInt(count as i32));
        (0..count).for_each(|i| body.extend(entry(i)));
        body
    };
    let mod_list = |rest: &[u8]| cat(&[b"\x12minecraft:mod_list", rest]);
    macro_rules! limit {
        ($type:ty, $max:expr, $body:expr) => {
            check_limit::<$type>($max, &mut Vec::new(), $body)
        };
    }
    limit!(sb::ClientInformation, 16, |n| cat(&[&string(n), &[0; 8]]));
    limit!(sb::CustomPayload, 32767, |n| cat(&[b"\x01x", &vec![0; n]]));
    limit!(sb::CustomPayload, 8192, |n| mod_list(&entries(n, &|_| {
        cat(&[b"\x01m", &[0]])
    })));
    limit!(sb::CustomPayload, 32, |n| mod_list(&cat(&[
        b"\x01\x01m",
        &entries(n, &|_| cat(&[b"\x01p", &[0]]))
    ])));
    limit!(sb::CustomPayload, 256, |n| mod_list(&cat(&[
        &[1],
        &string(n),
        &[0]
    ])));
    limit!(sb::CustomPayload, 64, |n| mod_list(&cat(&[
        b"\x01\x01m\x01",
        &string(n),
        &[0]
    ])));
    limit!(sb::CustomPayload, 128, |n| mod_list(&cat(&[
        b"\x01\x01m\x01\x01p",
        &string(n)
    ])));
    limit!(out::CustomPayload, 1_048_576, |n| cat(&[
        b"\x01x",
        &vec![0; n]
    ]));
    limit!(out::CustomPayload, 32767, |n| cat(&[
        b"\x0fminecraft:brand",
        &string(n)
    ]));
    limit!(out::CustomReportDetails, 32, |n| entries(n, &|_| vec![
        0, 0
    ]));
    limit!(out::CustomReportDetails, 128, |n| cat(&[
        &[1],
        &string(n),
        &[0]
    ]));
    limit!(out::CustomReportDetails, 4096, |n| cat(&[
        &[1, 0],
        &string(n)
    ]));
    limit!(out::ResourcePackPush, 40, |n| cat(&[
        &[0; 17],
        &string(n),
        &[0, 0]
    ]));
    limit!(out::StoreCookie, 5120, |n| cat(&[b"\x01k", &string(n)]));
    limit!(sb::CustomClickAction, 65536, |n| cat(&[
        b"\x01a",
        &bytes(&VarInt(n as i32)),
        &[0],
        &vec![0; n - 1]
    ]));
}

fn click(payload: &[u8]) -> Result<(), Error> {
    let body = cat(&[b"\x01a", &bytes(&VarInt(payload.len() as i32)), payload]);
    decode::<sb::CustomClickAction>(&body).map(drop)
}

/// `NbtAccounter(32768, 16)` on the payload of a click action.
#[test]
fn click_payload_nbt_limits_match_vanilla() {
    let too_big = Err(Error::Nbt(blazerod_nbt::Error::TooBig));
    let too_deep = Err(Error::Nbt(blazerod_nbt::Error::TooDeep));
    // Byte array: 24 bytes of quota and one per element.
    let array = |n: usize| cat(&[&[7], &(n as i32).to_be_bytes(), &vec![0; n]]);
    assert_eq!(click(&array(32768 - 24)), Ok(()));
    assert_eq!(click(&array(32768 - 23)), too_big);
    // Nested compounds.
    let compounds = |n: usize| cat(&[&[10], &[10, 0, 0].repeat(n - 1), &vec![0; n]]);
    assert_eq!(click(&compounds(16)), Ok(()));
    assert_eq!(click(&compounds(17)), too_deep);
    // Nested lists.
    let lists = |n: usize| cat(&[&[9], &[9, 0, 0, 0, 1].repeat(n - 1), &[0; 5]]);
    assert_eq!(click(&lists(16)), Ok(()));
    assert_eq!(click(&lists(17)), too_deep);
    // List of `{"": list}` compounds, unwrapped in the tree: they count.
    let wrapped = |pairs: usize| {
        let open = [10, 0, 0, 0, 1, 9, 0, 0].repeat(pairs);
        cat(&[&[9], &open, &[3, 0, 0, 0, 0], &vec![0; pairs]])
    };
    assert_eq!(click(&wrapped(7)), Ok(()));
    assert_eq!(click(&wrapped(8)), too_deep);
    // The empty slice is rejected, the bytes after the value ignored.
    assert_eq!(click(&[]), Err(Error::Nbt(blazerod_nbt::Error::Eof)));
    let body = cat(&[b"\x01a\x05", &[8, 0, 0, 0xff, 0xff]]);
    let action: sb::CustomClickAction = decode(&body).unwrap();
    assert_eq!(action.payload, Some(&[8, 0, 0][..]));
}

/// Rejection at encoding, which decoding does not cover.
#[test]
fn encoding_limits_match_vanilla() {
    let encode = |value: &dyn Fn(&mut Vec<u8>) -> Result<(), Error>| value(&mut Vec::new());
    let too_long = |len, max| Err(Error::TooLong { len, max });
    let click = |payload: &[u8]| {
        let action = sb::CustomClickAction {
            id: id("a"),
            payload: Some(payload),
        };
        encode(&|out| action.encode(out))
    };
    assert_eq!(click(&vec![1; 65536]), Ok(()));
    assert_eq!(click(&vec![1; 65537]), too_long(65537, 65536));
    assert_eq!(click(&[]), Err(Error::MissingNbt));
    assert_eq!(
        encode(&|out| RawNbt::<{ u64::MAX }>(&[]).encode(out)),
        Err(Error::MissingNbt)
    );
    let long = "a".repeat(55);
    // `minecraft:` counts toward the limit: 65 units written for 64.
    assert_eq!(
        encode(&|out| BoundedIdentifier::<64>(id(&long)).encode(out)),
        too_long(65, 64)
    );
    // NET-0466 on writing: 1 MiB.
    let data = vec![0; 1_048_577];
    let discarded = |len: usize| {
        let payload = out::CustomPayload::Discarded {
            channel: id("a:b"),
            data: Rest(&data[..len]),
        };
        encode(&|out| payload.encode(out))
    };
    assert_eq!(discarded(1_048_576), Ok(()));
    assert_eq!(discarded(1_048_577), too_long(1_048_577, 1_048_576));
}

#[test]
fn text_components_are_trusted() {
    // Beyond the 2 MiB of the ordinary quota.
    let n = 3_000_000_i32;
    let body = cat(&[&[7], &n.to_be_bytes(), &vec![0; n as usize]]);
    assert!(decode::<out::Disconnect>(&body).is_ok());

    assert_eq!(decode::<out::Disconnect>(&[0]), Err(Error::MissingNbt));
    assert_eq!(
        RawNbt::<{ u64::MAX }>(&[0]).encode(&mut Vec::new()),
        Err(Error::MissingNbt)
    );
    // Lying array length: rejected without allocation.
    assert_eq!(
        decode::<out::Disconnect>(&[12, 0x7f, 0xff, 0xff, 0xff]),
        Err(Error::Nbt(blazerod_nbt::Error::Eof))
    );
}
