//! `TextComponentTagVisitor` without indentation: a tag as it is shown, in colors.

use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_text::{Color, Text};

/// What is deeper than this is folded.
const MAX_DEPTH: usize = 64;
/// Elements shown of an array, and of a list of up to this many which is spread out.
const MAX_LENGTH: usize = 128;
/// A shorter list with something else than numbers is spread out.
const INLINE_LIST: usize = 8;

pub(super) fn pretty(tag: &Tag) -> Text {
    let mut out = Out(Vec::new());
    out.tag(tag, 0);
    let pieces = out.0.into_iter();
    pieces.fold(Text::literal(""), Text::append)
}

struct Out(Vec<Text>);

impl Out {
    fn plain(&mut self, piece: impl Into<String>) {
        self.0.push(Text::literal(piece.into()));
    }

    fn colored(&mut self, piece: impl Into<String>, color: Color) {
        self.0.push(Text::literal(piece.into()).color(color));
    }

    fn folded(&mut self) {
        self.colored("<...>", Color::GRAY);
    }

    /// A number and the letter of its type.
    fn number(&mut self, number: String, suffix: &str) {
        self.colored(number, Color::GOLD);
        if !suffix.is_empty() {
            self.colored(suffix, Color::RED);
        }
    }

    /// A string as SNBT quotes it, only what is between the quotes in `color`.
    fn quoted(&mut self, quoted: &str, color: Color) {
        let mut units = quoted.chars();
        let (first, last) = (units.next(), units.next_back());
        self.plain(first.into_iter().collect::<String>());
        self.colored(units.as_str(), color);
        self.plain(last.into_iter().collect::<String>());
    }

    fn tag(&mut self, tag: &Tag, depth: usize) {
        match tag {
            Tag::Byte(value) => self.number(value.to_string(), "b"),
            Tag::Short(value) => self.number(value.to_string(), "s"),
            Tag::Int(value) => self.number(value.to_string(), ""),
            Tag::Long(value) => self.number(value.to_string(), "L"),
            Tag::Float(value) => self.number(snbt::java_float(*value), "f"),
            Tag::Double(value) => self.number(snbt::java_double(*value), "d"),
            Tag::String(_) => self.quoted(&snbt::to_string(tag), Color::GREEN),
            Tag::ByteArray(array) => self.array("B", array, "b"),
            Tag::IntArray(array) => self.array("I", array, ""),
            Tag::LongArray(array) => self.array("L", array, "L"),
            Tag::List(list) => self.list(list, depth),
            Tag::Compound(compound) => self.compound(compound, depth),
        }
    }

    fn array<T: ToString>(&mut self, prefix: &str, array: &[T], suffix: &str) {
        self.plain("[");
        self.colored(prefix, Color::RED);
        self.plain(";");
        for (index, value) in array.iter().take(MAX_LENGTH).enumerate() {
            self.plain(" ");
            self.number(value.to_string(), suffix);
            if index + 1 < array.len() {
                self.plain(",");
            }
        }
        if array.len() > MAX_LENGTH {
            self.folded();
        }
        self.plain("]");
    }

    fn list(&mut self, list: &[Tag], depth: usize) {
        self.plain("[");
        if !list.is_empty() && depth >= MAX_DEPTH {
            self.folded();
        } else {
            let numbers = list.iter().all(|tag| {
                use Tag::{Byte, Double, Float, Int, Long, Short};
                matches!(
                    tag,
                    Byte(_) | Short(_) | Int(_) | Long(_) | Float(_) | Double(_)
                )
            });
            // Only a list which is spread out is cut off.
            let cut = list.len() < INLINE_LIST && !numbers;
            let shown = if cut { MAX_LENGTH } else { list.len() };
            for (index, tag) in list.iter().take(shown).enumerate() {
                if index > 0 {
                    self.plain(",");
                    self.plain(" ");
                }
                self.tag(tag, depth + 1);
            }
        }
        self.plain("]");
    }

    fn compound(&mut self, compound: &Compound, depth: usize) {
        self.plain("{");
        if !compound.is_empty() && depth >= MAX_DEPTH {
            self.folded();
        } else {
            for (index, (key, value)) in compound.iter().enumerate() {
                if index > 0 {
                    self.plain(",");
                    self.plain(" ");
                }
                self.key(&key.to_string_lossy());
                self.plain(":");
                self.plain(" ");
                self.tag(value, depth + 1);
            }
        }
        self.plain("}");
    }

    fn key(&mut self, key: &str) {
        let bare = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-');
        if !key.is_empty() && key.chars().all(bare) {
            return self.colored(key, Color::AQUA);
        }
        let quoted = snbt::to_string(&Tag::String(key.into()));
        self.quoted(&quoted, Color::AQUA);
    }
}
