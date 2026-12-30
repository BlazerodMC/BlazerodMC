//! What a sign holds, as `SignBlockEntity` reads it from a file and writes it: what
//! cannot be read is left out or replaced by vanilla's default. Only a line of a form this
//! server does not read yet is sent as the file has it.

use blazerod_nbt::{Compound, DEFAULT_QUOTA, Tag, read_network, write_network};
use blazerod_text::{ReadError, Text};

/// The lines of one side.
pub(crate) const LINES: usize = 4;

/// The names of `DyeColor`, which a text takes.
const COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

/// One side of a sign (`SignText`), its lines as the codec of a component writes them.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SignText {
    pub messages: [Tag; LINES],
    /// What a player who filters chat sees, when it differs.
    pub filtered: Option<[Tag; LINES]>,
    pub color: &'static str,
    pub glowing: bool,
}

impl Default for SignText {
    fn default() -> Self {
        Self {
            messages: std::array::from_fn(|_| Tag::String("".into())),
            filtered: None,
            color: "black",
            glowing: false,
        }
    }
}

impl SignText {
    /// The side of a file. Without four lines which can be read, it is an empty one,
    /// whatever its colour. A wrong colour or glow is the default one.
    pub(crate) fn read(tag: Option<&Tag>) -> Self {
        let Some(Tag::Compound(side)) = tag else {
            return Self::default();
        };
        let Some(Tag::List(lines)) = side.get("messages") else {
            return Self::default();
        };
        // The first four which can be read, in part at least.
        let read = lines.iter().filter_map(line).map(|(line, _)| line);
        let Ok(messages) = <[Tag; LINES]>::try_from(read.take(LINES).collect::<Vec<_>>()) else {
            return Self::default();
        };
        let color = match side.get("color") {
            Some(Tag::String(name)) => COLORS.into_iter().find(|c| name.as_bytes() == c.as_bytes()),
            _ => None,
        };
        let glowing = side.get("has_glowing_text").and_then(Tag::as_double);
        Self {
            filtered: filtered(side).filter(|filtered| *filtered != messages),
            messages,
            color: color.unwrap_or("black"),
            glowing: glowing.is_some_and(|value| value != 0.0),
        }
    }

    pub(crate) fn write(&self) -> Tag {
        let mut side = Compound::new();
        side.insert("messages", Tag::List(self.messages.to_vec()));
        if let Some(filtered) = &self.filtered {
            side.insert("filtered_messages", Tag::List(filtered.to_vec()));
        }
        side.insert("color", Tag::String(self.color.into()));
        side.insert("has_glowing_text", Tag::Byte(self.glowing.into()));
        Tag::Compound(side)
    }
}

/// The filtered lines, kept only if each is read in full and they are four.
fn filtered(side: &Compound) -> Option<[Tag; LINES]> {
    let Some(Tag::List(lines)) = side.get("filtered_messages") else {
        return None;
    };
    let whole = lines.iter().map(|tag| {
        let (line, whole) = line(tag)?;
        whole.then_some(line)
    });
    whole.collect::<Option<Vec<_>>>()?.try_into().ok()
}

/// A line written again, and whether all of it was read. A component which this server
/// cannot read yet (a selector, a dialog) stays as the file has it.
fn line(tag: &Tag) -> Option<(Tag, bool)> {
    let (text, error) = Text::from_nbt(tag);
    match error {
        Some(ReadError::Unsupported(_)) => Some((tag.clone(), true)),
        _ => text.map(|text| (text.to_nbt(), error.is_none())),
    }
}

/// A flag of the block entity itself (`getBooleanOr`): the low byte of an integer, the
/// floor of another number.
fn flag(entity: &Compound, key: &str) -> bool {
    match entity.get(key) {
        Some(Tag::Float(value)) => *value < 0.0 || *value >= 1.0,
        Some(Tag::Double(value)) => *value < 0.0 || *value >= 1.0,
        tag => tag.and_then(Tag::as_int).is_some_and(|v| v as u8 != 0),
    }
}

/// The data a client is sent for the sign of this entry (`getUpdateTag`).
pub(crate) fn update_tag(entity: &Compound) -> Tag {
    let waxed = Tag::Byte(flag(entity, "is_waxed").into());
    let op = flag(entity, "allow_op_features");
    let sent = |front: &SignText, back: &SignText| {
        let mut sent = Compound::new();
        sent.insert("front_text", front.write());
        sent.insert("back_text", back.write());
        sent.insert("is_waxed", waxed.clone());
        if op {
            sent.insert("allow_op_features", Tag::Byte(1));
        }
        Tag::Compound(sent)
    };
    let side = |key| {
        let mut side = SignText::read(entity.get(key));
        // `resolveLines` builds such a side again from its lines alone.
        if op {
            side.filtered = None;
        }
        side
    };
    let whole = sent(&side("front_text"), &side("back_text"));
    // Vanilla sends a text of any size, which throws the player out.
    if fits_client(&whole) {
        whole
    } else {
        sent(&SignText::default(), &SignText::default())
    }
}

/// Whether a client reads this data of a block entity: 2 MiB as it counts them and 512
/// levels (`NbtAccounter.defaultQuota`).
pub(crate) fn fits_client(tag: &Tag) -> bool {
    let mut bytes = Vec::new();
    write_network(Some(tag), &mut bytes).is_ok() && read_network(&bytes, DEFAULT_QUOTA).is_ok()
}
