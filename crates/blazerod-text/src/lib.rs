//! Text components, from `net.minecraft.network.chat` (26.4.1).
//!
//! JSON ([`Text::to_json`]) and NBT ([`Text::to_nbt`]) writing through one walk, reading of
//! both ([`Text::from_json`], [`Text::from_nbt`]) through another, and plain text
//! ([`Text::plain`]).

use std::borrow::Cow;

mod decode;
mod encode;
mod java;
pub mod json;
mod node;
mod plain;
mod url;

pub use decode::ReadError;
pub use java::{decimal_digit, java_uuid};
pub use url::is_web_uri;

/// The English format of the message `key`, the places of its arguments in it. For tests and
/// tools: a text a client or a file gives may name any key, and goes through [`Text::plain`].
///
/// # Panics
///
/// If there is no such message.
#[must_use]
#[track_caller]
pub fn english_format(key: &str) -> &'static str {
    plain::english(key).unwrap_or_else(|| panic!("no message {key}"))
}

/// The English message of `key` with `args` in its places, as the log shows it.
///
/// # Panics
///
/// If there is no such message, or if it does not have as many places as `args`.
#[must_use]
#[track_caller]
pub fn english_message(key: &str, args: &[&str]) -> String {
    let format = english_format(key);
    let places = plain::places(format);
    assert_eq!(args.len(), places, "arguments of {key}: {format}");
    let text = Text::translatable(key.to_owned());
    let args = args.iter().map(|&arg| Text::literal(arg.to_owned()));
    args.fold(text, Text::arg).plain()
}

/// A component: its content, its style and the components that follow it.
#[derive(Debug, Clone)]
pub struct Text {
    pub content: Content,
    /// Box absent for a text without style, the common case.
    style: Option<Box<Style>>,
    /// `extra` field: they inherit the style of their parent.
    pub children: Vec<Text>,
}

/// An absent style and an empty style are equal.
impl PartialEq for Text {
    fn eq(&self, other: &Self) -> bool {
        self.content == other.content
            && self.style() == other.style()
            && self.children == other.children
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Literal(Cow<'static, str>),
    Translate(Box<Translation>),
    Keybind(String),
    Score(Box<Score>),
    Atlas(Box<Atlas>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Translation {
    pub key: Cow<'static, str>,
    pub fallback: Option<String>,
    pub args: Vec<Arg>,
}

/// Argument of a translation. The type of a number is kept: it sets its NBT tag. A component
/// reducible to a string is a `String`, as in vanilla.
#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Text(Box<Text>),
    String(Cow<'static, str>),
    Bool(bool),
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    /// Name or selector, resolved by commands.
    pub name: String,
    pub objective: String,
}

/// Sprite of an atlas (`object` content).
#[derive(Debug, Clone, PartialEq)]
pub struct Atlas {
    /// Full identifiers, `namespace:path`.
    pub atlas: String,
    pub sprite: String,
    pub fallback: Option<Text>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Style {
    pub color: Option<Color>,
    /// ARGB; 0 removes the shadow.
    pub shadow_color: Option<i32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underlined: Option<bool>,
    pub strikethrough: Option<bool>,
    pub obfuscated: Option<bool>,
    pub click: Option<ClickEvent>,
    pub hover: Option<HoverEvent>,
    pub insertion: Option<String>,
    /// Full identifier, `namespace:path`.
    pub font: Option<String>,
}

/// Named or RGB color: vanilla rewrites each one in its original form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    rgb: u32,
    named: bool,
}

macro_rules! colors {
    ($($constant:ident $name:literal $rgb:literal)*) => {
        impl Color {
            $(pub const $constant: Color = Color { rgb: $rgb, named: true };)*
            const NAMED: [(&'static str, Color); 16] = [$(($name, Color::$constant)),*];
        }
    };
}

colors! {
    BLACK "black" 0x000000 DARK_BLUE "dark_blue" 0x0000AA DARK_GREEN "dark_green" 0x00AA00
    DARK_AQUA "dark_aqua" 0x00AAAA DARK_RED "dark_red" 0xAA0000
    DARK_PURPLE "dark_purple" 0xAA00AA GOLD "gold" 0xFFAA00 GRAY "gray" 0xAAAAAA
    DARK_GRAY "dark_gray" 0x555555 BLUE "blue" 0x5555FF GREEN "green" 0x55FF55
    AQUA "aqua" 0x55FFFF RED "red" 0xFF5555 LIGHT_PURPLE "light_purple" 0xFF55FF
    YELLOW "yellow" 0xFFFF55 WHITE "white" 0xFFFFFF
}

impl Color {
    /// `#RRGGBB` color; the high byte is ignored.
    pub const fn rgb(rgb: u32) -> Self {
        let rgb = rgb & 0xFF_FFFF;
        Self { rgb, named: false }
    }

    /// One of the 16 named colors.
    pub fn named(name: &str) -> Option<Self> {
        let found = Self::NAMED.iter().find(|(known, _)| *known == name);
        found.map(|(_, color)| *color)
    }

    pub fn value(self) -> u32 {
        self.rgb
    }

    fn serialize(self) -> Cow<'static, str> {
        match Self::NAMED.iter().find(|(_, color)| *color == self) {
            Some((name, _)) => Cow::Borrowed(name),
            None => Cow::Owned(format!("#{:06X}", self.rgb)),
        }
    }
}

/// `open_file` is rejected by vanilla; `show_dialog` and `custom` are not handled.
#[derive(Debug, Clone, PartialEq)]
pub enum ClickEvent {
    OpenUrl(String),
    RunCommand(String),
    SuggestCommand(String),
    ChangePage(i32),
    CopyToClipboard(String),
}

/// A `show_item` is written, but not read.
#[derive(Debug, Clone, PartialEq)]
pub enum HoverEvent {
    ShowText(Box<Text>),
    ShowEntity(Box<Entity>),
    ShowItem(Box<Item>),
}

/// `ItemStackTemplate` of one item.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// `namespace:path`.
    pub id: String,
    /// The components given to the item, `namespace:path` and value as its codec writes it.
    pub added: Vec<(String, blazerod_nbt::Tag)>,
    /// The components taken off, `namespace:path`.
    pub removed: Vec<String>,
}

/// `HoverEvent.EntityTooltipInfo`.
#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    /// Entity type, `namespace:path`.
    pub id: String,
    pub uuid: u128,
    pub name: Option<Text>,
}

impl Text {
    pub fn literal(text: impl Into<Cow<'static, str>>) -> Self {
        Content::Literal(text.into()).into()
    }

    /// Translation by the client; arguments are added with [`Text::arg`].
    pub fn translatable(key: impl Into<Cow<'static, str>>) -> Self {
        Content::Translate(Box::new(Translation {
            key: key.into(),
            fallback: None,
            args: Vec::new(),
        }))
        .into()
    }

    /// Adds an argument. Reserved for translations.
    pub fn arg(mut self, arg: impl Into<Arg>) -> Self {
        if let Some(translation) = self.translation_mut() {
            translation.args.push(arg.into());
        }
        self
    }

    /// Format shown by a client that does not know the key. Reserved for translations.
    pub fn fallback(mut self, fallback: impl Into<String>) -> Self {
        if let Some(translation) = self.translation_mut() {
            translation.fallback = Some(fallback.into());
        }
        self
    }

    fn translation_mut(&mut self) -> Option<&mut Translation> {
        debug_assert!(
            matches!(self.content, Content::Translate(_)),
            "`arg` and `fallback` require a translation"
        );
        match &mut self.content {
            Content::Translate(translation) => Some(translation),
            _ => None,
        }
    }

    pub fn append(mut self, child: impl Into<Text>) -> Self {
        self.children.push(child.into());
        self
    }

    /// The style, if not empty.
    pub fn style(&self) -> Option<&Style> {
        self.style
            .as_deref()
            .filter(|style| **style != Style::default())
    }

    pub fn style_mut(&mut self) -> &mut Style {
        self.style.get_or_insert_default()
    }

    pub fn color(mut self, color: Color) -> Self {
        self.style_mut().color = Some(color);
        self
    }

    pub fn bold(mut self) -> Self {
        self.style_mut().bold = Some(true);
        self
    }

    pub fn italic(mut self) -> Self {
        self.style_mut().italic = Some(true);
        self
    }

    /// The text, if it reduces to a string (`Component.tryCollapseToString`).
    fn collapsed(&self) -> Option<&Cow<'static, str>> {
        match &self.content {
            Content::Literal(text) if self.children.is_empty() && self.style().is_none() => {
                Some(text)
            }
            _ => None,
        }
    }
}

impl From<Content> for Text {
    fn from(content: Content) -> Self {
        Self {
            content,
            style: None,
            children: Vec::new(),
        }
    }
}

impl From<&'static str> for Text {
    fn from(text: &'static str) -> Self {
        Self::literal(text)
    }
}

impl From<String> for Text {
    fn from(text: String) -> Self {
        Self::literal(text)
    }
}

impl From<Text> for Arg {
    fn from(text: Text) -> Self {
        match text.collapsed() {
            Some(string) => Arg::String(string.clone()),
            None => Arg::Text(Box::new(text)),
        }
    }
}

macro_rules! arg_from {
    ($($type:ty => $variant:ident)*) => {
        $(impl From<$type> for Arg {
            fn from(value: $type) -> Self {
                Arg::$variant(value.into())
            }
        })*
    };
}

arg_from! {
    &'static str => String
    String => String
    bool => Bool
    i8 => Byte
    i16 => Short
    i32 => Int
    i64 => Long
    f32 => Float
    f64 => Double
}
