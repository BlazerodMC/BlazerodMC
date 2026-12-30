//! The packets a client sends after having predicted their effect, and `block_changed_ack`, against
//! the bytes written by the vanilla codecs; the rejections and tolerances were tried on those same
//! codecs.

use blazerod_data::packets::play::{clientbound, serverbound};
use blazerod_data::{DataComponentType, Item};
use blazerod_protocol::play::clientbound::{
    BlockChangedAck, BlockDestruction, BlockEvent, BlockUpdate, LevelEvent, SectionBlocksUpdate,
    Sound, SoundHolder,
};
use blazerod_protocol::play::item::{HashedItem, UntrustedStack};
use blazerod_protocol::play::serverbound::{
    ContainerClick, ContainerInput, Direction, InteractionHand, SetCreativeModeSlot, UseItem,
    UseItemOn,
};
use blazerod_protocol::play::{Clientbound, Serverbound};
use blazerod_protocol::{BlockPos, Encode, List, VarInt, VarLong};

fn body(id: i32, hex: &str) -> Vec<u8> {
    let mut body = Vec::new();
    VarInt(id).encode(&mut body).unwrap();
    let byte = |i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
    body.extend((0..hex.len()).step_by(2).map(byte));
    body
}

fn item(name: &str) -> Item {
    Item::from_name(name).unwrap()
}

fn decodes(id: i32, hex: &str, packet: Serverbound) {
    let body = body(id, hex);
    assert_eq!(Serverbound::decode(&body).unwrap(), packet, "{hex}");
    let mut written = Vec::new();
    packet.encode(&mut written).unwrap();
    assert_eq!(written, body, "{hex}");
}

#[test]
fn container_click_matches_vanilla() {
    use DataComponentType as Kind;
    let carried = HashedItem {
        item: item("minecraft:diamond_sword"),
        count: VarInt(1),
        added: List(vec![(Kind::DAMAGE, -5)]),
        removed: List(vec![Kind::MAX_DAMAGE]),
    };
    let click = |state, slot, button, input, changed, carried| {
        Serverbound::ContainerClick(ContainerClick {
            container_id: VarInt(0),
            state_id: VarInt(state),
            slot,
            button,
            input,
            changed: List(changed),
            carried,
        })
    };
    decodes(
        serverbound::CONTAINER_CLICK,
        "0001002401000100240001b108010103fffffffb0102",
        click(
            1,
            36,
            1,
            ContainerInput::Pickup,
            vec![(36, None)],
            Some(carried),
        ),
    );
    decodes(
        serverbound::CONTAINER_CLICK,
        "00ffff01fc19ff060000",
        click(32767, -999, -1, ContainerInput::PickupAll, vec![], None),
    );
}

#[test]
fn set_creative_mode_slot_matches_vanilla() {
    let stack = |count, name: &str, added, removed, components| UntrustedStack {
        count,
        item: item(name),
        added,
        removed,
        components,
    };
    let plain = |count, name| stack(count, name, 0, 0, &[]);
    // `damage` (3) on one byte; `unbreakable` (4) empty, `max_damage` (2) removed.
    let sword = stack(1, "minecraft:diamond_sword", 1, 0, &[3, 1, 0x11]);
    let shield = stack(1, "minecraft:shield", 1, 1, &[4, 0, 2]);
    for (hex, slot, stack) in [
        ("002400", 36, plain(0, "minecraft:air")),
        ("ffff40010000", -1, plain(64, "minecraft:stone")),
        ("002d01b1080100030111", 45, sword),
        ("000901bf0b0101040002", 9, shield),
    ] {
        decodes(
            serverbound::SET_CREATIVE_MODE_SLOT,
            hex,
            Serverbound::SetCreativeModeSlot(SetCreativeModeSlot { slot, item: stack }),
        );
    }
}

#[test]
fn use_item_on_and_use_item_match_vanilla() {
    let position = BlockPos { x: 1, y: -2, z: 3 };
    let on = |hand, face, [x, y, z]: [f32; 3], inside, world_border, sequence| {
        Serverbound::UseItemOn(UseItemOn {
            hand,
            position,
            face,
            cursor_x: x,
            cursor_y: y,
            cursor_z: z,
            inside,
            world_border,
            sequence: VarInt(sequence),
        })
    };
    decodes(
        serverbound::USE_ITEM_ON,
        "010000004000003ffe013f0000003f8000003e800000010007",
        on(
            InteractionHand::OffHand,
            Direction::Up,
            [0.5, 1.0, 0.25],
            true,
            false,
            7,
        ),
    );
    decodes(
        serverbound::USE_ITEM_ON,
        "000000004000003ffe050000000000000000000000000001ffffffff07",
        on(
            InteractionHand::MainHand,
            Direction::East,
            [0.0; 3],
            false,
            true,
            i32::MAX,
        ),
    );
    decodes(
        serverbound::USE_ITEM,
        "01ac02c2b4000042360000",
        Serverbound::UseItem(UseItem {
            hand: InteractionHand::OffHand,
            sequence: VarInt(300),
            y_rot: -90.0,
            x_rot: 45.5,
        }),
    );
}

#[test]
fn block_changed_ack_matches_vanilla() {
    let body = body(clientbound::BLOCK_CHANGED_ACK, "ac02");
    let packet = Clientbound::BlockChangedAck(BlockChangedAck {
        sequence: VarInt(300),
    });
    assert_eq!(Clientbound::decode(&body).unwrap(), packet);
    let mut written = Vec::new();
    packet.encode(&mut written).unwrap();
    assert_eq!(written, body);
}

#[test]
fn block_event_matches_vanilla() {
    // A trapped chest at (-3, -60, 200), action 1, 255 looking.
    let body = body(clientbound::BLOCK_EVENT, "ffffff40000c8fc401ff8f04");
    let packet = Clientbound::BlockEvent(BlockEvent {
        position: BlockPos {
            x: -3,
            y: -60,
            z: 200,
        },
        action: 1,
        parameter: 255,
        block: VarInt(527),
    });
    assert_eq!(Clientbound::decode(&body).unwrap(), packet);
    let mut written = Vec::new();
    packet.encode(&mut written).unwrap();
    assert_eq!(written, body);
}

#[test]
fn block_update_matches_vanilla() {
    // Stone at (1, -2, 3).
    let body = body(clientbound::BLOCK_UPDATE, "0000004000003ffe01");
    let packet = Clientbound::BlockUpdate(BlockUpdate {
        position: BlockPos { x: 1, y: -2, z: 3 },
        state: VarInt(1),
    });
    assert_eq!(Clientbound::decode(&body).unwrap(), packet);
    let mut written = Vec::new();
    packet.encode(&mut written).unwrap();
    assert_eq!(written, body);
}

/// Window 0, state 0, slot 0, button 0, `Pickup`.
const CLICK: &str = "000000000000";

#[test]
fn what_vanilla_refuses_is_refused() {
    let click = serverbound::CONTAINER_CLICK;
    let creative = serverbound::SET_CREATIVE_MODE_SLOT;
    let empty_change = "000000";
    let hashed = "0300000000";
    for (id, hex) in [
        // 129 changed slots, then a negative number.
        (click, format!("{CLICK}8101{}00", empty_change.repeat(129))),
        (click, format!("{CLICK}ffffffff0f00")),
        // 257 removed components.
        (click, format!("{CLICK}00010101008102{}", "03".repeat(257))),
        // An unknown item and component.
        (click, format!("{CLICK}0001ffff03010000")),
        (click, format!("{CLICK}0001010101ff7f0000000000")),
        // 257 components.
        (
            click,
            format!("{CLICK}000101018102{}00", hashed.repeat(257)),
        ),
        (click, format!("{CLICK}0000ff")),
        // 100 items; component counts with a negative sum; a truncated value.
        (creative, "002464010000".to_owned()),
        (creative, "00240101ffffffff0f00".to_owned()),
        (creative, "002401010100037f00".to_owned()),
    ] {
        assert!(Serverbound::decode(&body(id, &hex)).is_err(), "{hex}");
    }
}

#[test]
fn what_vanilla_tolerates_is_accepted() {
    let click = serverbound::CONTAINER_CLICK;
    let creative = serverbound::SET_CREATIVE_MODE_SLOT;
    for (id, hex) in [
        (click, "0000000000090000".to_owned()),
        (click, format!("{CLICK}8001{}00", "000000".repeat(128))),
        (click, format!("{CLICK}00010101008002{}", "03".repeat(256))),
        (creative, "002463010000".to_owned()),
        (creative, "002464000000".to_owned()),
        (creative, "0024ffffffff0f".to_owned()),
        (creative, "00240101ffffffff0f020303".to_owned()),
        // Hand 5 and face 14, outside their enumerations.
        (
            serverbound::USE_ITEM_ON,
            "050000004000003ffe0e000000000000000000000000020200".to_owned(),
        ),
    ] {
        assert!(Serverbound::decode(&body(id, &hex)).is_ok(), "{hex}");
    }
}

#[test]
fn block_changes_and_level_events_match_vanilla() {
    // Section (-1, -4, 2): state 1 at (15, 3, 0), state 10479 at (2, 15, 14).
    let change = |state: i64, x: i64, y: i64, z: i64| VarLong(state << 12 | x << 8 | z << 4 | y);
    let blocks = Clientbound::SectionBlocksUpdate(SectionBlocksUpdate {
        section: -0x03ff_ffd0_0004,
        changes: List(vec![change(1, 15, 3, 0), change(10479, 2, 15, 14)]),
    });
    let event = Clientbound::LevelEvent(LevelEvent {
        event: 2001,
        position: BlockPos {
            x: -20,
            y: -60,
            z: 33,
        },
        data: 2397,
        global: false,
    });
    for (packet, id, hex) in [
        (
            blocks,
            clientbound::SECTION_BLOCKS_UPDATE,
            "fffffc00002ffffc02833eefe5bb14",
        ),
        (
            event,
            clientbound::LEVEL_EVENT,
            "000007d1fffffb0000021fc40000095d00",
        ),
    ] {
        let body = body(id, hex);
        let mut written = Vec::new();
        packet.encode(&mut written).unwrap();
        assert_eq!(written, body, "{hex}");
        assert_eq!(Clientbound::decode(&body).unwrap(), packet, "{hex}");
    }
}

#[test]
fn block_destruction_matches_vanilla() {
    let destroy = |entity, x, y, z, progress| {
        Clientbound::BlockDestruction(BlockDestruction {
            entity_id: VarInt(entity),
            position: BlockPos { x, y, z },
            progress,
        })
    };
    for (hex, packet) in [
        ("ac02ffffff4000007fc304", destroy(300, -3, -61, 7, 4)),
        // A stage of -1.
        ("010000007ffffff040ff", destroy(1, 1, 64, -1, 255)),
    ] {
        let body = body(clientbound::BLOCK_DESTRUCTION, hex);
        assert_eq!(Clientbound::decode(&body).unwrap(), packet, "{hex}");
        let mut written = Vec::new();
        packet.encode(&mut written).unwrap();
        assert_eq!(written, body, "{hex}");
    }
}

#[test]
fn a_sound_matches_vanilla() {
    // `block.stone.place`, id 1434, at (-19.5, -59.5, 33.5) for `SoundSource.BLOCKS`.
    let packet = Clientbound::Sound(Sound {
        sound: SoundHolder::Registered(1434),
        source: VarInt(4),
        x: -156,
        y: -476,
        z: 268,
        volume: 1.0,
        pitch: 0.8,
        seed: -1_234_567_890_123,
    });
    let hex = "9b0b04ffffff64fffffe240000010c3f8000003f4ccccdfffffee08e04fb35";
    let body = body(clientbound::SOUND, hex);
    let mut written = Vec::new();
    packet.encode(&mut written).unwrap();
    assert_eq!(written, body, "{hex}");
    assert_eq!(Clientbound::decode(&body).unwrap(), packet, "{hex}");
}
