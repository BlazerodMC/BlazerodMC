//! `BlockStateParser`: a block and, in brackets, the properties given to it. The NBT of a
//! block entity, in braces, is not taken.

use blazerod_data::{Block, BlockState};

use super::item::{filtered, identifier, skip_whitespace};
use super::reader::{Reader, SyntaxError};

/// `BlockInput`: the state to write, and the properties which the line gave.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockInput {
    pub state: BlockState,
    pub properties: Vec<(&'static str, &'static str)>,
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

/// What completes the line where the parser stops.
enum Offer {
    Block,
    /// `[`, after a block which has properties.
    Start(Block),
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

pub(super) fn parse(reader: &mut Reader) -> Result<BlockInput, SyntaxError> {
    read(reader, &mut Offer::Nothing)
}

fn read(reader: &mut Reader, offer: &mut Offer) -> Result<BlockInput, SyntaxError> {
    *offer = Offer::Block;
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
    };
    *offer = Offer::Start(block);
    if reader.peek() == Some(u16::from(b'[')) {
        properties(reader, offer, block, &mut input)?;
        *offer = Offer::Nothing;
    }
    if reader.peek() == Some(u16::from(b'{')) {
        *offer = Offer::Nothing;
        let key = "The data of a block is not supported yet";
        return Err(SyntaxError::new(key, reader.cursor));
    }
    Ok(input)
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
pub(super) fn suggestions(reader: &mut Reader) -> (usize, Vec<String>, bool) {
    let mut offer = Offer::Nothing;
    // The error leaves the reader where the suggestions go.
    let _ = read(reader, &mut offer);
    let start = reader.cursor;
    let rest = &reader.input[start.min(reader.input.len())..];
    let typed = String::from_utf16_lossy(rest).to_lowercase();
    let alone = |mark: &str| typed.is_empty().then(|| mark.to_owned());
    let mut numbers = false;
    let mut found: Vec<String> = match offer {
        Offer::Block => {
            let names = Block::REGISTRY.entries;
            filtered(names, &typed).map(str::to_owned).collect()
        }
        Offer::Start(block) => {
            let has = block.default_state().properties().next().is_some();
            alone("[").filter(|_| has).into_iter().collect()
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
