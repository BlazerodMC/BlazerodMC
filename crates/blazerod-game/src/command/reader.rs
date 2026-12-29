//! `com.mojang.brigadier.StringReader` and its errors, as `BrigadierExceptions` translates them.

use std::str::FromStr;

use blazerod_text::{Arg, ClickEvent, Color, Text};

/// `CommandSyntaxException`: translation key, arguments and position in UTF-16 units.
#[derive(Debug, Clone, PartialEq)]
pub struct SyntaxError {
    key: &'static str,
    args: Vec<Arg>,
    cursor: usize,
    /// Vanilla raises a few errors without a position: no second line then.
    nowhere: bool,
}

impl SyntaxError {
    pub(super) fn new(key: &'static str, cursor: usize) -> Self {
        let args = Vec::new();
        let nowhere = false;
        Self {
            key,
            args,
            cursor,
            nowhere,
        }
    }

    pub(super) fn arg(mut self, arg: impl Into<Arg>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub(super) fn without_context(mut self) -> Self {
        self.nowhere = true;
        self
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// The translation key of the message.
    #[cfg(test)]
    pub(super) fn key(&self) -> &'static str {
        self.key
    }

    pub fn message(&self) -> Text {
        let text = Text::translatable(self.key);
        self.args
            .iter()
            .fold(text, |text, arg| text.arg(arg.clone()))
    }

    /// The second line of `Commands.finishParsing`: at most ten units before the error, the rest
    /// underlined, then `<--[HERE]`. A click offers to retype `line`.
    pub fn context(&self, line: &str) -> Option<Text> {
        (!self.nowhere).then(|| self.context_line(line))
    }

    fn context_line(&self, line: &str) -> Text {
        let input: Vec<u16> = line.encode_utf16().collect();
        let cursor = self.cursor.min(input.len());
        let piece = |units: &[u16]| Text::literal(String::from_utf16_lossy(units));
        let mut context = Text::literal("").color(Color::GRAY);
        context.style_mut().click = Some(ClickEvent::SuggestCommand(format!("/{line}")));
        if cursor > 10 {
            context = context.append(Text::literal("..."));
        }
        // `append("")` adds nothing.
        if cursor > 0 {
            context = context.append(piece(&input[cursor.saturating_sub(10)..cursor]));
        }
        if cursor < input.len() {
            let mut rest = piece(&input[cursor..]).color(Color::RED);
            rest.style_mut().underlined = Some(true);
            context = context.append(rest);
        }
        let here = Text::translatable("command.context.here").color(Color::RED);
        context.append(here.italic())
    }
}

/// Position in a line. After a failure, it tells how far the line was read: the position of
/// the error is in [`SyntaxError`].
pub(super) struct Reader<'a> {
    pub input: &'a [u16],
    pub cursor: usize,
}

/// How many units of lines the parses of this thread have read, counted apart from the
/// budget, for the test of what a hostile line costs.
#[cfg(feature = "test-support")]
pub mod read {
    use std::cell::Cell;

    /// Far above what a parse within its budget reads: past it, the test fails instead of
    /// waiting for the parse to end.
    const RUNAWAY: usize = 1 << 28;

    thread_local!(static UNITS: Cell<usize> = const { Cell::new(0) });

    pub(crate) fn add(units: usize) {
        let total = UNITS.get().saturating_add(units);
        assert!(total < RUNAWAY, "a parse reads without end");
        UNITS.set(total);
    }

    /// The units read since the last call.
    pub fn take() -> usize {
        UNITS.replace(0)
    }
}

pub(super) const SPACE: u16 = b' ' as u16;
const BACKSLASH: u16 = b'\\' as u16;

fn ascii(unit: u16) -> u8 {
    u8::try_from(unit).unwrap_or(0)
}

fn number_char(unit: u16) -> bool {
    matches!(ascii(unit), b'0'..=b'9' | b'.' | b'-')
}

fn unquoted_char(unit: u16) -> bool {
    let c = ascii(unit);
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.' | b'+')
}

impl<'a> Reader<'a> {
    pub fn peek(&self) -> Option<u16> {
        #[cfg(feature = "test-support")]
        read::add(1);
        self.input.get(self.cursor).copied()
    }

    fn take_while(&mut self, allowed: fn(u16) -> bool) -> &'a [u16] {
        let start = self.cursor;
        while self.peek().is_some_and(allowed) {
            self.cursor += 1;
        }
        &self.input[start..self.cursor]
    }

    /// A number. `invalid` puts the error at its start, `expected` where it should have been.
    pub fn number<T: FromStr>(
        &mut self,
        expected: &'static str,
        invalid: &'static str,
    ) -> Result<T, SyntaxError> {
        let start = self.cursor;
        let text = String::from_utf16_lossy(self.take_while(number_char));
        if text.is_empty() {
            return Err(SyntaxError::new(expected, start));
        }
        text.parse()
            .map_err(|_| SyntaxError::new(invalid, start).arg(text))
    }

    /// `readUnquotedString`, without copying it.
    pub fn unquoted(&mut self) -> &'a [u16] {
        self.take_while(unquoted_char)
    }

    /// `readString`: between single or double quotes, else a word.
    pub fn string(&mut self) -> Result<String, SyntaxError> {
        let quote = match self.peek() {
            Some(c) if matches!(ascii(c), b'"' | b'\'') => c,
            _ => return Ok(String::from_utf16_lossy(self.unquoted())),
        };
        self.cursor += 1;
        let mut out = Vec::new();
        let mut escaped = false;
        while let Some(c) = self.peek() {
            self.cursor += 1;
            if escaped {
                if c != quote && c != BACKSLASH {
                    self.cursor -= 1;
                    // Half a surrogate pair does not fit in a `String`: U+FFFD.
                    let found = String::from_utf16_lossy(&[c]);
                    let error = SyntaxError::new("parsing.quote.escape", self.cursor);
                    return Err(error.arg(found));
                }
                escaped = false;
            } else if c == BACKSLASH {
                escaped = true;
                continue;
            } else if c == quote {
                return Ok(String::from_utf16_lossy(&out));
            }
            out.push(c);
        }
        Err(SyntaxError::new("parsing.quote.expected.end", self.cursor))
    }

    pub fn boolean(&mut self) -> Result<bool, SyntaxError> {
        let start = self.cursor;
        match self.string()?.as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            // The error comes after the quotes of an empty string.
            "" => Err(SyntaxError::new("parsing.bool.expected", self.cursor)),
            other => Err(SyntaxError::new("parsing.bool.invalid", start).arg(other.to_owned())),
        }
    }
}
