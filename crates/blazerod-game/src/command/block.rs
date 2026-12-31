//! `BlockStateParser`: a block, or for a filter a tag of blocks, in brackets the
//! properties given to it, and in braces the data of its block entity, which a filter does
//! not take.

use std::collections::BTreeMap;

use blazerod_data::synced::TAGS;
use blazerod_data::{Block, BlockState};
use blazerod_nbt::Compound;

use super::argument::compound;
use super::item::{filtered, identifier, skip_whitespace};
use super::reader::{Reader, SyntaxError};
use crate::block_data;

/// `BlockInput`: the state to write, the properties which the line gave, and the data.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockInput {
    pub state: BlockState,
    pub properties: Vec<(&'static str, &'static str)>,
    pub data: Option<Compound>,
}

impl BlockInput {
    /// `state` with the given properties which it has.
    #[must_use]
    pub fn overwrite(&self, state: BlockState) -> BlockState {
        self.properties.iter().fold(state, |state, &(name, value)| {
            state.with_property(name, value).unwrap_or(state)
        })
    }
}

/// What a filter lets through (`BlockPredicateArgument`).
#[derive(Debug, Clone, PartialEq)]
pub enum BlockPredicate {
    /// This block, with the values given to its properties.
    Block(BlockInput),
    /// A block of this tag, which has each of these properties at this value.
    Tag {
        ids: &'static [u16],
        properties: BTreeMap<String, String>,
    },
}

impl BlockPredicate {
    #[must_use]
    pub fn matches(&self, state: BlockState) -> bool {
        match self {
            Self::Block(wanted) => {
                state.block() == wanted.state.block() && wanted.overwrite(state) == state
            }
            Self::Tag { ids, properties } => {
                ids.contains(&state.block().id())
                    && properties.iter().all(|(name, raw)| {
                        with_value(state, name, raw).is_some_and(|(with, _)| with == state)
                    })
            }
        }
    }
}

/// The tags of blocks, by their full names.
fn tags() -> impl Iterator<Item = (&'static str, &'static [u16])> {
    let blocks = TAGS
        .iter()
        .filter(|tags| tags.registry == "minecraft:block");
    blocks.flat_map(|tags| tags.tags.iter().copied())
}

fn tagged(ids: &'static [u16]) -> impl Iterator<Item = Block> {
    ids.iter().filter_map(|&id| Block::from_id(id))
}

/// What completes the line where the parser stops.
enum Offer {
    /// A block, or for a filter a tag too.
    Block {
        tags: bool,
    },
    /// A tag, once `#` is typed.
    Tag,
    /// `[`, after a tag of which a block has properties.
    TagStart(&'static [u16]),
    /// The names of the properties of the blocks of a tag, and `]` right after `[`.
    TagName {
        ids: &'static [u16],
        first: bool,
    },
    /// The values of a property in the blocks of a tag, `,` if another is left, and `]`.
    TagValue {
        ids: &'static [u16],
        name: String,
    },
    /// `[`, after a block which has properties, and `{`, where data may follow and the
    /// block has a block entity.
    Start(Block, bool),
    /// `{`, after the properties of a block which has a block entity.
    Data(Block),
    /// The names of the properties not given yet, and `]` right after `[`.
    Name {
        block: Block,
        given: Vec<&'static str>,
        first: bool,
    },
    Equals,
    Value(Block, &'static str),
    /// `]`, and `,` while a property is left.
    Next {
        more: bool,
    },
    Nothing,
}

pub(super) fn parse_predicate(reader: &mut Reader) -> Result<BlockPredicate, SyntaxError> {
    read_predicate(reader, &mut Offer::Nothing, &mut BTreeMap::new())
}

/// `properties`: where those of a tag go, kept when the line stops short.
fn read_predicate(
    reader: &mut Reader,
    offer: &mut Offer,
    properties: &mut BTreeMap<String, String>,
) -> Result<BlockPredicate, SyntaxError> {
    if reader.peek() != Some(u16::from(b'#')) {
        let found = read(reader, offer, true);
        return found.map(BlockPredicate::Block);
    }
    *offer = Offer::Tag;
    let start = reader.cursor;
    reader.cursor += 1;
    let id = identifier(reader)?;
    let Some((_, ids)) = tags().find(|(name, _)| *name == id.as_str()) else {
        reader.cursor = start;
        let error = SyntaxError::new("arguments.block.tag.unknown", start);
        return Err(error.arg(id.as_str().to_owned()));
    };
    *offer = Offer::TagStart(ids);
    if reader.peek() == Some(u16::from(b'[')) {
        tag_properties(reader, offer, ids, properties)?;
        *offer = Offer::Nothing;
    }
    refuse_data(reader, offer)?;
    let properties = std::mem::take(properties);
    Ok(BlockPredicate::Tag { ids, properties })
}

const NO_DATA: &str = "The data of a block is not supported yet";

fn refuse_data(reader: &Reader, offer: &mut Offer) -> Result<(), SyntaxError> {
    if reader.peek() != Some(u16::from(b'{')) {
        return Ok(());
    }
    *offer = Offer::Nothing;
    Err(SyntaxError::new(NO_DATA, reader.cursor))
}

/// The properties of a tag: any name and any value, judged block by block later.
fn tag_properties(
    reader: &mut Reader,
    offer: &mut Offer,
    ids: &'static [u16],
    found: &mut BTreeMap<String, String>,
) -> Result<(), SyntaxError> {
    let is = |reader: &Reader, wanted: u8| reader.peek() == Some(u16::from(wanted));
    let names = |first| Offer::TagName { ids, first };
    // Vanilla names no block in these errors.
    let id = || "minecraft:".to_owned();
    let unclosed = |at| SyntaxError::new("argument.block.property.unclosed", at);
    reader.cursor += 1;
    *offer = names(true);
    // Where the value starts, while nothing follows it.
    let mut open = None;
    skip_whitespace(reader);
    while reader.peek().is_some() && !is(reader, b']') {
        skip_whitespace(reader);
        let start = reader.cursor;
        let key = reader.string()?;
        if found.contains_key(&key) {
            reader.cursor = start;
            let error = SyntaxError::new("argument.block.property.duplicate", start);
            return Err(error.arg(key).arg(id()));
        }
        skip_whitespace(reader);
        if !is(reader, b'=') {
            reader.cursor = start;
            let error = SyntaxError::new("argument.block.property.novalue", start);
            return Err(error.arg(key).arg(id()));
        }
        reader.cursor += 1;
        skip_whitespace(reader);
        *offer = Offer::TagValue {
            ids,
            name: key.clone(),
        };
        open = Some(reader.cursor);
        let value = reader.string()?;
        found.insert(key, value);
        skip_whitespace(reader);
        if reader.peek().is_some() {
            open = None;
            if !is(reader, b',') {
                if !is(reader, b']') {
                    return Err(unclosed(reader.cursor));
                }
                break;
            }
            reader.cursor += 1;
            *offer = names(false);
        }
    }
    if reader.peek().is_none() {
        reader.cursor = open.unwrap_or(reader.cursor);
        return Err(unclosed(reader.cursor));
    }
    reader.cursor += 1;
    Ok(())
}

pub(super) fn parse_state(reader: &mut Reader) -> Result<BlockInput, SyntaxError> {
    read(reader, &mut Offer::Nothing, false)
}

/// A block and its properties; `filter`: tags are offered too, though read elsewhere.
fn read(reader: &mut Reader, offer: &mut Offer, filter: bool) -> Result<BlockInput, SyntaxError> {
    *offer = Offer::Block { tags: filter };
    let start = reader.cursor;
    if reader.peek() == Some(u16::from(b'#')) {
        return Err(SyntaxError::new("argument.block.tag.disallowed", start));
    }
    let id = identifier(reader)?;
    let Some(block) = Block::from_name(id.as_str()) else {
        reader.cursor = start;
        let error = SyntaxError::new("argument.block.id.invalid", start);
        return Err(error.arg(id.as_str().to_owned()));
    };
    let mut input = BlockInput {
        state: block.default_state(),
        properties: Vec::new(),
        data: None,
    };
    *offer = Offer::Start(block, !filter);
    if reader.peek() == Some(u16::from(b'[')) {
        properties(reader, offer, block, &mut input)?;
        *offer = match filter {
            true => Offer::Nothing,
            false => Offer::Data(block),
        };
    }
    if filter {
        refuse_data(reader, offer)?;
    } else if reader.peek() == Some(u16::from(b'{')) {
        data(reader, offer, block, &mut input)?;
    }
    Ok(input)
}

/// How deep the data of a block may nest: it is kept in its chunk and sent with it. Vanilla
/// allows 512.
const MAX_DATA_DEPTH: usize = 64;

/// The data in braces. That of a block without a block entity is read and forgotten.
fn data(
    reader: &mut Reader,
    offer: &mut Offer,
    block: Block,
    input: &mut BlockInput,
) -> Result<(), SyntaxError> {
    *offer = Offer::Nothing;
    let start = reader.cursor;
    let found = compound(reader, MAX_DATA_DEPTH)?;
    if !block.default_state().block_entity() {
        return Ok(());
    }
    if block_data::load(block, [0; 3], None, &found).is_err() {
        reader.cursor = start;
        return Err(SyntaxError::new(NO_DATA, start));
    }
    input.data = Some(found);
    Ok(())
}

fn properties(
    reader: &mut Reader,
    offer: &mut Offer,
    block: Block,
    input: &mut BlockInput,
) -> Result<(), SyntaxError> {
    let is = |reader: &Reader, wanted: u8| reader.peek() == Some(u16::from(wanted));
    let names = |input: &BlockInput, first| Offer::Name {
        block,
        given: input.properties.iter().map(|p| p.0).collect(),
        first,
    };
    let id = || block.name().to_owned();
    let unclosed =
        |reader: &Reader| SyntaxError::new("argument.block.property.unclosed", reader.cursor);
    reader.cursor += 1;
    *offer = names(input, true);
    skip_whitespace(reader);
    while reader.peek().is_some() && !is(reader, b']') {
        skip_whitespace(reader);
        let start = reader.cursor;
        let key = reader.string()?;
        let mut all = block.default_state().properties();
        let Some((name, _)) = all.find(|p| p.0 == key) else {
            reader.cursor = start;
            let error = SyntaxError::new("argument.block.property.unknown", start);
            return Err(error.arg(id()).arg(key));
        };
        if input.properties.iter().any(|p| p.0 == name) {
            reader.cursor = start;
            let error = SyntaxError::new("argument.block.property.duplicate", start);
            return Err(error.arg(key).arg(id()));
        }
        skip_whitespace(reader);
        *offer = Offer::Equals;
        if !is(reader, b'=') {
            let error = SyntaxError::new("argument.block.property.novalue", reader.cursor);
            return Err(error.arg(key).arg(id()));
        }
        reader.cursor += 1;
        skip_whitespace(reader);
        *offer = Offer::Value(block, name);
        let start = reader.cursor;
        let raw = reader.string()?;
        let Some((state, value)) = with_value(input.state, name, &raw) else {
            reader.cursor = start;
            let error = SyntaxError::new("argument.block.property.invalid", start);
            return Err(error.arg(id()).arg(raw).arg(key));
        };
        input.state = state;
        input.properties.push((name, value));
        let states = block.default_state().properties().count();
        *offer = Offer::Next {
            more: input.properties.len() < states,
        };
        skip_whitespace(reader);
        if reader.peek().is_some() {
            if !is(reader, b',') {
                if !is(reader, b']') {
                    return Err(unclosed(reader));
                }
                break;
            }
            reader.cursor += 1;
            *offer = names(input, false);
        }
    }
    if reader.peek().is_none() {
        return Err(unclosed(reader));
    }
    reader.cursor += 1;
    Ok(())
}

/// `Property.getValue`: the state with `raw` as the value of `name`, and that value as it is
/// written. A number may be spelled as Java's `parseInt` reads it: `+7`, `007`.
fn with_value(state: BlockState, name: &str, raw: &str) -> Option<(BlockState, &'static str)> {
    let number = raw.parse::<i32>().ok().map(|number| number.to_string());
    let spelled = number.as_deref().unwrap_or(raw);
    let state = state.with_property(name, spelled)?;
    let value = state.properties().find(|p| p.0 == name)?.1;
    Some((state, value))
}

/// The tags, with `#`, which `typed` starts: all of them for nothing typed, none for what
/// does not start with `#`.
fn tag_names(typed: &str) -> Vec<String> {
    let after = match typed.strip_prefix('#') {
        Some(after) => after,
        None if typed.is_empty() => "",
        None => return Vec::new(),
    };
    let names: Vec<&str> = tags().map(|(name, _)| name).collect();
    filtered(&names, after)
        .map(|name| format!("#{name}"))
        .collect()
}

/// The values `name` takes in the states of `block`, in the order of the states.
fn values(block: Block, name: &str) -> Vec<&'static str> {
    let mut values = Vec::new();
    for state in block.states() {
        let value = state.properties().find(|p| p.0 == name).map(|p| p.1);
        if let Some(value) = value.filter(|value| !values.contains(value)) {
            values.push(value);
        }
    }
    values
}

/// What `fillSuggestions` answers: where the suggestions start, them, and whether they are
/// numbers, which are not sorted as words.
pub(super) fn suggestions(reader: &mut Reader, filter: bool) -> (usize, Vec<String>, bool) {
    let mut offer = Offer::Nothing;
    let mut given = BTreeMap::new();
    // The error leaves the reader where the suggestions go.
    if filter {
        let _ = read_predicate(reader, &mut offer, &mut given);
    } else {
        let _ = read(reader, &mut offer, false);
    }
    let start = reader.cursor;
    let rest = &reader.input[start.min(reader.input.len())..];
    let typed = String::from_utf16_lossy(rest).to_lowercase();
    let alone = |mark: &str| typed.is_empty().then(|| mark.to_owned());
    let mut numbers = false;
    let mut found: Vec<String> = match offer {
        Offer::Block { tags } => {
            let names = Block::REGISTRY.entries;
            let mut found = if tags { tag_names(&typed) } else { Vec::new() };
            found.extend(filtered(names, &typed).map(str::to_owned));
            found
        }
        Offer::Tag => tag_names(&typed),
        Offer::TagStart(ids) => {
            let has = tagged(ids).any(|b| b.default_state().properties().next().is_some());
            alone("[").filter(|_| has).into_iter().collect()
        }
        Offer::TagName { ids, first } => {
            let mut found: Vec<String> = alone("]").filter(|_| first).into_iter().collect();
            for block in tagged(ids) {
                for (name, _) in block.default_state().properties() {
                    if !given.contains_key(name) && name.starts_with(&typed) {
                        found.push(format!("{name}="));
                    }
                }
            }
            found
        }
        Offer::TagValue { ids, name } => {
            let mut all: Vec<&str> = tagged(ids).flat_map(|b| values(b, &name)).collect();
            let more = tagged(ids).any(|block| {
                let mut names = block.default_state().properties();
                names.any(|p| p.0 != name && !given.contains_key(p.0))
            });
            all.extend(more.then_some(","));
            all.push("]");
            numbers = true;
            all.into_iter().map(str::to_owned).collect()
        }
        Offer::Start(block, data) => {
            let has = block.default_state().properties().next().is_some();
            let data = data && block.default_state().block_entity();
            let open = alone("[").filter(|_| has).into_iter();
            open.chain(alone("{").filter(|_| data)).collect()
        }
        Offer::Data(block) => {
            let has = block.default_state().block_entity();
            alone("{").filter(|_| has).into_iter().collect()
        }
        Offer::Name {
            block,
            given,
            first,
        } => {
            let left = block.default_state().properties().map(|p| p.0);
            let left = left.filter(|name| !given.contains(name) && name.starts_with(&typed));
            let close = alone("]").filter(|_| first);
            close
                .into_iter()
                .chain(left.map(|name| format!("{name}=")))
                .collect()
        }
        Offer::Equals => alone("=").into_iter().collect(),
        Offer::Value(block, name) => {
            let all = values(block, name);
            numbers = all.iter().all(|value| value.parse::<i32>().is_ok());
            all.into_iter().map(str::to_owned).collect()
        }
        Offer::Next { more } => {
            let comma = alone(",").filter(|_| more);
            [comma, alone("]")].into_iter().flatten().collect()
        }
        Offer::Nothing => Vec::new(),
    };
    found.retain(|value| !value.encode_utf16().eq(rest.iter().copied()));
    (start, found, numbers)
}

#[cfg(test)]
mod tests;
