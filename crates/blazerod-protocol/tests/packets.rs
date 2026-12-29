//! Reference bytes produced by the vanilla 26.4.1 codecs (`HandshakeProtocols`, `StatusProtocols`,
//! `LegacyQueryHandler`), run by a Java program outside the repository.

use blazerod_protocol::handshake::{self, ClientIntent, Intention};
use blazerod_protocol::legacy::LegacyPing;
use blazerod_protocol::ping::{PingRequest, PongResponse};
use blazerod_protocol::status::{
    self, PlayerSample, Players, ServerStatus, StatusRequest, StatusResponse, Version,
};
use blazerod_protocol::{Encode, Error, McString, Uuid, VarInt};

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

fn intention(protocol: i32, host: &str, port: u16, intent: ClientIntent) -> Intention<'_> {
    Intention {
        protocol_version: VarInt(protocol),
        host_name: McString(host.into()),
        port,
        intent,
    }
}

#[test]
fn handshake_matches_vanilla() {
    use ClientIntent::{Login, Status, Transfer};
    let cases = [
        (
            "008b06096c6f63616c686f737463dd01",
            intention(779, "localhost", 25565, Status),
        ),
        (
            "008b06096c6f63616c686f737463dd02",
            intention(779, "localhost", 25565, Login),
        ),
        (
            "008b06096c6f63616c686f737463dd03",
            intention(779, "localhost", 25565, Transfer),
        ),
        (
            "00ffffffff0f0768c3a9f09f9880ffff01",
            intention(-1, "hé😀", 65535, Status),
        ),
    ];
    for (hex, packet) in cases {
        let packet = handshake::Serverbound::Intention(packet);
        assert_eq!(bytes(&packet), unhex(hex));
        assert_eq!(handshake::Serverbound::decode(&unhex(hex)), Ok(packet));
    }
}

#[test]
fn host_name_is_borrowed() {
    let body = unhex("008b06096c6f63616c686f737463dd01");
    let handshake::Serverbound::Intention(packet) = handshake::Serverbound::decode(&body).unwrap();
    assert!(matches!(packet.host_name.0, std::borrow::Cow::Borrowed(_)));
}

#[test]
fn status_and_ping_match_vanilla() {
    let request = status::Serverbound::StatusRequest(StatusRequest {});
    let ping = status::Serverbound::PingRequest(PingRequest {
        time: 0x0102_0304_0506_0708,
    });
    for (hex, packet) in [("00", request), ("010102030405060708", ping)] {
        assert_eq!(bytes(&packet), unhex(hex));
        assert_eq!(status::Serverbound::decode(&unhex(hex)), Ok(packet));
    }
    let pong = status::Clientbound::PongResponse(PongResponse { time: -2 });
    assert_eq!(bytes(&pong), unhex("01fffffffffffffffe"));
    assert_eq!(
        status::Clientbound::decode(&unhex("01fffffffffffffffe")),
        Ok(pong)
    );
}

#[test]
fn malformed_packets_are_refused_like_vanilla() {
    use status::Serverbound;
    assert_eq!(Serverbound::decode(&[2]), Err(Error::UnknownPacket(2)));
    let negative = [0xff, 0xff, 0xff, 0xff, 0x0f];
    assert_eq!(
        Serverbound::decode(&negative),
        Err(Error::UnknownPacket(-1))
    );
    assert_eq!(Serverbound::decode(&[0, 0]), Err(Error::TrailingBytes(1)));
    assert_eq!(Serverbound::decode(&[]), Err(Error::UnexpectedEnd));
    for id in [0, 4] {
        let body = [0, 0, 0, 0, 0, id];
        let error = Error::UnknownIntent(id.into());
        assert_eq!(handshake::Serverbound::decode(&body), Err(error));
    }
    let long = "x".repeat(1025);
    let packet = intention(779, &long, 1, ClientIntent::Status);
    let error = Error::TooLong {
        len: 1025,
        max: 1024,
    };
    assert_eq!(packet.encode(&mut Vec::new()), Err(error));
}

fn response(json: &str) -> status::Clientbound<'_> {
    let json = McString(json.into());
    status::Clientbound::StatusResponse(StatusResponse { json })
}

fn full_status() -> ServerStatus {
    let player = |id: u128, name: &str| PlayerSample {
        id: Uuid(id),
        name: name.to_owned(),
    };
    ServerStatus {
        description:
            "A <b> & 'c' = \"d\" \\ \n\t\u{8}\u{c}\r\u{1}\u{1f}\u{7f}\u{2028}\u{2029} §aé😀/"
                .to_owned(),
        players: Some(Players {
            max: 20,
            online: 2,
            sample: vec![
                player(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210, "Alex"),
                player(0, "Anonymous Player"),
            ],
        }),
        version: Some(version()),
        favicon: Some(vec![1, 2, 3, 4, 251]),
        enforces_secure_chat: true,
        contact: Some("a@b.c".to_owned()),
    }
}

fn version() -> Version {
    Version {
        name: "26.4.1".to_owned(),
        protocol: 779,
    }
}

const FULL: &str = "0088037b226465736372697074696f6e223a2241203c623e202620276327203d205c22645c22205c5c205c6e5c745c625c665c725c75303030315c75303031667f5c75323032385c753230323920c2a761c3a9f09f98802f222c22706c6179657273223a7b226d6178223a32302c226f6e6c696e65223a322c2273616d706c65223a5b7b226964223a2230313233343536372d383961622d636465662d666564632d626139383736353433323130222c226e616d65223a22416c6578227d2c7b226964223a2230303030303030302d303030302d303030302d303030302d303030303030303030303030222c226e616d65223a22416e6f6e796d6f757320506c61796572227d5d7d2c2276657273696f6e223a7b226e616d65223a2232362e342e31222c2270726f746f636f6c223a3737397d2c2266617669636f6e223a22646174613a696d6167652f706e673b6261736536342c415149444250733d222c22656e666f7263657353656375726543686174223a747275652c22636f6e74616374223a226140622e63227d";

/// Default `motd`, empty list, empty favicon and contact.
const EMPTY_SAMPLE: &str = "009f017b226465736372697074696f6e223a2241204d696e65637261667420536572766572222c22706c6179657273223a7b226d6178223a32302c226f6e6c696e65223a307d2c2276657273696f6e223a7b226e616d65223a2232362e342e31222c2270726f746f636f6c223a3737397d2c2266617669636f6e223a22646174613a696d6167652f706e673b6261736536342c222c22636f6e74616374223a22227d";

#[test]
fn status_response_matches_vanilla() {
    let empty_sample = ServerStatus {
        description: "A Minecraft Server".to_owned(),
        players: Some(Players {
            max: 20,
            online: 0,
            sample: Vec::new(),
        }),
        version: Some(version()),
        favicon: Some(Vec::new()),
        contact: Some(String::new()),
        ..ServerStatus::default()
    };
    let cases = [
        (FULL, full_status()),
        (EMPTY_SAMPLE, empty_sample),
        ("00027b7d", ServerStatus::default()),
    ];
    for (hex, status) in cases {
        let json = status.to_json();
        let packet = response(&json);
        assert_eq!(bytes(&packet), unhex(hex));
        assert_eq!(status::Clientbound::decode(&unhex(hex)), Ok(packet));
    }
}

#[test]
fn status_json_is_borrowed() {
    let body = unhex("00027b7d");
    let Ok(status::Clientbound::StatusResponse(response)) = status::Clientbound::decode(&body)
    else {
        panic!("status response expected");
    };
    assert!(matches!(response.json.0, std::borrow::Cow::Borrowed("{}")));
}

/// `java.util.Base64` over `len` bytes `i * 7 + 251`.
const BASE64: [(usize, &str); 6] = [
    (0, ""),
    (1, "+w=="),
    (2, "+wI="),
    (3, "+wIJ"),
    (
        64,
        "+wIJEBceJSwzOkFIT1ZdZGtyeYCHjpWco6qxuL/GzdTb4unw9/4FDBMaISgvNj1ES1JZYGdudXyDipGYn6attA==",
    ),
    (
        200,
        "+wIJEBceJSwzOkFIT1ZdZGtyeYCHjpWco6qxuL/GzdTb4unw9/4FDBMaISgvNj1ES1JZYGdudXyDipGYn6attLvCydDX3uXs8/oBCA8WHSQrMjlAR05VXGNqcXh/ho2Um6KpsLe+xczT2uHo7/b9BAsSGSAnLjU8Q0pRWF9mbXR7gomQl56lrLO6wcjP1t3k6/L5AAcOFRwjKjE4P0ZNVFtiaXB3foWMk5qhqK+2vcTL0tng5+71/AMKERgfJi00O0JJUFdeZWw=",
    ),
];

/// All values of the alphabet and the three paddings, against `java.util.Base64`.
#[test]
fn favicon_base64_matches_vanilla() {
    for (len, expected) in BASE64 {
        let status = ServerStatus {
            favicon: Some((0..len).map(|i| (i * 7 + 251) as u8).collect()),
            ..ServerStatus::default()
        };
        let json = format!(r#"{{"favicon":"data:image/png;base64,{expected}"}}"#);
        assert_eq!(status.to_json(), json);
    }
}

#[test]
fn status_json_over_the_limit_is_refused() {
    let status = ServerStatus {
        description: "x".repeat(32760),
        ..ServerStatus::default()
    };
    let json = status.to_json();
    let error = Error::TooLong {
        len: 32778,
        max: 32767,
    };
    assert_eq!(response(&json).encode(&mut Vec::new()), Err(error.clone()));
    // The same text, received: VarInt prefix 32778.
    let mut body = vec![0, 0x8a, 0x80, 0x02];
    body.extend_from_slice(json.as_bytes());
    assert_eq!(status::Clientbound::decode(&body), Err(error));
}

#[test]
fn legacy_ping_matches_vanilla() {
    let v16 = |host: &str, port| LegacyPing::V1_6 {
        host: host.to_owned(),
        port,
    };
    let beta = "ff000b0041002000e90020d83dde0000a7003300a700320030";
    let modern = "ff001900a700310000003100320037000000320036002e0034002e003100000041002000e90020d83dde0000000033000000320030";
    let cases = [
        ("fe", LegacyPing::Beta, beta),
        ("fe01", LegacyPing::V1_4, modern),
        (
            "fe01fa000b004d0043007c00500069006e00670048006f0073007400114e00050068006f0073007400e9000063dd",
            v16("hosté", 25565),
            modern,
        ),
        (
            "fe01fa000b004d0043007c00500069006e00670048006f0073007400097f00010068ffffffff",
            v16("h", -1),
            modern,
        ),
        // The accepted boundary values: protocol 73, port 65535.
        (
            "fe01fa000b004d0043007c00500069006e00670048006f00730074000949000100680000ffff",
            v16("h", 65535),
            modern,
        ),
    ];
    for (request, ping, answer) in cases {
        assert_eq!(LegacyPing::parse(&unhex(request)), Some(ping.clone()));
        let response = ping.response("A é 😀", "26.4.1", 3, 20).unwrap();
        assert_eq!(response, unhex(answer));
    }
    // Vanilla treats these beginnings as a normal connection.
    for request in [
        "",
        "10",
        "fe02",
        "fe01fb",
        "fe01fa000b004d",
        "fe01faffff",
        "fe01fa000100610000",
        // Complete message on the channel `MC|PingHosT`, then with identifier 0xFB.
        "fe01fa000b004d0043007c00500069006e00670048006f007300540009490001006800000001",
        "fe01fb000b004d0043007c00500069006e00670048006f007300740009490001006800000001",
        "fe01fa000b004d0043007c00500069006e00670048006f0073007400097f0001006800010000",
        "fe01fa000b004d0043007c00500069006e00670048006f007300740009480001006800000001",
        "fe01fa000b004d0043007c00500069006e00670048006f0073007400094e000100680000000100",
    ] {
        assert_eq!(LegacyPing::parse(&unhex(request)), None, "{request}");
    }
}
