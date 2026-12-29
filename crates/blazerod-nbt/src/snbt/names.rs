//! `Character.codePointOf` of Java 25 (Unicode 16), which `\\N{name}` calls.

/// The controls, which the crate does not all name as Java does (ISO 6429).
const CONTROLS: [(u8, &str); 60] = [
    (0x00, "NULL"),
    (0x01, "START OF HEADING"),
    (0x02, "START OF TEXT"),
    (0x03, "END OF TEXT"),
    (0x04, "END OF TRANSMISSION"),
    (0x05, "ENQUIRY"),
    (0x06, "ACKNOWLEDGE"),
    (0x07, "BEL"),
    (0x08, "BACKSPACE"),
    (0x09, "CHARACTER TABULATION"),
    (0x0B, "LINE TABULATION"),
    (0x0E, "SHIFT OUT"),
    (0x0F, "SHIFT IN"),
    (0x10, "DATA LINK ESCAPE"),
    (0x11, "DEVICE CONTROL ONE"),
    (0x12, "DEVICE CONTROL TWO"),
    (0x13, "DEVICE CONTROL THREE"),
    (0x14, "DEVICE CONTROL FOUR"),
    (0x15, "NEGATIVE ACKNOWLEDGE"),
    (0x16, "SYNCHRONOUS IDLE"),
    (0x17, "END OF TRANSMISSION BLOCK"),
    (0x18, "CANCEL"),
    (0x19, "END OF MEDIUM"),
    (0x1A, "SUBSTITUTE"),
    (0x1B, "ESCAPE"),
    (0x1C, "INFORMATION SEPARATOR FOUR"),
    (0x1D, "INFORMATION SEPARATOR THREE"),
    (0x1E, "INFORMATION SEPARATOR TWO"),
    (0x1F, "INFORMATION SEPARATOR ONE"),
    (0x7F, "DELETE"),
    (0x80, "PADDING CHARACTER"),
    (0x81, "HIGH OCTET PRESET"),
    (0x82, "BREAK PERMITTED HERE"),
    (0x83, "NO BREAK HERE"),
    (0x86, "START OF SELECTED AREA"),
    (0x87, "END OF SELECTED AREA"),
    (0x88, "CHARACTER TABULATION SET"),
    (0x89, "CHARACTER TABULATION WITH JUSTIFICATION"),
    (0x8A, "LINE TABULATION SET"),
    (0x8B, "PARTIAL LINE FORWARD"),
    (0x8C, "PARTIAL LINE BACKWARD"),
    (0x8D, "REVERSE LINE FEED"),
    (0x8E, "SINGLE SHIFT TWO"),
    (0x8F, "SINGLE SHIFT THREE"),
    (0x90, "DEVICE CONTROL STRING"),
    (0x91, "PRIVATE USE ONE"),
    (0x92, "PRIVATE USE TWO"),
    (0x93, "SET TRANSMIT STATE"),
    (0x94, "CANCEL CHARACTER"),
    (0x95, "MESSAGE WAITING"),
    (0x96, "START OF GUARDED AREA"),
    (0x97, "END OF GUARDED AREA"),
    (0x98, "START OF STRING"),
    (0x99, "SINGLE GRAPHIC CHARACTER INTRODUCER"),
    (0x9A, "SINGLE CHARACTER INTRODUCER"),
    (0x9B, "CONTROL SEQUENCE INTRODUCER"),
    (0x9C, "STRING TERMINATOR"),
    (0x9D, "OPERATING SYSTEM COMMAND"),
    (0x9E, "PRIVACY MESSAGE"),
    (0x9F, "APPLICATION PROGRAM COMMAND"),
];

/// The characters without a name of their own: Java calls them their block and their number.
const BLOCKS: [(&str, u32, u32); 20] = [
    ("LATIN 1 SUPPLEMENT", 0x84, 0x84),
    ("CJK UNIFIED IDEOGRAPHS EXTENSION A", 0x3400, 0x4DBF),
    ("CJK UNIFIED IDEOGRAPHS", 0x4E00, 0x9FFF),
    ("HANGUL SYLLABLES", 0xAC00, 0xD7A3),
    ("HIGH SURROGATES", 0xD800, 0xDB7F),
    ("HIGH PRIVATE USE SURROGATES", 0xDB80, 0xDBFF),
    ("LOW SURROGATES", 0xDC00, 0xDFFF),
    ("PRIVATE USE AREA", 0xE000, 0xF8FF),
    ("TANGUT", 0x17000, 0x187F7),
    ("TANGUT SUPPLEMENT", 0x18D00, 0x18D08),
    ("CJK UNIFIED IDEOGRAPHS EXTENSION B", 0x20000, 0x2A6DF),
    ("CJK UNIFIED IDEOGRAPHS EXTENSION C", 0x2A700, 0x2B739),
    ("CJK UNIFIED IDEOGRAPHS EXTENSION D", 0x2B740, 0x2B81D),
    ("CJK UNIFIED IDEOGRAPHS EXTENSION E", 0x2B820, 0x2CEA1),
    ("CJK UNIFIED IDEOGRAPHS EXTENSION F", 0x2CEB0, 0x2EBE0),
    ("CJK UNIFIED IDEOGRAPHS EXTENSION I", 0x2EBF0, 0x2EE5D),
    ("CJK UNIFIED IDEOGRAPHS EXTENSION G", 0x30000, 0x3134A),
    ("CJK UNIFIED IDEOGRAPHS EXTENSION H", 0x31350, 0x323AF),
    ("SUPPLEMENTARY PRIVATE USE AREA A", 0xF0000, 0xFFFFD),
    ("SUPPLEMENTARY PRIVATE USE AREA B", 0x100000, 0x10FFFD),
];

/// The code point of a name, in any case and between any spaces.
pub(super) fn code_point(name: &str) -> Option<u32> {
    let name = name.trim_matches(' ').to_ascii_uppercase();
    let control = CONTROLS.iter().find(|(_, known)| *known == name);
    if let Some(&(code, _)) = control {
        return Some(code.into());
    }
    // No name starts with a hyphen, and the crate overflows on one in debug.
    if name.starts_with('-') {
        return None;
    }
    // The crate also builds the names of ideographs and syllables, which Java does not have.
    let computed = ["CJK UNIFIED IDEOGRAPH-", "HANGUL SYLLABLE "];
    let named = unicode_names2::character(&name)
        .filter(|_| !computed.iter().any(|start| name.starts_with(start)));
    if let Some(c) = named
        && unicode_names2::name(c).is_some_and(|known| known.to_string() == name)
    {
        return Some(c.into());
    }
    let (block, number) = name.rsplit_once(' ')?;
    let code = u32::from_str_radix(number, 16).ok()?;
    let found = BLOCKS
        .iter()
        .any(|&(known, first, last)| known == block && (first..=last).contains(&code));
    // Without leading zeros or sign.
    (found && number == format!("{code:X}")).then_some(code)
}
