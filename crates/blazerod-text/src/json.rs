//! JSON as `GsonHelper.parse` reads it (Gson 2.15.0, `Strictness.STRICT`) and as
//! `JsonElement.toString` writes it back, for components and `generator-settings`.

use std::collections::BTreeMap;
use std::fmt::{self, Write};

/// `JsonReader.nestingLimit`: the root object included. It also bounds the recursion here.
const MAX_DEPTH: usize = 255;
/// `JsonReader.peekNumber` gives up on a number that fills its buffer, and strict mode then
/// refuses it.
const MAX_NUMBER_LENGTH: usize = 1023;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Json {
    Null,
    Bool(bool),
    /// As written: Gson keeps the text (`LazilyParsedNumber`).
    Number(String),
    String(String),
    Array(Vec<Json>),
    /// In order of first appearance; a repeated key keeps its last value.
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Self::Object(entries) => entries.iter().find(|e| e.0 == key).map(|e| &e.1),
            _ => None,
        }
    }
}

/// The object at the start of `text`, after an optional byte order mark. Whatever follows it
/// is ignored. `None` for anything vanilla refuses.
pub fn parse_object(text: &str) -> Option<Json> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut parser = Parser { rest: text };
    parser.next_is('{').then(|| parser.object(1))?
}

/// The whole of `text` as one value (`StrictJsonParser.parse`).
pub fn parse(text: &str) -> Option<Json> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut parser = Parser { rest: text };
    let value = parser.value(0)?;
    parser.blank();
    parser.rest.is_empty().then_some(value)
}

struct Parser<'a> {
    rest: &'a str,
}

impl Parser<'_> {
    fn blank(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\t', '\r', '\n']);
    }

    fn next_is(&mut self, expected: char) -> bool {
        self.blank();
        let rest = self.rest.strip_prefix(expected);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn bump(&mut self) -> Option<char> {
        let mut chars = self.rest.chars();
        let c = chars.next()?;
        self.rest = chars.as_str();
        Some(c)
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        self.blank();
        match self.rest.chars().next()? {
            '{' | '[' if depth >= MAX_DEPTH => None,
            '{' => {
                self.bump();
                self.object(depth + 1)
            }
            '[' => {
                self.bump();
                self.array(depth + 1)
            }
            '"' => {
                self.bump();
                self.string().map(Json::String)
            }
            _ => self.literal(),
        }
    }

    /// After the `{`.
    fn object(&mut self, depth: usize) -> Option<Json> {
        let mut entries: Vec<(String, Json)> = Vec::new();
        let mut seen = BTreeMap::new();
        if self.next_is('}') {
            return Some(Json::Object(entries));
        }
        loop {
            if !self.next_is('"') {
                return None;
            }
            let key = self.string()?;
            if !self.next_is(':') {
                return None;
            }
            let value = self.value(depth)?;
            match seen.get(&key) {
                Some(&index) => {
                    let entry: &mut (String, Json) = &mut entries[index];
                    entry.1 = value;
                }
                None => {
                    seen.insert(key.clone(), entries.len());
                    entries.push((key, value));
                }
            }
            if self.next_is('}') {
                return Some(Json::Object(entries));
            }
            if !self.next_is(',') {
                return None;
            }
        }
    }

    /// After the `[`.
    fn array(&mut self, depth: usize) -> Option<Json> {
        let mut elements = Vec::new();
        if self.next_is(']') {
            return Some(Json::Array(elements));
        }
        loop {
            elements.push(self.value(depth)?);
            if self.next_is(']') {
                return Some(Json::Array(elements));
            }
            if !self.next_is(',') {
                return None;
            }
        }
    }

    /// After the opening quote. Control characters and unpaired surrogates are refused.
    fn string(&mut self) -> Option<String> {
        let mut out = String::new();
        loop {
            match self.bump()? {
                '"' => return Some(out),
                '\\' => out.push(match self.bump()? {
                    c @ ('"' | '\\' | '/') => c,
                    'b' => '\u{8}',
                    'f' => '\u{c}',
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'u' => self.unicode()?,
                    _ => return None,
                }),
                '\0'..='\u{1f}' => return None,
                c => out.push(c),
            }
        }
    }

    /// After `\u`. A high surrogate must be followed by the escape of a low one.
    fn unicode(&mut self) -> Option<char> {
        let first = self.hex()?;
        if !(0xD800..0xDC00).contains(&first) {
            return char::from_u32(first);
        }
        self.rest = self.rest.strip_prefix("\\u")?;
        let second = self.hex()?.checked_sub(0xDC00).filter(|&s| s < 0x400)?;
        char::from_u32(0x10000 + ((first - 0xD800) << 10) + second)
    }

    fn hex(&mut self) -> Option<u32> {
        (0..4).try_fold(0, |unit, _| Some(unit * 16 + self.bump()?.to_digit(16)?))
    }

    /// `true`, `false`, `null` or a number, which must end at a delimiter.
    fn literal(&mut self) -> Option<Json> {
        let delimiters = [' ', '\t', '\r', '\n', '\u{c}', ',', ':', '[', ']', '{', '}'];
        let end = self.rest.find(delimiters).unwrap_or(self.rest.len());
        let (word, rest) = self.rest.split_at(end);
        self.rest = rest;
        match word {
            "true" => Some(Json::Bool(true)),
            "false" => Some(Json::Bool(false)),
            "null" => Some(Json::Null),
            _ => is_number(word).then(|| Json::Number(word.to_owned())),
        }
    }
}

/// `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?`
fn is_number(word: &str) -> bool {
    fn digits(s: &str) -> Option<&str> {
        let rest = s.trim_start_matches(|c: char| c.is_ascii_digit());
        (rest.len() < s.len()).then_some(rest)
    }
    fn grammar(word: &str) -> Option<&str> {
        let s = word.strip_prefix('-').unwrap_or(word);
        let mut s = match s.strip_prefix('0') {
            Some(rest) => rest,
            None => digits(s)?,
        };
        if let Some(fraction) = s.strip_prefix('.') {
            s = digits(fraction)?;
        }
        if let Some(exponent) = s.strip_prefix(['e', 'E']) {
            s = digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent))?;
        }
        Some(s)
    }
    word.len() <= MAX_NUMBER_LENGTH && grammar(word) == Some("")
}

/// `JsonWriter` without spaces, keeping nulls and HTML characters.
impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => f.write_str("null"),
            Self::Bool(value) => write!(f, "{value}"),
            Self::Number(text) => f.write_str(text),
            Self::String(text) => write_string(f, text),
            Self::Array(elements) => {
                f.write_char('[')?;
                for (i, element) in elements.iter().enumerate() {
                    if i > 0 {
                        f.write_char(',')?;
                    }
                    element.fmt(f)?;
                }
                f.write_char(']')
            }
            Self::Object(entries) => {
                f.write_char('{')?;
                for (i, (key, value)) in entries.iter().enumerate() {
                    if i > 0 {
                        f.write_char(',')?;
                    }
                    write_string(f, key)?;
                    f.write_char(':')?;
                    value.fmt(f)?;
                }
                f.write_char('}')
            }
        }
    }
}

fn write_string(f: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    f.write_char('"')?;
    for c in text.chars() {
        match c {
            '"' | '\\' => write!(f, "\\{c}")?,
            '\u{8}' => f.write_str("\\b")?,
            '\t' => f.write_str("\\t")?,
            '\n' => f.write_str("\\n")?,
            '\u{c}' => f.write_str("\\f")?,
            '\r' => f.write_str("\\r")?,
            '\0'..='\u{1f}' | '\u{2028}' | '\u{2029}' => write!(f, "\\u{:04x}", u32::from(c))?,
            c => f.write_char(c)?,
        }
    }
    f.write_char('"')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rewrite(text: &str) -> Option<String> {
        parse_object(text).map(|json| json.to_string())
    }

    // Verdicts and rewrites taken from `GsonHelper.parse` of 26.4.1.
    #[test]
    fn accepts_and_rewrites_as_vanilla() {
        for (text, expected) in [
            (" { } ", "{}"),
            ("\u{feff}{}", "{}"),
            ("{}x", "{}"),
            ("{\"a\":1}{", r#"{"a":1}"#),
            ("{\"a\":1}//c", r#"{"a":1}"#),
            (
                "{ \"a\" : 1E5 , \"b\" : [ -0.0E+00 , 1.50 ] }",
                r#"{"a":1E5,"b":[-0.0E+00,1.50]}"#,
            ),
            (r#"{"a":1,"b":2,"a":3}"#, r#"{"a":3,"b":2}"#),
            (
                r#"{"a":[null,true,false,{}]}"#,
                r#"{"a":[null,true,false,{}]}"#,
            ),
            (
                r#"{"a":"\u00e9\/\uD83D\uDE00<>&='"}"#,
                "{\"a\":\"é/😀<>&='\"}",
            ),
            (
                "{\"a\":\"\\b\\f\\n\\r\\t\\\"\\\\\\u0000\u{2028}\u{7f}\"}",
                "{\"a\":\"\\b\\f\\n\\r\\t\\\"\\\\\\u0000\\u2028\u{7f}\"}",
            ),
            ("{\"a\":\"\u{2029}\"}", "{\"a\":\"\\u2029\"}"),
        ] {
            assert_eq!(rewrite(text).as_deref(), Some(expected), "{text:?}");
        }
    }

    #[test]
    fn refuses_what_vanilla_refuses() {
        for text in [
            " ",
            "x{}",
            "[]",
            "null",
            "1",
            "\"a\"",
            "{",
            "}",
            "{\"a\"}",
            "{\"a\":}",
            "{\"a\":1,}",
            "{,}",
            "{'a':1}",
            "{a:1}",
            "{\"a\"=1}",
            "{\"a\":1;\"b\":2}",
            "{\"a\":[1,]}",
            "{\"a\":NaN}",
            "{\"a\":True}",
            "{\"a\":truex}",
            "{\"a\":01}",
            "{\"a\":00}",
            "{\"a\":1.}",
            "{\"a\":.1}",
            "{\"a\":+1}",
            "{\"a\":1e+}",
            "{\"a\":-}",
            "{\"a\":/*c*/1}",
            "//c\n{}",
            "#c\n{}",
            "\u{feff}\u{feff}{}",
            " \u{feff}{}",
            "{\u{a0}}",
            "{\"a\":1\u{c}}",
            "\u{c}{}",
            "{\"a\":\"\t\"}",
            "{\"a\":\"\\x\"}",
            "{\"a\":\"\\'\"}",
            "{\"a\":\"\\uD800\"}",
            "{\"a\":\"\\uDC00\\uD800\"}",
            "{\"a\":\"\\u12g4\"}",
            "{\"a\":\"\\uD800\\u0041\"}",
            "{\"a\":\"b",
        ] {
            assert_eq!(rewrite(text), None, "{text:?}");
        }
    }

    #[test]
    fn nesting_and_number_length_are_bounded() {
        let nested = |n: usize| format!("{{\"a\":{}{}}}", "[".repeat(n), "]".repeat(n));
        assert!(rewrite(&nested(254)).is_some());
        assert!(rewrite(&nested(255)).is_none());
        assert!(rewrite(&"{\"a\":".repeat(100_000)).is_none());
        let number = |n: usize| format!("{{\"a\":{}}}", "1".repeat(n));
        assert!(rewrite(&number(1023)).is_some());
        assert!(rewrite(&number(1024)).is_none());
    }
}
