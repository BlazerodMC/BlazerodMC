//! SNBT as `StringTagVisitor` writes it (`Tag.toString`), which the errors of codecs quote.

use std::fmt::Write;

use crate::{JavaString, Tag};

/// The one line of a tag. Lone surrogates become U+FFFD.
#[must_use]
pub fn to_string(tag: &Tag) -> String {
    let mut out = String::new();
    write(tag, &mut out);
    out
}

fn write(tag: &Tag, out: &mut String) {
    // Writing to a `String` does not fail.
    let _ = match tag {
        Tag::Byte(v) => write!(out, "{v}b"),
        Tag::Short(v) => write!(out, "{v}s"),
        Tag::Int(v) => write!(out, "{v}"),
        Tag::Long(v) => write!(out, "{v}L"),
        Tag::Float(v) => write!(out, "{}f", java_float(*v)),
        Tag::Double(v) => write!(out, "{}d", java_double(*v)),
        Tag::String(v) => {
            quote(&v.to_string_lossy(), out);
            Ok(())
        }
        Tag::ByteArray(v) => array(out, "B", "B", v),
        Tag::IntArray(v) => array(out, "I", "", v),
        Tag::LongArray(v) => array(out, "L", "L", v),
        Tag::List(values) => {
            out.push('[');
            for (rank, value) in values.iter().enumerate() {
                if rank > 0 {
                    out.push(',');
                }
                write(value, out);
            }
            out.push(']');
            Ok(())
        }
        Tag::Compound(compound) => {
            let mut entries: Vec<(&JavaString, &Tag)> = compound.iter().collect();
            // `String.compareTo`: by UTF-16 units.
            entries.sort_by(|(a, _), (b, _)| a.units().cmp(b.units()));
            out.push('{');
            for (rank, (key, value)) in entries.into_iter().enumerate() {
                if rank > 0 {
                    out.push(',');
                }
                write_key(&key.to_string_lossy(), out);
                out.push(':');
                write(value, out);
            }
            out.push('}');
            Ok(())
        }
    };
}

fn array<T: std::fmt::Display>(
    out: &mut String,
    kind: &str,
    suffix: &str,
    values: &[T],
) -> std::fmt::Result {
    write!(out, "[{kind};")?;
    for (rank, value) in values.iter().enumerate() {
        let comma = if rank > 0 { "," } else { "" };
        write!(out, "{comma}{value}{suffix}")?;
    }
    out.push(']');
    Ok(())
}

fn write_key(key: &str, out: &mut String) {
    let mut chars = key.chars();
    let bare = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '.' || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
        && !key.eq_ignore_ascii_case("true")
        && !key.eq_ignore_ascii_case("false");
    if bare {
        out.push_str(key);
    } else {
        quote(key, out);
    }
}

/// `quoteAndEscape`: the quote which the first quote of the text is not.
fn quote(text: &str, out: &mut String) {
    let quote = match text.chars().find(|&c| c == '"' || c == '\'') {
        Some('"') => '\'',
        _ => '"',
    };
    out.push(quote);
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if c < ' ' => {
                let _ = write!(out, "\\x{:02X}", u32::from(c));
            }
            c => {
                if c == quote {
                    out.push('\\');
                }
                out.push(c);
            }
        }
    }
    out.push(quote);
}

/// `Float.toString`.
#[must_use]
pub fn java_float(value: f32) -> String {
    if !value.is_finite() || value == 0.0 {
        return java_double(value.into());
    }
    layout(&closest(&format!("{value:e}"), |digits| {
        let near = format!("{value:.digits$e}");
        (near.parse() == Ok(value)).then_some(near)
    }))
}

/// `Double.toString`.
#[must_use]
pub fn java_double(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() || value == 0.0 {
        let sign = if value.is_sign_negative() { "-" } else { "" };
        let what = if value == 0.0 { "0.0" } else { "Infinity" };
        return format!("{sign}{what}");
    }
    layout(&closest(&format!("{value:e}"), |digits| {
        let near = format!("{value:.digits$e}");
        (near.parse() == Ok(value)).then_some(near)
    }))
}

/// Java takes, of the decimals as short as `shortest` (of two digits at least), the closest
/// one, the even one of two as close; `round` gives it with that many decimals.
fn closest(shortest: &str, round: impl Fn(usize) -> Option<String>) -> String {
    let mantissa = shortest.split('e').next().unwrap_or(shortest);
    let digits = mantissa.chars().filter(char::is_ascii_digit).count();
    round(digits.max(2) - 1).unwrap_or_else(|| shortest.to_owned())
}

/// Plain between 0.001 and 10,000,000, else `d.ddE±n`; at least one digit after the dot.
fn layout(scientific: &str) -> String {
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let (sign, mantissa) = match mantissa.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", mantissa),
    };
    let mut digits: String = mantissa.chars().filter(|&c| c != '.').collect();
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
    }
    let fraction = |from: usize| match digits.get(from..) {
        Some(rest) if !rest.is_empty() => rest.to_owned(),
        _ => "0".to_owned(),
    };
    match exponent {
        0..=6 => {
            let whole = exponent as usize + 1;
            let zeros = "0".repeat(whole.saturating_sub(digits.len()));
            let head = &digits[..whole.min(digits.len())];
            format!("{sign}{head}{zeros}.{}", fraction(whole))
        }
        -3..=-1 => {
            let zeros = "0".repeat((-exponent - 1) as usize);
            format!("{sign}0.{zeros}{digits}")
        }
        _ => format!("{sign}{}.{}E{exponent}", &digits[..1], fraction(1)),
    }
}
