use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use super::*;
use crate::game::commands::CommandRules;
use crate::game::movement::tests::world;
use crate::inventory::Slot;
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61.
const Y: i32 = -60;

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

fn said(key: &str, args: &[&str]) -> Vec<String> {
    vec![format!("System chat: {}", english_message(key, args))]
}

fn cloned(count: i32) -> Vec<String> {
    said("commands.clone.success", &[&count.to_string()])
}

fn flat() -> Game {
    world(GameType::Creative, &[]).0
}

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).unwrap()
}

fn name(game: &Game, at: [i32; 3]) -> &'static str {
    state(game, at).block().name()
}

fn lines(game: &mut Game, lines: &[&str]) {
    for line in lines {
        let told = run(game, line);
        assert_eq!(told.len(), 1, "{line}: {told:?}");
    }
}

/// How many items of each slot the chest at `at` holds.
fn chest(game: &mut Game, at: [i32; 3]) -> Vec<(usize, i32)> {
    let slots = game.chunks.container(at).expect("a container");
    let stacks = slots
        .iter()
        .enumerate()
        .filter_map(|(at, slot)| match slot {
            Slot::Stack(stack) => Some((at, stack.count)),
            _ => None,
        });
    stacks.collect()
}

fn filled_chest(game: &mut Game, at: [i32; 3]) {
    game.chunks
        .change_block(at, Block::CHEST.default_state(), UPDATE_ALL);
    let mut slots = vec![Slot::Empty; 27];
    let diamond = Item::from_name("minecraft:diamond").unwrap();
    slots[4] = Slot::Stack(crate::crafting::stack(diamond, 2, None));
    assert!(game.chunks.set_container(at, &slots));
}

#[test]
fn a_box_is_copied_whatever_the_order_of_its_corners() {
    let mut game = flat();
    lines(
        &mut game,
        &[
            "setblock 2 -60 2 stone",
            "setblock 2 -59 2 torch",
            "setblock 3 -60 3 oak_log[axis=x]",
        ],
    );
    // North-west of the source: offsets are negative.
    assert_eq!(run(&mut game, "clone 3 -59 3 2 -60 2 -6 -60 -7"), cloned(8));
    assert_eq!(name(&game, [-6, Y, -7]), "minecraft:stone");
    assert_eq!(name(&game, [-6, Y + 1, -7]), "minecraft:torch");
    assert_eq!(
        state(&game, [-5, Y, -6]),
        state(&game, [3, Y, 3]),
        "with its properties"
    );
    assert!(state(&game, [-5, Y, -7]).air());
    assert_eq!(name(&game, [2, Y + 1, 2]), "minecraft:torch");
    assert_eq!(game.items().len(), 0);
}

#[test]
fn masked_leaves_air_out_and_filtered_takes_what_it_names() {
    for (how, kept, log) in [
        ("", "minecraft:air", "minecraft:oak_log"),
        (" masked", "minecraft:glass", "minecraft:oak_log"),
        (" filtered #logs", "minecraft:glass", "minecraft:oak_log"),
        (" filtered stone", "minecraft:glass", "minecraft:air"),
    ] {
        let mut game = flat();
        lines(
            &mut game,
            &["setblock 2 -60 2 oak_log", "setblock 9 -60 2 glass"],
        );
        // The second block of the source is air.
        let told = run(&mut game, &format!("clone 2 -60 2 3 -60 2 8 -60 2{how}"));
        assert_eq!(name(&game, [9, Y, 2]), kept, "{how}");
        let there = name(&game, [8, Y, 2]);
        assert_eq!(there, log, "{how}: {told:?}");
    }
    let mut game = flat();
    assert_eq!(
        run(&mut game, "clone 2 -60 2 3 -60 2 8 -60 2 masked"),
        said("commands.clone.failed", &[])
    );
}

#[test]
fn boxes_which_share_a_block_are_only_copied_by_force_or_move() {
    let mut game = flat();
    lines(&mut game, &["setblock 2 -60 2 stone"]);
    for how in ["", " replace", " masked normal"] {
        assert_eq!(
            run(&mut game, &format!("clone 2 -60 2 4 -60 2 4 -60 2{how}")),
            said("commands.clone.overlap", &[]),
            "{how}"
        );
    }
    // Beside each other, on either side.
    for x in [5, -1] {
        let line = format!("clone 2 -60 2 4 -60 2 {x} -60 2");
        assert_eq!(run(&mut game, &line), cloned(3), "{x}");
    }
    let line = "clone 2 -60 2 4 -60 2 3 -60 2 replace force";
    assert_eq!(run(&mut game, line), cloned(3));
    let row: Vec<_> = (2..=5).map(|x| name(&game, [x, Y, 2])).collect();
    assert_eq!(
        row,
        [
            "minecraft:stone",
            "minecraft:stone",
            "minecraft:air",
            "minecraft:air"
        ]
    );
    // Moved onto itself: what leaves is gone, what arrives is whole.
    lines(&mut game, &["setblock 2 -60 6 stone"]);
    let line = "clone 2 -60 6 3 -60 6 3 -60 6 replace move";
    assert_eq!(run(&mut game, line), cloned(2));
    assert!(state(&game, [2, Y, 6]).air());
    assert_eq!(name(&game, [3, Y, 6]), "minecraft:stone");
}

#[test]
fn a_moved_box_drops_nothing_and_takes_what_it_holds() {
    let mut game = flat();
    lines(
        &mut game,
        &["setblock 2 -60 2 stone", "setblock 2 -59 2 torch"],
    );
    filled_chest(&mut game, [3, Y, 2]);
    let line = "clone 2 -60 2 3 -59 2 10 -60 2 replace move";
    assert_eq!(run(&mut game, line), cloned(4));
    for at in [[2, Y, 2], [2, Y + 1, 2], [3, Y, 2]] {
        assert!(state(&game, at).air(), "{at:?}");
    }
    assert_eq!(chest(&mut game, [11, Y, 2]), [(4, 2)]);
    assert_eq!(name(&game, [10, Y + 1, 2]), "minecraft:torch");
    game.tick();
    assert_eq!(game.items().len(), 0);
}

#[test]
fn a_copied_container_holds_its_own_items() {
    let mut game = flat();
    filled_chest(&mut game, [3, Y, 2]);
    assert_eq!(run(&mut game, "clone 3 -60 2 3 -60 2 8 -60 2"), cloned(1));
    assert_eq!(chest(&mut game, [8, Y, 2]), [(4, 2)]);
    assert!(game.chunks.set_container([8, Y, 2], &vec![Slot::Empty; 27]));
    assert_eq!(chest(&mut game, [3, Y, 2]), [(4, 2)]);
    // Over a full chest: its items are lost with it, none comes out.
    assert_eq!(run(&mut game, "clone 8 -60 2 8 -60 2 3 -60 2"), cloned(1));
    assert_eq!(chest(&mut game, [3, Y, 2]), []);
    assert_eq!(game.items().len(), 0);
}

#[test]
fn the_neighbours_of_what_arrives_are_told_unless_strict() {
    for (strict, lit, joined) in [("", "true", "true"), (" strict", "false", "false")] {
        let mut game = flat();
        lines(
            &mut game,
            &[
                "setblock 2 -60 2 redstone_block",
                "setblock 9 -60 2 redstone_lamp",
                "setblock 8 -60 5 oak_fence",
                "setblock 2 -60 4 stone",
            ],
        );
        run(&mut game, &format!("clone 2 -60 2 2 -60 2 8 -60 2{strict}"));
        run(&mut game, &format!("clone 2 -60 4 2 -60 4 9 -60 5{strict}"));
        game.tick();
        let property = |at, name: &str| {
            let state = state(&game, at);
            let found = state.properties().find(|&(found, _)| found == name);
            found.unwrap().1
        };
        assert_eq!(property([9, Y, 2], "lit"), lit, "{strict}");
        assert_eq!(property([8, Y, 5], "east"), joined, "{strict}");
    }
}

#[test]
fn the_ticks_waiting_in_the_source_are_copied() {
    let mut game = flat();
    lines(&mut game, &["setblock 2 -60 2 stone"]);
    game.chunks.schedule_tick([2, Y, 2], Block::STONE, 100, 0);
    assert_eq!(run(&mut game, "clone 2 -60 2 2 -60 2 40 -60 2"), cloned(1));
    assert!(game.chunks.awaits_tick([40, Y, 2], Block::STONE));
    assert!(game.chunks.awaits_tick([2, Y, 2], Block::STONE));
}

#[test]
fn a_copied_comparator_gives_what_the_one_it_comes_from_gave() {
    for how in ["", " strict", " replace move", " strict replace move"] {
        let mut game = flat();
        lines(
            &mut game,
            &[
                "setblock 1 -60 2 composter[level=5]",
                "setblock 2 -60 2 comparator[facing=west]",
                "setblock 3 -60 2 redstone_wire",
            ],
        );
        for _ in 0..6 {
            game.tick();
        }
        let gave = |game: &Game, x| {
            let power = state(game, [x + 1, Y, 2]).get(properties::POWER);
            (game.chunks.output_of([x, Y, 2]), power)
        };
        assert_eq!(gave(&game, 2), (5, Some(5)));
        run(&mut game, &format!("clone 1 -60 2 3 -60 2 11 -60 2{how}"));
        assert_eq!(gave(&game, 12), (5, Some(5)), "{how}");
        for _ in 0..6 {
            game.tick();
            assert_eq!(gave(&game, 12), (5, Some(5)), "{how}");
        }
    }
}

#[test]
fn an_observer_copied_in_its_pulse_ends_it() {
    for how in ["", " strict"] {
        let mut game = flat();
        lines(&mut game, &["setblock 2 -60 2 observer[facing=west]"]);
        game.tick();
        lines(&mut game, &["setblock 1 -60 2 stone"]);
        for _ in 0..2 {
            game.tick();
        }
        let powered = |game: &Game, at| state(game, at).get(properties::POWERED);
        assert_eq!(powered(&game, [2, Y, 2]), Some(true));
        run(&mut game, &format!("clone 2 -60 2 2 -60 2 12 -60 2{how}"));
        for _ in 0..4 {
            game.tick();
        }
        assert_eq!(powered(&game, [12, Y, 2]), Some(false), "{how}");
    }
}

#[test]
fn a_block_copied_or_moved_on_its_way_arrives() {
    for how in ["", " strict", " replace move"] {
        let mut game = flat();
        lines(
            &mut game,
            &[
                "setblock 2 -60 2 piston[facing=east]",
                "setblock 3 -60 2 stone",
                "setblock 1 -60 2 redstone_block",
            ],
        );
        game.tick();
        assert_eq!(name(&game, [4, Y, 2]), "minecraft:moving_piston");
        run(&mut game, &format!("clone 4 -60 2 4 -60 2 14 -60 2{how}"));
        for _ in 0..3 {
            game.tick();
        }
        assert_eq!(name(&game, [14, Y, 2]), "minecraft:stone", "{how}");
    }
}

#[test]
fn the_limit_of_blocks_bounds_the_box() {
    let mut game = flat();
    lines(
        &mut game,
        &[
            "gamerule max_block_modifications 8",
            "setblock 2 -60 2 stone",
        ],
    );
    assert_eq!(run(&mut game, "clone 2 -60 2 3 -59 3 8 -60 2"), cloned(8));
    assert_eq!(
        run(&mut game, "clone 2 -60 2 4 -60 4 8 -60 2"),
        said("commands.clone.toobig", &["8", "9"])
    );
    // The product of the sides does not fit in 32 bits.
    let line = "clone -30000000 -64 -30000000 29999999 319 29999999 0 -60 0";
    let refused = run(&mut game, line);
    assert_eq!(refused, said("argument.pos.unloaded", &[]));
}

#[test]
fn a_box_out_of_reach_is_refused_and_one_over_the_top_is_cut() {
    let mut game = flat();
    lines(&mut game, &["setblock 2 -60 2 stone"]);
    for (line, key) in [
        (
            "clone 100000 -60 0 2 -60 2 0 -60 0",
            "argument.pos.unloaded",
        ),
        (
            "clone 2 -60 2 100000 -60 0 0 -60 0",
            "argument.pos.unloaded",
        ),
        (
            "clone 2 -60 2 2 -60 2 100000 -60 0",
            "argument.pos.unloaded",
        ),
        ("clone 2 -60 2 2 -60 2 0 320 0", "argument.pos.outofworld"),
    ] {
        assert_eq!(run(&mut game, line), said(key, &[]), "{line}");
    }
    // Only its corner is in a loaded chunk.
    game.chunks
        .change_block([2, 319, 2], Block::STONE.default_state(), UPDATE_ALL);
    assert_eq!(run(&mut game, "clone 2 -61 2 2 -60 2 4 319 2"), cloned(1));
    assert_eq!(name(&game, [4, 319, 2]), "minecraft:stone");
}

#[test]
fn the_dimensions_of_the_line_are_checked() {
    let mut game = flat();
    lines(&mut game, &["setblock 2 -60 2 stone"]);
    let line = "clone from overworld 2 -60 2 2 -60 2 to minecraft:overworld 5 -60 2";
    assert_eq!(run(&mut game, line), cloned(1));
    for line in [
        "clone from the_nether 2 -60 2 2 -60 2 5 -60 2",
        "clone 2 -60 2 2 -60 2 to the_nether 5 -60 2",
    ] {
        let refused = said("argument.dimension.invalid", &["minecraft:the_nether"]);
        assert_eq!(run(&mut game, line), refused, "{line}");
    }
}

#[test]
fn a_player_needs_level_2() {
    let (mut game, id) = world(GameType::Creative, &[]);
    lines(&mut game, &["setblock 2 -60 2 stone"]);
    let line = "clone 2 -60 2 2 -60 2 5 -60 2";
    let asked = crate::game::Input::ChatCommand(line.to_owned());
    game.input(id, asked).unwrap();
    assert!(state(&game, [5, Y, 2]).air());
    game.set_command_rules(CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
    let asked = crate::game::Input::ChatCommand(line.to_owned());
    game.input(id, asked).unwrap();
    game.tick();
    assert_eq!(name(&game, [5, Y, 2]), "minecraft:stone");
}

#[test]
fn what_may_hang_is_written_last_and_emptied_first() {
    let mut game = flat();
    lines(
        &mut game,
        &["setblock 2 -60 2 stone", "setblock 2 -59 2 torch"],
    );
    filled_chest(&mut game, [3, Y, 2]);
    lines(&mut game, &["setblock 3 -59 2 stone"]);
    let from = Area::between([2, Y, 2], [3, Y + 1, 2]);
    let how = Copying {
        masked: false,
        mode: Mode::Move,
        strict: false,
    };
    let (copied, taken) = game.read_copy(from, how, None, |pos| pos);
    let written: Vec<_> = copied.iter().map(|block| block.pos).collect();
    // The full blocks, the chest, the torch.
    assert_eq!(
        written,
        [[2, Y, 2], [3, Y + 1, 2], [3, Y, 2], [2, Y + 1, 2]]
    );
    assert_eq!(taken[0], [2, Y + 1, 2]);
    assert_eq!(taken.len(), 4);
}

#[test]
fn the_other_operators_are_told() {
    let (mut game, id) = world(GameType::Creative, &[]);
    game.set_command_rules(CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
    lines(&mut game, &["setblock 2 -60 2 stone"]);
    game.tick();
    game.take_out(id);
    run(&mut game, "clone 2 -60 2 2 -60 2 5 -60 2");
    game.tick();
    let sent = game.take_out(id);
    let told = sent.iter().any(|out| {
        let crate::game::Out::Packet(bytes) = out else {
            return false;
        };
        let packet = blazerod_protocol::play::Clientbound::decode(bytes);
        let Ok(blazerod_protocol::play::Clientbound::SystemChat(chat)) = packet else {
            return false;
        };
        let text = chat.content.0;
        text.windows(15).any(|at| at == b"chat.type.admin")
    });
    assert!(told);
}

#[test]
fn a_box_which_runs_into_an_unloaded_chunk_is_refused() {
    let mut game = flat();
    // The last block of the last loaded chunk to the east.
    let loaded = |x: &i32| game.chunks.block_state(*x, Y, 0).is_some();
    let edge = (0..).map(|chunk| chunk * 16).take_while(loaded).last();
    let edge = edge.expect("a loaded chunk") + 15;
    let line = format!("clone 0 -60 0 1 -60 0 {edge} -60 0");
    assert_eq!(run(&mut game, &line), said("argument.pos.unloaded", &[]));
    assert!(state(&game, [edge, Y, 0]).air());
}

#[test]
fn the_neighbours_of_the_emptied_box_are_told_by_move() {
    let mut game = flat();
    lines(
        &mut game,
        &["setblock 2 -60 2 stone", "setblock 2 -59 2 torch"],
    );
    let line = "clone 2 -60 2 2 -60 2 10 -60 2 replace move";
    assert_eq!(run(&mut game, line), cloned(1));
    assert!(state(&game, [2, Y + 1, 2]).air());
}

#[test]
fn a_copied_furnace_works() {
    let mut game = flat();
    let furnace = Block::FURNACE.default_state();
    game.chunks.change_block([2, Y, 2], furnace, UPDATE_ALL);
    let mut slots = vec![Slot::Empty; 3];
    for (at, item) in ["minecraft:raw_iron", "minecraft:coal"].iter().enumerate() {
        let item = Item::from_name(item).unwrap();
        slots[at] = Slot::Stack(crate::crafting::stack(item, 1, None));
    }
    assert!(game.chunks.set_container([2, Y, 2], &slots));
    assert_eq!(run(&mut game, "clone 2 -60 2 2 -60 2 8 -60 2"), cloned(1));
    for _ in 0..3 {
        game.tick();
    }
    let lit = state(&game, [8, Y, 2])
        .properties()
        .any(|property| property == ("lit", "true"));
    assert!(lit);
}

#[test]
fn a_state_which_the_later_writes_changed_is_written_again() {
    let mut game = flat();
    // Half of a double chest on its own: air written beside it makes it single.
    lines(&mut game, &["setblock 2 -60 2 chest[type=left] strict"]);
    assert_eq!(run(&mut game, "clone 1 -60 2 3 -60 2 10 -60 2"), cloned(3));
    let half = state(&game, [11, Y, 2])
        .properties()
        .any(|property| property == ("type", "left"));
    assert!(half);
}

const NETHER: &str = "minecraft:the_nether";

/// The flat world, and its nether with the chunk at the origin loaded.
fn two() -> Game {
    let mut game = flat();
    assert!(game.open_dimension(NETHER));
    game.in_dimension(NETHER, crate::game::level::tests::load);
    game
}

fn there(game: &mut Game, at: [i32; 3]) -> &'static str {
    game.in_dimension(NETHER, |nether| name(nether, at))
        .unwrap()
}

#[test]
fn a_box_is_cloned_from_a_dimension_to_another() {
    let mut game = two();
    filled_chest(&mut game, [2, Y, 2]);
    lines(&mut game, &["setblock 3 -60 2 minecraft:gold_block"]);
    game.chunks
        .schedule_tick([3, Y, 2], Block::GOLD_BLOCK, 5, 0);
    // The chest and its diamonds leave the overworld, with the tick of the gold.
    let line = "clone 2 -60 2 3 -60 2 to the_nether 2 10 2 replace move";
    assert_eq!(run(&mut game, line), cloned(2));
    assert_eq!(name(&game, [2, Y, 2]), "minecraft:air");
    assert_eq!(name(&game, [3, Y, 2]), "minecraft:air");
    assert_eq!(there(&mut game, [2, 10, 2]), "minecraft:chest");
    assert_eq!(there(&mut game, [3, 10, 2]), "minecraft:gold_block");
    game.in_dimension(NETHER, |nether| {
        assert_eq!(chest(nether, [2, 10, 2]), [(4, 2)]);
        let ticks = nether.chunks.block_ticks_in([3, 10, 2], [3, 10, 2]);
        assert_eq!(ticks.len(), 1);
    });
    // Without `to`, where the command runs; without `from` too. The same place of two
    // dimensions does not overlap.
    let back = "clone from the_nether 2 10 2 3 10 2 2 -60 2";
    assert_eq!(run(&mut game, back), cloned(2));
    assert_eq!(name(&game, [3, Y, 2]), "minecraft:gold_block");
    let line = "execute in the_nether run clone 3 10 2 3 10 2 5 10 5";
    assert_eq!(run(&mut game, line), cloned(1));
    assert_eq!(there(&mut game, [5, 10, 5]), "minecraft:gold_block");
    let line =
        "execute in the_nether run clone from overworld 3 -60 2 3 -60 2 to overworld 7 -60 7";
    assert_eq!(run(&mut game, line), cloned(1));
    assert_eq!(name(&game, [7, Y, 7]), "minecraft:gold_block");
    let across = "clone from overworld 3 -60 2 3 -60 2 to the_nether 3 10 2";
    assert_eq!(run(&mut game, across), cloned(1));
}

#[test]
fn each_position_is_checked_in_its_own_dimension() {
    let mut game = two();
    lines(&mut game, &["setblock 2 -60 2 stone"]);
    for (line, key) in [
        // Nothing of the nether is that low, nor loaded that far.
        (
            "clone 2 -60 2 2 -60 2 to the_nether 5 -60 5",
            "argument.pos.outofworld",
        ),
        (
            "clone from the_nether 2 -60 2 2 -60 2 5 -60 5",
            "argument.pos.outofworld",
        ),
        (
            "clone 2 -60 2 2 -60 2 to the_nether 500 10 500",
            "argument.pos.unloaded",
        ),
    ] {
        assert_eq!(run(&mut game, line), said(key, &[]), "{line}");
    }
    assert_eq!(there(&mut game, [5, 10, 5]), "minecraft:air");
}
