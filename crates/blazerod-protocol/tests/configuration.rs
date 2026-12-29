//! One packet of the `configuration` state per ID. Reference bytes from `ConfigurationProtocols`
//! (vanilla 26.4.1), run outside the repository.

use blazerod_protocol::common::{clientbound as out, serverbound as sb};
use blazerod_protocol::configuration::{
    Clientbound as C, KnownPack, Serverbound as S, clientbound, serverbound,
};
use blazerod_protocol::cookie::{CookieRequest, CookieResponse};
use blazerod_protocol::*;

fn unhex(hex: &str) -> Vec<u8> {
    let hex = hex.replace(' ', "");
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

fn pack() -> KnownPack<'static> {
    KnownPack {
        namespace: text("minecraft"),
        id: text("core"),
        version: text("26.4.1"),
    }
}

/// `pack()` alone in a list.
const PACKS: &str = "01 096d696e656372616674 04636f7265 0632362e342e31";

#[test]
fn serverbound_matches_vanilla() {
    let tag = unhex("08000161");
    let cases = [
        (
            "00 05656e5f7573 0c 00 01 7f 01 00 01 00".to_owned(),
            S::ClientInformation(sb::ClientInformation {
                language: text("en_us"),
                view_distance: 12,
                chat_visibility: sb::ChatVisibility::Full,
                chat_colors: true,
                model_customisation: 0x7f,
                main_hand: sb::MainHand::Right,
                text_filtering: false,
                allows_listing: true,
                particle_status: sb::ParticleStatus::All,
            }),
        ),
        (
            "01 03613a62 00".to_owned(),
            S::CookieResponse(CookieResponse {
                key: id("a:b"),
                payload: None,
            }),
        ),
        (
            "02 0f6d696e6563726166743a6272616e64 0776616e696c6c61".to_owned(),
            S::CustomPayload(sb::CustomPayload::Brand(text("vanilla"))),
        ),
        (
            "03".to_owned(),
            S::FinishConfiguration(serverbound::FinishConfiguration {}),
        ),
        (
            "04 0000000000000009".to_owned(),
            S::KeepAlive(sb::KeepAlive { id: 9 }),
        ),
        ("05 00000009".to_owned(), S::Pong(sb::Pong { id: 9 })),
        (
            "06 00000000000000000000000000000001 03".to_owned(),
            S::ResourcePack(sb::ResourcePack {
                id: Uuid(1),
                action: sb::ResourcePackAction::Accepted,
            }),
        ),
        (
            format!("07 {PACKS}"),
            S::SelectKnownPacks(serverbound::SelectKnownPacks {
                known_packs: List(vec![pack()]),
            }),
        ),
        (
            "08 03613a62 04 08000161".to_owned(),
            S::CustomClickAction(sb::CustomClickAction {
                id: id("a:b"),
                payload: Some(&tag),
            }),
        ),
        (
            "09".to_owned(),
            S::AcceptCodeOfConduct(serverbound::AcceptCodeOfConduct {}),
        ),
    ];
    for (hex, packet) in cases {
        assert_eq!(bytes(&packet), unhex(&hex));
        assert_eq!(S::decode(&unhex(&hex)), Ok(packet));
    }
}

#[test]
fn clientbound_matches_vanilla() {
    // Component "hi"; dialog `{title: "t", type: "minecraft:notice"}`; registry data `{a: 1b}`.
    let hi = unhex("0800026869");
    let dialog =
        unhex("0a 0800057469746c65 000174 08000474797065 00106d696e6563726166743a6e6f74696365 00");
    let data = unhex("0a 01000161 01 00");
    let cases = [
        (
            "00 03613a62".to_owned(),
            C::CookieRequest(CookieRequest { key: id("a:b") }),
        ),
        (
            "01 0f6d696e6563726166743a6272616e64 0776616e696c6c61".to_owned(),
            C::CustomPayload(out::CustomPayload::Brand(text("vanilla"))),
        ),
        (
            "02 0800026869".to_owned(),
            C::Disconnect(out::Disconnect {
                reason: RawNbt(&hi),
            }),
        ),
        (
            "03".to_owned(),
            C::FinishConfiguration(clientbound::FinishConfiguration {}),
        ),
        (
            "04 0000000000000009".to_owned(),
            C::KeepAlive(out::KeepAlive { id: 9 }),
        ),
        ("05 00000009".to_owned(), C::Ping(out::Ping { id: 9 })),
        ("06".to_owned(), C::ResetChat(clientbound::ResetChat {})),
        (
            "07 03723a72 02 03613a61 00 03613a62 01 0a010001610100".to_owned(),
            C::RegistryData(clientbound::RegistryData {
                registry: id("r:r"),
                entries: List(vec![
                    clientbound::RegistryEntry {
                        id: id("a:a"),
                        data: None,
                    },
                    clientbound::RegistryEntry {
                        id: id("a:b"),
                        data: Some(RawNbt(&data)),
                    },
                ]),
            }),
        ),
        (
            "08 00".to_owned(),
            C::ResourcePackPop(out::ResourcePackPop { id: None }),
        ),
        (
            "09 00000000000000000000000000000001 0175 026162 01 00".to_owned(),
            C::ResourcePackPush(out::ResourcePackPush {
                id: Uuid(1),
                url: text("u"),
                hash: text("ab"),
                required: true,
                prompt: None,
            }),
        ),
        (
            "0a 01 0b6d696e6563726166743a70".to_owned(),
            C::PostEffects(out::PostEffects {
                post_effects: List(vec![id("p")]),
            }),
        ),
        (
            "0b 03613a62 020102".to_owned(),
            C::StoreCookie(out::StoreCookie {
                key: id("a:b"),
                payload: ByteArray(&[1, 2]),
            }),
        ),
        (
            "0c 0168 dec701 01 0161 0162".to_owned(),
            C::Transfer(out::Transfer {
                host: text("h"),
                port: VarInt(25566),
                properties: List(vec![(text("a"), text("b"))]),
            }),
        ),
        (
            "0d 01 116d696e6563726166743a76616e696c6c61".to_owned(),
            C::UpdateEnabledFeatures(clientbound::UpdateEnabledFeatures {
                features: List(vec![id("vanilla")]),
            }),
        ),
        (
            "0e 01 03723a72 01 03743a74 02 00ac02".to_owned(),
            C::UpdateTags(out::UpdateTags {
                registries: List(vec![out::RegistryTags {
                    registry: id("r:r"),
                    tags: List(vec![(id("t:t"), List(vec![VarInt(0), VarInt(300)]))]),
                }]),
            }),
        ),
        (
            format!("0f {PACKS}"),
            C::SelectKnownPacks(clientbound::SelectKnownPacks {
                known_packs: List(vec![pack()]),
            }),
        ),
        (
            "10 01 016b 0176".to_owned(),
            C::CustomReportDetails(out::CustomReportDetails {
                details: List(vec![(text("k"), text("v"))]),
            }),
        ),
        (
            "11 01 01 09 017a".to_owned(),
            C::ServerLinks(out::ServerLinks {
                links: List(vec![(
                    out::LinkLabel::Known(out::KnownLinkType::Announcements),
                    text("z"),
                )]),
            }),
        ),
        ("12".to_owned(), C::ClearDialog(out::ClearDialog {})),
        (
            "13 0a0800057469746c6500017408000474797065 00106d696e6563726166743a6e6f7469636500"
                .to_owned(),
            C::ShowDialog(clientbound::ShowDialog {
                dialog: RawNbt(&dialog),
            }),
        ),
        (
            "14 0772756c65732c20".to_owned(),
            C::CodeOfConduct(clientbound::CodeOfConduct {
                code_of_conduct: text("rules, "),
            }),
        ),
    ];
    for (hex, packet) in cases {
        assert_eq!(bytes(&packet), unhex(&hex), "{hex}");
        assert_eq!(C::decode(&unhex(&hex)), Ok(packet));
    }
}

/// Prefix, then `count` times `item`.
fn list(prefix: &[u8], count: usize, item: &[u8]) -> Vec<u8> {
    [prefix, &bytes(&VarInt(count as i32)), &item.repeat(count)].concat()
}

#[test]
fn known_pack_count_is_bounded_like_vanilla() {
    assert!(S::decode(&list(&[7], 64, &[0; 3])).is_ok());
    assert_eq!(
        S::decode(&list(&[7], 65, &[0; 3])),
        Err(Error::TooLong { len: 65, max: 64 })
    );
    // The server's list is not bounded.
    assert!(C::decode(&list(&[15], 65, &[0; 3])).is_ok());
}

/// `ByteBufCodecs.TAG`: 2 MiB quota per entry.
#[test]
fn registry_entry_quota_matches_vanilla() {
    let entry = |n: usize| {
        let head = [7, 1, b'r', 1, 1, b'e', 1, 7];
        [&head[..], &(n as i32).to_be_bytes(), &vec![0; n]].concat()
    };
    assert!(C::decode(&entry(2_097_152 - 24)).is_ok());
    assert_eq!(
        C::decode(&entry(2_097_152 - 23)),
        Err(Error::Nbt(blazerod_nbt::Error::TooBig))
    );
}

#[test]
fn hostile_counts_and_ids_are_refused() {
    // `new HashMap<>(-1)` and the like throw: a negative number is rejected.
    for packet in [7, 10, 13, 14, 15, 16, 17] {
        let body = [&[packet][..], &bytes(&VarInt(-1))].concat();
        assert_eq!(
            C::decode(
                &[
                    &body[..1],
                    &[1, b'r'][..usize::from(packet == 7) * 2],
                    &body[1..]
                ]
                .concat()
            ),
            Err(Error::NegativeLength(-1)),
            "{packet}"
        );
        // Huge number without the elements: no allocation based on it.
        let mut huge = vec![packet];
        huge.extend([1, b'r'].iter().take(usize::from(packet == 7) * 2));
        huge.extend(bytes(&VarInt(i32::MAX)));
        assert!(C::decode(&huge).is_err(), "{packet}");
    }
    assert_eq!(S::decode(&[10]), Err(Error::UnknownPacket(10)));
    assert_eq!(C::decode(&[22]), Err(Error::UnknownPacket(22)));
    assert_eq!(S::decode(&[3, 0]), Err(Error::TrailingBytes(1)));
}

/// `Dialog.CONTEXT_FREE_STREAM_CODEC` is "trusted": no quota.
#[test]
fn show_dialog_is_trusted() {
    // Beyond the 2 MiB of the ordinary quota.
    let n = 3_000_000_i32;
    let body = [&[19, 7][..], &n.to_be_bytes(), &vec![0; n as usize]].concat();
    assert!(C::decode(&body).is_ok());
}
