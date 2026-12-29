//! Player profile (`ByteBufCodecs.GAME_PROFILE` and authlib types): login, player list and items.

use crate::codec::write_length;
use crate::packet::packet;
use crate::{Decode, Encode, Error, McString, Reader, Uuid};

/// Player name (`ByteBufCodecs.PLAYER_NAME`).
pub type PlayerName<'a> = McString<'a, 16>;

const MAX_PROPERTIES: usize = 16;

packet! {
    /// `com.mojang.authlib.properties.Property`.
    pub struct Property<'a> {
        pub name: McString<'a, 64>,
        pub value: McString<'a, 32767>,
        pub signature: Option<McString<'a, 1024>>,
    }
}

/// `ByteBufCodecs.GAME_PROFILE_PROPERTIES`, at most 16 properties.
///
/// The order is that of the wire. Vanilla stores the properties in a multimap: it writes those of
/// the same name together, at the place of the first one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Properties<'a>(pub Vec<Property<'a>>);

impl Encode for Properties<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        write_length(out, self.0.len(), MAX_PROPERTIES)?;
        self.0.iter().try_for_each(|property| property.encode(out))
    }
}

impl<'a> Decode<'a> for Properties<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        // `readCount` only rejects a number that is too large: if negative, the list is empty.
        let count = usize::try_from(reader.var_int()?).unwrap_or(0);
        crate::codec::check_length(count, MAX_PROPERTIES)?;
        (0..count)
            .map(|_| Property::decode(reader))
            .collect::<Result<_, _>>()
            .map(Self)
    }
}

packet! {
    /// `com.mojang.authlib.GameProfile`.
    pub struct GameProfile<'a> {
        pub id: Uuid,
        pub name: PlayerName<'a>,
        pub properties: Properties<'a>,
    }
}
