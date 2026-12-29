//! Reads a component as `ComponentSerialization.CODEC` does with `JsonOps` or `NbtOps`, taken
//! with `resultOrPartial`: a wrong style field or `extra` element is the only thing left out,
//! content named by `type` keeps what can be read of it, a `null` field is absent. Vanilla
//! throws, and keeps nothing, for a `null` buried in a translation argument or a number it
//! refuses to convert.
//!
//! Selectors, NBT, player heads, items, dialogs, `custom` clicks and lone UTF-16 surrogates
//! (NBT only) are not read (#300): a component whose content holds one is refused, without
//! trying another content.

use std::borrow::Cow;
use std::fmt;

use blazerod_data::EntityType;
use blazerod_nbt::{MAX_DEPTH, Tag};
use blazerod_protocol::{Identifier, Uuid};

use crate::java::{hex_digits, java_uuid};
use crate::json;
use crate::node::Node;
use crate::{
    Arg, Atlas, ClickEvent, Color, Content, Entity, HoverEvent, Score, Style, Text, Translation,
    is_web_uri, plain::DEFAULT_ATLAS,
};

/// What could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    /// JSON that `StrictJsonParser` rejects, lone UTF-16 surrogate included.
    Syntax,
    /// Field or form that vanilla rejects.
    Invalid(&'static str),
    /// Vanilla form not read yet.
    Unsupported(&'static str),
    /// Vanilla throws an exception.
    Exception(&'static str),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax => f.write_str("not a JSON document"),
            Self::Invalid(what) => write!(f, "invalid '{what}'"),
            Self::Unsupported(what) => write!(f, "'{what}' is not supported yet"),
            Self::Exception(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for ReadError {}

impl Text {
    /// What vanilla keeps of the component, and the first error: exact reading if there is none,
    /// partial with both, nothing without a component.
    ///
    /// Nesting is limited to 255 levels, as by Gson.
    pub fn from_json(input: &str) -> (Option<Self>, Option<ReadError>) {
        match json::parse(input) {
            Some(value) => read(&value),
            None => (None, Some(ReadError::Syntax)),
        }
    }

    /// Like [`Text::from_json`], for a tag. Nesting is bounded to 512 lists, as by
    /// `NbtAccounter`. A caller which writes the component back must keep the original tag
    /// whenever there is an error: what was not read is missing from the result.
    pub fn from_nbt(tag: &Tag) -> (Option<Self>, Option<ReadError>) {
        read(tag)
    }
}

fn read(node: &impl Node) -> (Option<Text>, Option<ReadError>) {
    let mut reader = Reader::default();
    let text = reader.component(node);
    match reader.exception {
        Some(exception) => (None, Some(exception)),
        None => (text, reader.errors.first().copied()),
    }
}

#[derive(Default)]
struct Reader {
    /// A reading is whole if it adds none.
    errors: Vec<ReadError>,
    /// Counts the unread forms: encountering one forbids trying another.
    unsupported: usize,
    exception: Option<ReadError>,
    /// Components being read, one inside the other.
    depth: usize,
    /// Inside an argument, already checked as a whole by [`Node::unconvertible`].
    in_argument: bool,
    /// Style of the last object without content: rereading it would double the cost at each nesting
    /// level.
    unread_style: Option<Box<Style>>,
}

type Kind<N> = fn(&mut Reader, &N) -> Option<Content>;

/// The contents, in the trial order of `FuzzyCodec`.
fn kinds<N: Node>() -> [(&'static str, Kind<N>); 7] {
    [
        ("text", Reader::literal),
        ("translatable", Reader::translation),
        ("keybind", Reader::keybind),
        ("score", Reader::score),
        ("selector", Reader::selector),
        ("nbt", Reader::nbt),
        ("object", Reader::object),
    ]
}

/// A field which is a string, lone surrogates included.
fn str_field<'a, N: Node>(node: &'a N, key: &str) -> Option<Option<Cow<'a, str>>> {
    node.field(key).and_then(Node::text)
}

fn identifier(node: &impl Node) -> Option<String> {
    let text = node.text()??;
    Some(Identifier::parse(&text).ok()?.as_str().to_owned())
}

impl Reader {
    fn invalid<T>(&mut self, what: &'static str) -> Option<T> {
        self.errors.push(ReadError::Invalid(what));
        None
    }

    fn unsupported<T>(&mut self, what: &'static str) -> Option<T> {
        self.unsupported += 1;
        self.errors.push(ReadError::Unsupported(what));
        None
    }

    /// A free string, which vanilla keeps even with a lone surrogate.
    fn free(&mut self, text: Option<Cow<'_, str>>) -> Option<String> {
        match text {
            Some(text) => Some(text.into_owned()),
            None => self.unsupported("lone surrogate"),
        }
    }

    /// A string, a non-empty list or an object.
    fn component<N: Node>(&mut self, node: &N) -> Option<Text> {
        // Only a tag built in memory goes this deep.
        if self.depth > MAX_DEPTH {
            self.exception = Some(ReadError::Exception("nesting too deep"));
            return None;
        }
        self.depth += 1;
        let text = if let Some(text) = node.text() {
            self.free(text).map(Text::literal)
        } else if let Some(elements) = node.elements() {
            self.list(&elements)
        } else if node.is_map() {
            self.object_form(node)
        } else {
            self.invalid("component")
        };
        self.depth -= 1;
        text
    }

    /// The first component read receives the following ones as children.
    fn list<N: Node>(&mut self, elements: &[N]) -> Option<Text> {
        if elements.is_empty() {
            return self.invalid("empty list");
        }
        let mut read = Vec::new();
        let mut unread_head: Option<Option<Box<Style>>> = None;
        for element in elements {
            let unsupported = self.unsupported;
            match self.component(element) {
                Some(text) => read.push(text),
                None if read.is_empty() && self.unsupported > unsupported => {
                    let style = self.unread_style.take();
                    let object = element.is_map();
                    unread_head.get_or_insert(style.filter(|_| object));
                }
                None => {}
            }
        }
        if read.is_empty() {
            return None;
        }
        // Vanilla may read a component before these: an empty text holds its place with its style,
        // otherwise the next one would give its own to those after it.
        let mut first = match unread_head {
            Some(style) => {
                let mut blank = Text::literal("");
                blank.style = style;
                blank
            }
            None => read.remove(0),
        };
        first.children.append(&mut read);
        Some(first)
    }

    fn object_form<N: Node>(&mut self, json: &N) -> Option<Text> {
        let content = self.content(json);
        // Vanilla reads all the fields, hence an exception even without content.
        let unsupported = self.unsupported;
        let children = match json.field("extra").map(Node::elements) {
            None => Vec::new(),
            Some(Some(elements)) if !elements.is_empty() => {
                elements.iter().filter_map(|e| self.component(e)).collect()
            }
            Some(_) => self.invalid("extra").unwrap_or_default(),
        };
        let style = self.style(json);
        let Some(content) = content else {
            self.unsupported = unsupported;
            self.unread_style = style;
            return None;
        };
        Some(Text {
            content,
            style,
            children,
        })
    }

    /// With `type`, that content only, even partial; otherwise the first one that can be read in
    /// full.
    fn content<N: Node>(&mut self, json: &N) -> Option<Content> {
        if let Some(kind) = json.field("type") {
            let kind = kind.text().flatten();
            let kinds = kinds::<N>();
            let Some((_, read)) = kinds
                .iter()
                .find(|(name, _)| Some(*name) == kind.as_deref())
            else {
                return self.invalid("type");
            };
            // Removing an unread argument or fallback would change the content: it is rejected.
            let unsupported = self.unsupported;
            let content = read(self, json);
            return content.filter(|_| self.unsupported == unsupported);
        }
        for (_, read) in kinds::<N>() {
            let (errors, unsupported) = (self.errors.len(), self.unsupported);
            let content = read(self, json);
            // With another error, vanilla does not read this content in full either.
            let mut new = self.errors[errors..].iter();
            if self.unsupported > unsupported
                && new.all(|error| matches!(error, ReadError::Unsupported(_)))
            {
                return None;
            }
            if content.is_some() && self.errors.len() == errors {
                return content;
            }
            self.errors.truncate(errors);
            self.unsupported = unsupported;
        }
        self.invalid("contents")
    }

    fn required_string<N: Node>(&mut self, json: &N, key: &'static str) -> Option<String> {
        match str_field(json, key) {
            Some(text) => self.free(text),
            None => self.invalid(key),
        }
    }

    fn literal<N: Node>(&mut self, json: &N) -> Option<Content> {
        let text = self.required_string(json, "text")?;
        Some(Content::Literal(text.into()))
    }

    fn keybind<N: Node>(&mut self, json: &N) -> Option<Content> {
        self.required_string(json, "keybind").map(Content::Keybind)
    }

    fn score<N: Node>(&mut self, json: &N) -> Option<Content> {
        let Some(score) = json.field("score") else {
            return self.invalid("score");
        };
        let name = self.required_string(score, "name");
        let objective = self.required_string(score, "objective");
        Some(Content::Score(Box::new(Score {
            name: name?,
            objective: objective?,
        })))
    }

    fn selector<N: Node>(&mut self, json: &N) -> Option<Content> {
        self.required_string(json, "selector")?;
        self.unsupported("selector")
    }

    fn nbt<N: Node>(&mut self, json: &N) -> Option<Content> {
        self.required_string(json, "nbt")?;
        // Without a source, vanilla does not read this content either.
        let sources = ["entity", "block", "storage"];
        if sources.iter().all(|key| str_field(json, key).is_none()) {
            return self.invalid("nbt source");
        }
        self.unsupported("nbt")
    }

    fn translation<N: Node>(&mut self, json: &N) -> Option<Content> {
        let args = match json.field("with").map(Node::elements) {
            None => Vec::new(),
            Some(Some(args)) => args.iter().filter_map(|a| self.argument(a)).collect(),
            Some(None) => self.invalid("with").unwrap_or_default(),
        };
        // A fallback of another type is ignored (`lenientOptionalFieldOf`).
        let fallback = str_field(json, "fallback").and_then(|text| self.free(text));
        Some(Content::Translate(Box::new(Translation {
            key: self.required_string(json, "translate")?.into(),
            fallback,
            args,
        })))
    }

    /// A string, boolean or number stays as is; the rest is a component.
    fn argument<N: Node>(&mut self, json: &N) -> Option<Arg> {
        if !self.in_argument
            && let Some(why) = json.unconvertible()
        {
            self.exception = Some(ReadError::Exception(why));
            return None;
        }
        if let Some(text) = json.text() {
            return Some(Arg::String(self.free(text)?.into()));
        }
        if let Some(value) = json.scalar() {
            return Some(value);
        }
        let outer = self.in_argument;
        self.in_argument = true;
        let text = self.component(json);
        self.in_argument = outer;
        Some(text?.into())
    }

    /// `Codec.INT`.
    fn int(&mut self, json: &impl Node) -> Option<i32> {
        let value = json.int()?;
        if value.is_none() {
            self.exception = Some(ReadError::Exception("number out of range"));
        }
        value
    }

    /// `object` content: the `object` field names the form, like `type`.
    fn object<N: Node>(&mut self, json: &N) -> Option<Content> {
        let info = match json.field("object") {
            None => self.either_object(json),
            Some(kind) => match kind.text().flatten().as_deref() {
                Some("atlas") => self.atlas(json),
                // Without a `player` field, vanilla reads nothing either.
                Some("player") if json.field("player").is_some() => self.unsupported("player"),
                Some("player") => self.invalid("player"),
                _ => self.invalid("object"),
            },
        };
        let fallback = json
            .field("fallback")
            .and_then(|value| self.component(value));
        let (atlas, sprite) = info?;
        Some(Content::Atlas(Box::new(Atlas {
            atlas,
            sprite,
            fallback,
        })))
    }

    /// Without an `object` field, a form is only kept if read in full.
    fn either_object<N: Node>(&mut self, json: &N) -> Option<(String, String)> {
        let errors = self.errors.len();
        let atlas = self.atlas(json);
        if atlas.is_some() && self.errors.len() == errors {
            return atlas;
        }
        if json.field("player").is_some() {
            self.errors.truncate(errors);
            return self.unsupported("player");
        }
        None
    }

    fn atlas<N: Node>(&mut self, json: &N) -> Option<(String, String)> {
        // If false, the atlas is reported and replaced by the default one.
        let atlas = self.optional(json, "atlas", |_, value| identifier(value));
        let Some(sprite) = json.field("sprite").and_then(identifier) else {
            return self.invalid("sprite");
        };
        Some((atlas.unwrap_or_else(|| DEFAULT_ATLAS.to_owned()), sprite))
    }

    /// An optional style field: if wrong, it is dropped on its own.
    fn optional<N: Node, T>(
        &mut self,
        json: &N,
        key: &'static str,
        read: impl FnOnce(&mut Self, &N) -> Option<T>,
    ) -> Option<T> {
        let value = json.field(key)?;
        let errors = self.errors.len();
        let read = read(self, value);
        if read.is_none() && self.errors.len() == errors {
            return self.invalid(key);
        }
        read
    }

    fn style<N: Node>(&mut self, json: &N) -> Option<Box<Style>> {
        let mut flag = |key| self.optional(json, key, |_, value| value.boolean());
        let (bold, italic, underlined) = (flag("bold"), flag("italic"), flag("underlined"));
        let (strikethrough, obfuscated) = (flag("strikethrough"), flag("obfuscated"));
        let style = Style {
            color: self.optional(json, "color", |_, value| color(&value.text()??)),
            shadow_color: self.optional(json, "shadow_color", Self::shadow),
            bold,
            italic,
            underlined,
            strikethrough,
            obfuscated,
            click: self.optional(json, "click_event", Self::click),
            hover: self.optional(json, "hover_event", Self::hover),
            insertion: self.optional(json, "insertion", |reader, value| {
                value.text().and_then(|text| reader.free(text))
            }),
            font: self.optional(json, "font", |_, value| identifier(value)),
        };
        (style != Style::default()).then(|| Box::new(style))
    }

    /// An ARGB integer, or four fractions in the order red, green, blue, alpha.
    fn shadow<N: Node>(&mut self, json: &N) -> Option<i32> {
        let Some(elements) = json.elements() else {
            return self.int(json);
        };
        // Wrong elements are removed and extra ones ignored (partial result).
        let channels: Vec<_> = elements.iter().filter_map(Node::float).collect();
        let &[r, g, b, a, ..] = channels.as_slice() else {
            return None;
        };
        if elements.len() != 4 {
            self.errors.push(ReadError::Invalid("shadow_color"));
        }
        // `ARGB.as8BitChannel`.
        Some([a, r, g, b].into_iter().fold(0, |color, channel| {
            color << 8 | (channel * 255.0).floor() as i32 & 0xFF
        }))
    }

    fn click<N: Node>(&mut self, json: &N) -> Option<ClickEvent> {
        let value = |key| str_field(json, key);
        let allowed = |c: char| c != '\u{a7}' && c >= ' ' && c != '\u{7f}';
        Some(match value("action")??.as_ref() {
            "open_url" => {
                let url = self.free(value("url")?)?;
                ClickEvent::OpenUrl(Some(url).filter(|url| is_web_uri(url))?)
            }
            action @ ("run_command" | "suggest_command") => {
                let command = self.free(value("command")?)?;
                let command = Some(command).filter(|command| command.chars().all(allowed))?;
                if action == "run_command" {
                    ClickEvent::RunCommand(command)
                } else {
                    ClickEvent::SuggestCommand(command)
                }
            }
            "change_page" => {
                let page = self.int(json.field("page")?);
                ClickEvent::ChangePage(page.filter(|&page| page > 0)?)
            }
            "copy_to_clipboard" => ClickEvent::CopyToClipboard(self.free(value("value")?)?),
            "show_dialog" => return self.unsupported("show_dialog"),
            "custom" => return self.unsupported("custom"),
            _ => return None,
        })
    }

    fn hover<N: Node>(&mut self, json: &N) -> Option<HoverEvent> {
        match str_field(json, "action")??.as_ref() {
            "show_text" => {
                let value = self.component(json.field("value")?)?;
                Some(HoverEvent::ShowText(Box::new(value)))
            }
            "show_entity" => {
                // All fields are read, hence an exception even without an identifier.
                let name = json.field("name").and_then(|name| self.component(name));
                let id = json.field("id").and_then(identifier);
                let uuid = self.uuid(json.field("uuid")?);
                let id = id.filter(|id| EntityType::from_name(id).is_some())?;
                Some(HoverEvent::ShowEntity(Box::new(Entity {
                    id,
                    uuid: uuid?.0,
                    name,
                })))
            }
            "show_item" => self.unsupported("show_item"),
            _ => None,
        }
    }

    /// `UUIDUtil.LENIENT_CODEC`: four integers, most significant first, or a string.
    fn uuid(&mut self, json: &impl Node) -> Option<Uuid> {
        if let Some(text) = json.text() {
            return java_uuid(&text?);
        }
        let parts = json.elements()?;
        if !parts.iter().all(|part| part.float().is_some()) {
            return None;
        }
        let mut id = 0;
        // Vanilla only converts five of them (`Util.fixedSize`).
        for (index, part) in parts.iter().take(5).enumerate() {
            let part = self.int(part)? as u32;
            if index < 4 {
                id = id << 32 | u128::from(part);
            }
        }
        if parts.len() > 4 {
            self.errors.push(ReadError::Invalid("uuid"));
        }
        (parts.len() >= 4).then_some(Uuid(id))
    }
}

/// `TextColor.parseColor`: a name, or `#` and an `Integer.parseInt` in base 16.
fn color(name: &str) -> Option<Color> {
    match name.strip_prefix('#') {
        Some(hex) => {
            let value = i32::from_str_radix(&hex_digits(hex), 16).ok()?;
            (0..=0xFF_FFFF)
                .contains(&value)
                .then(|| Color::rgb(value as u32))
        }
        None => Color::named(name),
    }
}
