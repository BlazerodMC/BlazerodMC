//! What a command reads of a component (`DataComponentType.codecOrThrow().parse`): the value,
//! or all that the codec finds wrong with it, in the words of DataFixerUpper. Where the file
//! reading of [`super::stack_nbt`] drops what it cannot read, this refuses the whole value.
//!
//! Only the components of one value are read so far, the enchantments and the potion: the
//! other records and lists are [`Refusal::Unsupported`].
//!
//! **Deviations**: the error of a `custom_data` written as a string which is not SNBT names
//! vanilla's message by its key, which this server cannot translate; a repeated enchantment is
//! named by its identifier alone.

use blazerod_data::{BlockEntityType, DataComponentType as Kind, MobEffect, Potion, Registry};
use blazerod_nbt::{Compound, JavaString, Tag, snbt};

use super::Component;
use super::schema::{Range, Schema, schema};
use super::value::{boolean, within};
use crate::Identifier;

/// How deep the lists and compounds of a value given to a command may nest. **Deviation**:
/// vanilla has no bound. Reading it takes about 2 KiB of stack a level in debug, the thread
/// of the commands has 1 MiB on Windows, and a deeper `custom_data` would make the player
/// file unreadable.
pub const MAX_VALUE_DEPTH: usize = 128;

/// Why a command cannot take a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Vanilla refuses it, with this message.
    Invalid(String),
    /// This server does not read the component yet, or cannot send the value.
    Unsupported,
}

impl Component {
    /// The component `kind` as a command writes it.
    pub fn parse(kind: Kind, tag: &Tag) -> Result<Self, Refusal> {
        let text;
        let tag = match (kind, tag) {
            (Kind::CUSTOM_DATA, Tag::Compound(_)) => tag,
            (Kind::BLOCK_ENTITY_DATA, Tag::Compound(found)) => {
                typed(tag, found)?;
                tag
            }
            (Kind::CUSTOM_DATA | Kind::BLOCK_ENTITY_DATA, _) => {
                text = flattened(tag).map_err(Refusal::Invalid)?;
                if let (Kind::BLOCK_ENTITY_DATA, Tag::Compound(found)) = (kind, &text) {
                    typed(&text, found)?;
                }
                &text
            }
            _ => {
                refuse(kind, tag)?;
                tag
            }
        };
        Self::from_nbt(kind, tag).ok_or(Refusal::Unsupported)
    }
}

/// The `id` of a `TypedEntityData`, which names a type of block entity.
fn typed(tag: &Tag, found: &Compound) -> Result<(), Refusal> {
    let Some(id) = found.get("id") else {
        let message = format!("Expected 'id' field in {}", snbt::to_string(tag));
        return Err(Refusal::Invalid(message));
    };
    let id = identifier(id).map_err(Refusal::Invalid)?;
    if BlockEntityType::from_name(id.as_str()).is_some() {
        return Ok(());
    }
    Err(Refusal::Invalid(format!(
        "Unknown registry key in ResourceKey[minecraft:root / minecraft:block_entity_type]: {}",
        id.as_str()
    )))
}

/// `COMPOUND_TAG_CODEC` given something else than a compound: a string of SNBT.
fn flattened(tag: &Tag) -> Result<Tag, String> {
    let second = match tag {
        Tag::String(text) => {
            let units: Vec<u16> = text.units().collect();
            match snbt::parse_argument_within(&units, 0, MAX_VALUE_DEPTH) {
                Ok((value, end)) => {
                    let rest = units[end..].iter();
                    let trailing = rest.skip_while(|&&u| snbt::is_whitespace(u)).count();
                    match value {
                        _ if trailing > 0 => located(&units, units.len() - trailing, TRAILING),
                        Tag::Compound(_) => return Ok(value),
                        other => {
                            format!("Expected compound tag, got {}", snbt::to_string(&other))
                        }
                    }
                }
                Err(error) => located(&units, error.cursor, error.key),
            }
        }
        _ => "Not a string".to_owned(),
    };
    let first = format!("Not a compound tag: {}", snbt::to_string(tag));
    Err(either(&first, &second))
}

const TRAILING: &str = "argument.nbt.trailing";

/// `CommandSyntaxException.getMessage`, the message itself left to its key.
fn located(input: &[u16], cursor: usize, key: &str) -> String {
    let cursor = cursor.min(input.len());
    let dots = if cursor > 10 { "..." } else { "" };
    let context = String::from_utf16_lossy(&input[cursor.saturating_sub(10)..cursor]);
    format!("{key} at position {cursor}: {dots}{context}<--[HERE]")
}

fn either(first: &str, second: &str) -> String {
    format!("Failed to parse either. First: {first}; Second: {second}")
}

/// Errors are met in order, DataFixerUpper joins them from the last.
fn joined(mut errors: Vec<String>) -> Result<(), String> {
    if errors.is_empty() {
        return Ok(());
    }
    errors.reverse();
    Err(errors.join("; "))
}

/// Refuses what the codec of `kind` refuses.
fn refuse(kind: Kind, tag: &Tag) -> Result<(), Refusal> {
    let invalid = Refusal::Invalid;
    let int = |min, max| refuse_int(tag, min, max).map_err(invalid);
    match kind {
        Kind::MAX_STACK_SIZE => int(1, 99),
        Kind::MAX_DAMAGE => int(1, i32::MAX),
        Kind::DAMAGE | Kind::REPAIR_COST => int(0, i32::MAX),
        Kind::UNBREAKABLE => map(tag).map(drop).map_err(invalid),
        Kind::ENCHANTMENT_GLINT_OVERRIDE => number(boolean(tag)).map_err(invalid),
        Kind::ITEM_MODEL => identifier(tag).map(drop).map_err(invalid),
        // What is in a text is for the caller, which knows text components.
        Kind::CUSTOM_NAME | Kind::ITEM_NAME => text_shape(tag).map_err(invalid),
        // Read whole by [`Component::from_nbt`].
        Kind::WRITABLE_BOOK_CONTENT | Kind::WRITTEN_BOOK_CONTENT => {
            map(tag).map(drop).map_err(invalid)
        }
        // Read whole by [`Component::from_nbt`]; a name alone is one.
        Kind::PROFILE => profile(tag).map_err(invalid),
        Kind::LORE => {
            let lines = super::value::elements(tag).ok_or_else(|| "Not a list".to_owned());
            let lines: Vec<_> = lines.map_err(invalid)?.collect();
            if lines.len() > super::MAX_LORE {
                let message = format!("List is too long: {}, expected range [0-256]", lines.len());
                return Err(invalid(message));
            }
            let mut lines = lines.iter();
            lines.try_for_each(|line| text_shape(line)).map_err(invalid)
        }
        Kind::ENCHANTMENTS | Kind::STORED_ENCHANTMENTS => enchantments(tag).map_err(invalid),
        Kind::POTION_CONTENTS => potion_contents(tag),
        Kind::SUSPICIOUS_STEW_EFFECTS => stew_effects(tag),
        _ => match schema(kind).ok_or(Refusal::Unsupported)? {
            Schema::VarInt(min, max) => int(*min, *max),
            Schema::Int => number(tag.as_int()).map_err(invalid),
            Schema::Float(range) => float(tag, *range).map_err(invalid),
            Schema::Bool => number(boolean(tag)).map_err(invalid),
            Schema::Id => identifier(tag).map(drop).map_err(invalid),
            Schema::Enum(names, _) => {
                let name = string(tag).map_err(invalid)?;
                let known = names.contains(&name.as_str());
                known
                    .then_some(())
                    .ok_or_else(|| invalid(format!("Unknown element name: {name}")))
            }
            Schema::Holder(registry) => holder(registry, tag).map_err(invalid),
            Schema::Rgb => rgb(tag).map_err(invalid),
            Schema::NbtUnit | Schema::Record([]) => map(tag).map(drop).map_err(invalid),
            _ => Err(Refusal::Unsupported),
        },
    }
}

/// `ResolvableProfile.CODEC`, for the name which it refuses, in vanilla's words: the two
/// forms of `withAlternative`, the record tried as a whole profile and as a part of one.
fn profile(tag: &Tag) -> Result<(), String> {
    match tag {
        Tag::String(name) => bad_name(name).map_or(Ok(()), |error| {
            let first = format!("Not a map: {}", snbt::to_string(tag));
            Err(either(&first, &error))
        }),
        Tag::Compound(data) => {
            let Some(Tag::String(name)) = data.get("name") else {
                return Ok(());
            };
            bad_name(name).map_or(Ok(()), |error| {
                let mut first = format!("{error}; {error}");
                if data.get("id").is_none() {
                    first = format!("{first}; No key id in MapLike[{}]", snbt::to_string(tag));
                }
                Err(either(&first, "Not a string"))
            })
        }
        _ => Err("Not a profile".to_owned()),
    }
}

/// `ExtraCodecs.PLAYER_NAME`.
fn bad_name(name: &JavaString) -> Option<String> {
    let text = name.to_string_lossy();
    let length = name.units().count();
    if length > 16 {
        let message = format!("String \"{text}\" is too long: {length}, expected range [0-16]");
        return Some(message);
    }
    let visible = name.units().all(|unit| (33..127).contains(&unit));
    (!visible).then(|| format!("Player name contained disallowed characters: '{text}'"))
}

/// A string, a record or a list of them.
fn text_shape(tag: &Tag) -> Result<(), String> {
    match tag {
        Tag::String(_) | Tag::Compound(_) | Tag::List(_) => Ok(()),
        _ => Err("Not a string".to_owned()),
    }
}

fn number<T>(found: Option<T>) -> Result<(), String> {
    found.map(drop).ok_or_else(|| "Not a number".to_owned())
}

/// `ExtraCodecs.intRange`, `POSITIVE_INT` and `NON_NEGATIVE_INT`.
fn refuse_int(tag: &Tag, min: i32, max: i32) -> Result<(), String> {
    let value = tag.as_int().ok_or("Not a number")?;
    if (min..=max).contains(&value) {
        return Ok(());
    }
    Err(match (min, max) {
        (0, i32::MAX) => format!("Value must be non-negative: {value}"),
        (1, i32::MAX) => format!("Value must be positive: {value}"),
        _ => format!("Value must be within range [{min};{max}]: {value}"),
    })
}

fn float(tag: &Tag, range: Range) -> Result<(), String> {
    let value = tag.as_float().ok_or("Not a number")?;
    if within(range, value) {
        return Ok(());
    }
    let shown = snbt::java_float(value);
    Err(match range {
        Range::Closed(0.0, f32::MAX) => format!("Value must be non-negative: {shown}"),
        Range::Closed(min, max) => {
            let (min, max) = (snbt::java_float(min), snbt::java_float(max));
            format!("Value must be within range [{min};{max}]: {shown}")
        }
        _ => format!("Value must be positive: {shown}"),
    })
}

fn map(tag: &Tag) -> Result<&Compound, String> {
    match tag {
        Tag::Compound(map) => Ok(map),
        _ => Err(format!("Not a map: {}", snbt::to_string(tag))),
    }
}

fn string(tag: &Tag) -> Result<String, String> {
    match tag {
        Tag::String(text) => Ok(text.to_string_lossy()),
        _ => Err("Not a string".to_owned()),
    }
}

/// `Identifier.read`.
fn location(text: &str) -> Result<Identifier, String> {
    Identifier::parse(text).map_err(|_| {
        let (namespace, path) = text.split_once(':').unwrap_or(("", text));
        let namespace = match namespace {
            "" => "minecraft",
            namespace => namespace,
        };
        // A namespace which alone is refused.
        let found = if Identifier::parse(&format!("{namespace}:a")).is_err() {
            "[a-z0-9_.-] character in namespace of identifier"
        } else {
            "[a-z0-9/._-] character in path of location"
        };
        let reason = escape_java(&format!("Non {found}: {namespace}:{path}"));
        format!("Not a valid resource location: {text} {reason}")
    })
}

/// `StringEscapeUtils.escapeJava`, which `IdentifierException` passes its message through.
fn escape_java(text: &str) -> String {
    let mut out = String::new();
    for unit in text.encode_utf16() {
        match unit {
            0x8 => out.push_str("\\b"),
            0x9 => out.push_str("\\t"),
            0xa => out.push_str("\\n"),
            0xc => out.push_str("\\f"),
            0xd => out.push_str("\\r"),
            0x22 => out.push_str("\\\""),
            0x5c => out.push_str("\\\\"),
            0x20..=0x7e => out.push(char::from(unit as u8)),
            other => out.push_str(&format!("\\u{other:04X}")),
        }
    }
    out
}

fn identifier(tag: &Tag) -> Result<Identifier, String> {
    location(&string(tag)?)
}

/// `RegistryFixedCodec`.
fn holder(registry: &Registry, tag: &Tag) -> Result<(), String> {
    let id = identifier(tag)?;
    if registry.id(id.as_str()).is_some() {
        return Ok(());
    }
    Err(format!(
        "Failed to get element {} from registry {}",
        id.as_str(),
        registry.name
    ))
}

/// `RGB_COLOR_CODEC`: a number, or three in a list.
fn rgb(tag: &Tag) -> Result<(), String> {
    if tag.as_int().is_some() {
        return Ok(());
    }
    let Some(elements) = super::value::elements(tag) else {
        let second = format!("Not a list: {}", snbt::to_string(tag));
        return Err(either("Not a number", &second));
    };
    let mut errors = Vec::new();
    let mut channels = 0;
    for element in elements {
        match element.as_float() {
            Some(_) => channels += 1,
            None => errors.push("Not a number".to_owned()),
        }
    }
    let mut message = joined(errors).err();
    if channels != 3 {
        let size = "Input is not a list of 3 elements";
        message = Some(match message {
            Some(before) => format!("{before}; {size}"),
            None => size.to_owned(),
        });
    }
    match message {
        None => Ok(()),
        // Without three numbers there is nothing to keep: `either` then tells both.
        Some(second) if channels < 3 => Err(either("Not a number", &second)),
        Some(second) => Err(second),
    }
}

/// `SuspiciousStewEffects.CODEC`: a list whose entries each name an effect. Only the error of
/// an unknown effect is told apart yet.
fn stew_effects(tag: &Tag) -> Result<(), Refusal> {
    let Tag::List(entries) = tag else {
        return Err(Refusal::Unsupported);
    };
    for entry in entries {
        let id = map(entry).ok().and_then(|entry| entry.get("id"));
        let id = id.ok_or(Refusal::Unsupported)?;
        holder(&MobEffect::REGISTRY, id).map_err(Refusal::Invalid)?;
    }
    Ok(())
}

/// `PotionContents.CODEC`: a record, or the potion alone. The effects of `custom_effects`
/// are not read yet.
fn potion_contents(tag: &Tag) -> Result<(), Refusal> {
    let Tag::Compound(record) = tag else {
        let first = format!("Not a map: {}", snbt::to_string(tag));
        return potion(tag).map_err(|second| Refusal::Invalid(either(&first, &second)));
    };
    if record.get("custom_effects").is_some() {
        return Err(Refusal::Unsupported);
    }
    let errors = [
        record.get("potion").map(potion),
        record
            .get("custom_color")
            .map(|color| number(color.as_int())),
        record.get("custom_name").map(|name| string(name).map(drop)),
    ];
    let errors = errors.into_iter().flatten().filter_map(Result::err);
    joined(errors.collect()).map_err(Refusal::Invalid)
}

/// `Potion.CODEC`, the registry's own.
fn potion(tag: &Tag) -> Result<(), String> {
    let id = identifier(tag)?;
    if Potion::REGISTRY.id(id.as_str()).is_some() {
        return Ok(());
    }
    Err(format!(
        "Unknown registry key in ResourceKey[minecraft:root / minecraft:potion]: {}",
        id.as_str()
    ))
}

/// `ItemEnchantments.CODEC`, an `unboundedMap`.
fn enchantments(tag: &Tag) -> Result<(), String> {
    let levels = map(tag)?;
    // The order of the `HashMap` of a `CompoundTag`: by bucket, then as inserted.
    // It doubles once three quarters full.
    let mut buckets = 16_usize;
    while levels.len() > buckets / 4 * 3 {
        buckets *= 2;
    }
    let mut entries: Vec<_> = levels.iter().collect();
    entries.sort_by_key(|(key, _)| {
        let hash = key.units().fold(0_u32, |hash, unit| {
            hash.wrapping_mul(31).wrapping_add(unit.into())
        });
        (hash ^ hash >> 16) as usize & (buckets - 1)
    });
    let registry = &blazerod_data::synced::ENCHANTMENT.registry;
    let mut errors = Vec::new();
    let mut read: Vec<String> = Vec::new();
    let mut failed = Compound::new();
    for (key, level) in entries {
        let name = key.to_string_lossy();
        let found = location(&name).and_then(|id| {
            let id = id.as_str().to_owned();
            holder(registry, &Tag::String(id.as_str().into())).map(|()| id)
        });
        let level_found = level.as_int();
        let refused = match level_found {
            None => Some("Not a number".to_owned()),
            Some(v) if !(1..=255).contains(&v) => {
                Some(format!("Value {v} outside of range [1:255]"))
            }
            Some(_) => None,
        };
        let whole = found.is_ok() && refused.is_none();
        match found {
            Ok(id) if refused.is_none() && read.contains(&id) => {
                errors.push(format!("Duplicate entry for key: '{id}'"));
                failed.insert(key.clone(), level.clone());
            }
            Ok(id) if refused.is_none() => read.push(id),
            Ok(_) => {}
            Err(error) => errors.push(error),
        }
        errors.extend(refused);
        if !whole {
            failed.insert(key.clone(), level.clone());
        }
    }
    joined(errors).map_err(|errors| {
        let failed = snbt::to_string(&Tag::Compound(failed));
        format!("{errors} missed input: {failed}")
    })
}
