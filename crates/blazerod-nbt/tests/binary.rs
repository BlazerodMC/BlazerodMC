use blazerod_nbt::*;

fn s(value: &str) -> Tag {
    Tag::String(value.into())
}

fn compound<const N: usize>(entries: [(&str, Tag); N]) -> Compound {
    let mut compound = Compound::new();
    for (key, tag) in entries {
        compound.insert(key, tag);
    }
    compound
}

fn network(tag: &Tag) -> Vec<u8> {
    let mut out = Vec::new();
    write_network(Some(tag), &mut out).unwrap();
    out
}

fn read(data: &[u8]) -> Result<Tag, Error> {
    let (tag, used) = read_network(data, DEFAULT_QUOTA)?;
    assert_eq!(used, data.len());
    Ok(tag.unwrap())
}

fn sample() -> Compound {
    compound([
        ("byte", Tag::Byte(-1)),
        ("short", Tag::Short(-2)),
        ("int", Tag::Int(3)),
        ("long", Tag::Long(i64::MIN)),
        ("float", Tag::Float(1.5)),
        ("double", Tag::Double(-2.25)),
        ("bytes", Tag::ByteArray(vec![-1, 0, 1])),
        ("string", s("é\0😀")),
        ("empty", Tag::List(vec![])),
        ("list", Tag::List(vec![Tag::Int(1), Tag::Int(2)])),
        ("mixed", Tag::List(vec![Tag::Int(1), s("a")])),
        ("nested", Tag::Compound(compound([("z", Tag::Byte(1))]))),
        ("ints", Tag::IntArray(vec![i32::MIN, 7])),
        ("longs", Tag::LongArray(vec![-1])),
    ])
}

#[test]
fn round_trips_every_type_in_order() {
    let root = sample();
    let mut bytes = Vec::new();
    write_named(&root, &mut bytes);
    let used = bytes.len();
    bytes.push(0xff);
    let (again, consumed) = read_named(&bytes, DEFAULT_QUOTA).unwrap();
    assert_eq!((&again, consumed), (&root, used));
    assert!(again.iter().map(|e| e.0).eq(root.iter().map(|e| e.0)));

    let tag = Tag::Compound(root);
    assert_eq!(read(&network(&tag)), Ok(tag));
}

#[test]
fn exact_bytes() {
    let root = compound([("a", Tag::Short(258))]);
    let mut named = Vec::new();
    write_named(&root, &mut named);
    assert_eq!(named, [10, 0, 0, 2, 0, 1, b'a', 1, 2, 0]);
    assert_eq!(network(&Tag::Compound(root)), [10, 2, 0, 1, b'a', 1, 2, 0]);

    let mut end = Vec::new();
    write_network(None, &mut end).unwrap();
    assert_eq!(end, [0]);
    assert_eq!(read_network(&end, 0), Ok((None, 1)));
}

#[test]
fn root_name_is_skipped_unchecked() {
    let data = [10, 0, 1, 0xff, 0];
    assert_eq!(read_named(&data, 100), Ok((Compound::new(), 5)));
    assert_eq!(read_named(&[8, 0, 0, 0, 0], 100), Err(Error::NotCompound));
}

#[test]
fn heterogeneous_list_is_wrapped() {
    let wrapper = Tag::Compound(compound([("", Tag::Byte(9))]));
    let list = Tag::List(vec![Tag::Byte(1), wrapper.clone()]);
    let bytes = network(&list);
    let expected = [
        9, 10, 0, 0, 0, 2, // list of compounds
        1, 0, 0, 1, 0, // {"": 1b}
        10, 0, 0, 1, 0, 0, 9, 0, 0, // {"": {"": 9b}}
    ];
    assert_eq!(bytes, expected);
    assert_eq!(read(&bytes), Ok(list));

    // A homogeneous list of `{"": …}` compounds wraps them too.
    let list = Tag::List(vec![wrapper]);
    assert_eq!(read(&network(&list)), Ok(list));
}

#[test]
fn modified_utf8_matches_java() {
    let units = vec![0x0000, 0x0041, 0x07ff, 0x0800, 0xd83d, 0xde00, 0xdc00];
    let tag = Tag::String(JavaString::from_units(units));
    let bytes = network(&tag);
    let expected = [
        8, 0, 17, 0xc0, 0x80, 0x41, 0xdf, 0xbf, 0xe0, 0xa0, 0x80, // U+0000 to U+0800
        0xed, 0xa0, 0xbd, 0xed, 0xb8, 0x80, // surrogate pair
        0xed, 0xb0, 0x80, // lone surrogate
    ];
    assert_eq!(bytes, expected);
    assert_eq!(read(&bytes), Ok(tag));

    // `readUTF` accepts the raw zero byte and overlong forms.
    assert_eq!(read(&[8, 0, 1, 0]), Ok(s("\0")));
    assert_eq!(read(&[8, 0, 2, 0xc1, 0x81]), Ok(s("A")));
    for invalid in [
        &[0x80][..],
        &[0xf0, 0x9f, 0x98, 0x80],
        &[0xc3],
        &[0xc3, 0x41],
    ] {
        let mut data = vec![8, 0, invalid.len() as u8];
        data.extend(invalid);
        assert_eq!(read(&data), Err(Error::InvalidString), "{invalid:?}");
    }
}

#[test]
fn oversized_string() {
    let long = s(&"a".repeat(65_536));
    let mut out = vec![42];
    assert_eq!(
        write_network(Some(&long), &mut out),
        Err(Error::StringTooLong)
    );
    assert_eq!(out, [42]);

    let mut named = Vec::new();
    write_named(&compound([("k", long)]), &mut named);
    let expected = compound([("k", s(""))]);
    assert_eq!(read_named(&named, 1000).unwrap().0, expected);
}

#[test]
fn normalizes_floats_like_java() {
    let Ok(Tag::Float(zero)) = read(&[5, 0x80, 0, 0, 0]) else {
        panic!("float expected");
    };
    assert_eq!(zero.to_bits(), 0);
    let nan = Tag::Float(f32::from_bits(0xffff_ffff));
    assert_eq!(network(&nan), [5, 0x7f, 0xc0, 0, 0]);
}

#[test]
fn duplicate_key_keeps_the_last_value() {
    let data = [10, 1, 0, 1, b'a', 1, 1, 0, 1, b'a', 2, 0];
    let expected = Tag::Compound(compound([("a", Tag::Byte(2))]));
    assert_eq!(read(&data), Ok(expected));
}

#[test]
fn rejects_bad_lists_and_types() {
    assert_eq!(read(&[13]), Err(Error::InvalidType(13)));
    assert_eq!(read(&[9, 0, 0, 0, 0, 1]), Err(Error::MissingListType));
    assert_eq!(read(&[9, 1, 0xff, 0, 0, 0]), Err(Error::NegativeLength));
    assert_eq!(read(&[7, 0xff, 0, 0, 0]), Err(Error::NegativeLength));
    // Vanilla does not check the type of an empty list.
    assert_eq!(read(&[9, 99, 0, 0, 0, 0]), Ok(Tag::List(vec![])));
}

#[test]
fn huge_announced_lengths() {
    for id in [7, 11, 12] {
        let data = [id, 0x7f, 0xff, 0xff, 0xff];
        assert_eq!(read(&data), Err(Error::TooBig));
        assert_eq!(read_network(&data, u64::MAX), Err(Error::Eof));
    }
    let list = [9, 10, 0x7f, 0xff, 0xff, 0xff];
    assert_eq!(read_network(&list, u64::MAX), Err(Error::Eof));
}

#[test]
fn quota_is_counted_like_vanilla() {
    // Compound 48, key "a" 28 + 2, entry 36, list 36 + 4 × 2, two strings "xy" 36 + 4.
    let list = Tag::List(vec![s("xy"), s("xy")]);
    let data = network(&Tag::Compound(compound([("a", list)])));
    let cost = 48 + 30 + 36 + 44 + 2 * 40;
    assert!(read_network(&data, cost).is_ok());
    assert_eq!(read_network(&data, cost - 1), Err(Error::TooBig));

    for (tag, cost) in [
        (Tag::Byte(0), 9),
        (Tag::Short(0), 10),
        (Tag::Int(0), 12),
        (Tag::Long(0), 16),
        (Tag::Float(0.0), 12),
        (Tag::Double(0.0), 16),
        (Tag::ByteArray(vec![0; 3]), 27),
        (Tag::IntArray(vec![0; 3]), 36),
        (Tag::LongArray(vec![0; 3]), 48),
    ] {
        let data = network(&tag);
        assert!(read_network(&data, cost).is_ok(), "{tag:?}");
        assert_eq!(read_network(&data, cost - 1), Err(Error::TooBig), "{tag:?}");
    }
}

/// Vanilla counts `2 * String.length()`, not the Modified UTF-8 bytes.
#[test]
fn non_ascii_strings_are_charged_per_utf16_unit() {
    // Two units, five bytes.
    let value = network(&s("é€"));
    let cost = 36 + 2 * 2;
    assert!(read_network(&value, cost).is_ok());
    assert_eq!(read_network(&value, cost - 1), Err(Error::TooBig));

    // Compound 48, key 28 + 2 × 2, entry 36, byte 9.
    let key = network(&Tag::Compound(compound([("é€", Tag::Byte(0))])));
    let cost = 48 + 32 + 36 + 9;
    assert!(read_network(&key, cost).is_ok());
    assert_eq!(read_network(&key, cost - 1), Err(Error::TooBig));
}

#[test]
fn depth_is_limited_to_512() {
    let mut list = Tag::List(vec![]);
    let mut compound_tag = Tag::Compound(Compound::new());
    for _ in 1..512 {
        list = Tag::List(vec![list]);
        compound_tag = Tag::Compound(compound([("a", compound_tag)]));
    }
    for tag in [list, compound_tag] {
        assert_eq!(read(&network(&tag)), Ok(tag.clone()));
        let deeper = network(&Tag::List(vec![tag]));
        assert_eq!(read(&deeper), Err(Error::TooDeep));
    }
}

#[test]
fn siblings_do_not_add_depth() {
    for sibling in [Tag::List(vec![]), Tag::Compound(Compound::new())] {
        let list = Tag::List(vec![sibling; 600]);
        assert_eq!(read(&network(&list)), Ok(list));
    }
}

#[test]
fn limits_are_vanilla() {
    assert_eq!(DEFAULT_QUOTA, 2_097_152);
    assert_eq!(UNCOMPRESSED_QUOTA, 104_857_600);
    assert_eq!(MAX_DEPTH, 512);
}

#[test]
fn only_single_empty_key_compounds_are_unwrapped() {
    // Bytes written by hand: a round trip would hide the same error in the writing.
    let one = [9, 10, 0, 0, 0, 1, 1, 0, 1, b'a', 7, 0];
    let two = [9, 10, 0, 0, 0, 1, 1, 0, 1, b'a', 7, 1, 0, 0, 8, 0];
    for (data, keys) in [(&one[..], 1), (&two[..], 2)] {
        let Ok(Tag::List(list)) = read(data) else {
            panic!("list expected");
        };
        assert!(matches!(&list[..], [Tag::Compound(c)] if c.len() == keys));
    }
}

#[test]
fn empty_list_is_written_with_type_end() {
    assert_eq!(network(&Tag::List(vec![])), [9, 0, 0, 0, 0, 0]);
}

#[test]
fn get_and_insert() {
    // On either side of the indexing threshold.
    for size in [3, 33, 500] {
        let mut map = Compound::new();
        for i in 0..size {
            assert_eq!(map.insert(format!("k{i}").as_str(), Tag::Int(i)), None);
        }
        assert_eq!(map.len(), size as usize);
        assert_eq!(map.insert("k1", Tag::Int(-1)), Some(Tag::Int(1)));
        assert_eq!(map.len(), size as usize);
        assert_eq!(map.get("k1"), Some(&Tag::Int(-1)));
        assert_eq!(map.get("k2"), Some(&Tag::Int(2)));
        // The last key is only found if the index followed the insertions.
        let last = format!("k{}", size - 1);
        assert_eq!(map.get(&last), Some(&Tag::Int(size - 1)));
        assert_eq!(map.get("absent"), None);
        // The insertion order is kept, including after replacement.
        let keys: Vec<_> = map.iter().map(|(k, _)| k.to_string_lossy()).collect();
        let expected: Vec<_> = (0..size).map(|i| format!("k{i}")).collect();
        assert_eq!(keys, expected);
        // Reading goes through the same index.
        let tag = Tag::Compound(map);
        let bytes = network(&tag);
        let again = read(&bytes).unwrap();
        assert_eq!(network(&again), bytes);
    }
}

#[test]
fn duplicate_key_is_charged_like_vanilla() {
    // Compound 48, two "a" keys 28 + 2, two bytes 9, a single entry 36.
    let data = [10, 1, 0, 1, b'a', 1, 1, 0, 1, b'a', 2, 0];
    let cost = 48 + 2 * 30 + 2 * 9 + 36;
    assert!(read_network(&data, cost).is_ok());
    assert_eq!(read_network(&data, cost - 1), Err(Error::TooBig));
}

/// Results of `Tag.equals` of vanilla 26.4.1, run on JDK 25.0.5.
#[test]
fn equality_is_vanilla() {
    let (x, y) = (|| Tag::Int(1), || Tag::Int(2));
    let c = |entries: &[(&str, i32)]| {
        let mut map = Compound::new();
        for &(key, value) in entries {
            map.insert(key, Tag::Int(value));
        }
        Tag::Compound(map)
    };
    let (xy, yx) = (c(&[("x", 1), ("y", 2)]), c(&[("y", 2), ("x", 1)]));
    let nan32 = |bits| Tag::Float(f32::from_bits(bits));
    let nan64 = |bits| Tag::Double(f64::from_bits(bits));
    let cases = [
        (nan32(0x7fc0_0000), nan32(0xffff_ffff), true),
        (nan64(0x7ff8_0000_0000_0000), nan64(u64::MAX), true),
        (Tag::Float(0.0), Tag::Float(-0.0), true),
        (Tag::Double(0.0), Tag::Double(-0.0), true),
        (xy.clone(), yx.clone(), true),
        (xy.clone(), c(&[("x", 1), ("y", 1)]), false),
        (c(&[("x", 1)]), xy.clone(), false),
        (Tag::List(vec![x(), y()]), Tag::List(vec![y(), x()]), false),
        (Tag::List(vec![xy]), Tag::List(vec![yx]), true),
        (
            Tag::List(vec![nan32(0x7fc0_0000)]),
            Tag::List(vec![nan32(0xffff_ffff)]),
            true,
        ),
        (Tag::Int(1), Tag::Short(1), false),
        (Tag::ByteArray(vec![]), Tag::List(vec![]), false),
    ];
    for (a, b, expected) in cases {
        assert_eq!(a == b, expected, "{a:?} {b:?}");
        assert_eq!(b == a, expected, "{b:?} {a:?}");
    }
}

#[test]
fn large_compounds_ignore_order_too() {
    let keys: Vec<String> = (0..100).map(|i| format!("k{i}")).collect();
    let (mut forward, mut backward) = (Compound::new(), Compound::new());
    for key in &keys {
        forward.insert(key.as_str(), Tag::Byte(1));
    }
    for key in keys.iter().rev() {
        backward.insert(key.as_str(), Tag::Byte(1));
    }
    assert_eq!(forward, backward);
    backward.insert("k50", Tag::Byte(2));
    assert_ne!(forward, backward);
}

#[test]
fn strings_are_canonical() {
    // Raw zero byte and overlong form of "A": normalized on read.
    let read_string = |data: &[u8]| match read(data) {
        Ok(Tag::String(value)) => value,
        other => panic!("{other:?}"),
    };
    assert_eq!(read_string(&[8, 0, 1, 0]).as_bytes(), [0xc0, 0x80]);
    assert_eq!(read_string(&[8, 0, 2, 0xc1, 0x81]).as_bytes(), b"A");
    let edge = JavaString::from("\u{7f}\u{80}");
    assert_eq!(edge.as_bytes(), [0x7f, 0xc2, 0x80]);

    for text in ["", "abc", "é€", "a\0b", "😀"] {
        let string = JavaString::from(text);
        assert!(string == *text, "{text:?}");
        assert_eq!(string.to_string_lossy(), text);
        assert_eq!(string.len_utf16(), text.encode_utf16().count());
        let mut map = Compound::new();
        map.insert(text, Tag::Byte(1));
        assert_eq!(map.get(text), Some(&Tag::Byte(1)));
    }
    let abc = JavaString::from("abc");
    assert!(abc != *"abd");
    let lone = JavaString::from_units([0xdc00]);
    assert_eq!(lone.units().collect::<Vec<_>>(), [0xdc00]);
    assert!(lone != *"\u{fffd}");
}

#[test]
fn double_is_normalized_like_java() {
    let Ok(Tag::Double(zero)) = read(&[6, 0x80, 0, 0, 0, 0, 0, 0, 0]) else {
        panic!("double expected");
    };
    assert_eq!(zero.to_bits(), 0);
    let nan = Tag::Double(f64::from_bits(u64::MAX));
    assert_eq!(network(&nan), [6, 0x7f, 0xf8, 0, 0, 0, 0, 0, 0]);
    assert_eq!(network(&Tag::Float(-0.0)), [5, 0, 0, 0, 0]);
    assert_eq!(network(&Tag::Double(-0.0)), [6, 0, 0, 0, 0, 0, 0, 0, 0]);
}

/// Xorshift64: deterministic, without dependencies.
struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound.max(1) as u64) as usize
    }
}

/// No input must cause a panic, and what is accepted is rewritten stably.
fn check(data: &[u8]) {
    for quota in [DEFAULT_QUOTA, u64::MAX, 200] {
        if let Ok((root, used)) = read_named(data, quota) {
            assert!(used <= data.len());
            let mut first = Vec::new();
            write_named(&root, &mut first);
            let (again, _) = read_named(&first, u64::MAX).unwrap();
            let mut second = Vec::new();
            write_named(&again, &mut second);
            assert_eq!(first, second);
        }
        if let Ok((Some(tag), used)) = read_network(data, quota) {
            assert!(used <= data.len());
            let first = network(&tag);
            let (again, _) = read_network(&first, u64::MAX).unwrap();
            assert_eq!(first, network(&again.unwrap()));
        }
    }
}

#[test]
fn fuzz() {
    let root = sample();
    let mut named = Vec::new();
    write_named(&root, &mut named);
    let seeds = [named, network(&Tag::Compound(root))];
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    for _ in 0..20_000 {
        let mut data = seeds[random.below(seeds.len())].clone();
        for _ in 0..=random.below(4) {
            let at = random.below(data.len());
            match random.below(5) {
                0 if !data.is_empty() => data[at] = random.below(256) as u8,
                1 if !data.is_empty() => data[at] = [0, 9, 10, 0x7f, 0xff][random.below(5)],
                2 => data.truncate(at),
                3 => data.insert(at, random.below(256) as u8),
                _ => {
                    let copy = data[at..].to_vec();
                    data.extend(copy.iter().take(random.below(32)));
                }
            }
        }
        check(&data);

        let mut noise: Vec<u8> = (0..random.below(64))
            .map(|_| random.below(256) as u8)
            .collect();
        check(&noise);
        noise.splice(0..0, [10, 0, 0]);
        check(&noise);
    }
}

/// One value of each type without children: identifier then content.
const LEAVES: [(u8, &[u8]); 10] = [
    (1, &[1]),
    (2, &[0, 1]),
    (3, &[0, 0, 0, 1]),
    (4, &[0, 0, 0, 0, 0, 0, 0, 1]),
    (5, &[0; 4]),
    (6, &[0; 8]),
    (7, &[0, 0, 0, 1, 1]),
    (8, &[0, 1, b'a']),
    (11, &[0, 0, 0, 1, 0, 0, 0, 1]),
    (12, &[0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1]),
];

/// `depth` nested compounds, the deepest one carrying `leaf`.
fn nested_compounds(depth: usize, (id, leaf): (u8, &[u8])) -> Vec<u8> {
    let mut data = vec![10];
    data.extend([10, 0, 0].repeat(depth - 1));
    data.extend([id, 0, 0]);
    data.extend(leaf);
    data.extend(vec![0; depth]);
    data
}

#[test]
fn network_depth_limit() {
    let read =
        |data: &[u8]| blazerod_nbt::read_network_limited(data, u64::MAX, 16).map(|(_, used)| used);
    for leaf in LEAVES {
        let data = nested_compounds(16, leaf);
        assert_eq!(read(&data), Ok(data.len()), "type {}", leaf.0);
        assert_eq!(
            read(&nested_compounds(17, leaf)),
            Err(blazerod_nbt::Error::TooDeep),
            "type {}",
            leaf.0
        );
    }
    // Lists, then `{"": list}` compounds that the tree unwraps but that count.
    let lists = |n: usize| [&[9][..], &[9, 0, 0, 0, 1].repeat(n - 1), &[0; 5]].concat();
    assert!(read(&lists(16)).is_ok());
    assert_eq!(read(&lists(17)), Err(blazerod_nbt::Error::TooDeep));
    let wrapped = |pairs: usize| {
        let open = [10, 0, 0, 0, 1, 9, 0, 0].repeat(pairs);
        [&[9][..], &open, &[3, 0, 0, 0, 0], &vec![0; pairs]].concat()
    };
    assert!(read(&wrapped(7)).is_ok());
    assert_eq!(read(&wrapped(8)), Err(blazerod_nbt::Error::TooDeep));
}

/// World files are read with the same limit, root compound included.
#[test]
fn named_documents_are_limited_to_512() {
    let named = |levels: usize| {
        let mut tag = Tag::List(vec![]);
        for _ in 2..levels {
            tag = Tag::List(vec![tag]);
        }
        let mut bytes = Vec::new();
        write_named(&compound([("a", tag)]), &mut bytes);
        bytes
    };
    assert!(read_named(&named(512), u64::MAX).is_ok());
    assert_eq!(read_named(&named(513), u64::MAX), Err(Error::TooDeep));
}

/// What reading and holding a chunk costs in NBT: sections with their palettes, and chests.
/// `cargo test --release -p blazerod-nbt --test binary chunk_nbt -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn chunk_nbt_cost() {
    use std::hint::black_box;
    use std::time::Instant;
    let sections = (0..24).map(|y| {
        let palette = (0..16).map(|i| {
            Tag::Compound(compound([
                ("Name", s(&format!("minecraft:block_{i}"))),
                ("Properties", Tag::Compound(compound([("lit", s("false"))]))),
            ]))
        });
        let states = compound([
            ("palette", Tag::List(palette.collect())),
            ("data", Tag::LongArray(vec![y; 256])),
        ]);
        Tag::Compound(compound([
            ("Y", Tag::Byte(y as i8)),
            ("block_states", Tag::Compound(states)),
            ("BlockLight", Tag::ByteArray(vec![0; 2048])),
        ]))
    });
    let chests = (0..40).map(|x| {
        let items = (0..27).map(|slot| {
            Tag::Compound(compound([
                ("Slot", Tag::Byte(slot)),
                ("id", s("minecraft:stone")),
                ("count", Tag::Int(64)),
            ]))
        });
        Tag::Compound(compound([
            ("id", s("minecraft:chest")),
            ("x", Tag::Int(x)),
            ("Items", Tag::List(items.collect())),
        ]))
    });
    let root = compound([
        ("DataVersion", Tag::Int(1)),
        ("sections", Tag::List(sections.collect())),
        ("block_entities", Tag::List(chests.collect())),
    ]);
    let mut bytes = Vec::new();
    write_named(&root, &mut bytes);
    fn looked(tag: &Tag) -> usize {
        match tag {
            Tag::List(all) => all.iter().map(looked).sum(),
            Tag::Compound(data) => data
                .iter()
                .map(|(key, value)| usize::from(data.get_java(key).is_some()) + looked(value))
                .sum(),
            _ => 0,
        }
    }
    let (mut read, mut got, mut written) = (0.0, 0.0, 0.0);
    for _ in 0..500 {
        let start = Instant::now();
        let (parsed, _) = read_named(&bytes, u64::MAX).unwrap();
        read += start.elapsed().as_secs_f64();
        let start = Instant::now();
        black_box(looked(&Tag::Compound(parsed.clone())));
        got += start.elapsed().as_secs_f64();
        let start = Instant::now();
        let mut out = Vec::new();
        write_named(&parsed, &mut out);
        black_box(out);
        written += start.elapsed().as_secs_f64();
    }
    println!(
        "{} bytes, size_of Compound {} Tag {}: read {:.1} us, copy and look up {:.1} us, write {:.1} us",
        bytes.len(),
        size_of::<Compound>(),
        size_of::<Tag>(),
        read * 2000.0,
        got * 2000.0,
        written * 2000.0,
    );
}

/// What is counted as too deep is what the reader refuses, wrapped list elements included.
#[test]
fn the_levels_of_a_compound_are_those_the_reader_counts() {
    let one = |key: &str, tag: Tag| {
        let mut compound = Compound::new();
        compound.insert(key, tag);
        Tag::Compound(compound)
    };
    let shapes: [&dyn Fn(Tag) -> Tag; 6] = [
        &|held| one("a", held),
        &|held| Tag::List(vec![held]),
        &|held| Tag::List(vec![Tag::Int(1), held]),
        &|held| Tag::List(vec![held, one("b", Tag::Int(1))]),
        &|held| Tag::List(vec![one("", held)]),
        &|held| one("a", Tag::List(vec![Tag::Int(1), Tag::Byte(1), held])),
    ];
    let mut seen = [false; 2];
    for shape in shapes {
        let mut tag = Tag::Int(0);
        for _ in 0..MAX_DEPTH + 2 {
            tag = shape(tag);
            let Tag::Compound(root) = one("root", tag.clone()) else {
                panic!("a compound");
            };
            let mut bytes = Vec::new();
            write_named(&root, &mut bytes);
            let refused = read_named(&bytes, u64::MAX).is_err();
            assert_eq!(root.nests_more_than(MAX_DEPTH), refused);
            seen[usize::from(refused)] = true;
            if refused {
                break;
            }
        }
    }
    assert_eq!(seen, [true; 2]);
}
