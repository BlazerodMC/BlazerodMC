//! Plain text, like `Component.getString` on a dedicated server.

use std::{fmt::LowerExp, str::FromStr};

use crate::{Arg, Content, Text, Translation, encode::Out};

pub(crate) const DEFAULT_ATLAS: &str = "minecraft:blocks";

// `ENGLISH` table of translations, sorted by key, extracted from the jar by `cargo xtask vanilla`.
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/generated/run cargo xtask vanilla/en_us.rs"
));

pub(crate) fn english(key: &str) -> Option<&'static str> {
    let index = ENGLISH.binary_search_by_key(&key, |(key, _)| key).ok()?;
    Some(ENGLISH[index].1)
}

/// How many arguments `format` takes.
pub(crate) fn places(format: &str) -> usize {
    let parts = decompose(format, usize::MAX).unwrap_or_default();
    let places = parts.into_iter().filter_map(Result::err);
    places.max().map_or(0, |last| last + 1)
}

/// `Component.getString` stops at this length.
const MAX_LENGTH: usize = 1_048_576;
/// Maximum work: one per component and per piece, plus the bytes of each split format. Vanilla only
/// splits a format once and bounds nothing; here the worst known text stops after a fraction of a
/// second.
const MAX_WORK: usize = 1 << 22;

struct Plain {
    out: String,
    length: usize,
    work: usize,
}

impl Text {
    /// The text without style, translated into English, for the console and logs.
    pub fn plain(&self) -> String {
        let mut plain = Plain {
            out: String::new(),
            length: 0,
            work: MAX_WORK,
        };
        plain.text(self);
        plain.out
    }
}

impl Plain {
    /// False when the work is exhausted.
    fn spend(&mut self, cost: usize) -> bool {
        self.work = self.work.saturating_sub(cost);
        self.work > 0
    }

    fn push(&mut self, value: &str) {
        for c in value.chars() {
            if self.length + c.len_utf16() > MAX_LENGTH {
                self.length = MAX_LENGTH;
                // Nothing more can come out: no point continuing.
                self.work = 0;
                return;
            }
            self.length += c.len_utf16();
            self.out.push(c);
        }
    }

    fn text(&mut self, text: &Text) {
        if !self.spend(1) {
            return;
        }
        match &text.content {
            Content::Literal(value) => self.push(value),
            Content::Translate(value) => self.translation(value),
            // `KeybindResolver`: without a client, the name of the key.
            Content::Keybind(name) => self.push(name),
            // Unresolved, a score displays nothing.
            Content::Score(_) => {}
            Content::Atlas(atlas) => match &atlas.fallback {
                Some(fallback) => self.text(fallback),
                None => {
                    self.push("[");
                    self.push(short(&atlas.sprite));
                    if atlas.atlas != DEFAULT_ATLAS {
                        self.push("@");
                        self.push(short(&atlas.atlas));
                    }
                    self.push("]");
                }
            },
        }
        for child in &text.children {
            self.text(child);
        }
    }

    /// `TranslatableContents.decompose`: an invalid format stays as is.
    fn translation(&mut self, value: &Translation) {
        let format = english(&value.key)
            .or(value.fallback.as_deref())
            .unwrap_or(&value.key);
        if !self.spend(format.len()) {
            return;
        }
        let Some(parts) = decompose(format, value.args.len()) else {
            return self.push(format);
        };
        for part in parts {
            if !self.spend(1) {
                return;
            }
            match part {
                Ok(literal) => self.push(literal),
                Err(index) => match &value.args[index] {
                    Arg::Text(text) => self.text(text),
                    Arg::String(value) => self.push(value),
                    scalar => self.push(&String::scalar(scalar)),
                },
            }
        }
    }
}

fn short(identifier: &str) -> &str {
    identifier.strip_prefix("minecraft:").unwrap_or(identifier)
}

/// Pieces of a format: text, or position of an argument. `None` for what vanilla rejects: isolated
/// `%`, a conversion other than `%s`, missing argument.
fn decompose(mut format: &str, args: usize) -> Option<Vec<Result<&str, usize>>> {
    let mut parts = Vec::new();
    let mut next = 0;
    while let Some(start) = format.find('%') {
        parts.push(Ok(&format[..start]));
        let after = &format[start + 1..];
        if let Some(rest) = after.strip_prefix('%') {
            parts.push(Ok("%"));
            format = rest;
            continue;
        }
        let digits = after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (index, conversion) = if digits == 0 {
            next += 1;
            (next - 1, after)
        } else {
            // `Integer.parseInt`: beyond `i32`, the format is rejected.
            let number: i32 = after[..digits].parse().ok()?;
            let index = usize::try_from(number).ok()?.checked_sub(1)?;
            (index, after[digits..].strip_prefix('$')?)
        };
        format = conversion.strip_prefix('s')?;
        if index >= args {
            return None;
        }
        parts.push(Err(index));
    }
    parts.push(Ok(format));
    Some(parts)
}

/// `Float.toString` and `Double.toString`: shortest digits (at least two), in scientific notation
/// outside `[1e-3, 1e7[`.
pub(crate) fn java_float<T>(value: T) -> String
where
    T: Into<f64> + LowerExp + FromStr + PartialEq + Copy,
{
    let wide: f64 = value.into();
    if !wide.is_finite() {
        let name = if wide.is_nan() { "NaN" } else { "Infinity" };
        let sign = if wide < 0.0 { "-" } else { "" };
        return format!("{sign}{name}");
    }
    // Among the shortest, Java takes the one closest to the exact value, which fixed-precision
    // rounding does and `{:e}` does not always do.
    let shortest = format!("{value:e}");
    let mantissa = shortest.split('e').next().unwrap_or_default();
    let count = mantissa.chars().filter(char::is_ascii_digit).count();
    let nearest = format!("{value:.*e}", count.max(2) - 1);
    let round_trips = nearest.parse::<T>().is_ok_and(|parsed| parsed == value);
    let scientific = if round_trips { nearest } else { shortest };
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if !(-3..7).contains(&exponent) && wide != 0.0 {
        return format!("{mantissa}E{exponent}");
    }
    let sign = if mantissa.starts_with('-') { "-" } else { "" };
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    if exponent < 0 {
        let zeros = "0".repeat(exponent.unsigned_abs() as usize - 1);
        return format!("{sign}0.{zeros}{}", digits.trim_end_matches('0'));
    }
    let point = exponent as usize + 1;
    let digits = format!("{digits:0<width$}", width = point + 1);
    let (integer, fraction) = digits.split_at(point);
    let fraction = fraction.trim_end_matches('0');
    let fraction = if fraction.is_empty() { "0" } else { fraction };
    format!("{sign}{integer}.{fraction}")
}
