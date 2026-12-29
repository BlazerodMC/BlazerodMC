//! JSON reading. The verdicts and outputs were compared with 26.4.1's
//! `ComponentSerialization.CODEC` (`StrictJsonParser`, `JsonOps`, `resultOrPartial`), called
//! directly.

use blazerod_text::{Arg, ReadError, Text};

fn read(input: &str) -> (Option<Text>, Option<ReadError>) {
    Text::from_json(input)
}

#[test]
fn a_component_is_read_whole_or_in_part() {
    for (input, expected) in [
        (r#""hi""#, r#""hi""#),
        (
            r#"["a",{"text":"b","bold":true}]"#,
            r#"{"text":"a","extra":[{"text":"b","bold":true}]}"#,
        ),
        (
            r#"{"type":"keybind","text":"a","keybind":"k"}"#,
            r#"{"keybind":"k"}"#,
        ),
        (r#"{"text":5,"keybind":"k"}"#, r#"{"keybind":"k"}"#),
        (r#"{"text":"a","color":null,"unknown":1}"#, r#""a""#),
        // A wrong style field or `extra` element is left out, not the rest.
        (
            r##"{"text":"a","color":"nope","font":"A:b","bold":true,"shadow_color":"#1"}"##,
            r#"{"text":"a","bold":true}"#,
        ),
        (
            r#"{"text":"a","extra":[5,{"text":"c","bold":1}]}"#,
            r#"{"text":"a","extra":["c"]}"#,
        ),
        (r#"[5,"b",{"bogus":1}]"#, r#""b""#),
        (r#"{"text":"a","extra":[]}"#, r#""a""#),
        (r#"{"type":null,"text":"a"}"#, r#""a""#),
        (r##"{"text":"a","color":"#1000000"}"##, r#""a""#),
        (r##"{"text":"a","color":"#-1"}"##, r#""a""#),
        (
            r##"{"text":"a","color":"#+ff","shadow_color":[2,-1,0.5,0.1]}"##,
            r##"{"text":"a","color":"#0000FF","shadow_color":436076927}"##,
        ),
        (
            r#"{"translate":"k","fallback":1,"with":["a",1,128,32768,3000000000,true,1.5,1e2,{"text":"b"}]}"#,
            r#"{"translate":"k","with":["a",1,128,32768,3000000000,true,1.5,100,"b"]}"#,
        ),
        (
            r#"{"score":{"name":"@p","objective":"o"},"insertion":"i"}"#,
            r#"{"score":{"name":"@p","objective":"o"},"insertion":"i"}"#,
        ),
        (
            r#"{"sprite":"a","fallback":"f"}"#,
            r#"{"sprite":"minecraft:a","fallback":"f"}"#,
        ),
        (
            r#"{"text":"a","click_event":{"action":"open_url","url":"HTTPS://a/%20"}}"#,
            r#"{"text":"a","click_event":{"url":"HTTPS://a/%20","action":"open_url"}}"#,
        ),
        (
            r#"{"text":"a","click_event":{"action":"change_page","page":2.7}}"#,
            r#"{"text":"a","click_event":{"page":2,"action":"change_page"}}"#,
        ),
        (
            r#"{"text":"a","hover_event":{"action":"show_entity","id":"pig","uuid":"0-0-0-0-1","name":5}}"#,
            r#"{"text":"a","hover_event":{"id":"minecraft:pig","uuid":[0,0,0,1],"action":"show_entity"}}"#,
        ),
    ] {
        let text = read(input).0.unwrap_or_else(|| panic!("{input}"));
        assert_eq!(text.to_json(), expected, "{input}");
    }
}

#[test]
fn what_cannot_be_read_gives_nothing() {
    for input in [
        "",
        "  ",
        "hi",
        "\"hi\" x",
        "null",
        "5",
        "[]",
        "{}",
        "[5]",
        r#"{"text":5}"#,
        r#"{"type":"nope","text":"a"}"#,
        r##"{"text":"a","color":"nope","type":5}"##,
        r#"{"sprite":"A"}"#,
        r#"{"sprite":"a","object":"player"}"#,
        r#"{"sprite":"a","fallback":{"text":"f","color":"nope"}}"#,
        r#"{"translate":"k","with":["a",null]}"#,
        r#"{"translate":"k","with":[{"text":"x","color":"nope"}]}"#,
        r#"{"translate":"k","with":[{"text":"x","color":null}]}"#,
        r#"{"selector":"@p"}"#,
    ] {
        let (text, error) = read(input);
        assert!(text.is_none() && error.is_some(), "{input}");
    }
    // A first element which vanilla reads, and not us, does not leave its place to the
    // next, whose style the others would take. One which vanilla refuses does.
    for head in [r#"{"selector":"@p"}"#, r#"[{"nbt":"a","entity":"@s"}]"#] {
        let list = format!(r#"[{head},{{"text":"A","color":"red"}},"B"]"#);
        let expected = r#"{"text":"","extra":[{"text":"A","color":"red"},"B"]}"#;
        assert_eq!(read(&list).0.unwrap().to_json(), expected, "{head}");
    }
    let styled = read(r#"[{"selector":"@p","bold":true},"B"]"#).0.unwrap();
    assert_eq!(styled.to_json(), r#"{"text":"","extra":["B"],"bold":true}"#);
    let refused = read(r#"[5,{"text":"A","color":"red"},"B"]"#).0.unwrap();
    assert_eq!(
        refused.to_json(),
        r#"{"text":"A","extra":["B"],"color":"red"}"#
    );
    let color = read(r##"{"text":"a","color":"#\uff11"}"##).0.unwrap();
    assert_eq!(color.to_json(), r##"{"text":"a","color":"#000001"}"##);
    // Only the event is left out.
    for event in [
        r#""click_event":{"action":"open_url","url":"ftp://a"}"#,
        r#""click_event":{"action":"open_url","url":"http://a b"}"#,
        r#""click_event":{"action":"open_url","url":"http://a/%z"}"#,
        r#""click_event":{"action":"open_url","url":"http://"}"#,
        r#""click_event":{"action":"open_url","url":"http://a#b#c"}"#,
        r#""click_event":{"action":"open_url","url":"http://[x]"}"#,
        r#""click_event":{"action":"open_url","url":"https://a/p[1].zip"}"#,
        r#""click_event":{"action":"open_url","url":"http:#f"}"#,
        r#""click_event":{"action":"run_command","command":"§"}"#,
        r#""click_event":{"action":"run_command","command":"\u007f"}"#,
        r#""click_event":{"action":"change_page","page":0}"#,
        r#""click_event":{"action":"open_file","path":"x"}"#,
        r#""hover_event":{"action":"show_entity","id":"nope","uuid":[0,0,0,1]}"#,
        r#""hover_event":{"action":"show_text","value":5}"#,
    ] {
        let text = read(&format!("{{\"text\":\"a\",{event}}}")).0.unwrap();
        assert_eq!(text.to_json(), r#""a""#, "{event}");
    }
}

/// The type of a number is that of its tag (`JsonOps.convertTo`).
#[test]
fn numbers_keep_the_smallest_type_which_holds_them() {
    let input =
        r#"{"translate":"k","with":[1.0,128,32768,2147483648,0.5,0.1,9223372036854775808]}"#;
    let expected = Text::translatable("k")
        .arg(Arg::Byte(1))
        .arg(Arg::Short(128))
        .arg(Arg::Int(32768))
        .arg(Arg::Long(2_147_483_648))
        .arg(Arg::Float(0.5))
        .arg(Arg::Double(0.1))
        .arg(Arg::Float(9_223_372_036_854_775_808.0));
    assert_eq!(read(input), (Some(expected), None));
}

/// A partial result keeps what can be read of it, and reports it.
#[test]
fn partial_results_are_those_of_vanilla() {
    for (input, expected) in [
        (
            r#"{"type":"translatable","translate":"k","with":["a",5,{"bogus":1},"b"]}"#,
            r#"{"translate":"k","with":["a",5,"b"]}"#,
        ),
        (
            r#"{"type":"translatable","translate":"k","with":"x"}"#,
            r#"{"translate":"k"}"#,
        ),
        (
            r#"{"type":"object","sprite":"a","fallback":["f",5]}"#,
            r#"{"sprite":"minecraft:a","fallback":"f"}"#,
        ),
        (
            r#"{"type":"object","object":"atlas","atlas":"A","sprite":"a"}"#,
            r#"{"sprite":"minecraft:a"}"#,
        ),
        (
            r#"{"text":"a","shadow_color":[1,0,0,1,"x"]}"#,
            r#"{"text":"a","shadow_color":-65536}"#,
        ),
        (
            r#"{"text":"a","shadow_color":[1,"x",0,0,1]}"#,
            r#"{"text":"a","shadow_color":-65536}"#,
        ),
        (r#"{"text":"a","shadow_color":[1,0,0]}"#, r#""a""#),
        // Only the first five integers of a UUID are converted.
        (
            r#"{"text":"a","hover_event":{"action":"show_entity","id":"pig","uuid":[0,0,0,1,2,1e10000]}}"#,
            r#"{"text":"a","hover_event":{"id":"minecraft:pig","uuid":[0,0,0,1],"action":"show_entity"}}"#,
        ),
        (r#"["a",[]]"#, r#""a""#),
        (r#"[[null],"b"]"#, r#""b""#),
        (
            r#"{"text":"a","extra":[{"text":"b","font":"..:b"}]}"#,
            r#"{"text":"a","extra":["b"]}"#,
        ),
    ] {
        let (text, error) = read(input);
        assert_eq!(text.unwrap().to_json(), expected, "{input}");
        assert!(error.is_some(), "{input}");
    }
    // Without `type` or an `object` field, nothing partial is kept.
    for input in [
        r#"{"translate":"k","with":["a",{"text":"x","color":"nope"}]}"#,
        r#"{"object":"atlas","sprite":"a","fallback":["f",5]}"#,
        r#"{"sprite":"a","object":"x"}"#,
    ] {
        assert!(read(input).0.is_none(), "{input}");
    }
}

/// `Number.intValue` starts from the decimal writing, and the color rounds down.
#[test]
fn integers_are_cut_from_the_decimal_writing() {
    for (number, expected) in [
        ("9223372036854775807.0", -1),
        ("9223372036854775808", 0),
        ("4294967297.9", 1),
        ("-4294967297.9", -1),
        ("1e31", i32::MIN),
        ("1e400", 0),
        ("[0.999,0.999,0.999,0.999]", -16_843_010),
    ] {
        let (text, error) = read(&format!(r#"{{"text":"a","shadow_color":{number}}}"#));
        let shadow = text.unwrap().style().and_then(|style| style.shadow_color);
        assert_eq!((shadow, error), (Some(expected), None), "{number}");
    }
    let page = |page: &str| {
        let event = format!(r#"{{"action":"change_page","page":{page}}}"#);
        let text = read(&format!(r#"{{"text":"a","click_event":{event}}}"#)).0;
        text.unwrap().to_json()
    };
    assert_eq!(page("9223372036854775808"), r#""a""#);
    assert!(page("9007199254740993.0").contains(r#""page":1,"#));
}

#[test]
fn numbers_which_are_not_exactly_integers_are_floats() {
    let input = r#"{"translate":"k","with":[0e-1,-0.0,100e-2,1e-400,1.00000000000000000000001,1e400,1e9999]}"#;
    let expected = Text::translatable("k")
        .arg(Arg::Byte(0))
        .arg(Arg::Byte(0))
        .arg(Arg::Byte(1))
        .arg(Arg::Float(0.0))
        .arg(Arg::Float(1.0))
        .arg(Arg::Float(f32::INFINITY))
        .arg(Arg::Float(f32::INFINITY));
    assert_eq!(read(input), (Some(expected), None));
}

/// Where vanilla throws an exception, nothing is kept, even next to another content.
#[test]
fn what_makes_vanilla_throw_gives_nothing() {
    for input in [
        r#"{"translate":"k","with":["a",[null]]}"#,
        r#"{"translate":"k","with":[{"text":"x","a":null}]}"#,
        r#"{"keybind":"k","with":[{"a":null}]}"#,
        r#"{"translate":5,"with":[1e10000]}"#,
        // The fifth integer of a UUID is converted too.
        r#"{"text":"a","hover_event":{"action":"show_entity","id":"pig","uuid":[0,0,0,1,1e10000]}}"#,
        r#"{"translate":"k","with":[0e10000]}"#,
        r#"{"translate":"k","with":[1e99999999999999999999]}"#,
        r#"{"text":"a","extra":[{"translate":"k","with":[[null]]}]}"#,
        r#"{"text":"a","shadow_color":1e10000}"#,
        r#"["a",{"text":"b","click_event":{"action":"change_page","page":1e1000000000}}]"#,
    ] {
        let (text, error) = read(input);
        assert!(text.is_none(), "{input}");
        assert!(matches!(error, Some(ReadError::Exception(_))), "{input}");
    }
    // These numbers are not converted.
    for input in [
        r#"{"text":"a","x":1e10000}"#,
        r#"{"text":"a","with":[{"a":null}]}"#,
    ] {
        assert_eq!(read(input), (Some(Text::literal("a")), None), "{input}");
    }
}

/// An unread form rejects its component without moving on to the next content.
#[test]
fn unread_forms_are_refused_by_name() {
    for (input, form) in [
        (r#"{"selector":"@p","sprite":"a"}"#, "selector"),
        (r#"{"nbt":"a","storage":"b","sprite":"a"}"#, "nbt"),
        (r#"{"player":"a","sprite":"B"}"#, "player"),
        (r#"{"object":"player","player":"a"}"#, "player"),
        (
            r#"{"translate":"k","with":[{"selector":"@p"}],"keybind":"k"}"#,
            "selector",
        ),
        (
            r#"{"type":"translatable","translate":"k","with":[{"selector":"@p"},1]}"#,
            "selector",
        ),
        (r#"{"sprite":"a","fallback":{"selector":"@p"}}"#, "selector"),
    ] {
        assert_eq!(
            read(input),
            (None, Some(ReadError::Unsupported(form))),
            "{input}"
        );
    }
    for event in [
        r#""click_event":{"action":"custom","id":"a"}"#,
        r#""click_event":{"action":"show_dialog","dialog":"a"}"#,
        r#""hover_event":{"action":"show_item","id":"stone"}"#,
    ] {
        let (text, error) = read(&format!("{{\"text\":\"a\",{event}}}"));
        assert_eq!(text, Some(Text::literal("a")), "{event}");
        assert!(matches!(error, Some(ReadError::Unsupported(_))), "{event}");
    }
    // Without a source, or with a readable atlas, vanilla does not see the other form there either.
    for input in [
        r#"{"nbt":"a","sprite":"b"}"#,
        r#"{"player":"a","sprite":"b"}"#,
    ] {
        assert_eq!(
            read(input).0.unwrap().to_json(),
            r#"{"sprite":"minecraft:b"}"#
        );
    }
    // Without a `player` field vanilla does not read the form either: its place is free.
    let input = r#"[{"object":"player","bold":true},"B"]"#;
    assert_eq!(read(input).0.unwrap().to_json(), r#""B""#);
    // A content that vanilla does not read either lets the following ones be tried.
    for (input, expected) in [
        (
            r#"{"translate":"k","with":[{"text":"x","click_event":{"action":"custom","id":"a"}},{"text":"y","color":"zz"}],"keybind":"k2"}"#,
            r#"{"keybind":"k2"}"#,
        ),
        (
            r#"{"keybind":"k","with":[{"selector":"@p"}]}"#,
            r#"{"keybind":"k"}"#,
        ),
        (r#"[{"with":[{"selector":"@p"}]},"B"]"#, r#""B""#),
    ] {
        assert_eq!(read(input).0.unwrap().to_json(), expected, "{input}");
    }
    // The unread head is hidden in the arguments: its style stays in place.
    let input = r#"[{"translate":"k","with":[{"selector":"@p"}],"color":"red"},"B"]"#;
    let expected = r#"{"text":"","extra":["B"],"color":"red"}"#;
    assert_eq!(read(input).0.unwrap().to_json(), expected);
}

/// `StrictJsonParser`: BOM accepted, lone surrogate and lax JSON rejected, 255 levels.
#[test]
fn the_json_is_read_strictly() {
    assert_eq!(read("\u{feff}\"a\""), (Some(Text::literal("a")), None));
    for input in [
        r#"{"text":"a\uD800","keybind":"k"}"#,
        r#"{"translate":"","with":["a\uDC00"],"sprite":"a:b"}"#,
        r#""a" "b""#,
    ] {
        assert_eq!(read(input), (None, Some(ReadError::Syntax)), "{input}");
    }
    // Brackets inside a string, escaped quote or not, do not count.
    let brackets = format!("\"\\\"{}\"", "[".repeat(300));
    assert_eq!(read(&brackets).1, None);
    let nested = |n: usize| format!("{}\"a\"{}", "[".repeat(n), "]".repeat(n));
    assert_eq!(read(&nested(255)), (Some(Text::literal("a")), None));
    assert_eq!(read(&nested(256)), (None, Some(ReadError::Syntax)));
    assert_eq!(read(&"[".repeat(1_000_000)).0, None);
}

/// The deepest components fit on a test's stack, and nested unread heads are each read only once.
#[test]
fn hostile_nesting_costs_no_more_than_its_size() {
    let mut input = r#""x""#.to_owned();
    // Four levels of JSON per turn.
    for _ in 0..63 {
        input = format!(
            r#"[{{"selector":"@p","hover_event":{{"action":"show_text","value":{input}}}}},"y"]"#
        );
    }
    let (text, error) = read(&input);
    assert!(text.is_some() && error.is_some());
    let mut input = r#""x""#.to_owned();
    for _ in 0..84 {
        input = format!(r#"{{"translate":"k","with":[{input}]}}"#);
    }
    assert!(read(&input).0.is_some());
}
