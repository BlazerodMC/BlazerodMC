use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_text::{Color, Content, english_message};
use blazerod_world::save::GameType;

use super::pretty::pretty;
use blazerod_data::properties;
use blazerod_protocol::play::Clientbound;

use crate::collision::BlockView;
use crate::game::movement::tests::{packets, world};
use crate::game::tests::join;
use crate::game::{CommandRules, Game};

fn flat() -> Game {
    world(GameType::Creative, &[]).0
}

fn run(game: &mut Game, line: &str) -> (String, Option<i32>) {
    let output = game.run_console(line, true);
    (output.lines.join("\n"), output.result)
}

fn said(key: &str, args: &[&str]) -> String {
    format!("System chat: {}", english_message(key, args))
}

/// The answer to `line`, a `data get` of the block at 2 -60 3 which succeeds.
fn block_query(game: &mut Game, line: &str, shown: &str) -> Option<i32> {
    let (told, result) = run(game, line);
    let wanted = said("commands.data.block.query", &["2", "-60", "3", shown]);
    assert_eq!(told, wanted, "{line}");
    result
}

fn tag(text: &str) -> Tag {
    let units: Vec<u16> = text.encode_utf16().collect();
    snbt::parse_argument(&units, 0).unwrap().0
}

/// The plain text of `pretty`, and the colored pieces of it.
fn shown(value: &Tag) -> (String, Vec<(String, Option<Color>)>) {
    let text = pretty(value);
    let mut pieces = Vec::new();
    for child in &text.children {
        let Content::Literal(piece) = &child.content else {
            panic!("{child:?}");
        };
        let color = child.style().and_then(|style| style.color);
        pieces.push((piece.to_string(), color));
    }
    (
        pieces.iter().map(|(piece, _)| piece.as_str()).collect(),
        pieces,
    )
}

#[test]
fn a_tag_is_shown_as_vanilla_writes_it() {
    let wrote = |text: &str| shown(&tag(text)).0;
    for (value, expected) in [
        ("{}", "{}"),
        ("[]", "[]"),
        (
            "{a:1b,b:2s,c:3,d:4L,e:1.5f,f:2.5d,g:\"x\"}",
            "{a: 1b, b: 2s, c: 3, d: 4L, e: 1.5f, f: 2.5d, g: \"x\"}",
        ),
        ("[B;1b,-2b]", "[B; 1b, -2b]"),
        ("[I;1,2]", "[I; 1, 2]"),
        ("[L;1L]", "[L; 1L]"),
        ("[B;]", "[B;]"),
        ("[{a:1},{}]", "[{a: 1}, {}]"),
        ("{\"a b\":1,\"c.d+e_f-g\":2}", "{\"a b\": 1, c.d+e_f-g: 2}"),
    ] {
        assert_eq!(wrote(value), expected, "{value}");
    }
}

#[test]
fn the_parts_of_a_tag_have_the_colors_of_vanilla() {
    let pieces = shown(&tag("{k:[B;1b],s:\"v\"}")).1;
    let colored: Vec<(&str, Color)> = pieces
        .iter()
        .filter_map(|(piece, color)| Some((piece.as_str(), (*color)?)))
        .collect();
    assert_eq!(
        colored,
        [
            ("k", Color::AQUA),
            ("B", Color::RED),
            ("1", Color::GOLD),
            ("b", Color::RED),
            ("s", Color::AQUA),
            ("v", Color::GREEN),
        ]
    );
}

#[test]
fn what_is_long_or_deep_is_folded() {
    let ints = |count: i32| Tag::IntArray((0..count).collect());
    let written = shown(&ints(128)).0;
    assert!(written.ends_with("126, 127]"), "{written}");
    let written = shown(&ints(129)).0;
    assert!(written.ends_with("126, 127,<...>]"), "{written}");
    // A list of numbers stays whole, and so does a long one of anything.
    for element in [Tag::Int(7), Tag::String("x".into())] {
        let list = Tag::List(vec![element; 200]);
        assert!(!shown(&list).0.contains("<...>"));
    }
    let nested = |levels: usize| {
        let mut value = Tag::Int(1);
        for level in 0..levels {
            value = if level % 2 == 0 {
                Tag::List(vec![value])
            } else {
                let mut compound = Compound::new();
                compound.insert("a", value);
                Tag::Compound(compound)
            };
        }
        value
    };
    // 64 levels are shown, what is under them is not.
    assert!(!shown(&nested(64)).0.contains("<...>"));
    assert!(shown(&nested(65)).0.contains("<...>"));
    assert!(shown(&nested(66)).0.contains("<...>"));
}

#[test]
fn data_get_answers_with_a_block_entity_and_what_a_path_leads_to() {
    let mut game = flat();
    let placed =
        "setblock 2 -60 3 minecraft:chest{Items:[{Slot:4b,id:\"minecraft:stone\",count:3}]}";
    assert_eq!(run(&mut game, placed).1, Some(1));
    let block = "data get block 2 -60 3";
    let (told, result) = run(&mut game, block);
    assert_eq!(result, Some(1));
    for part in [
        "id: \"minecraft:chest\"",
        "x: 2",
        "y: -60",
        "z: 3",
        "count: 3",
    ] {
        assert!(told.contains(part), "{part} in {told}");
    }
    assert!(!told.contains("keepPacked"), "{told}");
    // The result is the number, or how much there is in it.
    for (path, shown, result) in [
        ("y", "-60", -60),
        ("Items[0].count", "3", 3),
        ("Items[-1].count", "3", 3),
        ("Items[].count", "3", 3),
        ("Items[{Slot:4b}].count", "3", 3),
        ("Items[0].id", "\"minecraft:stone\"", 15),
        ("\"Items\"[0].Slot", "4b", 4),
        ("Items[{count:3}].Slot", "4b", 4),
        ("{id:\"minecraft:chest\"}.z", "3", 3),
    ] {
        let line = format!("{block} {path}");
        assert_eq!(block_query(&mut game, &line, shown), Some(result), "{path}");
    }
    assert_eq!(run(&mut game, &format!("{block} Items")).1, Some(1));
    assert_eq!(run(&mut game, &format!("{block} Items[0]")).1, Some(3));
}

#[test]
fn a_scale_multiplies_a_number_and_rounds_it_down() {
    let mut game = flat();
    run(&mut game, "setblock 2 -60 3 minecraft:chest");
    let scaled = |game: &mut Game, scale: &str, shown: &str, result: i32| {
        let (told, got) = run(game, &format!("data get block 2 -60 3 y {scale}"));
        let value = result.to_string();
        let wanted = said(
            "commands.data.block.get",
            &["y", "2", "-60", "3", shown, &value],
        );
        assert_eq!((told, got), (wanted, Some(result)), "{scale}");
    };
    scaled(&mut game, "1", "1.00", -60);
    scaled(&mut game, "0.1", "0.10", -6);
    // Down, not towards zero, and a tie of the decimal form goes up.
    scaled(&mut game, "0.125", "0.13", -8);
    scaled(&mut game, "-0.5", "-0.50", 30);
}

#[test]
fn data_get_says_why_it_cannot_answer() {
    let mut game = flat();
    run(&mut game, "setblock 2 -60 3 minecraft:chest");
    for (line, key, args) in [
        ("block 2 -60 4", "commands.data.block.invalid", &[][..]),
        ("block 2 -61 3", "commands.data.block.invalid", &[]),
        ("block 2 4000 3", "argument.pos.outofworld", &[]),
        ("block 5000 -60 3", "argument.pos.unloaded", &[]),
        (
            "entity @e[type=minecraft:pig,limit=1]",
            "argument.entity.notfound.entity",
            &[],
        ),
        (
            "block 2 -60 3 Items[0]",
            "arguments.nbtpath.nothing_found",
            &["Items[0]"],
        ),
        (
            "block 2 -60 3 no.where",
            "arguments.nbtpath.nothing_found",
            &["no"],
        ),
        (
            "block 2 -60 3 {x:9}",
            "arguments.nbtpath.nothing_found",
            &["{x:9}"],
        ),
        ("block 2 -60 3 id 2", "commands.data.get.invalid", &["id"]),
        // Every `[]` of a path is named by the place of the last.
        (
            "block 2 -60 3 id[].x[]",
            "arguments.nbtpath.nothing_found",
            &["id[].x[]"],
        ),
    ] {
        let (told, result) = run(&mut game, &format!("data get {line}"));
        assert_eq!((told, result), (said(key, args), None), "{line}");
    }
    run(
        &mut game,
        "setblock 2 -60 3 minecraft:chest{Items:[{Slot:0b,id:\"minecraft:stone\"},{Slot:1b,id:\"minecraft:dirt\"}]}",
    );
    let (told, _) = run(&mut game, "data get block 2 -60 3 Items[].id");
    assert_eq!(told, said("commands.data.get.multiple", &[]));
}

#[test]
fn data_get_answers_with_a_creature_and_a_player() {
    let mut game = flat();
    let id = join(&mut game, 7);
    let name = game.players[&id].name.clone();
    run(
        &mut game,
        "summon minecraft:pig 2 -60 3 {CustomName:\"Bob\"}",
    );
    let pig = "data get entity @e[type=minecraft:pig,limit=1]";
    let (told, result) = run(&mut game, pig);
    assert_eq!(result, Some(1));
    assert!(told.starts_with("System chat: Bob has the following entity data: {"));
    assert!(told.contains("Pos: [2.5d, -60.0d, 3.5d]"), "{told}");
    // The entry of its chunk names its kind, the data of the entity does not.
    let (told, _) = run(&mut game, &format!("{pig} id"));
    assert_eq!(told, said("arguments.nbtpath.nothing_found", &["id"]));

    let (told, result) = run(&mut game, &format!("data get entity {name} SelectedItem"));
    assert_eq!(
        told,
        said("arguments.nbtpath.nothing_found", &["SelectedItem"])
    );
    assert_eq!(result, None);
    run(&mut game, &format!("give {name} minecraft:stone 5"));
    let held = format!("data get entity {name} SelectedItem");
    let (told, result) = run(&mut game, &held);
    let shown = "{id: \"minecraft:stone\", count: 5}";
    let wanted = said("commands.data.entity.query", &[&name, shown]);
    assert_eq!((told, result), (wanted, Some(2)));
    let (told, _) = run(&mut game, &format!("data get entity {name} DataVersion"));
    assert_eq!(
        told,
        said("arguments.nbtpath.nothing_found", &["DataVersion"])
    );
    let (told, result) = run(&mut game, &format!("data get entity {name} Health 10"));
    let wanted = said(
        "commands.data.entity.get",
        &["Health", &name, "10.00", "200"],
    );
    assert_eq!((told, result), (wanted, Some(200)));
}

/// What `data get block 2 -60 3 <path>` shows.
fn read(game: &mut Game, path: &str) -> String {
    let (told, _) = run(game, &format!("data get block 2 -60 3 {path}"));
    let start = "System chat: 2, -60, 3 has the following block data: ";
    told.strip_prefix(start).unwrap_or(&told).to_owned()
}

/// `command` of the block at 2 -60 3 succeeds with `result`.
fn modified(game: &mut Game, command: &str, result: i32) {
    let (told, got) = run(game, command);
    let wanted = said("commands.data.block.modified", &["2", "-60", "3"]);
    assert_eq!((told, got), (wanted, Some(result)), "{command}");
}

fn failed(game: &mut Game, command: &str, key: &str, args: &[&str]) {
    let (told, got) = run(game, command);
    assert_eq!((told, got), (said(key, args), None), "{command}");
}

/// A spawner keeps its `SpawnData` as it is written: any shape goes under it.
fn spawner() -> Game {
    let mut game = flat();
    let placed = "setblock 2 -60 3 minecraft:spawner{SpawnData:{entity:{id:\"minecraft:pig\",\
                  l:[1,2,3],s:\"abcdef\",a:[B;1b,2b],m:[{k:1,v:1},{k:2,v:2}]}}}";
    assert_eq!(run(&mut game, placed).1, Some(1));
    game
}

const E: &str = "SpawnData.entity";

fn modify(rest: &str) -> String {
    format!("data modify block 2 -60 3 {E}.{rest}")
}

#[test]
fn data_merge_puts_compounds_together() {
    let mut game = flat();
    run(&mut game, "setblock 2 -60 3 minecraft:chest");
    let merge = "data merge block 2 -60 3 {Items:[{Slot:1b,id:\"minecraft:stone\",count:2}]}";
    modified(&mut game, merge, 1);
    assert_eq!(read(&mut game, "Items[0].count"), "2");
    failed(&mut game, merge, "commands.data.merge.failed", &[]);
    // A list takes the place of the list.
    let other = "data merge block 2 -60 3 {Items:[{Slot:2b,id:\"minecraft:dirt\"}]}";
    modified(&mut game, other, 1);
    assert_eq!(
        read(&mut game, "Items[].Slot"),
        read(&mut game, "Items[0].Slot")
    );
    assert_eq!(read(&mut game, "Items[0].Slot"), "2b");
    // Its place is not a part of what is changed.
    modified(
        &mut game,
        "data merge block 2 -60 3 {x:100,id:\"minecraft:furnace\"}",
        1,
    );
    assert_eq!(read(&mut game, "x"), "2");
    assert_eq!(read(&mut game, "id"), "\"minecraft:chest\"");
    // A stack which this server cannot keep leaves the block as it is.
    let unknown = "data merge block 2 -60 3 {Items:[{Slot:0b,id:\"minecraft:stone\",\
                   components:{\"minecraft:no_such\":1}}]}";
    failed(&mut game, unknown, "commands.setblock.failed", &[]);
    assert_eq!(read(&mut game, "Items[0].Slot"), "2b");
}

#[test]
fn data_remove_takes_out_what_the_path_names() {
    let mut game = spawner();
    let remove = |path: &str| format!("data remove block 2 -60 3 {E}.{path}");
    modified(&mut game, &remove("l[-1]"), 1);
    assert_eq!(read(&mut game, &format!("{E}.l")), "[1, 2]");
    modified(&mut game, &remove("m[{k:2}]"), 1);
    assert_eq!(read(&mut game, &format!("{E}.m")), "[{k: 1, v: 1}]");
    modified(&mut game, &remove("l[]"), 2);
    assert_eq!(read(&mut game, &format!("{E}.l")), "[]");
    modified(&mut game, &remove("a[0]"), 1);
    assert_eq!(read(&mut game, &format!("{E}.a")), "[B; 2b]");
    modified(&mut game, &remove("s"), 1);
    // A pattern which does not fit takes nothing out.
    for gone in ["s", "l[0]", "no.where", "m{k:9}", "made{a:1}"] {
        failed(&mut game, &remove(gone), "commands.data.merge.failed", &[]);
    }
}

#[test]
fn data_modify_sets_and_merges_and_makes_what_is_missing() {
    let mut game = spawner();
    let shown = |game: &mut Game, path: &str| read(game, &format!("{E}.{path}"));
    modified(&mut game, &modify("new.deep set value 5"), 1);
    assert_eq!(shown(&mut game, "new"), "{deep: 5}");
    failed(
        &mut game,
        &modify("new.deep set value 5"),
        "commands.data.merge.failed",
        &[],
    );
    // Each element which differs counts.
    modified(&mut game, &modify("l[] set value 2"), 2);
    assert_eq!(shown(&mut game, "l"), "[2, 2, 2]");
    modified(&mut game, &modify("l[-1] set value 9"), 1);
    assert_eq!(shown(&mut game, "l[2]"), "9");
    modified(&mut game, &modify("m[].v set value 7"), 2);
    modified(&mut game, &modify("m[{k:2}].v set value 8"), 1);
    assert_eq!(shown(&mut game, "m[1].v"), "8");
    modified(&mut game, &modify("m[{k:3}].v set value 8"), 1);
    assert_eq!(shown(&mut game, "m[2]"), "{k: 3, v: 8}");
    // An array takes a number as its own kind, and nothing else.
    modified(&mut game, &modify("a[0] set value 300"), 1);
    assert_eq!(shown(&mut game, "a"), "[B; 44b, 2b]");
    failed(
        &mut game,
        &modify("a[0] set value \"x\""),
        "commands.data.merge.failed",
        &[],
    );
    failed(
        &mut game,
        &modify("a[] set value \"x\""),
        "commands.data.merge.failed",
        &[],
    );
    modified(&mut game, &modify("new merge value {other:1}"), 1);
    assert_eq!(shown(&mut game, "new"), "{deep: 5, other: 1}");
    let merge = modify("m[] merge value {w:1}");
    modified(&mut game, &merge, 3);
    let wrong = &["2b"];
    failed(
        &mut game,
        &modify("new merge value 2b"),
        "commands.data.modify.expected_object",
        wrong,
    );
    failed(
        &mut game,
        &modify("s merge value {}"),
        "commands.data.modify.expected_object",
        &["\"abcdef\""],
    );
}

#[test]
fn data_modify_inserts_at_an_index() {
    let mut game = spawner();
    let list = |game: &mut Game| read(game, &format!("{E}.l"));
    modified(&mut game, &modify("l append value 4"), 1);
    modified(&mut game, &modify("l prepend value 0"), 1);
    assert_eq!(list(&mut game), "[0, 1, 2, 3, 4]");
    modified(&mut game, &modify("l insert 1 value 9"), 1);
    modified(&mut game, &modify("l insert -2 value 8"), 1);
    assert_eq!(list(&mut game), "[0, 9, 1, 2, 3, 8, 4]");
    modified(&mut game, &modify("l insert 7 value 5"), 1);
    modified(&mut game, &modify("l insert -9 value 6"), 1);
    assert_eq!(list(&mut game), "[6, 0, 9, 1, 2, 3, 8, 4, 5]");
    for (index, shown) in [("10", "10"), ("-11", "-1")] {
        let line = modify(&format!("l insert {index} value 1"));
        failed(
            &mut game,
            &line,
            "commands.data.modify.invalid_index",
            &[shown],
        );
    }
    failed(
        &mut game,
        &modify("s append value 1"),
        "commands.data.modify.expected_list",
        &["\"abcdef\""],
    );
    modified(&mut game, &modify("made append value 1"), 1);
    assert_eq!(read(&mut game, &format!("{E}.made")), "[1]");
    failed(
        &mut game,
        &modify("a append value \"x\""),
        "commands.data.merge.failed",
        &[],
    );
}

#[test]
fn data_modify_takes_from_blocks_and_entities() {
    let mut game = spawner();
    let shown = |game: &mut Game, path: &str| read(game, &format!("{E}.{path}"));
    run(
        &mut game,
        "summon minecraft:pig 2 -60 3 {CustomName:\"Bob\"}",
    );
    let pig = "@e[type=minecraft:pig,limit=1]";
    modified(
        &mut game,
        &modify(&format!("name set from entity {pig} CustomName")),
        1,
    );
    assert_eq!(shown(&mut game, "name"), "\"Bob\"");
    let from = format!("copy set from block 2 -60 3 {E}.l");
    modified(&mut game, &modify(&from), 1);
    assert_eq!(shown(&mut game, "copy"), "[1, 2, 3]");
    // All that the path leads to, each in its turn; `set` keeps the last.
    let all = format!("copy append from block 2 -60 3 {E}.l[]");
    modified(&mut game, &modify(&all), 1);
    assert_eq!(shown(&mut game, "copy"), "[1, 2, 3, 1, 2, 3]");
    let last = format!("one set from block 2 -60 3 {E}.l[]");
    modified(&mut game, &modify(&last), 1);
    assert_eq!(shown(&mut game, "one"), "3");
    modified(&mut game, &modify("whole set from block 2 -60 3"), 1);
    assert_eq!(shown(&mut game, "whole.id"), "\"minecraft:mob_spawner\"");
    let nothing = &["no"];
    failed(
        &mut game,
        &modify("x set from block 2 -60 3 no"),
        "arguments.nbtpath.nothing_found",
        nothing,
    );
    failed(
        &mut game,
        &modify("x set from block 2 -60 4"),
        "commands.data.block.invalid",
        &[],
    );
}

#[test]
fn data_modify_takes_text_and_cuts_it() {
    let mut game = spawner();
    let source = format!("from string block 2 -60 3 {E}");
    for (cut, wanted) in [
        ("s", "\"abcdef\""),
        ("s 2", "\"cdef\""),
        ("s -2", "\"ef\""),
        ("s 1 3", "\"bc\""),
        ("s -3 -1", "\"de\""),
        ("s 6", "\"\""),
        ("s 0 6", "\"abcdef\""),
        ("l[0]", "\"1\""),
        ("a[1]", "\"2b\""),
    ] {
        run(&mut game, &format!("data remove block 2 -60 3 {E}.t"));
        let line = modify(&format!("t set string block 2 -60 3 {E}.{cut}"));
        modified(&mut game, &line, 1);
        assert_eq!(read(&mut game, &format!("{E}.t")), wanted, "{cut} {source}");
    }
    for (cut, start, end) in [
        ("7", "7", "6"),
        ("-7", "-1", "6"),
        ("3 2", "3", "2"),
        ("0 7", "0", "7"),
    ] {
        let line = modify(&format!("t set string block 2 -60 3 {E}.s {cut}"));
        failed(
            &mut game,
            &line,
            "commands.data.modify.invalid_substring",
            &[start, end],
        );
    }
    let line = modify(&format!("t set string block 2 -60 3 {E}.l"));
    failed(
        &mut game,
        &line,
        "commands.data.modify.expected_value",
        &["[1,2,3]"],
    );
}

#[test]
fn data_modify_keeps_what_the_file_can_read() {
    let mut game = spawner();
    let deep = "q.".repeat(300) + "b";
    let line = modify(&format!("{deep} set value 1"));
    failed(&mut game, &line, "arguments.nbtpath.too_deep", &[]);
    // `SpawnData`, `entity` and 254 compounds with a number under them.
    let deep = |names: usize| modify(&("q.".repeat(names - 1) + "b set value 1"));
    failed(&mut game, &deep(255), "arguments.nbtpath.too_deep", &[]);
    modified(&mut game, &deep(254), 1);
    // A block whose data this server cannot keep is left as it is.
    run(&mut game, "setblock 2 -60 3 minecraft:chest");
    let item = "data merge block 2 -60 3 {Items:[{Slot:0b,id:\"minecraft:stone\",components:{\"minecraft:no_such\":1}}]}";
    failed(&mut game, item, "commands.setblock.failed", &[]);
}

/// What a block entity without an entry in its chunk answers with.
#[test]
fn a_block_entity_without_an_entry_is_its_kind_and_place() {
    let wanted = compound("{id:\"minecraft:beehive\",x:2,y:-60,z:3}");
    let nest = blazerod_data::Block::BEE_NEST;
    assert_eq!(super::bare(nest, [2, -60, 3]), wanted);
}

fn compound(text: &str) -> Compound {
    match tag(text) {
        Tag::Compound(compound) => compound,
        other => panic!("{other:?}"),
    }
}

/// Right of the block at 2 -60 3, and left of it.
const READER: [i32; 3] = [3, -60, 3];
const LAMP: [i32; 3] = [1, -60, 3];

fn ticks(game: &mut Game, count: u32) {
    for _ in 0..count {
        game.tick();
    }
}

/// What the comparator which reads the block at 2 -60 3 puts out.
fn compared(game: &mut Game) -> i32 {
    ticks(game, 5);
    let entry = game.chunks.synced_block_entity(READER).unwrap();
    match entry.get("OutputSignal") {
        Some(&Tag::Int(signal)) => signal,
        _ => 0,
    }
}

fn lit(game: &Game) -> bool {
    let [x, y, z] = LAMP;
    let state = game.chunks.block_state(x, y, z).expect("loaded");
    state.get(properties::LIT) == Some(true)
}

/// Whether `id` is told of the block entity at 2 -60 3, and the music events it gets.
fn told(game: &mut Game, id: i32) -> (bool, Vec<i32>) {
    ticks(game, 1);
    let mut entity = false;
    let mut music = Vec::new();
    for packet in packets(game, id) {
        match packet {
            Clientbound::BlockEntityData(data) => {
                entity |= [data.position.x, data.position.y, data.position.z] == [2, -60, 3];
            }
            Clientbound::LevelEvent(event) if event.event == 1010 || event.event == 1011 => {
                music.push(event.event);
            }
            _ => {}
        }
    }
    (entity, music)
}

/// Each block entity which shows, sounds or gives a signal beside its data: what `data` changes
/// is seen by comparators and by clients.
#[test]
fn what_data_changes_is_told_to_comparators_and_clients() {
    let stone = "{Items:[{Slot:0b,id:\"minecraft:stone\",count:64}]}";
    // The block, the change, what the comparator puts out before and after, and whether
    // clients are sent its data.
    for (block, change, before, after, shown) in [
        ("chest", stone, 0, 1, false),
        ("furnace", stone, 0, 5, false),
        ("hopper", stone, 0, 3, false),
        ("dropper", stone, 0, 2, false),
        (
            "decorated_pot",
            "{item:{id:\"minecraft:stone\",count:64}}",
            0,
            15,
            true,
        ),
        (
            "chiseled_bookshelf",
            "{last_interacted_slot:2}",
            0,
            3,
            false,
        ),
        (
            "campfire",
            "{Items:[{Slot:0b,id:\"minecraft:beef\"}]}",
            0,
            0,
            true,
        ),
        (
            "oak_sign",
            "{front_text:{messages:[\"a\",\"\",\"\",\"\"]}}",
            0,
            0,
            true,
        ),
        ("beacon", "{primary_effect:\"minecraft:haste\"}", 0, 0, true),
        // No client is sent anything of a hive.
        (
            "beehive",
            "{bees:[{entity_data:{id:\"minecraft:bee\"},ticks_in_hive:1,min_ticks_in_hive:600}]}",
            0,
            0,
            false,
        ),
        (
            "spawner",
            "{SpawnData:{entity:{id:\"minecraft:pig\"}}}",
            0,
            0,
            true,
        ),
    ] {
        let (mut game, id) = world(GameType::Creative, &[]);
        run(&mut game, &format!("setblock 2 -60 3 minecraft:{block}"));
        run(
            &mut game,
            "setblock 3 -60 3 minecraft:comparator[facing=west]",
        );
        assert_eq!(compared(&mut game), before, "{block}");
        packets(&mut game, id);
        modified(&mut game, &format!("data merge block 2 -60 3 {change}"), 1);
        assert_eq!(told(&mut game, id).0, shown, "{block}");
        assert_eq!(compared(&mut game), after, "{block}");
    }
}

#[test]
fn a_song_stops_when_data_takes_its_disc() {
    let disc = "RecordItem:{id:\"minecraft:music_disc_13\",count:1}";
    let playing = || {
        let (mut game, id) = world(GameType::Creative, &[]);
        let placed =
            format!("setblock 2 -60 3 minecraft:jukebox{{{disc},ticks_since_song_started:0L}}");
        // The comparator first: what data brings is told to it.
        run(
            &mut game,
            "setblock 3 -60 3 minecraft:comparator[facing=west]",
        );
        run(&mut game, &placed);
        run(&mut game, "setblock 1 -60 3 minecraft:redstone_lamp");
        // A song set by data is told to no neighbour: a block beside the lamp has it look.
        run(&mut game, "setblock 1 -60 2 minecraft:stone");
        ticks(&mut game, 8);
        assert!(lit(&game));
        assert_eq!(compared(&mut game), 1);
        packets(&mut game, id);
        (game, id)
    };
    for (change, after) in [
        ("remove block 2 -60 3 RecordItem", 0),
        (
            "merge block 2 -60 3 {RecordItem:{id:\"minecraft:music_disc_cat\",count:1},\
             ticks_since_song_started:999999L}",
            2,
        ),
    ] {
        let (mut game, id) = playing();
        modified(&mut game, &format!("data {change}"), 1);
        assert_eq!(told(&mut game, id).1, [1011], "{change}");
        ticks(&mut game, 8);
        assert!(!lit(&game), "{change}");
        assert_eq!(compared(&mut game), after, "{change}");
    }
    // The song of the disc which stays goes on, whether its progress is said or not.
    let (mut game, id) = playing();
    modified(
        &mut game,
        "data remove block 2 -60 3 ticks_since_song_started",
        1,
    );
    assert_eq!(told(&mut game, id).1, Vec::<i32>::new());
    assert!(read(&mut game, "ticks_since_song_started") != "0L");
    ticks(&mut game, 8);
    assert!(lit(&game));
    modified(
        &mut game,
        "data merge block 2 -60 3 {ticks_since_song_started:100L}",
        1,
    );
    assert_eq!(told(&mut game, id).1, Vec::<i32>::new());
    assert!(read(&mut game, "ticks_since_song_started").starts_with("10"));
}

#[test]
fn a_beacon_keeps_its_levels_through_a_change() {
    let mut game = flat();
    for x in 1..=3 {
        for z in 2..=4 {
            run(
                &mut game,
                &format!("setblock {x} -61 {z} minecraft:iron_block"),
            );
        }
    }
    run(&mut game, "setblock 2 -60 3 minecraft:beacon");
    ticks(&mut game, 100);
    assert_eq!(read(&mut game, "Levels"), "1");
    modified(
        &mut game,
        "data merge block 2 -60 3 {CustomName:\"Lamp\"}",
        1,
    );
    assert_eq!(read(&mut game, "Levels"), "1");
    // Nor are they taken from the data.
    modified(&mut game, "data merge block 2 -60 3 {Levels:4}", 1);
    assert_eq!(read(&mut game, "Levels"), "1");
}

#[test]
fn a_merge_goes_into_the_compounds() {
    let mut game = spawner();
    let merge = "data merge block 2 -60 3 {SpawnData:{entity:{s:\"z\"}}}";
    modified(&mut game, merge, 1);
    assert_eq!(read(&mut game, &format!("{E}.s")), "\"z\"");
    assert_eq!(read(&mut game, &format!("{E}.l")), "[1, 2, 3]");
}

#[test]
fn operators_are_told_of_a_change() {
    let (mut game, id) = world(GameType::Creative, &[]);
    game.set_command_rules(CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
    run(&mut game, "setblock 2 -60 3 minecraft:chest");
    packets(&mut game, id);
    run(&mut game, "data merge block 2 -60 3 {CustomName:\"A\"}");
    game.tick();
    let told = packets(&mut game, id)
        .into_iter()
        .any(|packet| match packet {
            Clientbound::SystemChat(chat) => {
                let bytes = chat.content.0;
                bytes.windows(15).any(|at| at == b"chat.type.admin")
            }
            _ => false,
        });
    assert!(told);
}

/// What `data get storage <id>` shows.
fn stored(game: &mut Game, id: &str) -> String {
    let (told, _) = run(game, &format!("data get storage {id}"));
    let full = if id.contains(':') {
        id.to_owned()
    } else {
        format!("minecraft:{id}")
    };
    let start = said("commands.data.storage.query", &[&full, ""]);
    told.strip_prefix(&start).unwrap_or(&told).to_owned()
}

fn stored_change(game: &mut Game, command: &str, id: &str, result: i32) {
    let (told, got) = run(game, command);
    let wanted = said("commands.data.storage.modified", &[id]);
    assert_eq!((told, got), (wanted, Some(result)), "{command}");
}

fn offered(game: &Game) -> Vec<String> {
    game.offered(crate::command::Offer::Storage)
}

#[test]
fn the_storage_keeps_what_is_put_under_an_id() {
    let mut game = flat();
    // Every id has data, empty from the start.
    assert_eq!(stored(&mut game, "a"), "{}");
    assert_eq!(offered(&game), Vec::<String>::new());
    let merge = "data merge storage a {n:1,l:[]}";
    stored_change(&mut game, merge, "minecraft:a", 1);
    failed(&mut game, merge, "commands.data.merge.failed", &[]);
    assert_eq!(stored(&mut game, "a"), stored(&mut game, "minecraft:a"));
    let append = "data modify storage a l append value 4";
    stored_change(&mut game, append, "minecraft:a", 1);
    let copy = "data modify storage my:b/c copy set from storage a l";
    stored_change(&mut game, copy, "my:b/c", 1);
    assert_eq!(stored(&mut game, "my:b/c"), "{copy: [4]}");
    let text = "data modify storage my:b/c text set string storage a n";
    stored_change(&mut game, text, "my:b/c", 1);
    assert_eq!(stored(&mut game, "my:b/c"), "{copy: [4], text: \"1\"}");
    let (told, result) = run(&mut game, "data get storage a n 2.5");
    let wanted = said(
        "commands.data.storage.get",
        &["n", "minecraft:a", "2.50", "2"],
    );
    assert_eq!((told, result), (wanted, Some(2)));
    assert_eq!(offered(&game), ["minecraft:a", "my:b/c"]);
    // A block takes from it and gives to it.
    run(
        &mut game,
        "setblock 2 -60 3 minecraft:chest{CustomName:\"C\"}",
    );
    let from = "data modify storage a name set from block 2 -60 3 CustomName";
    stored_change(&mut game, from, "minecraft:a", 1);
    let other = "data modify storage a name set value \"D\"";
    stored_change(&mut game, other, "minecraft:a", 1);
    let to = "data modify block 2 -60 3 CustomName set from storage a name";
    modified(&mut game, to, 1);
    // Emptied, an id is offered no more.
    for path in ["copy", "text"] {
        let remove = format!("data remove storage my:b/c {path}");
        stored_change(&mut game, &remove, "my:b/c", 1);
    }
    assert_eq!(offered(&game), ["minecraft:a"]);
    // A change refused for its depth leaves the id as it was.
    let before = stored(&mut game, "a");
    let deep = "q.".repeat(256) + "b";
    let line = format!("data modify storage a {deep} set value 1");
    failed(&mut game, &line, "arguments.nbtpath.too_deep", &[]);
    assert_eq!(stored(&mut game, "a"), before);
}

#[test]
fn the_storage_is_saved_by_namespace_and_only_once_changed() {
    let mut game = flat();
    assert!(game.take_command_storage().is_empty());
    run(&mut game, "data merge storage my:a {x:1}");
    run(&mut game, "data merge storage b {y:2}");
    let taken = game.take_command_storage();
    let names: Vec<&str> = taken.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["minecraft", "my"]);
    assert!(game.take_command_storage().is_empty());
    let mut other = flat();
    for (namespace, data) in &taken {
        assert!(other.load_command_storage(namespace, data), "{namespace}");
    }
    // What is read is no change.
    assert!(other.take_command_storage().is_empty());
    assert_eq!(stored(&mut other, "my:a"), "{x: 1}");
    assert_eq!(stored(&mut other, "b"), "{y: 2}");
    for wrong in [
        Tag::Int(1),
        tag("{}"),
        tag("{contents:1}"),
        tag("{contents:{a:1}}"),
    ] {
        assert!(!other.load_command_storage("my", &wrong), "{wrong:?}");
    }
    assert_eq!(stored(&mut other, "my:a"), "{x: 1}");
}

/// A float out of the range of an array stops at its end, a whole number wraps; and what ends
/// inside an array is named for what it is.
#[test]
fn an_array_takes_numbers_as_vanilla_casts_them() {
    let mut game = flat();
    run(
        &mut game,
        "data merge storage a {b:[B;0b],i:[I;0],l:[L;0L]}",
    );
    for (line, shown) in [
        ("b[0] set value 200.0f", "[B; 127b]"),
        ("b[0] set value -1e30d", "[B; -128b]"),
        ("b[0] set value 300", "[B; 44b]"),
        ("b[0] set value -0.5d", "[B; -1b]"),
        ("i[0] set value 1e30d", "[I; 2147483647]"),
        ("i[0] set value 4294967297L", "[I; 1]"),
        ("l[0] set value -1e30f", "[L; -9223372036854775808L]"),
    ] {
        run(&mut game, &format!("data modify storage a {line}"));
        let path = &line[..1];
        let (told, _) = run(&mut game, &format!("data get storage a {path}"));
        assert!(told.ends_with(shown), "{line}: {told}");
    }
    let line = "data modify storage a b[0] append value 1";
    failed(
        &mut game,
        line,
        "commands.data.modify.expected_list",
        &["-1b"],
    );
    let line = "data modify storage a b[0] merge value {}";
    failed(
        &mut game,
        line,
        "commands.data.modify.expected_object",
        &["-1b"],
    );
}

#[test]
fn the_bees_and_the_flower_of_a_hive_are_merged_and_removed() {
    let mut game = flat();
    run(&mut game, "setblock 2 -60 3 minecraft:bee_nest");
    let bee = "{entity_data:{id:\"minecraft:bee\"},ticks_in_hive:1,min_ticks_in_hive:600}";
    let merge = format!("data merge block 2 -60 3 {{bees:[{bee}],flower_pos:[I;1,2,3]}}");
    modified(&mut game, &merge, 1);
    assert_eq!(read(&mut game, "bees[0].ticks_in_hive"), "1");
    assert_eq!(read(&mut game, "flower_pos"), "[I; 1, 2, 3]");
    modified(&mut game, "data remove block 2 -60 3 bees[0]", 1);
    assert_eq!(read(&mut game, "bees"), "[]");
    modified(&mut game, "data remove block 2 -60 3 flower_pos", 1);
    assert!(
        !run(&mut game, "data get block 2 -60 3")
            .0
            .contains("flower_pos")
    );
}

#[test]
fn a_change_which_changes_nothing_or_goes_too_deep_is_refused() {
    let mut game = flat();
    let set = "data modify storage a o merge value {k:1}";
    stored_change(&mut game, set, "minecraft:a", 1);
    failed(&mut game, set, "commands.data.merge.failed", &[]);
    // A value of 200 levels at the end of a path of 100: neither is too deep alone.
    let value = "{a:".repeat(199) + "{}" + &"}".repeat(199);
    let path = "q.".repeat(99) + "b";
    let line = format!("data modify storage a {path} set value {value}");
    failed(&mut game, &line, "arguments.nbtpath.too_deep", &[]);
    // A path of thousands of names makes nothing, which would take a call for each to drop.
    let path = "q.".repeat(12_000) + "b";
    let line = format!("data modify storage a {path} set value 1");
    failed(&mut game, &line, "arguments.nbtpath.too_deep", &[]);
    assert_eq!(stored(&mut game, "a"), "{o: {k: 1}}");
}

const PIG: &str = "@e[type=minecraft:pig,limit=1]";

/// The answer to `data get entity <pig> <path>`, without what is before the data.
fn of_pig(game: &mut Game, path: &str) -> String {
    let (told, _) = run(game, &format!("data get entity {PIG} {path}"));
    let start = said("commands.data.entity.query", &["Bob", ""]);
    told.strip_prefix(&start).unwrap_or(&told).to_owned()
}

fn pig_change(game: &mut Game, command: &str, result: i32) {
    let (told, got) = run(game, command);
    let wanted = said("commands.data.entity.modified", &["Bob"]);
    assert_eq!((told, got), (wanted, Some(result)), "{command}");
}

/// A world with the pig Bob, which does not move by itself, and a player who sees it.
fn with_pig() -> (Game, i32) {
    let (mut game, id) = world(GameType::Creative, &[]);
    run(
        &mut game,
        "summon minecraft:pig 2 -60 3 {NoAI:1b,CustomName:\"Bob\"}",
    );
    ticks(&mut game, 2);
    packets(&mut game, id);
    (game, id)
}

fn entity_id(game: &Game) -> i32 {
    let mut found = game.entities.store.entities();
    found.next().expect("the pig").id()
}

#[test]
fn data_changes_an_entity_which_is_then_seen_anew() {
    let (mut game, viewer) = with_pig();
    let pig = entity_id(&game);
    let uuid = of_pig(&mut game, "UUID");
    let merge = format!("data merge entity {PIG} {{Health:3.5f,Age:-100,NoGravity:1b}}");
    pig_change(&mut game, &merge, 1);
    assert_eq!(of_pig(&mut game, "Health"), "3.5f");
    assert_eq!(of_pig(&mut game, "NoGravity"), "1b");
    assert_eq!(of_pig(&mut game, "UUID"), uuid);
    assert_eq!(entity_id(&game), pig);
    failed(&mut game, &merge, "commands.data.merge.failed", &[]);
    // Those who saw it are told it is gone, then of it again.
    let seen: Vec<&str> = packets(&mut game, viewer)
        .iter()
        .filter_map(|packet| match packet {
            Clientbound::RemoveEntities(_) => Some("gone"),
            Clientbound::AddEntity(added) if added.entity_id.0 == pig => Some("added"),
            _ => None,
        })
        .collect();
    assert_eq!(seen, ["gone", "added"]);
    let remove = format!("data remove entity {PIG} NoGravity");
    pig_change(&mut game, &remove, 1);
    // Vanilla writes it only when set.
    let gone = said("arguments.nbtpath.nothing_found", &["NoGravity"]);
    assert_eq!(of_pig(&mut game, "NoGravity"), gone);
}

#[test]
fn neither_the_kind_nor_the_uuid_of_an_entity_can_be_written() {
    let (mut game, _) = with_pig();
    let uuid = of_pig(&mut game, "UUID");
    let merge = format!("data merge entity {PIG} {{id:\"minecraft:cow\",UUID:[I;1,2,3,4]}}");
    // The command has something to change, and vanilla says it did.
    pig_change(&mut game, &merge, 1);
    assert_eq!(of_pig(&mut game, "UUID"), uuid);
}

#[test]
fn an_entity_moved_by_its_data_is_where_the_data_says() {
    let (mut game, _) = with_pig();
    let there = format!("data modify entity {PIG} Pos set value [40.5d,-60.0d,3.5d]");
    pig_change(&mut game, &there, 1);
    assert_eq!(of_pig(&mut game, "Pos[0]"), "40.5d");
    // The index has it in its new section, which is what the file of the chunk is made of.
    let store = &game.entities.store;
    assert_eq!(store.in_chunk([2, 0]).len(), 1);
    assert!(store.in_chunk([0, 0]).is_empty());
    let moved = "data get entity @e[x=38,y=-62,z=1,dx=5,dy=5,dz=5,type=pig,limit=1] Pos[0]";
    let (told, result) = run(&mut game, moved);
    assert_eq!(result, Some(40), "{told}");
    let left = "data get entity @e[x=0,y=-62,z=1,dx=5,dy=5,dz=5,type=pig,limit=1] Pos[0]";
    failed(&mut game, left, "argument.entity.notfound.entity", &[]);
    ticks(&mut game, 3);
    assert_eq!(of_pig(&mut game, "Pos[0]"), "40.5d");
}

#[test]
fn the_data_of_a_player_is_read_only() {
    let mut game = flat();
    let id = join(&mut game, 7);
    let name = game.players[&id].name.clone();
    let health = format!("data merge entity {name} {{Health:1.0f}}");
    failed(&mut game, &health, "commands.data.entity.invalid", &[]);
    let (told, _) = run(&mut game, &format!("data get entity {name} Health"));
    assert!(told.ends_with("20.0f"), "{told}");
    // What changes nothing is said to before that.
    let same = format!("data merge entity {name} {{Health:20.0f}}");
    failed(&mut game, &same, "commands.data.merge.failed", &[]);
}

#[test]
fn data_takes_from_an_entity_into_another() {
    let (mut game, _) = with_pig();
    run(&mut game, "data merge storage a {n:\"Max\"}");
    let line = format!("data modify entity {PIG} CustomName set from storage a n");
    let (told, result) = run(&mut game, &line);
    let wanted = said("commands.data.entity.modified", &["Max"]);
    assert_eq!((told, result), (wanted, Some(1)));
}

#[test]
fn a_pattern_asks_for_all_it_says() {
    let mut game = flat();
    run(
        &mut game,
        "data merge storage a {l:[1,2],e:[],i:[I;7],o:{k:1}}",
    );
    let get = |game: &mut Game, path: &str| run(game, &format!("data get storage a {path}")).1;
    for (path, result) in [
        ("{l:[2,1]}.o.k", Some(1)),
        // One element of the list may answer for two, but the list is no shorter.
        ("{l:[1,1]}.o.k", Some(1)),
        ("{l:[1,1,1]}.o.k", None),
        ("{l:[3]}.o.k", None),
        // An empty list asks for an empty one.
        ("{e:[]}.o.k", Some(1)),
        ("{l:[]}.o.k", None),
        ("o{k:1}.k", Some(1)),
        ("o{k:2}.k", None),
        ("i[]", Some(7)),
    ] {
        assert_eq!(get(&mut game, path), result, "{path}");
    }
}

#[test]
fn a_player_is_read_as_they_are_without_what_the_mouse_holds() {
    let (mut game, id) = world(GameType::Creative, &[]);
    let name = game.players[&id].name.clone();
    let stone = tag("{id:\"minecraft:stone\",count:3}");
    let crate::inventory::Slot::Stack(stack) = crate::inventory::read_slot(&stone) else {
        panic!("a stack");
    };
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().cursor = Some(stack);
    playing.body.velocity = [0.5, 0.0, 0.0];
    let (told, _) = run(&mut game, &format!("data get entity {name} Motion"));
    assert!(told.ends_with("[0.5d, 0.0d, 0.0d]"), "{told}");
    let (told, _) = run(&mut game, &format!("data get entity {name}"));
    assert!(!told.contains("minecraft:stone"), "{told}");
    // Nothing of it is moved by having been read.
    let playing = game.players.get_mut(&id).unwrap();
    assert!(playing.player.inventory_mut().cursor.is_some());
}

#[test]
fn what_a_furnace_holds_is_read_as_it_burns() {
    let mut game = flat();
    run(
        &mut game,
        "setblock 2 -60 3 minecraft:furnace{Items:[{Slot:0b,id:\"minecraft:beef\"},\
         {Slot:1b,id:\"minecraft:coal\"}],cooking_total_time:200s}",
    );
    ticks(&mut game, 20);
    let (told, result) = run(&mut game, "data get block 2 -60 3 cooking_time_spent");
    assert!(result.is_some_and(|spent| spent >= 10), "{told}");
}

#[test]
fn operators_are_not_told_of_a_read() {
    let (mut game, id) = world(GameType::Creative, &[]);
    game.set_command_rules(CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
    packets(&mut game, id);
    run(&mut game, "data get storage a");
    game.tick();
    let told = packets(&mut game, id)
        .into_iter()
        .any(|packet| match packet {
            Clientbound::SystemChat(chat) => {
                let bytes = chat.content.0;
                bytes.windows(15).any(|at| at == b"chat.type.admin")
            }
            _ => false,
        });
    assert!(!told);
}

#[test]
fn a_frame_changed_by_data_tells_its_comparators_anew() {
    let mut game = flat();
    run(&mut game, "setblock 2 -60 3 minecraft:stone");
    // The frame hangs on the east face of the stone, the comparator reads through it from west.
    run(
        &mut game,
        "summon minecraft:item_frame 3 -60 3 {Facing:5b,Item:{id:\"minecraft:stone\",count:1}}",
    );
    run(&mut game, "setblock 1 -61 3 minecraft:stone");
    run(
        &mut game,
        "setblock 1 -60 3 minecraft:comparator[facing=east]",
    );
    // A block beside it has the comparator look.
    run(&mut game, "setblock 1 -60 2 minecraft:stone");
    let out = |game: &mut Game| {
        ticks(game, 5);
        let entry = game.chunks.synced_block_entity([1, -60, 3]).unwrap();
        entry.get("OutputSignal").cloned()
    };
    assert_eq!(out(&mut game), Some(Tag::Int(1)));
    let frame = "@e[type=item_frame,limit=1]";
    run(
        &mut game,
        &format!("data merge entity {frame} {{ItemRotation:3b}}"),
    );
    assert_eq!(out(&mut game), Some(Tag::Int(4)));
    run(&mut game, &format!("data remove entity {frame} Item"));
    assert_eq!(out(&mut game), Some(Tag::Int(0)));
}

#[test]
fn a_creature_in_a_boat_is_put_back_in_its_seat() {
    let (mut game, viewer) = world(GameType::Creative, &[]);
    run(&mut game, "summon minecraft:oak_boat 2 -60 3");
    run(
        &mut game,
        "summon minecraft:pig 2 -60 3 {CustomName:\"Bob\"}",
    );
    let mut found = game.entities.store.entities();
    let boat = found.next().expect("the boat").id();
    let pig = found.next().expect("the pig").id();
    drop(found);
    let held = game.entities.store.get_mut::<crate::boat::Boat>(boat);
    held.expect("a boat").riders.push(pig);
    ticks(&mut game, 2);
    packets(&mut game, viewer);
    run(
        &mut game,
        &format!("data merge entity {PIG} {{Health:3.0f}}"),
    );
    let seated = packets(&mut game, viewer).into_iter().any(|packet| {
        matches!(packet, Clientbound::SetPassengers(passengers)
            if passengers.vehicle.0 == boat && passengers.passengers.0.iter().any(|p| p.0 == pig))
    });
    assert!(seated);
    // The boat keeps who sits in it when it is read anew.
    run(
        &mut game,
        "data merge entity @e[type=oak_boat,limit=1] {Invulnerable:1b}",
    );
    let held = game.entities.store.get::<crate::boat::Boat>(boat);
    assert_eq!(held.expect("a boat").riders, [pig]);
}

#[test]
fn a_projectile_read_anew_is_still_of_who_shot_it() {
    let (mut game, id) = world(GameType::Creative, &[]);
    run(&mut game, "summon minecraft:arrow 2 -55 3 {NoGravity:1b}");
    let arrow = entity_id(&game);
    let held = game.entities.store.get_mut::<crate::arrow::Arrow>(arrow);
    held.expect("an arrow").owner_id = id;
    let change = "data merge entity @e[type=arrow,limit=1] {PierceLevel:2b}";
    let (told, result) = run(&mut game, change);
    assert_eq!(result, Some(1), "{told}");
    let held = game.entities.store.get::<crate::arrow::Arrow>(arrow);
    assert_eq!(held.expect("an arrow").owner_id, id);
}

#[test]
fn who_looks_into_a_chest_boat_sees_what_data_puts_in_it() {
    let (mut game, id) = world(GameType::Creative, &[]);
    let [x, y, z] = game.players[&id].player.position;
    run(
        &mut game,
        &format!("summon minecraft:oak_chest_boat {x} {y} {}", z + 2.0),
    );
    let boat = entity_id(&game);
    game.open_cargo(id, boat);
    let shown = |game: &Game| game.players[&id].player.inventory().menu()[0].count;
    assert_eq!(shown(&game), 0);
    let change = "data merge entity @e[type=oak_chest_boat,limit=1] \
                  {Items:[{Slot:0b,id:\"minecraft:stone\",count:5}]}";
    let (told, result) = run(&mut game, change);
    assert_eq!(result, Some(1), "{told}");
    assert_eq!(shown(&game), 5);
}
