//! `NbtPathArgument`: a way down a tag, step by step, such as `Items[{Slot:0b}].count`.

mod edit;

pub use edit::Refused;
pub(crate) use edit::merge;

use std::borrow::Cow;

use blazerod_nbt::{Compound, Tag};

use super::argument::compound;
use super::reader::{Reader, SPACE, SyntaxError};
use crate::MAX_KEPT_DEPTH;

/// A path as it was written, and its steps.
#[derive(Debug, Clone, PartialEq)]
pub struct NbtPath {
    written: Vec<u16>,
    /// Each with where it ends in `written`.
    steps: Vec<(Step, usize)>,
}

#[derive(Debug, Clone, PartialEq)]
enum Step {
    /// `name`.
    Key(String),
    /// `name{...}`.
    MatchingKey(String, Compound),
    /// `{...}`, only as the first step.
    MatchingRoot(Compound),
    /// `[{...}]`.
    MatchingElements(Compound),
    /// `[]`.
    Elements,
    /// `[3]`, from the end below zero.
    Element(i32),
}

impl NbtPath {
    pub(super) fn parse(reader: &mut Reader) -> Result<Self, SyntaxError> {
        let start = reader.cursor;
        let mut steps = Vec::new();
        while reader.peek().is_some_and(|c| c != SPACE) {
            let step = step(reader, steps.is_empty())?;
            steps.push((step, reader.cursor - start));
            let glued = |c| c == SPACE || c == u16::from(b'[') || c == u16::from(b'{');
            if reader.peek().is_some_and(|next| !glued(next)) {
                expect(reader, b'.', ".")?;
            }
        }
        let written = reader.input[start..reader.cursor].to_vec();
        Ok(Self { written, steps })
    }

    /// The path as it was written.
    pub fn written(&self) -> String {
        String::from_utf16_lossy(&self.written)
    }

    /// What the path leads to in `root`, never nothing: else the error is how far it was
    /// followed to where it led nowhere. The numbers of an array are copies.
    pub fn get<'a>(&self, root: &'a Tag) -> Result<Vec<Cow<'a, Tag>>, String> {
        let mut found = vec![Cow::Borrowed(root)];
        for (step, end) in &self.steps {
            // Every `[]` of a path is one node in vanilla, which keeps the place of the last.
            let end = match step {
                Step::Elements => self.last_elements(),
                _ => *end,
            };
            let mut next = Vec::new();
            for tag in &found {
                // A number copied out of an array has nothing under it.
                if let Cow::Borrowed(tag) = tag {
                    step.follow(tag, &mut next);
                }
            }
            if next.is_empty() {
                return Err(String::from_utf16_lossy(&self.written[..end]));
            }
            found = next;
        }
        Ok(found)
    }

    fn last_elements(&self) -> usize {
        let elements = |(step, end): &(Step, usize)| matches!(step, Step::Elements).then_some(*end);
        self.steps.iter().rev().find_map(elements).unwrap_or(0)
    }
}

impl Step {
    fn follow<'a>(&self, tag: &'a Tag, into: &mut Vec<Cow<'a, Tag>>) {
        match (self, tag) {
            (Self::Key(name), Tag::Compound(compound)) => {
                into.extend(compound.get(name).map(Cow::Borrowed));
            }
            (Self::MatchingKey(name, pattern), Tag::Compound(compound)) => {
                let found = compound.get(name).filter(|found| fits(pattern, found));
                into.extend(found.map(Cow::Borrowed));
            }
            (Self::MatchingRoot(pattern), _) => {
                if fits(pattern, tag) {
                    into.push(Cow::Borrowed(tag));
                }
            }
            (Self::MatchingElements(pattern), Tag::List(list)) => {
                let found = list.iter().filter(|found| fits(pattern, found));
                into.extend(found.map(Cow::Borrowed));
            }
            (Self::Elements, Tag::List(list)) => into.extend(list.iter().map(Cow::Borrowed)),
            (Self::Elements, _) => {
                for index in 0..length(tag).unwrap_or(0) {
                    into.extend(element(tag, index));
                }
            }
            (Self::Element(index), _) => {
                let Some(length) = length(tag) else {
                    return;
                };
                // Past either end, there is nothing.
                let index = match usize::try_from(*index) {
                    Ok(index) => Some(index),
                    Err(_) => length.checked_sub(index.unsigned_abs() as usize),
                };
                into.extend(index.and_then(|index| element(tag, index)));
            }
            _ => {}
        }
    }
}

/// The length of a list or an array.
fn length(tag: &Tag) -> Option<usize> {
    match tag {
        Tag::List(list) => Some(list.len()),
        Tag::ByteArray(array) => Some(array.len()),
        Tag::IntArray(array) => Some(array.len()),
        Tag::LongArray(array) => Some(array.len()),
        _ => None,
    }
}

fn element(tag: &Tag, index: usize) -> Option<Cow<'_, Tag>> {
    match tag {
        Tag::List(list) => list.get(index).map(Cow::Borrowed),
        Tag::ByteArray(array) => array.get(index).map(|&v| Cow::Owned(Tag::Byte(v))),
        Tag::IntArray(array) => array.get(index).map(|&v| Cow::Owned(Tag::Int(v))),
        Tag::LongArray(array) => array.get(index).map(|&v| Cow::Owned(Tag::Long(v))),
        _ => None,
    }
}

/// `NbtUtils.compareNbt` with partial lists: all that `pattern` says is in `tag`.
fn fits(pattern: &Compound, tag: &Tag) -> bool {
    let Tag::Compound(found) = tag else {
        return false;
    };
    pattern.iter().all(|(key, wanted)| {
        let found = found.get_java(key);
        found.is_some_and(|found| holds(wanted, found))
    })
}

fn holds(wanted: &Tag, found: &Tag) -> bool {
    match (wanted, found) {
        (Tag::Compound(wanted), _) => fits(wanted, found),
        // An empty list asks for an empty one. Else each element is somewhere in the other,
        // which may be used for several.
        (Tag::List(wanted), Tag::List(found)) => {
            if wanted.is_empty() {
                return found.is_empty();
            }
            found.len() >= wanted.len()
                && wanted
                    .iter()
                    .all(|wanted| found.iter().any(|found| holds(wanted, found)))
        }
        _ => wanted == found,
    }
}

fn expect(reader: &mut Reader, wanted: u8, named: &'static str) -> Result<(), SyntaxError> {
    if reader.peek() != Some(u16::from(wanted)) {
        let error = SyntaxError::new("parsing.expected", reader.cursor);
        return Err(error.arg(named.to_owned()));
    }
    reader.cursor += 1;
    Ok(())
}

fn invalid(reader: &Reader) -> SyntaxError {
    SyntaxError::new("arguments.nbtpath.node.invalid", reader.cursor)
}

fn step(reader: &mut Reader, first: bool) -> Result<Step, SyntaxError> {
    match reader.peek().and_then(|c| u8::try_from(c).ok()) {
        Some(b'"' | b'\'') => {
            let name = reader.string()?;
            named(reader, name)
        }
        Some(b'[') => {
            reader.cursor += 1;
            let step = match reader.peek().and_then(|c| u8::try_from(c).ok()) {
                Some(b'{') => Step::MatchingElements(compound(reader, MAX_KEPT_DEPTH)?),
                Some(b']') => Step::Elements,
                _ => Step::Element(reader.number("parsing.int.expected", "parsing.int.invalid")?),
            };
            expect(reader, b']', "]")?;
            Ok(step)
        }
        Some(b'{') if first => Ok(Step::MatchingRoot(compound(reader, MAX_KEPT_DEPTH)?)),
        Some(b'{') => Err(invalid(reader)),
        _ => {
            let start = reader.cursor;
            let ends = |c| u8::try_from(c).is_ok_and(|c| b" \"'[].{}".contains(&c));
            while reader.peek().is_some_and(|c| !ends(c)) {
                reader.cursor += 1;
            }
            let name = String::from_utf16_lossy(&reader.input[start..reader.cursor]);
            named(reader, name)
        }
    }
}

/// The step which starts with `name`.
fn named(reader: &mut Reader, name: String) -> Result<Step, SyntaxError> {
    if name.is_empty() {
        return Err(invalid(reader));
    }
    if reader.peek() == Some(u16::from(b'{')) {
        let pattern = compound(reader, MAX_KEPT_DEPTH)?;
        return Ok(Step::MatchingKey(name, pattern));
    }
    Ok(Step::Key(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_which_is_not_one_is_refused() {
        let read = |line: &str| {
            let units: Vec<u16> = line.encode_utf16().collect();
            let mut reader = Reader {
                input: &units,
                cursor: 0,
            };
            NbtPath::parse(&mut reader).map(|path| path.written())
        };
        for good in [
            "a",
            "a.b",
            "a[0]",
            "[]",
            "{a:1}",
            "a{b:2}[{c:3}].\"d e\"[-1]",
        ] {
            assert_eq!(read(good).as_deref().ok(), Some(good));
        }
        // It ends at a space.
        assert_eq!(read("a.b 2").as_deref().ok(), Some("a.b"));
        for bad in [
            ".a", "a..b", "a]", "a[", "a[0", "a[x]", "a[0]b", "a.{b:1}", "{a:1", "\"\"",
        ] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }
}
