//! Java Modified UTF-8 (`DataInput.readUTF`, `DataOutput.writeUTF`).

use std::borrow::Cow;

use crate::Error;

/// Java string, lone surrogates included, in canonical Modified UTF-8: two strings equal in Java
/// have the same bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct JavaString(Box<[u8]>);

impl JavaString {
    pub fn from_units(units: impl IntoIterator<Item = u16>) -> Self {
        let mut out = Vec::new();
        for unit in units {
            let low = 0x80 | (unit & 0x3f) as u8;
            match unit {
                0x0001..=0x007f => out.push(unit as u8),
                0x0000 | 0x0080..=0x07ff => out.extend([0xc0 | (unit >> 6) as u8, low]),
                _ => {
                    let middle = 0x80 | (unit >> 6 & 0x3f) as u8;
                    out.extend([0xe0 | (unit >> 12) as u8, middle, low]);
                }
            }
        }
        Self(out.into())
    }

    /// The UTF-16 units, like `String.charAt`.
    pub fn units(&self) -> impl Iterator<Item = u16> {
        let mut rest = &self.0[..];
        std::iter::from_fn(move || decode_unit(&mut rest)?.ok())
    }

    /// The bytes as written, without the length.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// `String.length`: one lead byte per unit.
    pub fn len_utf16(&self) -> usize {
        self.0.iter().filter(|&&b| b & 0xc0 != 0x80).count()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Lone surrogates become U+FFFD.
    pub fn to_string_lossy(&self) -> String {
        char::decode_utf16(self.units())
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    }

    /// Like `readUTF`: overlong forms and the raw zero byte are accepted, then normalized;
    /// `10xxxxxx` or `1111xxxx` lead bytes and truncated sequences are rejected.
    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.iter().all(|&b| matches!(b, 1..=0x7f)) {
            return Ok(Self(bytes.into()));
        }
        let mut rest = bytes;
        let units = std::iter::from_fn(|| decode_unit(&mut rest));
        Ok(Self::from_units(units.collect::<Result<Vec<_>, _>>()?))
    }
}

fn decode_unit(bytes: &mut &[u8]) -> Option<Result<u16, Error>> {
    let (&first, mut rest) = bytes.split_first()?;
    // The lead byte states the length through its high bits: `0`, `110` or `1110`.
    let (mut unit, following) = if first < 0x80 {
        (u16::from(first), 0)
    } else if first & 0xe0 == 0xc0 {
        (u16::from(first & 0x1f), 1)
    } else if first & 0xf0 == 0xe0 {
        (u16::from(first & 0x0f), 2)
    } else {
        return Some(Err(Error::InvalidString));
    };
    for _ in 0..following {
        let Some((&next, tail)) = rest.split_first().filter(|(b, _)| **b & 0xc0 == 0x80) else {
            return Some(Err(Error::InvalidString));
        };
        unit = unit << 6 | u16::from(next & 0x3f);
        rest = tail;
    }
    *bytes = rest;
    Some(Ok(unit))
}

/// Without U+0000 or characters outside the BMP, UTF-8 is already Modified UTF-8.
fn is_canonical(value: &str) -> bool {
    value.bytes().all(|b| b != 0 && b < 0xf0)
}

/// Canonical form of a `&str`, without allocation when these are its bytes.
pub(crate) fn canonical(value: &str) -> Cow<'_, [u8]> {
    if is_canonical(value) {
        Cow::Borrowed(value.as_bytes())
    } else {
        Cow::Owned(JavaString::from(value).0.into_vec())
    }
}

impl From<&str> for JavaString {
    fn from(value: &str) -> Self {
        if is_canonical(value) {
            // A single allocation, of the right size.
            Self(value.as_bytes().into())
        } else {
            Self::from_units(value.encode_utf16())
        }
    }
}

impl PartialEq<str> for JavaString {
    fn eq(&self, other: &str) -> bool {
        *self.0 == *canonical(other)
    }
}

#[cfg(test)]
mod tests {
    use super::JavaString;
    use crate::Error;

    #[test]
    fn head_and_continuation_bounds() {
        // The trailing zero byte rules out the ASCII shortcut.
        let edge = JavaString::decode(&[0x7f, 0]).unwrap();
        assert!(edge.units().eq([0x7f, 0]));
        for invalid in [&[0xf0, 0x80, 0x80][..], &[0xc2, 0xc0]] {
            let read = JavaString::decode(invalid);
            assert_eq!(read, Err(Error::InvalidString), "{invalid:?}");
        }
    }
}
