use blazerod_data::{Block, Item, properties};
use blazerod_nbt::Compound;
use blazerod_protocol::play::Clientbound;

use crate::arrow::Arrow;
use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, advance, packets, world};
use crate::game::{Game, GameType};
use crate::inventory::Stack;

const CELL: [i32; 3] = [0, FLOOR as i32, 3];

/// A game with a `block` on the floor, and an arrow which flies down into it.
fn shot_at(block: &str) -> (Game, i32) {
    let (mut game, watcher) = world(GameType::Creative, &[]);
    advance(&mut game, &[]);
    game.run_console(&format!("setblock 0 {FLOOR} 3 {block}[face=floor]"), true);
    let at = [0.5, FLOOR + 1.0, 3.5];
    let stack = Stack::new(Item::ARROW, 1, Compound::new());
    let mut arrow = Arrow::new(900_000, 1, at, stack);
    arrow.velocity = [0.0, -0.5, 0.0];
    game.add_entity(arrow);
    (game, watcher)
}

fn down(game: &Game) -> bool {
    let [x, y, z] = CELL;
    let state = game.chunks.block_state(x, y, z).expect("loaded");
    state.get(properties::POWERED) == Some(true)
}

fn run(game: &mut Game, ticks: usize) {
    for _ in 0..ticks {
        advance(game, &[]);
    }
}

#[test]
fn an_arrow_holds_a_wooden_button_down_until_it_goes() {
    let (mut game, watcher) = shot_at("oak_button");
    run(&mut game, 5);
    assert!(down(&game));
    packets(&mut game, watcher);
    // Far past the 30 ticks of a press by hand, without a click on or off.
    run(&mut game, 100);
    assert!(down(&game));
    let heard = packets(&mut game, watcher)
        .into_iter()
        .filter(|packet| matches!(packet, Clientbound::Sound(_)))
        .count();
    assert_eq!(heard, 0);
    game.run_console("kill @e[type=arrow]", true);
    run(&mut game, 31);
    assert!(!down(&game));
}

#[test]
fn a_trident_on_its_way_back_presses_nothing() {
    let (mut game, _) = shot_at("oak_button");
    let arrow = game.entities.store.get_mut::<Arrow>(900_000).unwrap();
    arrow.returning = true;
    arrow.position = [0.5, FLOOR + 0.05, 3.5];
    game.press_buttons();
    assert!(!down(&game));
    let arrow = game.entities.store.get_mut::<Arrow>(900_000).unwrap();
    arrow.returning = false;
    game.press_buttons();
    assert!(down(&game));
}

#[test]
fn an_arrow_presses_no_button_of_stone() {
    let (mut game, _) = shot_at("stone_button");
    run(&mut game, 10);
    assert!(!down(&game));
}

#[test]
fn an_arrow_presses_a_wooden_plate_and_not_a_stone_one() {
    for (block, pressed) in [
        (Block::OAK_PRESSURE_PLATE, true),
        (Block::STONE_PRESSURE_PLATE, false),
    ] {
        let (mut game, _) = world(GameType::Creative, &[]);
        advance(&mut game, &[]);
        game.chunks
            .change_block(CELL, block.default_state(), crate::world_change::UPDATE_ALL);
        let stack = Stack::new(Item::ARROW, 1, Compound::new());
        let mut arrow = Arrow::new(900_000, 1, [0.5, FLOOR + 0.5, 3.5], stack);
        arrow.velocity = [0.0, -0.5, 0.0];
        game.add_entity(arrow);
        run(&mut game, 10);
        assert_eq!(down(&game), pressed, "{block:?}");
    }
}
