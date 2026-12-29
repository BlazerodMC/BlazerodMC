//! Field types specific to the `play` state.

use crate::packet::packet;
use crate::{BlockPos, Decode, Encode, Error, Identifier, Reader, VarInt};

packet! {
    /// `Vec3.STREAM_CODEC`. As in vanilla, reading accepts non-finite values: the check belongs to
    /// whoever uses the position.
    #[derive(Copy)]
    pub struct Vec3 {
        pub x: f64,
        pub y: f64,
        pub z: f64,
    }
}

packet! {
    /// `core/GlobalPos`.
    pub struct GlobalPos {
        pub dimension: Identifier,
        pub position: BlockPos,
    }
}

/// Booleans stored in the bits of a byte. Unknown bits are ignored on reading, as vanilla does.
macro_rules! bit_flags {
    ($(#[$meta:meta])* $name:ident { $($field:ident = $mask:literal),+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
        pub struct $name {
            $(pub $field: bool),+
        }

        impl $crate::Encode for $name {
            fn encode(&self, out: &mut Vec<u8>) -> Result<(), $crate::Error> {
                // The masks are disjoint: their sum combines them.
                out.push([$(u8::from(self.$field) * $mask),+].iter().sum());
                Ok(())
            }
        }

        impl<'a> $crate::Decode<'a> for $name {
            fn decode(reader: &mut $crate::Reader<'a>) -> Result<Self, $crate::Error> {
                let bits = <u8 as $crate::Decode>::decode(reader)?;
                Ok(Self { $($field: bits & $mask != 0),+ })
            }
        }
    };
}
pub(crate) use bit_flags;

/// Angle in 1/256 of a turn (`Mth.packDegrees`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Angle(pub i8);

impl Angle {
    pub fn from_degrees(degrees: f32) -> Self {
        // Like Java: integer floor on 32 bits, then truncation to a byte. NaN gives 0.
        Self((degrees * 256.0 / 360.0).floor() as i32 as i8)
    }
}

impl Encode for Angle {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.0.encode(out)
    }
}

impl<'a> Decode<'a> for Angle {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        i8::decode(reader).map(Self)
    }
}

/// Compact vector (`network/LpVec3`): three components on 15 bits and a common integer scale.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LpVec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// Largest representable component, and threshold below which everything counts as zero.
const LP_MAX: f64 = 1.7179869183e10;
const LP_MIN: f64 = 3.051_944_088_384_301e-5;
const LP_STEPS: f64 = 32766.0;
/// Bit announcing that the scale continues in a VarInt.
const LP_CONTINUES: u64 = 4;
/// First bit of each component, and its mask.
const LP_SHIFTS: [u32; 3] = [3, 18, 33];
const LP_AXIS: u64 = 0x7fff;

/// The format: a 48-bit word carrying, from the least significant bit, the 2 low bits of the scale,
/// the continuation bit and the three components. Its 16 low bits go little-endian, the other 32
/// big-endian, then the rest of the scale if any.
impl Encode for LpVec3 {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        // NaN counts as zero, the rest is clamped into what the format can carry.
        let axes = [self.x, self.y, self.z].map(|v| {
            if v.is_nan() {
                0.0
            } else {
                v.clamp(-LP_MAX, LP_MAX)
            }
        });
        let largest = axes.into_iter().map(f64::abs).fold(0.0, f64::max);
        if largest < LP_MIN {
            out.push(0);
            return Ok(());
        }
        // Each component is a fraction of the scale, from -1 to 1, over 0 to 32766.
        let scale = largest.ceil() as u64;
        let rest = scale >> 2;
        let mut word = scale & 3;
        if rest != 0 {
            word |= LP_CONTINUES;
        }
        for (value, shift) in axes.into_iter().zip(LP_SHIFTS) {
            let step = ((value / scale as f64 * 0.5 + 0.5) * LP_STEPS).round() as u64;
            word |= step << shift;
        }
        out.extend_from_slice(&(word as u16).to_le_bytes());
        ((word >> 16) as u32).encode(out)?;
        if rest != 0 {
            VarInt(rest as i32).encode(out)?;
        }
        Ok(())
    }
}

impl<'a> Decode<'a> for LpVec3 {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        // A lone zero byte is the zero vector.
        let first = u8::decode(reader)?;
        if first == 0 {
            return Ok(Self::default());
        }
        let low = u16::from_le_bytes([first, u8::decode(reader)?]);
        let word = u64::from(u32::decode(reader)?) << 16 | u64::from(low);
        let rest = if word & LP_CONTINUES == 0 {
            0
        } else {
            reader.var_int()? as u32
        };
        let scale = (u64::from(rest) << 2 | word & 3) as f64;
        let [x, y, z] = LP_SHIFTS.map(|shift| {
            let step = ((word >> shift) & LP_AXIS) as f64;
            (step.min(LP_STEPS) * 2.0 / LP_STEPS - 1.0) * scale
        });
        Ok(Self { x, y, z })
    }
}
