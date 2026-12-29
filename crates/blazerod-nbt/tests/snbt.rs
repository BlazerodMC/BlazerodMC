//! `snbt.tsv` holds what vanilla's `TagParser.parseAsArgument` answers, called by a Java
//! program outside the repository: the input, then where it stops and the value, or the
//! cursor, key and argument of the error. The parser was compared the same way on 2 million
//! generated inputs, and on the name of every character.

use std::fmt::Write;

use blazerod_nbt::{MAX_DEPTH, Tag, snbt};

fn text(units: impl Iterator<Item = u16>) -> String {
    units.fold(String::new(), |mut out, unit| {
        match u8::try_from(unit) {
            Ok(b @ b' '..=b'~') if b != b'\\' => out.push(b.into()),
            _ => write!(out, "\\{unit:04x}").unwrap(),
        }
        out
    })
}

fn dump(tag: &Tag, out: &mut String) {
    fn array<T: std::fmt::Display>(out: &mut String, kind: char, values: &[T]) {
        out.push(kind);
        values.iter().for_each(|v| write!(out, ",{v}").unwrap());
        out.push(';');
    }
    match tag {
        Tag::Byte(v) => write!(out, "b{v}").unwrap(),
        Tag::Short(v) => write!(out, "s{v}").unwrap(),
        Tag::Int(v) => write!(out, "i{v}").unwrap(),
        Tag::Long(v) => write!(out, "l{v}").unwrap(),
        Tag::Float(v) => write!(out, "f{:x}", v.to_bits()).unwrap(),
        Tag::Double(v) => write!(out, "d{:x}", v.to_bits()).unwrap(),
        Tag::String(v) => write!(out, "'{}'", text(v.units())).unwrap(),
        Tag::ByteArray(v) => array(out, 'B', v),
        Tag::IntArray(v) => array(out, 'I', v),
        Tag::LongArray(v) => array(out, 'L', v),
        Tag::List(values) => {
            out.push('[');
            for value in values {
                dump(value, out);
                out.push(',');
            }
            out.push(']');
        }
        Tag::Compound(compound) => {
            let mut entries: Vec<_> = compound.iter().collect();
            entries.sort_by_key(|(key, _)| key.units().collect::<Vec<_>>());
            out.push('{');
            for (key, value) in entries {
                write!(out, "{}:", text(key.units())).unwrap();
                dump(value, out);
                out.push(',');
            }
            out.push('}');
        }
    }
}

fn read(line: &str) -> String {
    let units: Vec<u16> = line.encode_utf16().collect();
    match snbt::parse_argument(&units, 0) {
        Ok((value, end)) => {
            let mut out = format!("ok {end} ");
            dump(&value, &mut out);
            out
        }
        Err(error) => {
            let mut out = format!("err {} {}", error.cursor, error.key);
            if let Some(arg) = error.arg {
                write!(out, " {}", text(arg.encode_utf16())).unwrap();
            }
            out
        }
    }
}

#[test]
fn snbt_is_read_as_vanilla_does() {
    let mut cases = 0;
    for row in include_str!("snbt.tsv").lines() {
        let (input, expected) = row.split_once('\t').unwrap();
        assert_eq!(read(input), expected, "{input}");
        cases += 1;
    }
    assert_eq!(cases, 164);
}

/// **Deviation**: vanilla has no bound and overflows its stack a few thousand deep.
#[test]
fn nesting_is_bounded() {
    for (open, inside, close) in [("[", "", "]"), ("{a:", "1", "}"), ("bool(", "1", ")")] {
        let nested = |depth: usize| {
            let line = open.repeat(depth) + inside + &close.repeat(depth);
            read(&line)
        };
        assert!(nested(MAX_DEPTH).starts_with("ok "), "{open}");
        // Where the one too many opens: its bracket, or the word of an operation.
        let at = MAX_DEPTH * open.len() + open.find('(').unwrap_or(0);
        let expected = format!("err {at} Too deeply nested");
        assert_eq!(nested(MAX_DEPTH + 1), expected);
        assert_eq!(nested(100_000), expected);
    }
}

/// `snbt_written.tsv`: SNBT, then `Tag.toString` of what vanilla reads of it. The writer was
/// compared the same way on 800 000 numbers and 300 000 generated values.
#[test]
fn snbt_is_written_as_vanilla_writes_it() {
    let mut cases = 0;
    for row in include_str!("snbt_written.tsv").lines() {
        let (line, expected) = row.split_once('\t').unwrap();
        let units: Vec<u16> = line.encode_utf16().collect();
        let (value, _) = snbt::parse_argument(&units, 0).unwrap();
        assert_eq!(
            text(snbt::to_string(&value).encode_utf16()),
            expected,
            "{row}"
        );
        cases += 1;
    }
    assert_eq!(cases, 46);
}
