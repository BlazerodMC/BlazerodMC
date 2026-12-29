//! Packets common to the `configuration` and `play` states (`network/protocol/common`).

pub mod clientbound;
pub mod serverbound;

use crate::Error;
use crate::packet::packet;

packet! {
    /// `ClientboundKeepAlivePacket` and `ServerboundKeepAlivePacket`.
    pub struct KeepAlive {
        pub id: i64,
    }
}

/// Enumeration transmitted as its VarInt number. The word after the name says what vanilla does
/// with an out-of-range number: `zero` (first value), `wrap` (modulo) or `strict` (rejection).
macro_rules! wire_enum {
    ($(#[$meta:meta])* $name:ident: $strategy:ident { $($variant:ident),+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name {
            $($variant),+
        }

        impl $crate::Encode for $name {
            fn encode(&self, out: &mut Vec<u8>) -> Result<(), $crate::Error> {
                $crate::Encode::encode(&$crate::VarInt(*self as i32), out)
            }
        }

        impl<'a> $crate::Decode<'a> for $name {
            fn decode(reader: &mut $crate::Reader<'a>) -> Result<Self, $crate::Error> {
                $crate::common::$strategy(&[$(Self::$variant),+], reader.var_int()?)
            }
        }
    };
}
pub(crate) use wire_enum;

pub(crate) fn zero<T: Copy>(values: &[T], id: i32) -> Result<T, Error> {
    let index = usize::try_from(id).ok().filter(|&i| i < values.len());
    Ok(values[index.unwrap_or(0)])
}

pub(crate) fn wrap<T: Copy>(values: &[T], id: i32) -> Result<T, Error> {
    Ok(values[id.rem_euclid(values.len() as i32) as usize])
}

pub(crate) fn strict<T: Copy>(values: &[T], id: i32) -> Result<T, Error> {
    let value = usize::try_from(id).ok().and_then(|i| values.get(i));
    value.copied().ok_or(Error::UnknownVariant(id))
}

/// Channel of a custom payload: `minecraft:brand`.
const BRAND: &str = "minecraft:brand";
