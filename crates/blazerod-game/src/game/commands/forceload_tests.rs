use blazerod_nbt::Tag;
use blazerod_text::english_message;

use crate::game::Game;
use crate::game::movement::tests::world;
use blazerod_world::save::GameType;

fn run(game: &mut Game, line: &str) -> (String, Option<i32>) {
    let output = game.run_console(line, true);
    (output.lines.join("\n"), output.result)
}

fn said(key: &str, args: &[&str]) -> String {
    format!("System chat: {}", english_message(key, args))
}

const OVERWORLD: &str = "minecraft:overworld";
const NETHER: &str = "minecraft:the_nether";

#[test]
fn chunks_are_forced_listed_and_released_in_their_dimension() {
    let (mut game, _) = world(GameType::Creative, &[]);
    assert!(game.open_dimension(NETHER));
    // Both ways round, and north-west of the origin.
    let (told, result) = run(&mut game, "forceload add 15 -1 -16 16");
    assert_eq!(result, Some(6), "{told}");
    let wanted = said(
        "commands.forceload.added.multiple",
        &["6", OVERWORLD, "[-1, -1]", "[0, 1]"],
    );
    assert_eq!(told, wanted);
    assert_eq!(run(&mut game, "forceload add 0 0").1, None);
    let (told, _) = run(&mut game, "forceload query");
    // By the packed position: `z` first, and `x` without its sign.
    let list = "[0, -1], [-1, -1], [0, 0], [-1, 0], [0, 1], [-1, 1]";
    let wanted = said("commands.forceload.list.multiple", &["6", OVERWORLD, list]);
    assert_eq!(told, wanted);
    let (told, result) = run(&mut game, "forceload query -1 31");
    assert_eq!(result, Some(1), "{told}");
    assert_eq!(run(&mut game, "forceload query 16 0").1, None);

    // The nether has its own.
    let (told, _) = run(&mut game, "execute in the_nether run forceload query");
    assert_eq!(told, said("commands.forceload.added.none", &[NETHER]));
    let (told, _) = run(&mut game, "execute in the_nether run forceload add 100 100");
    let wanted = said("commands.forceload.added.single", &["[6, 6]", NETHER]);
    assert_eq!(told, wanted);

    let (told, _) = run(&mut game, "forceload remove 0 0");
    let wanted = said("commands.forceload.removed.single", &["[0, 0]", OVERWORLD]);
    assert_eq!(told, wanted);
    assert_eq!(run(&mut game, "forceload remove 0 0").1, None);
    assert_eq!(run(&mut game, "forceload remove all").1, Some(0));
    assert_eq!(run(&mut game, "forceload query").1, Some(0));
    let (_, kept) = run(&mut game, "execute in the_nether run forceload query");
    assert_eq!(kept, Some(1));
}

#[test]
fn a_command_forces_256_chunks_of_the_world_at_most() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let (told, result) = run(&mut game, "forceload add 0 0 255 255");
    assert_eq!(result, Some(256), "{told}");
    let (told, _) = run(&mut game, "forceload add 0 0 256 255");
    let wanted = said("commands.forceload.toobig", &["256", "272"]);
    assert_eq!(told, wanted);
    let out = said("argument.pos.outofworld", &[]);
    for line in [
        "forceload add 30000000 0",
        "forceload add 0 30000000",
        "forceload add -30000001 0",
        "forceload add 0 -30000001",
    ] {
        assert_eq!(run(&mut game, line).0, out, "{line}");
    }
    for line in ["forceload add 29999999 -30000000", "forceload add ~1000 ~"] {
        assert_eq!(run(&mut game, line).1, Some(1), "{line}");
    }
}

#[test]
fn forced_chunks_are_saved_as_vanilla_saves_them_and_read_back() {
    let (mut game, _) = world(GameType::Creative, &[]);
    assert!(game.take_chunk_tickets().is_none());
    run(&mut game, "forceload add -20 40");
    let data = game.take_chunk_tickets().expect("something to save");
    // Nothing changed since.
    assert!(game.take_chunk_tickets().is_none());
    let Tag::Compound(compound) = &data else {
        panic!("{data:?}");
    };
    let Some(Tag::List(list)) = compound.get("tickets") else {
        panic!("{data:?}");
    };
    let [Tag::Compound(entry)] = &list[..] else {
        panic!("{list:?}");
    };
    assert_eq!(entry.get("chunk_pos"), Some(&Tag::IntArray(vec![-2, 2])));
    assert_eq!(
        entry.get("type"),
        Some(&Tag::String("minecraft:forced".into()))
    );
    assert_eq!(entry.get("level"), Some(&Tag::Int(31)));
    assert_eq!(entry.get("ticks_left"), None);

    let (mut other, _) = world(GameType::Creative, &[]);
    assert!(other.load_chunk_tickets(&data));
    assert_eq!(run(&mut other, "forceload query -20 40").1, Some(1));
    // What was read is not to be written again.
    assert!(other.take_chunk_tickets().is_none());
    // Removal is saved too: as no ticket at all.
    run(&mut other, "forceload remove -20 40");
    let data = other.take_chunk_tickets().expect("something to save");
    let (mut third, _) = world(GameType::Creative, &[]);
    assert!(third.load_chunk_tickets(&data));
    assert_eq!(run(&mut third, "forceload query").1, Some(0));
}
