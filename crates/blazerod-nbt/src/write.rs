//! Writing (`Tag.write` of each type).

use crate::{Compound, Error, JavaString, Tag};

/// Writes a document with a named root, with an empty name like `NbtIo.write`. As in vanilla
/// (`StringFallbackDataOutput`), a string of more than 65,535 bytes is replaced with an empty
/// string.
pub fn write_named(root: &Compound, out: &mut Vec<u8>) {
    out.extend([10, 0, 0]);
    Writer::new(out).compound(root);
}

/// Writes a value without a root name (`NbtIo.writeAnyTag`); `None` writes a `TAG_End`. A string
/// that is too long is an error and `out` stays unchanged.
pub fn write_network(tag: Option<&Tag>, out: &mut Vec<u8>) -> Result<(), Error> {
    let start = out.len();
    let Some(tag) = tag else {
        out.push(0);
        return Ok(());
    };
    out.push(tag.id());
    let mut writer = Writer::new(out);
    writer.payload(tag);
    if writer.string_too_long {
        out.truncate(start);
        return Err(Error::StringTooLong);
    }
    Ok(())
}

struct Writer<'a> {
    out: &'a mut Vec<u8>,
    string_too_long: bool,
}

impl<'a> Writer<'a> {
    fn new(out: &'a mut Vec<u8>) -> Self {
        Self {
            out,
            string_too_long: false,
        }
    }

    fn length(&mut self, length: usize) {
        self.out.extend((length as i32).to_be_bytes());
    }

    fn string(&mut self, value: &JavaString) {
        let bytes = value.as_bytes();
        match u16::try_from(bytes.len()) {
            Ok(length) => {
                self.out.extend(length.to_be_bytes());
                self.out.extend(bytes);
            }
            Err(_) => {
                self.out.extend([0, 0]);
                self.string_too_long = true;
            }
        }
    }

    fn payload(&mut self, tag: &Tag) {
        match tag {
            Tag::Byte(v) => self.out.extend(v.to_be_bytes()),
            Tag::Short(v) => self.out.extend(v.to_be_bytes()),
            Tag::Int(v) => self.out.extend(v.to_be_bytes()),
            Tag::Long(v) => self.out.extend(v.to_be_bytes()),
            // `DataOutputStream` writes a canonical NaN, and `valueOf` excludes -0.0.
            Tag::Float(v) => {
                let v = if *v == 0.0 { 0.0 } else { *v };
                let bits = if v.is_nan() { 0x7fc0_0000 } else { v.to_bits() };
                self.out.extend(bits.to_be_bytes());
            }
            Tag::Double(v) => {
                let v = if *v == 0.0 { 0.0 } else { *v };
                let bits = if v.is_nan() {
                    0x7ff8_0000_0000_0000
                } else {
                    v.to_bits()
                };
                self.out.extend(bits.to_be_bytes());
            }
            Tag::ByteArray(values) => {
                self.length(values.len());
                self.out.extend(values.iter().map(|&v| v as u8));
            }
            Tag::String(value) => self.string(value),
            Tag::List(list) => self.list(list),
            Tag::Compound(compound) => self.compound(compound),
            Tag::IntArray(values) => {
                self.length(values.len());
                self.out.extend(values.iter().flat_map(|v| v.to_be_bytes()));
            }
            Tag::LongArray(values) => {
                self.length(values.len());
                self.out.extend(values.iter().flat_map(|v| v.to_be_bytes()));
            }
        }
    }

    fn entry(&mut self, key: &JavaString, tag: &Tag) {
        self.out.push(tag.id());
        self.string(key);
        self.payload(tag);
    }

    fn compound(&mut self, compound: &Compound) {
        for (key, tag) in compound.iter() {
            self.entry(key, tag);
        }
        self.out.push(0);
    }

    /// `ListTag.write`: common type, or wrapping compounds if they differ.
    fn list(&mut self, list: &[Tag]) {
        let first = list.first().map_or(0, Tag::id);
        let id = if list.iter().all(|tag| tag.id() == first) {
            first
        } else {
            10
        };
        self.out.push(id);
        self.length(list.len());
        for tag in list {
            match tag {
                // A `{"": …}` compound is wrapped too, otherwise reading would unwrap it.
                Tag::Compound(c) if !c.is_wrapper() => self.compound(c),
                _ if id == 10 => {
                    self.entry(&JavaString::default(), tag);
                    self.out.push(0);
                }
                _ => self.payload(tag),
            }
        }
    }
}

impl Compound {
    /// Whether, once written, it nests more than `levels` compounds and lists, itself counted:
    /// past [`crate::MAX_DEPTH`] with what holds it, it cannot be read back.
    #[must_use]
    pub fn nests_more_than(&self, levels: usize) -> bool {
        let Some(below) = levels.checked_sub(1) else {
            return true;
        };
        self.iter().any(|(_, tag)| tag.nests_more_than(below))
    }
}

impl Tag {
    /// The same as [`Compound::nests_more_than`], for any value.
    #[must_use]
    pub fn nests_more_than(&self, levels: usize) -> bool {
        match self {
            Tag::Compound(compound) => compound.nests_more_than(levels),
            Tag::List(list) => {
                let Some(below) = levels.checked_sub(1) else {
                    return true;
                };
                let first = list.first().map_or(0, Tag::id);
                // As `Writer::list` wraps them.
                let wraps = first == 10 || list.iter().any(|tag| tag.id() != first);
                list.iter().any(|tag| match tag {
                    Tag::Compound(compound) if !compound.is_wrapper() => {
                        compound.nests_more_than(below)
                    }
                    tag if wraps => below == 0 || tag.nests_more_than(below - 1),
                    tag => tag.nests_more_than(below),
                })
            }
            _ => false,
        }
    }
}
