//! What reading asks of its sources, `JsonOps` and `NbtOps`.

use std::borrow::Cow;

use blazerod_nbt::Tag;

use crate::Arg;
use crate::json::Json;

pub(crate) trait Node: Clone {
    /// `None`: not a string; `Some(None)`: a lone surrogate, which a `str` cannot hold.
    fn text(&self) -> Option<Option<Cow<'_, str>>>;
    fn is_map(&self) -> bool;
    fn elements(&self) -> Option<Cow<'_, [Self]>>;
    /// Field of an object; `JsonOps` takes a `null` field as absent.
    fn field(&self, key: &str) -> Option<&Self>;
    fn boolean(&self) -> Option<bool>;
    /// `Codec.FLOAT`, `None` also for what is not a number.
    fn float(&self) -> Option<f32>;
    /// `Codec.INT`. `None`: not a number; `Some(None)`: vanilla throws.
    fn int(&self) -> Option<Option<i32>>;
    /// Translation argument kept as it is, strings aside.
    fn scalar(&self) -> Option<Arg>;
    /// Why converting an argument to a Java object would throw.
    fn unconvertible(&self) -> Option<&'static str>;
}

const NUMBER_RANGE: &str = "number out of range";

impl Node for Json {
    fn text(&self) -> Option<Option<Cow<'_, str>>> {
        match self {
            Json::String(value) => Some(Some(Cow::Borrowed(value))),
            _ => None,
        }
    }

    fn is_map(&self) -> bool {
        matches!(self, Json::Object(_))
    }

    fn elements(&self) -> Option<Cow<'_, [Self]>> {
        match self {
            Json::Array(elements) => Some(Cow::Borrowed(elements)),
            _ => None,
        }
    }

    fn field(&self, key: &str) -> Option<&Self> {
        self.get(key).filter(|value| **value != Json::Null)
    }

    fn boolean(&self) -> Option<bool> {
        match self {
            Json::Bool(value) => Some(*value),
            _ => None,
        }
    }

    fn float(&self) -> Option<f32> {
        match self {
            Json::Number(text) => text.parse().ok(),
            _ => None,
        }
    }

    /// The fraction is cut off, a large number wraps around.
    fn int(&self) -> Option<Option<i32>> {
        let Json::Number(text) = self else {
            return None;
        };
        if let Ok(value) = text.parse::<i64>() {
            return Some(Some(value as i32));
        }
        Some(decimal(text).map(|(digits, scale)| low_bits(&digits, scale)))
    }

    fn scalar(&self) -> Option<Arg> {
        match self {
            Json::Bool(value) => Some(Arg::Bool(*value)),
            Json::Number(text) => Some(number(text)),
            _ => None,
        }
    }

    /// A `null` inside the value, or a number out of [`decimal`] (`ExtraCodecs.JAVA`).
    fn unconvertible(&self) -> Option<&'static str> {
        let inside = |value: &Json| match value {
            Json::Null => Some("null in an argument"),
            _ => value.unconvertible(),
        };
        match self {
            Json::Number(text) => decimal(text).is_none().then_some(NUMBER_RANGE),
            Json::Array(elements) => elements.iter().find_map(inside),
            Json::Object(entries) => entries.iter().find_map(|(_, value)| inside(value)),
            _ => None,
        }
    }
}

impl Node for Tag {
    fn text(&self) -> Option<Option<Cow<'_, str>>> {
        let Tag::String(value) = self else {
            return None;
        };
        Some(match std::str::from_utf8(value.as_bytes()) {
            // Without U+0000 or a character outside the BMP, Modified UTF-8 is UTF-8.
            Ok(value) => Some(Cow::Borrowed(value)),
            Err(_) => {
                let units: Vec<_> = value.units().collect();
                String::from_utf16(&units).ok().map(Cow::Owned)
            }
        })
    }

    fn is_map(&self) -> bool {
        matches!(self, Tag::Compound(_))
    }

    /// Arrays are lists too (`CollectionTag`).
    fn elements(&self) -> Option<Cow<'_, [Self]>> {
        Some(match self {
            Tag::List(list) => Cow::Borrowed(list),
            Tag::ByteArray(v) => v.iter().map(|&v| Tag::Byte(v)).collect(),
            Tag::IntArray(v) => v.iter().map(|&v| Tag::Int(v)).collect(),
            Tag::LongArray(v) => v.iter().map(|&v| Tag::Long(v)).collect(),
            _ => return None,
        })
    }

    fn field(&self, key: &str) -> Option<&Self> {
        match self {
            Tag::Compound(compound) => compound.get(key),
            _ => None,
        }
    }

    /// Any number which is not zero (`NbtOps.getBooleanValue`).
    fn boolean(&self) -> Option<bool> {
        Some(match *self {
            Tag::Byte(v) => v != 0,
            Tag::Short(v) => v != 0,
            Tag::Int(v) => v != 0,
            Tag::Long(v) => v != 0,
            Tag::Float(v) => v != 0.0,
            Tag::Double(v) => v != 0.0,
            _ => return None,
        })
    }

    fn float(&self) -> Option<f32> {
        Some(match *self {
            Tag::Byte(v) => v.into(),
            Tag::Short(v) => v.into(),
            Tag::Int(v) => v as f32,
            Tag::Long(v) => v as f32,
            Tag::Float(v) => v,
            Tag::Double(v) => v as f32,
            _ => return None,
        })
    }

    /// `Number.intValue`: `as` converts as Java does.
    fn int(&self) -> Option<Option<i32>> {
        Some(Some(match *self {
            Tag::Byte(v) => v.into(),
            Tag::Short(v) => v.into(),
            Tag::Int(v) => v,
            Tag::Long(v) => v as i32,
            Tag::Float(v) => v as i32,
            Tag::Double(v) => v as i32,
            _ => return None,
        }))
    }

    fn scalar(&self) -> Option<Arg> {
        Some(match *self {
            Tag::Byte(v) => Arg::Byte(v),
            Tag::Short(v) => Arg::Short(v),
            Tag::Int(v) => Arg::Int(v),
            Tag::Long(v) => Arg::Long(v),
            Tag::Float(v) => Arg::Float(v),
            Tag::Double(v) => Arg::Double(v),
            _ => return None,
        })
    }

    fn unconvertible(&self) -> Option<&'static str> {
        None
    }
}

/// The low 32 bits of the integer part (`BigDecimal.intValue`).
fn low_bits(digits: &str, scale: i64) -> i32 {
    let kept = digits.len() - (scale.max(0) as usize).min(digits.len());
    let mut low = digits[..kept].bytes().fold(0_i32, |low, byte| {
        if byte == b'-' {
            return low;
        }
        low.wrapping_mul(10).wrapping_add(i32::from(byte - b'0'))
    });
    // From 10³² on, the low 32 bits are zero.
    for _ in 0..(-scale).clamp(0, 32) {
        low = low.wrapping_mul(10);
    }
    if digits.starts_with('-') {
        low.wrapping_neg()
    } else {
        low
    }
}

/// The number as signed digits and a scale: `digits × 10^-scale`. `None` outside what Gson
/// converts to a `BigDecimal` (a scale of 10,000 or more). The length of the text is already
/// bounded by [`json`].
fn decimal(text: &str) -> Option<(String, i64)> {
    let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let exponent: i64 = exponent.parse().ok()?;
    let scale = (fraction.len() as i64).checked_sub(exponent)?;
    (scale.unsigned_abs() < 10_000).then(|| (format!("{whole}{fraction}"), scale))
}

/// The smallest type which holds the number (`JsonOps.convertTo`): an integer if it is exactly
/// one, else a `float` if nothing is lost, else a `double`.
fn number(text: &str) -> Arg {
    if let Some(value) = integer(text) {
        return if let Ok(value) = i8::try_from(value) {
            Arg::Byte(value)
        } else if let Ok(value) = i16::try_from(value) {
            Arg::Short(value)
        } else if let Ok(value) = i32::try_from(value) {
            Arg::Int(value)
        } else {
            Arg::Long(value)
        };
    }
    // The JSON grammar is also that of `f64`, which overflows to infinity as Java does.
    let value: f64 = text.parse().unwrap_or(f64::NAN);
    if f64::from(value as f32) == value {
        Arg::Float(value as f32)
    } else {
        Arg::Double(value)
    }
}

/// `BigDecimal.longValueExact`.
fn integer(text: &str) -> Option<i64> {
    let (mut digits, mut scale) = decimal(text)?;
    if digits.bytes().all(|byte| matches!(byte, b'0' | b'-')) {
        return Some(0);
    }
    while scale > 0 && digits.ends_with('0') {
        digits.pop();
        scale -= 1;
    }
    let value: i64 = digits.parse().ok()?;
    value.checked_mul(10_i64.checked_pow(u32::try_from(-scale).ok()?)?)
}
