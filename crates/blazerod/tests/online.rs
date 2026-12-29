//! The login with `online-mode=true`, against a stand-in for Mojang's services. Release
//! builds cannot be pointed at it.
#![cfg(debug_assertions)]

use crate::common;
use blazerod_text::english_message;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aes::Aes128;
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::rsa::KeyPair;
use aws_lc_rs::signature::RSA_PKCS1_SHA256;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use blazerod_protocol::common::serverbound::{ChatVisibility, ClientInformation};
use blazerod_protocol::configuration;
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::login::serverbound::{Hello, Key, LoginAcknowledged, OptionsApplied};
use blazerod_protocol::login::{Clientbound, Serverbound};
use blazerod_protocol::ping::PingRequest;
use blazerod_protocol::play::clientbound::PackedSignature;
use blazerod_protocol::play::serverbound::{
    ArgumentSignature, Chat, ChatCommand, ChatCommandSigned,
};
use blazerod_protocol::signed_chat::SignedMessage;
use blazerod_protocol::status::{self, StatusRequest};
use blazerod_protocol::{
    ByteArray, Encode, FrameDecoder, FrameEncoder, List, McString, PROTOCOL_VERSION, Uuid, VarInt,
    play,
};
use cfb8::cipher::{Array, BlockModeDecrypt, BlockModeEncrypt};

use crate::common::client::{
    assert_registries, assert_start, client_information, finish, known, packs,
};
use crate::common::client_crypto::{Secrets, X509, secrets};
use crate::common::service::{Service, address, response};
use crate::common::watch::Watch;
use crate::common::{DISCOVERY, Server, frame, intention, read_to_close};

const PROFILE: &str = r#"{"id":"069a79f444e94726a5befca90e38aaf5","properties":[{"name":"textures","value":"dg==","signature":"cw=="}]}"#;
/// See `src/network/profile_key/tests.rs`.
const VECTORS: &str = include_str!("chat_sessions.txt");
const ID: Uuid = Uuid(0x069a79f4_44e9_4726_a5be_fca90e38aaf5);

fn start(name: &str, settings: &str, service: &Service) -> Server {
    let mut command = common::blazerod();
    command.env(DISCOVERY, &service.url);
    // `Proxy.NO_PROXY`: a proxy of the environment, where nothing listens, is not asked.
    command.env("http_proxy", "http://127.0.0.1:9");
    let dir = Server::directory(name, settings);
    Server::spawn(command, dir)
}

/// A client on the loopback, which encrypts once told to.
struct Client {
    stream: TcpStream,
    decoder: FrameDecoder,
    encryptor: Option<cfb8::Encryptor<Aes128>>,
    decryptor: Option<cfb8::Decryptor<Aes128>>,
    watch: Watch,
}

impl Client {
    fn connect(server: &Server, name: &str) -> Self {
        let mut client = Self {
            stream: server.connect(),
            decoder: FrameDecoder::default(),
            encryptor: None,
            decryptor: None,
            watch: Watch::new(server, name),
        };
        let hello = Serverbound::Hello(Hello {
            name: McString(name.into()),
            profile_id: Uuid(1),
        });
        let login = intention(PROTOCOL_VERSION, ClientIntent::Login, "localhost");
        client.send(&[login, frame(&hello)].concat());
        client
    }

    fn send(&mut self, bytes: &[u8]) {
        let mut bytes = bytes.to_vec();
        if let Some(encryptor) = &mut self.encryptor {
            encryptor.encrypt_blocks(Array::cast_slice_from_core_mut(
                bytes.as_chunks_mut::<1>().0,
            ));
        }
        self.stream.write_all(&bytes).unwrap();
    }

    /// The next packet, or `None` once the server has closed.
    fn next(&mut self, compression: Option<usize>) -> Option<Vec<u8>> {
        match self.receive(compression) {
            Ok(body) => Some(body),
            Err(None) => None,
            Err(Some(error)) => panic!("{}", self.watch.report(Some(&error))),
        }
    }

    /// The next packet, which is waited for.
    #[track_caller]
    fn packet(&mut self, compression: Option<usize>) -> Vec<u8> {
        match self.receive(compression) {
            Ok(body) => body,
            Err(error) => panic!("{}", self.watch.report(error.as_ref())),
        }
    }

    fn receive(&mut self, compression: Option<usize>) -> Result<Vec<u8>, Option<io::Error>> {
        loop {
            if let Some(body) = self.decoder.next_packet(compression).unwrap() {
                self.watch.heard(&body);
                return Ok(body.into_owned());
            }
            let mut buffer = [0; 4096];
            let length = self.stream.read(&mut buffer)?;
            if length == 0 {
                return Err(None);
            }
            let received = &mut buffer[..length];
            if let Some(decryptor) = &mut self.decryptor {
                decryptor.decrypt_blocks(Array::cast_slice_from_core_mut(
                    received.as_chunks_mut::<1>().0,
                ));
            }
            self.decoder.push(received);
        }
    }

    /// Reads `key`, and returns what answers it.
    fn exchange(&mut self, name: &str) -> Secrets {
        let body = self.packet(None);
        let Ok(Clientbound::Key(key)) = Clientbound::decode(&body) else {
            panic!("not key: {body:?}");
        };
        assert_eq!(key.server_id.0, "server");
        assert!(key.should_authenticate);
        assert!(key.public_key.0.starts_with(X509));
        secrets(name, key.salt, key.public_key.0)
    }

    fn send_key(&mut self, secrets: &Secrets) {
        self.send(&key(&secrets.public_key, secrets.integrity));
    }

    /// Reads `apply_options`, answers it, and encrypts from then on.
    fn encrypt(&mut self, secrets: Secrets) {
        let body = self.packet(None);
        let Ok(Clientbound::ApplyOptions(apply)) = Clientbound::decode(&body) else {
            panic!("not apply_options: {body:?}");
        };
        assert_eq!(apply.options, 1);
        self.send(&frame(&Serverbound::OptionsApplied(OptionsApplied {})));
        self.encryptor = Some(secrets.encryptor);
        self.decryptor = Some(secrets.decryptor);
    }

    /// The reason of the `login_disconnect` that is all that is left.
    fn refusal(&mut self) -> String {
        let body = self.packet(None);
        let Ok(Clientbound::LoginDisconnect(packet)) = Clientbound::decode(&body) else {
            panic!("not a disconnect: {body:?}");
        };
        let reason = packet.reason.0.into_owned();
        assert_eq!(self.next(None), None);
        reason
    }
}

fn key(public_key: &[u8], signature: [u8; 32]) -> Vec<u8> {
    frame(&Serverbound::Key(Key {
        public_key: ByteArray(public_key),
        signature,
    }))
}

fn translated(key: &str) -> String {
    format!(r#"{{"translate":"{key}"}}"#)
}

fn internal(error: &str) -> String {
    format!(r#"{{"translate":"disconnect.genericReason","with":["Internal Exception: {error}"]}}"#)
}

fn illegal(what: &str) -> String {
    internal(&format!("java.lang.IllegalStateException: {what}"))
}

#[test]
fn a_verified_player_logs_in_encrypted() {
    for (threshold, prevent) in [(Some(256), false), (Some(0), true), (None, false)] {
        let service = Service::start(|_| response(200, PROFILE));
        let setting = threshold.map_or(-1, |t| t as i32);
        let settings =
            format!("network-compression-threshold={setting}\nprevent-proxy-connections={prevent}");
        let mut server = start(&format!("online-{setting}"), &settings, &service);
        assert!(!server.startup.contains("OFFLINE"), "{}", server.startup);
        // Nothing may tell the owner to turn the verification off.
        assert!(
            !server.startup.contains("online-mode=false"),
            "{}",
            server.startup
        );
        let mut client = Client::connect(&server, "Notch");
        let secrets = client.exchange("Notch");
        client.send_key(&secrets);
        let hash = secrets.server_hash.clone();
        client.encrypt(secrets);
        if let Some(threshold) = threshold {
            let body = client.packet(None);
            let Ok(Clientbound::SetupCompression(setup)) = Clientbound::decode(&body) else {
                panic!("not setup_compression: {body:?}");
            };
            assert_eq!(setup.threshold, VarInt(threshold as i32));
        }
        let body = client.packet(None);
        let Ok(Clientbound::LoginFinished(finished)) = Clientbound::decode(&body) else {
            panic!("not login_finished: {body:?}");
        };
        assert_eq!(finished.profile.id, ID);
        assert_eq!(finished.profile.name.0, "Notch");
        let textures = &finished.profile.properties.0[0];
        assert_eq!(textures.name.0, "textures");
        assert_eq!(textures.value.0, "dg==");
        assert_eq!(textures.signature.as_ref().unwrap().0, "cw==");
        assert_eq!(finished.options, if threshold.is_some() { 2 } else { 0 });
        // The configuration goes on, encrypted both ways: its registries are large.
        client.send(&frame(&Serverbound::LoginAcknowledged(
            LoginAcknowledged {},
        )));
        client.stream.shutdown(Shutdown::Write).unwrap();
        let mut packets = 0;
        while let Some(body) = client.next(threshold) {
            configuration::Clientbound::decode(&body).unwrap();
            packets += 1;
        }
        assert!(packets >= 3, "{packets}");
        let ip = if prevent { "ip=127.0.0.1&" } else { "" };
        // Among the discoveries, of the login and of the keys asked for at the start.
        let joined = service.lines();
        let joined: Vec<_> = joined
            .iter()
            .filter(|line| line.contains("/hasJoined"))
            .collect();
        assert_eq!(
            joined,
            [&format!(
                "GET /hasJoined?{ip}serverId={hash}&username=Notch HTTP/1.1"
            )]
        );
        server.read_until(|line| {
            line.contains("[User Authenticator #1/INFO]: UUID of player Notch is 069a79f4-44e9")
        });
        server.read_until(|line| {
            line.contains("Notch (069a79f4-44e9-4726-a5be-fca90e38aaf5) lost connection")
        });
        server.stop();
    }
}

/// Services which let Notch in and give the key of the vectors, which makes a profile key
/// required to talk.
fn services_with_keys() -> Service {
    let key = VECTORS
        .lines()
        .find_map(|line| line.strip_prefix("services "));
    let hex = key.unwrap().trim().as_bytes();
    let byte = |pair: &[u8]| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
    let key = STANDARD.encode(hex.chunks(2).map(byte).collect::<Vec<u8>>());
    Service::raw(move |base, line| {
        if line.starts_with("GET /discovery ") {
            let both = address(base).replace(
                r#""discovery":{"#,
                &format!(
                    r#""discovery":{{"authentication":{{"endpoints":{{"getPublicKeys":{{"uri":"{base}/publickeys"}}}}}},"#
                ),
            );
            response(200, &both)
        } else if line.starts_with("GET /publickeys ") {
            let set = format!(r#"{{"playerCertificateKeys":[{{"publicKey":"{key}"}}]}}"#);
            response(200, &set)
        } else {
            response(200, PROFILE)
        }
    })
}

/// Logs in and goes through the configuration, to what the game says.
fn enter(server: &Server, name: &str) -> Client {
    enter_showing(server, name, ChatVisibility::Full)
}

fn information(chat_visibility: ChatVisibility) -> ClientInformation<'static> {
    let configuration::Serverbound::ClientInformation(mut information) =
        client_information("en_us")
    else {
        unreachable!("`client_information` makes that packet");
    };
    information.chat_visibility = chat_visibility;
    information
}

/// `enter`, by a client whose options show this much of the chat.
fn enter_showing(server: &Server, name: &str, chat: ChatVisibility) -> Client {
    let mut client = Client::connect(server, name);
    let secrets = client.exchange(name);
    client.send_key(&secrets);
    client.encrypt(secrets);
    // `set_compression` and `login_finished`.
    client.packet(None);
    client.packet(None);
    client.send(&frame(&Serverbound::LoginAcknowledged(
        LoginAcknowledged {},
    )));
    let threshold = Some(256);
    let information = configuration::Serverbound::ClientInformation(information(chat));
    for packet in [information, packs(known()), finish()] {
        let finishes = matches!(packet, configuration::Serverbound::FinishConfiguration(_));
        if finishes {
            // Sent only once the server has asked for it.
            loop {
                let body = client.packet(threshold);
                let packet = configuration::Clientbound::decode(&body).unwrap();
                if matches!(packet, configuration::Clientbound::FinishConfiguration(_)) {
                    break;
                }
            }
        }
        let mut body = Vec::new();
        packet.encode(&mut body).unwrap();
        let mut bytes = Vec::new();
        FrameEncoder::default()
            .encode(&body, threshold, &mut bytes)
            .unwrap();
        client.send(&bytes);
    }
    client
}

/// Past the configuration, encrypted and compressed: the player is in the world under the
/// identity the service gave, and keeps it.
#[test]
fn a_verified_player_enters_the_world_with_its_textures() {
    let service = services_with_keys();
    let mut server = start("online-enters", "view-distance=2", &service);
    let mut client = enter(&server, "Notch");
    let threshold = Some(256);
    let (mut listed, mut placed) = (false, false);
    while !(listed && placed) {
        let body = client.packet(threshold);
        match play::Clientbound::decode(&body) {
            // The list of those already there comes first, empty here.
            Ok(play::Clientbound::PlayerInfoUpdate(update)) if !update.players.is_empty() => {
                let own = &update.players[0];
                assert_eq!((own.id, own.name.0.as_ref()), (ID, "Notch"));
                let textures = &own.properties.0[0];
                assert_eq!(textures.name.0, "textures");
                assert_eq!(textures.value.0, "dg==");
                assert_eq!(textures.signature.as_ref().unwrap().0, "cw==");
                listed = true;
            }
            Ok(play::Clientbound::LevelChunkWithLight(_)) => placed = true,
            _ => {}
        }
    }
    let mut body = Vec::new();
    let chat = play::Serverbound::Chat(Chat {
        message: McString("hi".into()),
        timestamp: 0,
        salt: 0,
        signature: None,
        offset: VarInt(0),
        acknowledged: [0; 3],
        checksum: 0,
    });
    chat.encode(&mut body).unwrap();
    let mut bytes = Vec::new();
    FrameEncoder::default()
        .encode(&body, threshold, &mut bytes)
        .unwrap();
    client.send(&bytes);
    let refusal = "Failed to update secure chat state for Notch";
    server.read_until(|line| line.contains(refusal));
    client.stream.shutdown(Shutdown::Write).unwrap();
    server.read_until(|line| line.contains("Notch lost connection"));
    server.stop();
}

/// Without services, which every build can be told, nobody is let in. This runs a debug
/// build; `discovery_url` has the rule of the others.
#[test]
fn without_services_nobody_is_let_in() {
    let mut command = common::blazerod();
    command.env(DISCOVERY, "");
    let mut server = Server::spawn(command, Server::directory("online-none", ""));
    let mut client = Client::connect(&server, "Notch");
    let secrets = client.exchange("Notch");
    client.send_key(&secrets);
    assert_eq!(
        client.refusal(),
        translated("multiplayer.disconnect.authservers_down")
    );
    server.read_until(|line| line.contains("Couldn't verify username"));
    server.stop();
}

#[test]
fn offline_mode_is_announced() {
    let server = Server::start("offline-warning", "online-mode=false");
    for line in [
        "**** SERVER IS RUNNING IN OFFLINE/INSECURE MODE!",
        "The server will make no attempt to authenticate usernames. Beware.",
        "While this makes the game possible to play without internet access, it also opens up the ability for hackers to connect with any username they choose.",
        "To change this, set \"online-mode\" to \"true\" in the server.properties file.",
    ] {
        assert!(
            server.startup.contains(&format!("WARN]: {line}")),
            "{}",
            server.startup
        );
    }
}

#[test]
fn an_unverified_player_is_refused() {
    for (reply, key, log) in [
        (
            response(204, ""),
            "unverified_username",
            "Username 'Notch' tried to join with an invalid session",
        ),
        (
            response(200, r#"{"id":"x"}"#),
            "unverified_username",
            "tried to join with an invalid session",
        ),
        (
            response(503, ""),
            "authservers_down",
            "Couldn't verify username because servers are unavailable",
        ),
    ] {
        let service = Service::start(move |_| reply.clone());
        let mut server = start(&format!("online-{key}-{}", log.len()), "", &service);
        let mut client = Client::connect(&server, "Notch");
        let secrets = client.exchange("Notch");
        client.send_key(&secrets);
        let expected = translated(&format!("multiplayer.disconnect.{key}"));
        assert_eq!(client.refusal(), expected);
        server.read_until(|line| line.contains(log));
        server.stop();
    }
}

#[test]
fn a_faulty_exchange_is_refused_without_asking() {
    let service = Service::start(|_| response(200, PROFILE));
    let mut server = start("online-faults", "", &service);
    let undecodable = internal(
        "io.netty.handler.codec.DecoderException: Failed to decode packet \
         'serverbound/minecraft:key'",
    );
    let mut small_order = [0; 44];
    small_order[..12].copy_from_slice(X509);
    type Fault = fn(Secrets) -> Vec<u8>;
    let faults: [(Fault, String); 7] = [
        (
            |s| {
                let mut signature = s.integrity;
                signature[31] ^= 1;
                key(&s.public_key, signature)
            },
            illegal("Protocol error"),
        ),
        (
            |s| key(&s.public_key[..43], s.integrity),
            undecodable.clone(),
        ),
        (|s| key(&[0; 44], s.integrity), undecodable.clone()),
        (
            |_| frame(&Serverbound::OptionsApplied(OptionsApplied {})),
            illegal("Unexpected acknowledgement packet"),
        ),
        (
            |_| frame(&Serverbound::LoginAcknowledged(LoginAcknowledged {})),
            illegal("Unexpected login acknowledgement packet"),
        ),
        (
            |_| {
                frame(&Serverbound::Hello(Hello {
                    name: McString("Notch".into()),
                    profile_id: Uuid(1),
                }))
            },
            illegal("Unexpected hello packet"),
        ),
        (|_| vec![6, 0xff, 0xff, 0xff, 0xff, 0xff, 1], {
            internal(
                "io.netty.handler.codec.DecoderException: java.lang.RuntimeException: VarInt too big",
            )
        }),
    ];
    for (number, (fault, expected)) in faults.into_iter().enumerate() {
        let mut client = Client::connect(&server, "Notch");
        let secrets = client.exchange("Notch");
        client.send(&fault(secrets));
        // An acknowledgement turns compression on before it is looked at.
        let compression = (number == 4).then_some(256);
        let body = client.packet(compression);
        let Ok(Clientbound::LoginDisconnect(packet)) = Clientbound::decode(&body) else {
            panic!("not a disconnect: {body:?}");
        };
        assert_eq!(packet.reason.0, expected, "{number}");
    }
    // A point of small order.
    let mut client = Client::connect(&server, "Notch");
    let secrets = client.exchange("Notch");
    client.send(&key(&small_order, secrets.integrity));
    assert_eq!(client.refusal(), illegal("Protocol error"));
    // A second key, in the same write as the first.
    let mut client = Client::connect(&server, "Notch");
    let secrets = client.exchange("Notch");
    let one = key(&secrets.public_key, secrets.integrity);
    client.send(&[one.clone(), one].concat());
    assert_eq!(client.refusal(), illegal("Unexpected key packet"));
    // Only the last one got as far as the question.
    assert!(service.lines().len() <= 2, "{:?}", service.lines());
    server.read_until(|line| line.contains("Signature mismatch, potential tampering detected!"));
    server.stop();
}

#[test]
fn packets_out_of_turn_around_the_answer_are_refused() {
    // Says nothing for a session, until the server gives up.
    let service = Service::start(|line| match line.ends_with("username=slow HTTP/1.1") {
        true => String::new(),
        false => response(200, PROFILE),
    });
    let mut server = start("online-turns", "network-compression-threshold=-1", &service);

    // While the service is asked.
    let mut client = Client::connect(&server, "slow");
    let secrets = client.exchange("slow");
    client.send_key(&secrets);
    client.send(&frame(&Serverbound::OptionsApplied(OptionsApplied {})));
    assert_eq!(
        client.refusal(),
        illegal("Unexpected acknowledgement packet")
    );

    // A client that leaves is not waited for.
    let mut client = Client::connect(&server, "slow");
    let secrets = client.exchange("slow");
    client.send_key(&secrets);
    client.stream.shutdown(Shutdown::Write).unwrap();
    assert!(read_to_close(&mut client.stream).is_empty());
    server.read_until(|line| {
        line.contains("slow (/127.0.0.1:")
            && line.contains(&english_message("disconnect.endOfStream", &[]))
    });

    // In the write of `options_applied`, before the key is set: as vanilla, before its tick.
    let mut client = Client::connect(&server, "Notch");
    let secrets = client.exchange("Notch");
    client.send_key(&secrets);
    client.packet(None);
    let glued = [
        frame(&Serverbound::OptionsApplied(OptionsApplied {})),
        frame(&Serverbound::LoginAcknowledged(LoginAcknowledged {})),
    ];
    client.send(&glued.concat());
    client.decryptor = Some(secrets.decryptor);
    // Encrypted, like all that follows `options_applied`.
    assert_eq!(
        client.refusal(),
        illegal("Unexpected login acknowledgement packet")
    );

    // A frame begun in the clear and ended encrypted, as vanilla's pipeline reads it.
    let mut client = Client::connect(&server, "Notch");
    let secrets = client.exchange("Notch");
    client.send_key(&secrets);
    client.packet(None);
    let applied = frame(&Serverbound::OptionsApplied(OptionsApplied {}));
    client.send(&[applied, vec![1]].concat());
    sleep(Duration::from_millis(200));
    client.encryptor = Some(secrets.encryptor);
    client.decryptor = Some(secrets.decryptor);
    client.send(&[3]);
    let body = client.packet(None);
    assert!(matches!(
        Clientbound::decode(&body),
        Ok(Clientbound::LoginFinished(_))
    ));
    server.stop();
}

/// Two players with chat sessions, and keys made by a Java program.
const CHAIN: &str = include_str!("signed_chain.txt");
const ALEX: Uuid = Uuid((5 << 64) | 6);

fn unhex(text: &str) -> Vec<u8> {
    let pair = |i| u8::from_str_radix(&text[i..i + 2], 16).unwrap();
    (0..text.len()).step_by(2).map(pair).collect()
}

fn vector(name: &str) -> Vec<u8> {
    let found = CHAIN.lines().find_map(|line| line.strip_prefix(name));
    unhex(found.unwrap().trim())
}

/// A player who signs what it says, as a client with a profile key does.
struct Signer {
    client: Client,
    id: Uuid,
    session: u128,
    key: KeyPair,
    index: i32,
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(since.as_millis()).unwrap()
}

impl Signer {
    fn enter(server: &Server, name: &str, id: Uuid) -> Self {
        Self::showing(server, name, id, ChatVisibility::Full)
    }

    fn showing(server: &Server, name: &str, id: Uuid, chat: ChatVisibility) -> Self {
        let client = enter_showing(server, name, chat);
        let mut signer = Self {
            client,
            id,
            session: 0,
            key: KeyPair::from_pkcs8(&vector(&format!("private {name} "))).unwrap(),
            index: 0,
        };
        signer.new_session(name);
        signer
    }

    /// Sends the chat session `name` of the vectors, and signs in it from its start.
    fn new_session(&mut self, name: &str) {
        let session = vector(&format!("session {name} "));
        self.session = u128::from_be_bytes(session[..16].try_into().unwrap());
        self.key = KeyPair::from_pkcs8(&vector(&format!("private {name} "))).unwrap();
        self.index = 0;
        let mut body = vec![
            u8::try_from(blazerod_data::packets::play::serverbound::CHAT_SESSION_UPDATE).unwrap(),
        ];
        body.extend(session);
        self.write(&body);
    }

    fn write(&mut self, body: &[u8]) {
        let mut bytes = Vec::new();
        FrameEncoder::default()
            .encode(body, Some(256), &mut bytes)
            .unwrap();
        self.client.send(&bytes);
    }

    fn sign(&mut self, content: &str, timestamp: i64, seen: &[[u8; 256]]) -> [u8; 256] {
        let payload = SignedMessage {
            sender: self.id.0,
            session: self.session,
            index: self.index,
            salt: 7,
            timestamp,
            content,
            last_seen: seen,
        }
        .payload();
        self.index += 1;
        let mut signature = [0; 256];
        let random = SystemRandom::new();
        self.key
            .sign(&RSA_PKCS1_SHA256, &random, &payload, &mut signature)
            .unwrap();
        signature
    }

    /// Says `content`, having read the signed messages `seen`, `new` of them since it last
    /// spoke: the update of a client's `LastSeenMessagesTracker`.
    fn say(&mut self, content: &str, seen: &[[u8; 256]], new: i32) -> [u8; 256] {
        self.say_at(now(), content, seen, new)
    }

    /// `say`, of a message written at `timestamp`.
    fn say_at(&mut self, timestamp: i64, content: &str, seen: &[[u8; 256]], new: i32) -> [u8; 256] {
        let signature = self.sign(content, timestamp, seen);
        let (offset, acknowledged, checksum) = update(seen, new);
        self.packet(play::Serverbound::Chat(Chat {
            message: McString(content.into()),
            timestamp,
            salt: 7,
            signature: Some(Box::new(signature)),
            offset,
            acknowledged,
            checksum,
        }));
        signature
    }

    fn packet(&mut self, packet: play::Serverbound) {
        let mut body = Vec::new();
        packet.encode(&mut body).unwrap();
        self.write(&body);
    }

    /// The next player message or system message holding `word`.
    fn read(&mut self, word: &str) -> Vec<u8> {
        loop {
            let body = self.client.packet(Some(256));
            let chat = matches!(
                play::Clientbound::decode(&body),
                Ok(play::Clientbound::PlayerChat(_) | play::Clientbound::SystemChat(_))
            );
            if chat && body.windows(word.len()).any(|w| w == word.as_bytes()) {
                return body;
            }
        }
    }

    /// The player message saying `word`, which must be `from`'s, signed, and name what it
    /// saw by the ids `seen` of the cache.
    fn hears(&mut self, word: &str, from: (Uuid, i32), signature: [u8; 256], seen: &[u8]) {
        let body = self.read(word);
        let Ok(play::Clientbound::PlayerChat(chat)) = play::Clientbound::decode(&body) else {
            panic!("not a player message: {body:?}");
        };
        assert_eq!((chat.sender, chat.index.0), from);
        assert_eq!(chat.signature, Some(signature));
        let ids = seen.iter().map(|&id| PackedSignature::Cached(id));
        assert_eq!(chat.last_seen.0, ids.collect::<Vec<_>>());
    }
}

/// The offset, the bits and the checksum of `LastSeenMessages.Update`: the newest message
/// is the last of the twenty.
fn update(seen: &[[u8; 256]], new: i32) -> (VarInt, [u8; 3], u8) {
    let bits: u32 = (20 - seen.len()..20).map(|i| 1 << i).sum();
    let hash = |s: &[u8; 256]| {
        s.iter()
            .fold(1_u32, |h, &b| h.wrapping_mul(31).wrapping_add(b.into()))
    };
    let sum = seen
        .iter()
        .fold(1_u32, |c, s| c.wrapping_mul(31).wrapping_add(hash(s)));
    let [a, b, c, _] = bits.to_le_bytes();
    (VarInt(new), [a, b, c], sum.to_le_bytes()[0].max(1))
}

/// A server with every default, whose services signed the keys of the vectors, and where
/// Notch is an operator. The service answers as long as it is kept.
fn signing_server(name: &str) -> (Server, Service) {
    signing_server_with(name, "view-distance=2")
}

fn signing_server_with(name: &str, settings: &str) -> (Server, Service) {
    let key = STANDARD.encode(vector("services "));
    let service = Service::raw(move |base, line| {
        if line.starts_with("GET /discovery ") {
            let both = address(base).replace(
                r#""discovery":{"#,
                &format!(
                    r#""discovery":{{"authentication":{{"endpoints":{{"getPublicKeys":{{"uri":"{base}/publickeys"}}}}}},"#
                ),
            );
            response(200, &both)
        } else if line.starts_with("GET /publickeys ") {
            let set = format!(r#"{{"playerCertificateKeys":[{{"publicKey":"{key}"}}]}}"#);
            response(200, &set)
        } else if line.contains("username=Alex") {
            response(200, r#"{"id":"00000000000000050000000000000006"}"#)
        } else {
            response(200, PROFILE)
        }
    });
    let mut command = common::blazerod();
    command.env(DISCOVERY, &service.url);
    let dir = Server::directory(name, settings);
    let ops = r#"[{"uuid":"069a79f4-44e9-4726-a5be-fca90e38aaf5","name":"Notch","level":4}]"#;
    std::fs::write(dir.join("ops.json"), ops).unwrap();
    (Server::spawn(command, dir), service)
}

const ENFORCED: &str = r#""enforcesSecureChat":true"#;

/// The status, asked for until it holds `word`.
fn status_until(server: &Server, word: &str) -> String {
    let mut request = intention(PROTOCOL_VERSION, ClientIntent::Status, "localhost");
    request.extend(frame(&status::Serverbound::StatusRequest(StatusRequest {})));
    request.extend(frame(&status::Serverbound::PingRequest(PingRequest {
        time: 0,
    })));
    let deadline = now() + 10_000;
    loop {
        let answer = String::from_utf8_lossy(&server.exchange(&request)).into_owned();
        if answer.contains(word) {
            return answer;
        }
        assert!(now() < deadline, "the status never holds {word}: {answer}");
        sleep(Duration::from_millis(50));
    }
}

/// `enforcesSecureChat` of the next `login` packet of the game.
fn announced_at_login(mut next: impl FnMut() -> Vec<u8>) -> bool {
    loop {
        let body = next();
        if let Ok(play::Clientbound::Login(login)) = play::Clientbound::decode(&body) {
            return login.enforces_secure_chat;
        }
    }
}

/// `enforceSecureProfile` of the dedicated server: the setting, online mode and the keys of
/// the services, each of which missing leaves secure chat unenforced.
#[test]
fn secure_chat_is_not_announced_as_enforced_unless_it_is() {
    // The setting, with the keys read: a message heard signed shows they are.
    let (mut server, _service) = signing_server_with(
        "online-not-enforced",
        "view-distance=2\nenforce-secure-profile=false",
    );
    let mut notch = Signer::enter(&server, "Notch", ID);
    let hello = notch.say("hello", &[], 0);
    notch.hears("hello", (ID, 0), hello, &[]);
    let mut alex = Signer::enter(&server, "Alex", ALEX);
    assert!(!announced_at_login(|| alex.client.packet(Some(256))));
    assert!(!status_until(&server, r#""online":2"#).contains(ENFORCED));
    server.stop();

    // The keys, which these services do not give.
    let service = Service::start(|_| response(200, PROFILE));
    let mut server = start("online-no-keys", "view-distance=2", &service);
    let mut client = enter(&server, "Notch");
    assert!(!announced_at_login(|| client.packet(Some(256))));
    assert!(!status_until(&server, r#""online":1"#).contains(ENFORCED));
    server.stop();

    // Online mode.
    let mut server = Server::start("offline-not-enforced", "online-mode=false\nview-distance=2");
    let mut client = common::client::Client::join(&server, Some(256), ClientIntent::Login);
    client.send(client_information("en_us"));
    assert_start(&mut client);
    client.send(packs(known()));
    assert_registries(&mut client, true);
    client.send(finish());
    assert!(!announced_at_login(|| client.packet()));
    assert!(!status_until(&server, r#""online":1"#).contains(ENFORCED));
    server.stop();
}

/// `enforce-secure-profile`, which is true unless said otherwise: what is not signed, chat or
/// the message of a command, is refused, and its sender told.
#[test]
fn what_is_not_signed_is_refused_unless_the_setting_says_otherwise() {
    for (setting, refused) in [("", true), ("enforce-secure-profile=false", false)] {
        let settings = format!("view-distance=2\n{setting}");
        let (mut server, _service) = signing_server_with("online-unsigned", &settings);
        if refused {
            status_until(&server, ENFORCED);
        }
        // A client without a profile key: no chat session.
        let mut client = enter(&server, "Notch");
        let send = |client: &mut Client, packet: play::Serverbound| {
            let mut body = Vec::new();
            packet.encode(&mut body).unwrap();
            let mut bytes = Vec::new();
            FrameEncoder::default()
                .encode(&body, Some(256), &mut bytes)
                .unwrap();
            client.send(&bytes);
        };
        let (offset, acknowledged, checksum) = update(&[], 0);
        let chat = play::Serverbound::Chat(Chat {
            message: McString("hello".into()),
            timestamp: now(),
            salt: 0,
            signature: None,
            offset,
            acknowledged,
            checksum,
        });
        send(&mut client, chat);
        let say = play::Serverbound::ChatCommand(ChatCommand {
            command: McString("say news".into()),
        });
        send(&mut client, say);
        let mut told = |word: &str| loop {
            let body = client.packet(Some(256));
            if body.windows(word.len()).any(|w| w == word.as_bytes()) {
                return;
            }
        };
        if refused {
            told("chat.disabled.missingProfileKey");
            told("chat.disabled.invalid_command_signature");
        } else {
            told("hello");
            told("news");
        }
        server.stop();
    }
}

/// With every default, two players who sign talk, and `say` keeps its signature.
#[test]
fn players_who_sign_talk_with_the_default_settings() {
    let (mut server, _service) = signing_server("online-chat");
    // The status says secure chat is enforced once the keys are read, with nobody there.
    status_until(&server, ENFORCED);
    let mut notch = Signer::enter(&server, "Notch", ID);
    let mut alex = Signer::enter(&server, "Alex", ALEX);
    // So does the login.
    assert!(announced_at_login(|| notch.client.packet(Some(256))));
    // Both are in the game.
    notch.read("Alex");

    let hello = notch.say("hello", &[], 0);
    alex.hears("hello", (ID, 0), hello, &[]);
    server.read_until(|line| line.ends_with(": <Notch> hello"));
    notch.hears("hello", (ID, 0), hello, &[]);
    // Each then signs what it has read.
    let reply = alex.say("reply", &[hello], 1);
    notch.hears("reply", (ALEX, 0), reply, &[0]);
    alex.hears("reply", (ALEX, 0), reply, &[0]);

    // A signed command: its argument takes its place in the chain.
    let timestamp = now();
    let seen = [hello, reply];
    let signature = notch.sign("news", timestamp, &seen);
    let (offset, acknowledged, checksum) = update(&seen, 2);
    notch.packet(play::Serverbound::ChatCommandSigned(ChatCommandSigned {
        command: McString("say news".into()),
        timestamp,
        salt: 7,
        signatures: List(vec![ArgumentSignature {
            name: McString("message".into()),
            signature,
        }]),
        offset,
        acknowledged,
        checksum,
    }));
    alex.hears("news", (ID, 1), signature, &[1, 0]);
    notch.hears("news", (ID, 1), signature, &[1, 0]);

    // A wrong signature: told to its sender alone, whose chain reads nothing more.
    let seen = [hello, reply, signature];
    let timestamp = now();
    let (offset, acknowledged, checksum) = update(&seen, 1);
    notch.packet(play::Serverbound::Chat(Chat {
        message: McString("forged".into()),
        timestamp,
        salt: 7,
        signature: Some(Box::new(hello)),
        offset,
        acknowledged,
        checksum,
    }));
    notch.read("chat.disabled.invalid_signature");
    notch.say("again", &seen, 0);
    notch.read("chat.disabled.chain_broken");
    // Alex goes on, and reads nothing of the two.
    let last = alex.say("last", &seen, 2);
    let next = loop {
        let body = alex.client.packet(Some(256));
        if let Ok(play::Clientbound::PlayerChat(chat)) = play::Clientbound::decode(&body) {
            break (chat.sender, chat.signature);
        }
    };
    assert_eq!(next, (ALEX, Some(last)));
    // Another session, whose key expires later, has a chain of its own, read from its
    // start.
    notch.new_session("NotchRenewed");
    let renewed = notch.say("renewed", &seen, 0);
    alex.hears("renewed", (ID, 0), renewed, &[3, 2, 1]);
    server.stop();
}

/// A message sent with the chat hidden is refused and takes no place in the chain, whether
/// the player joined so or hid the chat since. A message written too long ago is read, and
/// logged as not secure.
#[test]
fn a_hidden_chat_leaves_the_chain_as_it_was() {
    let (mut server, _service) = signing_server("online-hidden-chat");
    let mut alex = Signer::enter(&server, "Alex", ALEX);
    let mut notch = Signer::showing(&server, "Notch", ID, ChatVisibility::Hidden);
    alex.read("Notch");
    let shown = |chat| play::Serverbound::ClientInformation(information(chat));

    notch.say("unseen", &[], 0);
    notch.read("chat.disabled.options");
    // Its client gave that message no place either.
    notch.index = 0;
    notch.packet(shown(ChatVisibility::Full));
    let first = notch.say("first", &[], 0);
    alex.hears("first", (ID, 0), first, &[]);

    notch.packet(shown(ChatVisibility::Hidden));
    notch.say("unseen", &[], 0);
    notch.read("chat.disabled.options");
    notch.index = 1;
    notch.packet(shown(ChatVisibility::Full));
    let second = notch.say("second", &[], 0);
    alex.hears("second", (ID, 1), second, &[]);

    let long_ago = now() - 6 * 60 * 1000;
    let late = alex.say_at(long_ago, "late", &[first, second], 2);
    notch.hears("late", (ALEX, 0), late, &[1, 0]);
    server.read_until(|line| line.ends_with(": [Not Secure] <Alex> late"));
    server.stop();
}
