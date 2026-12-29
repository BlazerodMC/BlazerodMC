//! Reading digits and UUIDs as Java does.

use blazerod_protocol::Uuid;

/// The ASCII form of a decimal digit of any script of the basic multilingual plane.
pub fn decimal_digit(c: char) -> Option<char> {
    const ZEROS: [u32; 37] = [
        0x0030, 0x0660, 0x06F0, 0x07C0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0BE6, 0x0C66,
        0x0CE6, 0x0D66, 0x0DE6, 0x0E50, 0x0ED0, 0x0F20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946,
        0x19D0, 0x1A80, 0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0,
        0xA9F0, 0xAA50, 0xABF0, 0xFF10,
    ];
    ZEROS
        .iter()
        .find_map(|&zero| (c as u32).checked_sub(zero).filter(|&d| d < 10))
        .and_then(|d| char::from_digit(d, 10))
}

/// The digits `Character.digit` reads in base 16, in ASCII: the decimal digits of any script and
/// the fullwidth letters. The rest is left as is.
pub(crate) fn hex_digits(text: &str) -> String {
    let digit = |c: char| match c {
        '\u{ff21}'..='\u{ff26}' | '\u{ff41}'..='\u{ff46}' => {
            char::from_u32(u32::from(c) - 0xfee0).unwrap_or(c)
        }
        _ => decimal_digit(c).unwrap_or(c),
    };
    text.chars().map(digit).collect()
}

/// `UUID.fromString`: five groups of any length, at most 36 characters in total, of which only the
/// low-order digits are kept.
pub fn java_uuid(text: &str) -> Option<Uuid> {
    let text = hex_digits(text);
    let groups: Vec<_> = text.split('-').collect();
    if text.len() > 36 || groups.len() != 5 {
        return None;
    }
    let mut id = 0;
    for (group, digits) in groups.into_iter().zip([8, 4, 4, 4, 12]) {
        let value = i64::from_str_radix(group, 16).ok()? as u128;
        id = id << (4 * digits) | value & ((1 << (4 * digits)) - 1);
    }
    Some(Uuid(id))
}
