//! `ClientboundUpdateAdvancementsPacket`, in the order of vanilla's codecs.

use blazerod_data::Item;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{
    AdvancementDisplay, AdvancementEntry, AdvancementProgress, UpdateAdvancements,
};
use blazerod_protocol::play::item::{ItemStack, ItemTemplate};
use blazerod_protocol::*;

fn unhex(hex: &str) -> Vec<u8> {
    let hex: String = hex.split_whitespace().collect();
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn an_advancement_and_its_progress() {
    let name = |id| Identifier::parse(id).unwrap();
    let packet = UpdateAdvancements {
        reset: true,
        added: List(vec![AdvancementEntry {
            id: name("b"),
            parent: Some(name("a")),
            display: Some(AdvancementDisplay {
                title: RawNbt(&[8, 0, 1, b't']),
                description: RawNbt(&[8, 0, 1, b'd']),
                icon: ItemTemplate(ItemStack::new(Item::STONE, 1)),
                frame: VarInt(2),
                toast: false,
                hidden: true,
                background: Some(name("g")),
            }),
            requirements: List(vec![List(vec![McString("c".into())])]),
            telemetry: true,
            x: 1.0,
            y: 2.0,
        }]),
        removed: List(vec![name("r")]),
        progress: List(vec![AdvancementProgress {
            id: name("b"),
            criteria: List(vec![(McString("c".into()), Some(1000))]),
        }]),
        show: false,
    };
    // `minecraft:` and one letter.
    let id = |letter: char| format!("0b 6d696e6563726166743a {:02x}", letter as u8);
    let expected = format!(
        "01 01 {} 01 {} 01 08000174 08000164 01 01 00 00 02 00000005 {} \
         01 01 0163 01 3f800000 40000000 01 {} 01 {} 01 0163 01 00000000000003e8 00",
        id('b'),
        id('a'),
        id('g'),
        id('r'),
        id('b'),
    );
    let packet = Clientbound::UpdateAdvancements(packet);
    let mut out = Vec::new();
    packet.encode(&mut out).unwrap();
    let mut start = Vec::new();
    VarInt(blazerod_data::packets::play::clientbound::UPDATE_ADVANCEMENTS)
        .encode(&mut start)
        .unwrap();
    assert_eq!(out, [start, unhex(&expected)].concat());
    assert_eq!(Clientbound::decode(&out), Ok(packet));
}
