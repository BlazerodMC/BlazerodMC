//! NBT reading. Verdicts and outputs were compared with `ComponentSerialization.CODEC` of
//! 26.4.1 (`NbtOps`, `resultOrPartial`), called directly.

use blazerod_nbt::{Compound, JavaString, Tag};
use blazerod_text::{Arg, Content, ReadError, Text};

fn s(value: &str) -> Tag {
    Tag::String(value.into())
}

/// `a`, then a lone UTF-16 surrogate.
fn surrogate() -> Tag {
    Tag::String(JavaString::from_units([u16::from(b'a'), 0xD800]))
}

fn map<const N: usize>(entries: [(&str, Tag); N]) -> Tag {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(JavaString::from(key), value);
    }
    Tag::Compound(compound)
}

fn json(tag: &Tag) -> (String, Option<ReadError>) {
    let (text, error) = Text::from_nbt(tag);
    (text.map_or_else(String::new, |text| text.to_json()), error)
}

#[test]
fn what_is_written_is_read_back() {
    let input = r##"{"translate":"k","fallback":"f","with":["a",{"keybind":"k","bold":false}],"extra":[{"score":{"name":"n","objective":"o"},"color":"#010203","shadow_color":-1},{"sprite":"a:b","fallback":"f","click_event":{"action":"change_page","page":3},"hover_event":{"action":"show_entity","id":"pig","uuid":"0-0-0-0-1","name":"n"},"insertion":"i","font":"a:b"}]}"##;
    let text = Text::from_json(input).0.unwrap();
    assert_eq!(Text::from_nbt(&text.to_nbt()), (Some(text), None));
}

/// An emoji and U+0000 are stored as Modified UTF-8, which is not UTF-8.
#[test]
fn a_string_which_is_not_stored_as_utf8_is_read() {
    let value = "a\u{1F600}\u{0}";
    assert_eq!(
        Text::from_nbt(&s(value)),
        (Some(Text::literal(value)), None)
    );
}

/// Numbers keep the type of their tag, and an array is a list (`CollectionTag`).
#[test]
fn numbers_and_arrays_are_those_of_nbt_ops() {
    let args = |with: Tag| {
        let tag = map([("translate", s("k")), ("with", with)]);
        match Text::from_nbt(&tag).0.map(|text| text.content) {
            Some(Content::Translate(translation)) => translation.args,
            _ => panic!("{tag:?}"),
        }
    };
    let list = Tag::List(vec![Tag::Int(1), Tag::Double(2.0), s("a")]);
    let expected = [Arg::Int(1), Arg::Double(2.0), Arg::String("a".into())];
    assert_eq!(args(list), expected);
    assert_eq!(args(Tag::ByteArray(vec![-1])), [Arg::Byte(-1)]);
    assert_eq!(args(Tag::IntArray(vec![5])), [Arg::Int(5)]);
    assert_eq!(args(Tag::LongArray(vec![5])), [Arg::Long(5)]);

    for (value, bold) in [
        (Tag::Double(0.0), false),
        (Tag::Float(-0.0), false),
        (Tag::Float(-1.0), true),
        (Tag::Long(0), false),
        (Tag::Double(f64::NAN), true),
        (Tag::Short(256), true),
        (Tag::Int(256), true),
        (Tag::Int(-1), true),
    ] {
        let tag = map([("text", s("a")), ("bold", value)]);
        let read = Text::from_nbt(&tag).0.unwrap();
        assert_eq!(read.style().and_then(|style| style.bold), Some(bold));
    }

    // `Number.intValue`: a `long` wraps around, a float is cut toward zero.
    for (value, shadow) in [
        (Tag::Long(4_294_967_297), 1),
        (Tag::Float(-2.7), -2),
        (Tag::Double(-2.7), -2),
        (Tag::Double(1e300), i32::MAX),
        (Tag::ByteArray(vec![1, 0, 0, 1]), -65536),
        (Tag::LongArray(vec![0, 0, 1, 1]), -16_776_961),
    ] {
        let tag = map([("text", s("a")), ("shadow_color", value)]);
        let read = Text::from_nbt(&tag).0.unwrap();
        let read = read.style().and_then(|style| style.shadow_color);
        assert_eq!(read, Some(shadow), "{tag:?}");
    }

    let entity = |uuid: Tag| {
        let event = map([
            ("action", s("show_entity")),
            ("id", s("pig")),
            ("uuid", uuid),
        ]);
        json(&map([("text", s("a")), ("hover_event", event)])).0
    };
    let expected = entity(s("0-0-0-0-1"));
    assert!(expected.contains("[0,0,0,1]"), "{expected}");
    assert_eq!(entity(Tag::IntArray(vec![0, 0, 0, 1])), expected);
    assert_eq!(entity(Tag::ByteArray(vec![0, 0, 0, 1])), expected);
}

/// A lone surrogate, which vanilla keeps, never makes another content be read.
#[test]
fn a_lone_surrogate_never_changes_the_content() {
    let lone = Some(ReadError::Unsupported("lone surrogate"));
    for tag in [
        surrogate(),
        map([("text", surrogate()), ("keybind", s("key.jump"))]),
        map([("keybind", surrogate()), ("sprite", s("b"))]),
        map([
            ("translate", s("")),
            ("with", Tag::List(vec![s("%1$s"), surrogate()])),
            ("sprite", s("a:b")),
            ("fallback", s("% s")),
        ]),
        map([
            ("translate", s("k")),
            ("fallback", surrogate()),
            ("keybind", s("k")),
        ]),
        map([
            ("nbt", surrogate()),
            ("storage", s("b")),
            ("sprite", s("..")),
        ]),
    ] {
        assert_eq!(Text::from_nbt(&tag), (None, lone), "{tag:?}");
    }
    // A surrogate in the source does not take the `nbt` content away.
    let tag = map([
        ("nbt", s("a")),
        ("storage", surrogate()),
        ("sprite", s("b")),
    ]);
    let nbt = Some(ReadError::Unsupported("nbt"));
    assert_eq!(Text::from_nbt(&tag), (None, nbt));
    // Elsewhere, only what holds it is left out.
    let event = |key, value| {
        let event = map([("action", s(key)), (value, surrogate())]);
        map([("text", s("a")), ("click_event", event)])
    };
    for tag in [
        map([("text", s("a")), ("insertion", surrogate())]),
        map([("text", s("a")), ("extra", Tag::List(vec![surrogate()]))]),
        event("run_command", "command"),
        event("copy_to_clipboard", "value"),
        event("open_url", "url"),
    ] {
        assert_eq!(json(&tag), (r#""a""#.to_owned(), lone), "{tag:?}");
    }
}

/// A head which is not a compound has no style: not even that of a refused object before it.
#[test]
fn an_unread_head_which_is_a_string_leaves_no_style() {
    let refused = map([("bold", Tag::Byte(1))]);
    let tag = Tag::List(vec![refused, surrogate(), s("B")]);
    assert_eq!(json(&tag).0, r#"{"text":"","extra":["B"]}"#);
}

/// `NbtAccounter` reads 512 lists, and vanilla makes a component of them; the deepest hovers
/// and arguments fit on the stack of a test.
#[test]
fn the_deepest_tags_are_read() {
    let nest = |times: usize, wrap: fn(Tag) -> Tag| (0..times).fold(s("a"), |tag, _| wrap(tag));
    let list: fn(Tag) -> Tag = |tag| Tag::List(vec![tag]);
    assert_eq!(
        Text::from_nbt(&nest(512, list)),
        (Some(Text::literal("a")), None)
    );
    let too_deep = Some(ReadError::Exception("nesting too deep"));
    assert_eq!(Text::from_nbt(&nest(600, list)), (None, too_deep));

    let hover: fn(Tag) -> Tag = |tag| {
        let event = map([("action", s("show_text")), ("value", tag)]);
        map([("text", s("x")), ("hover_event", event)])
    };
    let extra: fn(Tag) -> Tag = |tag| map([("text", s("x")), ("extra", Tag::List(vec![tag]))]);
    let with: fn(Tag) -> Tag = |tag| map([("translate", s("k")), ("with", Tag::List(vec![tag]))]);
    for wrap in [hover, extra, with] {
        let (text, error) = Text::from_nbt(&nest(256, wrap));
        let text = text.unwrap();
        assert_eq!(error, None);
        assert!(!text.to_json().is_empty() && text.to_nbt() != s("a"));
    }
}
