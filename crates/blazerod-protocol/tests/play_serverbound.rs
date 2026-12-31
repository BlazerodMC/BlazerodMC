//! Play packets sent by the client. Bytes written by the vanilla 26.4.1 codecs
//! (`GameProtocols.SERVERBOUND_TEMPLATE`), run by a Java program outside the repository from the
//! same values.

use blazerod_data::packets::play::serverbound as ids;
use blazerod_protocol::common::serverbound as common;
use blazerod_protocol::cookie::CookieResponse;
use blazerod_protocol::ping::PingRequest;
use blazerod_protocol::play::serverbound::*;
use blazerod_protocol::play::{Incoming, Serverbound, Vec3};
use blazerod_protocol::*;

fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn check(hex: &str, packet: Serverbound) {
    let body = unhex(hex);
    let mut out = Vec::new();
    packet.encode(&mut out).unwrap();
    assert_eq!(out, body, "{packet:?}");
    assert_eq!(Incoming::decode(&body), Ok(Incoming::Handled(packet)));
}

const POSITION: Vec3 = Vec3 {
    x: 1.0,
    y: -60.0,
    z: 2.5,
};

fn flags(on_ground: bool, horizontal_collision: bool) -> MovementFlags {
    MovementFlags {
        on_ground,
        horizontal_collision,
    }
}

#[test]
fn serverbound_packets_match_vanilla() {
    use Serverbound as S;
    check(
        "00ac023ff0000000000000c04e000000000000400400000000000042b40000c2340000",
        S::AcceptTeleportation(AcceptTeleportation {
            teleport_id: VarInt(300),
            position: POSITION,
            y_rot: 90.0,
            x_rot: -45.0,
        }),
    );
    check(
        "0b41180000",
        S::ChunkBatchReceived(ChunkBatchReceived {
            desired_chunks_per_tick: 9.5,
        }),
    );
    check("0d", S::ClientTickEnd(ClientTickEnd {}));
    check(
        "1e3ff0000000000000c04e000000000000400400000000000001",
        S::MovePlayerPos(MovePlayerPos {
            position: POSITION,
            flags: flags(true, false),
        }),
    );
    check(
        "1f3ff0000000000000c04e000000000000400400000000000042b40000c234000002",
        S::MovePlayerPosRot(MovePlayerPosRot {
            position: POSITION,
            y_rot: 90.0,
            x_rot: -45.0,
            flags: flags(false, true),
        }),
    );
    check(
        "2042b40000c234000003",
        S::MovePlayerRot(MovePlayerRot {
            y_rot: 90.0,
            x_rot: -45.0,
            flags: flags(true, true),
        }),
    );
    check(
        "2101",
        S::MovePlayerStatusOnly(MovePlayerStatusOnly {
            flags: flags(true, false),
        }),
    );
    check(
        "2802",
        S::PlayerAbilities(PlayerAbilities {
            flags: FlyingFlags { flying: true },
        }),
    );
    check(
        "2aac020100",
        S::PlayerCommand(PlayerCommand {
            entity_id: VarInt(300),
            action: PlayerCommandAction::StartSprinting,
            data: VarInt(0),
        }),
    );
    check(
        "2b55",
        S::PlayerInput(PlayerInput {
            input: Input {
                forward: true,
                left: true,
                jump: true,
                sprint: true,
                ..Input::default()
            },
        }),
    );
    check(
        "2b2a",
        S::PlayerInput(PlayerInput {
            input: Input {
                backward: true,
                right: true,
                shift: true,
                ..Input::default()
            },
        }),
    );
    check("2c", S::PlayerLoaded(PlayerLoaded {}));
    check("2e", S::Punch(Punch {}));
    check(
        "310a4d79207069636b20c3a9",
        S::RenameItem(RenameItem {
            name: McString("My pick é".into()),
        }),
    );
    check(
        "35010100",
        S::SetBeacon(SetBeacon {
            primary: Some(VarInt(1)),
            secondary: None,
        }),
    );
    check(
        "260000000000000005",
        S::PingRequest(PingRequest { time: 5 }),
    );
    check(
        "1c0000000000000009",
        S::KeepAlive(common::KeepAlive { id: 9 }),
    );
    check("2dfffffffe", S::Pong(common::Pong { id: -2 }));
    check(
        "1503613a6200",
        S::CookieResponse(CookieResponse {
            key: Identifier::parse("a:b").unwrap(),
            payload: None,
        }),
    );
}

#[test]
fn recipe_book_packets_match_vanilla() {
    use Serverbound as S;
    // The type of book as its number (`writeEnum`), then open and filtering.
    check(
        "2f020100",
        S::RecipeBookChangeSettings(RecipeBookChangeSettings {
            book: RecipeBookType::BlastFurnace,
            open: true,
            filtering: false,
        }),
    );
    check(
        "30ac02",
        S::RecipeBookSeenRecipe(RecipeBookSeenRecipe {
            display: VarInt(300),
        }),
    );
    // The window, the display, then whether shift was held.
    check(
        "2702ac0201",
        S::PlaceRecipe(PlaceRecipe {
            container_id: VarInt(2),
            display: VarInt(300),
            use_max_items: true,
        }),
    );
    // There is no fifth kind of book.
    assert!(Incoming::decode(&unhex("2f040000")).is_err());
}

#[test]
fn a_slot_of_a_crafter_turned_off_or_on() {
    // Written by vanilla's own codec (`ServerboundContainerSlotStateChangedPacket`).
    for (hex, slot, container, enabled) in [
        ("14000101", 0, 1, true),
        ("14086400", 8, 100, false),
        ("14ac02c80101", 300, 200, true),
        ("14ffffffff0fffffffff0f00", -1, -1, false),
    ] {
        check(
            hex,
            Serverbound::ContainerSlotStateChanged(ContainerSlotStateChanged {
                slot_id: VarInt(slot),
                container_id: VarInt(container),
                enabled,
            }),
        );
    }
}

#[test]
fn every_serverbound_id_is_listed() {
    let total = ids::NAMES.len() as i32;
    let handled: Vec<i32> = (0..total).filter(|id| !UNHANDLED.contains(id)).collect();
    // A handled packet is known to `Serverbound`: it reads its body instead of rejecting the ID.
    for id in 0..total {
        let unknown = Serverbound::decode(&[id as u8]) == Err(Error::UnknownPacket(id));
        assert_eq!(
            unknown,
            !handled.contains(&id),
            "{}",
            ids::NAMES[id as usize]
        );
    }
    for &id in UNHANDLED {
        let name = ids::NAMES[id as usize];
        assert_eq!(
            Incoming::decode(&[id as u8, 0xff, 0xff]),
            Ok(Incoming::Unhandled(name))
        );
    }
}

#[test]
fn serverbound_refusals() {
    let refused = |hex: &str, error: Error| {
        assert_eq!(Incoming::decode(&unhex(hex)), Err(error), "{hex}");
    };
    let total = ids::NAMES.len() as i32;
    refused(&format!("{total:02x}"), Error::UnknownPacket(total));
    refused("", Error::UnexpectedEnd);
    // 7 is not an action; vanilla disconnects.
    refused("2a010700", Error::UnknownVariant(7));
    // Extra bytes after a handled packet.
    refused("0d00", Error::TrailingBytes(1));
    refused("21", Error::UnexpectedEnd);
    // Unknown bits ignored, as vanilla does.
    assert_eq!(
        Incoming::decode(&unhex("21fc")),
        Ok(Incoming::Handled(Serverbound::MovePlayerStatusOnly(
            MovePlayerStatusOnly {
                flags: MovementFlags::default(),
            }
        )))
    );
    // Non-finite values go through: their check comes later.
    let nan = unhex("207fc000007f80000000");
    let Ok(Incoming::Handled(Serverbound::MovePlayerRot(rot))) = Incoming::decode(&nan) else {
        panic!("non-finite rotation rejected");
    };
    assert!(rot.y_rot.is_nan() && rot.x_rot.is_infinite());
}

/// Like `common_packets_use_play_ids` of `tests/play.rs`, in the other direction.
#[test]
fn common_packets_use_play_ids() {
    for (name, hex) in [
        ("ClientInformation", "0e05656e5f75730c00017f01000100"),
        (
            "CustomPayload",
            "160f6d696e6563726166743a6272616e640776616e696c6c61",
        ),
        ("ResourcePack", "320000000000000000000000000000000103"),
        ("CustomClickAction", "4403613a620408000161"),
    ] {
        let body = unhex(hex);
        let packet = Serverbound::decode(&body).unwrap();
        assert!(format!("{packet:?}").starts_with(name), "{packet:?}");
        let mut out = Vec::new();
        packet.encode(&mut out).unwrap();
        assert_eq!(out, body);
    }
}

#[test]
fn command_packets_match_vanilla() {
    use Serverbound as S;
    check(
        "070673617920c3a9",
        S::ChatCommand(ChatCommand {
            command: McString("say é".into()),
        }),
    );
    check(
        "08067361792068690000018bcfe5687bfffffffffffffffe01076d657373616765000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f606162636465666768696a6b6c6d6e6f707172737475767778797a7b7c7d7e7f808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebfc0c1c2c3c4c5c6c7c8c9cacbcccdcecfd0d1d2d3d4d5d6d7d8d9dadbdcdddedfe0e1e2e3e4e5e6e7e8e9eaebecedeeeff0f1f2f3f4f5f6f7f8f9fafbfcfdfeff0501000807",
        S::ChatCommandSigned(ChatCommandSigned {
            command: McString("say hi".into()),
            timestamp: 1_700_000_000_123,
            salt: -2,
            signatures: List(vec![ArgumentSignature {
                name: McString("message".into()),
                signature: std::array::from_fn(|i| i as u8),
            }]),
            offset: VarInt(5),
            // Bits 0 and 19 of the window.
            acknowledged: [1, 0, 8],
            checksum: 7,
        }),
    );
    check(
        "0fac02032f6865",
        S::CommandSuggestion(CommandSuggestion {
            id: VarInt(300),
            command: McString("/he".into()),
        }),
    );
}

#[test]
fn chat_packets_match_vanilla() {
    use Serverbound as S;
    check(
        "090768c3a920616c6c0000018bcfe5687bfffffffffffffffe000000000001",
        S::Chat(Chat {
            message: McString("hé all".into()),
            timestamp: 1_700_000_000_123,
            salt: -2,
            signature: None,
            offset: VarInt(0),
            acknowledged: [0; 3],
            checksum: 1,
        }),
    );
    check(
        "0901610000000000000005000000000000000601fffefdfcfbfaf9f8f7f6f5f4f3f2f1f0efeeedecebeae9e8e7e6e5e4e3e2e1e0dfdedddcdbdad9d8d7d6d5d4d3d2d1d0cfcecdcccbcac9c8c7c6c5c4c3c2c1c0bfbebdbcbbbab9b8b7b6b5b4b3b2b1b0afaeadacabaaa9a8a7a6a5a4a3a2a1a09f9e9d9c9b9a999897969594939291908f8e8d8c8b8a898887868584838281807f7e7d7c7b7a797877767574737271706f6e6d6c6b6a696867666564636261605f5e5d5c5b5a595857565554535251504f4e4d4c4b4a494847464544434241403f3e3d3c3b3a393837363534333231302f2e2d2c2b2a292827262524232221201f1e1d1c1b1a191817161514131211100f0e0d0c0b0a090807060504030201000000000001",
        S::Chat(Chat {
            message: McString("a".into()),
            timestamp: 5,
            salt: 6,
            signature: Some(Box::new(std::array::from_fn(|i| 255 - i as u8))),
            offset: VarInt(0),
            acknowledged: [0; 3],
            checksum: 1,
        }),
    );
    check(
        "06ac02",
        S::ChatAck(ChatAck {
            offset: VarInt(300),
        }),
    );
}
