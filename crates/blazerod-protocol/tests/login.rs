//! Reference bytes produced by `LoginProtocols` (vanilla 26.4.1), run by a Java program outside the
//! repository.

use blazerod_protocol::cookie::{CookieRequest, CookieResponse};
use blazerod_protocol::crypto::{CryptoError, KeyRotation, SERVER_NAME};
use blazerod_protocol::login::{self, Clientbound, Serverbound, clientbound, serverbound};
use blazerod_protocol::profile::{GameProfile, Properties, Property};
use blazerod_protocol::{ByteArray, Encode, Error, Identifier, McString, Rest, Uuid, VarInt};

/// `getEncoded` of an X25519 public key.
const KEY: &str =
    "302a300506032b656e032100c8feca81be196cdf2cadeabf13c4903d7632dce4955aa68b6e5d9adef54e2616";
const NOTCH: Uuid = Uuid(0x069a_79f4_44e9_4726_a5be_fca9_0e38_aaf5);

fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn bytes(packet: &impl Encode) -> Vec<u8> {
    let mut out = Vec::new();
    packet.encode(&mut out).unwrap();
    out
}

fn text<const MAX: usize>(value: &str) -> McString<'_, MAX> {
    McString(value.into())
}

fn id(value: &str) -> Identifier {
    Identifier::parse(value).unwrap()
}

#[test]
fn serverbound_matches_vanilla() {
    use Serverbound as S;
    let key = unhex(KEY);
    let hello = serverbound::Hello {
        name: text("Notch"),
        profile_id: NOTCH,
    };
    let key_packet = serverbound::Key {
        public_key: ByteArray(&key),
        signature: std::array::from_fn(|i| i as u8),
    };
    let answer = |transaction_id, payload| {
        S::CustomQueryAnswer(serverbound::CustomQueryAnswer {
            transaction_id: VarInt(transaction_id),
            payload: Rest(payload),
        })
    };
    let cookie = |key, payload| {
        S::CookieResponse(CookieResponse {
            key: id(key),
            payload,
        })
    };
    let cases = [
        (
            "00054e6f746368069a79f444e94726a5befca90e38aaf5".to_owned(),
            S::Hello(hello),
        ),
        (
            format!("012c{KEY}000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f"),
            S::Key(key_packet),
        ),
        ("020701".to_owned(), answer(7, &[1])),
        ("02ffffffff0f00".to_owned(), answer(-1, &[0])),
        (
            "03".to_owned(),
            S::LoginAcknowledged(serverbound::LoginAcknowledged {}),
        ),
        (
            "0403613a620103010203".to_owned(),
            cookie("a:b", Some(ByteArray(&[1, 2, 3]))),
        ),
        ("040b6d696e6563726166743a6200".to_owned(), cookie("b", None)),
        (
            "05".to_owned(),
            S::OptionsApplied(serverbound::OptionsApplied {}),
        ),
    ];
    for (hex, packet) in cases {
        assert_eq!(bytes(&packet), unhex(&hex));
        assert_eq!(Serverbound::decode(&unhex(&hex)), Ok(packet));
    }
}

#[test]
fn clientbound_matches_vanilla() {
    use Clientbound as C;
    let key = unhex(KEY);
    let property = |name, value, signature: Option<&'static str>| Property {
        name: text(name),
        value: text(value),
        signature: signature.map(text),
    };
    let finished = clientbound::LoginFinished {
        profile: GameProfile {
            id: NOTCH,
            name: text("Notch"),
            properties: Properties(vec![
                property("textures", "ewo=", Some("c2ln")),
                property("é", "", None),
            ]),
        },
        session_id: Uuid(0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10),
        options: login::OPTION_ENCRYPTION | login::OPTION_COMPRESSION,
    };
    let compression = |threshold| {
        C::SetupCompression(clientbound::SetupCompression {
            threshold: VarInt(threshold),
        })
    };
    let cases = [
        (
            "000d2242616e6e6564203cc3a93e22".to_owned(),
            C::LoginDisconnect(clientbound::LoginDisconnect {
                reason: text("\"Banned <é>\""),
            }),
        ),
        (
            format!("01eeddef0b82167eeb067365727665722c{KEY}01"),
            C::Key(clientbound::Key {
                salt: -1_234_567_890_123_456_789,
                server_id: text(SERVER_NAME),
                public_key: ByteArray(&key),
                should_authenticate: true,
            }),
        ),
        (
            "02069a79f444e94726a5befca90e38aaf5054e6f746368020874657874757265730465776f3d\
             010463326c6e02c3a900000102030405060708090a0b0c0d0e0f1003"
                .to_owned(),
            C::LoginFinished(finished),
        ),
        ("038002".to_owned(), compression(256)),
        ("03ffffffff0f".to_owned(), compression(-1)),
        (
            "04071476656c6f636974793a706c617965725f696e666f".to_owned(),
            C::CustomQuery(clientbound::CustomQuery {
                transaction_id: VarInt(7),
                channel: id("velocity:player_info"),
                payload: Rest(&[]),
            }),
        ),
        (
            "0503613a62".to_owned(),
            C::CookieRequest(CookieRequest { key: id("a:b") }),
        ),
        (
            "0601".to_owned(),
            C::ApplyOptions(clientbound::ApplyOptions {
                options: login::OPTION_ENCRYPTION,
            }),
        ),
    ];
    for (hex, packet) in cases {
        assert_eq!(bytes(&packet), unhex(&hex));
        assert_eq!(Clientbound::decode(&unhex(&hex)), Ok(packet));
    }
}

/// `0x02`, nil UUID, name "n", then the rest of the profile and packet.
fn login_finished(rest: &[u8]) -> Vec<u8> {
    let mut body = vec![2];
    body.extend([0; 16]);
    body.extend([1, b'n']);
    body.extend_from_slice(rest);
    body
}

fn properties(count: i32, items: usize) -> Vec<u8> {
    let mut rest = bytes(&VarInt(count));
    rest.extend([1, b'k', 0, 0].repeat(items));
    rest.extend([0; 17]);
    login_finished(&rest)
}

#[test]
fn property_count_is_bounded_like_vanilla() {
    assert!(Clientbound::decode(&properties(16, 16)).is_ok());
    assert_eq!(
        Clientbound::decode(&properties(17, 17)),
        Err(Error::TooLong { len: 17, max: 16 })
    );
    // `readCount` accepts a negative number, which gives no property.
    for count in [-1, i32::MIN] {
        assert!(Clientbound::decode(&properties(count, 0)).is_ok());
    }
    let property = Property {
        name: text("k"),
        value: text("v"),
        signature: None,
    };
    assert_eq!(
        Properties(vec![property; 17]).encode(&mut Vec::new()),
        Err(Error::TooLong { len: 17, max: 16 })
    );
}

fn too_long<T>(len: usize, max: usize) -> Result<T, Error> {
    Err(Error::TooLong { len, max })
}

#[test]
fn length_limits_match_vanilla() {
    // Prefix, then `len` bytes "a": accepted at the limit, rejected beyond.
    let string = |prefix: &[u8], len: usize, suffix: &[u8]| {
        let mut body = prefix.to_vec();
        body.extend(bytes(&VarInt(len as i32)));
        body.resize(body.len() + len, b'a');
        body.extend_from_slice(suffix);
        body
    };
    // Name of `hello`: 16.
    assert!(Serverbound::decode(&string(&[0], 16, &[0; 16])).is_ok());
    assert_eq!(
        Serverbound::decode(&string(&[0], 17, &[0; 16])),
        too_long(17, 16)
    );
    // Cookie: 5120 bytes.
    let cookie = [4, 1, b'a', 1];
    assert!(Serverbound::decode(&string(&cookie, 5120, &[])).is_ok());
    assert_eq!(
        Serverbound::decode(&string(&cookie, 5121, &[])),
        too_long(5121, 5120)
    );
    // Custom content: 1 MiB, in both directions.
    let mut answer = vec![2, 0];
    answer.resize(2 + login::MAX_QUERY_PAYLOAD, 0);
    assert!(Serverbound::decode(&answer).is_ok());
    answer.push(0);
    assert_eq!(Serverbound::decode(&answer), too_long(1_048_577, 1_048_576));
    let mut query = vec![4, 0, 1, b'a'];
    query.resize(4 + login::MAX_QUERY_PAYLOAD, 0);
    assert!(Clientbound::decode(&query).is_ok());
    query.push(0);
    assert_eq!(Clientbound::decode(&query), too_long(1_048_577, 1_048_576));
    // `serverId`: 20. Disconnect: 262144.
    let server_id = [1, 0, 0, 0, 0, 0, 0, 0, 0];
    assert!(Clientbound::decode(&string(&server_id, 20, &[0, 0])).is_ok());
    assert_eq!(
        Clientbound::decode(&string(&server_id, 21, &[0, 0])),
        too_long(21, 20)
    );
    assert!(Clientbound::decode(&string(&[0], 262_144, &[])).is_ok());
    assert_eq!(
        Clientbound::decode(&string(&[0], 262_145, &[])),
        too_long(262_145, 262_144)
    );
}

#[test]
fn public_key_and_property_limits_match_vanilla() {
    // `byteArray(256 + 128)`, in both `key` packets.
    let serverbound_key = |len: usize| {
        let mut body = vec![1];
        body.extend(bytes(&VarInt(len as i32)));
        body.resize(body.len() + len + 32, 0);
        body
    };
    assert!(Serverbound::decode(&serverbound_key(384)).is_ok());
    assert_eq!(
        Serverbound::decode(&serverbound_key(385)),
        too_long(385, 384)
    );
    let clientbound_key = |len: usize| {
        let mut body = vec![1, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        body.extend(bytes(&VarInt(len as i32)));
        body.resize(body.len() + len + 1, 0);
        body
    };
    assert!(Clientbound::decode(&clientbound_key(384)).is_ok());
    assert_eq!(
        Clientbound::decode(&clientbound_key(385)),
        too_long(385, 384)
    );

    // One property: name, value then signature.
    let property = |lengths: [usize; 3]| {
        let mut rest = vec![1];
        for (field, len) in lengths.into_iter().enumerate() {
            if field == 2 {
                rest.push(1); // Signature present.
            }
            rest.extend(bytes(&VarInt(len as i32)));
            rest.resize(rest.len() + len, b'a');
        }
        rest.extend([0; 17]);
        login_finished(&rest)
    };
    let max = [64, 32767, 1024];
    assert!(Clientbound::decode(&property(max)).is_ok());
    for field in 0..3 {
        let mut lengths = max;
        lengths[field] += 1;
        assert_eq!(
            Clientbound::decode(&property(lengths)),
            too_long(max[field] + 1, max[field])
        );
    }
}

/// `readIdentifier` accepts 32767 units without a namespace; the full form then exceeds the limit
/// that `writeIdentifier` imposes.
#[test]
fn longest_identifier_without_namespace_decodes_like_vanilla() {
    let mut body = vec![5, 0xff, 0xff, 0x01];
    body.resize(body.len() + 32767, b'a');
    let packet = Clientbound::decode(&body).unwrap();
    assert_eq!(packet.encode(&mut Vec::new()), too_long(32777, 32767));
}

#[test]
fn malformed_bodies_are_refused() {
    // Extra bytes after a packet with no fields.
    assert_eq!(Serverbound::decode(&[3, 0]), Err(Error::TrailingBytes(1)));
    assert_eq!(Serverbound::decode(&[6]), Err(Error::UnknownPacket(6)));
    assert_eq!(Clientbound::decode(&[7]), Err(Error::UnknownPacket(7)));
    // Digest of 31 then 33 bytes.
    let mut key = vec![1, 0];
    key.resize(2 + 31, 0);
    assert_eq!(Serverbound::decode(&key), Err(Error::UnexpectedEnd));
    key.extend([0, 0]);
    assert_eq!(Serverbound::decode(&key), Err(Error::TrailingBytes(1)));
}

/// The fields of the `key` packets fit with `crypto`, which rejects the malformed key that decoding
/// lets through.
#[test]
fn key_packets_fit_the_exchange() {
    let mut rotation = KeyRotation::new(std::time::Duration::ZERO).unwrap();
    let exchange = rotation.exchange(779, true).unwrap();
    let sent = bytes(&Clientbound::Key(clientbound::Key {
        salt: exchange.salt(),
        server_id: text(SERVER_NAME),
        public_key: ByteArray(exchange.public_key()),
        should_authenticate: true,
    }));
    assert!(Clientbound::decode(&sent).is_ok());

    let mut body = vec![1, 1, 0];
    body.extend([0; 32]);
    let Ok(Serverbound::Key(key)) = Serverbound::decode(&body) else {
        panic!("key packet rejected");
    };
    let refused = exchange.finish(key.public_key.0, "Notch", &key.signature);
    assert_eq!(refused.err(), Some(CryptoError::InvalidPublicKey));
}
