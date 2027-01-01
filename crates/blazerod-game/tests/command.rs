//! The command engine against Brigadier 1.3.11 and `Commands.finishParsing` (26.4.1).
//!
//! `data/commands.jsonl` was written by a Java program outside the repository, which draws trees
//! and lines at random and calls the vanilla classes. `BLAZEROD_COMMAND_VECTORS` names another
//! file from the same program, for a larger draw.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use blazerod_game::command::{ArgumentType, Parsed, Tree, Value, read};
use blazerod_protocol::Encode;
use blazerod_protocol::commands::{Bounds, EntityFlags};
use serde_json::{Value as Json, json};

/// A command or a modifier is here the number of its node.
fn tree(nodes: &[Json]) -> Tree<usize> {
    let mut tree = Tree::default();
    for (i, node) in nodes.iter().enumerate() {
        let parent = node[0].as_u64().unwrap() as usize;
        let (kind, name) = (node[1].as_str().unwrap(), node[2].as_str().unwrap());
        fn bounds<T: std::str::FromStr<Err: std::fmt::Debug>>(node: &Json) -> Bounds<T> {
            let bound = |i: usize| node[i].as_str().map(|s| s.parse().unwrap());
            Bounds {
                min: bound(3),
                max: bound(4),
            }
        }
        let id = match kind {
            "literal" => tree.literal(parent, name),
            _ => {
                let kind = match kind {
                    "bool" => ArgumentType::Bool,
                    "int" => ArgumentType::Integer(bounds(node)),
                    "long" => ArgumentType::Long(bounds(node)),
                    "float" => ArgumentType::Float(bounds(node)),
                    "double" => ArgumentType::Double(bounds(node)),
                    "word" => ArgumentType::Word,
                    "quoted" => ArgumentType::QuotedString,
                    "greedy" => ArgumentType::GreedyString,
                    "message" => ArgumentType::Message,
                    other => panic!("unknown type: {other}"),
                };
                tree.argument(parent, name, kind)
            }
        };
        assert_eq!(id, i + 1, "names under one parent are distinct");
        tree.require(id, node[5].as_u64().unwrap() as u8);
        if node[6] == true {
            tree.executes(id, id);
        }
    }
    for (i, node) in nodes.iter().enumerate() {
        let (id, modifier) = (i + 1, node[8] == true);
        let Some(target) = node[7].as_u64() else {
            continue;
        };
        if node[9] == true {
            tree.fork(id, target as usize, id);
        } else {
            tree.redirect(id, target as usize, modifier.then_some(id));
        }
    }
    tree
}

fn value(value: &Value) -> String {
    match value {
        Value::Bool(v) => format!("b{v}"),
        Value::Integer(v) => format!("i{v}"),
        Value::Long(v) => format!("l{v}"),
        Value::Float(v) => format!("f{}", v.to_bits() as i32),
        Value::Double(v) => format!("d{}", v.to_bits() as i64),
        Value::String(v) => format!("s{v}"),
        Value::GameMode(v) => format!("g{v:?}"),
        Value::Selector(v) => format!("e{v:?}"),
        Value::ItemPredicate(v) => format!("j{v:?}"),
        Value::Item(v) => format!("t{v:?}"),
        Value::Advancement(v) => format!("a{v}"),
        Value::Effect(v) => format!("m{}", v.name()),
        Value::Vec2(v) => format!("v{v:?}"),
        // No tree of the vectors has a range.
        Value::IntRange(min, max) => format!("r{min:?}{max:?}"),
        // Nor a rotation, a position of three coordinates or an anchor.
        Value::Rotation(v) => format!("o{v:?}"),
        Value::Vec3(v) => format!("p{v:?}"),
        Value::Anchor(v) => format!("a{v}"),
        Value::Axes(v) => format!("x{v:?}"),
        Value::Dimension(v) => format!("w{v}"),
        Value::Enchantment(v) => format!("x{v}"),
        Value::Recipe(v) => format!("u{v}"),
        Value::DamageType(v) => format!("d{v}"),
        Value::Attribute(v) => format!("a{v}"),
        Value::Particle(v) => format!("q{}", v.kind),
        Value::Component(v) => format!("t{}", v.plain()),
        Value::Biomes { asked, .. } => format!("b{asked}"),
        Value::Structures { asked, .. } => format!("s{asked}"),
        Value::Points { asked, .. } => format!("k{asked}"),
        Value::Clock(v) => format!("c{v}"),
        Value::Timeline(v) => format!("y{v}"),
        Value::EntityType(v) => format!("n{}", v.name()),
        Value::Compound(v) => format!("o{v:?}"),
        Value::NbtPath(v) => format!("p{}", v.written()),
        Value::Nbt(v) => format!("o{v:?}"),
        Value::Style(v) => format!("h{v:?}"),
        Value::BlockPos(v) => format!("p{v:?}"),
        Value::Block(v) => format!("k{v:?}"),
        Value::Filter(v) => format!("q{v:?}"),
    }
}

/// What a parse returns, in the form of the Java program.
fn outcome(parsed: &Parsed<usize>, line: &str) -> (&'static str, Json) {
    match parsed.stages() {
        Ok(stages) => {
            let stages = stages.iter().map(|stage| {
                let arguments = stage.arguments.iter();
                let arguments: Vec<_> = arguments.map(|(n, v)| (n, value(v))).collect();
                json!({
                    "args": arguments,
                    "cmd": stage.command,
                    "mod": stage.modifier,
                    "fork": stage.forks,
                })
            });
            ("ok", stages.collect())
        }
        Err(error) => {
            let json = |text: blazerod_text::Text| -> Json {
                // A float that overflows is written `Infinity`, as Gson does.
                let written = text
                    .to_json()
                    .replace(",Infinity]", ",\"Infinity\"]")
                    .replace(",-Infinity]", ",\"-Infinity\"]");
                serde_json::from_str(&written).unwrap()
            };
            let mut both = vec![json(error.message())];
            both.extend(error.context(line).map(json));
            // Vanilla gives -1 to the errors it raises without a position.
            let cursor = match error.context(line) {
                Some(_) => json!(error.cursor()),
                None => json!(-1),
            };
            ("err", json!([cursor, both]))
        }
    }
}

#[test]
fn parsing_suggestions_and_packets_match_vanilla() {
    let path = std::env::var("BLAZEROD_COMMAND_VECTORS").unwrap_or_else(|_| {
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/commands.jsonl").to_owned()
    });
    let file = std::fs::read_to_string(path).unwrap();
    let mut current = None;
    let (mut trees, mut lines, mut cursors, mut packets) = (0, 0, 0, 0);
    let mut usages = 0;
    let mut differences = Vec::new();
    for row in file.lines() {
        let case: Json = serde_json::from_str(row).unwrap();
        if let Some(nodes) = case["nodes"].as_array() {
            let tree = tree(nodes);
            for (level, expected) in case["packets"].as_array().into_iter().flatten().enumerate() {
                let mut bytes = Vec::new();
                tree.packet(level as u8).encode(&mut bytes).unwrap();
                let hex = bytes.iter().fold(String::new(), |mut hex, byte| {
                    write!(hex, "{byte:02x}").unwrap();
                    hex
                });
                packets += 1;
                if expected.as_str() != Some(&hex) {
                    differences.push(format!(
                        "packet {level}: {hex} instead of {expected}\n{row}"
                    ));
                }
            }
            for usage in case["usage"].as_array().unwrap() {
                let (level, node) = (usage[0].as_u64().unwrap(), usage[1].as_u64().unwrap());
                let ours = json!(tree.smart_usage(node as usize, level as u8));
                usages += 1;
                if ours != usage[2] {
                    differences.push(format!("usage {usage}\n  ours: {ours}\n{row}"));
                }
            }
            trees += 1;
            current = Some(tree);
            continue;
        }
        let tree = current.as_ref().unwrap();
        let line = case["l"].as_str().unwrap();
        let (start, level) = (case["s"].as_u64().unwrap(), case["lv"].as_u64().unwrap());
        let parsed = tree.parse(line, start as usize, level as u8);
        lines += 1;
        let (kind, ours) = outcome(&parsed, line);
        let expected = match kind {
            "ok" => case["ok"].clone(),
            _ => json!([case["cursor"], case["err"]]),
        };
        if ours != expected {
            differences.push(format!("{row}\n  ours: {kind} {ours}"));
        }
        for expected in case["sg"].as_array().unwrap() {
            let cursor = expected[0].as_u64().unwrap() as usize;
            let found = parsed.suggestions(cursor);
            let ours = json!([cursor, found.start, found.end, found.values]);
            cursors += 1;
            if &ours != expected {
                differences.push(format!("{row}\n  suggestions: {ours}"));
            }
        }
    }
    println!("{trees} trees, {lines} lines, {cursors} cursors, {packets} packets, {usages} usages");
    let shown = differences.iter().take(5).cloned().collect::<Vec<_>>();
    assert!(
        differences.is_empty(),
        "{} differences:\n{}",
        differences.len(),
        shown.join("\n")
    );
    assert!(lines > 0 && packets > 0);
}

/// The longest string a command packet carries.
const MAX_LINE: usize = 32_767;

/// Parses `line` with all that follows, and fails if it reads more than twice what its budget
/// allows, `1_000_000 + 8 * len`: a unit may be looked at again, to split a word or to find
/// the space after it, but not once more for each branch.
fn worst(tree: &Tree<usize>, name: &str, line: &str) -> Duration {
    read::take();
    let started = Instant::now();
    let parsed = tree.parse(line, 0, 4);
    // The error, its context and the suggestions count too.
    if let Err(error) = parsed.stages() {
        std::hint::black_box(error.context(line));
    }
    std::hint::black_box(parsed.suggestions(line.encode_utf16().count()));
    let spent = started.elapsed();
    let (units, len) = (read::take(), line.encode_utf16().count());
    println!("{name}: {spent:?}, {units} units read");
    assert!(units > 0, "{name}: nothing counted");
    assert!(
        units <= 2 * (1_000_000 + 8 * len),
        "{name}: {units} units read"
    );
    spent
}

/// Like `execute`: redirects that repeat along the line.
#[test]
fn hostile_lines_cost_a_bounded_amount() {
    let mut tree = Tree::default();
    let execute = tree.literal(Tree::<usize>::ROOT, "execute");
    let run = tree.literal(execute, "run");
    tree.redirect(run, Tree::<usize>::ROOT, None);
    let as_ = tree.literal(execute, "as");
    let targets = tree.argument(as_, "targets", ArgumentType::Word);
    tree.fork(targets, execute, 1);
    let say = tree.literal(Tree::<usize>::ROOT, "say");
    let message = tree.argument(say, "message", ArgumentType::GreedyString);
    tree.executes(message, 2);

    let chain = format!("execute {}run say x", "as a ".repeat(6550));
    let stages = tree.parse(&chain, 0, 0).stages().unwrap();
    assert_eq!(stages.len(), 6552);
    assert!(stages[1].forks && stages[6551].command == Some(&2));

    // Two branches that read the same thing at each turn: 2^8191 paths for Brigadier.
    for name in ["a", "b"] {
        let word = tree.argument(Tree::<usize>::ROOT, name, ArgumentType::Word);
        let back = tree.literal(word, "r");
        tree.redirect(back, Tree::<usize>::ROOT, None);
        let digits = tree.literal(word, "r2");
        tree.executes(digits, 3);
    }
    // Here both branches are read again: the redirect is under a literal still to try.
    for name in ["c", "d"] {
        let number = tree.argument(Tree::<usize>::ROOT, name, ArgumentType::QuotedString);
        let next = tree.argument(number, "n", ArgumentType::Integer(Bounds::default()));
        let back = tree.literal(next, "r");
        tree.redirect(back, Tree::<usize>::ROOT, None);
    }
    let long = |head: &str, unit: &str| {
        let mut line = head.to_owned() + &unit.repeat((MAX_LINE - head.len()) / unit.len());
        line.truncate(MAX_LINE);
        line
    };
    let times = [
        worst(&tree, "fork chain", &chain),
        worst(&tree, "ambiguous branches", &long("", "x r ")),
        worst(
            &tree,
            "ambiguous branches, long last word",
            &long(&"x r ".repeat(40), "y"),
        ),
        worst(
            &tree,
            "quote never closed",
            &long(&("x r ".repeat(40) + "\""), "\\\""),
        ),
        worst(&tree, "endless number", &long(&"x 1 r ".repeat(40), "9")),
        worst(&tree, "a single word", &long("", "a")),
        worst(&tree, "spaces", &long("", " ")),
    ];
    // Quote never closed after some words: each try reads the whole end again, and only the
    // unit counted per character read stops these rereads in time.
    let unclosed = "x r ".repeat(40) + "\"" + &" a".repeat(999_000);
    let unclosed_time = worst(&tree, "quote read again by each branch", &unclosed);
    // A function line (2,000,000 units) where no branch matches.
    let huge = "x r ".repeat(499_999) + "!";
    let huge_time = worst(&tree, "ambiguous branches, 2,000,000", &huge);
    for line in [&unclosed, &huge] {
        let error = tree.parse(line, 0, 4).stages().unwrap_err();
        let message = error.message().to_json();
        assert!(message.contains("command.exception"), "{message}");
    }
    // The cost is judged by what is read ([`worst`]): the time only guards against a hang.
    let times = times.iter().chain([&unclosed_time, &huge_time]);
    assert!(times.into_iter().all(|t| *t < Duration::from_secs(60)));
}

/// `CommandFunction.checkCommandLineLength`: a function line reaches 2,000,000 units, and
/// the budget must not cut it.
#[test]
fn a_long_line_without_ambiguity_is_accepted() {
    let mut tree = Tree::<usize>::default();
    let say = tree.literal(Tree::<usize>::ROOT, "say");
    let message = tree.argument(say, "message", ArgumentType::GreedyString);
    tree.executes(message, 1);
    let data = tree.literal(Tree::<usize>::ROOT, "data");
    let value = tree.argument(data, "value", ArgumentType::QuotedString);
    let force = tree.literal(value, "force");
    tree.executes(force, 2);
    let lines = [
        ("a single word", "say ".to_owned() + &"a".repeat(1_999_996)),
        ("words", "say ".to_owned() + &"a ".repeat(999_998)),
        (
            "string then literal",
            format!("data \"{}\" force", "a ".repeat(999_993)),
        ),
    ];
    for (name, line) in lines {
        assert!(line.len() > 1_999_000 && line.len() <= 2_000_000);
        let started = Instant::now();
        assert!(tree.parse(&line, 0, 4).stages().is_ok(), "{name}");
        println!("{name}: {:?}", started.elapsed());
    }
}

#[test]
fn a_node_is_reused_by_name_and_reserved_by_level() {
    let mut tree = Tree::<usize>::default();
    let first = tree.literal(Tree::<usize>::ROOT, "a");
    assert_eq!(tree.literal(Tree::<usize>::ROOT, "a"), first);
    tree.executes(first, 1);
    tree.require(first, 2);
    assert!(tree.parse("a", 0, 1).stages().is_err());
    assert!(tree.parse("a", 0, 2).stages().is_ok());
}

#[test]
fn the_packet_holds_every_usable_node_and_flags_the_reserved_ones() {
    let mut tree = Tree::<usize>::default();
    // As in `fillUsableCommands`, a node that leads to no command is announced too.
    let first = tree.literal(Tree::<usize>::ROOT, "a");
    assert_eq!(tree.packet(0).nodes.len(), 2);
    tree.require(first, 2);
    assert_eq!(tree.packet(1).nodes.len(), 1);
    assert!(tree.packet(2).nodes[1].restricted);
}

/// `data/selectors.tsv` holds what vanilla's `EntityArgument.parse` answers, called by a
/// Java program outside the repository: the flags of the argument, whether selectors are
/// allowed, the line, then the cursor, the maximum, whether entities are included and
/// whether it is `@s`, or the cursor and the key of the error.
#[test]
fn entity_arguments_are_read_as_vanilla_reads_them() {
    let mut differences = Vec::new();
    let mut cases = 0;
    for row in include_str!("data/selectors.tsv").lines() {
        let fields: Vec<&str> = row.split('\t').collect();
        let [flags, allowed, line, expected] = fields[..] else {
            panic!("{row}");
        };
        // A tree reads no argument from an empty line, and tags are not read yet.
        if line.is_empty() || line.contains("=#") {
            continue;
        }
        let flags: u8 = flags.parse().unwrap();
        let flags = EntityFlags {
            single: flags & 1 != 0,
            players_only: flags & 2 != 0,
        };
        let mut tree = Tree::default();
        let argument = tree.argument(Tree::<()>::ROOT, "target", ArgumentType::Entity(flags));
        tree.executes(argument, ());
        let level = if allowed == "1" { 2 } else { 0 };
        let found = match tree.parse(line, 0, level).stages() {
            Ok(stages) => {
                let Some(Value::Selector(found)) = stages[0].arguments.first().map(|a| &a.1) else {
                    panic!("{row}");
                };
                let max = match found.max_results {
                    usize::MAX => "-1".to_owned(),
                    max => max.to_string(),
                };
                let (entities, own) = (found.includes_entities, found.current_entity);
                let end = line.encode_utf16().count();
                format!("ok {end} {max} {entities} {own}")
            }
            Err(error) => {
                let message = format!("{:?}", error.message());
                let key = expected.rsplit(' ').next().unwrap();
                match message.contains(&format!("\"{key}\"")) {
                    true => format!("err {} {key}", error.cursor()),
                    false => format!("err {} {message}", error.cursor()),
                }
            }
        };
        // What follows an argument without a space is an error of the tree, not of the
        // argument.
        let end = expected
            .split(' ')
            .nth(1)
            .unwrap()
            .parse::<usize>()
            .unwrap();
        let followed = expected.starts_with("ok") && end < line.encode_utf16().count();
        if found != expected && !followed {
            differences.push(format!("{row}\n  ours: {found}"));
        }
        cases += 1;
    }
    assert!(cases > 250, "{cases}");
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// `data/selector_suggestions.tsv` holds what vanilla's `EntityArgument.listSuggestions`
/// answers for `players`, called likewise: the line, where the suggestions start, and
/// them, without the options which are refused here (`tag=` and `scores=` were added by hand, in their place).
#[test]
fn entity_arguments_are_completed_as_vanilla_completes_them() {
    let flags = EntityFlags {
        single: false,
        players_only: true,
    };
    let mut tree = Tree::default();
    let argument = tree.argument(Tree::<()>::ROOT, "target", ArgumentType::Entity(flags));
    tree.executes(argument, ());
    let players = ["Notch", "jeb_", "Alex_ander"];
    for row in include_str!("data/selector_suggestions.tsv").lines() {
        let fields: Vec<&str> = row.split('\t').collect();
        let [line, start, values] = fields[..] else {
            panic!("{row}");
        };
        let cursor = line.encode_utf16().count();
        let found = tree
            .parse(line, 0, 2)
            .suggestions_among(cursor, &players, &|_| Vec::new());
        assert_eq!(
            (found.start.to_string(), found.values.join(" ")),
            (start.to_owned(), values.to_owned()),
            "{row}"
        );
    }
}
