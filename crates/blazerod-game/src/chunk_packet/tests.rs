//! What is sent of signs and spawners whose file is wrong. `vectors.txt` is what
//! vanilla's own `SignBlockEntity` and `SpawnerBlockEntity` send for the same data.

use blazerod_nbt::snbt::parse_argument;
use blazerod_nbt::{Compound, Tag, read_network, write_network};

use super::spawner_update;
use crate::sign;

fn compound(snbt: &str) -> Compound {
    let units: Vec<u16> = snbt.encode_utf16().collect();
    let (Tag::Compound(compound), _) = parse_argument(&units, 0).expect("SNBT") else {
        panic!("not a compound: {snbt}");
    };
    compound
}

/// What is left of vanilla's answer without what only its server uses.
fn without_server_only(expected: Compound) -> Compound {
    let mut kept = Compound::new();
    for (key, tag) in expected.iter() {
        let tag = match tag {
            Tag::Compound(data) if key.as_bytes() == b"SpawnData" => {
                let mut shown = Compound::new();
                shown.insert("entity", data.get("entity").unwrap().clone());
                Tag::Compound(shown)
            }
            tag => tag.clone(),
        };
        kept.insert(key.clone(), tag);
    }
    kept
}

#[test]
fn a_file_is_sent_as_vanilla_reads_it() {
    let mut lines = include_str!("vectors.txt").lines();
    let mut cases = 0;
    while let Some(line) = lines.next() {
        if line.starts_with('#') {
            continue;
        }
        let (kind, input) = line.split_once(' ').unwrap();
        let expected = compound(lines.next().unwrap().strip_prefix("= ").unwrap());
        let input = compound(input);
        let sent = match kind {
            "sign" => sign::update_tag(&input),
            _ => spawner_update(&input),
        };
        assert_eq!(sent, Tag::Compound(without_server_only(expected)), "{line}");
        cases += 1;
    }
    assert_eq!(cases, 56);
}

/// A selector or a dialog is not read by this server yet: it is sent as the file has it.
#[test]
fn a_line_this_server_cannot_read_stays_as_it_is() {
    let line = r#"{selector:"@p",extra:["!"]}"#;
    let input = compound(&format!(
        r#"{{front_text:{{messages:[{line},"b","c","d"],filtered_messages:["a","b","c",{line}]}}}}"#
    ));
    let Tag::Compound(sent) = sign::update_tag(&input) else {
        panic!("not a compound");
    };
    let Some(Tag::Compound(front)) = sent.get("front_text") else {
        panic!("no front");
    };
    let line = Tag::Compound(compound(line));
    for (key, at) in [("messages", 0), ("filtered_messages", 3)] {
        let Some(Tag::List(lines)) = front.get(key) else {
            panic!("no {key}");
        };
        assert_eq!(lines[at], line, "{key}");
    }
}

/// Whether a client reads what `sent` is, and it is smaller than it was.
fn read_by_a_client(sent: &Tag) -> usize {
    let mut bytes = Vec::new();
    write_network(Some(sent), &mut bytes).unwrap();
    read_network(&bytes, blazerod_nbt::DEFAULT_QUOTA).unwrap();
    bytes.len()
}

/// A sign whose first line has `lines` times 60 000 characters.
fn long_sign(lines: usize) -> Compound {
    let mut long = Compound::new();
    long.insert("text", Tag::String("".into()));
    let part = Tag::String("a".repeat(60_000).as_str().into());
    long.insert("extra", Tag::List(vec![part; lines]));
    let mut messages = vec![Tag::Compound(long)];
    messages.resize(4, Tag::String("b".into()));
    let mut side = Compound::new();
    side.insert("messages", Tag::List(messages));
    side.insert("color", Tag::String("red".into()));
    let mut entry = Compound::new();
    entry.insert("front_text", Tag::Compound(side));
    entry.insert("is_waxed", Tag::Byte(1));
    entry
}

#[test]
fn a_text_too_long_for_a_client_is_an_empty_one() {
    // 17 parts are 2 040 000 bytes of characters as the client counts them.
    assert!(read_by_a_client(&sign::update_tag(&long_sign(17))) > 1_000_000);
    let sent = sign::update_tag(&long_sign(18));
    assert!(read_by_a_client(&sent) < 1_000);
    let empty = sign::update_tag(&compound("{is_waxed:1b}"));
    assert_eq!(sent, empty);
}

#[test]
fn a_text_nested_too_deep_for_a_client_is_an_empty_one() {
    let nested = |levels: usize| {
        let mut line = Tag::String("a".into());
        for _ in 0..levels {
            let mut outer = Compound::new();
            outer.insert("text", Tag::String("".into()));
            outer.insert("extra", Tag::List(vec![line]));
            line = Tag::Compound(outer);
        }
        let mut messages = vec![line];
        messages.resize(4, Tag::String("".into()));
        let mut side = Compound::new();
        side.insert("messages", Tag::List(messages));
        let mut entry = Compound::new();
        entry.insert("back_text", Tag::Compound(side));
        entry
    };
    let empty = sign::update_tag(&Compound::new());
    // Two levels a component, under the three of the sign itself.
    let deep = sign::update_tag(&nested(254));
    assert_ne!(deep, empty);
    read_by_a_client(&deep);
    assert_eq!(sign::update_tag(&nested(255)), empty);
}

#[test]
fn a_creature_too_big_for_a_client_is_not_shown() {
    let spawner = |parts: usize| {
        let part = Tag::String("a".repeat(60_000).as_str().into());
        let mut creature = Compound::new();
        creature.insert("Tags", Tag::List(vec![part; parts]));
        let mut data = Compound::new();
        data.insert("entity", Tag::Compound(creature));
        let mut entry = Compound::new();
        entry.insert("Delay", Tag::Short(7));
        entry.insert("SpawnData", Tag::Compound(data));
        entry
    };
    let shown = |sent: Tag| {
        let Tag::Compound(sent) = sent else {
            panic!("not a compound");
        };
        assert_eq!(sent.get("Delay"), Some(&Tag::Short(7)));
        sent.get("SpawnData").is_some()
    };
    assert!(shown(spawner_update(&spawner(17))));
    assert!(!shown(spawner_update(&spawner(18))));
}
