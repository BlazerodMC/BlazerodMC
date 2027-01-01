//! The value of a component described by [`super::schema`], in all three directions: read
//! from the file NBT (`DataComponentPatch.CODEC`), written to and read from the network
//! (`DataComponentPatch.STREAM_CODEC`), rewritten as NBT.
//!
//! Reading the file follows the partial results of DataFixerUpper, which vanilla keeps for
//! the inventory: an unreadable optional field takes its default value, an unreadable list
//! element is dropped, an unreadable required field loses the whole value.

use std::borrow::Cow;

use blazerod_data::{DataComponentType, MobEffect, Potion, Registry, synced};
use blazerod_nbt::{Compound, JavaString, Tag};

use super::Budget;
use super::schema::{CONTAINER_SLOTS, Field, Ids, Presence, Range, SOUNDS, Schema, schema};
use super::{ItemStack, stack_nbt};
use crate::types::MAX_STRING_LENGTH;
use crate::{BlockPos, Decode, Encode, Error, Identifier, McString, Reader, VarInt};

/// The most effects one effect may hide, one inside the other. Vanilla has no bound on the
/// network; each is a level of NBT, of which it reads 512, the item around them included.
const MAX_HIDDEN_EFFECTS: usize = 256;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A number, an enum id or the id of a registry entry.
    Int(i32),
    Float(f32),
    Bool(bool),
    Text(JavaString),
    /// An identifier; for a set of entries, the name of a tag.
    Id(Identifier),
    List(Vec<Value>),
    /// The fields in network order, `None` for an absent optional one.
    Record(Vec<Option<Value>>),
    /// A stack held by a component (`ItemStackTemplate`), `None` for an empty container slot.
    Stack(Option<Box<ItemStack>>),
}

impl Value {
    /// The value of the component `kind` as written in a file. `None` if vanilla drops it, if
    /// the component is not described, or if the value cannot be written to the network.
    #[must_use]
    pub fn from_nbt(kind: DataComponentType, tag: &Tag) -> Option<Self> {
        let value = Self::read_nbt(kind, tag, 0)?;
        // A string that is too long would make the whole packet fail.
        value.encode(kind, &mut Vec::new()).ok()?;
        Some(value)
    }

    /// [`Self::from_nbt`] inside `depth` stacks, without checking that it can be written.
    pub(super) fn read_nbt(kind: DataComponentType, tag: &Tag, depth: u8) -> Option<Self> {
        read(schema(kind)?, tag, depth)
    }

    /// The NBT vanilla would write, `None` if it refuses to write it: the value is outside the
    /// bounds of the file. Vanilla then also refuses the stack of a client
    /// (`validatedStreamCodec`).
    #[must_use]
    pub fn to_nbt(&self, kind: DataComponentType) -> Option<Tag> {
        write(schema(kind)?, self)
    }

    /// The value alone, without the type.
    pub(super) fn encode(&self, kind: DataComponentType, out: &mut Vec<u8>) -> Result<(), Error> {
        encode(described(kind)?, self, out)
    }

    pub(super) fn decode(
        kind: DataComponentType,
        reader: &mut Reader,
        budget: &mut Budget,
    ) -> Result<Self, Error> {
        decode(described(kind)?, reader, budget)
    }
}

fn described(kind: DataComponentType) -> Result<&'static Schema, Error> {
    schema(kind).ok_or(Error::UnknownVariant(kind.id().into()))
}

pub(super) fn boolean(tag: &Tag) -> Option<bool> {
    Some(match tag {
        Tag::Byte(v) => *v != 0,
        Tag::Short(v) => *v != 0,
        Tag::Int(v) => *v != 0,
        Tag::Long(v) => *v != 0,
        Tag::Float(v) => *v != 0.0,
        Tag::Double(v) => *v != 0.0,
        _ => return None,
    })
}

fn string(tag: &Tag) -> Option<&JavaString> {
    match tag {
        Tag::String(value) => Some(value),
        _ => None,
    }
}

/// The elements of a list, number arrays included (`CollectionTag`), one at a time: a large
/// array is not copied into tags first.
pub(super) fn elements(tag: &Tag) -> Option<Box<dyn Iterator<Item = Cow<'_, Tag>> + '_>> {
    fn owned<'a, T: Copy>(
        array: &'a [T],
        tag: fn(T) -> Tag,
    ) -> Box<dyn Iterator<Item = Cow<'a, Tag>> + 'a> {
        Box::new(array.iter().map(move |&v| Cow::Owned(tag(v))))
    }
    Some(match tag {
        Tag::List(list) => Box::new(list.iter().map(Cow::Borrowed)),
        Tag::ByteArray(array) => owned(array, Tag::Byte),
        Tag::IntArray(array) => owned(array, Tag::Int),
        Tag::LongArray(array) => owned(array, Tag::Long),
        _ => return None,
    })
}

/// `Float.compareTo` against finite bounds: NaN is above everything, -0.0 below 0.0.
pub(super) fn within(range: Range, value: f32) -> bool {
    let at_least = |min: f32| !value.is_nan() && value.total_cmp(&min).is_ge();
    let at_most = |max: f32| !value.is_nan() && value.total_cmp(&max).is_le();
    match range {
        Range::Any => true,
        Range::Closed(min, max) => at_least(min) && at_most(max),
        Range::Positive => value > 0.0 && at_most(f32::MAX),
    }
}

/// `ARGB.colorFromFloat(1, r, g, b)`.
fn color(channels: [f32; 3]) -> i32 {
    let channel = |v: f32| (v * 255.0).floor() as i32 & 0xff;
    let [r, g, b] = channels.map(channel);
    -0x100_0000 | r << 16 | g << 8 | b
}

/// A registry entry named by its identifier.
fn entry(registry: &Registry, tag: &Tag) -> Option<Value> {
    let id = registry.id(Identifier::from_nbt(tag)?.as_str())?;
    Some(Value::Int(id.into()))
}

fn has_tag(registry: &Registry, name: &str) -> bool {
    let tags = synced::TAGS.iter().find(|t| t.registry == registry.name);
    tags.is_some_and(|t| t.tags.iter().any(|&(tag, _)| tag == name))
}

/// Decodes a tag, partial result included.
fn read(schema: &Schema, tag: &Tag, depth: u8) -> Option<Value> {
    Some(match schema {
        Schema::VarInt(min, max) => Value::Int(tag.as_int().filter(|v| (min..=max).contains(&v))?),
        Schema::CheckedPositive => Value::Int(tag.as_int().filter(|&v| v > 0)?),
        Schema::Int => Value::Int(tag.as_int()?),
        Schema::BlockPos => {
            let at: Vec<i32> = elements(tag)?.filter_map(|t| t.as_int()).collect();
            let at = <[i32; 3]>::try_from(at).ok()?;
            Value::List(at.into_iter().map(Value::Int).collect())
        }
        // The low byte, whatever the number.
        Schema::UnsignedByte => Value::Int((tag.as_int()? as u8).into()),
        Schema::ListOfAtMost(most, of) => {
            let entries = elements(tag)?.filter_map(|t| read(of, &t, depth));
            Value::List(entries.take(*most).collect())
        }
        Schema::Effect(hidden) => read_effect(tag, *hidden)?,
        Schema::Potion(record) => match tag {
            Tag::String(_) => Value::Record(vec![
                Some(entry(&Potion::REGISTRY, tag)?),
                None,
                Some(Value::List(Vec::new())),
                None,
            ]),
            _ => read(record, tag, depth)?,
        },
        Schema::Dispatch(types, variants) => {
            let Tag::Compound(data) = tag else {
                return None;
            };
            let id = types.id(Identifier::from_nbt(data.get("type")?)?.as_str())?;
            let fields = read(variants.get(usize::from(id))?, tag, depth)?;
            Value::Record(vec![Some(Value::Int(id.into())), Some(fields)])
        }
        Schema::Rgb => match tag.as_int() {
            Some(value) => Value::Int(value),
            // `VECTOR3F`: unreadable floats are dropped, and so is the excess.
            None => {
                let mut channels = elements(tag)?.filter_map(|t| t.as_float());
                let channels = [channels.next()?, channels.next()?, channels.next()?];
                Value::Int(color(channels))
            }
        },
        Schema::Float(range) => Value::Float(tag.as_float().filter(|&v| within(*range, v))?),
        Schema::Bool => Value::Bool(boolean(tag)?),
        Schema::Text => Value::Text(string(tag)?.clone()),
        Schema::Id => Value::Id(Identifier::from_nbt(tag)?),
        Schema::Enum(names, ids) => {
            let name = string(tag)?;
            let rank = names.iter().position(|n| n.as_bytes() == name.as_bytes())?;
            Value::Int(match ids {
                Ids::Sparse(ids, _) => ids[rank],
                _ => rank as i32,
            })
        }
        Schema::Holder(registry) | Schema::HolderOrDirect(registry) => entry(registry, tag)?,
        Schema::Sound => match Identifier::from_nbt(tag) {
            Some(id) => Value::Int(SOUNDS.id(id.as_str())?.into()),
            None => {
                let Tag::Compound(data) = tag else {
                    return None;
                };
                let id = data.get("sound_id").and_then(Identifier::from_nbt)?;
                let range = data.get("range").and_then(Tag::as_float);
                Value::Record(vec![Some(Value::Id(id)), range.map(Value::Float)])
            }
        },
        Schema::HolderSet(registry) => read_set(registry, tag)?,
        Schema::Components => {
            let mut ids = Vec::new();
            for element in elements(tag)? {
                let value = entry(&DataComponentType::REGISTRY, &element);
                if let Some(value) = value.filter(|v| !ids.contains(v)) {
                    ids.push(value);
                }
            }
            Value::List(ids)
        }
        Schema::List(of) => {
            Value::List(elements(tag)?.filter_map(|t| read(of, &t, depth)).collect())
        }
        Schema::Record(fields) => {
            let Tag::Compound(data) = tag else {
                return None;
            };
            let field = |field: &Field| {
                let value = data
                    .get(field.name)
                    .and_then(|t| read(&field.schema, t, depth));
                match &field.presence {
                    Presence::Required => value.map(Some),
                    Presence::Optional => Some(value),
                    Presence::Default(default) => Some(Some(value.unwrap_or(default.clone()))),
                    Presence::Built(default) => Some(Some(value.unwrap_or_else(default))),
                }
            };
            Value::Record(fields.iter().map(field).collect::<Option<_>>()?)
        }
        Schema::Container => stack_nbt::read_slots(tag, depth)?,
        Schema::Stacks(max) => stack_nbt::read_stacks(tag, *max, depth)?,
        Schema::Template => stack_nbt::read_one(tag, depth)?,
        Schema::NbtUnit => matches!(tag, Tag::Compound(_)).then_some(Value::Record(Vec::new()))?,
    })
}

/// The fields of an effect after its identifier (`MobEffectInstance.Details`).
fn read_details(data: &Compound) -> Value {
    let number = |name| data.get(name).and_then(Tag::as_int);
    let flag = |name| data.get(name).and_then(boolean);
    let particles = flag("show_particles").unwrap_or(true);
    let values = [
        // `UNSIGNED_BYTE`: the number is cut to a byte first.
        Value::Int(number("amplifier").map_or(0, |v| i32::from(v as u8))),
        Value::Int(number("duration").unwrap_or(0)),
        Value::Bool(flag("ambient").unwrap_or(false)),
        Value::Bool(particles),
        Value::Bool(flag("show_icon").unwrap_or(particles)),
    ];
    Value::Record(values.map(Some).into())
}

fn read_effect(tag: &Tag, keep_hidden: bool) -> Option<Value> {
    let Tag::Compound(data) = tag else {
        return None;
    };
    let effect = entry(&MobEffect::REGISTRY, data.get("id")?)?;
    let mut chain = vec![read_details(data)];
    let mut outer = data;
    while let Some(Tag::Compound(hidden)) = outer.get("hidden_effect") {
        if chain.len() > MAX_HIDDEN_EFFECTS {
            return None;
        }
        chain.push(read_details(hidden));
        outer = hidden;
    }
    if !keep_hidden {
        chain.truncate(1);
    }
    Some(Value::Record(vec![Some(effect), Some(Value::List(chain))]))
}

fn write_effect(value: &Value) -> Option<Tag> {
    let Value::Record(parts) = value else {
        return None;
    };
    let [Some(effect), Some(Value::List(chain))] = parts.as_slice() else {
        return None;
    };
    let mut hidden: Option<Compound> = None;
    for details in chain.iter().rev() {
        let Value::Record(details) = details else {
            return None;
        };
        let [
            Some(Value::Int(amplifier)),
            Some(Value::Int(duration)),
            Some(Value::Bool(ambient)),
            Some(Value::Bool(particles)),
            Some(Value::Bool(icon)),
        ] = details.as_slice()
        else {
            return None;
        };
        let mut data = Compound::new();
        if *amplifier != 0 {
            data.insert("amplifier", Tag::Byte(u8::try_from(*amplifier).ok()? as i8));
        }
        if *duration != 0 {
            data.insert("duration", Tag::Int(*duration));
        }
        if *ambient {
            data.insert("ambient", Tag::Byte(1));
        }
        if !particles {
            data.insert("show_particles", Tag::Byte(0));
        }
        data.insert("show_icon", Tag::Byte((*icon).into()));
        if let Some(hidden) = hidden.take() {
            data.insert("hidden_effect", Tag::Compound(hidden));
        }
        hidden = Some(data);
    }
    let mut data = hidden?;
    data.insert("id", name_of(&MobEffect::REGISTRY, effect)?);
    Some(Tag::Compound(data))
}

fn encode_effect(value: &Value, out: &mut Vec<u8>) -> Result<(), Error> {
    let mismatch = Error::UnknownVariant(0);
    let Value::Record(parts) = value else {
        return Err(mismatch);
    };
    let [Some(Value::Int(effect)), Some(Value::List(chain))] = parts.as_slice() else {
        return Err(mismatch);
    };
    VarInt(*effect).encode(out)?;
    for (rank, details) in chain.iter().enumerate() {
        let Value::Record(details) = details else {
            return Err(Error::UnknownVariant(0));
        };
        for value in details.iter().flatten() {
            match value {
                Value::Int(v) => VarInt(*v).encode(out)?,
                Value::Bool(v) => v.encode(out)?,
                _ => return Err(Error::UnknownVariant(0)),
            }
        }
        (rank + 1 < chain.len()).encode(out)?;
    }
    Ok(())
}

fn decode_effect(
    reader: &mut Reader,
    budget: &mut Budget,
    keep_hidden: bool,
) -> Result<Value, Error> {
    charge(budget, 2)?;
    let effect = known(&MobEffect::REGISTRY, reader.var_int()?)?;
    let mut chain = Vec::new();
    loop {
        // The details, and their place in the chain.
        charge(budget, 6)?;
        let amplifier = reader.var_int()?.clamp(0, 255);
        let duration = reader.var_int()?;
        let flags = [(); 3].map(|()| bool::decode(reader));
        let [ambient, particles, icon] = flags;
        let values = [
            Value::Int(amplifier),
            Value::Int(duration),
            Value::Bool(ambient?),
            Value::Bool(particles?),
            Value::Bool(icon?),
        ];
        chain.push(Value::Record(values.map(Some).into()));
        if !bool::decode(reader)? {
            break;
        }
        if chain.len() > MAX_HIDDEN_EFFECTS {
            return Err(Error::TooLong {
                len: chain.len(),
                max: MAX_HIDDEN_EFFECTS,
            });
        }
    }
    if !keep_hidden {
        chain.truncate(1);
    }
    Ok(Value::Record(vec![Some(effect), Some(Value::List(chain))]))
}

/// `HolderSetCodec`: `#tag`, else a list of entries, else a single entry.
fn read_set(registry: &Registry, tag: &Tag) -> Option<Value> {
    if let Some(name) = string(tag)
        && let Some(name) = name.to_string_lossy().strip_prefix('#')
        && let Ok(name) = Identifier::parse(name)
    {
        return has_tag(registry, name.as_str()).then_some(Value::Id(name));
    }
    Some(Value::List(match elements(tag) {
        Some(list) => list.filter_map(|t| entry(registry, &t)).collect(),
        None => vec![entry(registry, tag)?],
    }))
}

fn name_of(registry: &Registry, value: &Value) -> Option<Tag> {
    let Value::Int(id) = value else {
        return None;
    };
    let name = *registry.entries.get(usize::try_from(*id).ok()?)?;
    Some(text(name))
}

fn text(value: &str) -> Tag {
    Tag::String(JavaString::from_units(value.encode_utf16()))
}

/// `Objects.equals`: floats by their bits, all NaNs equal.
fn same(a: &Value, b: &Value) -> bool {
    let both = |a: &Option<Value>, b: &Option<Value>| match (a, b) {
        (Some(a), Some(b)) => same(a, b),
        (a, b) => a == b,
    };
    match (a, b) {
        (Value::Float(a), Value::Float(b)) => {
            a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()
        }
        (Value::List(a), Value::List(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Record(a), Value::Record(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| both(a, b))
        }
        _ => a == b,
    }
}

fn write(schema: &Schema, value: &Value) -> Option<Tag> {
    Some(match (schema, value) {
        (Schema::VarInt(min, max), Value::Int(v)) => {
            Tag::Int((min..=max).contains(&v).then_some(*v)?)
        }
        (Schema::CheckedPositive, Value::Int(v)) => Tag::Int((*v > 0).then_some(*v)?),
        (Schema::Rgb | Schema::Int, Value::Int(v)) => Tag::Int(*v),
        (Schema::UnsignedByte, Value::Int(v)) => Tag::Byte(u8::try_from(*v).ok()? as i8),
        (Schema::BlockPos, Value::List(at)) => {
            let ints = at.iter().map(|v| match v {
                Value::Int(v) => Some(*v),
                _ => None,
            });
            Tag::IntArray(ints.collect::<Option<_>>()?)
        }
        (Schema::ListOfAtMost(most, of), Value::List(values)) if values.len() <= *most => {
            Tag::List(values.iter().map(|v| write(of, v)).collect::<Option<_>>()?)
        }
        (Schema::Effect(_), _) => write_effect(value)?,
        (Schema::Potion(record), _) => write(record, value)?,
        (Schema::Dispatch(types, variants), Value::Record(parts)) => {
            let [Some(id), Some(fields)] = parts.as_slice() else {
                return None;
            };
            let Value::Int(rank) = id else {
                return None;
            };
            let variant = variants.get(usize::try_from(*rank).ok()?)?;
            let Tag::Compound(mut data) = write(variant, fields)? else {
                return None;
            };
            data.insert("type", name_of(types, id)?);
            Tag::Compound(data)
        }
        // `FloatTag.valueOf` merges both zeros, `DataOutput.writeFloat` the NaNs.
        (Schema::Float(range), Value::Float(v)) => {
            let v = within(*range, *v).then_some(*v)?;
            let v = if v.is_nan() { f32::NAN } else { v };
            Tag::Float(if v == 0.0 { 0.0 } else { v })
        }
        (Schema::Bool, Value::Bool(v)) => Tag::Byte((*v).into()),
        (Schema::Text, Value::Text(v)) => Tag::String(v.clone()),
        (Schema::Id, Value::Id(v)) => text(v.as_str()),
        (Schema::Enum(names, ids), Value::Int(v)) => {
            let rank = match ids {
                Ids::Sparse(ids, _) => ids.iter().position(|id| id == v)?,
                _ => usize::try_from(*v).ok()?,
            };
            text(names.get(rank)?)
        }
        (Schema::Holder(registry) | Schema::HolderOrDirect(registry), _) => {
            name_of(registry, value)?
        }
        (Schema::Sound, Value::Int(_)) => name_of(SOUNDS, value)?,
        (Schema::Sound, Value::Record(direct)) => {
            let [Some(Value::Id(id)), range] = direct.as_slice() else {
                return None;
            };
            let mut data = Compound::new();
            data.insert("sound_id", text(id.as_str()));
            if let Some(Value::Float(range)) = range {
                data.insert(
                    "range",
                    write(&Schema::Float(Range::Any), &Value::Float(*range))?,
                );
            }
            Tag::Compound(data)
        }
        (Schema::HolderSet(_), Value::Id(tag)) => text(&format!("#{}", tag.as_str())),
        // A single entry is written without a list.
        (Schema::HolderSet(registry), Value::List(ids)) => match ids.as_slice() {
            [id] => name_of(registry, id)?,
            _ => Tag::List(
                ids.iter()
                    .map(|id| name_of(registry, id))
                    .collect::<Option<_>>()?,
            ),
        },
        (Schema::Components, Value::List(ids)) => {
            let name = |id| name_of(&DataComponentType::REGISTRY, id);
            Tag::List(ids.iter().map(name).collect::<Option<_>>()?)
        }
        (Schema::List(of), Value::List(values)) => {
            Tag::List(values.iter().map(|v| write(of, v)).collect::<Option<_>>()?)
        }
        (Schema::Record(fields), Value::Record(values)) if fields.len() == values.len() => {
            let mut data = Compound::new();
            for (field, value) in fields.iter().zip(values) {
                match (&field.presence, value) {
                    (Presence::Default(default), Some(value)) if same(default, value) => {}
                    (Presence::Built(default), Some(value)) if same(&default(), value) => {}
                    (_, Some(value)) => {
                        data.insert(field.name, write(&field.schema, value)?);
                    }
                    (Presence::Optional, None) => {}
                    (_, None) => return None,
                }
            }
            Tag::Compound(data)
        }
        (Schema::Container, Value::List(slots)) => stack_nbt::write_slots(slots)?,
        (Schema::Stacks(_), Value::List(stacks)) => stack_nbt::write_stacks(stacks)?,
        (Schema::Template, Value::Stack(Some(stack))) => stack_nbt::write_one(stack)?,
        (Schema::NbtUnit, _) => Tag::Compound(Compound::new()),
        _ => return None,
    })
}

/// Vanilla `Utf8String.write`: a lone surrogate becomes `?`.
fn encode_text(value: &JavaString, out: &mut Vec<u8>) -> Result<(), Error> {
    let chars = char::decode_utf16(value.units()).map(|c| c.unwrap_or('?'));
    McString::<MAX_STRING_LENGTH>(Cow::Owned(chars.collect())).encode(out)
}

fn length(len: usize) -> Result<VarInt, Error> {
    i32::try_from(len).map(VarInt).map_err(|_| Error::TooLong {
        len,
        max: i32::MAX as usize,
    })
}

fn encode_list(of: &Schema, values: &[Value], out: &mut Vec<u8>) -> Result<(), Error> {
    for value in values {
        encode(of, value, out)?;
    }
    Ok(())
}

fn encode(schema: &Schema, value: &Value, out: &mut Vec<u8>) -> Result<(), Error> {
    match (schema, value) {
        (
            Schema::VarInt(..)
            | Schema::UnsignedByte
            | Schema::CheckedPositive
            | Schema::Enum(..)
            | Schema::Holder(_),
            Value::Int(v),
        ) => VarInt(*v).encode(out),
        (Schema::Rgb | Schema::Int, Value::Int(v)) => v.encode(out),
        (Schema::BlockPos, Value::List(at)) => {
            let [Value::Int(x), Value::Int(y), Value::Int(z)] = at[..] else {
                return Err(Error::UnknownVariant(0));
            };
            BlockPos { x, y, z }.encode(out)
        }
        (Schema::HolderOrDirect(_), Value::Int(v)) => VarInt(v.wrapping_add(1)).encode(out),
        (Schema::Effect(_), _) => encode_effect(value, out),
        (Schema::Potion(record), _) => encode(record, value, out),
        (Schema::Dispatch(_, variants), Value::Record(parts)) => {
            let [Some(Value::Int(rank)), Some(fields)] = parts.as_slice() else {
                return Err(Error::UnknownVariant(0));
            };
            let variant = usize::try_from(*rank).ok().and_then(|r| variants.get(r));
            VarInt(*rank).encode(out)?;
            encode(variant.ok_or(Error::UnknownVariant(*rank))?, fields, out)
        }
        (Schema::Float(_), Value::Float(v)) => v.encode(out),
        (Schema::Bool, Value::Bool(v)) => v.encode(out),
        (Schema::Text, Value::Text(v)) => encode_text(v, out),
        (Schema::Id, Value::Id(v)) => v.encode(out),
        (Schema::Sound, Value::Int(id)) => VarInt(id.wrapping_add(1)).encode(out),
        (Schema::Sound, Value::Record(direct)) => {
            let [Some(Value::Id(id)), range] = direct.as_slice() else {
                return Err(Error::UnknownVariant(0));
            };
            VarInt(0).encode(out)?;
            id.encode(out)?;
            match range {
                Some(Value::Float(range)) => {
                    true.encode(out)?;
                    range.encode(out)
                }
                _ => false.encode(out),
            }
        }
        (Schema::HolderSet(_), Value::Id(tag)) => {
            VarInt(0).encode(out)?;
            tag.encode(out)
        }
        (Schema::HolderSet(_), Value::List(ids)) => {
            length(ids.len().saturating_add(1))?.encode(out)?;
            encode_list(&Schema::VarInt(0, i32::MAX), ids, out)
        }
        (Schema::Components, Value::List(ids)) => {
            length(ids.len())?.encode(out)?;
            encode_list(&Schema::VarInt(0, i32::MAX), ids, out)
        }
        (Schema::List(of) | Schema::ListOfAtMost(_, of), Value::List(values)) => {
            length(values.len())?.encode(out)?;
            encode_list(of, values, out)
        }
        (Schema::Record(fields), Value::Record(values)) if fields.len() == values.len() => {
            for (field, value) in fields.iter().zip(values) {
                if matches!(field.presence, Presence::Optional) {
                    value.is_some().encode(out)?;
                } else if value.is_none() {
                    return Err(Error::UnknownVariant(0));
                }
                if let Some(value) = value {
                    encode(&field.schema, value, out)?;
                }
            }
            Ok(())
        }
        (Schema::Container, Value::List(slots)) => {
            length(slots.len())?.encode(out)?;
            for slot in slots {
                let Value::Stack(stack) = slot else {
                    return Err(Error::UnknownVariant(0));
                };
                stack.is_some().encode(out)?;
                if let Some(stack) = stack {
                    stack.encode_template(out)?;
                }
            }
            Ok(())
        }
        (Schema::Stacks(_), Value::List(stacks)) => {
            length(stacks.len())?.encode(out)?;
            for stack in stacks {
                let Value::Stack(Some(stack)) = stack else {
                    return Err(Error::UnknownVariant(0));
                };
                stack.encode_template(out)?;
            }
            Ok(())
        }
        (Schema::Template, Value::Stack(Some(stack))) => stack.encode_template(out),
        // An empty NBT compound.
        (Schema::NbtUnit, _) => {
            out.extend_from_slice(&[10, 0]);
            Ok(())
        }
        _ => Err(Error::UnknownVariant(0)),
    }
}

/// An entry id that the registry knows.
fn known(registry: &Registry, id: i32) -> Result<Value, Error> {
    let found = usize::try_from(id).is_ok_and(|id| id < registry.entries.len());
    found
        .then_some(Value::Int(id))
        .ok_or(Error::UnknownRegistryId(id))
}

/// Takes `count` values from what is left of [`super::MAX_STACK_VALUES`].
pub(super) fn charge(budget: &mut Budget, count: usize) -> Result<(), Error> {
    budget.values = budget.values.checked_sub(count).ok_or(Error::TooLong {
        len: count,
        max: budget.values,
    })?;
    Ok(())
}

/// The number of entries of a list. Each takes at least one byte: the announced number is
/// bounded by what remains and by the budget before anything is allocated.
pub(super) fn entry_count(
    count: usize,
    reader: &Reader,
    budget: &mut Budget,
) -> Result<usize, Error> {
    let max = reader.remaining();
    if count > max {
        return Err(Error::TooLong { len: count, max });
    }
    charge(budget, count)?;
    Ok(count)
}

fn decode_entries(
    count: usize,
    reader: &mut Reader,
    budget: &mut Budget,
    mut entry: impl FnMut(&mut Reader, &mut Budget) -> Result<Value, Error>,
) -> Result<Vec<Value>, Error> {
    let mut values = Vec::with_capacity(entry_count(count, reader, budget)?);
    for _ in 0..count {
        values.push(entry(reader, budget)?);
    }
    Ok(values)
}

fn decode(schema: &Schema, reader: &mut Reader, budget: &mut Budget) -> Result<Value, Error> {
    Ok(match schema {
        Schema::VarInt(..) | Schema::UnsignedByte => Value::Int(reader.var_int()?),
        Schema::ListOfAtMost(most, of) => {
            let count = reader.length(*most)?;
            let entry = |r: &mut Reader, budget: &mut Budget| decode(of, r, budget);
            Value::List(decode_entries(count, reader, budget, entry)?)
        }
        Schema::BlockPos => {
            let BlockPos { x, y, z } = BlockPos::decode(reader)?;
            Value::List([x, y, z].map(Value::Int).into())
        }
        Schema::CheckedPositive => {
            let value = reader.var_int()?;
            if value <= 0 {
                return Err(Error::UnknownVariant(value));
            }
            Value::Int(value)
        }
        Schema::Rgb | Schema::Int => Value::Int(i32::decode(reader)?),
        Schema::Effect(hidden) => decode_effect(reader, budget, *hidden)?,
        Schema::Potion(record) => decode(record, reader, budget)?,
        Schema::Dispatch(_, variants) => {
            charge(budget, 2)?;
            let rank = reader.var_int()?;
            let variant = usize::try_from(rank).ok().and_then(|r| variants.get(r));
            let fields = decode(
                variant.ok_or(Error::UnknownRegistryId(rank))?,
                reader,
                budget,
            )?;
            Value::Record(vec![Some(Value::Int(rank)), Some(fields)])
        }
        Schema::Float(_) => Value::Float(f32::decode(reader)?),
        Schema::Bool => Value::Bool(bool::decode(reader)?),
        Schema::Text => {
            let text = McString::<MAX_STRING_LENGTH>::decode(reader)?;
            Value::Text(JavaString::from_units(text.0.encode_utf16()))
        }
        Schema::Id => Value::Id(Identifier::decode(reader)?),
        Schema::Enum(names, ids) => {
            let id = reader.var_int()?;
            let last = names.len() as i32 - 1;
            Value::Int(match ids {
                Ids::Zero if !(0..=last).contains(&id) => 0,
                Ids::Clamp => id.clamp(0, last),
                Ids::Wrap => id.rem_euclid(last + 1),
                Ids::Sparse(ids, default) if !ids.contains(&id) => *default,
                _ => id,
            })
        }
        Schema::Holder(registry) => known(registry, reader.var_int()?)?,
        // 0, an inline definition, is no id.
        Schema::HolderOrDirect(registry) => known(registry, reader.var_int()?.wrapping_sub(1))?,
        Schema::Sound => match reader.var_int()? {
            0 => {
                let id = Identifier::decode(reader)?;
                let range = bool::decode(reader)?
                    .then(|| f32::decode(reader))
                    .transpose()?;
                Value::Record(vec![Some(Value::Id(id)), range.map(Value::Float)])
            }
            id => known(SOUNDS, id.wrapping_sub(1))?,
        },
        Schema::HolderSet(registry) => match reader.var_int()? {
            0 => {
                let tag = Identifier::decode(reader)?;
                if !has_tag(registry, tag.as_str()) {
                    return Err(Error::InvalidIdentifier);
                }
                Value::Id(tag)
            }
            size => {
                let size = size.wrapping_sub(1);
                let count = usize::try_from(size).map_err(|_| Error::NegativeLength(size))?;
                let entry = |r: &mut Reader, _: &mut Budget| known(registry, r.var_int()?);
                Value::List(decode_entries(count, reader, budget, entry)?)
            }
        },
        Schema::Components => {
            let count = reader.length(reader.remaining())?;
            let registry = &DataComponentType::REGISTRY;
            let mut ids = Vec::new();
            for _ in 0..count {
                let id = known(registry, reader.var_int()?)?;
                // At most one entry per type: the search stays short.
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            Value::List(ids)
        }
        Schema::List(of) => {
            let count = reader.length(reader.remaining())?;
            let entry = |r: &mut Reader, budget: &mut Budget| decode(of, r, budget);
            Value::List(decode_entries(count, reader, budget, entry)?)
        }
        Schema::Record(fields) => {
            charge(budget, fields.len())?;
            let mut values = Vec::with_capacity(fields.len());
            for field in *fields {
                let present =
                    !matches!(field.presence, Presence::Optional) || bool::decode(reader)?;
                values.push(match present {
                    true => Some(decode(&field.schema, reader, budget)?),
                    false => None,
                });
            }
            Value::Record(values)
        }
        Schema::Container => {
            let count = reader.length(CONTAINER_SLOTS)?;
            let entry = |r: &mut Reader, budget: &mut Budget| {
                let stack = bool::decode(r)?
                    .then(|| ItemStack::decode_template(r, budget))
                    .transpose()?;
                Ok(Value::Stack(stack.map(Box::new)))
            };
            Value::List(decode_entries(count, reader, budget, entry)?)
        }
        Schema::Stacks(max) => {
            let count = reader.length((*max).min(reader.remaining()))?;
            let entry = |r: &mut Reader, budget: &mut Budget| {
                let stack = ItemStack::decode_template(r, budget)?;
                Ok(Value::Stack(Some(Box::new(stack))))
            };
            Value::List(decode_entries(count, reader, budget, entry)?)
        }
        Schema::Template => {
            let stack = ItemStack::decode_template(reader, budget)?;
            Value::Stack(Some(Box::new(stack)))
        }
        Schema::NbtUnit => {
            let (tag, len) = blazerod_nbt::read_network(reader.peek(), super::COMPONENT_NBT_QUOTA)
                .map_err(Error::Nbt)?;
            if !matches!(tag, Some(Tag::Compound(_))) {
                return Err(Error::MissingNbt);
            }
            reader.take(len)?;
            Value::Record(Vec::new())
        }
    })
}
