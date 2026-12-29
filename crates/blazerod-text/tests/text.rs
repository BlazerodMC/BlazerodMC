//! The expected outputs were taken from the vanilla 26.4.1 codecs.

use std::time::{Duration, Instant};

use blazerod_nbt::{Tag, write_network};
use blazerod_text::{Arg, Atlas, ClickEvent, Color, Content, HoverEvent, Score, Text};

fn nbt_bytes(text: &Text) -> Vec<u8> {
    let mut out = Vec::new();
    write_network(Some(&text.to_nbt()), &mut out).unwrap();
    out
}

fn atlas(atlas: &str, sprite: &str, fallback: Option<Text>) -> Text {
    Content::Atlas(Box::new(Atlas {
        atlas: atlas.into(),
        sprite: sprite.into(),
        fallback,
    }))
    .into()
}

/// A text with all the fields a compound can carry.
fn full() -> Text {
    let child = Text::literal("c").color(Color::rgb(0xABC));
    let mut text = Text::translatable("chat.type.text")
        .fallback("%s %s")
        .arg("Steve")
        .arg(5)
        .arg(true)
        .arg(1.5_f64)
        .arg(1.0e7_f32)
        .arg(child.clone())
        .append("d")
        .color(Color::RED)
        .bold()
        .italic();
    let style = text.style_mut();
    style.shadow_color = Some(-1);
    style.underlined = Some(false);
    style.strikethrough = Some(true);
    style.obfuscated = Some(false);
    style.click = Some(ClickEvent::RunCommand("/help".into()));
    style.hover = Some(HoverEvent::ShowText(Box::new(child)));
    style.insertion = Some("i".into());
    style.font = Some("minecraft:default".into());
    text
}

#[test]
fn plain_literal_has_the_short_form() {
    let text = Text::literal("a<b>\u{2028}\u{2029}\n");
    assert_eq!(text.to_json(), "\"a<b>\\u2028\\u2029\\n\"");
    assert_eq!(nbt_bytes(&"hi".into()), [8, 0, 2, b'h', b'i']);
    // An empty style does not prevent it and does not count in equality.
    let mut empty = Text::literal("x");
    empty.style_mut();
    assert_eq!(empty.to_json(), "\"x\"");
    assert_eq!(empty, Text::literal("x"));
}

#[test]
fn json_field_order_and_types_match_vanilla() {
    let expected = concat!(
        r##"{"translate":"chat.type.text","fallback":"%s %s","##,
        r##""with":["Steve",5,true,1.5,1.0E7,{"text":"c","color":"#000ABC"}],"##,
        r##""extra":["d"],"color":"red","shadow_color":-1,"bold":true,"italic":true,"##,
        r##""underlined":false,"strikethrough":true,"obfuscated":false,"##,
        r##""click_event":{"command":"/help","action":"run_command"},"##,
        r##""hover_event":{"value":{"text":"c","color":"#000ABC"},"action":"show_text"},"##,
        r##""insertion":"i","font":"minecraft:default"}"##
    );
    assert_eq!(full().to_json(), expected);
}

/// Beyond 12 entries, Java's `HashMap` grows to 32 buckets.
#[test]
fn nbt_keys_of_a_large_compound_follow_java_hash_order() {
    let Tag::Compound(compound) = full().to_nbt() else {
        panic!("compound expected");
    };
    let keys: Vec<_> = compound.iter().map(|(k, _)| k.to_string_lossy()).collect();
    let expected = "color bold italic translate with click_event shadow_color extra \
                    underlined insertion strikethrough hover_event fallback obfuscated font";
    assert_eq!(keys.join(" "), expected);
}

#[test]
fn nbt_keys_follow_java_hash_order_and_lists_mix_types() {
    let text = Text::literal("a")
        .color(Color::RED)
        .append("b")
        .append(Text::literal("c").bold());
    // Key order: `color`, `extra`, `text`; the list mixes two types, the string is wrapped in `{"":
    // …}` there.
    let expected = b"\x0a\x08\0\x05color\0\x03red\
        \x09\0\x05extra\x0a\0\0\0\x02\
        \x08\0\0\0\x01b\0\
        \x08\0\x04text\0\x01c\x01\0\x04bold\x01\0\
        \x08\0\x04text\0\x01a\0";
    assert_eq!(nbt_bytes(&text), expected);
}

#[test]
fn other_contents() {
    let score: Text = Content::Score(Box::new(Score {
        name: "@p".into(),
        objective: "o".into(),
    }))
    .into();
    assert_eq!(
        score.to_json(),
        r#"{"score":{"name":"@p","objective":"o"}}"#
    );
    assert_eq!(score.plain(), "");
    let key: Text = Content::Keybind("key.jump".into()).into();
    assert_eq!(key.to_json(), r#"{"keybind":"key.jump"}"#);
    assert_eq!(key.plain(), "key.jump");

    let block = atlas("minecraft:blocks", "minecraft:item/apple", None);
    assert_eq!(block.to_json(), r#"{"sprite":"minecraft:item/apple"}"#);
    assert_eq!(block.plain(), "[item/apple]");
    let other = atlas("minecraft:gui", "a:b", None);
    assert_eq!(
        other.to_json(),
        r#"{"atlas":"minecraft:gui","sprite":"a:b"}"#
    );
    assert_eq!(other.plain(), "[a:b@gui]");
    let fallback = atlas("minecraft:gui", "a:b", Some("apple".into()));
    assert_eq!(fallback.plain(), "apple");
}

#[test]
fn plain_text_formats_like_vanilla() {
    let format = |format: &'static str| {
        let text = Text::translatable("blazerod.test").fallback(format);
        text.arg("A").arg(2.0e23).plain()
    };
    assert_eq!(format("%s-%s %%"), "A-2.0E23 %");
    assert_eq!(format("%2$s %1$s"), "2.0E23 A");
    for invalid in ["%d", "100%", "%3$s", "%0$s", "%s%s%s", "%1$%"] {
        assert_eq!(format(invalid), invalid);
    }
    for (number, expected) in [
        (0.001, "0.001"),
        (1.0e-4, "1.0E-4"),
        (100.0, "100.0"),
        (-0.0, "-0.0"),
        (4.9e-324, "4.9E-324"),
        (f64::NAN, "NaN"),
    ] {
        assert_eq!(Text::translatable("%s").arg(number).plain(), expected);
    }
    // A styled argument and the children follow.
    let name = Text::literal("Steve").color(Color::RED);
    let text = Text::translatable("<%s>").arg(name).arg(false).append("!");
    assert_eq!(text.plain(), "<Steve>!");
    // Without a fallback, the key; the jar translations come before the fallback.
    assert_eq!(Text::translatable("blazerod.test").plain(), "blazerod.test");
    let known = Text::translatable("multiplayer.disconnect.kicked").fallback("fallback text");
    assert!(!["fallback text", "multiplayer.disconnect.kicked"].contains(&known.plain().as_str()));
}

/// Length is counted in UTF-16 units, and nothing follows a cut.
#[test]
fn plain_text_stops_at_the_vanilla_length() {
    let emojis = "😀".repeat(524_288);
    let plain = Text::literal("a").append(emojis).append("b").plain();
    assert_eq!(plain.chars().count(), 524_288);
    assert!(plain.ends_with('😀'));
}

#[test]
fn plain_text_bounds_hostile_work() {
    let translation = |format: String| Text::translatable("blazerod.test").fallback(format);
    // Arguments repeated by their format: unbounded exponential.
    let mut bomb = Text::literal("");
    for _ in 0..60 {
        bomb = translation("%1$s%1$s".into()).arg(bomb);
    }
    // A long format reread at each visit, for an empty output.
    let many = "%1$s".repeat(16_000);
    let inner = translation(format!("%{}1$s", "0".repeat(65_000))).arg("");
    let outer = translation(many.clone()).arg(inner);
    let top = translation(many).arg(outer);
    let start = Instant::now();
    assert_eq!(bomb.plain(), "");
    assert_eq!(top.plain(), "");
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn argument_types_and_click_events_match_vanilla() {
    let text = Text::translatable("k")
        .arg(false)
        .arg(1_i8)
        .arg(2_i16)
        .arg(3_i64);
    assert_eq!(text.to_json(), r#"{"translate":"k","with":[false,1,2,3]}"#);
    assert_eq!(
        nbt_bytes(&text),
        b"\x0a\x09\x00\x04with\x0a\x00\x00\x00\x04\x01\x00\x00\x00\x00\x01\x00\x00\x01\x00\x02\x00\x00\x00\x02\x00\x04\x00\x00\x00\x00\x00\x00\x00\x00\x00\x03\x00\x08\x00\x09translate\x00\x01k\x00"
    );
    assert_eq!(Text::translatable("k").to_json(), r#"{"translate":"k"}"#);
    for (event, json) in [
        (
            ClickEvent::OpenUrl("https://a.b".into()),
            r#"{"url":"https://a.b","action":"open_url"}"#,
        ),
        (
            ClickEvent::SuggestCommand("/a".into()),
            r#"{"command":"/a","action":"suggest_command"}"#,
        ),
        (
            ClickEvent::ChangePage(2),
            r#"{"page":2,"action":"change_page"}"#,
        ),
        (
            ClickEvent::CopyToClipboard("v".into()),
            r#"{"value":"v","action":"copy_to_clipboard"}"#,
        ),
    ] {
        let mut text = Text::literal("");
        text.style_mut().click = Some(event);
        assert_eq!(
            text.to_json(),
            format!(r#"{{"text":"","click_event":{json}}}"#)
        );
    }
}

#[test]
fn plain_keeps_every_child_of_a_long_text() {
    let mut text = Text::literal("");
    for _ in 0..10_000 {
        text = text.append("a").append(Text::translatable("<%s>").arg("b"));
    }
    assert_eq!(text.plain(), "a<b>".repeat(10_000));
}

/// A lot of work without writing anything, then a lot of work after the cut.
#[test]
fn plain_text_bounds_work_without_output_and_past_the_end() {
    let repeat = "%1$s".repeat(16_000);
    let nested = |arg: Arg| {
        let inner = Text::translatable(repeat.clone()).arg(arg);
        Text::translatable(repeat.clone()).arg(inner)
    };
    let mut empty = Text::literal("");
    for _ in 0..200_000 {
        empty = empty.append("");
    }
    let start = Instant::now();
    assert_eq!(nested(Arg::Text(Box::new(empty))).plain(), "");
    assert_eq!(nested(Arg::Double(f64::MAX)).plain().len(), 1_048_576);
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "translation")]
fn arg_needs_a_translation() {
    let _ = Text::literal("x").arg(1);
}

/// `cargo test --release -p blazerod-text -- --ignored --nocapture`
#[test]
#[ignore = "measurement"]
fn measure_chat_message() {
    let message = || {
        let name = Text::literal("Steve").color(Color::YELLOW);
        Text::translatable("chat.type.text")
            .arg(name)
            .arg("Hello, world!")
    };
    println!(
        "Text {} B, Arg {} B, Style {} B",
        size_of::<Text>(),
        size_of::<Arg>(),
        size_of::<blazerod_text::Style>()
    );
    let text = message();
    let mut out = Vec::new();
    type Run<'a> = &'a dyn Fn(&mut Vec<u8>);
    let runs: [(&str, Run); 3] = [
        ("construction", &|_| drop(std::hint::black_box(message()))),
        ("NBT", &|out| {
            write_network(Some(&text.to_nbt()), out).unwrap()
        }),
        ("JSON", &|out| out.extend(text.to_json().bytes())),
    ];
    for (name, run) in runs {
        let start = Instant::now();
        for _ in 0..100_000 {
            out.clear();
            run(&mut out);
            std::hint::black_box(&out);
        }
        let nanos = start.elapsed().as_nanos() / 100_000;
        println!("{name}: {nanos} ns, {} B", out.len());
    }
}

#[test]
fn a_message_takes_its_arguments() {
    let said = blazerod_text::english_message("chat.type.admin", &["Alice", "hi"]);
    assert_eq!(said, "[Alice: hi]");
}

#[test]
#[should_panic(expected = "no message commands.nothing")]
fn a_message_which_does_not_exist_is_not_its_key() {
    let _ = blazerod_text::english_message("commands.nothing", &[]);
}

#[test]
#[should_panic(expected = "arguments of chat.type.admin")]
fn a_message_is_not_given_with_an_argument_missing() {
    let _ = blazerod_text::english_message("chat.type.admin", &["Alice"]);
}
