//! `set_equipment`, `set_carried_item`, `player_action` and `container_set_slot`, against the bytes
//! written by the vanilla codecs.

use blazerod_data::Item;
use blazerod_data::packets::play::{clientbound, serverbound};
use blazerod_protocol::play::clientbound::ContainerSetSlot;
use blazerod_protocol::play::entity::{EquipmentSlot, SetEquipment};
use blazerod_protocol::play::item::{Component, ItemStack};
use blazerod_protocol::play::serverbound::PlayerActionKind;
use blazerod_protocol::play::{Clientbound, Serverbound};
use blazerod_protocol::{BlockPos, Encode, VarInt};

fn body(id: i32, hex: &str) -> Vec<u8> {
    let mut body = Vec::new();
    VarInt(id).encode(&mut body).unwrap();
    let byte = |i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
    body.extend((0..hex.len()).step_by(2).map(byte));
    body
}

fn stack(name: &str, count: i32) -> ItemStack {
    ItemStack::new(Item::from_name(name).unwrap(), count)
}

#[test]
fn set_equipment_matches_vanilla() {
    use EquipmentSlot::{Body, Feet, Head, MainHand, OffHand, Saddle};
    let mut sword = stack("minecraft:diamond_sword", 1);
    sword.added.push(Component::Damage(VarInt(17)));
    let empty = ItemStack::EMPTY;
    let vectors = [
        (
            "ac028001b108010003118101bf0b00008201d20800000540010000",
            300,
            vec![
                (MainHand, sword.clone()),
                (OffHand, stack("minecraft:shield", 1)),
                (Feet, stack("minecraft:iron_boots", 1)),
                (Head, stack("minecraft:stone", 64)),
            ],
        ),
        (
            "010540010000",
            1,
            vec![(Head, stack("minecraft:stone", 64))],
        ),
        ("070001b10801000311", 7, vec![(MainHand, sword)]),
        ("070000", 7, vec![(MainHand, empty.clone())]),
        (
            "0286000700",
            2,
            vec![(Body, empty.clone()), (Saddle, empty)],
        ),
    ];
    for (hex, entity, slots) in vectors {
        let body = body(clientbound::SET_EQUIPMENT, hex);
        let packet = Clientbound::SetEquipment(SetEquipment {
            entity_id: VarInt(entity),
            slots,
        });
        assert_eq!(Clientbound::decode(&body).unwrap(), packet, "{hex}");
        let mut written = Vec::new();
        packet.encode(&mut written).unwrap();
        assert_eq!(written, body, "{hex}");
    }
}

#[test]
fn set_equipment_refusals() {
    // A slot 8; an announced list that continues and stops.
    for hex in ["010800", "018000"] {
        let body = body(clientbound::SET_EQUIPMENT, hex);
        assert!(Clientbound::decode(&body).is_err(), "{hex}");
    }
    let none = Clientbound::SetEquipment(SetEquipment {
        entity_id: VarInt(1),
        slots: Vec::new(),
    });
    assert!(none.encode(&mut Vec::new()).is_err());
}

#[test]
fn set_carried_item_matches_vanilla() {
    for (hex, slot) in [("0000", 0), ("0008", 8), ("ffff", -1), ("7fff", i16::MAX)] {
        let body = body(serverbound::SET_CARRIED_ITEM, hex);
        let Ok(Serverbound::SetCarriedItem(packet)) = Serverbound::decode(&body) else {
            panic!("{hex}");
        };
        assert_eq!(packet.slot, slot);
    }
}

#[test]
fn player_action_matches_vanilla() {
    use PlayerActionKind as A;
    let actions = [
        A::StartDestroyBlock,
        A::ChangeDestroyDirection,
        A::AbortDestroyBlock,
        A::StopDestroyBlock,
        A::DropAllItems,
        A::DropItem,
        A::ReleaseUseItem,
        A::CancelUseItem,
        A::SwapItemWithOffhand,
        A::Stab,
    ];
    for (ordinal, action) in actions.into_iter().enumerate() {
        // The block (1, -2, 3), the east face, sequence 0.
        let hex = format!("{ordinal:02x}0000004000003ffe0500");
        let body = body(serverbound::PLAYER_ACTION, &hex);
        let Ok(Serverbound::PlayerAction(packet)) = Serverbound::decode(&body) else {
            panic!("{hex}");
        };
        assert_eq!(packet.action, action);
        assert_eq!(packet.position, BlockPos { x: 1, y: -2, z: 3 });
        assert_eq!((packet.direction, packet.sequence.0), (5, 0));
    }
    let unknown = body(serverbound::PLAYER_ACTION, "0a0000004000003ffe0500");
    assert!(Serverbound::decode(&unknown).is_err());
}

#[test]
fn container_set_slot_matches_vanilla() {
    let mut sword = stack("minecraft:diamond_sword", 1);
    sword.added.push(Component::Damage(VarInt(17)));
    let vectors = [
        ("0002002401b10801000311", 2, 36, sword.clone()),
        ("0003002d00", 3, 45, ItemStack::EMPTY),
        ("00ffff01002d01b10801000311", 32767, 45, sword),
    ];
    for (hex, state, slot, item) in vectors {
        let body = body(clientbound::CONTAINER_SET_SLOT, hex);
        let packet = Clientbound::ContainerSetSlot(ContainerSetSlot {
            container_id: VarInt(0),
            state_id: VarInt(state),
            slot,
            item,
        });
        assert_eq!(Clientbound::decode(&body).unwrap(), packet, "{hex}");
        let mut written = Vec::new();
        packet.encode(&mut written).unwrap();
        assert_eq!(written, body, "{hex}");
    }
}
