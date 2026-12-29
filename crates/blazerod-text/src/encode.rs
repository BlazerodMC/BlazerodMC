//! Writing: one traversal, two outputs (`ComponentSerialization.createCodec`, `Style.Serializer`,
//! `JsonOps`, `NbtOps`).

use blazerod_nbt::{Compound, JavaString, Tag};

use crate::{Arg, ClickEvent, Content, HoverEvent, Style, Text, plain::java_float};

impl Text {
    /// The compact JSON vanilla writes (status, disconnect at login).
    pub fn to_json(&self) -> String {
        text(self)
    }

    /// The tag of the configuration and play packets, to be written with
    /// [`blazerod_nbt::write_network`].
    pub fn to_nbt(&self) -> Tag {
        text(self)
    }
}

pub(crate) trait Out: Sized {
    fn tag(value: &Tag) -> Self;
    fn string(value: &str) -> Self;
    /// Boolean or number; `value` is never `Arg::Text` or `Arg::String`.
    fn scalar(value: &Arg) -> Self;
    fn list(values: Vec<Self>) -> Self;
    fn ints(values: [i32; 4]) -> Self;
    fn map(entries: Vec<(&str, Self)>) -> Self;
}

fn text<T: Out>(value: &Text) -> T {
    if let Some(string) = value.collapsed() {
        return T::string(string);
    }
    // The fields in vanilla order: content, `extra`, style.
    let mut map = Vec::new();
    content(&value.content, &mut map);
    if !value.children.is_empty() {
        let children = value.children.iter().map(text).collect();
        map.push(("extra", T::list(children)));
    }
    if let Some(value) = value.style() {
        style(value, &mut map);
    }
    T::map(map)
}

fn content<T: Out>(value: &Content, map: &mut Vec<(&'static str, T)>) {
    match value {
        Content::Literal(value) => map.push(("text", T::string(value))),
        Content::Translate(value) => {
            map.push(("translate", T::string(&value.key)));
            if let Some(fallback) = &value.fallback {
                map.push(("fallback", T::string(fallback)));
            }
            if !value.args.is_empty() {
                let args = value.args.iter().map(|arg| match arg {
                    Arg::Text(value) => text(value),
                    Arg::String(value) => T::string(value),
                    scalar => T::scalar(scalar),
                });
                map.push(("with", T::list(args.collect())));
            }
        }
        Content::Keybind(name) => map.push(("keybind", T::string(name))),
        Content::Score(score) => {
            let inner = vec![
                ("name", T::string(&score.name)),
                ("objective", T::string(&score.objective)),
            ];
            map.push(("score", T::map(inner)));
        }
        Content::Atlas(object) => {
            if object.atlas != crate::plain::DEFAULT_ATLAS {
                map.push(("atlas", T::string(&object.atlas)));
            }
            map.push(("sprite", T::string(&object.sprite)));
            if let Some(fallback) = &object.fallback {
                map.push(("fallback", text(fallback)));
            }
        }
    }
}

fn style<T: Out>(style: &Style, map: &mut Vec<(&'static str, T)>) {
    if let Some(color) = style.color {
        map.push(("color", T::string(&color.serialize())));
    }
    if let Some(shadow) = style.shadow_color {
        map.push(("shadow_color", T::scalar(&Arg::Int(shadow))));
    }
    for (key, value) in [
        ("bold", style.bold),
        ("italic", style.italic),
        ("underlined", style.underlined),
        ("strikethrough", style.strikethrough),
        ("obfuscated", style.obfuscated),
    ] {
        if let Some(value) = value {
            map.push((key, T::scalar(&Arg::Bool(value))));
        }
    }
    if let Some(event) = &style.click {
        let (action, key, value) = match event {
            ClickEvent::OpenUrl(url) => ("open_url", "url", T::string(url)),
            ClickEvent::RunCommand(command) => ("run_command", "command", T::string(command)),
            ClickEvent::SuggestCommand(command) => {
                ("suggest_command", "command", T::string(command))
            }
            ClickEvent::ChangePage(page) => ("change_page", "page", T::scalar(&Arg::Int(*page))),
            ClickEvent::CopyToClipboard(value) => ("copy_to_clipboard", "value", T::string(value)),
        };
        // The discriminator field follows those of the event (`KeyDispatchCodec`).
        let event = vec![(key, value), ("action", T::string(action))];
        map.push(("click_event", T::map(event)));
    }
    if let Some(hover) = &style.hover {
        let (action, mut event) = match hover {
            HoverEvent::ShowText(value) => ("show_text", vec![("value", text(value))]),
            HoverEvent::ShowEntity(entity) => {
                // `UUIDUtil.CODEC`: four integers, most significant first.
                let uuid = std::array::from_fn(|i| (entity.uuid >> (96 - 32 * i)) as i32);
                let mut event = vec![("id", T::string(&entity.id)), ("uuid", T::ints(uuid))];
                if let Some(name) = &entity.name {
                    event.push(("name", text(name)));
                }
                ("show_entity", event)
            }
            HoverEvent::ShowItem(item) => {
                let mut event = vec![("id", T::string(&item.id))];
                if !item.added.is_empty() || !item.removed.is_empty() {
                    let names: Vec<String> =
                        item.removed.iter().map(|name| format!("!{name}")).collect();
                    let mut components = Vec::new();
                    for (name, value) in &item.added {
                        components.push((name.as_str(), T::tag(value)));
                    }
                    for name in &names {
                        components.push((name.as_str(), T::map(Vec::new())));
                    }
                    event.push(("components", T::map(components)));
                }
                ("show_item", event)
            }
        };
        event.push(("action", T::string(action)));
        map.push(("hover_event", T::map(event)));
    }
    if let Some(insertion) = &style.insertion {
        map.push(("insertion", T::string(insertion)));
    }
    if let Some(font) = &style.font {
        map.push(("font", T::string(font)));
    }
}

/// A value of NBT as JSON. **Deviation**: a boolean stays the number NBT holds; no text
/// with a component value is written as JSON.
fn json(tag: &Tag) -> String {
    let list = |values: Vec<String>| <String as Out>::list(values);
    match tag {
        Tag::Byte(v) => v.to_string(),
        Tag::Short(v) => v.to_string(),
        Tag::Int(v) => v.to_string(),
        Tag::Long(v) => v.to_string(),
        Tag::Float(v) => java_float(*v),
        Tag::Double(v) => java_float(*v),
        Tag::String(v) => <String as Out>::string(&v.to_string_lossy()),
        Tag::ByteArray(v) => list(v.iter().map(ToString::to_string).collect()),
        Tag::IntArray(v) => list(v.iter().map(ToString::to_string).collect()),
        Tag::LongArray(v) => list(v.iter().map(ToString::to_string).collect()),
        Tag::List(v) => list(v.iter().map(json).collect()),
        Tag::Compound(v) => {
            let entries = v.iter().map(|(key, value)| {
                let key = <String as Out>::string(&key.to_string_lossy());
                format!("{key}:{}", json(value))
            });
            format!("{{{}}}", entries.collect::<Vec<_>>().join(","))
        }
    }
}

/// JSON written directly, with the escapes of Gson without `htmlEscaping`.
impl Out for String {
    fn tag(value: &Tag) -> Self {
        json(value)
    }

    fn string(value: &str) -> Self {
        let quoted = serde_json::to_string(value).expect("a string can always be written");
        // Gson also escapes these two separators, which serde_json leaves as they are.
        quoted
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029")
    }

    fn scalar(value: &Arg) -> Self {
        match *value {
            Arg::Bool(v) => v.to_string(),
            Arg::Byte(v) => v.to_string(),
            Arg::Short(v) => v.to_string(),
            Arg::Int(v) => v.to_string(),
            Arg::Long(v) => v.to_string(),
            // Like Gson, `NaN` and `Infinity` are written as is.
            Arg::Float(v) => java_float(v),
            Arg::Double(v) => java_float(v),
            Arg::Text(_) | Arg::String(_) => unreachable!("written by `text` or `string`"),
        }
    }

    fn list(values: Vec<Self>) -> Self {
        format!("[{}]", values.join(","))
    }

    fn ints(values: [i32; 4]) -> Self {
        Self::list(values.map(|v| v.to_string()).into())
    }

    fn map(entries: Vec<(&str, Self)>) -> Self {
        let entries = entries.into_iter();
        let entries: Vec<_> = entries
            .map(|(key, value)| format!("\"{key}\":{value}"))
            .collect();
        format!("{{{}}}", entries.join(","))
    }
}

impl Out for Tag {
    fn tag(value: &Tag) -> Self {
        value.clone()
    }

    fn string(value: &str) -> Self {
        Tag::String(value.into())
    }

    fn scalar(value: &Arg) -> Self {
        match *value {
            Arg::Bool(v) => Tag::Byte(v.into()),
            Arg::Byte(v) => Tag::Byte(v),
            Arg::Short(v) => Tag::Short(v),
            Arg::Int(v) => Tag::Int(v),
            Arg::Long(v) => Tag::Long(v),
            Arg::Float(v) => Tag::Float(v),
            Arg::Double(v) => Tag::Double(v),
            Arg::Text(_) | Arg::String(_) => unreachable!("written by `text` or `string`"),
        }
    }

    fn list(values: Vec<Self>) -> Self {
        Tag::List(values)
    }

    fn ints(values: [i32; 4]) -> Self {
        Tag::IntArray(values.into())
    }

    /// Vanilla writes the keys in the order of its `HashMap`: buckets of a table of 16, or of 32
    /// beyond 12 entries, then insertion order within a bucket.
    fn map(mut entries: Vec<(&str, Self)>) -> Self {
        let mask = if entries.len() > 12 { 31 } else { 15 };
        entries.sort_by_key(|(key, _)| {
            let hash = key
                .bytes()
                .fold(0_u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into()));
            (hash ^ (hash >> 16)) & mask
        });
        let mut compound = Compound::new();
        for (key, value) in entries {
            compound.insert(JavaString::from(key), value);
        }
        Tag::Compound(compound)
    }
}
