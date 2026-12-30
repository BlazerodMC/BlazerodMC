//! `ParticleArgument`: a particle of the registry, then in SNBT the data its codec asks for.

use blazerod_data::{Block, Item, ParticleType};
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::item::ItemStack;
use blazerod_protocol::play::particle::{Particle, ParticleData, Shape, shape};

use super::item;
use super::reader::{Reader, SyntaxError};

/// The data of a particle nests no deeper than a block state or a list in a compound.
const MAX_DEPTH: usize = 8;

/// `ParticleArgument.parse`.
pub(super) fn parse(reader: &mut Reader) -> Result<Particle, SyntaxError> {
    let id = item::identifier(reader)?;
    let Some(kind) = ParticleType::REGISTRY.id(id.as_str()) else {
        let error = SyntaxError::new("particle.notFound", reader.cursor);
        return Err(error.arg(id.as_str().to_owned()));
    };
    let mut options = Compound::new();
    if reader.peek() == Some(u16::from(b'{')) {
        let start = reader.cursor;
        let found = snbt::parse_argument_within(reader.input, start, MAX_DEPTH);
        let (tag, end) = found.map_err(|error| {
            let found = SyntaxError::new(error.key, error.cursor);
            match error.arg {
                Some(arg) => found.arg(arg.into_owned()),
                None => found,
            }
        })?;
        reader.cursor = end;
        if let Tag::Compound(read) = tag {
            options = read;
        }
    }
    // Vanilla raises this one without the line it was on.
    let data = read(id.as_str(), &options).map_err(|why| {
        let error = SyntaxError::new("particle.invalidOptions", reader.cursor);
        error.arg(why).without_context()
    })?;
    Ok(Particle {
        kind: i32::from(kind),
        data,
    })
}

/// The codec of the particle `name`, on `options`.
fn read(name: &str, options: &Compound) -> Result<ParticleData, String> {
    let name = name.trim_start_matches("minecraft:");
    Ok(match shape(name) {
        Shape::None => ParticleData::None,
        Shape::VarInt if name == "shriek" => ParticleData::VarInt(int(options, "delay")?),
        Shape::VarInt => ParticleData::VarInt(block_state(options)?),
        Shape::Int if name.starts_with("geyser") => {
            ParticleData::Int(positive(options, "water_blocks")?)
        }
        Shape::Int => ParticleData::Int(color(field(options, "color")?, true)?),
        Shape::Float => ParticleData::Float(match name {
            "sculk_charge" => float(options, "roll")?,
            "current_down" => within(float(options, "radius")?, 0.0, f32::MAX, "radius")?,
            "dragon_breath" => optional_float(options, "power", 1.0)?,
            _ => within(
                optional_float(options, "pop_chance", 0.0)?,
                0.0,
                1.0,
                "pop_chance",
            )?,
        }),
        Shape::IntFloat => match name {
            "dust" => {
                ParticleData::IntFloat(color(field(options, "color")?, false)?, scale(options)?)
            }
            "effect" | "instant_effect" => {
                let color = match options.get("color") {
                    Some(tag) => color(tag, false)?,
                    None => -1,
                };
                ParticleData::IntFloat(color, optional_float(options, "power", 1.0)?)
            }
            _ => ParticleData::IntFloat(
                positive(options, "water_blocks")?,
                float(options, "burst_impulse_base")?,
            ),
        },
        Shape::Dust => ParticleData::Dust {
            from: color(field(options, "from_color")?, false)?,
            to: color(field(options, "to_color")?, false)?,
            scale: scale(options)?,
        },
        Shape::Item => ParticleData::Item(Box::new(stack(field(options, "item")?)?)),
        Shape::Vibration => ParticleData::Vibration {
            to: destination(field(options, "destination")?)?,
            ticks: int(options, "arrival_in_ticks")?,
        },
        Shape::Trail => ParticleData::Trail {
            target: target(field(options, "target")?)?,
            color: color(field(options, "color")?, false)?,
            duration: positive(options, "duration")?,
        },
    })
}

fn field<'a>(options: &'a Compound, key: &str) -> Result<&'a Tag, String> {
    options.get(key).ok_or_else(|| format!("No key {key}"))
}

fn int(options: &Compound, key: &str) -> Result<i32, String> {
    let found = field(options, key)?.as_int();
    found.ok_or_else(|| format!("{key} is not a number"))
}

fn positive(options: &Compound, key: &str) -> Result<i32, String> {
    let value = int(options, key)?;
    if value <= 0 {
        return Err(format!("{key} must be positive: {value}"));
    }
    Ok(value)
}

fn as_float(tag: &Tag, key: &str) -> Result<f32, String> {
    let found = tag.as_double();
    let found = found.ok_or_else(|| format!("{key} is not a number"))?;
    Ok(found as f32)
}

fn float(options: &Compound, key: &str) -> Result<f32, String> {
    as_float(field(options, key)?, key)
}

fn optional_float(options: &Compound, key: &str, default: f32) -> Result<f32, String> {
    let found = options.get(key);
    found.map_or(Ok(default), |tag| as_float(tag, key))
}

fn within(value: f32, least: f32, most: f32, key: &str) -> Result<f32, String> {
    if !(least..=most).contains(&value) {
        return Err(format!("{key} is out of range: {value}"));
    }
    Ok(value)
}

/// `ScalableParticleOptionsBase.SCALE`.
fn scale(options: &Compound) -> Result<f32, String> {
    within(float(options, "scale")?, 0.01, 4.0, "scale")
}

/// A colour as a number, or as a list of the parts from 0 to 1: red, green, blue, and with `alpha`
/// the opacity (`ExtraCodecs.RGB_COLOR_CODEC` and `ARGB_COLOR_CODEC`).
fn color(tag: &Tag, alpha: bool) -> Result<i32, String> {
    if let Some(number) = tag.as_int() {
        return Ok(number);
    }
    let Some(list) = numbers(tag) else {
        return Err("a color is a number or a list of numbers".to_owned());
    };
    let parts = if alpha { 4 } else { 3 };
    if list.len() != parts {
        return Err(format!("a color has {parts} parts"));
    }
    // `ARGB.as8BitChannel`, the low byte of it in the packed colour.
    let mut channels = [1.0_f32; 4];
    for (channel, part) in channels.iter_mut().zip(list) {
        *channel = part as f32;
    }
    let [red, green, blue, opacity] = channels.map(|c| (c * 255.0).floor() as i32 & 0xFF);
    Ok(opacity << 24 | red << 16 | green << 8 | blue)
}

/// `BlockState.CODEC`, or the name of a block for its default state.
fn block_state(options: &Compound) -> Result<i32, String> {
    let (name, properties) = match field(options, "block_state")? {
        Tag::String(name) => (name.to_string_lossy(), None),
        Tag::Compound(state) => match state.get("id") {
            Some(Tag::String(name)) => (name.to_string_lossy(), state.get("properties")),
            _ => return Err("No key id".to_owned()),
        },
        _ => return Err("block_state is neither a name nor a state".to_owned()),
    };
    let block = block_named(&name)?;
    let state = block.default_state();
    // The properties are lenient: one which cannot be read leaves them all at their defaults.
    let Some(Tag::Compound(properties)) = properties else {
        return Ok(i32::from(state.id()));
    };
    let set = properties.iter().try_fold(state, |state, (key, value)| {
        let Tag::String(value) = value else {
            return None;
        };
        let key = key.to_string_lossy();
        // A key the block does not have is not read.
        match state.properties().any(|(name, _)| name == key) {
            true => state.with_property(&key, &value.to_string_lossy()),
            false => Some(state),
        }
    });
    Ok(i32::from(set.unwrap_or(state).id()))
}

fn block_named(name: &str) -> Result<Block, String> {
    let name = full(name);
    Block::from_name(&name).ok_or_else(|| format!("Unknown block {name}"))
}

fn full(name: &str) -> String {
    match name.contains(':') {
        true => name.to_owned(),
        false => format!("minecraft:{name}"),
    }
}

/// `ItemStackTemplate.CODEC`, without components.
fn stack(tag: &Tag) -> Result<ItemStack, String> {
    let (name, count) = match tag {
        Tag::String(name) => (name.to_string_lossy(), 1),
        Tag::Compound(stack) => {
            if stack.get("components").is_some() {
                return Err("the components of an item are not read yet".to_owned());
            }
            let Some(Tag::String(name)) = stack.get("id") else {
                return Err("No key id".to_owned());
            };
            let count = match stack.get("count") {
                Some(_) => int(stack, "count")?,
                None => 1,
            };
            (name.to_string_lossy(), count)
        }
        _ => return Err("item is neither a name nor a stack".to_owned()),
    };
    if !(1..=99).contains(&count) {
        return Err(format!("count is out of range: {count}"));
    }
    let name = full(&name);
    let item = Item::from_name(&name).filter(|&item| item != Item::AIR);
    let item = item.ok_or_else(|| format!("Unknown item {name}"))?;
    Ok(ItemStack::new(item, count))
}

/// The numbers of a list or of an array of integers, `None` if one of them is none.
fn numbers(tag: &Tag) -> Option<Vec<f64>> {
    match tag {
        Tag::List(list) => list.iter().map(Tag::as_double).collect(),
        Tag::IntArray(array) => Some(array.iter().map(|&n| f64::from(n)).collect()),
        _ => None,
    }
}

fn three(tag: &Tag) -> Option<[f64; 3]> {
    numbers(tag)?.try_into().ok()
}

fn target(tag: &Tag) -> Result<[f64; 3], String> {
    three(tag).ok_or_else(|| "target is three numbers".to_owned())
}

/// `BlockPositionSource`: an entity is refused as the codec refuses one.
fn destination(tag: &Tag) -> Result<BlockPos, String> {
    let Tag::Compound(source) = tag else {
        return Err("destination is not a compound".to_owned());
    };
    let kind = match source.get("type") {
        Some(Tag::String(kind)) => full(&kind.to_string_lossy()),
        _ => return Err("No key type".to_owned()),
    };
    if kind != "minecraft:block" {
        return Err(format!("{kind} position sources are not allowed"));
    }
    let [x, y, z] = three(field(source, "pos")?).ok_or("pos is three numbers")?;
    Ok(BlockPos {
        x: x as i32,
        y: y as i32,
        z: z as i32,
    })
}
