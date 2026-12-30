use std::sync::Arc;

use blazerod_data::{Block, BlockState};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use super::*;
use crate::game::Out;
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

fn filled(count: i32) -> Vec<String> {
    said("commands.fill.success", &[&count.to_string()])
}

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).unwrap()
}

fn flat() -> Game {
    world(GameType::Creative, &[]).0
}

/// How many blocks of the box from (2, -60, 2) to (4, -58, 4) are `block`.
fn counted(game: &Game, block: Block) -> usize {
    let mut all = 0;
    for x in 2..=4 {
        for y in Y..=Y + 2 {
            for z in 2..=4 {
                all += usize::from(state(game, [x, y, z]).block() == block);
            }
        }
    }
    all
}

#[test]
fn a_box_is_filled_whatever_the_order_of_its_corners() {
    let mut game = flat();
    assert_eq!(run(&mut game, "fill 4 -58 4 2 -60 2 glass"), filled(27));
    assert_eq!(counted(&game, Block::GLASS), 27);
    for outside in [[1, Y, 2], [5, Y, 2], [2, Y + 3, 2], [2, Y, 1], [2, Y, 5]] {
        assert!(state(&game, outside).air(), "{outside:?}");
    }
    // Nothing left to change.
    assert_eq!(
        run(&mut game, "fill 2 -60 2 4 -58 4 glass replace"),
        said("commands.fill.failed", &[])
    );
}

#[test]
fn outline_and_hollow_leave_and_empty_the_inside() {
    let mut game = flat();
    run(&mut game, "setblock 3 -59 3 dirt");
    assert_eq!(
        run(&mut game, "fill 2 -60 2 4 -58 4 glass outline"),
        filled(26)
    );
    assert_eq!(counted(&game, Block::GLASS), 26);
    assert_eq!(state(&game, [3, Y + 1, 3]).block(), Block::DIRT);
    assert_eq!(
        run(&mut game, "fill 2 -60 2 4 -58 4 stone hollow"),
        filled(27)
    );
    assert_eq!(counted(&game, Block::STONE), 26);
    assert!(state(&game, [3, Y + 1, 3]).air());
}

#[test]
fn keep_and_replace_choose_the_blocks() {
    let mut game = flat();
    run(&mut game, "setblock 2 -60 2 dirt");
    run(&mut game, "setblock 3 -60 2 oak_slab[type=top]");
    run(&mut game, "setblock 4 -60 2 oak_slab");
    assert_eq!(run(&mut game, "fill 2 -60 2 5 -60 2 glass keep"), filled(1));
    assert_eq!(state(&game, [5, Y, 2]).block(), Block::GLASS);
    let line = "fill 2 -60 2 5 -60 2 stone replace #slabs[type=top]";
    assert_eq!(run(&mut game, line), filled(1));
    assert_eq!(state(&game, [3, Y, 2]).block(), Block::STONE);
    let line = "fill 2 -60 2 5 -60 2 stone replace oak_slab[type=top]";
    assert_eq!(run(&mut game, line), said("commands.fill.failed", &[]));
    let line = "fill 2 -60 2 5 -60 2 gold_block replace oak_slab";
    assert_eq!(run(&mut game, line), filled(1));
    assert_eq!(state(&game, [4, Y, 2]).block(), Block::GOLD_BLOCK);
    // A property which a block of the tag does not have matches nothing.
    let line = "fill 2 -60 2 5 -60 2 stone replace #slabs[axis=y]";
    assert_eq!(run(&mut game, line), said("commands.fill.failed", &[]));
    // The modes apply to what the filter lets through.
    let line = "fill 2 -60 2 4 -58 4 glass replace air hollow";
    assert_eq!(run(&mut game, line), filled(23));
}

#[test]
fn destroy_drops_what_was_there_and_counts_what_it_broke() {
    let mut game = flat();
    run(&mut game, "setblock 2 -60 2 dirt");
    // The interior is not written by `outline`, and air over air changes nothing.
    assert_eq!(
        run(&mut game, "fill 2 -60 2 4 -60 2 air destroy"),
        filled(1)
    );
    assert_eq!(game.items().len(), 1);
    assert!(state(&game, [2, Y, 2]).air());
}

#[test]
fn what_cannot_be_read_is_not_destroyed_nor_written_over() {
    let mut game = flat();
    let at = [2, Y, 2];
    game.chunks
        .change_block(at, Block::CHEST.default_state(), UPDATE_ALL);
    let mut slots = vec![Slot::Empty; 27];
    slots[0] = Slot::Unreadable(Arc::new(Tag::Compound(Compound::new())));
    assert!(game.chunks.set_container(at, &slots));
    assert_eq!(
        run(&mut game, "fill 2 -60 2 3 -60 2 glass destroy"),
        filled(1)
    );
    assert_eq!(state(&game, at).block(), Block::CHEST);
}

#[test]
fn the_neighbours_are_updated_once_all_is_written_unless_strict() {
    for (mode, stays) in [("", false), (" strict", true)] {
        let mut game = flat();
        run(&mut game, "setblock 2 -60 2 stone");
        run(&mut game, "setblock 2 -59 2 torch");
        run(&mut game, &format!("fill 2 -60 2 2 -60 2 air{mode}"));
        game.tick();
        let torch = state(&game, [2, Y + 1, 2]).block() == Block::TORCH;
        assert_eq!(torch, stays, "{mode}");
    }
}

#[test]
fn the_volume_is_bounded_by_the_game_rule() {
    let mut game = flat();
    // 32 by 32 by 32 is the default limit.
    assert_eq!(
        run(&mut game, "fill 0 -60 0 31 -29 31 glass"),
        filled(32_768)
    );
    let toobig = said("commands.fill.toobig", &["32768", "33792"]);
    assert_eq!(run(&mut game, "fill 0 -60 0 31 -28 31 stone"), toobig);
    run(&mut game, "gamerule max_block_modifications 2");
    let toobig = said("commands.fill.toobig", &["2", "3"]);
    assert_eq!(run(&mut game, "fill 0 -60 0 2 -60 0 stone"), toobig);
    assert_eq!(state(&game, [0, Y, 0]).block(), Block::GLASS);
    assert_eq!(run(&mut game, "fill 0 -60 0 1 -60 0 stone"), filled(2));
    // The sides multiply beyond 32 bits: refused all the same, before any loop.
    run(&mut game, "gamerule max_block_modifications 2147483647");
    let line = "fill -29999999 -64 -29999999 29999999 319 29999999 stone";
    assert_eq!(run(&mut game, line), said("argument.pos.unloaded", &[]));
}

#[test]
fn both_corners_are_checked() {
    let mut game = flat();
    for (line, key) in [
        ("fill 100000 -60 0 0 -60 0 stone", "argument.pos.unloaded"),
        ("fill 0 -60 0 100000 -60 0 stone", "argument.pos.unloaded"),
        ("fill 0 -60 0 0 320 0 stone", "argument.pos.outofworld"),
    ] {
        assert_eq!(run(&mut game, line), said(key, &[]), "{line}");
    }
}

#[test]
fn a_write_tells_the_neighbours_unless_it_is_strict() {
    for (mode, lit) in [("", "true"), (" strict", "false")] {
        let mut game = flat();
        run(&mut game, "setblock 2 -60 2 redstone_lamp");
        run(
            &mut game,
            &format!("fill 3 -60 2 3 -60 2 redstone_block{mode}"),
        );
        let lamp = state(&game, [2, Y, 2]);
        assert!(lamp.properties().any(|p| p == ("lit", lit)), "{mode}");
    }
}

/// What goes is told from what was there: a lever which goes tells what its power reached.
#[test]
fn what_a_write_removes_is_told_from_what_was_there() {
    let mut game = flat();
    run(&mut game, "setblock 2 -62 2 redstone_lamp");
    run(&mut game, "setblock 2 -60 2 lever[face=floor,powered=true]");
    // The lamp, two blocks below the lever, takes notice once a neighbour changes.
    run(&mut game, "setblock 3 -62 2 dirt");
    let lit = |game: &Game| {
        let lamp = state(game, [2, Y - 2, 2]);
        lamp.properties().any(|p| p == ("lit", "true"))
    };
    assert!(lit(&game));
    run(&mut game, "fill 2 -60 2 2 -60 2 air");
    for _ in 0..8 {
        game.tick();
    }
    assert!(!lit(&game));
}

#[test]
fn keep_takes_every_air() {
    let mut game = flat();
    run(&mut game, "setblock 2 -60 2 cave_air");
    assert_eq!(run(&mut game, "fill 2 -60 2 2 -60 2 stone keep"), filled(1));
}

/// `BlockPos.betweenClosed`: along x first, then y, then z, which the particles of what is
/// destroyed show.
#[test]
fn the_positions_come_along_x_then_y_then_z() {
    let (mut game, id) = world(GameType::Creative, &[]);
    run(&mut game, "fill 2 -60 2 3 -59 3 stone");
    game.tick();
    game.take_out(id);
    run(&mut game, "fill 2 -60 2 3 -59 3 air destroy");
    let out = game.take_out(id);
    let broken: Vec<[i32; 3]> = out
        .iter()
        .filter_map(|out| {
            let Out::Packet(bytes) = out else {
                return None;
            };
            match Packet::decode(bytes) {
                Ok(Packet::LevelEvent(event)) => {
                    let at = event.position;
                    Some([at.x, at.y, at.z])
                }
                _ => None,
            }
        })
        .collect();
    let mut expected = Vec::new();
    for z in [2, 3] {
        for y in [Y, Y + 1] {
            expected.extend([[2, y, z], [3, y, z]]);
        }
    }
    assert_eq!(broken, expected);
}
