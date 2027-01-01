//! Named stacks against the bytes of vanilla's own classes (`xtask/java/ItemWire.java`).

use blazerod_data::Item;
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::play::item::{Component, ItemStack, Value};
use blazerod_protocol::{Decode, Reader};

use super::settle;
use crate::inventory::{Stack, wire_stack};

/// A stack of a file, as the server holds it.
fn stack(text: &str) -> Stack {
    let units: Vec<u16> = text.encode_utf16().collect();
    let Ok((Tag::Compound(raw), _)) = snbt::parse_argument(&units, 0) else {
        panic!("not a compound: {text}");
    };
    let Some(Tag::String(id)) = raw.get("id") else {
        panic!("no item: {text}");
    };
    let item = Item::from_name(&id.to_string_lossy()).expect(text);
    let count = raw.get("count").and_then(Tag::as_int).unwrap_or(1);
    let mut entry = Compound::new();
    for (name, value) in raw
        .iter()
        .filter(|(name, _)| name.to_string_lossy() != "count")
    {
        entry.insert(name.clone(), value.clone());
    }
    Stack::new(item, count, entry)
}

fn tag(bytes: &[u8]) -> Tag {
    blazerod_nbt::read_network(bytes, u64::MAX)
        .unwrap()
        .0
        .unwrap()
}

/// The texts of a stack itself, as NBT, whose records have no order.
fn texts(stack: &ItemStack) -> Vec<Tag> {
    let mut found = Vec::new();
    for component in &stack.added {
        match component {
            Component::CustomName(bytes) | Component::ItemName(bytes) => found.push(tag(bytes)),
            Component::Lore(lines) => found.extend(lines.iter().map(|line| tag(line))),
            _ => {}
        }
    }
    found
}

/// Vanilla writes the components of a patch in the order of the file, ours stand in that of
/// their ids, in the stacks which a stack holds too.
fn in_order(stack: &mut ItemStack) {
    stack.added.sort_by_key(|component| component.kind().id());
    for component in &mut stack.added {
        if let Component::Data(_, value) = component {
            held_in_order(value);
        }
    }
}

fn held_in_order(value: &mut Value) {
    match value {
        Value::Stack(Some(stack)) => in_order(stack),
        Value::List(values) => values.iter_mut().for_each(held_in_order),
        Value::Record(fields) => fields.iter_mut().flatten().for_each(held_in_order),
        _ => {}
    }
}

#[test]
fn a_named_stack_is_sent_as_vanilla_sends_it() {
    let vectors = include_str!("vectors.txt");
    assert_eq!(vectors.lines().count(), 20);
    for line in vectors.lines() {
        let (file, hex) = line.split_once('\t').expect(line);
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
            .collect();
        let mut theirs = ItemStack::decode(&mut Reader::new(&bytes)).expect(file);
        in_order(&mut theirs);
        let ours = wire_stack(&stack(file));
        assert_eq!(
            (ours.item, ours.count),
            (theirs.item, theirs.count),
            "{file}"
        );
        let kinds = |stack: &ItemStack| stack.added.iter().map(Component::kind).collect::<Vec<_>>();
        assert_eq!(kinds(&ours), kinds(&theirs), "{file}");
        assert_eq!(texts(&ours), texts(&theirs), "{file}");
        // The stacks which a stack holds, once both are written the same way.
        if texts(&ours).is_empty() {
            let mut theirs_settled = theirs.clone();
            assert!(settle(&mut theirs_settled), "{file}");
            assert_eq!(ours, theirs_settled, "{file}");
        }
    }
}

/// What is no text component is never sent: a client would leave the game for it.
#[test]
fn what_is_no_text_is_not_sent() {
    for bad in [
        "{foo:1}",
        "{text:\"a\",color:\"no such\"}",
        "[]",
        "{translate:5}",
    ] {
        let file =
            format!("{{id:\"minecraft:stick\",components:{{\"minecraft:custom_name\":{bad}}}}}");
        assert_eq!(wire_stack(&stack(&file)).added, [], "{bad}");
        let file = format!(
            "{{id:\"minecraft:stick\",components:{{\"minecraft:lore\":[\"fine\",{bad}]}}}}"
        );
        assert_eq!(wire_stack(&stack(&file)).added, [], "{bad}");
        // In a stack which another holds, too.
        let file = format!(
            "{{id:\"minecraft:bundle\",components:{{\"minecraft:bundle_contents\":[\
             {{id:\"minecraft:stick\",components:{{\"minecraft:custom_name\":{bad}}}}}]}}}}"
        );
        let mut wire = wire_stack(&stack(&file));
        assert!(settle(&mut wire), "{bad}: left in a held stack");
    }
}

/// `ItemLore.MAX_LINES`.
#[test]
fn lore_holds_256_lines_at_most() {
    let lore = |lines: usize| {
        let lines = vec!["\"l\""; lines].join(",");
        let file =
            format!("{{id:\"minecraft:stick\",components:{{\"minecraft:lore\":[{lines}]}}}}");
        wire_stack(&stack(&file)).added.len()
    };
    assert_eq!((lore(256), lore(257)), (1, 0));
}
