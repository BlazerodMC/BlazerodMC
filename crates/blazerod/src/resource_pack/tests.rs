//! Every expectation was compared with `DedicatedServerProperties.getServerPackInfo` and the
//! `ClientboundResourcePackPushPacket` codec of 26.4.1.

use std::collections::BTreeMap;

use blazerod_protocol::Uuid;
use blazerod_text::java_uuid;

use super::{ServerPack, name_uuid, read};

fn pack(keys: &[(&str, &str)]) -> Option<ServerPack> {
    let keys: BTreeMap<_, _> = keys
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    read(&keys)
}

#[test]
fn the_options_make_the_pack() {
    assert!(pack(&[]).is_none());
    assert!(pack(&[("resource-pack", ""), ("require-resource-pack", "true")]).is_none());
    // The URL is passed on as it is, whatever it looks like.
    let plain = pack(&[("resource-pack", "not a url")]).unwrap();
    assert_eq!((plain.url.as_str(), plain.hash.as_str()), ("not a url", ""));
    assert!(!plain.required && plain.prompt.is_none());

    let full = pack(&[
        ("resource-pack", "http://x/p.zip"),
        ("resource-pack-sha1", "abc"),
        ("resource-pack-hash", "old"),
        ("resource-pack-id", "1-2-3-4-5"),
        ("require-resource-pack", "true"),
        ("resource-pack-prompt", "\"hi\""),
    ])
    .unwrap();
    assert_eq!(full.hash, "abc");
    assert_eq!(full.id, Uuid(0x00000001_0002_0003_0004_000000000005));
    assert!(full.required);
    assert_eq!(full.prompt.unwrap().plain(), "hi");

    let old = [("resource-pack", "a"), ("resource-pack-hash", "old")];
    assert_eq!(pack(&old).unwrap().hash, "old");
    // An identifier which is not a UUID discards the pack.
    assert!(pack(&[("resource-pack", "a"), ("resource-pack-id", "nope")]).is_none());
}

#[test]
fn identifiers_are_those_of_java() {
    let url = "http://x/p.zip";
    let derived = 0xeb9dd898_69f7_3d78_864a_72175277a519;
    assert_eq!(name_uuid(url.as_bytes()), Uuid(derived));
    assert_eq!(pack(&[("resource-pack", url)]).unwrap().id, Uuid(derived));
    for (text, id) in [
        (
            "ABCDEF01-2345-6789-abcd-EF0123456789",
            Some(0xabcdef01_2345_6789_abcd_ef0123456789),
        ),
        // Groups of any length, of which the low digits are kept, with a plus sign.
        (
            "123456789-12345-12345-12345-12",
            Some(0x23456789_2345_2345_2345_000000000012),
        ),
        (
            "+1-+2-+3-+4-+5",
            Some(0x00000001_0002_0003_0004_000000000005),
        ),
        ("1-2-3-4", None),
        ("1-2-3-4-5-6", None),
        ("--3-4-5", None),
        (
            "0-f0001-0-0-0",
            Some(0x00000000_0001_0000_0000_000000000000),
        ),
        // The digits of any script, and full width letters.
        (
            "\u{ff21}-\u{661}-\u{ff13}-4-\u{ff45}",
            Some(0x0000000a_0001_0003_0004_00000000000e),
        ),
        ("\u{ff27}-2-3-4-5", None),
        ("g-2-3-4-5", None),
        ("1-2-3-4-5 ", None),
        ("ffffffffffffffffff-0-0-0-0", None),
        ("0000000000000000000000000000000000001-0-0-0-0", None),
    ] {
        assert_eq!(java_uuid(text), id.map(Uuid), "{text:?}");
    }
}

#[test]
fn the_prompt_is_what_can_be_read_of_it() {
    let prompt = |value: &str| {
        let keys = [("resource-pack", "a"), ("resource-pack-prompt", value)];
        pack(&keys).unwrap().prompt.map(|text| text.to_json())
    };
    let partial = prompt(r#"{"text":"a","color":"nope","bold":true}"#);
    assert_eq!(partial.as_deref(), Some(r#"{"text":"a","bold":true}"#));
    for unreadable in ["", "hi", "[]", r#"{"selector":"@p"}"#] {
        assert_eq!(prompt(unreadable), None, "{unreadable}");
    }
}
