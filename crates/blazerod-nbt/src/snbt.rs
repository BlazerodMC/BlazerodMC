//! SNBT, as `SnbtGrammar` reads it for `TagParser` and `StringTagVisitor` writes it (26.4.1).
//!
//! Vanilla's grammar backtracks and reports, of the errors met the furthest in the line, the
//! first one: [`Parser::fail`] is called where its rules store one, in the same order.
//!
//! **Deviations**, both bounds vanilla lacks or has elsewhere: lists, compounds and operations
//! nest [`MAX_DEPTH`] deep at most, so that a line cannot overflow the stack; `uuid` takes
//! ASCII digits only, where `Long.parseLong` also takes those of other scripts.

mod names;
mod write;

pub use write::{java_double, java_float, to_string};

use std::borrow::Cow;

use crate::{Compound, JavaString, MAX_DEPTH, Tag};

/// The key of the only error vanilla has no message for.
pub const TOO_DEEP: &str = "Too deeply nested";

/// `CommandSyntaxException`: a translation key, its argument and a position in UTF-16 units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnbtError {
    pub key: &'static str,
    pub arg: Option<Cow<'static, str>>,
    pub cursor: usize,
}

/// `TagParser.parseAsArgument`: the value which starts at `cursor`, and where it ends.
pub fn parse_argument(input: &[u16], cursor: usize) -> Result<(Tag, usize), SnbtError> {
    parse_argument_within(input, cursor, MAX_DEPTH)
}

/// [`parse_argument`] with lists, compounds and operations nested `max_depth` deep at most.
pub fn parse_argument_within(
    input: &[u16],
    cursor: usize,
    max_depth: usize,
) -> Result<(Tag, usize), SnbtError> {
    let mut parser = Parser {
        input,
        at: cursor,
        error: None,
        depth: 0,
        max_depth,
        too_deep: None,
    };
    let value = parser.literal();
    if let Some(cursor) = parser.too_deep {
        return Err(SnbtError {
            key: TOO_DEEP,
            arg: None,
            cursor,
        });
    }
    match value {
        Some(value) => Ok((value, parser.at)),
        // A rule which fails has stored why.
        None => Err(parser.error.unwrap_or(SnbtError {
            key: "argument.nbt.expected.value",
            arg: None,
            cursor,
        })),
    }
}

/// `Character.isWhitespace`: the spaces which do not break, and the separators of files.
#[must_use]
pub fn is_whitespace(unit: u16) -> bool {
    char::from_u32(unit.into()).is_some_and(|c| {
        matches!(c, '\u{1c}'..='\u{1f}')
            || c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}')
    })
}

struct Parser<'a> {
    input: &'a [u16],
    at: usize,
    error: Option<SnbtError>,
    depth: usize,
    max_depth: usize,
    too_deep: Option<usize>,
}

/// `TypeSuffix` of an integer.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Width {
    Byte,
    Short,
    Int,
    Long,
}

/// `IntegerLiteral`: read, but only given a type by what holds it.
struct Integer {
    negative: bool,
    radix: u32,
    digits: String,
    signed: Option<bool>,
    width: Option<Width>,
}

/// The characters of a term, and how its error names them.
type Choice = (&'static [u8], &'static str);

const PLUS: Choice = (b"+", "+");
const MINUS: Choice = (b"-", "-");
const DOT: Choice = (b".", ".");
const EXPONENT: Choice = (b"eE", "e|E");
const ZERO: Choice = (b"0", "0");
const HEX: Choice = (b"xX", "x|X");
const BINARY: Choice = (b"bB", "b|B");
const UNSIGNED: Choice = (b"uU", "u|U");
const SIGNED: Choice = (b"sS", "s|S");
const WIDTHS: [(Choice, Width); 4] = [
    ((b"bB", "b|B"), Width::Byte),
    ((b"sS", "s|S"), Width::Short),
    ((b"iI", "i|I"), Width::Int),
    ((b"lL", "l|L"), Width::Long),
];
const COLON: Choice = (b":", ":");
const SEMICOLON: Choice = (b";", ";");
const COMMA: Choice = (b",", ",");
const DOUBLE_QUOTE: Choice = (b"\"", "\"");
const SINGLE_QUOTE: Choice = (b"'", "'");

fn starts_a_number(unit: u16) -> bool {
    matches!(u8::try_from(unit), Ok(b'+' | b'-' | b'.' | b'0'..=b'9'))
}

fn unquoted_char(unit: u16) -> bool {
    u8::try_from(unit)
        .is_ok_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'+'))
}

impl<'a> Parser<'a> {
    fn fail<T>(&mut self, at: usize, key: &'static str) -> Option<T> {
        self.fail_with(at, key, None)
    }

    fn fail_with<T>(
        &mut self,
        cursor: usize,
        key: &'static str,
        arg: Option<Cow<'static, str>>,
    ) -> Option<T> {
        if self.error.as_ref().is_none_or(|held| cursor > held.cursor) {
            self.error = Some(SnbtError { key, arg, cursor });
        }
        None
    }

    fn peek(&self) -> Option<u16> {
        self.input.get(self.at).copied()
    }

    fn skip_whitespace(&mut self) {
        while self.peek().is_some_and(is_whitespace) {
            self.at += 1;
        }
    }

    /// The units from here which `accepted` takes, `most` at most.
    fn run(&mut self, accepted: impl Fn(u16) -> bool, most: usize) -> &'a [u16] {
        let start = self.at;
        while self.at - start < most && self.peek().is_some_and(&accepted) {
            self.at += 1;
        }
        &self.input[start..self.at]
    }

    /// `TerminalCharacters`: one of them, after any whitespace. Reads nothing on failure.
    fn term(&mut self, (accepted, shown): Choice) -> bool {
        let start = self.at;
        self.skip_whitespace();
        let found = self
            .peek()
            .and_then(|unit| u8::try_from(unit).ok())
            .is_some_and(|unit| accepted.contains(&unit));
        if found {
            self.at += 1;
            return true;
        }
        let shown = Some(Cow::Borrowed(shown));
        let _: Option<()> = self.fail_with(self.at, "argument.literal.incorrect", shown);
        self.at = start;
        false
    }

    /// The next unit after any whitespace, without reading it.
    fn ahead(&mut self) -> Option<u16> {
        let start = self.at;
        self.skip_whitespace();
        let found = self.peek();
        self.at = start;
        found
    }

    /// `NumberRunParseRule`: digits and underscores, which may not start or end them.
    fn numeral(&mut self, radix: u32) -> Option<String> {
        let start = self.at;
        self.skip_whitespace();
        let first = self.at;
        let digit = |unit: u16| {
            unit == u16::from(b'_')
                || u8::try_from(unit).is_ok_and(|b| char::from(b).is_digit(radix))
        };
        let run = self.run(digit, usize::MAX);
        let underscore = u16::from(b'_');
        if run.is_empty() {
            let key = match radix {
                2 => "snbt.parser.expected_binary_numeral",
                10 => "snbt.parser.expected_decimal_numeral",
                _ => "snbt.parser.expected_hex_numeral",
            };
            let _: Option<()> = self.fail(first, key);
        } else if run.first() == Some(&underscore) || run.last() == Some(&underscore) {
            let _: Option<()> = self.fail(first, "snbt.parser.underscore_not_allowed");
        } else {
            return Some(String::from_utf16_lossy(run));
        }
        self.at = start;
        None
    }

    /// `literal`, the top rule.
    fn literal(&mut self) -> Option<Tag> {
        if self.too_deep.is_some() {
            return None;
        }
        match self.ahead().and_then(|unit| u8::try_from(unit).ok()) {
            Some(b'"' | b'\'') => self.quoted().map(|units| string(&units)),
            Some(b'{') => self.nested(Self::compound),
            Some(b'[') => self.nested(Self::list),
            found => {
                let start = self.at;
                if found.is_some_and(|b| starts_a_number(b.into())) {
                    if let Some(float) = self.float() {
                        return Some(float);
                    }
                    self.at = start;
                    if let Some(integer) = self.integer() {
                        let width = integer.width.unwrap_or(Width::Int);
                        return self.number(&integer, width);
                    }
                    self.at = start;
                }
                self.word_or_operation()
            }
        }
    }

    fn nested(&mut self, read: fn(&mut Self) -> Option<Tag>) -> Option<Tag> {
        if self.depth == self.max_depth {
            self.too_deep = Some(self.at);
            return None;
        }
        self.depth += 1;
        let value = read(self);
        self.depth -= 1;
        value
    }

    /// Whether the number is negative.
    fn sign(&mut self) -> Option<bool> {
        if self.term(PLUS) {
            Some(false)
        } else {
            self.term(MINUS).then_some(true)
        }
    }

    fn exponent(&mut self) -> Option<String> {
        let start = self.at;
        if !self.term(EXPONENT) {
            return None;
        }
        let negative = self.sign() == Some(true);
        let Some(digits) = self.numeral(10) else {
            self.at = start;
            return None;
        };
        let sign = if negative { "-" } else { "" };
        Some(format!("e{sign}{digits}"))
    }

    /// Whether it is a `float`, not a `double`.
    fn float_suffix(&mut self) -> Option<bool> {
        if self.term((b"fF", "f|F")) {
            Some(true)
        } else {
            self.term((b"dD", "d|D")).then_some(false)
        }
    }

    /// `float_literal`. On failure the caller goes back.
    fn float(&mut self) -> Option<Tag> {
        let negative = self.sign() == Some(true);
        let mut text = String::from(if negative { "-" } else { "" });
        let whole = self.numeral(10);
        let dot = self.term(DOT);
        let suffix = match whole {
            Some(whole) if dot => {
                text += &whole;
                text.push('.');
                text += &self.numeral(10).unwrap_or_default();
                text += &self.exponent().unwrap_or_default();
                self.float_suffix()
            }
            Some(whole) => {
                text += &whole;
                match self.exponent() {
                    Some(exponent) => {
                        text += &exponent;
                        self.float_suffix()
                    }
                    None => Some(self.float_suffix()?),
                }
            }
            None if dot => {
                text.push('.');
                text += &self.numeral(10)?;
                text += &self.exponent().unwrap_or_default();
                self.float_suffix()
            }
            None => return None,
        };
        text.retain(|c| c != '_');
        // Digits, one dot and one exponent: always a number, infinite when too large.
        let value = if suffix == Some(true) {
            text.parse()
                .ok()
                .filter(|v: &f32| v.is_finite())
                // `valueOf` gives one zero: the positive one.
                .map(|v| Tag::Float(v + 0.0))
        } else {
            text.parse()
                .ok()
                .filter(|v: &f64| v.is_finite())
                .map(|v| Tag::Double(v + 0.0))
        };
        match value {
            Some(value) => Some(value),
            None => self.fail(self.at, "snbt.parser.infinity_not_allowed"),
        }
    }

    fn integer_suffix(&mut self) -> (Option<bool>, Option<Width>) {
        for (prefix, signed) in [(UNSIGNED, false), (SIGNED, true)] {
            let start = self.at;
            if self.term(prefix) {
                for (choice, width) in WIDTHS {
                    if self.term(choice) {
                        return (Some(signed), Some(width));
                    }
                }
                self.at = start;
            }
        }
        for (choice, width) in WIDTHS {
            if self.term(choice) {
                return (None, Some(width));
            }
        }
        (None, None)
    }

    /// `integer_literal`. On failure the caller goes back.
    fn integer(&mut self) -> Option<Integer> {
        let negative = self.sign() == Some(true);
        let (radix, digits) = if self.term(ZERO) {
            let after = self.at;
            if self.term(HEX) {
                (16, self.numeral(16)?)
            } else if let Some(digits) = self.binary() {
                (2, digits)
            } else {
                self.at = after;
                if self.numeral(10).is_some() {
                    return self.fail(self.at, "snbt.parser.leading_zero_not_allowed");
                }
                (10, "0".to_owned())
            }
        } else {
            (10, self.numeral(10)?)
        };
        let (signed, width) = self.integer_suffix();
        Some(Integer {
            negative,
            radix,
            digits,
            signed,
            width,
        })
    }

    fn binary(&mut self) -> Option<String> {
        if !self.term(BINARY) {
            return None;
        }
        self.numeral(2)
    }

    /// `IntegerLiteral.create`. Hexadecimal and binary numbers are unsigned unless said.
    fn number(&mut self, integer: &Integer, width: Width) -> Option<Tag> {
        let signed = integer.signed.unwrap_or(integer.radix == 10);
        if !signed && integer.negative {
            return self.fail(self.at, "snbt.parser.expected_non_negative_number");
        }
        let mut digits = String::from(if integer.negative { "-" } else { "" });
        digits.extend(integer.digits.chars().filter(|&c| c != '_'));
        match number(&digits, integer.radix, signed, width) {
            Ok(tag) => Some(tag),
            Err(message) => {
                let message = Some(Cow::Owned(message));
                self.fail_with(self.at, "snbt.parser.number_parse_failure", message)
            }
        }
    }

    /// `quoted_string_literal`.
    fn quoted(&mut self) -> Option<Vec<u16>> {
        let start = self.at;
        let (quote, other) = if self.term(DOUBLE_QUOTE) {
            (DOUBLE_QUOTE, SINGLE_QUOTE)
        } else if self.term(SINGLE_QUOTE) {
            (SINGLE_QUOTE, DOUBLE_QUOTE)
        } else {
            return None;
        };
        let mut contents = Vec::new();
        loop {
            let mark = self.at;
            let plain = self.run(
                |unit| !matches!(u8::try_from(unit), Ok(b'"' | b'\'' | b'\\')),
                usize::MAX,
            );
            if !plain.is_empty() {
                contents.extend_from_slice(plain);
                continue;
            }
            let _: Option<()> = self.fail(mark, "snbt.parser.invalid_string_contents");
            if self.term((b"\\", "\\")) && self.escape(&mut contents).is_some() {
                continue;
            }
            self.at = mark;
            if self.term(other) {
                contents.extend(other.0.iter().map(|&b| u16::from(b)));
                continue;
            }
            break;
        }
        if self.term(quote) {
            Some(contents)
        } else {
            self.at = start;
            None
        }
    }

    /// `string_escape_sequence`, after its backslash.
    fn escape(&mut self, out: &mut Vec<u16>) -> Option<()> {
        const PLAIN: [(Choice, u8); 9] = [
            ((b"b", "b"), 8),
            ((b"s", "s"), b' '),
            ((b"t", "t"), b'\t'),
            ((b"n", "n"), b'\n'),
            ((b"f", "f"), 12),
            ((b"r", "r"), b'\r'),
            ((b"\\", "\\"), b'\\'),
            (SINGLE_QUOTE, b'\''),
            (DOUBLE_QUOTE, b'"'),
        ];
        for (choice, unit) in PLAIN {
            if self.term(choice) {
                out.push(unit.into());
                return Some(());
            }
        }
        let mut code = None;
        for (choice, length) in [((&b"x"[..], "x"), 2), ((b"u", "u"), 4), ((b"U", "U"), 8)] {
            let start = self.at;
            if !self.term(choice) {
                continue;
            }
            let hex = |unit: u16| u8::try_from(unit).is_ok_and(|b| b.is_ascii_hexdigit());
            let mark = self.at;
            let digits = String::from_utf16_lossy(self.run(hex, length));
            if digits.len() < length {
                let shown = Some(Cow::Owned(length.to_string()));
                let _: Option<()> = self.fail_with(mark, "snbt.parser.expected_hex_escape", shown);
                self.at = start;
                continue;
            }
            code = u32::from_str_radix(&digits, 16).ok();
            break;
        }
        let code = match code {
            Some(code) => code,
            None => self.character_name()?,
        };
        if let Ok(unit) = u16::try_from(code) {
            // Half a surrogate pair is kept, as a Java string does.
            out.push(unit);
        } else if let Some(c) = char::from_u32(code) {
            out.extend_from_slice(c.encode_utf16(&mut [0; 2]));
        } else {
            let shown = Some(Cow::Owned(format!("U+{code:08X}")));
            return self.fail_with(self.at, "snbt.parser.invalid_codepoint", shown);
        }
        Some(())
    }

    /// `\N{name}`.
    fn character_name(&mut self) -> Option<u32> {
        if !self.term((b"N", "N")) || !self.term((b"{", "{")) {
            return None;
        }
        let mark = self.at;
        let allowed = |unit: u16| {
            u8::try_from(unit).is_ok_and(|b| b.is_ascii_alphanumeric() || b == b' ' || b == b'-')
        };
        let name = String::from_utf16_lossy(self.run(allowed, usize::MAX));
        if name.is_empty() {
            return self.fail(mark, "snbt.parser.invalid_character_name");
        }
        if !self.term((b"}", "}")) {
            return None;
        }
        match names::code_point(&name) {
            Some(code) => Some(code),
            None => self.fail(self.at, "snbt.parser.invalid_character_name"),
        }
    }

    fn unquoted(&mut self) -> Option<&'a [u16]> {
        let start = self.at;
        self.skip_whitespace();
        let first = self.at;
        let word = self.run(unquoted_char, usize::MAX);
        if word.is_empty() {
            let _: Option<()> = self.fail(first, "snbt.parser.expected_unquoted_string");
            self.at = start;
            return None;
        }
        Some(word)
    }

    /// `unquoted_string_or_builtin`: a word, `true`, `false`, `bool(x)` or `uuid(x)`.
    fn word_or_operation(&mut self) -> Option<Tag> {
        let word = self.unquoted()?;
        let after = self.at;
        let mut arguments = None;
        if self.term((b"(", "(")) {
            if self.depth == self.max_depth {
                self.too_deep = Some(after);
                return None;
            }
            self.depth += 1;
            let found = self.repeated(Self::literal);
            self.depth -= 1;
            // As in vanilla, the arguments stay read without their `)`, which is then left.
            if !self.term((b")", ")")) {
                self.at = after;
            }
            arguments = Some(found);
        }
        if word.first().is_some_and(|&unit| starts_a_number(unit)) {
            return self.fail(self.at, "snbt.parser.invalid_unquoted_start");
        }
        let name = String::from_utf16_lossy(word);
        let Some(arguments) = arguments else {
            return Some(if name.eq_ignore_ascii_case("true") {
                Tag::Byte(1)
            } else if name.eq_ignore_ascii_case("false") {
                Tag::Byte(0)
            } else {
                string(word)
            });
        };
        match (name.as_str(), &arguments[..]) {
            ("bool", [value]) => match value.as_double() {
                Some(value) => Some(Tag::Byte((value != 0.0).into())),
                None => self.fail(self.at, "snbt.parser.expected_number_or_boolean"),
            },
            ("uuid", [value]) => {
                let uuid = match value {
                    Tag::String(value) => uuid(&value.to_string_lossy()),
                    _ => None,
                };
                match uuid {
                    Some(uuid) => Some(Tag::IntArray(uuid.to_vec())),
                    None => self.fail(self.at, "snbt.parser.expected_string_uuid"),
                }
            }
            _ => {
                let shown = Some(Cow::Owned(format!("{name}/{}", arguments.len())));
                self.fail_with(self.at, "snbt.parser.no_such_operation", shown)
            }
        }
    }

    /// `repeatedWithTrailingSeparator` with commas.
    fn repeated<T>(&mut self, mut element: impl FnMut(&mut Self) -> Option<T>) -> Vec<T> {
        let mut found = Vec::new();
        loop {
            let before = self.at;
            if !found.is_empty() && !self.term(COMMA) {
                return found;
            }
            let start = if found.is_empty() { before } else { self.at };
            match element(self) {
                Some(value) => found.push(value),
                None => {
                    self.at = start;
                    return found;
                }
            }
        }
    }

    /// `map_entry`.
    fn entry(&mut self) -> Option<(JavaString, Tag)> {
        let key = match self.quoted() {
            Some(key) => key,
            None => self.unquoted()?.to_vec(),
        };
        if !self.term(COLON) {
            return None;
        }
        let value = self.literal()?;
        if key.is_empty() {
            return self.fail(self.at, "snbt.parser.empty_key");
        }
        Some((JavaString::from_units(key), value))
    }

    /// `map_literal`. A repeated key keeps its last value.
    fn compound(&mut self) -> Option<Tag> {
        if !self.term((b"{", "{")) {
            return None;
        }
        let entries = self.repeated(Self::entry);
        if !self.term((b"}", "}")) {
            return None;
        }
        let mut compound = Compound::new();
        for (key, value) in entries {
            compound.insert(key, value);
        }
        Some(Tag::Compound(compound))
    }

    /// `list_literal`: a list, or an array of numbers after `B;`, `I;` or `L;`.
    fn list(&mut self) -> Option<Tag> {
        if !self.term((b"[", "[")) {
            return None;
        }
        let start = self.at;
        let mut array = None;
        for (choice, width) in [
            ((&b"B"[..], "B"), Width::Byte),
            ((b"L", "L"), Width::Long),
            ((b"I", "I"), Width::Int),
        ] {
            if self.term(choice) {
                array = Some(width);
                break;
            }
        }
        if let Some(width) = array {
            if self.term(SEMICOLON) {
                let entries = self.repeated(|parser| {
                    let start = parser.at;
                    let found = parser.integer();
                    if found.is_none() {
                        parser.at = start;
                    }
                    found
                });
                if self.term((b"]", "]")) {
                    return self.array(width, &entries);
                }
            }
            self.at = start;
        }
        let entries = self.repeated(Self::literal);
        self.term((b"]", "]")).then_some(Tag::List(entries))
    }

    /// `ArrayPrefix.create`: no element wider than the array.
    fn array(&mut self, width: Width, entries: &[Integer]) -> Option<Tag> {
        let mut values = Vec::with_capacity(entries.len());
        for entry in entries {
            let own = entry.width.unwrap_or(width);
            if own > width {
                return self.fail(self.at, "snbt.parser.invalid_array_element_type");
            }
            values.push(match self.number(entry, own)? {
                Tag::Byte(v) => i64::from(v),
                Tag::Short(v) => i64::from(v),
                Tag::Int(v) => i64::from(v),
                Tag::Long(v) => v,
                _ => return None,
            });
        }
        Some(match width {
            Width::Byte => Tag::ByteArray(values.iter().map(|&v| v as i8).collect()),
            Width::Long => Tag::LongArray(values),
            _ => Tag::IntArray(values.iter().map(|&v| v as i32).collect()),
        })
    }
}

fn string(units: &[u16]) -> Tag {
    Tag::String(JavaString::from_units(units.iter().copied()))
}

/// The number of a width, or the message of Java's `NumberFormatException`.
fn number(digits: &str, radix: u32, signed: bool, width: Width) -> Result<Tag, String> {
    let under = match radix {
        10 => String::new(),
        other => format!(" under radix {other}"),
    };
    let unreadable = || format!("For input string: \"{digits}\"{under}");
    // `Integer.parseInt`, which `Byte` and `Short` go through.
    let int = || i32::from_str_radix(digits, radix).map_err(|_| unreadable());
    let outside = || format!("Value out of range. Value:\"{digits}\" Radix:{radix}");
    Ok(match (width, signed) {
        (Width::Byte, true) => Tag::Byte(i8::try_from(int()?).map_err(|_| outside())?),
        (Width::Short, true) => Tag::Short(i16::try_from(int()?).map_err(|_| outside())?),
        (Width::Int, true) => Tag::Int(int()?),
        (Width::Long, true) => {
            Tag::Long(i64::from_str_radix(digits, radix).map_err(|_| unreadable())?)
        }
        (Width::Byte, false) => {
            let value = int()?;
            let value = u8::try_from(value).map_err(|_| format!("out of range: {value}"))?;
            Tag::Byte(value as i8)
        }
        (Width::Short, false) => {
            let value = int()?;
            let value = u16::try_from(value).map_err(|_| format!("out of range: {value}"))?;
            Tag::Short(value as i16)
        }
        (Width::Int, false) => {
            let value = u32::from_str_radix(digits, radix)
                .map_err(|_| format!("String value {digits} exceeds range of unsigned int."))?;
            Tag::Int(value as i32)
        }
        (Width::Long, false) => {
            let value = u64::from_str_radix(digits, radix)
                .map_err(|_| format!("String value {digits} exceeds range of unsigned long."))?;
            Tag::Long(value as i64)
        }
    })
}

/// `UUID.fromString` and `UUIDUtil.uuidToIntArray`: five groups, each cut to its width.
fn uuid(text: &str) -> Option<[i32; 4]> {
    if text.encode_utf16().count() > 36 {
        return None;
    }
    let mut groups = text.split('-');
    let mut bits = 0_u128;
    for width in [32, 16, 16, 16, 48] {
        let group = groups.next()?;
        // `parseLong` takes a `+`, as `from_str_radix` does.
        let value = i64::from_str_radix(group, 16).ok()?;
        bits = bits << width | (value as u128 & ((1 << width) - 1));
    }
    let part = |shift: u32| (bits >> shift) as i32;
    groups
        .next()
        .is_none()
        .then(|| [part(96), part(64), part(32), part(0)])
}
