//! Ping from pre-1.7 clients (`server/network/LegacyQueryHandler`). It is not split into frames: it
//! is examined on the first bytes received.

use crate::{Decode, Error, Reader};

/// Fake protocol number announced to old clients.
const FAKE_PROTOCOL_VERSION: i32 = 127;

/// Legacy status request, started by the byte `0xFE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LegacyPing {
    /// Before 1.4: the byte `0xFE` alone.
    Beta,
    /// 1.4 and 1.5: `FE 01`.
    V1_4,
    /// 1.6: `FE 01` followed by the `MC|PingHost` message.
    V1_6 { host: String, port: i32 },
}

/// String preceded by its number of UTF-16 units, big-endian.
fn legacy_string(reader: &mut Reader<'_>) -> Option<String> {
    let len = usize::try_from(i16::decode(reader).ok()?).ok()?;
    let (units, _) = reader.take(len * 2).ok()?.as_chunks();
    let units = units.iter().map(|&pair| u16::from_be_bytes(pair));
    Some(
        char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect(),
    )
}

impl LegacyPing {
    /// `None` if these bytes are not a legacy ping: the connection must then handle them normally.
    pub fn parse(data: &[u8]) -> Option<Self> {
        let mut reader = Reader::new(data);
        let reader = &mut reader;
        if u8::decode(reader).ok()? != 0xfe {
            return None;
        }
        if reader.remaining() == 0 {
            return Some(Self::Beta);
        }
        if u8::decode(reader).ok()? != 1 {
            return None;
        }
        if reader.remaining() == 0 {
            return Some(Self::V1_4);
        }
        if u8::decode(reader).ok()? != 0xfa || legacy_string(reader)? != "MC|PingHost" {
            return None;
        }
        let payload = usize::from(u16::decode(reader).ok()?);
        if reader.remaining() != payload || u8::decode(reader).ok()? < 73 {
            return None;
        }
        let host = legacy_string(reader)?;
        let port = i32::decode(reader).ok()?;
        (port <= 65535).then_some(Self::V1_6 { host, port })
    }

    /// The complete response to send before closing the connection.
    pub fn response(
        &self,
        motd: &str,
        version: &str,
        online: i32,
        max: i32,
    ) -> Result<Vec<u8>, Error> {
        let body = match self {
            Self::Beta => format!("{motd}§{online}§{max}"),
            Self::V1_4 | Self::V1_6 { .. } => {
                format!("§1\0{FAKE_PROTOCOL_VERSION}\0{version}\0{motd}\0{online}\0{max}")
            }
        };
        let len = body.encode_utf16().count();
        let prefix = u16::try_from(len).map_err(|_| Error::TooLong {
            len,
            max: usize::from(u16::MAX),
        })?;
        let mut out = vec![0xff];
        out.extend_from_slice(&prefix.to_be_bytes());
        out.extend(body.encode_utf16().flat_map(u16::to_be_bytes));
        Ok(out)
    }
}
