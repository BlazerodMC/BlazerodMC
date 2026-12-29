//! The server's resource pack, end to end: what is offered during the configuration, and what
//! each answer does, there and in the game.

use std::io::Write;

use blazerod_data::synced;
use blazerod_protocol::common::clientbound::ResourcePackPush;
use blazerod_protocol::common::serverbound::{self as common_in, ResourcePack, ResourcePackAction};
use blazerod_protocol::configuration::serverbound::AcceptCodeOfConduct;
use blazerod_protocol::configuration::{Clientbound, Serverbound};
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::{McString, Uuid, play};

use crate::common::Server;
use crate::common::client::{Client, assert_start, finish, known, packs};

/// Those which end the wait, a refusal apart.
const TERMINAL: [ResourcePackAction; 5] = [
    ResourcePackAction::SuccessfullyLoaded,
    ResourcePackAction::FailedDownload,
    ResourcePackAction::InvalidUrl,
    ResourcePackAction::FailedReload,
    ResourcePackAction::Discarded,
];

const REFUSED: &str = "multiplayer.requiredTexturePrompt.disconnect";

fn settings(required: bool, more: &str) -> String {
    format!(
        "online-mode=false\nresource-pack=http://127.0.0.1:1/p.zip\n\
         resource-pack-sha1=0123456789012345678901234567890123456789\n\
         require-resource-pack={required}\n{more}"
    )
}

fn answer(id: u128, action: ResourcePackAction) -> Serverbound<'static> {
    Serverbound::ResourcePack(ResourcePack {
        id: Uuid(id),
        action,
    })
}

/// Up to the registries and the tags.
fn join(server: &Server) -> Client {
    let mut client = Client::join(server, Some(256), ClientIntent::Login);
    assert_start(&mut client);
    client.send(packs(known()));
    client.take(synced::REGISTRIES.len() + 1);
    client
}

fn offered(client: &mut Client) -> (bool, Option<Vec<u8>>) {
    let body = client.packet();
    let Ok(Clientbound::ResourcePackPush(push)) = Clientbound::decode(&body) else {
        panic!("not the pack: {body:?}");
    };
    let ResourcePackPush {
        id,
        url,
        hash,
        required,
        prompt,
    } = push;
    // `UUID.nameUUIDFromBytes` of the URL.
    assert_eq!(id, Uuid(0xa029a9d6_014c_3252_a56a_a8af0bfc82e4));
    assert_eq!(url, McString("http://127.0.0.1:1/p.zip".into()));
    assert_eq!(&*hash.0, "0123456789012345678901234567890123456789");
    (required, prompt.map(|prompt| prompt.0.to_vec()))
}

fn finishes(client: &mut Client) {
    let body = client.packet();
    assert!(
        matches!(
            Clientbound::decode(&body),
            Ok(Clientbound::FinishConfiguration(_))
        ),
        "{body:?}"
    );
}

/// The same answer, under its identifier in the game.
fn answer_in_game(client: &mut Client, id: u128, action: ResourcePackAction) {
    let packet = play::Serverbound::ResourcePack(ResourcePack {
        id: Uuid(id),
        action,
    });
    let bytes = client.encode(&packet);
    client.stream.write_all(&bytes).unwrap();
}

/// The reason of the next disconnection, in either state.
fn kicked(client: &mut Client, in_game: bool) -> String {
    let reason = loop {
        let body = client.packet();
        if in_game {
            if let Ok(play::Clientbound::Disconnect(packet)) = play::Clientbound::decode(&body) {
                break packet.reason.0.to_vec();
            }
        } else {
            let Ok(Clientbound::Disconnect(packet)) = Clientbound::decode(&body) else {
                panic!("not a disconnect: {body:?}");
            };
            break packet.reason.0.to_vec();
        }
    };
    String::from_utf8_lossy(&reason).into_owned()
}

fn gone(server: &mut Server, client: Client) {
    drop(client);
    server.read_until(|line| line.contains("lost connection: "));
}

#[test]
fn every_terminal_answer_ends_the_wait() {
    for required in [false, true] {
        let mut server = Server::start("pack-answers", &settings(required, ""));
        let declined = (!required).then_some(ResourcePackAction::Declined);
        for action in TERMINAL.into_iter().chain(declined) {
            let mut client = join(&server);
            assert_eq!(offered(&mut client), (required, None));
            // Nothing ends before the last answer, whichever pack each is about.
            client.send(answer(1, ResourcePackAction::Accepted));
            client.send(answer(2, ResourcePackAction::Downloaded));
            client.send(answer(3, action));
            finishes(&mut client);
            gone(&mut server, client);
        }
    }
}

#[test]
fn a_required_pack_cannot_be_declined() {
    let prompt = r#"resource-pack-prompt={"text"\:"Please","bold"\:true}"#;
    let mut server = Server::start("pack-required", &settings(true, prompt));
    // While it is waited for, and before it was even offered.
    for early in [false, true] {
        let mut client = Client::join(&server, Some(256), ClientIntent::Login);
        assert_start(&mut client);
        if !early {
            client.send(packs(known()));
            client.take(synced::REGISTRIES.len() + 1);
            let (required, prompt) = offered(&mut client);
            assert!(required);
            let prompt = String::from_utf8_lossy(&prompt.unwrap()).into_owned();
            assert!(
                prompt.contains("Please") && prompt.contains("bold"),
                "{prompt}"
            );
        }
        client.send(answer(7, ResourcePackAction::Declined));
        assert!(kicked(&mut client, false).contains(REFUSED));
        let line = "Disconnecting Notch due to resource pack \
                    00000000-0000-0000-0000-000000000007 rejection";
        server.read_until(|read| read.contains(line));
        gone(&mut server, client);
    }
}

#[test]
fn an_answer_nothing_waits_for_is_refused() {
    let mut server = Server::start("pack-turn", &settings(false, ""));
    // Before the offer, a progress report is ignored and an end is out of turn.
    let mut client = Client::join(&server, Some(256), ClientIntent::Login);
    assert_start(&mut client);
    client.send(answer(1, ResourcePackAction::Accepted));
    client.send(answer(1, ResourcePackAction::SuccessfullyLoaded));
    assert!(kicked(&mut client, false).contains("disconnect.packetError"));
    server.read_until(|line| line.contains("requested: server_resource_pack"));
    gone(&mut server, client);
    // A second end comes when the spawn is being prepared.
    let mut client = join(&server);
    offered(&mut client);
    let end = client.encode(&answer(1, ResourcePackAction::SuccessfullyLoaded));
    client
        .stream
        .write_all(&[end.clone(), end].concat())
        .unwrap();
    assert!(kicked(&mut client, false).contains("disconnect.packetError"));
    server.read_until(|line| line.contains("current task: prepare_spawn, requested:"));
    gone(&mut server, client);
    // Nor can the pack be skipped.
    let mut client = join(&server);
    offered(&mut client);
    client.send(finish());
    assert!(kicked(&mut client, false).contains("disconnect.packetError"));
    server.read_until(|line| line.contains("current task: server_resource_pack, requested:"));
    gone(&mut server, client);
    // Leaving while it is waited for frees the player.
    let mut client = join(&server);
    offered(&mut client);
    gone(&mut server, client);
    offered(&mut join(&server));
}

/// `getServerPackInfo` and `parseResourcePackPrompt` say what is wrong at startup.
#[test]
fn what_is_wrong_with_the_options_is_warned_about() {
    let missing = "without providing a sha1 hash";
    let invalid = "Invalid sha1 for resource-pack-sha1";
    let replaced = "resource-pack-hash is deprecated. Please use resource-pack-sha1 instead.";
    let ignored = "resource-pack-hash will be ignored.";
    let derived = "resource-pack-id missing, using default of ";
    let identifier = "Failed to parse 'nope' into UUID";
    let prompt = "Failed to parse resource pack prompt 'hi'";
    let all = [
        missing, invalid, replaced, ignored, derived, identifier, prompt,
    ];
    let hash = "0123456789012345678901234567890123456789";
    for (keys, expected) in [
        (format!("resource-pack-sha1={hash}"), vec![derived]),
        (String::new(), vec![missing, derived]),
        ("resource-pack-sha1=abc".into(), vec![invalid, derived]),
        (
            format!("resource-pack-hash={hash}"),
            vec![replaced, derived],
        ),
        (
            format!("resource-pack-sha1={hash}\nresource-pack-hash=a"),
            vec![ignored, derived],
        ),
        (
            "resource-pack-id=nope\nresource-pack-prompt=hi".into(),
            vec![missing, identifier, prompt],
        ),
    ] {
        let settings = format!("online-mode=false\nresource-pack=a\n{keys}");
        let server = Server::start("pack-warnings", &settings);
        for warning in all {
            assert_eq!(
                server.startup.contains(warning),
                expected.contains(&warning),
                "{keys}: {warning}\n{}",
                server.startup
            );
        }
    }
}

/// The keep alive of 15 seconds is all a silent client gets.
#[test]
fn a_client_which_never_answers_is_only_kept_alive() {
    let server = Server::start("pack-silent", &settings(true, ""));
    let mut client = join(&server);
    offered(&mut client);
    let patience = Some(std::time::Duration::from_secs(25));
    client.stream.set_read_timeout(patience).unwrap();
    let body = client.packet();
    let Ok(Clientbound::KeepAlive(keep_alive)) = Clientbound::decode(&body) else {
        panic!("not a keep alive: {body:?}");
    };
    client.send(Serverbound::KeepAlive(common_in::KeepAlive {
        id: keep_alive.id,
    }));
    client.send(answer(1, ResourcePackAction::SuccessfullyLoaded));
    finishes(&mut client);
}

#[test]
fn the_pack_follows_the_code_of_conduct() {
    let more = "enable-code-of-conduct=true";
    let server = Server::start_with("pack-order", &settings(false, more), &[], |dir| {
        std::fs::create_dir(dir.join("codeofconduct")).unwrap();
        std::fs::write(dir.join("codeofconduct/en_us.txt"), "Be kind").unwrap();
    });
    let mut client = join(&server);
    let body = client.packet();
    assert!(matches!(
        Clientbound::decode(&body),
        Ok(Clientbound::CodeOfConduct(_))
    ));
    client.send(Serverbound::AcceptCodeOfConduct(AcceptCodeOfConduct {}));
    offered(&mut client);
    client.send(answer(1, ResourcePackAction::SuccessfullyLoaded));
    finishes(&mut client);
}

#[test]
fn in_the_game_only_a_refusal_of_a_required_pack_counts() {
    for required in [true, false] {
        let mut server = Server::start("pack-play", &settings(required, ""));
        let mut client = join(&server);
        offered(&mut client);
        client.send(answer(1, ResourcePackAction::SuccessfullyLoaded));
        finishes(&mut client);
        client.send(finish());
        server.read_until(|line| line.contains("logged in"));
        for action in TERMINAL.into_iter().chain([ResourcePackAction::Accepted]) {
            answer_in_game(&mut client, 1, action);
        }
        answer_in_game(&mut client, 9, ResourcePackAction::Declined);
        if required {
            let reason = kicked(&mut client, true);
            assert!(reason.contains(REFUSED), "{reason}");
            server.read_until(|line| line.contains("-000000000009 rejection"));
        } else {
            // Still there: what follows is read, and this one is refused.
            client
                .stream
                .write_all(&client.framed(&[0xff, 0x7f]))
                .unwrap();
            assert!(kicked(&mut client, true).contains("DecoderException"));
        }
        server.read_until(|line| line.contains("lost connection: "));
    }
}

/// Vanilla cannot build the packet of a hash of more than 40 characters, or write a URL of
/// more than 32767: the client which gets there is refused.
#[test]
fn a_pack_which_cannot_be_offered_refuses_the_client() {
    let long_url = format!("resource-pack={}", "a".repeat(32768));
    for (more, expected) in [
        (
            "resource-pack=a\nresource-pack-sha1=01234567890123456789012345678901234567890",
            "multiplayer.disconnect.configuration_error",
        ),
        (
            long_url.as_str(),
            "Failed to encode packet 'clientbound/minecraft:resource_pack_push'",
        ),
    ] {
        let server = Server::start("pack-unsendable", &format!("online-mode=false\n{more}"));
        let mut client = join(&server);
        let reason = kicked(&mut client, false);
        assert!(reason.contains(expected), "{reason}");
    }
}
