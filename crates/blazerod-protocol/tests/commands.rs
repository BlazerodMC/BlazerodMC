//! `commands` packet. The bytes of both trees come from vanilla 26.4.1's classes
//! (`ClientboundCommandsPacket`, tree built with Brigadier), run by a Java program outside the
//! repository. The verdicts for rejected or accepted trees are those of its decoding followed by
//! `getRoot`.

use blazerod_data::{CommandArgumentType, ContextKeySet};
use blazerod_protocol::commands::{
    Argument, Bounds, Commands, EntityFlags, Node, NodeKind, Pattern, Suggestions,
};
use blazerod_protocol::*;

/// Argument packet: a root and one child per variant of each type.
const ARGUMENTS: &str = "\
    5f005e0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20212223242526272829\
    2a2b2c2d2e2f303132333435363738393a3b3c3d3e3f404142434445464748494a4b4c4d4e4f505152535455\
    565758595a5b5c5d5e0200026130000200026131010200026132020200026133030200026134040200026135\
    05020002613606020002613707010200026138071f02000261390801020003613130081f0200036131310902\
    00036131320a0200036131330b000200036131340b01fe41eb2d660058350200036131350b027fefffffffff\
    ffff0200036131360b03fe41eb2d660058357fefffffffffffff0200036131370c000200036131380c010200\
    036131390c020200036132300c030200036132310d0200036132320e0200036132330f000200036132340f01\
    bfc000000200036132350f02402000000200036132360f03bfc0000040200000020003613237100200036132\
    3811020003613239120200036133301302000361333114020003613332150200036133331602000361333417\
    0200036133351800020003613336180180000000020003613337180200000007020003613338180380000000\
    00000007020003613339190200036134301a0200036134311b0200036134321c0200036134331d0002000361\
    34341d01fffffffffffffffb0200036134351d027fffffffffffffff0200036134361d03fffffffffffffffb\
    7fffffffffffffff0200036134371e010200036134381e1f0200036134391f010200036135301f1f02000361\
    35312001020003613532201f0200036135332102000361353422020003613535230200036135362402000361\
    3537250200036135382602000361353927020003613630280200036136312902612b00020003613632290001\
    08000268690200036136332a0200036136342b0f6d696e6563726166743a626c6f636b0200036136352b156d\
    696e6563726166743a656e746974795f747970650200036136362c0200036136372d0f6d696e656372616674\
    3a626c6f636b0200036136382d156d696e6563726166743a656e746974795f747970650200036136392e0f6d\
    696e6563726166743a626c6f636b0200036137302e156d696e6563726166743a656e746974795f7479706502\
    00036137312f0200036137323000020003613733300102000361373431020003613735320102000361373632\
    1f02000361373733020003613738340200036137393502000361383036020003613831370200036138323802\
    0003613833390200036138343a000200036138353a01000000090200036138363a02fffffff7020003613837\
    3a0300000009fffffff70200036138383b0200036138393c000200036139303c010200036139313d00020003\
    6139323d010200036139333e00";

/// Literals, flags, redirects and the five suggestion sources.
const GRAPH: &str = "\
    090002010205060304050607080372756e290001026f7009000002c3a9120002733004001200027331040112\
    000273320402120002733304033600027334040402017802797a00";

fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn check(hex: &str, packet: &Commands) {
    let body = unhex(hex);
    let mut out = Vec::new();
    packet.encode(&mut out).unwrap();
    assert_eq!(out, body);
    let mut reader = Reader::new(&body);
    assert_eq!(Commands::decode(&mut reader).as_ref(), Ok(packet));
    assert_eq!(reader.remaining(), 0);
}

fn text(value: &str) -> McString<'_> {
    McString(value.into())
}

fn bounds<T: Copy>(min: T, max: T) -> [Bounds<T>; 4] {
    let (min, max) = (Some(min), Some(max));
    [(None, None), (min, None), (None, max), (min, max)].map(|(min, max)| Bounds { min, max })
}

/// The variants of a type, in the order of the Java program.
fn variants(kind: CommandArgumentType) -> Vec<Argument<'static>> {
    use Argument as A;
    use CommandArgumentType as T;
    let both = [false, true];
    let registries =
        ["minecraft:block", "minecraft:entity_type"].map(|name| Identifier::parse(name).unwrap());
    // `generic` and the last entry of the registry.
    let contexts = [1, 31].map(|id| ContextKeySet::from_id(id).unwrap());
    match kind {
        T::FLOAT => bounds(-1.5, 2.5).map(A::Float).into(),
        T::DOUBLE => bounds(-1.5e300, f64::MAX).map(A::Double).into(),
        T::INTEGER => bounds(i32::MIN, 7).map(A::Integer).into(),
        T::LONG => bounds(-5, i64::MAX).map(A::Long).into(),
        T::TIME => bounds(9, -9).map(A::Time).into(),
        T::ENTITY => [(false, false), (true, false), (false, true), (true, true)]
            .map(|(single, players_only)| {
                A::Entity(EntityFlags {
                    single,
                    players_only,
                })
            })
            .into(),
        T::SCORE_HOLDER => both.map(A::ScoreHolder).into(),
        T::VEC2 => both.map(A::Vec2).into(),
        T::VEC3 => both.map(A::Vec3).into(),
        // The literal component `hi`: an NBT string.
        T::PATTERN => [("a+", None), ("", Some(RawNbt(&[8, 0, 2, b'h', b'i'])))]
            .map(|(pattern, error_message)| {
                A::Pattern(Pattern {
                    pattern: text(pattern),
                    error_message,
                })
            })
            .into(),
        T::RESOURCE => registries.map(A::Resource).into(),
        T::RESOURCE_OR_TAG => registries.map(A::ResourceOrTag).into(),
        T::RESOURCE_SELECTOR => registries.map(A::ResourceSelector).into(),
        T::CONTEXT_INT_PROVIDER => contexts.map(A::ContextIntProvider).into(),
        T::CONTEXT_FLOAT_PROVIDER => contexts.map(A::ContextFloatProvider).into(),
        T::LOOT_TABLE => contexts.map(A::LootTable).into(),
        T::LOOT_MODIFIER => contexts.map(A::LootModifier).into(),
        T::LOOT_PREDICATE => contexts.map(A::LootPredicate).into(),
        T::SLOT_SOURCE => contexts.map(A::SlotSource).into(),
        plain => vec![A::Plain(plain)],
    }
}

#[test]
fn every_argument_type_matches_vanilla() {
    let names: Vec<String> = (0..200).map(|i| format!("a{i}")).collect();
    let arguments = (0..).map_while(CommandArgumentType::from_id);
    let mut nodes = vec![Node::default()];
    for (name, parser) in names.iter().zip(arguments.flat_map(variants)) {
        let rank = nodes.len() as i32;
        nodes[0].children.push(rank);
        nodes.push(Node {
            kind: NodeKind::Argument {
                name: text(name),
                parser,
                suggestions: None,
            },
            ..Node::default()
        });
    }
    check(ARGUMENTS, &Commands { nodes, root: 0 });
}

fn literal<'a>(name: &'a str, redirect: Option<i32>, children: &[i32]) -> Node<'a> {
    Node {
        kind: NodeKind::Literal(text(name)),
        redirect,
        children: children.to_vec(),
        ..Node::default()
    }
}

#[test]
fn flags_redirects_and_suggestions_match_vanilla() {
    let root = Node {
        children: vec![1, 2],
        ..Node::default()
    };
    let run = Node {
        executable: true,
        ..literal("run", None, &[3, 4, 5, 6, 7, 8])
    };
    let op = Node {
        restricted: true,
        ..literal("op", Some(1), &[])
    };
    let mut nodes = vec![root, run, op, literal("é", Some(0), &[])];
    let values = List(vec![text("x"), text("yz")]);
    let sources = [
        ("s0", Suggestions::AskServer),
        ("s1", Suggestions::AvailableSounds),
        ("s2", Suggestions::SummonableEntities),
        ("s3", Suggestions::PostEffects),
        ("s4", Suggestions::Literal(values)),
    ];
    for (name, source) in sources {
        let flagged = name == "s4";
        nodes.push(Node {
            kind: NodeKind::Argument {
                name: text(name),
                parser: Argument::Plain(CommandArgumentType::BOOL),
                suggestions: Some(source),
            },
            executable: flagged,
            restricted: flagged,
            ..Node::default()
        });
    }
    check(GRAPH, &Commands { nodes, root: 0 });
}

/// Rank of the root last.
const ACCEPTED: &[&str] = &[
    // Root alone.
    "01 0000 00",
    // Type 3 and bits 64 and 128: a root.
    "01 c300 00",
    // The suggestions bit is ignored on a literal.
    "02 000101 11000161 00",
    // Out-of-bounds ranks of a node that the root does not reach.
    "02 0000 010109 00 00",
    "02 0000 0900090161 00",
    // The redirect of a root is not followed.
    "01 080009 00",
    // A redirect to its own parent: neither the redirects nor the children, taken alone, make a
    // cycle.
    "03 000101 01010201 61 0900010162 00",
    // Root among the children.
    "02 000101 0000 00",
];

const REFUSED: &[(&str, Error)] = &[
    ("00 00", Error::InvalidCommandTree),
    // Root out of bounds, negative, or not a root.
    ("01 0000 01", Error::InvalidCommandTree),
    ("01 0000 ffffffff0f", Error::InvalidCommandTree),
    ("01 01000161 00", Error::InvalidCommandTree),
    // Child and redirect out of bounds.
    ("01 000101 00", Error::InvalidCommandTree),
    ("01 0001ffffffff0f 00", Error::InvalidCommandTree),
    ("02 000101 0900090161 00", Error::InvalidCommandTree),
    // Cycles of children and redirects, even unreachable.
    ("01 000100 00", Error::InvalidCommandTree),
    (
        "03 0000 01010201 61 01010101 62 00",
        Error::InvalidCommandTree,
    ),
    ("02 0000 090001 0161 00", Error::InvalidCommandTree),
    (
        "03 0000 090002 0161 090001 0162 00",
        Error::InvalidCommandTree,
    ),
    // Unknown argument type, suggestion type and context set.
    ("01 02000161 3f 00", Error::UnknownRegistryId(63)),
    ("01 02000161 ffffffff0f 00", Error::UnknownRegistryId(-1)),
    ("01 12000161 04 05 00", Error::UnknownRegistryId(5)),
    ("01 02000161 07 20 00", Error::UnknownRegistryId(32)),
    // Negative node and child counts, or without the elements.
    ("ffffffff0f 00", Error::NegativeLength(-1)),
    ("01 00ffffffff0f 00", Error::NegativeLength(-1)),
    ("ffffffff07 0000 00", Error::UnexpectedEnd),
    ("01 00ffffffff07 00", Error::UnexpectedEnd),
];

/// Decodes like a `play` packet, which also rejects extra bytes.
fn decode(hex: &str) -> Result<(), Error> {
    let hex: String = hex.split_whitespace().collect();
    let mut body = vec![blazerod_data::packets::play::clientbound::COMMANDS as u8];
    body.extend(unhex(&hex));
    play::Clientbound::decode(&body).map(drop)
}

#[test]
fn invalid_trees_get_the_vanilla_verdict() {
    for hex in ACCEPTED {
        assert_eq!(decode(hex), Ok(()), "{hex}");
    }
    for (hex, error) in REFUSED {
        assert_eq!(decode(hex), Err(error.clone()), "{hex}");
    }
}

#[test]
fn a_property_type_cannot_be_sent_without_its_properties() {
    let mut out = Vec::new();
    let bare = Argument::Plain(CommandArgumentType::INTEGER);
    let id = CommandArgumentType::INTEGER.id().into();
    assert_eq!(bare.encode(&mut out), Err(Error::UnknownRegistryId(id)));
}

/// A chain of redirects and children much longer than a stack.
#[test]
fn a_deep_tree_is_decoded_without_recursion() {
    const LEN: i32 = 500_000;
    let mut nodes = vec![Node {
        children: vec![1],
        ..Node::default()
    }];
    for i in 1..LEN {
        let next = (i + 1 < LEN).then_some(i + 1);
        nodes.push(literal("a", next, next.as_slice()));
    }
    let packet = Commands { nodes, root: 0 };
    let mut out = Vec::new();
    packet.encode(&mut out).unwrap();
    assert_eq!(Commands::decode(&mut Reader::new(&out)), Ok(packet));
}
