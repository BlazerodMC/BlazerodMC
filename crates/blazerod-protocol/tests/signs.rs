//! The packets of signs. Bytes written by the vanilla 26.4.1 codecs, run by a Java program
//! outside the repository from the same values.

use blazerod_data::BlockEntityType;
use blazerod_data::packets::play::clientbound as out_ids;
use blazerod_data::packets::play::serverbound as ids;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::clientbound::{OpenSignEditor, SignSide};
use blazerod_protocol::play::serverbound::SignUpdate;
use blazerod_protocol::play::{BlockEntityData, Clientbound, Serverbound};
use blazerod_protocol::{BlockPos, Encode, McString};

const POSITION: BlockPos = BlockPos {
    x: -5,
    y: -60,
    z: 7,
};

fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn body(id: i32, hex: &str) -> Vec<u8> {
    let mut body = vec![u8::try_from(id).unwrap()];
    body.extend(unhex(hex));
    body
}

fn update(lines: [&str; 4], side: SignSide) -> Serverbound<'_> {
    let [first, second, third, fourth] = lines.map(|line| McString(line.into()));
    Serverbound::SignUpdate(SignUpdate {
        position: POSITION,
        first,
        second,
        third,
        fourth,
        side,
    })
}

#[test]
fn the_text_typed_is_read_as_vanilla_writes_it() {
    let bytes = body(ids::SIGN_UPDATE, "fffffec000007fc401610004c3a92062016401");
    let packet = update(["a", "", "é b", "d"], SignSide::Front);
    let mut written = Vec::new();
    packet.encode(&mut written).unwrap();
    assert_eq!(written, bytes);
    assert_eq!(Serverbound::decode(&bytes), Ok(packet));

    // Any number but that of the front is the back (`ByIdMap.zero`).
    let mut odd = bytes.clone();
    *odd.last_mut().unwrap() = 2;
    let back = update(["a", "", "é b", "d"], SignSide::Back);
    assert_eq!(Serverbound::decode(&odd), Ok(back));
}

#[test]
fn a_line_has_at_most_384_characters_and_there_are_four() {
    for at in 0..4 {
        for (len, fits) in [(384, true), (385, false)] {
            let long = "é".repeat(len);
            let mut lines = ["", "", "", ""];
            lines[at] = &long;
            let mut bytes = body(ids::SIGN_UPDATE, "fffffec000007fc4");
            for line in lines {
                McString::<400>(line.into()).encode(&mut bytes).unwrap();
            }
            bytes.push(1);
            assert_eq!(Serverbound::decode(&bytes).is_ok(), fits, "{at} {len}");
        }
    }
    let three = body(ids::SIGN_UPDATE, "fffffec000007fc4016100016401");
    assert!(Serverbound::decode(&three).is_err());
    let five = body(
        ids::SIGN_UPDATE,
        "fffffec000007fc401610161016101610161 01"
            .replace(' ', "")
            .as_str(),
    );
    assert!(Serverbound::decode(&five).is_err());
}

#[test]
fn the_editor_and_the_data_are_written_as_vanilla_writes_them() {
    let open = Clientbound::OpenSignEditor(OpenSignEditor {
        position: POSITION,
        side: SignSide::Back,
    });
    let mut tag = Compound::new();
    tag.insert("is_waxed", Tag::Byte(1));
    let data = Clientbound::BlockEntityData(BlockEntityData {
        position: POSITION,
        kind: BlockEntityType::HANGING_SIGN,
        tag: Some(Tag::Compound(tag)),
    });
    for (packet, id, hex) in [
        (open, out_ids::OPEN_SIGN_EDITOR, "fffffec000007fc400"),
        (
            data,
            out_ids::BLOCK_ENTITY_DATA,
            "fffffec000007fc4080a01000869735f77617865640100",
        ),
    ] {
        let mut written = Vec::new();
        packet.encode(&mut written).unwrap();
        assert_eq!(written, body(id, hex));
        assert_eq!(Clientbound::decode(&written), Ok(packet));
    }
}
