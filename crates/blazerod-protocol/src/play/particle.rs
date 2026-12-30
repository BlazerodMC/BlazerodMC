//! `ParticleOptions`: a particle of the registry and the data of its kind, as the streams of
//! `core/particles` write them.

use blazerod_data::{Item, ParticleType};

use super::item::ItemStack;
use crate::{BlockPos, Decode, Encode, Error, Reader, VarInt};

/// `minecraft:block` in `position_source_type`.
const BLOCK_SOURCE: i32 = 0;

#[derive(Debug, Clone, PartialEq)]
pub struct Particle {
    /// Its id in the particle registry.
    pub kind: i32,
    pub data: ParticleData,
}

/// What follows the id, by the shape of its fields.
#[derive(Debug, Clone, PartialEq)]
pub enum ParticleData {
    None,
    /// A block state, or the ticks a shriek waits.
    VarInt(i32),
    /// A colour, or the water blocks of a geyser.
    Int(i32),
    /// A power, a roll, a radius or a chance.
    Float(f32),
    /// A colour and a size or a power, or the water and the burst of a geyser.
    IntFloat(i32, f32),
    /// The colours a dust goes from and to, then its size.
    Dust {
        from: i32,
        to: i32,
        scale: f32,
    },
    Item(Box<ItemStack>),
    /// Towards a block, in so many ticks.
    Vibration {
        to: BlockPos,
        ticks: i32,
    },
    Trail {
        target: [f64; 3],
        color: i32,
        duration: i32,
    },
}

/// The shape of the data of each kind which has some.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    None,
    VarInt,
    Int,
    Float,
    IntFloat,
    Dust,
    Item,
    Vibration,
    Trail,
}

/// The shape of the data of the particle `name`.
#[must_use]
pub fn shape(name: &str) -> Shape {
    match name.strip_prefix("minecraft:").unwrap_or(name) {
        "block" | "block_marker" | "falling_dust" | "dust_pillar" | "block_crumble" | "shriek" => {
            Shape::VarInt
        }
        "entity_effect" | "tinted_leaves" | "flash" | "geyser" | "geyser_plume" => Shape::Int,
        "dragon_breath" | "sculk_charge" | "current_down" | "bubble_column_up" => Shape::Float,
        "dust" | "effect" | "instant_effect" | "geyser_base" | "geyser_poof" => Shape::IntFloat,
        "dust_color_transition" => Shape::Dust,
        "item" => Shape::Item,
        "vibration" => Shape::Vibration,
        "trail" => Shape::Trail,
        _ => Shape::None,
    }
}

impl Particle {
    /// A particle of a kind without data.
    #[must_use]
    pub fn simple(kind: i32) -> Self {
        Self {
            kind,
            data: ParticleData::None,
        }
    }
}

impl Particle {
    /// A particle of the registry which has a colour, ARGB, or none.
    #[must_use]
    pub fn of(kind: ParticleType, color: Option<i32>) -> Self {
        Self {
            kind: kind.id().into(),
            data: color.map_or(ParticleData::None, ParticleData::Int),
        }
    }
}

impl Encode for Particle {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        VarInt(self.kind).encode(out)?;
        match &self.data {
            ParticleData::None => Ok(()),
            ParticleData::VarInt(value) => VarInt(*value).encode(out),
            ParticleData::Int(value) => value.encode(out),
            ParticleData::Float(value) => value.encode(out),
            ParticleData::IntFloat(first, second) => {
                first.encode(out)?;
                second.encode(out)
            }
            ParticleData::Dust { from, to, scale } => {
                from.encode(out)?;
                to.encode(out)?;
                scale.encode(out)
            }
            ParticleData::Item(stack) => stack.encode_template(out),
            ParticleData::Vibration { to, ticks } => {
                VarInt(BLOCK_SOURCE).encode(out)?;
                to.encode(out)?;
                VarInt(*ticks).encode(out)
            }
            ParticleData::Trail {
                target,
                color,
                duration,
            } => {
                for axis in target {
                    axis.encode(out)?;
                }
                color.encode(out)?;
                VarInt(*duration).encode(out)
            }
        }
    }
}

impl<'a> Decode<'a> for Particle {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let kind = VarInt::decode(reader)?.0;
        let found = usize::try_from(kind).ok();
        let name = found.and_then(|at| ParticleType::REGISTRY.entries.get(at));
        let name = name.ok_or(Error::UnknownVariant(kind))?;
        let data = match shape(name) {
            Shape::None => ParticleData::None,
            Shape::VarInt => ParticleData::VarInt(VarInt::decode(reader)?.0),
            Shape::Int => ParticleData::Int(i32::decode(reader)?),
            Shape::Float => ParticleData::Float(f32::decode(reader)?),
            Shape::IntFloat => ParticleData::IntFloat(i32::decode(reader)?, f32::decode(reader)?),
            Shape::Dust => ParticleData::Dust {
                from: i32::decode(reader)?,
                to: i32::decode(reader)?,
                scale: f32::decode(reader)?,
            },
            Shape::Item => {
                let stack = ItemStack::read_template(reader)?;
                if stack.item == Item::AIR {
                    return Err(Error::UnknownVariant(0));
                }
                ParticleData::Item(Box::new(stack))
            }
            Shape::Vibration => {
                let source = VarInt::decode(reader)?.0;
                if source != BLOCK_SOURCE {
                    return Err(Error::UnknownVariant(source));
                }
                ParticleData::Vibration {
                    to: BlockPos::decode(reader)?,
                    ticks: VarInt::decode(reader)?.0,
                }
            }
            Shape::Trail => ParticleData::Trail {
                target: [
                    f64::decode(reader)?,
                    f64::decode(reader)?,
                    f64::decode(reader)?,
                ],
                color: i32::decode(reader)?,
                duration: VarInt::decode(reader)?.0,
            },
        };
        Ok(Self { kind, data })
    }
}
