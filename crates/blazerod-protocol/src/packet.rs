//! Packet definitions and dispatch by state and direction.
//!
//! [`packet!`] describes a packet body, without an ID: the same body can serve several states.
//! [`packet_set!`] gathers the packets of one state and one direction and binds them to the
//! generated IDs of `blazerod_data::packets`.

use crate::{Decode, Error, Reader, VarInt};

/// Defines a packet: its fields, encoded and decoded in the written order by their
/// [`crate::Encode`] and [`Decode`]. No generic parameter and no private field.
///
/// A special format is a field type that implements these two traits (enumeration:
/// `handshake::ClientIntent`, checking what vanilla does with an unknown value). A packet in which
/// one field conditions another (flags) implements them by hand and goes as is into
/// [`packet_set!`].
macro_rules! packet {
    (@decode [] $name:ident { $($field:ident),* }) => {
        impl<'a> $crate::Decode<'a> for $name {
            packet!(@body 'a { $($field),* });
        }
    };
    (@decode [$lt:lifetime] $name:ident { $($field:ident),* }) => {
        impl<$lt> $crate::Decode<$lt> for $name<$lt> {
            packet!(@body $lt { $($field),* });
        }
    };
    (@body $lt:lifetime { $($field:ident),* }) => {
        fn decode(reader: &mut $crate::Reader<$lt>) -> Result<Self, $crate::Error> {
            let _ = &reader; // Unused by a packet with no fields.
            Ok(Self { $($field: $crate::Decode::decode(reader)?),* })
        }
    };
    (
        $(#[$meta:meta])*
        pub struct $name:ident $(<$lt:lifetime>)? {
            $($(#[$field_meta:meta])* pub $field:ident: $type:ty),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq)]
        pub struct $name $(<$lt>)? {
            $($(#[$field_meta])* pub $field: $type),*
        }

        impl $(<$lt>)? $crate::Encode for $name $(<$lt>)? {
            fn encode(&self, out: &mut Vec<u8>) -> Result<(), $crate::Error> {
                let _ = &out;
                $($crate::Encode::encode(&self.$field, out)?;)*
                Ok(())
            }
        }

        packet!(@decode [$($lt)?] $name { $($field),* });
    };
}

/// Defines the enumeration of the packets of one state and one direction, with `decode` and
/// [`crate::Encode`]. Each packet is designated by the name of its constant in
/// `blazerod_data::packets::<state>::<direction>`.
///
/// The variant and the type must carry the name of the constant (`PING_REQUEST =>
/// PingRequest(PingRequest)`), which is checked at compile time; a body shared under another name
/// goes through a `type` alias. `, complete` after the direction additionally requires all packets
/// to be listed.
macro_rules! packet_set {
    (@check [] $($rest:tt)*) => {};
    (@check [complete] $state:ident $direction:ident [$($id:ident)+]) => {
        const _: () = assert!(
            [$(stringify!($id)),+].len()
                == blazerod_data::packets::$state::$direction::NAMES.len(),
            "packets are missing in a state declared complete"
        );
    };
    (
        $(#[$meta:meta])*
        pub enum $name:ident $(<$lt:lifetime>)? in $state:ident::$direction:ident
        $(, $complete:ident)? {
            $($id:ident => $variant:ident($type:ty)),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq)]
        pub enum $name $(<$lt>)? {
            $($variant($type)),+
        }

        $(const _: () = assert!(
            $crate::packet::names_match(stringify!($variant), stringify!($id))
                && $crate::packet::names_match(stringify!($type), stringify!($id)),
            concat!("packet wrongly tied to the constant ", stringify!($id))
        );)+
        packet_set!(@check [$($complete)?] $state $direction [$($id)+]);

        impl $(<$lt>)? $name $(<$lt>)? {
            /// Decodes the body of a frame: ID then fields, with nothing left over.
            pub fn decode(body: &$($lt)? [u8]) -> Result<Self, $crate::Error> {
                $crate::packet::decode_whole(body, |id, reader| match id {
                    $(blazerod_data::packets::$state::$direction::$id => {
                        $crate::Decode::decode(reader).map(Self::$variant)
                    })+
                    _ => Err($crate::Error::UnknownPacket(id)),
                })
            }
        }

        impl $(<$lt>)? $crate::Encode for $name $(<$lt>)? {
            fn encode(&self, out: &mut Vec<u8>) -> Result<(), $crate::Error> {
                match self {
                    $(Self::$variant(packet) => {
                        let id = blazerod_data::packets::$state::$direction::$id;
                        $crate::Encode::encode(&$crate::VarInt(id), out)?;
                        $crate::Encode::encode(packet, out)
                    })+
                }
            }
        }
    };
}

pub(crate) use {packet, packet_set};

/// True if `name`, variant or type (path and parameters ignored), refers to the constant `id`:
/// `PingRequest` for `PING_REQUEST`.
pub(crate) const fn names_match(name: &str, id: &str) -> bool {
    let (name, id) = (name.as_bytes(), id.as_bytes());
    let (mut start, mut end) = (0, 0);
    while end < name.len() && name[end] != b'<' {
        if name[end] == b':' {
            start = end + 1;
        }
        end += 1;
    }
    let (mut i, mut j) = (start, 0);
    loop {
        while i < end && name[i] == b' ' {
            i += 1;
        }
        while j < id.len() && id[j] == b'_' {
            j += 1;
        }
        if i == end || j == id.len() {
            return i == end && j == id.len();
        }
        if name[i].to_ascii_uppercase() != id[j] {
            return false;
        }
        i += 1;
        j += 1;
    }
}

/// Like `network/PacketDecoder`: bytes after the packet are an error.
pub(crate) fn decode_whole<'a, T>(
    body: &'a [u8],
    decode: impl FnOnce(i32, &mut Reader<'a>) -> Result<T, Error>,
) -> Result<T, Error> {
    let mut reader = Reader::new(body);
    let VarInt(id) = VarInt::decode(&mut reader)?;
    let packet = decode(id, &mut reader)?;
    match reader.remaining() {
        0 => Ok(packet),
        extra => Err(Error::TrailingBytes(extra)),
    }
}

#[cfg(test)]
mod tests {
    use super::names_match;
    use crate::handshake::ClientIntent;
    use crate::ping::PingRequest;
    use crate::{Encode, List, McString, Reader, Uuid};

    packet! {
        /// Dummy shape: option, bounded list and field with a special format.
        pub struct Example<'a> {
            pub profile: Option<Uuid>,
            pub names: List<McString<'a, 16>, 2>,
            pub intent: ClientIntent,
        }
    }

    #[test]
    fn macro_handles_option_list_and_custom_fields() {
        let example = Example {
            profile: Some(Uuid(1)),
            names: List(vec![McString("a".into()), McString("b".into())]),
            intent: ClientIntent::Transfer,
        };
        let mut bytes = Vec::new();
        example.encode(&mut bytes).unwrap();
        let mut expected = vec![1];
        expected.extend_from_slice(&1u128.to_be_bytes());
        expected.extend_from_slice(&[2, 1, b'a', 1, b'b', 3]);
        assert_eq!(bytes, expected);
        let decoded = <Example as crate::Decode>::decode(&mut Reader::new(&bytes));
        assert_eq!(decoded, Ok(example));
    }

    #[test]
    fn names_must_designate_the_constant() {
        for (name, id) in [
            ("Intention", "INTENTION"),
            ("PingRequest", "PING_REQUEST"),
            ("login :: Hello < 'a >", "HELLO"),
        ] {
            assert!(names_match(name, id), "{name} {id}");
        }
        for (name, id) in [
            ("PingRequest", "PONG_RESPONSE"),
            ("Ping", "PING_REQUEST"),
            ("PingRequest", "PING"),
            ("Hello", "LOGIN_ACKNOWLEDGED"),
        ] {
            assert!(!names_match(name, id), "{name} {id}");
        }
    }

    packet_set! {
        /// A partially filled state compiles without warnings.
        pub enum Partial in status::serverbound {
            PING_REQUEST => PingRequest(PingRequest),
        }
    }

    #[test]
    fn a_partial_set_decodes_its_packets_only() {
        let ping = Partial::PingRequest(PingRequest { time: 0 });
        assert_eq!(Partial::decode(&[1, 0, 0, 0, 0, 0, 0, 0, 0]), Ok(ping));
        assert_eq!(Partial::decode(&[0]), Err(crate::Error::UnknownPacket(0)));
    }
}
