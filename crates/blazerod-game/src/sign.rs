//! What a sign holds, as `SignBlockEntity` reads it from a file and writes it: what
//! cannot be read is left out or replaced by vanilla's default. Only a line of a form this
//! server does not read yet is sent as the file has it.

use blazerod_data::{Block, BlockEntityType};
use blazerod_nbt::{Compound, DEFAULT_QUOTA, Tag, read_network, write_network};
use blazerod_text::{Content, ReadError, Text};

/// The lines of one side.
pub(crate) const LINES: usize = 4;

/// The names of `DyeColor`, which a text takes.
/// The keys of a line which are its style (`Style.Serializer`), not what it says.
const STYLE: [&str; 11] = [
    "color",
    "shadow_color",
    "bold",
    "italic",
    "underlined",
    "strikethrough",
    "obfuscated",
    "click_event",
    "hover_event",
    "insertion",
    "font",
];
pub(crate) const COLORS: [&str; 16] = [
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
    /// The colour of this name, if it is one of `DyeColor`.
    pub(crate) fn color_named(name: &str) -> Option<&'static str> {
        COLORS.into_iter().find(|color| *color == name)
    }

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
            Some(Tag::String(name)) => Self::color_named(&name.to_string_lossy()),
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

impl SignText {
    /// `hasMessage`: some line is not empty.
    pub(crate) fn has_message(&self) -> bool {
        self.messages.iter().any(|line| {
            let (text, error) = Text::from_nbt(line);
            error.is_some() || text.is_some_and(|text| !text.plain().is_empty())
        })
    }

    /// `hasEditableText`: every line is plain text, which the editor shows as it is.
    pub(crate) fn editable(&self) -> bool {
        self.messages.iter().all(|line| {
            let (text, error) = Text::from_nbt(line);
            error.is_none() && text.is_some_and(|t| matches!(t.content, Content::Literal(_)))
        })
    }

    /// The lines typed, each in the style of the one it replaces (`updateMessages`).
    pub(crate) fn typed(&self, lines: &[String; LINES]) -> Self {
        let messages = std::array::from_fn(|at| {
            let line = Tag::String(strip_formatting(&lines[at]).as_str().into());
            let mut styled = Compound::new();
            if let Tag::Compound(old) = &self.messages[at] {
                for key in STYLE {
                    if let Some(value) = old.get(key) {
                        styled.insert(key, value.clone());
                    }
                }
            }
            if styled.is_empty() {
                return line;
            }
            styled.insert("text", line);
            Tag::Compound(styled)
        });
        Self {
            messages,
            filtered: None,
            color: self.color,
            glowing: self.glowing,
        }
    }

    /// The commands a click runs, in the order of the lines, and whether any line has a
    /// click which only a sign with `allow_op_features` obeys. Each is the `click_event` of
    /// the style of its line.
    pub(crate) fn clicks(&self) -> (bool, Vec<String>) {
        let mut any = false;
        let mut commands = Vec::new();
        for line in &self.messages {
            let Tag::Compound(line) = line else {
                continue;
            };
            let Some(Tag::Compound(click)) = line.get("click_event") else {
                continue;
            };
            let Some(Tag::String(action)) = click.get("action") else {
                continue;
            };
            match action.as_bytes() {
                b"run_command" => {
                    if let Some(Tag::String(command)) = click.get("command") {
                        commands.push(command.to_string_lossy().to_owned());
                        any = true;
                    }
                }
                b"show_dialog" | b"custom" => any = true,
                _ => {}
            }
        }
        (any, commands)
    }
}

/// `ChatFormatting.stripFormatting`: a section sign and the letter of a format go.
fn strip_formatting(line: &str) -> String {
    let mut kept = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let format = |next: &char| matches!(next.to_ascii_lowercase(), '0'..='9' | 'a'..='f' | 'k'..='o' | 'r');
        if c == '\u{a7}' && chars.next_if(format).is_some() {
            continue;
        }
        kept.push(c);
    }
    kept
}

/// What the entry of a sign holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Sign {
    pub front: SignText,
    pub back: SignText,
    pub waxed: bool,
    /// `allow_op_features`, which only an operator or the file of the world sets.
    pub op: bool,
}

impl Sign {
    pub(crate) fn read(entity: &Compound) -> Self {
        Self {
            front: SignText::read(entity.get("front_text")),
            back: SignText::read(entity.get("back_text")),
            waxed: flag(entity, "is_waxed"),
            op: flag(entity, "allow_op_features"),
        }
    }

    pub(crate) fn side(&mut self, front: bool) -> &mut SignText {
        if front {
            &mut self.front
        } else {
            &mut self.back
        }
    }

    /// Writes what may change back into the entry, whose other fields stay.
    pub(crate) fn write(&self, entity: &mut Compound) {
        entity.insert("front_text", self.front.write());
        entity.insert("back_text", self.back.write());
        entity.insert("is_waxed", Tag::Byte(self.waxed.into()));
    }
}

/// The type of the block entity of `block`, if it is a sign.
pub(crate) fn kind(block: Block) -> Option<BlockEntityType> {
    let name = block.name().strip_suffix("_sign")?;
    let kind = if name.ends_with("hanging") {
        "minecraft:hanging_sign"
    } else {
        "minecraft:sign"
    };
    BlockEntityType::from_name(kind)
}

/// The entry of a sign which has just been placed.
pub(crate) fn entity(kind: BlockEntityType, [x, y, z]: [i32; 3]) -> Compound {
    let mut entity = Compound::new();
    entity.insert("id", Tag::String(kind.name().into()));
    for (key, at) in [("x", x), ("y", y), ("z", z)] {
        entity.insert(key, Tag::Int(at));
    }
    Sign::default().write(&mut entity);
    entity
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
