//! `EntitySelectorParser` and `EntitySelectorOptions`: what an entity argument names. The
//! options which read what does not exist yet (`team`, `advancements`, `nbt`, `predicate`,
//! type tags) are refused.

use std::collections::BTreeMap;

use blazerod_data::EntityType;
use blazerod_protocol::Identifier;
use blazerod_world::save::GameType;

use super::argument::GAME_MODES;
use super::reader::{Reader, SyntaxError};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Order {
    #[default]
    Arbitrary,
    Nearest,
    Furthest,
    Random,
}

/// `MinMaxBounds`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range<T> {
    pub min: Option<T>,
    pub max: Option<T>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Search,
    Name(String),
    Uuid(u128),
}

/// `EntitySelector`.
#[derive(Debug, Clone, PartialEq)]
pub struct Selector {
    pub target: Target,
    pub max_results: usize,
    pub includes_entities: bool,
    /// `@s`.
    pub current_entity: bool,
    pub order: Order,
    pub alive_only: bool,
    /// `x`, `y` and `z`: each replaces that of the source.
    pub position: [Option<f64>; 3],
    /// `dx`, `dy` and `dz`.
    pub delta: [Option<f64>; 3],
    pub distance: Option<Range<f64>>,
    pub level: Option<Range<i32>>,
    /// `x_rotation`, then `y_rotation`.
    pub rotation: [Option<Range<f32>>; 2],
    /// Each with whether it is excluded.
    pub names: Vec<(String, bool)>,
    /// `tag=`, each excluded or not; an empty name is for no tag at all.
    pub tags: Vec<(String, bool)>,
    pub modes: Vec<(GameType, bool)>,
    pub types: Vec<(Identifier, bool)>,
    /// `scores={...}`, by objective; `None` if it was not written.
    pub scores: Option<BTreeMap<String, Range<i32>>>,
}

/// What `suggestions` of the parser completes, after the last step it took.
#[derive(Debug, Clone, Copy)]
enum Suggest {
    NameOrSelector,
    Name,
    Selector,
    OpenOptions,
    Key,
    NextOrClose,
    Sort,
    Mode,
    Nothing,
}

/// `InvertableSetOptionState`: one value, or several exclusions.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Taken {
    #[default]
    None,
    Exclusions,
    One,
}

impl Taken {
    fn allows(self, inverted: bool) -> bool {
        self == Self::None || inverted && self == Self::Exclusions
    }

    fn mark(&mut self, inverted: bool) {
        *self = if inverted {
            Self::Exclusions
        } else {
            Self::One
        };
    }
}

const OPTIONS: [&str; 17] = [
    "name",
    "distance",
    "level",
    "x",
    "y",
    "z",
    "dx",
    "dy",
    "dz",
    "x_rotation",
    "y_rotation",
    "limit",
    "sort",
    "gamemode",
    "type",
    "tag",
    "scores",
];
const SELECTORS: [&str; 6] = ["@p", "@a", "@r", "@s", "@e", "@n"];
const SORTS: [(&str, Order); 4] = [
    ("nearest", Order::Nearest),
    ("furthest", Order::Furthest),
    ("random", Order::Random),
    ("arbitrary", Order::Arbitrary),
];

struct Parser<'r, 'a> {
    reader: &'r mut Reader<'a>,
    selector: Selector,
    suggest: Suggest,
    start: usize,
    limited: bool,
    sorted: bool,
    name: Taken,
    mode: Taken,
    kind: Taken,
}

/// `Character.isWhitespace`.
fn whitespace(unit: u16) -> bool {
    matches!(
        unit,
        0x09..=0x0d | 0x1c..=0x20 | 0x1680 | 0x2000..=0x2006 | 0x2008..=0x200a
            | 0x2028 | 0x2029 | 0x205f | 0x3000
    )
}

impl<'r, 'a> Parser<'r, 'a> {
    fn new(reader: &'r mut Reader<'a>) -> Self {
        let start = reader.cursor;
        let selector = Selector {
            target: Target::Search,
            max_results: 1,
            includes_entities: false,
            current_entity: false,
            order: Order::Arbitrary,
            alive_only: false,
            position: [None; 3],
            delta: [None; 3],
            distance: None,
            level: None,
            rotation: [None; 2],
            names: Vec::new(),
            tags: Vec::new(),
            modes: Vec::new(),
            types: Vec::new(),
            scores: None,
        };
        Self {
            reader,
            selector,
            suggest: Suggest::NameOrSelector,
            start,
            limited: false,
            sorted: false,
            name: Taken::None,
            mode: Taken::None,
            kind: Taken::None,
        }
    }

    fn parse(&mut self, allow_selectors: bool) -> Result<(), SyntaxError> {
        if !self.eat_if(b'@') {
            return self.name_or_uuid();
        }
        if !allow_selectors {
            self.reader.cursor = self.start;
            let key = "argument.entity.selector.not_allowed";
            return Err(SyntaxError::new(key, self.start));
        }
        self.suggest = Suggest::Selector;
        let cursor = self.reader.cursor;
        let Some(kind) = self.reader.peek() else {
            let key = "argument.entity.selector.missing";
            return Err(SyntaxError::new(key, cursor));
        };
        let selector = &mut self.selector;
        let (max, entities, order, alive) = match u8::try_from(kind).unwrap_or(0) {
            b'a' => (usize::MAX, false, Order::Arbitrary, false),
            b'e' => (usize::MAX, true, Order::Arbitrary, true),
            b'n' => (1, true, Order::Nearest, true),
            b'p' => (1, false, Order::Nearest, false),
            b'r' => (1, false, Order::Random, false),
            b's' => (1, true, Order::Arbitrary, false),
            _ => {
                let unknown = format!("@{}", String::from_utf16_lossy(&[kind]));
                let key = "argument.entity.selector.unknown";
                return Err(SyntaxError::new(key, cursor).arg(unknown));
            }
        };
        (selector.max_results, selector.includes_entities) = (max, entities);
        (selector.order, selector.alive_only) = (order, alive);
        selector.current_entity = kind == u16::from(b's');
        self.reader.cursor += 1;
        self.suggest = Suggest::OpenOptions;
        if self.eat_if(b'[') {
            self.options()?;
        }
        Ok(())
    }

    fn name_or_uuid(&mut self) -> Result<(), SyntaxError> {
        if self.reader.peek().is_some() {
            self.suggest = Suggest::Name;
        }
        let name = self.reader.string()?;
        if let Some(uuid) = uuid(&name) {
            self.selector.target = Target::Uuid(uuid);
            self.selector.includes_entities = true;
        } else if name.is_empty() || name.encode_utf16().count() > 16 {
            return Err(SyntaxError::new("argument.entity.invalid", self.start));
        } else {
            self.selector.target = Target::Name(name);
        }
        Ok(())
    }

    fn skip_whitespace(&mut self) {
        while self.reader.peek().is_some_and(whitespace) {
            self.reader.cursor += 1;
        }
    }

    fn eat_if(&mut self, wanted: u8) -> bool {
        let found = self.reader.peek() == Some(u16::from(wanted));
        self.reader.cursor += usize::from(found);
        found
    }

    fn options(&mut self) -> Result<(), SyntaxError> {
        let unterminated = |cursor| {
            let key = "argument.entity.options.unterminated";
            Err(SyntaxError::new(key, cursor))
        };
        self.suggest = Suggest::Key;
        self.skip_whitespace();
        while self.reader.peek().is_some_and(|c| c != u16::from(b']')) {
            self.skip_whitespace();
            let start = self.reader.cursor;
            let key = self.reader.string()?;
            let error = |kind: &'static str| Err(SyntaxError::new(kind, start).arg(key.clone()));
            if !OPTIONS.contains(&key.as_str()) {
                self.reader.cursor = start;
                return error("argument.entity.options.unknown");
            }
            if !self.usable(&key) {
                self.reader.cursor = start;
                return error("argument.entity.options.inapplicable");
            }
            self.skip_whitespace();
            if !self.eat_if(b'=') {
                self.reader.cursor = start;
                return error("argument.entity.options.valueless");
            }
            self.skip_whitespace();
            self.suggest = Suggest::Nothing;
            self.option(&key)?;
            self.skip_whitespace();
            self.suggest = Suggest::NextOrClose;
            if self.eat_if(b',') {
                self.suggest = Suggest::Key;
            } else if self.reader.peek().is_some_and(|c| c != u16::from(b']')) {
                return unterminated(self.reader.cursor);
            } else {
                break;
            }
        }
        if !self.eat_if(b']') {
            return unterminated(self.reader.cursor);
        }
        self.suggest = Suggest::Nothing;
        Ok(())
    }

    /// Whether the option may still be written.
    fn usable(&self, key: &str) -> bool {
        let selector = &self.selector;
        match key {
            "name" => self.name != Taken::One,
            "tag" => true,
            "scores" => selector.scores.is_none(),
            "gamemode" => self.mode != Taken::One,
            "type" => self.kind != Taken::One,
            "distance" => selector.distance.is_none(),
            "level" => selector.level.is_none(),
            "x" => selector.position[0].is_none(),
            "y" => selector.position[1].is_none(),
            "z" => selector.position[2].is_none(),
            "dx" => selector.delta[0].is_none(),
            "dy" => selector.delta[1].is_none(),
            "dz" => selector.delta[2].is_none(),
            "x_rotation" => selector.rotation[0].is_none(),
            "y_rotation" => selector.rotation[1].is_none(),
            "limit" => !selector.current_entity && !self.limited,
            "sort" => !selector.current_entity && !self.sorted,
            _ => false,
        }
    }

    /// The value of the option `key`, one of `OPTIONS`.
    fn option(&mut self, key: &str) -> Result<(), SyntaxError> {
        if matches!(key, "name" | "gamemode" | "type" | "tag") {
            return self.invertible(key);
        }
        if key == "scores" {
            return self.scores();
        }
        if key == "sort" {
            self.suggest = Suggest::Sort;
        }
        let start = self.reader.cursor;
        let refused = |reader: &mut Reader, error| {
            reader.cursor = start;
            Err(SyntaxError::new(error, start))
        };
        let axis = |letters: [&str; 3]| letters.iter().position(|&l| l == key);
        let double = |reader: &mut Reader| {
            let (expected, invalid) = ("parsing.double.expected", "parsing.double.invalid");
            reader.number::<f64>(expected, invalid)
        };
        match key {
            "distance" => {
                let range: Range<f64> = range(self.reader, "parsing.double.invalid", true)?;
                if [range.min, range.max].iter().flatten().any(|&v| v < 0.0) {
                    return refused(self.reader, "argument.entity.options.distance.negative");
                }
                self.selector.distance = Some(range);
            }
            "level" => {
                let range: Range<i32> = range(self.reader, "parsing.int.invalid", true)?;
                if [range.min, range.max].iter().flatten().any(|&v| v < 0) {
                    return refused(self.reader, "argument.entity.options.level.negative");
                }
                self.selector.level = Some(range);
                self.selector.includes_entities = false;
            }
            "x_rotation" | "y_rotation" => {
                let range = range(self.reader, "parsing.float.invalid", false)?;
                self.selector.rotation[usize::from(key == "y_rotation")] = Some(range);
            }
            "limit" => {
                let (expected, invalid) = ("parsing.int.expected", "parsing.int.invalid");
                let count: i32 = self.reader.number(expected, invalid)?;
                let Some(count) = usize::try_from(count).ok().filter(|&c| c > 0) else {
                    return refused(self.reader, "argument.entity.options.limit.toosmall");
                };
                (self.selector.max_results, self.limited) = (count, true);
            }
            "sort" => {
                let name = String::from_utf16_lossy(self.reader.unquoted());
                let Some(&(_, order)) = SORTS.iter().find(|(known, _)| *known == name) else {
                    self.reader.cursor = start;
                    let key = "argument.entity.options.sort.irreversible";
                    return Err(SyntaxError::new(key, start).arg(name));
                };
                (self.selector.order, self.sorted) = (order, true);
            }
            _ => {
                if let Some(axis) = axis(["x", "y", "z"]) {
                    self.selector.position[axis] = Some(double(self.reader)?);
                } else if let Some(axis) = axis(["dx", "dy", "dz"]) {
                    self.selector.delta[axis] = Some(double(self.reader)?);
                }
            }
        }
        Ok(())
    }

    /// `{objective=range,...}`; an objective written twice keeps its last range.
    fn scores(&mut self) -> Result<(), SyntaxError> {
        let expect = |parser: &mut Self, wanted: u8| {
            if parser.eat_if(wanted) {
                return Ok(());
            }
            let error = SyntaxError::new("parsing.expected", parser.reader.cursor);
            Err(error.arg(char::from(wanted).to_string()))
        };
        expect(self, b'{')?;
        self.skip_whitespace();
        let mut scores = BTreeMap::new();
        while self.reader.peek().is_some_and(|c| c != u16::from(b'}')) {
            self.skip_whitespace();
            let objective = String::from_utf16_lossy(self.reader.unquoted());
            self.skip_whitespace();
            expect(self, b'=')?;
            self.skip_whitespace();
            let wanted = range(self.reader, "parsing.int.invalid", true)?;
            scores.insert(objective, wanted);
            self.skip_whitespace();
            self.eat_if(b',');
        }
        expect(self, b'}')?;
        self.selector.scores = Some(scores);
        Ok(())
    }

    /// `name`, `gamemode` and `type`, which `!` turns into exclusions.
    fn invertible(&mut self, key: &str) -> Result<(), SyntaxError> {
        if key == "gamemode" {
            self.suggest = Suggest::Mode;
        }
        let start = self.reader.cursor;
        self.skip_whitespace();
        let inverted = self.eat_if(b'!');
        self.skip_whitespace();
        let fail = |error: &'static str| SyntaxError::new(error, start);
        if key == "tag" {
            let tag = String::from_utf16_lossy(self.reader.unquoted());
            self.selector.tags.push((tag, inverted));
            return Ok(());
        }
        // A tag of entity types: none is read yet.
        if key == "type" && self.reader.peek() == Some(u16::from(b'#')) {
            let rest = String::from_utf16_lossy(&self.reader.input[self.reader.cursor..]);
            let tag = rest.split([',', ']']).next().unwrap_or_default().to_owned();
            self.reader.cursor = start;
            return Err(fail("argument.entity.options.type.invalid").arg(tag));
        }
        let taken = match key {
            "name" => self.name,
            "gamemode" => self.mode,
            _ => self.kind,
        };
        // Vanilla reads a name before it refuses it.
        let name = match key {
            "name" => self.reader.string()?,
            _ => String::new(),
        };
        if !taken.allows(inverted) {
            self.reader.cursor = start;
            return Err(fail("argument.entity.options.inapplicable").arg(key.to_owned()));
        }
        match key {
            "name" => {
                self.name.mark(inverted);
                self.selector.names.push((name, inverted));
            }
            "gamemode" => {
                let name = String::from_utf16_lossy(self.reader.unquoted());
                let Some(&(_, mode)) = GAME_MODES.iter().find(|(known, _)| *known == name) else {
                    self.reader.cursor = start;
                    return Err(fail("argument.entity.options.mode.invalid").arg(name));
                };
                self.mode.mark(inverted);
                self.selector.includes_entities = false;
                self.selector.modes.push((mode, inverted));
            }
            _ => {
                let id = self.identifier()?;
                if EntityType::from_name(id.as_str()).is_none() {
                    self.reader.cursor = start;
                    let error = fail("argument.entity.options.type.invalid");
                    return Err(error.arg(id.as_str().to_owned()));
                }
                if id.as_str() == "minecraft:player" && !inverted {
                    self.selector.includes_entities = false;
                }
                self.kind.mark(inverted);
                self.selector.types.push((id, inverted));
            }
        }
        Ok(())
    }

    /// `Identifier.read`.
    fn identifier(&mut self) -> Result<Identifier, SyntaxError> {
        let start = self.reader.cursor;
        let allowed = |c: u16| {
            u8::try_from(c).is_ok_and(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || b"_-.:/".contains(&c)
            })
        };
        while self.reader.peek().is_some_and(allowed) {
            self.reader.cursor += 1;
        }
        let read = String::from_utf16_lossy(&self.reader.input[start..self.reader.cursor]);
        Identifier::parse(&read).map_err(|_| {
            self.reader.cursor = start;
            SyntaxError::new("argument.id.invalid", start)
        })
    }
}

/// `MinMaxBounds.Bounds.fromNumberReader`: its errors are all where the range starts.
fn range<T: std::str::FromStr + PartialOrd + Copy>(
    reader: &mut Reader,
    invalid: &'static str,
    ordered: bool,
) -> Result<Range<T>, SyntaxError> {
    let start = reader.cursor;
    let dot = |reader: &Reader, at: usize| reader.input.get(at) == Some(&u16::from(b'.'));
    let number = |reader: &mut Reader| {
        let first = reader.cursor;
        while let Some(c) = reader.peek() {
            let digit = u8::try_from(c).is_ok_and(|c| c.is_ascii_digit() || c == b'-');
            if !digit && !(dot(reader, reader.cursor) && !dot(reader, reader.cursor + 1)) {
                break;
            }
            reader.cursor += 1;
        }
        let text = String::from_utf16_lossy(&reader.input[first..reader.cursor]);
        if text.is_empty() {
            return Ok(None);
        }
        let number = text.parse::<T>();
        number
            .map(Some)
            .map_err(|_| SyntaxError::new(invalid, start).arg(text))
    };
    let empty = || SyntaxError::new("argument.range.empty", start);
    if reader.peek().is_none() {
        return Err(empty());
    }
    let min = number(reader)?;
    let max = if dot(reader, reader.cursor) && dot(reader, reader.cursor + 1) {
        reader.cursor += 2;
        number(reader)?
    } else {
        min
    };
    if min.is_none() && max.is_none() {
        reader.cursor = start;
        return Err(empty());
    }
    if ordered && min.zip(max).is_some_and(|(min, max)| min > max) {
        reader.cursor = start;
        return Err(SyntaxError::new("argument.range.swapped", start));
    }
    Ok(Range { min, max })
}

/// `UUID.fromString`: five groups of hexadecimal digits of any length, each cut to its size.
fn uuid(text: &str) -> Option<u128> {
    let groups: Vec<&str> = text.split('-').collect();
    if text.len() > 36 || groups.len() != 5 {
        return None;
    }
    groups
        .iter()
        .zip([32, 16, 16, 16, 48])
        .try_fold(0, |uuid, (group, bits)| {
            let value = i64::from_str_radix(group, 16).ok()?;
            let mask = (1_u128 << bits) - 1;
            Some((uuid << bits) | (u128::from(value.cast_unsigned()) & mask))
        })
}

/// Reads a selector, or a name or UUID.
pub(super) fn parse(reader: &mut Reader, allow_selectors: bool) -> Result<Selector, SyntaxError> {
    let mut parser = Parser::new(reader);
    parser.parse(allow_selectors)?;
    Ok(parser.selector)
}

/// `EntityArgument.listSuggestions` of the argument which starts where `reader` is: the
/// values, and where what they replace starts.
pub(super) fn suggestions(
    reader: &mut Reader,
    allow_selectors: bool,
    players: &[&str],
) -> (usize, Vec<String>) {
    let mut parser = Parser::new(reader);
    // An error leaves what was being written.
    let _ = parser.parse(allow_selectors);
    let (input, cursor) = (parser.reader.input, parser.reader.cursor);
    let start = match parser.suggest {
        Suggest::Name => parser.start,
        Suggest::Selector => cursor.saturating_sub(1),
        _ => cursor,
    };
    let typed = String::from_utf16_lossy(&input[start..]).to_lowercase();
    // `matchesSubStr`: at the start, or after `.`, `_` or `/`.
    let matches = |value: &str| {
        let value = value.to_lowercase();
        let mut words = value.match_indices(['.', '_', '/']).map(|(i, _)| i + 1);
        value.starts_with(&typed) || words.any(|i| value[i..].starts_with(&typed))
    };
    let filtered = |values: &[&str]| -> Vec<String> {
        let found = values.iter().filter(|v| matches(v));
        found.map(|&v| v.to_owned()).collect()
    };
    let keys = || {
        let usable = OPTIONS.iter().filter(|key| parser.usable(key));
        let found = usable.filter(|key| key.starts_with(&typed));
        found.map(|key| format!("{key}=")).collect::<Vec<_>>()
    };
    let exact = |values: &[&str]| values.iter().map(|&v| v.to_owned()).collect();
    let mut values: Vec<String> = match parser.suggest {
        Suggest::Name => filtered(players),
        Suggest::NameOrSelector => {
            let mut values = filtered(players);
            if allow_selectors {
                values.extend(SELECTORS.iter().map(|&s| s.to_owned()));
            }
            values
        }
        Suggest::Selector => exact(&SELECTORS),
        Suggest::OpenOptions => exact(&["["]),
        Suggest::Key => keys(),
        Suggest::NextOrClose => exact(&[",", "]"]),
        Suggest::Sort => filtered(&SORTS.map(|(name, _)| name)),
        Suggest::Mode => {
            // `!` asks for exclusions only.
            let (inverted, prefix) = match typed.strip_prefix('!') {
                Some(prefix) => (true, prefix),
                None => (false, typed.as_str()),
            };
            let mut values = Vec::new();
            for (name, _) in GAME_MODES.iter().filter(|(n, _)| n.starts_with(prefix)) {
                if !inverted && parser.mode.allows(false) {
                    values.push((*name).to_owned());
                }
                if (inverted || typed.is_empty()) && parser.mode.allows(true) {
                    values.push(format!("!{name}"));
                }
            }
            values
        }
        Suggest::Nothing => Vec::new(),
    };
    // What is already typed is not suggested.
    let written = String::from_utf16_lossy(&input[start..]);
    values.retain(|value| *value != written);
    (start, values)
}
