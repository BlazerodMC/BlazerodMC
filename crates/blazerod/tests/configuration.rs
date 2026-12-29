//! The configuration state, end to end: every packet of the sequence, in the order of
//! `ServerConfigurationPacketListenerImpl`, and what is refused.

use crate::common;
use blazerod_text::english_message;
use std::io::{Read, Write};
use std::net::Shutdown;
use std::time::{Duration, Instant};

use blazerod_data::synced;
use blazerod_protocol::common::clientbound::{KnownLinkType, LinkLabel, ServerLinks};
use blazerod_protocol::common::serverbound::{
    self as common_in, ModEntry, ResourcePack, ResourcePackAction,
};
use blazerod_protocol::configuration::serverbound::AcceptCodeOfConduct;
use blazerod_protocol::configuration::{Clientbound, Serverbound};
use blazerod_protocol::cookie::CookieResponse;
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::{BoundedIdentifier, Encode, Identifier, List, McString, Uuid, play};

use crate::common::client::{
    Client, assert_registries, assert_start, client_information, finish, known, packs,
};
use crate::common::{PATIENCE, Server, read_to_close};

/// Closes, and waits for the server to have seen it: the next connection of the same player
/// would be refused until then.
fn leave(server: &mut Server, client: Client) {
    drop(client);
    server.read_until(|line| line.contains("lost connection: "));
}

impl Client {
    /// The reason of the next packet, which is the last one.
    fn kicked(&mut self) -> String {
        let body = self.packet();
        let Ok(Clientbound::Disconnect(packet)) = Clientbound::decode(&body) else {
            panic!("not a disconnect: {body:?}");
        };
        let reason = String::from_utf8_lossy(packet.reason.0).into_owned();
        self.stream.shutdown(Shutdown::Write).unwrap();
        assert_eq!(read_to_close(&mut self.stream), [0u8; 0]);
        reason
    }
}

#[test]
fn the_whole_sequence_reaches_the_play_state() {
    for (setting, threshold) in [("256", Some(256)), ("0", Some(0)), ("-1", None)] {
        let settings = format!(
            "online-mode=false\nnetwork-compression-threshold={setting}\naccepts-transfers=true"
        );
        let mut server = Server::start(&format!("config-{setting}"), &settings);
        for (reply, knows_packs) in [(known(), true), (Vec::new(), false)] {
            let mut client = Client::join(&server, threshold, ClientIntent::Transfer);
            // What the vanilla client sends at once.
            client.send(client_information("fr_fr"));
            client.send(Serverbound::CustomPayload(common_in::CustomPayload::Brand(
                McString("vanilla".into()),
            )));
            assert_start(&mut client);
            client.send(packs(reply));
            assert_registries(&mut client, knows_packs);
            // Ignored: a pong, a click, and the answers to a pack that is not over.
            client.send(Serverbound::Pong(common_in::Pong { id: 3 }));
            for action in [ResourcePackAction::Accepted, ResourcePackAction::Downloaded] {
                client.send(Serverbound::ResourcePack(ResourcePack {
                    id: Uuid(1),
                    action,
                }));
            }
            client.send(Serverbound::CustomClickAction(
                common_in::CustomClickAction {
                    id: Identifier::parse("a:b").unwrap(),
                    payload: None,
                },
            ));
            // The acknowledgement, and at once an unknown packet for the play state: it is
            // read as such. A second one, a double fault, is told nothing.
            let unknown = client.framed(&[0x7f]);
            let again = client.framed(&[0x7f]);
            let bytes = [client.encode(&finish()), unknown, again].concat();
            client.stream.write_all(&bytes).unwrap();
            let body = client.packet();
            let Ok(play::Clientbound::Disconnect(packet)) = play::Clientbound::decode(&body) else {
                panic!("not a play disconnect: {body:?}");
            };
            let reason = String::from_utf8_lossy(packet.reason.0);
            assert!(reason.contains("DecoderException"), "{reason}");
            assert!(client.next().is_none());
            server.read_until(|line| line.contains("Notch lost connection"));
        }
        server.stop();
    }
}

#[test]
fn only_the_exact_packs_omit_data() {
    let mut server = Server::start("config-packs", "online-mode=false");
    let mut other = known();
    other[0].version = McString("26.4".into());
    for reply in [other, [known(), known()].concat()] {
        let mut client = Client::join(&server, Some(256), ClientIntent::Login);
        assert_start(&mut client);
        client.send(packs(reply));
        assert_registries(&mut client, false);
        leave(&mut server, client);
    }
}

/// The bug report link, and the code of conduct of the client's language, or else the
/// English one, or else any.
#[test]
fn links_and_codes_of_conduct() {
    let settings = "online-mode=false\nbug-report-link=https://example.com/bugs?a=1\n\
                    enable-code-of-conduct=true";
    for (files, expected) in [
        (
            &[
                // Listed before the English one.
                ("aa_aa.txt", "Aha"),
                ("en_us.txt", "Be kind"),
                ("FR_fr.txt", "\u{a7}cSoyez\r\ngentils\n"),
            ][..],
            [("Fr_FR", "Soyez\ngentils"), ("de_de", "Be kind")],
        ),
        (
            &[("de_de.txt", "Nett sein"), ("notes.md", "not read")][..],
            [("fr_fr", "Nett sein"), ("en_us", "Nett sein")],
        ),
    ] {
        let mut server = Server::start_with("config-conduct", settings, &[], |dir| {
            std::fs::create_dir(dir.join("codeofconduct")).unwrap();
            for (name, text) in files {
                std::fs::write(dir.join("codeofconduct").join(name), text).unwrap();
            }
        });
        for (language, text) in expected {
            let mut client = Client::join(&server, Some(256), ClientIntent::Login);
            client.send(client_information(language));
            let bodies = client.take(4);
            let link = (
                LinkLabel::Known(KnownLinkType::BugReport),
                McString("https://example.com/bugs?a=1".into()),
            );
            assert_eq!(
                Clientbound::decode(&bodies[1]).unwrap(),
                Clientbound::ServerLinks(ServerLinks {
                    links: List(vec![link])
                })
            );
            client.send(packs(known()));
            client.take(synced::REGISTRIES.len() + 1);
            let body = client.packet();
            let Ok(Clientbound::CodeOfConduct(conduct)) = Clientbound::decode(&body) else {
                panic!("not a code of conduct: {body:?}");
            };
            assert_eq!(conduct.code_of_conduct.0, text, "{language}");
            client.send(Serverbound::AcceptCodeOfConduct(AcceptCodeOfConduct {}));
            let body = client.packet();
            assert!(matches!(
                Clientbound::decode(&body),
                Ok(Clientbound::FinishConfiguration(_))
            ));
            leave(&mut server, client);
        }
        // Vanilla is preparing the spawn when the acknowledgement of the code comes
        // with more.
        let mut client = Client::join(&server, Some(256), ClientIntent::Login);
        client.take(4);
        client.send(packs(known()));
        client.take(synced::REGISTRIES.len() + 2);
        let conduct = Serverbound::AcceptCodeOfConduct(AcceptCodeOfConduct {});
        let bytes = [client.encode(&conduct), client.encode(&finish())].concat();
        client.stream.write_all(&bytes).unwrap();
        assert!(client.kicked().contains("disconnect.packetError"));
        server.read_until(|line| line.contains("lost connection: "));
        // It cannot be skipped.
        let mut client = Client::join(&server, Some(256), ClientIntent::Login);
        client.take(4);
        client.send(packs(known()));
        client.take(synced::REGISTRIES.len() + 2);
        client.send(finish());
        assert!(client.kicked().contains("disconnect.packetError"));
        server.stop();
    }
}

#[test]
fn a_bad_link_is_left_out_and_a_long_code_is_not_sent() {
    let settings = "online-mode=false\nbug-report-link=ftp://example.com\n\
                    enable-code-of-conduct=true";
    let mut server = Server::start_with("config-bad", settings, &[], |dir| {
        std::fs::create_dir(dir.join("codeofconduct")).unwrap();
        std::fs::write(dir.join("codeofconduct/en_us.txt"), "a".repeat(32768)).unwrap();
    });
    let mut client = Client::join(&server, Some(256), ClientIntent::Login);
    assert_start(&mut client);
    client.send(packs(known()));
    client.take(synced::REGISTRIES.len() + 1);
    let error = "io.netty.handler.codec.EncoderException: Failed to encode packet \
                 'clientbound/minecraft:code_of_conduct'";
    let reason = client.kicked();
    assert!(reason.contains(error), "{reason}");
    server.stop();
}

/// A string holds 32767 UTF-16 units at most.
#[test]
fn a_link_too_long_to_be_sent_is_left_out() {
    let link = |length: usize| format!("https://a.b/{}", "\u{e9}".repeat(length - 12));
    for (length, sent) in [(32767, true), (32768, false)] {
        let settings = format!("online-mode=false\nbug-report-link={}", link(length));
        let server = Server::start("config-link", &settings);
        let warned = server.startup.contains("Failed to parse bug link");
        assert_eq!(warned, !sent, "{length}");
        let mut client = Client::join(&server, Some(256), ClientIntent::Login);
        client.take(1);
        let body = client.packet();
        let packet = Clientbound::decode(&body).unwrap();
        assert_eq!(
            matches!(packet, Clientbound::ServerLinks(_)),
            sent,
            "{length}"
        );
    }
}

#[test]
fn a_missing_code_of_conduct_folder_stops_the_start() {
    let dir = common::temp_dir("folder");
    std::fs::write(dir.join("eula.txt"), "eula=true").unwrap();
    let settings = "server-ip=127.0.0.1\nserver-port=0\nenable-code-of-conduct=true";
    std::fs::write(dir.join("server.properties"), settings).unwrap();
    let mut server = common::blazerod()
        .current_dir(&dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // It writes a few lines only: they wait in the pipe.
    let deadline = Instant::now() + PATIENCE;
    while server.try_wait().unwrap().is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = server.kill();
    let mut text = String::new();
    server.stdout.unwrap().read_to_string(&mut text).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        text.contains("Code of Conduct folder does not exist"),
        "{text}"
    );
}

/// `onPacketError` for a packet which ends a task that is not the current one, and nothing
/// is sent twice.
#[test]
fn packets_out_of_turn_are_refused() {
    let mut server = Server::start("config-turn", "online-mode=false");
    let conduct = || Serverbound::AcceptCodeOfConduct(AcceptCodeOfConduct {});
    let pack = |action| {
        Serverbound::ResourcePack(ResourcePack {
            id: Uuid(1),
            action,
        })
    };
    for packet in [
        finish(),
        conduct(),
        pack(ResourcePackAction::SuccessfullyLoaded),
        pack(ResourcePackAction::Declined),
    ] {
        let mut client = Client::join(&server, Some(256), ClientIntent::Login);
        assert_start(&mut client);
        client.send(packet);
        assert!(client.kicked().contains("disconnect.packetError"));
        server.read_until(|line| line.contains("current task: synchronize_registries, requested:"));
        server.read_until(|line| line.contains("lost connection: "));
    }
    // Once `finish_configuration` is sent, the connection closes without a message, and
    // the registries do not come again.
    for packet in [packs(known()), packs(Vec::new()), conduct()] {
        let mut client = Client::join(&server, Some(256), ClientIntent::Login);
        assert_start(&mut client);
        client.send(packs(known()));
        assert_registries(&mut client, true);
        client.send(packet);
        assert_eq!(client.next(), None);
        server.read_until(|line| line.contains("current task: join_world, requested:"));
        server.read_until(|line| line.contains("lost connection: "));
    }
    // Sent with the answer to the registries, when vanilla is preparing the spawn.
    for next in [packs(known()), finish(), conduct()] {
        let mut client = Client::join(&server, Some(256), ClientIntent::Login);
        assert_start(&mut client);
        let bytes = [client.encode(&packs(known())), client.encode(&next)].concat();
        client.stream.write_all(&bytes).unwrap();
        client.take(synced::REGISTRIES.len() + 1);
        assert!(client.kicked().contains("disconnect.packetError"));
        server.read_until(|line| line.contains("current task: prepare_spawn, requested:"));
        server.read_until(|line| line.contains("lost connection: "));
    }
    // Even when the second packet is not whole yet.
    let mut client = Client::join(&server, Some(256), ClientIntent::Login);
    assert_start(&mut client);
    let next = client.encode(&finish());
    let bytes = [client.encode(&packs(known())), next[..1].to_vec()].concat();
    client.stream.write_all(&bytes).unwrap();
    client.take(synced::REGISTRIES.len() + 1);
    client.stream.write_all(&next[1..]).unwrap();
    assert!(client.kicked().contains("disconnect.packetError"));
}

/// Vanilla's bound: the length of a frame takes 3 bytes at most. A list of mods may come
/// near it.
#[test]
fn the_largest_frame_is_accepted() {
    let server = Server::start(
        "config-large",
        "online-mode=false\nnetwork-compression-threshold=-1",
    );
    // Thousands of mods, then one whose 32 values make the exact length.
    let mod_list = |padding: usize| {
        let id = |id: &str| Identifier::parse(id).unwrap();
        let entry = |values: Vec<String>| ModEntry {
            id: BoundedIdentifier(id("a:mod")),
            properties: List(
                values
                    .into_iter()
                    .map(|value| (BoundedIdentifier(id("a:b")), McString(value.into())))
                    .collect(),
            ),
        };
        let mut entries: Vec<_> = (0..7781)
            .map(|_| entry(vec!["\u{e9}".repeat(128)]))
            .collect();
        let values = (0..32usize)
            .map(|i| "x".repeat(padding.saturating_sub(127 * i).min(127)))
            .collect();
        entries.push(entry(values));
        let packet = Serverbound::CustomPayload(common_in::CustomPayload::ModList(List(entries)));
        let mut body = Vec::new();
        packet.encode(&mut body).unwrap();
        body
    };
    let shortest = mod_list(0).len();
    for extra in [0, 1] {
        let body = mod_list((1 << 21) - 1 + extra - shortest);
        assert_eq!(body.len(), (1 << 21) - 1 + extra);
        let mut client = Client::join(&server, None, ClientIntent::Login);
        assert_start(&mut client);
        let mut bytes = Vec::new();
        let mut length = body.len();
        while length >= 0x80 {
            bytes.push(length as u8 | 0x80);
            length >>= 7;
        }
        bytes.push(length as u8);
        if extra == 0 {
            bytes.extend(body);
            client.stream.write_all(&bytes).unwrap();
            client.send(packs(known()));
            assert_registries(&mut client, true);
        } else {
            assert_eq!(bytes.len(), 4);
            client.stream.write_all(&bytes).unwrap();
            assert!(client.kicked().contains("length wider than 21-bit"));
        }
    }
}

/// What the client wrote cannot forge a line of the journal, and addresses can be hidden.
#[test]
fn the_join_line_hides_the_address() {
    let mut server = Server::start("config-journal", "online-mode=false\nlog-ips=false");
    let mut client = Client::join(&server, Some(256), ClientIntent::Login);
    assert_start(&mut client);
    client.send(packs(known()));
    assert_registries(&mut client, true);
    client.send(finish());
    let output = server.read_until(|line| line.contains("logged in"));
    let expected = "Notch[IP hidden] logged in with entity id 1 at (";
    assert!(output.contains(expected), "{output:?}");
}

/// Takes the 15 seconds of the first keep alive.
#[test]
fn the_latency_reaches_the_play_state() {
    let server = Server::start("config-latency", "online-mode=false");
    let started = Instant::now();
    let mut client = Client::join(&server, Some(256), ClientIntent::Login);
    assert_start(&mut client);
    let patience = Some(Duration::from_secs(25));
    client.stream.set_read_timeout(patience).unwrap();
    let body = client.packet();
    let Ok(Clientbound::KeepAlive(keep_alive)) = Clientbound::decode(&body) else {
        panic!("not a keep alive: {body:?}");
    };
    std::thread::sleep(Duration::from_secs(2));
    client.send(Serverbound::KeepAlive(common_in::KeepAlive {
        id: keep_alive.id,
    }));
    client.send(packs(known()));
    assert_registries(&mut client, true);
    client.send(finish());
    // Its own entry in the list of players.
    let latency = loop {
        let body = client.packet();
        if let Ok(play::Clientbound::PlayerInfoUpdate(update)) = play::Clientbound::decode(&body)
            && let Some(own) = update.players.first()
        {
            break own.latency;
        }
    };
    // A quarter of the round trip: two seconds at least, and no more than the time since
    // the connection, less the 15 seconds the server waited before asking. A loaded
    // machine moves both bounds together.
    let most = (started.elapsed() - Duration::from_secs(15)).as_millis() / 4;
    assert!(
        (500..=most as i32).contains(&latency),
        "{latency} of {most}"
    );
}

#[test]
fn refused_packets_and_frames() {
    let server = Server::start("config-refused", "online-mode=false");
    let cookie = Serverbound::CookieResponse(CookieResponse {
        key: Identifier::parse("a:b").unwrap(),
        payload: None,
    });
    let keep_alive = Serverbound::KeepAlive(common_in::KeepAlive { id: 0 });
    let join = || {
        let mut client = Client::join(&server, Some(256), ClientIntent::Login);
        assert_start(&mut client);
        client
    };
    for (packet, key) in [
        (cookie, "multiplayer.disconnect.unexpected_query_response"),
        (keep_alive, "disconnect.timeout"),
    ] {
        let mut client = join();
        client.send(packet);
        assert!(client.kicked().contains(key));
    }

    let decoder = "io.netty.handler.codec.DecoderException: ";
    // Uncompressed: the length of the data, zero, then the packet.
    for (bytes, error) in [
        (vec![0], "Frame length cannot be zero".to_owned()),
        (
            vec![2, 0, 0x63],
            format!("{decoder}Received unknown packet id 99"),
        ),
        (
            vec![3, 0, 3, 9],
            format!(
                "{decoder}java.io.IOException: Packet configuration/serverbound/\
                 minecraft:finish_configuration (ServerboundFinishConfigurationPacket) was \
                 larger than I expected, found 1 bytes extra"
            ),
        ),
        (
            vec![4, 0, 7, 0, 9],
            format!(
                "{decoder}java.io.IOException: Packet configuration/serverbound/\
                 minecraft:select_known_packs (ServerboundSelectKnownPacks) was larger"
            ),
        ),
        (
            vec![2, 0, 7],
            format!("{decoder}Failed to decode packet 'serverbound/minecraft:select_known_packs'"),
        ),
        (
            // Not a zlib stream.
            vec![8, 0xac, 0x02, b'j', b'u', b'n', b'k', b'!', b'!'],
            format!("{decoder}java.util.zip.DataFormatException"),
        ),
        (
            vec![3, 5, 1, 2],
            format!(
                "{decoder}Badly compressed packet - size of 5 is below server threshold of 256"
            ),
        ),
        (
            vec![5, 0x81, 0x80, 0x80, 4, 0],
            format!(
                "{decoder}Badly compressed packet - size of 8388609 is larger than protocol \
                 maximum of 8388608"
            ),
        ),
    ] {
        let mut client = join();
        client.stream.write_all(&bytes).unwrap();
        let reason = client.kicked();
        assert!(reason.contains(&error), "{reason}");
    }

    // Cut at every byte of what a client sends.
    let client = join();
    let exchange = [
        client.encode(&client_information("en_us")),
        client.encode(&packs(known())),
        client.encode(&finish()),
    ]
    .concat();
    for end in 0..exchange.len() {
        let mut client = join();
        client.stream.write_all(&exchange[..end]).unwrap();
        client.stream.shutdown(Shutdown::Write).unwrap();
        read_to_close(&mut client.stream);
    }
}

/// `rate-limit`: over it, the client is told and put out; a normal entry is far under.
#[test]
fn a_client_over_the_rate_limit_is_put_out() {
    let mut server = Server::start("config-rate", "online-mode=false\nrate-limit=50");
    let mut client = Client::join(&server, Some(256), ClientIntent::Login);
    assert_start(&mut client);
    let pong = client.encode(&Serverbound::Pong(common_in::Pong { id: 0 }));
    client.stream.write_all(&pong.repeat(1000)).unwrap();
    assert!(client.kicked().contains("disconnect.exceeded_packet_rate"));
    server.read_until(|line| line.contains("Player exceeded rate-limit (sent "));
    server.read_until(|line| {
        let kicked = english_message("disconnect.exceeded_packet_rate", &[]);
        line.contains(&format!("lost connection: {kicked}"))
    });
    server.stop();
}
