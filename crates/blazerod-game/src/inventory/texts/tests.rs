//! Named stacks against the bytes of vanilla's own classes (`xtask/java/ItemWire.java`).

use blazerod_data::Item;
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::play::item::{Component, ItemStack, Value};
use blazerod_protocol::{Decode, Reader};

use super::{Verdict, settle, verdict};
use crate::inventory::{Stack, wire_stack};

thread_local! {
    /// The texts read on this thread.
    pub(super) static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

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
            Component::WrittenBook(book) => {
                for page in &book.pages {
                    found.push(tag(&page.raw));
                    found.extend(page.filtered.iter().map(|page| tag(page)));
                }
            }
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
    assert_eq!(vectors.lines().count(), 30);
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
        // The books, but for their pages which are compared above.
        for (a, b) in ours.added.iter().zip(&theirs.added) {
            match (a, b) {
                (Component::WrittenBook(a), Component::WrittenBook(b)) => assert_eq!(
                    (&a.title, &a.author, a.generation, a.resolved),
                    (&b.title, &b.author, b.generation, b.resolved),
                    "{file}"
                ),
                (Component::Profile(a), Component::Profile(b)) => assert_eq!(a, b, "{file}"),
                (Component::WritableBook(a), Component::WritableBook(b)) => {
                    assert_eq!(a, b, "{file}");
                }
                _ => {}
            }
        }
        // The stacks which a stack holds, once both are written the same way.
        if texts(&ours).is_empty() {
            let mut theirs_settled = theirs.clone();
            assert_eq!(settle(&mut theirs_settled), Verdict::Text, "{file}");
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
        // A fault behind a form which is not read.
        "[{selector:\"@a\"},{translate:5}]",
        "{selector:\"@a\",color:\"no such\"}",
        "{selector:\"@a\"}",
        "{text:\"a\",hover_event:{action:\"show_item\",id:\"minecraft:stone\"}}",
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
        assert_eq!(
            settle(&mut wire),
            Verdict::Text,
            "{bad}: left in a held stack"
        );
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

/// The bounds of the two books: a hundred pages of 1,024, a title of 32, a generation of 3.
#[test]
fn a_book_past_its_bounds_is_not_sent() {
    let sent = |kind: &str, content: String| {
        let file = format!(
            "{{id:\"minecraft:{kind}_book\",components:{{\"minecraft:{kind}_book_content\":{content}}}}}"
        );
        !wire_stack(&stack(&file)).added.is_empty()
    };
    let pages = |count: usize| vec!["\"p\""; count].join(",");
    let long = |length: usize| "a".repeat(length);
    for (count, fits) in [(100, true), (101, false)] {
        let content = format!("{{pages:[{}]}}", pages(count));
        assert_eq!(sent("writable", content), fits, "{count} pages");
    }
    for (length, fits) in [(1024, true), (1025, false)] {
        let content = format!("{{pages:[\"{}\"]}}", long(length));
        assert_eq!(sent("writable", content), fits, "a page of {length}");
    }
    for (length, generation, fits) in [(32, 3, true), (33, 0, false), (1, 4, false), (1, -1, false)]
    {
        let content = format!(
            "{{title:\"{}\",author:\"a\",generation:{generation}}}",
            long(length)
        );
        assert_eq!(sent("written", content), fits, "{length} {generation}");
    }
}

/// Three thousand texts of every form, sound and broken and nested, with whether vanilla's
/// decoder takes each (`xtask/java/TextVerdicts.java`): none of those which it refuses is ever
/// sent.
#[test]
fn what_is_sent_is_what_vanilla_reads() {
    let (mut sent, mut refused) = (0, 0);
    for line in include_str!("verdicts.txt").lines() {
        let (reads, text) = line.split_once('\t').expect(line);
        let units: Vec<u16> = text.encode_utf16().collect();
        let Ok((value, _)) = snbt::parse_argument(&units, 0) else {
            panic!("not SNBT: {text}");
        };
        let mut raw = Compound::new();
        raw.insert("id", Tag::String("minecraft:stick".into()));
        let mut components = Compound::new();
        components.insert("minecraft:custom_name", value.clone());
        raw.insert("components", Tag::Compound(components));
        let wire = wire_stack(&Stack::new(Item::STICK, 1, raw));
        refused += usize::from(reads == "0");
        if wire.added.is_empty() {
            // One which vanilla reads is only held back for a form which is not read here, and
            // none which it reads is taken for one which ends a connection.
            if reads == "1" {
                assert_ne!(verdict(&value), Verdict::NoText, "{text}");
            }
        } else {
            sent += 1;
            assert_eq!(reads, "1", "{text}");
        }
    }
    assert!(
        sent > 200 && refused > 200,
        "{sent} sent, {refused} refused"
    );
}

/// A name of 16 visible characters, and 16 properties at most.
#[test]
fn a_profile_past_its_bounds_is_not_sent() {
    let sent = |profile: String| {
        let file = format!(
            "{{id:\"minecraft:player_head\",components:{{\"minecraft:profile\":{profile}}}}}"
        );
        !wire_stack(&stack(&file)).added.is_empty()
    };
    for (name, fits) in [
        ("a".repeat(16), true),
        ("a".repeat(17), false),
        ("a b".to_owned(), false),
        ("é".to_owned(), false),
    ] {
        assert_eq!(sent(format!("\"{name}\"")), fits, "{name}");
    }
    for (count, fits) in [(16, true), (17, false)] {
        let one = vec!["{name:\"n\",value:\"v\"}"; count].join(",");
        assert_eq!(sent(format!("{{properties:[{one}]}}")), fits, "{count}");
    }
    // Vanilla reads a longer name by name, and cannot write it.
    for (length, fits) in [(64, true), (65, false)] {
        let name = "n".repeat(length);
        assert_eq!(
            sent(format!("{{properties:{{{name}:[\"x\"]}}}}")),
            fits,
            "{length}"
        );
    }
    assert!(!sent("{id:[I;1,2,3]}".to_owned()));
    assert!(!sent("{model:\"round\"}".to_owned()));
}

/// Ten sends of a menu with a book of 256 pages read each page once.
#[test]
fn a_text_is_read_once_however_often_it_is_sent() {
    let pages = vec!["\"p\""; 256].join(",");
    let book = stack(&format!(
        "{{id:\"minecraft:written_book\",components:{{\"minecraft:written_book_content\":\
         {{title:\"t\",author:\"a\",pages:[{pages}]}}}}}}"
    ));
    let before = READ.get();
    for _ in 0..10 {
        assert_eq!(wire_stack(&book).added.len(), 1);
        // A copy with another count is the same kind of stack.
        assert_eq!(wire_stack(&book.with_count(1)).added.len(), 1);
    }
    assert_eq!(READ.get() - before, 256);
}

/// 256 pages at most, each of 32,767 characters of JSON at most.
#[test]
fn a_page_and_their_number_are_bounded() {
    let sent = |pages: String| {
        let file = format!(
            "{{id:\"minecraft:written_book\",components:{{\"minecraft:written_book_content\":\
             {{title:\"t\",author:\"a\",pages:[{pages}]}}}}}}"
        );
        !wire_stack(&stack(&file)).added.is_empty()
    };
    let pages = |count: usize| vec!["\"p\""; count].join(",");
    assert!(sent(pages(256)));
    assert!(!sent(pages(257)));
    // A string of JSON stands between two quotes.
    assert!(sent(format!("\"{}\"", "a".repeat(32_765))));
    assert!(!sent(format!("\"{}\"", "a".repeat(32_766))));
}

/// A head written in two ways is one: vanilla compares what it read.
#[test]
fn a_head_written_in_two_ways_is_one() {
    let head = |profile: &str| {
        stack(&format!(
            "{{id:\"minecraft:player_head\",components:{{\"minecraft:profile\":{profile}}}}}"
        ))
    };
    assert!(head("\"Notch\"") == head("{name:\"Notch\"}"));
    assert!(head("{properties:{n:[\"v\"]}}") == head("{properties:[{name:\"n\",value:\"v\"}]}"));
    assert!(head("\"Notch\"") != head("\"notch\""));
}
