//! `ItemParser`: an item and, in brackets, what its stack changes of its components.
//! Values are SNBT, read by the codec of their component ([`Component::parse`]).

use blazerod_data::synced::TAGS;
use blazerod_data::{DataComponentType, Item};
use blazerod_nbt::{Tag, snbt};
use blazerod_protocol::Identifier;
use blazerod_protocol::play::item::{Component, MAX_VALUE_DEPTH, Refusal};

use super::reader::{Reader, SyntaxError};
use crate::block_data;
use crate::inventory::texts::{Verdict, verdict};

/// `ItemInput`.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemInput {
    pub item: Item,
    /// The components given to the item, each type once.
    pub added: Vec<Component>,
    /// The components taken off the item.
    pub removed: Vec<DataComponentType>,
}

/// What a filter of items lets through (`ItemPredicateArgument`). The components between
/// brackets are not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemPredicate {
    Any,
    Item(Item),
    /// The ids of the items of a tag.
    Tag(&'static [u16]),
}

impl ItemPredicate {
    #[must_use]
    pub fn matches(&self, item: Item) -> bool {
        match self {
            Self::Any => true,
            Self::Item(wanted) => item == *wanted,
            Self::Tag(ids) => ids.contains(&item.id()),
        }
    }
}

/// The tags of items, by their full names.
fn tags() -> impl Iterator<Item = (&'static str, &'static [u16])> {
    let items = TAGS.iter().filter(|tags| tags.registry == "minecraft:item");
    items.flat_map(|tags| tags.tags.iter().copied())
}

pub(super) fn parse_predicate(reader: &mut Reader) -> Result<ItemPredicate, SyntaxError> {
    let found = match reader.peek() {
        Some(unit) if unit == u16::from(b'*') => {
            reader.cursor += 1;
            ItemPredicate::Any
        }
        Some(unit) if unit == u16::from(b'#') => {
            reader.cursor += 1;
            skip_whitespace(reader);
            let id = written_id(reader)?;
            let Some((_, ids)) = tags().find(|(name, _)| *name == id.as_str()) else {
                let error = SyntaxError::new("arguments.item.tag.unknown", reader.cursor);
                return Err(error.arg(id.as_str().to_owned()));
            };
            ItemPredicate::Tag(ids)
        }
        _ => {
            let id = written_id(reader)?;
            let Some(item) = Item::from_name(id.as_str()) else {
                let error = SyntaxError::new("argument.item.id.invalid", reader.cursor);
                return Err(error.arg(id.as_str().to_owned()));
            };
            ItemPredicate::Item(item)
        }
    };
    if reader.peek() == Some(u16::from(b'[')) {
        let key = "The components of a filter are not supported yet";
        return Err(SyntaxError::new(key, reader.cursor));
    }
    Ok(found)
}

/// An id of which something is written: `identifier` takes nothing for `minecraft:`.
fn written_id(reader: &mut Reader) -> Result<Identifier, SyntaxError> {
    let start = reader.cursor;
    let id = identifier(reader)?;
    if reader.cursor == start {
        return Err(SyntaxError::new("argument.id.invalid", start));
    }
    Ok(id)
}

/// Where the suggestions of a filter go, and what they are. Nothing once what is typed
/// names something: only brackets would follow.
pub(super) fn predicate_suggestions(reader: &mut Reader) -> (usize, Vec<String>) {
    let start = reader.cursor;
    let typed = String::from_utf16_lossy(&reader.input[start..]).to_ascii_lowercase();
    if parse_predicate(reader).is_ok() {
        return (start, Vec::new());
    }
    if let Some(tag) = typed.strip_prefix('#') {
        let names: Vec<&str> = tags().map(|(name, _)| name).collect();
        let found = filtered(&names, tag).map(str::to_owned).collect();
        return (start + 1, found);
    }
    let marks = ["#", "*"].into_iter().filter(|_| typed.is_empty());
    let items = filtered(Item::REGISTRY.entries, &typed);
    (start, marks.chain(items).map(str::to_owned).collect())
}

/// The components without a codec, which no command names (`isTransient`).
const TRANSIENT: [&str; 3] = [
    "minecraft:creative_slot_lock",
    "minecraft:additional_trade_cost",
    "minecraft:map_post_processing",
];

/// What completes the line where the parser stops (`ItemParser.SuggestionsVisitor`).
#[derive(Clone, Copy)]
enum Offer {
    Item,
    Start,
    Nothing,
    /// After `[` and `,`: `!`, or a component and its `=`.
    Entry,
    Component,
    Assignment,
    Next,
}

pub(super) fn parse(reader: &mut Reader) -> Result<ItemInput, SyntaxError> {
    read(reader, &mut Offer::Nothing)
}

fn read(reader: &mut Reader, offer: &mut Offer) -> Result<ItemInput, SyntaxError> {
    *offer = Offer::Item;
    let start = reader.cursor;
    let id = identifier(reader)?;
    let Some(item) = Item::from_name(id.as_str()) else {
        reader.cursor = start;
        let error = SyntaxError::new("argument.item.id.invalid", start);
        return Err(error.arg(id.as_str().to_owned()));
    };
    let mut input = ItemInput {
        item,
        added: Vec::new(),
        removed: Vec::new(),
    };
    *offer = Offer::Start;
    if reader.peek() == Some(u16::from(b'[')) {
        components(reader, offer, &mut input)?;
    }
    Ok(input)
}

fn components(
    reader: &mut Reader,
    offer: &mut Offer,
    input: &mut ItemInput,
) -> Result<(), SyntaxError> {
    reader.cursor += 1;
    *offer = Offer::Entry;
    let is = |reader: &Reader, wanted: u8| reader.peek() == Some(u16::from(wanted));
    while reader.peek().is_some() && !is(reader, b']') {
        skip_whitespace(reader);
        if is(reader, b'!') {
            reader.cursor += 1;
            *offer = Offer::Component;
            let component = component(reader)?;
            if input.has(component) {
                return Err(repeated(component));
            }
            input.removed.push(component);
            *offer = Offer::Nothing;
            skip_whitespace(reader);
        } else {
            let component = component(reader)?;
            if input.has(component) {
                return Err(repeated(component));
            }
            *offer = Offer::Assignment;
            skip_whitespace(reader);
            expect(reader, b'=', "=")?;
            *offer = Offer::Nothing;
            skip_whitespace(reader);
            input.added.push(value(reader, component)?);
            skip_whitespace(reader);
        }
        *offer = Offer::Next;
        if !is(reader, b',') {
            break;
        }
        reader.cursor += 1;
        skip_whitespace(reader);
        *offer = Offer::Entry;
        if reader.peek().is_none() {
            let key = "arguments.item.component.expected";
            return Err(SyntaxError::new(key, reader.cursor));
        }
    }
    expect(reader, b']', "]")?;
    *offer = Offer::Nothing;
    Ok(())
}

impl ItemInput {
    /// Whether the line already names this component.
    fn has(&self, component: DataComponentType) -> bool {
        self.removed.contains(&component) || self.added.iter().any(|c| c.kind() == component)
    }
}

/// `readComponent`: the value, then what its codec makes of it. An error of the codec is at
/// the start of the value.
fn value(reader: &mut Reader, kind: DataComponentType) -> Result<Component, SyntaxError> {
    let start = reader.cursor;
    let found = snbt::parse_argument_within(reader.input, start, MAX_VALUE_DEPTH);
    let (tag, end) = found.map_err(|error| {
        let found = SyntaxError::new(error.key, error.cursor);
        match error.arg {
            Some(arg) => found.arg(arg.into_owned()),
            None => found,
        }
    })?;
    reader.cursor = end;
    let unsupported = || {
        let key = "The value of %s is not supported yet";
        SyntaxError::new(key, start).arg(kind.name().to_owned())
    };
    let parsed = Component::parse(kind, &tag);
    // The protocol only sees the shape of a text: `/give` refuses one which says nothing, and
    // one which could not be sent.
    let texts = match (kind, &tag) {
        (DataComponentType::CUSTOM_NAME | DataComponentType::ITEM_NAME, _) => verdict(&tag),
        (DataComponentType::LORE, Tag::List(lines)) => {
            lines.iter().map(verdict).max().unwrap_or(Verdict::Text)
        }
        _ => Verdict::Text,
    };
    if parsed.is_ok() && texts != Verdict::Text {
        reader.cursor = start;
        return Err(match texts {
            Verdict::NotReadHere => unsupported(),
            _ => SyntaxError::new("arguments.item.component.malformed", start)
                .arg(kind.name().to_owned())
                .arg("Not a text component".to_owned()),
        });
    }
    // The data of a block entity which this server does not read would be lost.
    if let Ok(Component::BlockEntityData(..)) = &parsed
        && !block_data::reads(parsed.as_ref().ok().and_then(Component::to_nbt).as_ref())
    {
        reader.cursor = start;
        return Err(unsupported());
    }
    parsed.map_err(|refusal| {
        reader.cursor = start;
        match refusal {
            Refusal::Invalid(message) => {
                SyntaxError::new("arguments.item.component.malformed", start)
                    .arg(kind.name().to_owned())
                    .arg(message)
            }
            Refusal::Unsupported => unsupported(),
        }
    })
}

fn repeated(component: DataComponentType) -> SyntaxError {
    let error = SyntaxError::new("arguments.item.component.repeated", 0);
    error.arg(component.name().to_owned()).without_context()
}

/// `reader.expect`.
fn expect(reader: &mut Reader, wanted: u8, shown: &str) -> Result<(), SyntaxError> {
    if reader.peek() != Some(u16::from(wanted)) {
        let error = SyntaxError::new("parsing.expected", reader.cursor);
        return Err(error.arg(shown.to_owned()));
    }
    reader.cursor += 1;
    Ok(())
}

/// `StringReader.skipWhitespace`.
pub(super) fn skip_whitespace(reader: &mut Reader) {
    while reader.peek().is_some_and(snbt::is_whitespace) {
        reader.cursor += 1;
    }
}

/// `Identifier.read`.
pub(super) fn identifier(reader: &mut Reader) -> Result<Identifier, SyntaxError> {
    let start = reader.cursor;
    let allowed = |unit: u16| {
        u8::try_from(unit).is_ok_and(
            |b| matches!(b, b'0'..=b'9' | b'a'..=b'z' | b'_' | b':' | b'/' | b'.' | b'-'),
        )
    };
    while reader.peek().is_some_and(allowed) {
        reader.cursor += 1;
    }
    let text = String::from_utf16_lossy(&reader.input[start..reader.cursor]);
    Identifier::parse(&text).map_err(|_| {
        reader.cursor = start;
        SyntaxError::new("argument.id.invalid", start)
    })
}

/// `readComponentType`.
fn component(reader: &mut Reader) -> Result<DataComponentType, SyntaxError> {
    if reader.peek().is_none() {
        let key = "arguments.item.component.expected";
        return Err(SyntaxError::new(key, reader.cursor));
    }
    let start = reader.cursor;
    let id = identifier(reader)?;
    let found = DataComponentType::from_name(id.as_str());
    found
        .filter(|_| !TRANSIENT.contains(&id.as_str()))
        .ok_or_else(|| {
            reader.cursor = start;
            let error = SyntaxError::new("arguments.item.component.unknown", start);
            error.arg(id.as_str().to_owned())
        })
}

/// `matchesSubStr`: `pattern` starts `name`, or what follows one of its `.`, `_` and `/`.
fn starts_a_part(pattern: &str, name: &str) -> bool {
    let after = name.match_indices(['.', '_', '/']).map(|(at, _)| at + 1);
    std::iter::once(0)
        .chain(after)
        .any(|at| name[at..].starts_with(pattern))
}

/// `filterResources` of names with their namespace.
pub(super) fn filtered<'a>(names: &'a [&'a str], typed: &'a str) -> impl Iterator<Item = &'a str> {
    let matches = move |name: &&str| {
        let (namespace, path) = name.split_once(':').unwrap_or(("minecraft", name));
        if typed.contains(':') {
            starts_a_part(typed, name)
        } else {
            starts_a_part(typed, namespace) || starts_a_part(typed, path)
        }
    };
    names.iter().copied().filter(matches)
}

/// `fillSuggestions`: where the suggestions start, and them, for a line cut at the cursor.
pub(super) fn suggestions(reader: &mut Reader) -> (usize, Vec<String>) {
    let mut offer = Offer::Nothing;
    // The error leaves the reader where the suggestions go.
    let _ = read(reader, &mut offer);
    let start = reader.cursor;
    let typed = String::from_utf16_lossy(&reader.input[start..]).to_lowercase();
    let components = || {
        let names = DataComponentType::REGISTRY.entries;
        filtered(names, &typed).filter(|name| !TRANSIENT.contains(name))
    };
    let alone = |mark: &str| typed.is_empty().then(|| mark.to_owned());
    let mut values: Vec<String> = match offer {
        Offer::Item => {
            let names = Item::REGISTRY.entries;
            filtered(names, &typed).map(str::to_owned).collect()
        }
        Offer::Start => alone("[").into_iter().collect(),
        Offer::Nothing => Vec::new(),
        Offer::Entry => {
            let assigned = components().map(|name| format!("{name}="));
            std::iter::once("!".to_owned()).chain(assigned).collect()
        }
        Offer::Component => components().map(str::to_owned).collect(),
        Offer::Assignment => alone("=").into_iter().collect(),
        Offer::Next => [alone(","), alone("]")].into_iter().flatten().collect(),
    };
    values.retain(|value| {
        !value
            .encode_utf16()
            .eq(reader.input[start..].iter().copied())
    });
    (start, values)
}

#[cfg(test)]
mod tests {
    use blazerod_text::Text;

    use super::*;
    use crate::command::{ArgumentType, Tree, Value};

    /// `item_predicate.tsv` holds what vanilla's `ItemPredicateArgument` answers, from a
    /// Java program outside the repository, with the columns of `item.tsv`. Where it offers
    /// `[` for the components, which are not read here, nothing is offered.
    #[test]
    fn filters_of_items_are_read_and_completed_as_vanilla_does() {
        let mut cases = 0;
        for row in include_str!("item_predicate.tsv").lines() {
            let fields: Vec<&str> = row.split('\t').collect();
            let units: Vec<u16> = fields[1].encode_utf16().collect();
            let mut reader = Reader {
                input: &units,
                cursor: 0,
            };
            cases += 1;
            if fields[0] == "item-suggest" {
                let (start, mut values) = predicate_suggestions(&mut reader);
                values.sort();
                let start = if values.is_empty() { 0 } else { start };
                let shown = match values.len() {
                    0..=20 => values.join(" "),
                    many => format!("#{many} {} {}", values[0], values[many - 1]),
                };
                let (start, wanted) = (start.to_string(), fields.get(3).copied().unwrap_or(""));
                let expected = match wanted {
                    "[" | "" => ("0", ""),
                    wanted => (fields[2], wanted),
                };
                assert_eq!((start.as_str(), shown.as_str()), expected, "{row}");
                continue;
            }
            match parse_predicate(&mut reader) {
                Ok(_) => assert_eq!(
                    (fields[2], fields[3]),
                    ("ok", reader.cursor.to_string().as_str()),
                    "{row}"
                ),
                Err(error) => {
                    assert_eq!("err", fields[2], "{row}");
                    assert_eq!(error.cursor().to_string(), fields[3], "{row}");
                    let text = Text::translatable(fields[4].to_owned());
                    let text = fields[5..]
                        .iter()
                        .fold(text, |text, arg| text.arg((*arg).to_owned()));
                    assert_eq!(error.message(), text, "{row}");
                }
            }
        }
        assert_eq!(cases, 29);
    }

    #[test]
    fn a_filter_lets_through_what_it_names() {
        let read = |line: &str| {
            let units: Vec<u16> = line.encode_utf16().collect();
            parse_predicate(&mut Reader {
                input: &units,
                cursor: 0,
            })
        };
        let item = |name| Item::from_name(name).unwrap();
        let (stick, planks) = (item("minecraft:stick"), item("minecraft:oak_planks"));
        for (line, lets) in [
            ("*", [true, true]),
            ("stick", [true, false]),
            ("#planks", [false, true]),
        ] {
            let filter = read(line).unwrap();
            assert_eq!([stick, planks].map(|i| filter.matches(i)), lets, "{line}");
        }
        for line in ["stick[", "#planks[]", "*[damage=1]"] {
            assert!(read(line).is_err(), "{line}");
        }
    }

    /// `item.tsv` holds what vanilla's `ItemParser` answers, called by a Java program
    /// outside the repository: for `parse`, the line, then the cursor and what is read,
    /// or the cursor (-1 for none) and the key and argument of the error; for `suggest`,
    /// the line, where the suggestions start and them, a long list being its size, first
    /// and last.
    #[test]
    fn items_are_read_and_completed_as_vanilla_does() {
        let mut cases = 0;
        for row in include_str!("item.tsv").lines() {
            let fields: Vec<&str> = row.split('\t').collect();
            let units: Vec<u16> = fields[1].encode_utf16().collect();
            let mut reader = Reader {
                input: &units,
                cursor: 0,
            };
            cases += 1;
            if fields[0] == "suggest" {
                let (start, mut values) = suggestions(&mut reader);
                values.sort();
                let start = if values.is_empty() { 0 } else { start };
                let shown = match values.len() {
                    0..=20 => values.join(" "),
                    many => format!("#{many} {} {}", values[0], values[many - 1]),
                };
                assert_eq!(
                    (start.to_string().as_str(), shown.as_str()),
                    (fields[2], fields[3]),
                    "{row}"
                );
                continue;
            }
            let [_, _, outcome, cursor, expected] = fields[..] else {
                panic!("{row}");
            };
            let mut words = expected.split(' ');
            let first = words.next().unwrap().to_owned();
            match parse(&mut reader) {
                Ok(input) => {
                    let mut removed: Vec<&str> = input.removed.iter().map(|c| c.name()).collect();
                    removed.sort_unstable();
                    assert_eq!(
                        ("ok", input.item.name()),
                        (outcome, first.as_str()),
                        "{row}"
                    );
                    assert_eq!(removed, words.collect::<Vec<_>>(), "{row}");
                    assert_eq!(reader.cursor.to_string(), cursor, "{row}");
                }
                Err(error) => {
                    let text = words.fold(Text::translatable(first), |text, arg| {
                        text.arg(arg.to_owned())
                    });
                    let found = match error.context(fields[1]) {
                        Some(_) => error.cursor().to_string(),
                        None => "-1".to_owned(),
                    };
                    assert_eq!(("err", found.as_str()), (outcome, cursor), "{row}");
                    assert_eq!(error.message(), text, "{row}");
                }
            }
        }
        assert_eq!(cases, 58);
    }

    #[test]
    fn a_tree_reads_and_completes_an_item_argument() {
        let mut tree = Tree::default();
        let argument = tree.argument(Tree::<()>::ROOT, "item", ArgumentType::Item);
        tree.executes(argument, ());
        let parsed = tree.parse("stick[!damage]", 0, 0);
        let stages = parsed.stages().unwrap();
        let Value::Item(input) = &stages[0].arguments[0].1 else {
            panic!("{stages:?}");
        };
        assert_eq!(input.item.name(), "minecraft:stick");
        let found = tree.parse("stick[!dam", 0, 0).suggestions(10);
        assert_eq!((found.start, found.values.len()), (7, 4));
    }

    /// `item_values.tsv` holds what vanilla's `ItemParser` answers, asked as `item.tsv`:
    /// the line, then `ok`, the cursor and each component as its codec writes it (`!` for
    /// a removal), or `err`, the cursor, the key and the arguments.
    #[test]
    fn values_are_read_as_vanilla_does() {
        let mut cases = 0;
        for row in include_str!("item_values.tsv").lines() {
            let (line, expected) = row.split_once('\t').unwrap();
            let units: Vec<u16> = line.encode_utf16().collect();
            let mut reader = Reader {
                input: &units,
                cursor: 0,
            };
            cases += 1;
            match parse(&mut reader) {
                Ok(input) => {
                    let mut parts: Vec<String> = input
                        .added
                        .iter()
                        .map(|c| {
                            let value = c.to_nbt().unwrap();
                            format!("{}={}", c.kind().name(), snbt::to_string(&value))
                        })
                        .chain(input.removed.iter().map(|k| format!("{}!", k.name())))
                        .collect();
                    parts.sort();
                    parts.insert(0, format!("ok\t{}", reader.cursor));
                    assert_eq!(parts.join("\t"), expected, "{row}");
                }
                Err(error) => {
                    let mut fields = expected.split('\t');
                    assert_eq!(fields.next(), Some("err"), "{row}");
                    let at = match error.context(line) {
                        Some(_) => error.cursor().to_string(),
                        None => "-1".to_owned(),
                    };
                    assert_eq!(fields.next(), Some(at.as_str()), "{row}");
                    let key = fields.next().unwrap().to_owned();
                    let text = fields.fold(Text::translatable(key), |text, arg| {
                        text.arg(arg.to_owned())
                    });
                    assert_eq!(error.message(), text, "{row}");
                }
            }
        }
        assert_eq!(cases, 78);
    }

    /// What vanilla reads and this server does not.
    #[test]
    fn values_this_server_cannot_read_are_refused() {
        for (line, key) in [
            (
                "stick[food={nutrition:1,saturation:1}]",
                "The value of %s is not supported yet",
            ),
            (
                "stick[custom_data='{a:']",
                "arguments.item.component.malformed",
            ),
            (
                "stick[custom_data='{a:1} x']",
                "argument.nbt.trailing at position 6",
            ),
        ] {
            let units: Vec<u16> = line.encode_utf16().collect();
            let mut reader = Reader {
                input: &units,
                cursor: 0,
            };
            let error = parse(&mut reader).unwrap_err();
            let shown = format!("{:?}", error.message());
            assert!(shown.contains(key), "{line}: {shown}");
        }
    }
}
